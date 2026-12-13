//! Windows light/dark mode and accent color.

use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows_registry::CURRENT_USER;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub accent: (u8, u8, u8),
}

pub(crate) const DARK_ACCENT_FALLBACK: (u8, u8, u8) = (0x4C, 0xC2, 0xFF);
pub(crate) const LIGHT_ACCENT_FALLBACK: (u8, u8, u8) = (0x00, 0x5F, 0xB8);

/// The current Windows app theme and the accent shade Windows itself uses for it
/// (AccentLight2 on dark, AccentDark1 on light).
pub fn current() -> Theme {
    let dark = CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_u32("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(true);
    let (kind, fallback) = if dark {
        (UIColorType::AccentLight2, DARK_ACCENT_FALLBACK)
    } else {
        (UIColorType::AccentDark1, LIGHT_ACCENT_FALLBACK)
    };
    let accent = UISettings::new()
        .and_then(|s| s.GetColorValue(kind))
        .map(|c| (c.R, c.G, c.B))
        .unwrap_or(fallback);
    Theme { dark, accent }
}
