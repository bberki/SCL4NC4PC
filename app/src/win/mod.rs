//! Windows-specific services.
pub mod autostart;
pub mod bluetooth;
#[cfg(feature = "copilot-key")]
pub mod copilot_key;
pub mod reconnect;
pub mod single_instance;
pub mod theme;
pub mod toast;
pub mod volume;

/// Initializes COM on this thread. Already-initialized (any apartment) is fine.
pub(crate) fn com_init() {
    // SAFETY: plain COM initialization; S_FALSE and RPC_E_CHANGED_MODE both mean COM is usable.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        )
    };
}

/// Friendly-name rule shared by Bluetooth devices and audio endpoints.
pub(crate) fn names_liberty(name: &str) -> bool {
    name.to_lowercase().contains("liberty 4 nc")
}
