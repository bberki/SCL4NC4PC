//! Shows and hides the flyout above the tray, Windows-11-style.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
use slint::{ComponentHandle, PhysicalPosition};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};

use crate::Flyout;
use crate::layout::flyout_position;
use crate::win::theme;

/// A click on the tray icon right after the flyout lost focus to it must not reopen it.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

/// Lives for the whole app; the callbacks it registers keep strong clones of it.
pub struct FlyoutWindow {
    ui: Flyout,
    hidden_at: Rc<Cell<Option<Instant>>>,
    visible: Rc<Cell<bool>>,
    /// Focus-loss only hides a flyout that actually had focus: Windows may refuse focus to a
    /// process that isn't in the foreground, and winit then reports an unfocused window at once.
    had_focus: Rc<Cell<bool>>,
}

impl Clone for FlyoutWindow {
    fn clone(&self) -> Self {
        Self {
            ui: self.ui.clone_strong(),
            hidden_at: self.hidden_at.clone(),
            visible: self.visible.clone(),
            had_focus: self.had_focus.clone(),
        }
    }
}

impl FlyoutWindow {
    pub fn new(ui: Flyout) -> Self {
        let this = Self {
            ui,
            hidden_at: Rc::default(),
            visible: Rc::default(),
            had_focus: Rc::default(),
        };
        let weak = this.clone();
        this.ui.window().on_winit_window_event(move |_, e| {
            match e {
                WindowEvent::Focused(true) => weak.had_focus.set(true),
                WindowEvent::Focused(false) if weak.had_focus.get() => weak.hide(),
                _ => {}
            }
            EventResult::Propagate
        });
        let weak = this.clone();
        this.ui.on_close_requested(move || weak.hide());
        this
    }

    pub fn ui(&self) -> &Flyout {
        &self.ui
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    pub fn toggle(&self) {
        if self.visible.get() {
            self.hide();
        } else if self
            .hidden_at
            .get()
            .is_none_or(|t| t.elapsed() > REOPEN_GUARD)
        {
            self.show();
        }
    }

    pub fn show(&self) {
        let t = theme::current();
        self.ui.set_dark(t.dark);
        self.ui.set_accent(slint::Color::from_rgb_u8(
            t.accent.0, t.accent.1, t.accent.2,
        ));
        self.ui.set_reduce_motion(!animations_enabled());
        self.ui.set_open(false);
        self.had_focus.set(false);
        self.place();
        let _ = self.ui.show();
        self.visible.set(true);
        self.place();
        if let Some(hwnd) = self.hwnd() {
            // SAFETY: hwnd is this window; the attribute value outlives the call.
            unsafe {
                let pref = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    HWND(hwnd as _),
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&raw const pref).cast(),
                    size_of_val(&pref) as u32,
                );
            }
        }
        self.ui.window().with_winit_window(|w| w.focus_window());
        let ui = self.ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(16), move || {
            if let Some(ui) = ui.upgrade() {
                ui.set_open(true);
            }
        });
    }

    pub fn hide(&self) {
        if self.visible.replace(false) {
            self.hidden_at.set(Some(Instant::now()));
            let _ = self.ui.hide();
        }
    }

    fn place(&self) {
        // The window's own size may still be the default before its first layout pass.
        let scale = self.dpi_scale();
        let size = slint::LogicalSize::new(360.0, self.ui.get_content_height()).to_physical(scale);
        let mut rc = RECT::default();
        // SAFETY: SPI_GETWORKAREA writes a RECT to the pointer.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&raw mut rc).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if ok.is_err() {
            return;
        }
        let margin = (12.0 * scale).round() as i32;
        let (x, y) = flyout_position(
            (rc.left, rc.top, rc.right, rc.bottom),
            (size.width as i32, size.height as i32),
            margin,
        );
        self.ui.window().set_position(PhysicalPosition::new(x, y));
    }

    /// Monitor scale from Windows itself: Slint reports 1.0 until the window exists.
    fn dpi_scale(&self) -> f32 {
        use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
        // SAFETY: plain queries; a stale or zero hwnd just yields 0, handled below.
        let dpi = unsafe {
            match self.hwnd() {
                Some(h) => GetDpiForWindow(HWND(h as _)),
                None => GetDpiForSystem(),
            }
        };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    /// The flyout's Win32 window handle, once it has been shown.
    pub fn hwnd(&self) -> Option<isize> {
        let handle = self.ui.window().window_handle();
        match handle.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }
}

fn animations_enabled() -> bool {
    let mut on = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes a BOOL to the pointer.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    on.as_bool()
}
