use super::util::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The taskbar in physical pixels, and the right edge of the room left of the tray.
#[derive(Clone, Copy)]
pub struct Slot {
    pub bar: RECT,
    pub right: i32,
    pub scale: f32,
}

const NO_RECT: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };

pub fn window_rect(window: HWND) -> RECT {
    let mut rect = NO_RECT;
    unsafe { GetWindowRect(window, &mut rect) };
    rect
}

// Looked up every time because the handle changes when Explorer restarts.
fn find() -> HWND {
    unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) }
}

pub fn scale() -> f32 {
    let taskbar = find();
    let dpi = unsafe { if taskbar.is_null() { GetDpiForSystem() } else { GetDpiForWindow(taskbar) } };
    dpi.max(96) as f32 / 96.0
}

fn monitor_info(window: HWND) -> Option<MONITORINFO> {
    unsafe {
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut info) != 0).then_some(info)
    }
}

pub fn primary_monitor() -> Option<MONITORINFO> {
    monitor_info(null_mut())
}

/// Left and right edges of what other programs show on the taskbar, such as system monitors. They are not among
/// its buttons, but have windows of their own, above the taskbar or inside it.
pub fn other_programs(bar: &RECT) -> Vec<(i32, i32)> {
    struct Search {
        bar: RECT,
        inside: bool,
        explorer: u32,
        found: Vec<(i32, i32)>,
    }
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        unsafe {
            // SAFETY: the caller below passes a search that outlives the call.
            let search = &mut *(search as *mut Search);
            let (r, bar) = (window_rect(window), &search.bar);
            let (width, height, middle) = (r.right - r.left, r.bottom - r.top, (r.top + r.bottom) / 2);
            // Anything wider is a see-through cover that says nothing about where its content is.
            let fits = width >= 8 && width < (bar.right - bar.left) / 2 && height >= 8 && height <= (bar.bottom - bar.top) * 5 / 4
                && middle > bar.top && middle < bar.bottom && r.right > bar.left && r.left < bar.right;
            if !fits || IsWindowVisible(window) == 0 {
                return 1;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            let mut class = [0u16; 64];
            let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..length]);
            let theirs = if owner == std::process::id() || class == "tooltips_class32" {
                false
            } else if search.inside {
                // Some run within Explorer; its own windows have other classes.
                owner != search.explorer || class.starts_with("WindowsForms10") || class.starts_with("HwndWrapper")
            } else {
                let mut cloaked = 0u32;
                DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
                owner != search.explorer && cloaked == 0 && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
            };
            if theirs {
                search.found.push((r.left, r.right));
            }
        }
        1
    }
    let taskbar = find();
    let mut search = Search { bar: *bar, inside: false, explorer: 0, found: vec![] };
    unsafe {
        GetWindowThreadProcessId(taskbar, &mut search.explorer);
        EnumWindows(Some(look), &raw mut search as LPARAM);
        if !taskbar.is_null() {
            search.inside = true;
            EnumChildWindows(taskbar, Some(look), &raw mut search as LPARAM);
        }
    }
    search.found
}

/// None when the widget should be hidden.
pub fn slot() -> Option<Slot> {
    let taskbar = find();
    if taskbar.is_null() {
        return None;
    }
    let bar = window_rect(taskbar);
    let screen = monitor_info(taskbar)?.rcMonitor;
    let height = bar.bottom - bar.top;
    if height <= 0 || height > bar.right - bar.left {
        return None; // vertical taskbar: no room for a line of text
    }
    let visible = bar.bottom.min(screen.bottom) - bar.top.max(screen.top);
    if visible < height / 2 || full_screen_app(&screen) {
        return None; // hidden by itself or covered
    }
    let scale = scale();
    let tray = unsafe { FindWindowExW(taskbar, null_mut(), wide("TrayNotifyWnd").as_ptr(), null()) };
    let tray = if tray.is_null() { NO_RECT } else { window_rect(tray) };
    let right = if tray.left > bar.left && tray.left < bar.right {
        tray.left
    } else {
        bar.right - (220.0 * scale) as i32 // guess, if the tray is not found
    };
    Some(Slot { bar, right, scale })
}

fn full_screen_app(screen: &RECT) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return false;
        }
        let rect = window_rect(window);
        if rect.left > screen.left || rect.top > screen.top || rect.right < screen.right || rect.bottom < screen.bottom {
            return false;
        }
        // The desktop itself also covers the whole screen.
        let mut class = [0u16; 64];
        let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        !matches!(String::from_utf16_lossy(&class[..length]).as_str(), "Progman" | "WorkerW")
    }
}

/// Whether the taskbar looks dark next to the widget, to pick a readable text color. Read from the screen
/// because a transparent taskbar shows the wallpaper, whatever the light or dark setting says.
pub fn looks_dark(widget: &RECT, bar: &RECT) -> Option<bool> {
    let x = if widget.right + 1 < bar.right { widget.right + 1 } else { widget.left - 2 };
    // Between the taskbar's outline and its buttons, which leave a margin of 4 in 48.
    let margin = ((bar.bottom - bar.top) / 18).max(2);
    unsafe {
        let screen = GetDC(null_mut());
        let samples = [bar.top + margin, bar.bottom - 1 - margin].map(|y| GetPixel(screen, x, y));
        ReleaseDC(null_mut(), screen);
        if samples.contains(&CLR_INVALID) {
            return None; // e.g. while the screen is locked
        }
        let brightness = |c: u32| 299 * (c & 0xFF) + 587 * (c >> 8 & 0xFF) + 114 * (c >> 16 & 0xFF);
        Some(brightness(samples[0]) + brightness(samples[1]) < 2 * 140_000)
    }
}
