//! Notification-area icon and its menu.

use crate::battery::{Batteries, Battery};
use crate::model::Model;
use tray_icon::menu::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Toggle,
    MoreSettings,
    TogglePause,
    ToggleAutostart,
    #[cfg(feature = "copilot-key")]
    ToggleCopilotKey,
    Quit,
}

/// Which parts of the icon are drawn at full strength; the others are faded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    left: bool,
    right: bool,
    case: bool,
}

impl Parts {
    /// No connection: everything faded.
    pub const OFFLINE: Parts = Parts {
        left: false,
        right: false,
        case: false,
    };

    /// Connected. Headphones with a single battery are one piece: nothing is faded then.
    pub fn for_battery(b: &Battery) -> Parts {
        match b {
            Battery::Buds(b) => Parts::connected(b),
            Battery::Single { .. } => Parts::connected(&Batteries::default()),
        }
    }

    /// Connected earbuds: a bud without a level (in the case, or out of reach) is faded.
    pub fn connected(b: &Batteries) -> Parts {
        // No level on either side means the levels have not arrived, not that both buds are gone.
        let unknown = b.left.is_none() && b.right.is_none();
        Parts {
            left: unknown || b.left.is_some(),
            right: unknown || b.right.is_some(),
            case: true,
        }
    }
}

/// Opacity of a faded part.
const FADED: u8 = 102;

/// Whether (x, y) is inside a rounded rectangle centred at (cx, cy), `hw`/`hh` half its size.
fn in_rounded_rect((x, y): (f32, f32), (cx, cy): (f32, f32), hw: f32, hh: f32, r: f32) -> bool {
    let dx = ((x - cx).abs() - (hw - r)).max(0.0);
    let dy = ((y - cy).abs() - (hh - r)).max(0.0);
    dx * dx + dy * dy <= r * r
}

/// Two earbuds above their case, `size`×`size` RGBA, drawn in `rgb` with 4× supersampled edges.
fn earbuds_rgba(size: u32, rgb: [u8; 3], parts: Parts) -> Vec<u8> {
    // Shapes defined on a 32×32 grid. Opacity at a point, 0 outside every shape.
    let opacity = |x: f32, y: f32| {
        // The bud on the `side` (-1 left, 1 right): a round head with a stem on its inner edge.
        let bud = |side: f32| {
            (x - (16.0 + side * 6.6)).powi(2) + (y - 5.8).powi(2) <= 25.0
                || in_rounded_rect((x, y), (16.0 + side * 3.7, 8.8), 2.1, 5.8, 1.2)
        };
        // The lower half of a rounded square, with the latch cut out.
        let case = y >= 16.5
            && (x - 16.0).abs().powf(4.2) + (y - 16.0).abs().powf(4.2) <= 15f32.powf(4.2)
            && !in_rounded_rect((x, y), (16.0, 22.7), 5.2, 2.3, 2.3);
        let on = if bud(-1.0) {
            parts.left
        } else if bud(1.0) {
            parts.right
        } else if case {
            parts.case
        } else {
            return 0;
        };
        if on { 255 } else { u32::from(FADED) }
    };
    render(size, rgb, opacity)
}

/// Over-ear headphones: two cups joined by a headband. Same format as `earbuds_rgba`.
fn headphones_rgba(size: u32, rgb: [u8; 3], on: bool) -> Vec<u8> {
    let strength = if on { 255 } else { u32::from(FADED) };
    render(size, rgb, |x, y| {
        let from_middle = (x - 16.0).hypot(y - 15.5);
        let band = if y <= 15.5 {
            (11.4..=14.0).contains(&from_middle)
        } else {
            y <= 17.0 && (11.4..=14.0).contains(&(x - 16.0).abs())
        };
        let cup = |side: f32| in_rounded_rect((x, y), (16.0 + side * 10.4, 22.2), 3.8, 6.8, 3.0);
        if band || cup(-1.0) || cup(1.0) {
            strength
        } else {
            0
        }
    })
}

