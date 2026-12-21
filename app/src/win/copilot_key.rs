//! The Copilot key opens Claude: a low-level keyboard hook swallows Win+Shift+F23 (what the
//! keyboard sends for the Copilot key) and launches `claude://` instead.

/// What the keyboard sends as the last key of the Copilot key's sequence.
pub const VK_F23: u32 = 0x86;

const SETTING: &str = "CopilotKey";

/// The tray option "Copilot key opens Claude". On unless the user turned it off.
pub fn is_enabled(app_name: &str) -> bool {
    windows_registry::CURRENT_USER
        .open(crate::win::autostart::marker_key(app_name))
        .and_then(|k| k.get_u32(SETTING))
        .ok()
        .is_none_or(|v| v != 0)
}

pub fn set_enabled(app_name: &str, on: bool) -> anyhow::Result<()> {
    windows_registry::CURRENT_USER
        .create(crate::win::autostart::marker_key(app_name))?
        .set_u32(SETTING, u32::from(on))?;
    Ok(())
}

/// Whether something handles `claude://` (the Claude app is installed). Asks Windows' own link
/// lookup: Claude is a packaged (MSIX) app, so its link is not under HKCR outside its package.
pub fn claude_installed() -> bool {
    use windows::Win32::UI::Shell::{
        ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW,
    };
    let mut len = 0u32;
    // SAFETY: no output buffer, only its required length is written to `len`.
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL | ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_FRIENDLYAPPNAME,
            windows::core::w!("claude"),
            None,
            None,
            &mut len,
        )
    };
    hr.is_ok()
}

/// One keyboard event as the hook sees it. `win`/`shift`: either side held.
#[derive(Clone, Copy, Debug)]
pub struct KeyInput {
    pub vk: u32,
    pub down: bool,
    pub injected: bool,
    pub win: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Let Windows handle it.
    Pass,
    /// Drop it.
    Swallow,
    /// Drop it and open Claude.
    SwallowAndFire,
}

/// Decides what to do with one event. `swallowing` is true between a swallowed F23 down and its
/// up, so the up (and any auto-repeats) are swallowed too, whatever the modifiers or `enabled` say.
/// `enabled` is asked only for a fresh Win+Shift+F23 press, so it may be slowish (a registry read).
pub fn decide(k: KeyInput, enabled: impl FnOnce() -> bool, swallowing: &mut bool) -> Verdict {
    if k.injected || k.vk != VK_F23 {
        return Verdict::Pass;
    }
    if !k.down {
        return if std::mem::take(swallowing) {
            Verdict::Swallow
        } else {
            Verdict::Pass
        };
    }
    if *swallowing {
        return Verdict::Swallow;
    }
    if k.win && k.shift && enabled() {
        *swallowing = true;
        return Verdict::SwallowAndFire;
    }
    Verdict::Pass
}

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LSHIFT, VK_LWIN, VK_RSHIFT, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SW_SHOWNORMAL, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN, WM_USER,
};

/// An unassigned key, sent after a swallowed press so the lone Win release does not open Start.
const VK_MASK: u16 = 0xE8;

