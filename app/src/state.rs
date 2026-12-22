//! What the flyout shows, as a pure function of the events seen so far.

pub use crate::device::Snapshot;
pub use crate::mode::ListeningMode;
use crate::model::Model;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Conn {
    NotPaired,
    #[default]
    Disconnected,
    Connecting,
    Failed,
    BluetoothOff,
    /// The user (or More settings) let go of the earbuds.
    Paused,
    Connected(Snapshot),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiState {
    /// The headset the app follows.
    pub model: Model,
    pub conn: Conn,
    /// The mode the selector shows: the latest click while one is pending, else the device's.
    pub shown_mode: Option<ListeningMode>,
    /// The latest click not yet confirmed by the device, with its request number.
    pub pending_mode: Option<(u64, ListeningMode)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The app follows this headset from now on.
    Selected(Model),
    NoPairedDevice,
    BluetoothOff,
    Paused,
    Disconnected,
    ConnectStarted,
    ConnectFailed,
    Connected(Snapshot),
    Changed(Snapshot),
    ModeClicked(u64, ListeningMode),
    ModeFailed(u64),
    /// The earbuds accepted request `n`.
    ModeDone(u64),
}

pub fn reduce(s: &UiState, e: &Event) -> UiState {
    let offline = |conn| UiState {
        model: s.model,
        conn,
        shown_mode: None,
        pending_mode: None,
    };
    match e {
        Event::Selected(model) => UiState {
            model: *model,
            ..s.clone()
        },
        Event::NoPairedDevice => offline(Conn::NotPaired),
        Event::BluetoothOff => offline(Conn::BluetoothOff),
        Event::Paused => offline(Conn::Paused),
        Event::Disconnected => offline(Conn::Disconnected),
        Event::ConnectStarted => offline(Conn::Connecting),
        Event::ConnectFailed => offline(Conn::Failed),
        Event::Connected(snap) => UiState {
            model: s.model,
            conn: Conn::Connected(*snap),
            shown_mode: snap.mode,
            pending_mode: None,
        },
        Event::Changed(snap) => {
            let pending = s.pending_mode.filter(|&(_, m)| snap.mode != Some(m));
            UiState {
                model: s.model,
                conn: Conn::Connected(*snap),
                shown_mode: pending.map(|(_, m)| m).or(snap.mode),
                pending_mode: pending,
            }
        }
        Event::ModeClicked(n, m) => UiState {
            shown_mode: Some(*m),
            pending_mode: Some((*n, *m)),
            ..s.clone()
        },
        Event::ModeDone(n) => match s.pending_mode {
            Some((p, _)) if p == *n => UiState {
                pending_mode: None,
                ..s.clone()
            },
            _ => s.clone(),
        },
        Event::ModeFailed(n) => match s.pending_mode {
            Some((p, _)) if p == *n => {
                let device = match &s.conn {
                    Conn::Connected(snap) => snap.mode,
                    _ => None,
                };
                UiState {
                    shown_mode: device,
                    pending_mode: None,
                    ..s.clone()
                }
            }
            _ => s.clone(),
        },
    }
}

/// The `state` codes of the Slint `Flyout`.
pub fn flyout_state(c: &Conn) -> i32 {
    match c {
        Conn::Connected(_) => 0,
        Conn::Disconnected => 1,
        Conn::Connecting => 2,
        Conn::Failed => 3,
        Conn::NotPaired => 4,
        Conn::BluetoothOff => 5,
        Conn::Paused => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap_with(m: ListeningMode) -> Snapshot {
        Snapshot {
            mode: Some(m),
            ..Snapshot::default()
        }
    }

    fn connected(m: ListeningMode) -> UiState {
        reduce(&UiState::default(), &Event::Connected(snap_with(m)))
    }

    #[test]
    fn selected_model_outlives_connection_changes() {
        let s = reduce(&UiState::default(), &Event::Selected(Model::Q30));
        for e in [
            Event::ConnectStarted,
            Event::Connected(snap_with(ListeningMode::Normal)),
            Event::Changed(snap_with(ListeningMode::Normal)),
            Event::Disconnected,
        ] {
            assert_eq!(reduce(&s, &e).model, Model::Q30, "{e:?}");
        }
    }

    #[test]
    fn no_paired_device_state() {
        let s = reduce(&UiState::default(), &Event::NoPairedDevice);
        assert_eq!(s.conn, Conn::NotPaired);
        assert_eq!(flyout_state(&s.conn), 4);
    }

    #[test]
    fn connect_error_maps_to_error_state() {
        let s = reduce(&UiState::default(), &Event::ConnectStarted);
        assert_eq!(flyout_state(&s.conn), 2);
        let s = reduce(&s, &Event::ConnectFailed);
        assert_eq!(flyout_state(&s.conn), 3);
    }

    #[test]
    fn mode_click_is_optimistic() {
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::Normal));
        assert_eq!(s.shown_mode, Some(ListeningMode::Normal));
    }

    #[test]
    fn mode_failure_reverts() {
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::Normal));
        let s = reduce(&s, &Event::ModeFailed(1));
        assert_eq!(s.shown_mode, Some(ListeningMode::NoiseCanceling));
    }

    #[test]
    fn stale_mode_failure_does_not_revert() {
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::Normal));
        let s = reduce(&s, &Event::ModeClicked(2, ListeningMode::Transparency));
        let s = reduce(&s, &Event::ModeFailed(1));
        assert_eq!(s.shown_mode, Some(ListeningMode::Transparency));
    }

    #[test]
    fn device_change_updates_mode_when_idle() {
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::Changed(snap_with(ListeningMode::Transparency)));
        assert_eq!(s.shown_mode, Some(ListeningMode::Transparency));
    }

    #[test]
    fn device_change_keeps_pending_click() {
        // The device may echo its old mode before it applies the click.
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::Normal));
        let s = reduce(
            &s,
            &Event::Changed(snap_with(ListeningMode::NoiseCanceling)),
        );
        assert_eq!(s.shown_mode, Some(ListeningMode::Normal));
        // Once the device reports the clicked mode, the click is settled.
        let s = reduce(&s, &Event::Changed(snap_with(ListeningMode::Normal)));
        assert_eq!(s.pending_mode, None);
    }

    #[test]
    fn confirmed_click_does_not_mask_later_device_change() {
        // Clicking the already-selected mode changes nothing, so the device sends no change.
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::NoiseCanceling));
        let s = reduce(&s, &Event::ModeDone(1));
        let s = reduce(&s, &Event::Changed(snap_with(ListeningMode::Transparency)));
        assert_eq!(s.shown_mode, Some(ListeningMode::Transparency));
    }

    #[test]
    fn stale_mode_done_keeps_newer_click() {
        let s = connected(ListeningMode::NoiseCanceling);
        let s = reduce(&s, &Event::ModeClicked(1, ListeningMode::Normal));
        let s = reduce(&s, &Event::ModeClicked(2, ListeningMode::Transparency));
        let s = reduce(&s, &Event::ModeDone(1));
        assert_eq!(s.pending_mode, Some((2, ListeningMode::Transparency)));
    }

    #[test]
    fn bluetooth_off_state() {
        let s = connected(ListeningMode::Normal);
        let s = reduce(&s, &Event::BluetoothOff);
        assert_eq!(s.conn, Conn::BluetoothOff);
        assert_eq!(flyout_state(&s.conn), 5);
        assert_eq!(s.shown_mode, None);
    }

    #[test]
    fn paused_state() {
        let s = connected(ListeningMode::Normal);
        let s = reduce(&s, &Event::Paused);
        assert_eq!(s.conn, Conn::Paused);
        assert_eq!(flyout_state(&s.conn), 6);
        assert_eq!(s.shown_mode, None);
    }

    #[test]
    fn disconnect_clears_mode() {
        let s = connected(ListeningMode::Normal);
        let s = reduce(&s, &Event::Disconnected);
        assert_eq!(flyout_state(&s.conn), 1);
        assert_eq!(s.shown_mode, None);
        assert_eq!(s.pending_mode, None);
    }
}
