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
        .map_or(true, |v| v != 0)
}

pub fn set_enabled(app_name: &str, on: bool) -> anyhow::Result<()> {
    windows_registry::CURRENT_USER
        .create(crate::win::autostart::marker_key(app_name))?
        .set_u32(SETTING, u32::from(on))?;
    Ok(())
}

/// Whether something handles `claude://` (the Claude app is installed).
pub fn claude_installed() -> bool {
    windows_registry::CLASSES_ROOT
        .open(r"claude\shell\open\command")
        .is_ok()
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
pub fn decide(k: KeyInput, enabled: bool, swallowing: &mut bool) -> Verdict {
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
    if enabled && k.win && k.shift {
        *swallowing = true;
        return Verdict::SwallowAndFire;
    }
    Verdict::Pass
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
    fn claude_detection_does_not_panic() {
        let _ = claude_installed();
    }

    #[test]
    fn copilot_down_fires() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), true, &mut s),
            Verdict::SwallowAndFire
        );
        assert!(s);
    }

    #[test]
    fn copilot_up_swallowed() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, true, true), true, &mut s),
            Verdict::Swallow
        );
        assert!(!s);
    }

    #[test]
    fn repeat_fires_once() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), true, &mut s),
            Verdict::SwallowAndFire
        );
        assert_eq!(
            decide(key(VK_F23, true, true, true), true, &mut s),
            Verdict::Swallow
        );
        assert_eq!(
            decide(key(VK_F23, false, true, true), true, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn up_swallowed_without_modifiers() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, false, false), true, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn up_swallowed_after_disable() {
        let mut s = false;
        decide(key(VK_F23, true, true, true), true, &mut s);
        assert_eq!(
            decide(key(VK_F23, false, true, true), false, &mut s),
            Verdict::Swallow
        );
    }

    #[test]
    fn plain_f23_passes() {
        let mut s = false;
        for (win, shift) in [(false, false), (true, false), (false, true)] {
            assert_eq!(
                decide(key(VK_F23, true, win, shift), true, &mut s),
                Verdict::Pass
            );
        }
        assert!(!s);
    }

    #[test]
    fn other_keys_pass() {
        let mut s = false;
        assert_eq!(decide(key(0x41, true, true, true), true, &mut s), Verdict::Pass);
    }

    #[test]
    fn disabled_passes() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, true, true, true), false, &mut s),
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
        assert_eq!(decide(k, true, &mut s), Verdict::Pass);
    }

    #[test]
    fn stray_up_passes() {
        let mut s = false;
        assert_eq!(
            decide(key(VK_F23, false, true, true), true, &mut s),
            Verdict::Pass
        );
    }
}
