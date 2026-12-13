//! Liberty 4 NC tray app: library part (testable logic and services).
pub mod battery;
pub mod controller;
pub mod low_battery;
pub mod mode;
pub mod state;
pub mod device;
pub mod flyout_window;
pub mod win;
pub mod layout;
pub mod tray;

slint::include_modules!();
