//! Battery values as the headsets report them (0–5 steps) and how they are shown.

use crate::model::Model;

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

fn pct(p: Option<u8>) -> String {
    p.map_or_else(|| "—".to_string(), |p| format!("{p}%"))
}

/// Tray icon tooltip text.
pub fn tooltip(model: Model, battery: Option<&Battery>) -> String {
    let name = model.name();
    match battery {
        Some(Battery::Single { level, .. }) => format!("{name} — {}", pct(*level)),
        Some(Battery::Buds(b)) => format!(
            "{name} — L {} · R {} · Case {}",
            pct(b.left),
            pct(b.right),
            pct(b.case)
        ),
        None => status_tooltip(model, "Not connected"),
    }
}

/// Tray tooltip for a state without battery levels.
pub fn status_tooltip(model: Model, status: &str) -> String {
    format!("{} — {status}", model.name())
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

    #[test]
    fn status_tooltip_text() {
        assert_eq!(
            status_tooltip(Model::Liberty4Nc, "Bluetooth is off"),
            "Liberty 4 NC \u{2014} Bluetooth is off"
        );
        assert_eq!(
            status_tooltip(Model::Q30, "Connection paused"),
            "Q30 \u{2014} Connection paused"
        );
    }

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
        assert_eq!(
            tooltip(Model::Liberty4Nc, Some(&Battery::Buds(b))),
            "Liberty 4 NC — L 80% · R 80% · Case 60%"
        );
    }

    #[test]
    fn batteries_missing_side_is_none() {
        let b = Batteries {
            left: None,
            right: Some(40),
            case: None,
            ..Default::default()
        };
        assert_eq!(
            tooltip(Model::Liberty4Nc, Some(&Battery::Buds(b))),
            "Liberty 4 NC — L — · R 40% · Case —"
        );
    }

    #[test]
    fn tooltip_disconnected() {
        assert_eq!(
            tooltip(Model::Liberty4Nc, None),
            "Liberty 4 NC — Not connected"
        );
        assert_eq!(tooltip(Model::Q30, None), "Q30 — Not connected");
    }

    #[test]
    fn tooltip_single_battery() {
        let b = |level| Battery::Single {
            level,
            charging: false,
        };
        assert_eq!(tooltip(Model::Q30, Some(&b(Some(80)))), "Q30 — 80%");
        assert_eq!(tooltip(Model::Q30, Some(&b(None))), "Q30 — —");
    }
}
