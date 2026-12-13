#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::time::Duration;

use liberty4nc_tray::Flyout;
use liberty4nc_tray::flyout_window::FlyoutWindow;
use liberty4nc_tray::tray::{Tray, TrayEvent};
use slint::ComponentHandle;

fn select_backend() -> anyhow::Result<()> {
    use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .with_winit_window_attributes_hook(|a| a.with_skip_taskbar(true))
        .select()?;
    Ok(())
}

/// `--demo`: fake device state, for checking the look against demo/flyout.html.
fn run_demo() -> anyhow::Result<()> {
    select_backend()?;
    let ui = Flyout::new()?;
    ui.set_left_pct(80);
    ui.set_right_pct(80);
    ui.set_case_pct(60);
    ui.set_volume(45);
    let flyout = FlyoutWindow::new(ui.clone_strong());

    let weak = ui.as_weak();
    ui.on_connect_clicked(move || {
        let ui = weak.unwrap();
        ui.set_state(2);
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1500), move || weak.unwrap().set_state(0));
    });

    let tray = std::rc::Rc::new(Tray::new(false, true, |e| {
        let _ = slint::invoke_from_event_loop(move || on_demo_tray(e));
    })?);
    tray.set_connected(true);
    tray.set_tooltip("Liberty 4 NC — L 80% · R 80% · Case 60%");
    DEMO.with(|d| *d.borrow_mut() = Some((flyout.clone(), tray.clone())));

    let (f, t) = (flyout.clone(), tray.clone());
    ui.on_settings_clicked(move || {
        if let Some(h) = f.hwnd() {
            t.show_menu_for_hwnd(h);
        }
    });
    // Demo keys on the flyout: none; state cycling comes from the tray menu's "More settings".
    flyout.show();
    slint::run_event_loop_until_quit()?;
    Ok(())
}

thread_local! {
    static DEMO: std::cell::RefCell<Option<(FlyoutWindow, std::rc::Rc<Tray>)>> = const { std::cell::RefCell::new(None) };
}

fn on_demo_tray(e: TrayEvent) {
    DEMO.with(|d| {
        let d = d.borrow();
        let Some((flyout, _tray)) = d.as_ref() else { return };
        match e {
            TrayEvent::Toggle => flyout.toggle(),
            // Cycle connection states so every footer can be inspected.
            TrayEvent::MoreSettings => {
                let ui = flyout.ui();
                ui.set_state((ui.get_state() + 1) % 5);
            }
            TrayEvent::ToggleAutostart => {
                let ui = flyout.ui();
                ui.set_left_charging(!ui.get_left_charging());
                ui.set_left_pct(if ui.get_left_pct() == 80 { 20 } else { 80 });
                ui.set_case_pct(if ui.get_case_pct() == 60 { -1 } else { 60 });
            }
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
    run_demo()
}
