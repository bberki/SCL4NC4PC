//! Battery values as the headsets report them (0–5 steps) and how they are shown.

/// Battery state of both earbuds and the case. `None` means unknown (e.g. bud in the case).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batteries {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
}

/// The battery state of either kind of headset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    /// Two earbuds and their case.
    Buds(Batteries),
    /// One battery (over-ear).
    Single { level: Option<u8>, charging: bool },
}

impl Default for Battery {
    fn default() -> Self {
        Self::Buds(Batteries::default())
    }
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

/// Tray icon tooltip text, one line per earbud. A part without a level (e.g. a bud that is not connected) is left out,
/// and so is the case: the flyout shows it.
pub fn tooltip(battery: Option<&Battery>) -> String {
    let parts = match battery {
        None => return "Not connected".to_string(),
        Some(Battery::Single { level, .. }) => vec![("", *level)],
        Some(Battery::Buds(b)) => vec![("Left ", b.left), ("Right ", b.right)],
    };
    let known: Vec<String> = parts
        .into_iter()
        .filter_map(|(name, level)| Some(format!("{name}{}%", level?)))
        .collect();
    if known.is_empty() {
        // The levels have not arrived yet.
        "Connected".to_string()
    } else {
        known.join("\n")
    }
}

/// When the two buds lose their link to each other (one is in the closed case), the host bud keeps
/// reporting the other one's last level. `tws` is the library's TwsStatus value
/// ("Connected"/"Disconnected"), `host` its HostDevice value ("Left"/"Right").
pub fn drop_detached_side(mut b: Batteries, tws: Option<&str>, host: Option<&str>) -> Batteries {
    if tws != Some("Disconnected") {
        return b;
    }
    match host {
        Some("Right") => {
            b.left = None;
            b.left_charging = false;
        }
        Some("Left") => {
            b.right = None;
            b.right_charging = false;
        }
        _ => {}
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both(l: u8, r: u8) -> Batteries {
        Batteries {
            left: Some(l),
            right: Some(r),
            case: Some(60),
            left_charging: true,
            right_charging: true,
        }
    }

    #[test]
    fn detached_left_bud_is_unknown() {
        // Lid closed on the left bud: the right bud (host) still reports the left's last level.
        let b = drop_detached_side(both(80, 100), Some("Disconnected"), Some("Right"));
        assert_eq!(b.left, None);
        assert!(!b.left_charging);
        assert_eq!(b.right, Some(100));
        assert!(b.right_charging);
        assert_eq!(b.case, Some(60));
    }

    #[test]
    fn detached_right_bud_is_unknown() {
        let b = drop_detached_side(both(80, 100), Some("Disconnected"), Some("Left"));
        assert_eq!((b.left, b.right), (Some(80), None));
    }

    #[test]
    fn connected_buds_keep_both_sides() {
        assert_eq!(
            drop_detached_side(both(80, 100), Some("Connected"), Some("Right")),
            both(80, 100)
        );
        assert_eq!(drop_detached_side(both(80, 100), None, None), both(80, 100));
        assert_eq!(
            drop_detached_side(both(80, 100), Some("Disconnected"), None),
            both(80, 100)
        );
    }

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
        let b = Batteries {
            left: Some(80),
            right: Some(80),
            case: Some(60),
            ..Default::default()
        };
        assert_eq!(tooltip(Some(&Battery::Buds(b))), "Left 80%\nRight 80%");
    }

    #[test]
    fn tooltip_leaves_out_missing_parts() {
        let b = Batteries {
            left: None,
            right: Some(40),
            case: None,
            ..Default::default()
        };
        assert_eq!(tooltip(Some(&Battery::Buds(b))), "Right 40%");
    }

    #[test]
    fn tooltip_disconnected() {
        assert_eq!(tooltip(None), "Not connected");
    }

    #[test]
    fn tooltip_single_battery() {
        let b = |level| Battery::Single {
            level,
            charging: false,
        };
        assert_eq!(tooltip(Some(&b(Some(80)))), "80%");
        assert_eq!(tooltip(Some(&b(None))), "Connected");
    }
}
