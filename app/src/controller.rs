//! Owns the OpenSCQ30 session and the connected headset, on the tokio runtime.
//! The UI sends `Command`s; the controller reports `Event`s through `emit`.

use std::sync::Arc;
use std::time::Duration;

use openscq30_lib::OpenSCQ30Session;
use openscq30_lib::connection::ConnectionStatus;
use tokio::sync::{mpsc, watch};

use crate::device::{self, Device};
use crate::mode::ListeningMode;
use crate::select::{Change, Headset, Tracker};
use crate::state::Event;
use crate::win::{bluetooth, last_used, reconnect};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// The user pressed Connect / Try again.
    Connect,
    SetMode(u64, ListeningMode),
    /// Let go of the earbuds (another program wants them) and stop connecting on our own.
    Release,
    /// Undo `Release`.
    Reacquire,
}

#[derive(Clone)]
pub struct Controller {
    tx: mpsc::UnboundedSender<Command>,
}

type Emit = Arc<dyn Fn(Event) + Send + Sync>;

impl Controller {
    /// `app_name` is where the last used headset is remembered.
    pub fn start(
        rt: &tokio::runtime::Handle,
        app_name: &'static str,
        emit: impl Fn(Event) + Send + Sync + 'static,
    ) -> Controller {
        let (tx, rx) = mpsc::unbounded_channel();
        rt.spawn(run(rx, app_name, Arc::new(emit)));
        Controller { tx }
    }

    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> anyhow::Result<T> {
    Ok(tokio::task::spawn_blocking(move || {
        crate::win::com_init();
        f()
    })
    .await?)
}

struct Live {
    dev: Device,
    changes: watch::Receiver<()>,
    status: watch::Receiver<ConnectionStatus>,
}

enum DevEvent {
    Changed,
    Lost,
}

async fn device_event(live: &mut Option<Live>) -> DevEvent {
    let Some(l) = live else {
        return std::future::pending().await;
    };
    tokio::select! {
        r = l.changes.changed() => if r.is_ok() { DevEvent::Changed } else { DevEvent::Lost },
        r = l.status.changed() => {
            if r.is_err() || *l.status.borrow_and_update() == ConnectionStatus::Disconnected {
                DevEvent::Lost
            } else {
                DevEvent::Changed
            }
        }
    }
}

/// What the footer shows while we hold no connection.
fn offline(radio_on: bool, target: Option<Headset>, paused: bool) -> Event {
    if !radio_on {
        // Checked first: with the radio off Windows can't list paired devices.
        Event::BluetoothOff
    } else if target.is_none() {
        Event::NoPairedDevice
    } else if paused {
        Event::Paused
    } else {
        Event::Disconnected
    }
}

enum Wake {
    Cmd(Option<Command>),
    Headsets(bool),
    Radio(bool),
    Dev(DevEvent),
}

async fn watch_headsets() -> anyhow::Result<watch::Receiver<Vec<Headset>>> {
    let mut rx = blocking(bluetooth::watch_headsets).await??;
    // The first scan is news too.
    rx.mark_changed();
    Ok(rx)
}

async fn run(mut rx: mpsc::UnboundedReceiver<Command>, app_name: &'static str, emit: Emit) {
    let db = device::db_path();
    if let Some(dir) = db.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let session = match OpenSCQ30Session::new(db).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("openscq30 session: {e}");
            emit(Event::ConnectFailed);
            return;
        }
    };

    // Kept so a dead radio watcher reads as "on" and never blocks connecting.
    let (_radio_fallback_tx, radio_fallback) = watch::channel(true);
    let mut radio = match blocking(bluetooth::watch_radio).await {
        Ok(Ok(rx)) => rx,
        _ => radio_fallback.clone(),
    };
    // Kept so a dead watcher reads as "nothing new" instead of ending the loop.
    let (_headsets_fallback_tx, headsets_fallback) = watch::channel(Vec::new());
    let mut headsets = watch_headsets().await.unwrap_or_else(|e| {
        eprintln!("watch headsets: {e}");
        let mut rx = headsets_fallback.clone();
        rx.mark_changed();
        rx
    });

    let link = Link {
        session,
        app_name,
        emit: emit.clone(),
    };
    let mut tracker = Tracker::new(last_used::load(app_name));
    let mut paused = false;
    let mut live: Option<Live> = None;

    loop {
        let wake = tokio::select! {
            c = rx.recv() => Wake::Cmd(c),
            r = headsets.changed() => Wake::Headsets(r.is_ok()),
            r = radio.changed() => Wake::Radio(r.is_ok()),
            d = device_event(&mut live) => Wake::Dev(d),
        };
        match wake {
            Wake::Cmd(None) => return,
            Wake::Cmd(Some(Command::Connect)) => {
                if !*radio.borrow() || tracker.target().is_none() {
                    emit(offline(*radio.borrow(), tracker.target(), paused));
                } else if live.is_none() {
                    live = link.connect(&mut tracker, &mut headsets, true).await;
                }
            }
            Wake::Cmd(Some(Command::SetMode(n, m))) => {
                let ok = match &live {
                    Some(l) => device::set_mode(&l.dev, m)
                        .await
                        .map_err(|e| eprintln!("set mode: {e}"))
                        .is_ok(),
                    None => false,
                };
                emit(if ok {
                    Event::ModeDone(n)
                } else {
                    Event::ModeFailed(n)
                });
            }
            Wake::Cmd(Some(Command::Release)) => {
                paused = true;
                live = None;
                emit(offline(*radio.borrow(), tracker.target(), paused));
            }
            Wake::Cmd(Some(Command::Reacquire)) => {
                paused = false;
                if live.is_none() {
                    if *radio.borrow() && tracker.target().is_some_and(|h| h.connected) {
                        live = link.connect(&mut tracker, &mut headsets, false).await;
                    } else {
                        emit(offline(*radio.borrow(), tracker.target(), paused));
                    }
                }
            }
            Wake::Headsets(false) => {
                headsets = headsets_fallback.clone();
            }
            Wake::Headsets(true) => {
                let change = tracker.update(&headsets.borrow_and_update());
                match change {
                    // Nothing was ever found: say so.
                    Change::None if tracker.target().is_none() => {
                        emit(offline(*radio.borrow(), None, paused));
                    }
                    Change::None => {}
                    Change::Switched(h) => {
                        live = None;
                        emit(Event::Selected(h.model));
                        if let Err(e) = device::ensure_paired(&link.session, h.mac, h.model).await {
                            eprintln!("ensure paired: {e}");
                        }
                        if h.connected && *radio.borrow() && !paused {
                            live = link.connect(&mut tracker, &mut headsets, false).await;
                        } else {
                            emit(offline(*radio.borrow(), Some(h), paused));
                        }
                    }
                    Change::Up => {
                        if live.is_none() && !paused {
                            live = link.connect(&mut tracker, &mut headsets, false).await;
                        }
                    }
                    Change::Down => {
                        // Windows lost the headset: let go at once instead of waiting for the
                        // library to notice its data channel is dead.
                        live = None;
                        emit(offline(*radio.borrow(), tracker.target(), paused));
                    }
                }
            }
            Wake::Radio(false) => {
                radio = radio_fallback.clone();
            }
            Wake::Radio(true) => {
                let on = *radio.borrow_and_update();
                if !on {
                    live = None;
                }
                if on && tracker.target().is_none() {
                    // Look again right away; the answer arrives as a `Headsets` wake.
                    match watch_headsets().await {
                        Ok(rx) => headsets = rx,
                        Err(e) => {
                            eprintln!("watch headsets: {e}");
                            emit(offline(on, None, paused));
                        }
                    }
                } else if live.is_none() {
                    emit(offline(on, tracker.target(), paused));
                }
            }
            Wake::Dev(DevEvent::Changed) => {
                if let Some(l) = &live {
                    emit(Event::Changed(device::snapshot(&l.dev)));
                }
            }
            Wake::Dev(DevEvent::Lost) => {
                live = None;
                emit(offline(*radio.borrow(), tracker.target(), paused));
            }
        }
    }
}

