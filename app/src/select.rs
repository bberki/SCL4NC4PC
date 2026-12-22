//! Which of the paired headsets the app follows.

use macaddr::MacAddr6;

use crate::model::Model;

/// A supported headset paired in Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Headset {
    pub model: Model,
    pub mac: MacAddr6,
    /// Windows has it connected.
    pub connected: bool,
}

/// The current headset while it is connected, else a connected one, else the current one.
/// `current` is the followed headset or, at startup, the last one used.
pub fn pick(paired: &[Headset], current: Option<MacAddr6>) -> Option<Headset> {
    let current = paired.iter().find(|h| Some(h.mac) == current);
    current
        .filter(|h| h.connected)
        .or_else(|| paired.iter().find(|h| h.connected))
        .or(current)
        .or(paired.first())
        .copied()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    None,
    /// Another headset is followed now.
    Switched(Headset),
    /// Windows connected the followed headset.
    Up,
    /// Windows lost the followed headset.
    Down,
}

/// Follows one headset through changes of the paired list.
#[derive(Debug, Default)]
pub struct Tracker {
    last_used: Option<MacAddr6>,
    target: Option<Headset>,
}

impl Tracker {
    pub fn new(last_used: Option<MacAddr6>) -> Self {
        Self {
            last_used,
            target: None,
        }
    }

    pub fn target(&self) -> Option<Headset> {
        self.target
    }

    /// The followed headset was seen connected outside `update`: don't report it as `Up` later.
    pub fn target_is_up(&mut self) {
        if let Some(h) = &mut self.target {
            h.connected = true;
        }
    }

    /// An empty list changes nothing: Windows lists no devices while Bluetooth is off.
    pub fn update(&mut self, paired: &[Headset]) -> Change {
        let current = self.target.map(|h| h.mac).or(self.last_used);
        let Some(next) = pick(paired, current) else {
            return Change::None;
        };
        let old = self.target.replace(next);
        match old {
            Some(old) if old.mac == next.mac => match (old.connected, next.connected) {
                (false, true) => Change::Up,
                (true, false) => Change::Down,
                _ => Change::None,
            },
            _ => Change::Switched(next),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liberty(connected: bool) -> Headset {
        Headset {
            model: Model::Liberty4Nc,
            mac: MacAddr6::new(1, 1, 1, 1, 1, 1),
            connected,
        }
    }

    fn q30(connected: bool) -> Headset {
        Headset {
            model: Model::Q30,
            mac: MacAddr6::new(2, 2, 2, 2, 2, 2),
            connected,
        }
    }

    #[test]
    fn nothing_paired() {
        assert_eq!(pick(&[], None), None);
        let mut t = Tracker::default();
        assert_eq!(t.update(&[]), Change::None);
        assert_eq!(t.target(), None);
    }

    #[test]
    fn starts_with_the_connected_one() {
        let mut t = Tracker::new(Some(liberty(false).mac));
        assert_eq!(
            t.update(&[liberty(false), q30(true)]),
            Change::Switched(q30(true))
        );
    }

    #[test]
    fn starts_with_the_last_used_when_none_is_connected() {
        let mut t = Tracker::new(Some(q30(false).mac));
        assert_eq!(
            t.update(&[liberty(false), q30(false)]),
            Change::Switched(q30(false))
        );
    }

    #[test]
    fn unknown_last_used_falls_back_to_the_first() {
        assert_eq!(
            pick(&[liberty(false)], Some(q30(false).mac)),
            Some(liberty(false))
        );
    }

    #[test]
    fn current_stays_when_both_are_connected() {
        let mut t = Tracker::default();
        t.update(&[liberty(false), q30(true)]);
        assert_eq!(t.update(&[liberty(true), q30(true)]), Change::None);
        assert_eq!(t.target(), Some(q30(true)));
    }

    #[test]
    fn moves_to_the_other_when_current_drops() {
        let mut t = Tracker::default();
        t.update(&[liberty(true), q30(true)]);
        assert_eq!(
            t.update(&[liberty(false), q30(true)]),
            Change::Switched(q30(true))
        );
    }

    #[test]
    fn one_headset_goes_down_and_up() {
        let mut t = Tracker::default();
        t.update(&[liberty(true)]);
        assert_eq!(t.update(&[liberty(false)]), Change::Down);
        assert_eq!(t.update(&[liberty(false)]), Change::None);
        assert_eq!(t.update(&[liberty(true)]), Change::Up);
    }

    #[test]
    fn unchanged_connected_headset_is_no_reason_to_retry() {
        let mut t = Tracker::default();
        t.update(&[liberty(true)]);
        assert_eq!(t.update(&[liberty(true)]), Change::None);
    }

    #[test]
    fn headset_already_seen_up_is_no_reason_to_retry() {
        let mut t = Tracker::default();
        t.update(&[liberty(false)]);
        t.target_is_up();
        assert_eq!(t.update(&[liberty(true)]), Change::None);
        assert_eq!(t.update(&[liberty(false)]), Change::Down);
    }

    #[test]
    fn unpaired_current_gives_way_to_the_other() {
        let mut t = Tracker::new(Some(q30(false).mac));
        t.update(&[liberty(false), q30(false)]);
        assert_eq!(
            t.update(&[liberty(false)]),
            Change::Switched(liberty(false))
        );
    }

    #[test]
    fn empty_list_keeps_the_target() {
        let mut t = Tracker::default();
        t.update(&[q30(false)]);
        assert_eq!(t.update(&[]), Change::None);
        assert_eq!(t.target(), Some(q30(false)));
    }
}
