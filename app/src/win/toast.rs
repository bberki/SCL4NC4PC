//! Native Windows notifications.

use tauri_winrt_notification::Toast;
use windows_registry::CURRENT_USER;

pub const AUMID: &str = "SCL4NC4PC.Liberty4NCTray";

/// Registers the app's notification identity (unpackaged-app registration under
/// HKCU\Software\Classes\AppUserModelId) and applies it to this process.
pub fn ensure_registration() -> anyhow::Result<()> {
    let key = CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{AUMID}"))?;
    key.set_string("DisplayName", "Liberty 4 NC")?;
    // SAFETY: sets this process's AppUserModelID; the HSTRING outlives the call.
    unsafe {
        windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
            &windows::core::HSTRING::from(AUMID),
        )?
    };
    Ok(())
}

pub fn show(title: &str, body: &str) -> anyhow::Result<()> {
    Toast::new(AUMID).title(title).text1(body).show()?;
    Ok(())
}
