//! Battery values as the earbuds report them (0–5 steps) and how they are shown.

/// Battery state of both earbuds and the case. `None` means unknown (e.g. bud in the case).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batteries {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Normal,
    Warn,
    Critical,
}

/// Parses the library's untranslated level value, `"n/m"`, into a percentage.
pub fn parse_level(value: &str) -> Option<u8> {
    let (n, m) = value.split_once('/')?;
    let n: u32 = n.trim().parse().ok()?;
    let m: u32 = m.trim().parse().ok()?;
    if m == 0 || n > m {
        return None;
    }
    Some((n * 100 / m) as u8)
}

/// The library reports charging as `"Yes"` / `"No"`.
pub fn parse_charging(value: &str) -> bool {
    value == "Yes"
}

pub fn severity(percent: Option<u8>) -> Severity {
    match percent {
        Some(0) => Severity::Critical,
        Some(1..=20) => Severity::Warn,
        _ => Severity::Normal,
    }
}

fn pct(p: Option<u8>) -> String {
    p.map_or_else(|| "—".to_string(), |p| format!("{p}%"))
}

/// Tray icon tooltip text.
pub fn tooltip(batteries: Option<&Batteries>) -> String {
    match batteries {
        Some(b) => format!(
            "Liberty 4 NC — L {} · R {} · Case {}",
            pct(b.left),
            pct(b.right),
            pct(b.case)
        ),
        None => "Liberty 4 NC — Not connected".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_level_converts_steps() {
        assert_eq!(parse_level("4/5"), Some(80));
        assert_eq!(parse_level("0/5"), Some(0));
        assert_eq!(parse_level("5/5"), Some(100));
    }

    #[test]
    fn parse_level_rejects_garbage() {
        for v in ["", "80%", "6/5", "1/0", "a/5"] {
            assert_eq!(parse_level(v), None, "{v}");
        }
    }

    #[test]
    fn parse_charging_yes_only() {
        assert!(parse_charging("Yes"));
        assert!(!parse_charging("No"));
        assert!(!parse_charging(""));
    }

    #[test]
    fn severity_thresholds() {
        assert_eq!(severity(Some(0)), Severity::Critical);
        assert_eq!(severity(Some(20)), Severity::Warn);
        assert_eq!(severity(Some(40)), Severity::Normal);
        assert_eq!(severity(None), Severity::Normal);
    }

    #[test]
    fn tooltip_connected() {
        let b = Batteries { left: Some(80), right: Some(80), case: Some(60), ..Default::default() };
        assert_eq!(tooltip(Some(&b)), "Liberty 4 NC — L 80% · R 80% · Case 60%");
    }

    #[test]
    fn batteries_missing_side_is_none() {
        let b = Batteries { left: None, right: Some(40), case: None, ..Default::default() };
        assert_eq!(tooltip(Some(&b)), "Liberty 4 NC — L — · R 40% · Case —");
    }

    #[test]
    fn tooltip_disconnected() {
        assert_eq!(tooltip(None), "Liberty 4 NC — Not connected");
    }
}