/// The hook is process-wide (one callback, no context pointer), so its state is too.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Only the hook thread touches it; atomic so it can be a static.
static SWALLOWING: AtomicBool = AtomicBool::new(false);
static ON_PRESS: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// The running hook. Dropping it unhooks and ends its thread.
pub struct Hook {
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Hook {
    /// Installs the hook on a new thread with its own message loop, so a busy UI thread can
    /// never make Windows drop it. `on_press` runs on a fresh thread for each Copilot key press.
    /// One hook per process: a second `start` fails.
    pub fn start(
        active: bool,
        on_press: impl Fn() + Send + Sync + 'static,
    ) -> anyhow::Result<Hook> {
        ON_PRESS
            .set(Box::new(on_press))
            .map_err(|_| anyhow::anyhow!("Copilot key hook already started"))?;
        ACTIVE.store(active, Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel::<anyhow::Result<u32>>();
        let thread = std::thread::spawn(move || {
            // SAFETY: plain Win32 calls; the hook is removed on this thread before it ends.
            unsafe {
                let mut msg = MSG::default();
                // Create this thread's message queue before anyone posts WM_QUIT to it.
                let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                let module = match GetModuleHandleW(None) {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = tx.send(Err(e.into()));
                        return;
                    }
                };
                let hook = match SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(hook_proc),
                    Some(HINSTANCE(module.0)),
                    0,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = tx.send(Err(e.into()));
                        return;
                    }
                };
                let _ = tx.send(Ok(GetCurrentThreadId()));
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
                let _ = UnhookWindowsHookEx(hook);
            }
        });
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Hook {
                thread_id,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(anyhow::anyhow!("Copilot key hook thread ended"))
            }
        }
    }

    /// Turns the key takeover on or off without removing the hook.
    pub fn set_active(&self, on: bool) {
        ACTIVE.store(on, Ordering::Relaxed);
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: posting to our own hook thread, whose queue exists since before `start` returned.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn held(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: reads global key state, no pointers involved.
    unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
}

fn key_event(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Runs for every key event in the session; must return fast or Windows drops the hook.
unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for WH_KEYBOARD_LL with code >= 0, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let k = KeyInput {
            vk: info.vkCode,
            down: matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
            injected: (info.flags & LLKHF_INJECTED).0 != 0,
            win: held(VK_LWIN) || held(VK_RWIN),
            shift: held(VK_LSHIFT) || held(VK_RSHIFT),
        };
        let mut swallowing = SWALLOWING.load(Ordering::Relaxed);
        // Claude is looked up on each press, so installing it later needs no restart.
        let enabled = || ACTIVE.load(Ordering::Relaxed) && claude_installed();
        let verdict = decide(k, enabled, &mut swallowing);
        SWALLOWING.store(swallowing, Ordering::Relaxed);
        match verdict {
            Verdict::Pass => {}
            Verdict::Swallow => return LRESULT(1),
            Verdict::SwallowAndFire => {
                let mask = [
                    key_event(VK_MASK, KEYBD_EVENT_FLAGS(0)),
                    key_event(VK_MASK, KEYEVENTF_KEYUP),
                ];
                // SAFETY: a valid INPUT array and its element size.
                unsafe { SendInput(&mask, std::mem::size_of::<INPUT>() as i32) };
                // A panic here would abort the app (it is an extern "system" callback): if no
                // thread can be made, skip this press instead.
                let _ = std::thread::Builder::new().spawn(|| {
                    if let Some(f) = ON_PRESS.get() {
                        f();
                    }
                });
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passing the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Opens Claude through its `claude://` link.
pub fn open_claude() -> anyhow::Result<()> {
    // SAFETY: plain shell call with static wide strings.
    let r = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("open"),
            windows::core::w!("claude://"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports success as a value above 32.
    if r.0 as usize <= 32 {
        anyhow::bail!("ShellExecute claude:// failed ({})", r.0 as usize);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(vk: u32, down: bool, win: bool, shift: bool) -> KeyInput {
        KeyInput {
            vk,
            down,
            injected: false,
            win,
            shift,
        }
    }

    #[test]
    fn setting_defaults_on_then_sticks() {
        let name = "Liberty4NCTray_TestCopilot";
        let key = crate::win::autostart::marker_key(name);
        let _ = windows_registry::CURRENT_USER.remove_tree(&key);
        assert!(is_enabled(name));
        set_enabled(name, false).unwrap();
        assert!(!is_enabled(name));
        set_enabled(name, true).unwrap();
        assert!(is_enabled(name));
        windows_registry::CURRENT_USER.remove_tree(&key).unwrap();
    }

    #[test]
    fn hook_starts_and_stops() {
        let h = Hook::start(false, || {}).unwrap();
        h.set_active(true);
        h.set_active(false);
        drop(h); // must unhook and join, not hang
    }

    #[test]
    fn claude_detection_does_not_panic() {
        let _ = claude_installed();
    }

    /// Needs the Claude app installed, and must run outside Claude's own package (from a normal
    /// terminal): inside it, Windows shows the package's registry and every check looks fine.
    #[test]
    #[ignore = "needs the Claude app; run from a normal terminal"]
    fn claude_found_when_installed() {
        assert!(claude_installed());
    }

    #[test]
    fn copilot_down_fires() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), || true, &mut s),
            Verdict::SwallowAndFire
        );
        assert!(s);
    }

    #[test]
    fn copilot_up_swallowed() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), || true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, true, true), || true, &mut s),
            Verdict::Swallow
        );
        assert!(!s);
    }

    #[test]
    fn repeat_fires_once() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), || true, &mut s),
            Verdict::SwallowAndFire
        );
        assert_eq!(
            decide(key(VK_F23, true, true, true), || true, &mut s),
            Verdict::Swallow
        );
        assert_eq!(
            decide(key(VK_F23, false, true, true), || true, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn up_swallowed_without_modifiers() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), || true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, false, false), || true, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn up_swallowed_after_disable() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), || true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, true, true), || false, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn plain_f23_passes() {
        let mut s = false;
        for (win, shift) in [(false, false), (true, false), (false, true)] {
            assert_eq!(
                decide(key(VK_F23, true, win, shift), || true, &mut s),
                Verdict::Pass
            );
        }
        assert!(!s);
    }

    #[test]
    fn other_keys_pass() {
        let mut s = false;
        assert_eq!(
            decide(key(0x41, true, true, true), || true, &mut s),
            Verdict::Pass
        );
    }

    #[test]
    fn disabled_passes() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), || false, &mut s),
            Verdict::Pass
        );
        assert!(!s);
    }

    #[test]
    fn injected_passes() {
        let mut s = false;
        let k = KeyInput {
            injected: true,
            ..key(VK_F23, true, true, true)
        };
        assert_eq!(decide(k, || true, &mut s), Verdict::Pass);
    }

    #[test]
    fn enabled_checked_only_for_a_copilot_press() {
        let mut s = false;
        let never = || -> bool { panic!("enabled checked for a non-Copilot event") };
        assert_eq!(
            decide(key(0x41, true, true, true), never, &mut s),
            Verdict::Pass
        );
        assert_eq!(
            decide(key(VK_F23, true, false, false), never, &mut s),
            Verdict::Pass
        );
        assert_eq!(
            decide(key(VK_F23, false, true, true), never, &mut s),
            Verdict::Pass
        );
    }

    #[test]
    fn stray_up_passes() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, false, true, true), || true, &mut s),
            Verdict::Pass
        );
    }
}
