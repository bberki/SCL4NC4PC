//! Owns the OpenSCQ30 session and the connected earbuds, on the tokio runtime.
//! The UI sends `Command`s; the controller reports `Event`s through `emit`.

use std::sync::Arc;
use std::time::Duration;

use openscq30_lib::OpenSCQ30Session;
use openscq30_lib::connection::ConnectionStatus;
use tokio::sync::{mpsc, watch};

use crate::device::{self, Device, MacAddr6};
use crate::mode::ListeningMode;
use crate::state::Event;
use crate::win::{bluetooth, reconnect};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const PAIRED_POLL: Duration = Duration::from_secs(5);
const AUDIO_NAME: &str = "Liberty 4 NC";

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
    pub fn start(
        rt: &tokio::runtime::Handle,
        emit: impl Fn(Event) + Send + Sync + 'static,
    ) -> Controller {
        let (tx, rx) = mpsc::unbounded_channel();
        rt.spawn(run(rx, Arc::new(emit)));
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
fn offline(radio_on: bool, paused: bool) -> Event {
    if !radio_on {
        Event::BluetoothOff
    } else if paused {
        Event::Paused
    } else {
        Event::Disconnected
    }
}

enum Wake {
    Cmd(Option<Command>),
    Bt(bool),
    Radio(bool),
    Dev(DevEvent),
}

async fn run(mut rx: mpsc::UnboundedReceiver<Command>, emit: Emit) {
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

    let mut paused = false;
    // The last offline state shown while looking for the paired earbuds.
    let mut told: Option<bool> = None;
    let mac = loop {
        // With the radio off Windows can't list paired devices, so don't claim they're unpaired.
        let radio_on = *radio.borrow_and_update();
        if !radio_on {
            if told != Some(false) {
                emit(Event::BluetoothOff);
                told = Some(false);
            }
            tokio::select! {
                r = radio.changed() => if r.is_err() { radio = radio_fallback.clone(); },
                c = rx.recv() => match c {
                    None => return,
                    Some(Command::SetMode(n, _)) => emit(Event::ModeFailed(n)),
                    Some(Command::Release) => paused = true,
                    Some(Command::Reacquire) => paused = false,
                    Some(Command::Connect) => {}
                }
            }
            continue;
        }
        match blocking(bluetooth::find_paired_liberty).await {
            Ok(Ok(Some(e))) => break e.mac,
            Ok(Err(e)) => eprintln!("find paired: {e}"),
            Err(e) => eprintln!("find paired: {e}"),
            Ok(Ok(None)) => {}
        }
        if told != Some(true) {
            emit(Event::NoPairedDevice);
            told = Some(true);
        }
        tokio::select! {
            _ = tokio::time::sleep(PAIRED_POLL) => {}
            r = radio.changed() => if r.is_err() { radio = radio_fallback.clone(); },
            c = rx.recv() => match c {
                None => return,
                Some(Command::SetMode(n, _)) => emit(Event::ModeFailed(n)),
                Some(Command::Release) => paused = true,
                Some(Command::Reacquire) => paused = false,
                Some(Command::Connect) => {}
            }
        }
    };
    if let Err(e) = device::ensure_paired(&session, mac).await {
        eprintln!("ensure paired: {e}");
    }

    // Kept so a dead watcher reads as "not connected" instead of ending the loop.
    let (_bt_fallback_tx, bt_fallback) = watch::channel(false);
    let mut bt = match blocking(move || bluetooth::watch_connected(mac)).await {
        Ok(Ok(rx)) => rx,
        _ => bt_fallback.clone(),
    };

    let mut live: Option<Live> = None;
    let radio_on = *radio.borrow_and_update();
    if radio_on && *bt.borrow_and_update() && !paused {
        live = connect(&session, mac, &mut bt, false, &emit).await;
    } else {
        emit(offline(radio_on, paused));
    }

    loop {
        let wake = tokio::select! {
            c = rx.recv() => Wake::Cmd(c),
            r = bt.changed() => Wake::Bt(r.is_ok()),
            r = radio.changed() => Wake::Radio(r.is_ok()),
            d = device_event(&mut live) => Wake::Dev(d),
        };
        match wake {
            Wake::Cmd(None) => return,
            Wake::Cmd(Some(Command::Connect)) => {
                if !*radio.borrow() {
                    emit(Event::BluetoothOff);
                } else if live.is_none() {
                    live = connect(&session, mac, &mut bt, true, &emit).await;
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
                emit(offline(*radio.borrow(), paused));
            }
            Wake::Cmd(Some(Command::Reacquire)) => {
                paused = false;
                if live.is_none() {
                    if *radio.borrow() && *bt.borrow() {
                        live = connect(&session, mac, &mut bt, false, &emit).await;
                    } else {
                        emit(offline(*radio.borrow(), paused));
                    }
                }
            }
            Wake::Bt(false) => {
                bt = bt_fallback.clone();
            }
            Wake::Bt(true) => {
                let on = *bt.borrow_and_update();
                if !on {
                    // Windows lost the earbuds: let go at once instead of waiting for the
                    // library to notice its data channel is dead.
                    live = None;
                    emit(offline(*radio.borrow(), paused));
                } else if live.is_none() && !paused {
                    live = connect(&session, mac, &mut bt, false, &emit).await;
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
                if live.is_none() {
                    emit(offline(on, paused));
                }
            }
            Wake::Dev(DevEvent::Changed) => {
                if let Some(l) = &live {
                    emit(Event::Changed(device::snapshot(&l.dev)));
                }
            }
            Wake::Dev(DevEvent::Lost) => {
                live = None;
                emit(offline(*radio.borrow(), paused));
            }
        }
    }
}

/// One connection attempt, at most `CONNECT_TIMEOUT` long. `wake_audio` first asks Windows to
/// reconnect the earbuds (the Connect button); automatic attempts only follow Windows.
async fn connect(
    session: &OpenSCQ30Session,
    mac: MacAddr6,
    bt: &mut watch::Receiver<bool>,
    wake_audio: bool,
    emit: &Emit,
) -> Option<Live> {
    emit(Event::ConnectStarted);
    let attempt = async {
        if wake_audio {
            match blocking(|| reconnect::request_audio_reconnect(AUDIO_NAME)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) | Err(e) => eprintln!("audio reconnect: {e}"),
            }
        }
        bt.wait_for(|on| *on).await.map(|_| ())?;
        // Right after Windows connects, the earbuds' data channel may not be ready yet.
        loop {
            match session.connect(mac).await {
                Ok(dev) => return anyhow::Ok(dev),
                Err(e) => {
                    eprintln!("connect: {e}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    };
    match tokio::time::timeout(CONNECT_TIMEOUT, attempt).await {
        Ok(Ok(dev)) => {
            let live = Live {
                changes: dev.watch_for_changes(),
                status: dev.connection_status(),
                dev,
            };
            emit(Event::Connected(device::snapshot(&live.dev)));
            Some(live)
        }
        _ => {
            emit(Event::ConnectFailed);
            None
        }
    }
}
