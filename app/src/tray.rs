//! Notification-area icon and its menu.

use tray_icon::menu::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Toggle,
    MoreSettings,
    TogglePause,
    ToggleAutostart,
    ToggleCopilotKey,
    Quit,
}

/// A headphones glyph, `size`×`size` RGBA, drawn in `color` with 4× supersampled edges.
pub(crate) fn headphones_rgba(size: u32, color: [u8; 4]) -> Vec<u8> {
    let inside = |x: f32, y: f32| {
        // Shape defined on a 32×32 grid.
        let (cx, cy) = (16.0, 16.0);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        let band = y <= cy && (10.0..=12.5).contains(&d);
        let side =
            (18.0..=22.0).contains(&y) && ((3.5..=6.0).contains(&x) || (26.0..=28.5).contains(&x));
        let cup =
            (18.0..=29.0).contains(&y) && ((3.0..=10.0).contains(&x) || (22.0..=29.0).contains(&x));
        band || side || cup
    };
    let scale = 32.0 / size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f32 + (sx as f32 + 0.5) / 4.0) * scale;
                    let y = (py as f32 + (sy as f32 + 0.5) / 4.0) * scale;
                    hits += u32::from(inside(x, y));
                }
            }
            if hits > 0 {
                let i = ((py * size + px) * 4) as usize;
                out[i..i + 3].copy_from_slice(&color[..3]);
                out[i + 3] = (u32::from(color[3]) * hits / 16) as u8;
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

fn icon(connected: bool) -> anyhow::Result<Icon> {
    let rgb = if taskbar_is_light() {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    };
    let alpha = if connected { 255 } else { 102 };
    const SIZE: u32 = 32;
    Ok(Icon::from_rgba(
        headphones_rgba(SIZE, [rgb[0], rgb[1], rgb[2], alpha]),
        SIZE,
        SIZE,
    )?)
}

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    pause: CheckMenuItem,
    autostart: CheckMenuItem,
    copilot: CheckMenuItem,
}

impl Tray {
    /// Must be created on the UI thread (it owns a window that needs that thread's message loop).
    /// `sink` receives every tray and menu event, on whatever thread Windows delivers it.
    pub fn new(
        autostart_on: bool,
        copilot_on: bool,
        more_settings_available: bool,
        sink: impl Fn(TrayEvent) + Send + Sync + 'static,
    ) -> anyhow::Result<Tray> {
        let more = MenuItem::new("More settings", more_settings_available, None);
        let pause = CheckMenuItem::new("Pause connection", true, false, None);
        let autostart = CheckMenuItem::new("Start with Windows", true, autostart_on, None);
        let copilot = CheckMenuItem::new("Copilot key opens Claude", true, copilot_on, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[
            &more,
            &pause,
            &autostart,
            &copilot,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;

        let icon = TrayIconBuilder::new()
            .with_icon(icon(false)?)
            .with_tooltip(crate::battery::tooltip(None))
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
        let (more_id, pause_id, autostart_id, copilot_id, quit_id) = (
            more.id().clone(),
            pause.id().clone(),
            autostart.id().clone(),
            copilot.id().clone(),
            quit.id().clone(),
        );
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let ev = if e.id == more_id {
                TrayEvent::MoreSettings
            } else if e.id == pause_id {
                TrayEvent::TogglePause
            } else if e.id == autostart_id {
                TrayEvent::ToggleAutostart
            } else if e.id == copilot_id {
                TrayEvent::ToggleCopilotKey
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
            copilot,
        })
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }

    pub fn set_connected(&self, on: bool) {
        if let Ok(i) = icon(on) {
            let _ = self.icon.set_icon(Some(i));
        }
    }

    pub fn set_pause_checked(&self, on: bool) {
        self.pause.set_checked(on);
    }

    pub fn set_autostart_checked(&self, on: bool) {
        self.autostart.set_checked(on);
    }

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

    #[test]
    fn headphones_icon_shape() {
        let img = headphones_rgba(32, [255, 255, 255, 255]);
        assert_eq!(img.len(), 32 * 32 * 4);
        // Headband at the top centre, ear cups low on both sides, empty middle.
        assert!(alpha(&img, 32, 16, 4) > 0);
        assert!(alpha(&img, 32, 6, 24) > 0);
        assert!(alpha(&img, 32, 25, 24) > 0);
        assert_eq!(alpha(&img, 32, 16, 20), 0);
    }

    #[test]
    fn headphones_icon_uses_color() {
        let img = headphones_rgba(32, [10, 20, 30, 100]);
        let i = ((24 * 32 + 6) * 4) as usize;
        assert_eq!(&img[i..i + 3], &[10, 20, 30]);
        assert!(img[i + 3] <= 100);
    }
}
