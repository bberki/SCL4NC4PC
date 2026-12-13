//! Liberty 4 NC tray app: library part (testable logic and services).
pub mod battery;
pub mod controller;
pub mod device;
pub mod flyout_window;
pub mod layout;
pub mod low_battery;
pub mod mode;
pub mod state;
pub mod tray;
pub mod win;

slint::include_modules!();
