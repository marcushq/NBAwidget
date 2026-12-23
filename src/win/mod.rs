mod buttons;
pub mod gfx;
pub mod http;
pub mod panel_window;
pub mod shell;
mod taskbar;
mod tray;
pub mod util;
mod widget;

/// Where the scores are shown, as said to the user.
pub const BAR: &str = "taskbar";
pub const WIDGET_SWITCH: &str = "Đặt widget bên trái taskbar";
pub const AUTOSTART_SWITCH: &str = "Khởi động cùng Windows";
pub const AUTOSTART_FAILED: &str = "Windows không cho đổi mục khởi động.";
