//! Decides when to show a low-battery notification.

use crate::model::Model;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    /// The one battery of an over-ear headset.
    Headset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alert {
    pub side: Side,
    pub percent: u8,
}

impl Alert {
    /// Notification title and body.
    pub fn text(&self, model: Model) -> (String, String) {
        let side = match self.side {
            Side::Left => "Left ",
            Side::Right => "Right ",
            Side::Headset => "",
        };
        (
            format!("{} battery low", model.name()),
            format!("{side}{}%", self.percent),
        )
    }
}

/// Alerts at 20% and 0%, once per threshold per battery per discharge cycle.
#[derive(Debug, Default)]
pub struct LowBatteryNotifier {
    /// Lowest threshold already alerted, per side (indexed by `Side`).
    alerted: [Option<u8>; 3],
}

const THRESHOLDS: [u8; 2] = [20, 0];

impl LowBatteryNotifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, side: Side, level: Option<u8>, charging: bool) -> Option<Alert> {
        let slot = &mut self.alerted[side as usize];
        let level = level?;
        if charging {
            *slot = None;
            return None;
        }
        if slot.is_some_and(|t| level > t) {
            *slot = None;
        }
        let threshold = THRESHOLDS.into_iter().filter(|t| level <= *t).min()?;
        if slot.is_some_and(|t| t <= threshold) {
            return None;
        }
        *slot = Some(threshold);
        Some(Alert {
            side,
            percent: level,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifier_fires_once_per_threshold() {
        let mut n = LowBatteryNotifier::new();
        assert!(n.update(Side::Left, Some(40), false).is_none());
        assert_eq!(
            n.update(Side::Left, Some(20), false).map(|a| a.percent),
            Some(20)
        );
        assert!(n.update(Side::Left, Some(20), false).is_none());
        assert_eq!(
            n.update(Side::Left, Some(0), false).map(|a| a.percent),
            Some(0)
        );
        assert!(n.update(Side::Left, Some(0), false).is_none());
    }

    #[test]
    fn notifier_resets_on_charge() {
        let mut n = LowBatteryNotifier::new();
        n.update(Side::Left, Some(20), false);
        n.update(Side::Left, Some(20), true);
        assert!(n.update(Side::Left, Some(20), false).is_some());
    }

    #[test]
    fn notifier_resets_when_level_rises() {
        let mut n = LowBatteryNotifier::new();
        n.update(Side::Right, Some(20), false);
        n.update(Side::Right, Some(40), false);
        assert!(n.update(Side::Right, Some(20), false).is_some());
    }

    #[test]
    fn notifier_silent_while_charging() {
        let mut n = LowBatteryNotifier::new();
        assert!(n.update(Side::Left, Some(20), true).is_none());
    }

    #[test]
    fn notifier_ignores_unknown_level() {
        let mut n = LowBatteryNotifier::new();
        assert!(n.update(Side::Left, None, false).is_none());
    }

    #[test]
    fn notifier_sides_are_independent() {
        let mut n = LowBatteryNotifier::new();
        assert!(n.update(Side::Left, Some(20), false).is_some());
        assert!(n.update(Side::Right, Some(20), false).is_some());
    }

    #[test]
    fn alert_text() {
        assert_eq!(
            Alert {
                side: Side::Left,
                percent: 20
            }
            .text(Model::Liberty4Nc),
            (
                "Liberty 4 NC battery low".to_string(),
                "Left 20%".to_string()
            )
        );
        assert_eq!(
            Alert {
                side: Side::Headset,
                percent: 20
            }
            .text(Model::Q30),
            ("Q30 battery low".to_string(), "20%".to_string())
        );
    }
}
