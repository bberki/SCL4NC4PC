//! "Start with Windows": a value under HKCU\Software\Microsoft\Windows\CurrentVersion\Run.

use std::path::Path;

use windows_registry::CURRENT_USER;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub(crate) fn run_value(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

pub fn is_enabled(value_name: &str) -> anyhow::Result<bool> {
    let key = CURRENT_USER.create(RUN_KEY)?;
    Ok(key.get_string(value_name).is_ok())
}

pub fn set_enabled(value_name: &str, exe: &Path, on: bool) -> anyhow::Result<()> {
    let key = CURRENT_USER.create(RUN_KEY)?;
    if on {
        key.set_string(value_name, run_value(exe))?;
    } else if key.get_string(value_name).is_ok() {
        key.remove_value(value_name)?;
    }
    Ok(())
}

pub(crate) fn marker_key(value_name: &str) -> String {
    format!(r"Software\SCL4NC4PC\{value_name}")
}

/// Turns autostart on the first time the app runs; afterwards the user's choice stands.
/// Returns whether it turned it on now.
pub fn apply_default_once(value_name: &str, exe: &Path) -> anyhow::Result<bool> {
    let marker = CURRENT_USER.create(marker_key(value_name))?;
    if marker.get_u32("AutostartDefaulted").is_ok() {
        return Ok(false);
    }
    set_enabled(value_name, exe, true)?;
    marker.set_u32("AutostartDefaulted", 1)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_round_trip() {
        let name = "Liberty4NCTray_Test";
        let exe = std::env::current_exe().unwrap();
        set_enabled(name, &exe, true).unwrap();
        assert!(is_enabled(name).unwrap());
        set_enabled(name, &exe, false).unwrap();
        assert!(!is_enabled(name).unwrap());
    }

    #[test]
    fn disabling_missing_value_is_ok() {
        set_enabled("Liberty4NCTray_Missing", Path::new("x.exe"), false).unwrap();
    }

    #[test]
    fn default_is_on_once_then_users_choice_sticks() {
        let name = "Liberty4NCTray_TestDefault";
        let exe = std::env::current_exe().unwrap();
        let _ = CURRENT_USER.remove_tree(&marker_key(name));
        set_enabled(name, &exe, false).unwrap();

        assert!(apply_default_once(name, &exe).unwrap());
        assert!(is_enabled(name).unwrap());
        set_enabled(name, &exe, false).unwrap();
        assert!(!apply_default_once(name, &exe).unwrap());
        assert!(!is_enabled(name).unwrap());

        CURRENT_USER.remove_tree(&marker_key(name)).unwrap();
    }

    #[test]
    fn run_value_is_quoted_path() {
        assert_eq!(run_value(Path::new(r"C:\a b\x.exe")), r#""C:\a b\x.exe""#);
    }
}
