//! Diagnostic: logs every key event a low-level hook sees, to stdout and to the file given as the
//! first argument. Changes nothing (every event is passed on). Press Esc to stop.
//!
//!     cargo run --manifest-path app/Cargo.toml --example key_probe -- C:\path\keys.log

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use std::io::Write;
    use std::sync::Mutex;
    use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ESCAPE, VK_LSHIFT, VK_LWIN, VK_RSHIFT, VK_RWIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, KBDLLHOOKSTRUCT, MSG, PostQuitMessage, SetWindowsHookExW,
        UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

    unsafe extern "system" fn proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let i = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            let kind = match wparam.0 as u32 {
                WM_KEYDOWN => "down",
                WM_KEYUP => "up",
                WM_SYSKEYDOWN => "sysdown",
                WM_SYSKEYUP => "sysup",
                _ => "?",
            };
            let held = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
            let line = format!(
                "{:>6} vk=0x{:02X} scan=0x{:02X} flags=0x{:02X} {:<7} win={} shift={}",
                i.time % 1_000_000,
                i.vkCode,
                i.scanCode,
                i.flags.0,
                kind,
                held(VK_LWIN.0) || held(VK_RWIN.0),
                held(VK_LSHIFT.0) || held(VK_RSHIFT.0),
            );
            println!("{line}");
            if let Some(f) = LOG.lock().unwrap().as_mut() {
                let _ = writeln!(f, "{line}");
            }
            if i.vkCode == u32::from(VK_ESCAPE.0) && kind == "up" {
                unsafe { PostQuitMessage(0) };
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    if let Some(path) = std::env::args().nth(1) {
        *LOG.lock().unwrap() = Some(std::fs::File::create(path)?);
    }
    println!("Logging keys. Press the Copilot key a few times, then Esc.");
    unsafe {
        let module = GetModuleHandleW(None)?;
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), Some(HINSTANCE(module.0)), 0)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
