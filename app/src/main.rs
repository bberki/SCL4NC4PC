#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use liberty4nc_tray::Flyout;
use liberty4nc_tray::battery::{Batteries, Battery, tooltip};
use liberty4nc_tray::controller::{Command, Controller};
use liberty4nc_tray::flyout_window::FlyoutWindow;
use liberty4nc_tray::low_battery::{LowBatteryNotifier, Side};
use liberty4nc_tray::mode::ListeningMode;
use liberty4nc_tray::model::Model;
use liberty4nc_tray::state::{Conn, Event, UiState, flyout_state, reduce};
use liberty4nc_tray::tray::{Parts, Tray, TrayEvent};
#[cfg(feature = "copilot-key")]
use liberty4nc_tray::win::copilot_key;
use liberty4nc_tray::win::single_instance::{self, Acquired};
use liberty4nc_tray::win::{autostart, toast, volume};
use slint::ComponentHandle;

const AUTOSTART_NAME: &str = "Liberty4NCTray";
const INSTANCE_NAME: &str = "SCL4NC4PC.Liberty4NCTray";
const VOLUME_POLL: Duration = Duration::from_millis(500);

fn select_backend() -> anyhow::Result<()> {
    use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        // No drag and drop: it would put the UI thread in an OLE apartment that the
        // audio-endpoint COM calls then could not join.
        .with_winit_window_attributes_hook(|a| a.with_skip_taskbar(true).with_drag_and_drop(false))
        .select()?;
    Ok(())
}