/// Draws a shape given by its opacity at each point of a 32×32 grid.
fn render(size: u32, rgb: [u8; 3], opacity: impl Fn(f32, f32) -> u32) -> Vec<u8> {
    let scale = 32.0 / size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let mut sum = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f32 + (sx as f32 + 0.5) / 4.0) * scale;
                    let y = (py as f32 + (sy as f32 + 0.5) / 4.0) * scale;
                    sum += opacity(x, y);
                }
            }
            if sum > 0 {
                let i = ((py * size + px) * 4) as usize;
                out[i..i + 3].copy_from_slice(&rgb);
                out[i + 3] = (sum / 16) as u8;
            }
        }
    }
    out
}

fn taskbar_is_light() -> bool {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_u32("SystemUsesLightTheme"))
        .is_ok_and(|v| v == 1)
}

fn icon(model: Model, parts: Parts) -> anyhow::Result<Icon> {
    let rgb = if taskbar_is_light() {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    };
    const SIZE: u32 = 32;
    let rgba = if model.over_ear() {
        headphones_rgba(SIZE, rgb, parts != Parts::OFFLINE)
    } else {
        earbuds_rgba(SIZE, rgb, parts)
    };
    Ok(Icon::from_rgba(rgba, SIZE, SIZE)?)
}

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    pause: CheckMenuItem,
    autostart: CheckMenuItem,
    #[cfg(feature = "copilot-key")]
    copilot: CheckMenuItem,
}

