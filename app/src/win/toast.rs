//! Native Windows notifications.

use tauri_winrt_notification::{IconCrop, Toast};
use windows_registry::CURRENT_USER;

pub const AUMID: &str = "SCL4NC4PC.Liberty4NCTray";

/// The app logo, shown in the notification header.
pub(crate) const LOGO_PNG: &[u8] = include_bytes!("../../assets/logo-256.png");

/// Writes the logo where Windows can read it: %LOCALAPPDATA%\SCL4NC4PC\logo.png.
fn logo_file() -> anyhow::Result<std::path::PathBuf> {
    let dir = dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("no local app data dir"))?
        .join("SCL4NC4PC");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("logo.png");
    if std::fs::read(&path).ok().as_deref() != Some(LOGO_PNG) {
        std::fs::write(&path, LOGO_PNG)?;
    }
    Ok(path)
}

/// Registers the app's notification identity (unpackaged-app registration under
/// HKCU\Software\Classes\AppUserModelId) and applies it to this process.
pub fn ensure_registration() -> anyhow::Result<()> {
    let key = CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{AUMID}"))?;
    key.set_string("DisplayName", "Liberty 4 NC")?;
    key.set_string("IconUri", logo_file()?.to_string_lossy().as_ref())?;
    // SAFETY: sets this process's AppUserModelID; the HSTRING outlives the call.
    unsafe {
        windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
            &windows::core::HSTRING::from(AUMID),
        )?
    };
    Ok(())
}

pub fn show(title: &str, body: &str) -> anyhow::Result<()> {
    let mut toast = Toast::new(AUMID).title(title).text1(body);
    // The logo inside the toast itself: Windows may keep showing a cached generic header icon.
    if let Ok(logo) = logo_file() {
        toast = toast.icon(&logo, IconCrop::Square, "Liberty 4 NC");
    }
    toast.show()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_points_at_the_logo() {
        ensure_registration().unwrap();
        let key = CURRENT_USER
            .open(format!(r"Software\Classes\AppUserModelId\{AUMID}"))
            .unwrap();
        let icon = key.get_string("IconUri").unwrap();
        assert!(icon.ends_with("logo.png"), "{icon}");
        assert_eq!(std::fs::read(&icon).unwrap(), LOGO_PNG);
        assert_eq!(key.get_string("DisplayName").unwrap(), "Liberty 4 NC");
    }
}