/// The OpenSCQ30 GUI, for "More settings": in `bin\` next to our exe, or next to our exe.
fn openscq30_gui() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [
        dir.join("bin").join("openscq30-gui.exe"),
        dir.join("openscq30-gui.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

struct App {
    ui: Flyout,
    flyout: FlyoutWindow,
    tray: Tray,
    controller: Controller,
    state: RefCell<UiState>,
    notifier: RefCell<LowBatteryNotifier>,
    endpoint: RefCell<Option<volume::EndpointVolume>>,
    volume_timer: slint::Timer,
    mode_seq: Cell<u64>,
    /// "Pause connection" is checked: stay off the earbuds until the user resumes.
    user_paused: Cell<bool>,
    gui: Option<PathBuf>,
    /// Copilot key → Claude. `None` if the hook could not be installed.
    #[cfg(feature = "copilot-key")]
    copilot: Option<copilot_key::Hook>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs `f` with the app on the UI thread. Safe to call from any thread.
fn post(f: impl FnOnce(&Rc<App>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with(|a| a.borrow().clone()) {
            f(&app);
        }
    });
}

fn pct(p: Option<u8>) -> i32 {
    p.map_or(-1, i32::from)
}

/// Shows the levels in the flyout. The values of the other layout read as unknown.
fn set_battery(ui: &Flyout, battery: &Battery) {
    let (buds, single, single_charging) = match *battery {
        Battery::Buds(b) => (b, None, false),
        Battery::Single { level, charging } => (Batteries::default(), level, charging),
    };
    ui.set_left_pct(pct(buds.left));
    ui.set_right_pct(pct(buds.right));
    ui.set_case_pct(pct(buds.case));
    ui.set_left_charging(buds.left_charging);
    ui.set_right_charging(buds.right_charging);
    ui.set_single_pct(pct(single));
    ui.set_single_charging(single_charging);
}

impl App {
    fn apply(&self, e: &Event) {
        if cfg!(debug_assertions) {
            eprintln!("event: {e:?}");
        }
        let s = reduce(&self.state.borrow(), e);
        self.ui.set_over_ear(s.model.over_ear());
        self.ui.set_state(flyout_state(&s.conn));
        if let Some(m) = s.shown_mode {
            self.ui.set_mode_index(m.index());
        }
        match &s.conn {
            Conn::Connected(snap) => self.show_battery(s.model, &snap.battery),
            Conn::Paused => {
                self.tray.set_tooltip("Connection paused");
                self.tray.set_icon(s.model, Parts::OFFLINE);
            }
            Conn::BluetoothOff => {
                self.tray.set_tooltip("Bluetooth is off");
                self.tray.set_icon(s.model, Parts::OFFLINE);
            }
            _ => {
                self.tray.set_tooltip(&tooltip(None));
                self.tray.set_icon(s.model, Parts::OFFLINE);
            }
        }
        *self.state.borrow_mut() = s;
        self.refresh_volume();
    }

    fn show_battery(&self, model: Model, battery: &Battery) {
        set_battery(&self.ui, battery);
        self.tray.set_tooltip(&tooltip(Some(battery)));
        self.tray.set_icon(model, Parts::for_battery(battery));
        let levels = match *battery {
            Battery::Buds(b) => vec![
                (Side::Left, b.left, b.left_charging),
                (Side::Right, b.right, b.right_charging),
            ],
            Battery::Single { level, charging } => vec![(Side::Headset, level, charging)],
        };
        let mut n = self.notifier.borrow_mut();
        for (side, level, charging) in levels {
            if let Some(alert) = n.update(side, level, charging) {
                let (title, body) = alert.text(model);
                if let Err(e) = toast::show(&title, &body) {
                    eprintln!("toast: {e}");
                }
            }
        }
    }

    fn connected(&self) -> bool {
        matches!(self.state.borrow().conn, Conn::Connected(_))
    }

    /// Finds the headset's audio endpoint again and shows its volume. Only while the flyout is open.
    fn refresh_volume(&self) {
        if !self.flyout.is_visible() {
            return;
        }
        let ep = if self.connected() {
            volume::find_endpoint(self.state.borrow().model).unwrap_or_else(|e| {
                eprintln!("volume endpoint: {e}");
                None
            })
        } else {
            None
        };
        self.ui.set_volume_available(ep.is_some());
        if let Some(v) = ep.as_ref().and_then(|ep| ep.get().ok()) {
            self.ui.set_volume(i32::from(v));
        }
        *self.endpoint.borrow_mut() = ep;
    }

    fn poll_volume(&self) {
        if !self.flyout.is_visible() {
            self.volume_timer.stop();
            return;
        }
        let ep = self.endpoint.borrow();
        if let Some(v) = ep.as_ref().and_then(|ep| ep.get().ok()) {
            self.ui.set_volume(i32::from(v));
        }
    }

    fn toggle_flyout(self: &Rc<Self>) {
        self.flyout.toggle();
        if self.flyout.is_visible() {
            self.refresh_volume();
            let weak = Rc::downgrade(self);
            self.volume_timer
                .start(slint::TimerMode::Repeated, VOLUME_POLL, move || {
                    if let Some(app) = weak.upgrade() {
                        app.poll_volume();
                    }
                });
        }
    }

    fn on_tray(self: &Rc<Self>, e: TrayEvent) {
        match e {
            TrayEvent::Toggle => self.toggle_flyout(),
            TrayEvent::MoreSettings => self.open_more_settings(),
            TrayEvent::TogglePause => self.set_paused(!self.user_paused.get()),
            TrayEvent::ToggleAutostart => {
                let on = !autostart::is_enabled(AUTOSTART_NAME).unwrap_or(false);
                let result = std::env::current_exe()
                    .map_err(anyhow::Error::from)
                    .and_then(|exe| autostart::set_enabled(AUTOSTART_NAME, &exe, on));
                if let Err(e) = result {
                    eprintln!("autostart: {e}");
                }
                self.tray
                    .set_autostart_checked(autostart::is_enabled(AUTOSTART_NAME).unwrap_or(false));
            }
            #[cfg(feature = "copilot-key")]
            TrayEvent::ToggleCopilotKey => {
                let on = !copilot_key::is_enabled(AUTOSTART_NAME);
                if let Err(e) = copilot_key::set_enabled(AUTOSTART_NAME, on) {
                    eprintln!("copilot key setting: {e}");
                }
                let on = copilot_key::is_enabled(AUTOSTART_NAME);
                if let Some(h) = &self.copilot {
                    h.set_active(on);
                }
                self.tray.set_copilot_checked(on);
            }
            TrayEvent::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// Hands the earbuds to the OpenSCQ30 GUI and takes them back when it closes.
    fn open_more_settings(&self) {
        let Some(gui) = self.gui.clone() else { return };
        self.flyout.hide();
        self.controller.send(Command::Release);
        std::thread::spawn(move || {
            // Give the controller a moment to let go before the GUI tries to connect.
            std::thread::sleep(Duration::from_millis(500));
            match std::process::Command::new(&gui).spawn() {
                Ok(mut child) => {
                    let _ = child.wait();
                }
                Err(e) => eprintln!("launch {}: {e}", gui.display()),
            }
            // Back on the UI thread: don't resume if the user paused meanwhile.
            post(|app| {
                if !app.user_paused.get() {
                    app.controller.send(Command::Reacquire);
                }
            });
        });
    }

    /// Lets go of the earbuds (so a phone or another app can connect) or takes them back.
    fn set_paused(&self, on: bool) {
        self.user_paused.set(on);
        self.tray.set_pause_checked(on);
        self.controller.send(if on {
            Command::Release
        } else {
            Command::Reacquire
        });
    }

    fn select_mode(&self, index: i32) {
        let Some(m) = ListeningMode::from_index(index) else {
            return;
        };
        let n = self.mode_seq.get() + 1;
        self.mode_seq.set(n);
        self.apply(&Event::ModeClicked(n, m));
        self.controller.send(Command::SetMode(n, m));
    }
}

/// Starts the Copilot key hook and shows the option's state in the tray menu.
#[cfg(feature = "copilot-key")]
fn start_copilot_key(tray: &Tray) -> Option<copilot_key::Hook> {
    let on = copilot_key::is_enabled(AUTOSTART_NAME);
    tray.set_copilot_checked(on);
    copilot_key::Hook::start(on, || {
        if let Err(e) = copilot_key::open_claude() {
            eprintln!("open Claude: {e}");
            post(|_| {
                if let Err(e) = toast::show(
                    "Couldn't open Claude",
                    "Make sure the Claude app is installed.",
                ) {
                    eprintln!("toast: {e}");
                }
            });
        }
    })
    .inspect_err(|e| eprintln!("copilot key hook: {e}"))
    .ok()
}

fn run() -> anyhow::Result<()> {
    // One copy only: a second start opens the running copy's flyout and exits.
    let instance = match single_instance::acquire(INSTANCE_NAME) {
        Ok(Acquired::First(i)) => Some(i),
        Ok(Acquired::Running) => {
            if let Err(e) = single_instance::wake_running(INSTANCE_NAME) {
                eprintln!("wake running copy: {e}");
            }
            return Ok(());
        }
        Err(e) => {
            eprintln!("single instance: {e}");
            None
        }
    };
    select_backend()?;
    if let Err(e) = toast::ensure_registration() {
        eprintln!("toast registration: {e}");
    }
    // Release builds only: a dev build must not register target\debug to start with Windows.
    if !cfg!(debug_assertions) {
        let exe = std::env::current_exe()?;
        let result = autostart::apply_default_once(AUTOSTART_NAME, &exe).and_then(|_| {
            // Keep the Run value pointing at this exe if the app was moved.
            if autostart::is_enabled(AUTOSTART_NAME)? {
                autostart::set_enabled(AUTOSTART_NAME, &exe, true)?;
            }
            Ok(())
        });
        if let Err(e) = result {
            eprintln!("autostart: {e}");
        }
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let ui = Flyout::new()?;
    ui.set_state(1);
    let flyout = FlyoutWindow::new(ui.clone_strong());
    let gui = openscq30_gui();
    let tray = Tray::new(
        autostart::is_enabled(AUTOSTART_NAME).unwrap_or(false),
        gui.is_some(),
        |e| {
            post(move |app| app.on_tray(e));
        },
    )?;
    #[cfg(feature = "copilot-key")]
    let copilot = start_copilot_key(&tray);
    let controller = Controller::start(rt.handle(), AUTOSTART_NAME, |e| {
        post(move |app| app.apply(&e))
    });

    let app = Rc::new(App {
        ui: ui.clone_strong(),
        flyout,
        tray,
        controller,
        state: RefCell::default(),
        notifier: RefCell::default(),
        endpoint: RefCell::default(),
        volume_timer: slint::Timer::default(),
        mode_seq: Cell::new(0),
        user_paused: Cell::new(false),
        gui,
        #[cfg(feature = "copilot-key")]
        copilot,
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    if let Some(i) = &instance {
        i.on_wake(|| {
            post(|app| {
                if !app.flyout.is_visible() {
                    app.toggle_flyout();
                }
            })
        });
    }

    let weak = Rc::downgrade(&app);
    ui.on_mode_selected(move |i| {
        if let Some(app) = weak.upgrade() {
            app.select_mode(i);
        }
    });
    let weak = Rc::downgrade(&app);
    ui.on_volume_changed(move |v| {
        if let Some(app) = weak.upgrade()
            && let Some(ep) = app.endpoint.borrow().as_ref()
            && let Err(e) = ep.set(v.clamp(0, 100) as u8)
        {
            eprintln!("set volume: {e}");
        }
    });
    let weak = Rc::downgrade(&app);
    ui.on_connect_clicked(move || {
        if let Some(app) = weak.upgrade() {
            app.controller.send(Command::Connect);
        }
    });
    let weak = Rc::downgrade(&app);
    ui.on_resume_clicked(move || {
        if let Some(app) = weak.upgrade() {
            app.set_paused(false);
        }
    });
    let weak = Rc::downgrade(&app);
    ui.on_settings_clicked(move || {
        if let Some(app) = weak.upgrade()
            && let Some(h) = app.flyout.hwnd()
        {
            app.tray.show_menu_for_hwnd(h);
        }
    });

    slint::run_event_loop_until_quit()?;
    APP.with(|a| a.borrow_mut().take());
    drop(rt);
    Ok(())
}

/// `--demo`: fake device state, for checking the look against demo/flyout.html.
/// Tray menu: More settings cycles the connection state, Start with Windows swaps battery looks.
fn run_demo() -> anyhow::Result<()> {
    select_backend()?;
    let ui = Flyout::new()?;
    // --q30: the over-ear headset with one battery.
    let (model, battery) = if std::env::args().any(|a| a == "--q30") {
        let b = Battery::Single {
            level: Some(80),
            charging: false,
        };
        (Model::Q30, b)
    } else {
        let b = Battery::Buds(Batteries {
            left: Some(80),
            right: Some(80),
            case: Some(60),
            ..Default::default()
        });
        (Model::Liberty4Nc, b)
    };
    ui.set_over_ear(model.over_ear());
    set_battery(&ui, &battery);
    ui.set_volume(45);
    let flyout = FlyoutWindow::new(ui.clone_strong());
    let tray = Rc::new(Tray::new(false, true, |e| {
        let _ = slint::invoke_from_event_loop(move || on_demo_tray(e));
    })?);
    tray.set_tooltip(&tooltip(Some(&battery)));
    DEMO.with(|d| *d.borrow_mut() = Some((flyout.clone(), tray.clone())));

    let weak = ui.as_weak();
    ui.on_connect_clicked(move || {
        let ui = weak.unwrap();
        ui.set_state(2);
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1500), move || {
            weak.unwrap().set_state(0)
        });
    });
    let (f, t) = (flyout.clone(), tray.clone());
    ui.on_settings_clicked(move || {
        if let Some(h) = f.hwnd() {
            t.show_menu_for_hwnd(h);
        }
    });
    flyout.show();
    // For screenshots: --light, --state N (Flyout state code), --in-case (left bud in the case),
    // --charging (a charging bud and a low one).
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--light") {
        ui.set_dark(false);
        ui.set_accent(slint::Color::from_rgb_u8(0x00, 0x5F, 0xB8));
    }
    if let Some(n) = args
        .iter()
        .position(|a| a == "--state")
        .and_then(|i| args.get(i + 1))
    {
        ui.set_state(n.parse().unwrap_or(0));
    }
    if args.iter().any(|a| a == "--charging") {
        let b = match battery {
            Battery::Single { .. } => Battery::Single {
                level: Some(100),
                charging: true,
            },
            Battery::Buds(b) => Battery::Buds(Batteries {
                left: Some(100),
                right: Some(20),
                left_charging: true,
                ..b
            }),
        };
        set_battery(&ui, &b);
    }
    if args.iter().any(|a| a == "--in-case") {
        ui.set_left_pct(-1);
    }
    let level = |pct: i32| u8::try_from(pct).ok();
    let parts = if ui.get_state() == 0 {
        Parts::connected(&Batteries {
            left: level(ui.get_left_pct()),
            right: level(ui.get_right_pct()),
            ..Default::default()
        })
    } else {
        Parts::OFFLINE
    };
    tray.set_icon(model, parts);
    slint::run_event_loop_until_quit()?;
    Ok(())
}

thread_local! {
    static DEMO: RefCell<Option<(FlyoutWindow, Rc<Tray>)>> = const { RefCell::new(None) };
}

fn on_demo_tray(e: TrayEvent) {
    DEMO.with(|d| {
        let d = d.borrow();
        let Some((flyout, _tray)) = d.as_ref() else {
            return;
        };
        let ui = flyout.ui();
        match e {
            TrayEvent::Toggle => flyout.toggle(),
            TrayEvent::MoreSettings => ui.set_state((ui.get_state() + 1) % 7),
            TrayEvent::TogglePause => ui.set_state(6),
            TrayEvent::ToggleAutostart if ui.get_over_ear() => {
                ui.set_single_charging(!ui.get_single_charging());
                ui.set_single_pct(if ui.get_single_pct() == 80 { 20 } else { 80 });
            }
            TrayEvent::ToggleAutostart => {
                ui.set_left_charging(!ui.get_left_charging());
                ui.set_left_pct(if ui.get_left_pct() == 80 { 20 } else { 80 });
                ui.set_case_pct(if ui.get_case_pct() == 60 { -1 } else { 60 });
            }
            #[cfg(feature = "copilot-key")]
            TrayEvent::ToggleCopilotKey => {}
            TrayEvent::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    });
}

fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--demo") {
        return run_demo();
    }
    run()
}
