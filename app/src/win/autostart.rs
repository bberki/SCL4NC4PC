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
    fn run_value_is_quoted_path() {
        assert_eq!(run_value(Path::new(r"C:\a b\x.exe")), r#""C:\a b\x.exe""#);
    }
}
