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

enum Wake {
    Cmd(Option<Command>),
    Bt(bool),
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

    let mut paused = false;
    let mut told_unpaired = false;
    let mac = loop {
        match blocking(bluetooth::find_paired_liberty).await {
            Ok(Ok(Some(e))) => break e.mac,
            Ok(Err(e)) => eprintln!("find paired: {e}"),
            Err(e) => eprintln!("find paired: {e}"),
            Ok(Ok(None)) => {}
        }
        if !told_unpaired {
            emit(Event::NoPairedDevice);
            told_unpaired = true;
        }
        tokio::select! {
            _ = tokio::time::sleep(PAIRED_POLL) => {}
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
    if *bt.borrow_and_update() && !paused {
        live = connect(&session, mac, &mut bt, false, &emit).await;
    } else {
        emit(Event::Disconnected);
    }

    loop {
        let wake = tokio::select! {
            c = rx.recv() => Wake::Cmd(c),
            r = bt.changed() => Wake::Bt(r.is_ok()),
            d = device_event(&mut live) => Wake::Dev(d),
        };
        match wake {
            Wake::Cmd(None) => return,
            Wake::Cmd(Some(Command::Connect)) => {
                if live.is_none() {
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
                emit(Event::Disconnected);
            }
            Wake::Cmd(Some(Command::Reacquire)) => {
                paused = false;
                if live.is_none() && *bt.borrow() {
                    live = connect(&session, mac, &mut bt, false, &emit).await;
                }
            }
            Wake::Bt(false) => {
                bt = bt_fallback.clone();
            }
            Wake::Bt(true) => {
                let on = *bt.borrow_and_update();
                if live.is_none() {
                    if on && !paused {
                        live = connect(&session, mac, &mut bt, false, &emit).await;
                    } else if !on {
                        emit(Event::Disconnected);
                    }
                }
            }
            Wake::Dev(DevEvent::Changed) => {
                if let Some(l) = &live {
                    emit(Event::Changed(device::snapshot(&l.dev)));
                }
            }
            Wake::Dev(DevEvent::Lost) => {
                live = None;
                emit(Event::Disconnected);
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