impl Tray {
    /// Must be created on the UI thread (it owns a window that needs that thread's message loop).
    /// `sink` receives every tray and menu event, on whatever thread Windows delivers it.
    pub fn new(
        autostart_on: bool,
        more_settings_available: bool,
        sink: impl Fn(TrayEvent) + Send + Sync + 'static,
    ) -> anyhow::Result<Tray> {
        let more = MenuItem::new("More settings", more_settings_available, None);
        let pause = CheckMenuItem::new("Pause connection", true, false, None);
        let autostart = CheckMenuItem::new("Start with Windows", true, autostart_on, None);
        #[cfg(feature = "copilot-key")]
        let copilot = CheckMenuItem::new("Copilot key opens Claude", true, false, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &more,
            &pause,
            &autostart,
            #[cfg(feature = "copilot-key")]
            &copilot,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;

        let icon = TrayIconBuilder::new()
            .with_icon(icon(Model::default(), Parts::OFFLINE)?)
            .with_tooltip(crate::battery::tooltip(Model::default(), None))
            .with_menu(Box::new(menu.clone()))
            .with_menu_on_left_click(false)
            .build()?;

        let sink = std::sync::Arc::new(sink);
        let tray_sink = sink.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                tray_sink(TrayEvent::Toggle);
            }
        }));
        #[cfg(feature = "copilot-key")]
        let copilot_id = copilot.id().clone();
        let (more_id, pause_id, autostart_id, quit_id) = (
            more.id().clone(),
            pause.id().clone(),
            autostart.id().clone(),
            quit.id().clone(),
        );
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            #[cfg(feature = "copilot-key")]
            if e.id == copilot_id {
                return sink(TrayEvent::ToggleCopilotKey);
            }
            let ev = if e.id == more_id {
                TrayEvent::MoreSettings
            } else if e.id == pause_id {
                TrayEvent::TogglePause
            } else if e.id == autostart_id {
                TrayEvent::ToggleAutostart
            } else if e.id == quit_id {
                TrayEvent::Quit
            } else {
                return;
            };
            sink(ev);
        })));
        Ok(Tray {
            icon,
            menu,
            pause,
            autostart,
            #[cfg(feature = "copilot-key")]
            copilot,
        })
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }

    /// Draws the icon of `model`, with the parts that are not connected faded.
    pub fn set_icon(&self, model: Model, parts: Parts) {
        if let Ok(i) = icon(model, parts) {
            let _ = self.icon.set_icon(Some(i));
        }
    }

    pub fn set_pause_checked(&self, on: bool) {
        self.pause.set_checked(on);
    }

    pub fn set_autostart_checked(&self, on: bool) {
        self.autostart.set_checked(on);
    }

    #[cfg(feature = "copilot-key")]
    pub fn set_copilot_checked(&self, on: bool) {
        self.copilot.set_checked(on);
    }

    /// Shows the same menu at the cursor, owned by `hwnd` (the flyout's window).
    pub fn show_menu_for_hwnd(&self, hwnd: isize) {
        // SAFETY: hwnd is a live window handle on this (the UI) thread.
        unsafe {
            self.menu.show_context_menu_for_hwnd(hwnd, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(img: &[u8], size: u32, x: u32, y: u32) -> u8 {
        img[((y * size + x) * 4 + 3) as usize]
    }

    const ALL: Parts = Parts {
        left: true,
        right: true,
        case: true,
    };

    fn levels(left: Option<u8>, right: Option<u8>) -> Batteries {
        Batteries {
            left,
            right,
            case: Some(60),
            ..Default::default()
        }
    }

    #[test]
    fn icon_shows_two_buds_above_the_case() {
        let img = earbuds_rgba(32, [255, 255, 255], ALL);
        assert_eq!(img.len(), 32 * 32 * 4);
        assert_eq!(alpha(&img, 32, 9, 6), 255); // left bud
        assert_eq!(alpha(&img, 32, 22, 6), 255); // right bud
        assert_eq!(alpha(&img, 32, 6, 22), 255); // case
        assert_eq!(alpha(&img, 32, 16, 8), 0); // gap between the stems
        assert_eq!(alpha(&img, 32, 9, 15), 0); // gap above the case
        assert_eq!(alpha(&img, 32, 16, 22), 0); // latch
    }

    #[test]
    fn headphones_icon_is_two_cups_and_a_band() {
        let img = headphones_rgba(32, [255, 255, 255], true);
        assert_eq!(alpha(&img, 32, 5, 22), 255); // left cup
        assert_eq!(alpha(&img, 32, 26, 22), 255); // right cup
        assert_eq!(alpha(&img, 32, 16, 2), 255); // headband
        assert_eq!(alpha(&img, 32, 16, 16), 0); // between the cups
        let off = headphones_rgba(32, [255, 255, 255], false);
        assert_eq!(alpha(&off, 32, 5, 22), FADED);
        assert_eq!(alpha(&off, 32, 16, 2), FADED);
    }

    #[test]
    fn missing_bud_is_faded() {
        let img = earbuds_rgba(
            32,
            [255, 255, 255],
            Parts {
                right: false,
                ..ALL
            },
        );
        assert_eq!(alpha(&img, 32, 9, 6), 255);
        assert_eq!(alpha(&img, 32, 22, 6), FADED);
        assert_eq!(alpha(&img, 32, 6, 22), 255);
    }

    #[test]
    fn offline_icon_is_faded_everywhere() {
        let img = earbuds_rgba(32, [10, 20, 30], Parts::OFFLINE);
        for (x, y) in [(9, 6), (22, 6), (6, 22)] {
            let i = ((y * 32 + x) * 4) as usize;
            assert_eq!(&img[i..i + 4], &[10, 20, 30, FADED]);
        }
    }

    #[test]
    fn parts_follow_the_connected_buds() {
        assert_eq!(Parts::connected(&levels(Some(80), Some(80))), ALL);
        let left_only = Parts::connected(&levels(Some(80), None));
        assert_eq!(
            left_only,
            Parts {
                right: false,
                ..ALL
            }
        );
        let right_only = Parts::connected(&levels(None, Some(0)));
        assert_eq!(right_only, Parts { left: false, ..ALL });
        // Connected but no levels yet: nothing says a bud is missing.
        assert_eq!(Parts::connected(&levels(None, None)), ALL);
        let single = Battery::Single {
            level: None,
            charging: false,
        };
        assert_eq!(Parts::for_battery(&single), ALL);
    }
}