struct Link {
    session: OpenSCQ30Session,
    app_name: &'static str,
    emit: Emit,
}

impl Link {
    /// One attempt to connect the followed headset, at most `CONNECT_TIMEOUT` long. `wake_audio`
    /// first asks Windows to reconnect it (the Connect button); automatic attempts only follow
    /// Windows.
    async fn connect(
        &self,
        tracker: &mut Tracker,
        headsets: &mut watch::Receiver<Vec<Headset>>,
        wake_audio: bool,
    ) -> Option<Live> {
        let Headset { model, mac, .. } = tracker.target()?;
        (self.emit)(Event::ConnectStarted);
        let attempt = async {
            if wake_audio {
                match blocking(move || reconnect::request_audio_reconnect(model)).await {
                    Ok(Ok(_)) => {}
                    Ok(Err(e)) | Err(e) => eprintln!("audio reconnect: {e}"),
                }
            }
            headsets
                .wait_for(|l| l.iter().any(|h| h.mac == mac && h.connected))
                .await
                .map(|_| ())?;
            tracker.target_is_up();
            // Right after Windows connects, the data channel may not be ready yet.
            loop {
                match self.session.connect(mac).await {
                    Ok(dev) => return anyhow::Ok(dev),
                    Err(e) => {
                        eprintln!("connect: {e}");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        };
        let result = tokio::time::timeout(CONNECT_TIMEOUT, attempt).await;
        // The wait above may have consumed news about the other headset: look at the list again.
        headsets.mark_changed();
        match result {
            Ok(Ok(dev)) => {
                if let Err(e) = last_used::save(self.app_name, mac) {
                    eprintln!("remember headset: {e}");
                }
                let live = Live {
                    changes: dev.watch_for_changes(),
                    status: dev.connection_status(),
                    dev,
                };
                (self.emit)(Event::Connected(device::snapshot(&live.dev)));
                Some(live)
            }
            _ => {
                (self.emit)(Event::ConnectFailed);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::MacAddr6;
    use crate::model::Model;

    #[test]
    fn offline_reasons() {
        let h = Some(Headset {
            model: Model::Q30,
            mac: MacAddr6::nil(),
            connected: false,
        });
        assert_eq!(offline(false, None, false), Event::BluetoothOff);
        assert_eq!(offline(false, h, true), Event::BluetoothOff);
        assert_eq!(offline(true, None, true), Event::NoPairedDevice);
        assert_eq!(offline(true, h, true), Event::Paused);
        assert_eq!(offline(true, h, false), Event::Disconnected);
    }
}
