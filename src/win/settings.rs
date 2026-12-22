//! The settings window, made of standard controls. Every change applies immediately, so there is no save button.

use super::util::{autostart, instance, wide};
use nbacore::settings::{Settings, Side};
use nbacore::teams;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Settings";
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
const WIDTH: i32 = 556;
const HEIGHT: i32 = 456;
const FIRST_TEAM: usize = 100;
const RIGHT: usize = 200;
const LEFT: usize = 201;
const AUTOSTART: usize = 202;

struct Control {
    window: HWND,
    area: [i32; 4], // at 100% scale
    heading: bool,
}

pub struct SettingsWindow {
    pub window: HWND,
    controls: Vec<Control>,
    fonts: [HFONT; 2],
}

impl SettingsWindow {
    pub fn open(settings: &Settings) -> SettingsWindow {
        unsafe {
            InitCommonControls();
            let window = CreateWindowExW(0, wide(CLASS).as_ptr(), wide("Cài đặt NBA Widget").as_ptr(), STYLE,
                CW_USEDEFAULT, CW_USEDEFAULT, WIDTH, HEIGHT, null_mut(), null_mut(), instance(), null());
            let mut this = SettingsWindow { window, controls: vec![], fonts: [null_mut(); 2] };

            this.add("STATIC", "Đội yêu thích", 0, 0, [24, 14, 500, 24], true);
            this.add("STATIC", "Khi đội yêu thích đang đấu, widget chỉ hiện trận của các đội đó.", 0, 0, [24, 40, 500, 20], false);
            for (i, (abbreviation, name)) in teams::ALL.iter().enumerate() {
                let area = [24 + i as i32 % 3 * 172, 66 + i as i32 / 3 * 23, 168, 21];
                let favorite = settings.favorite_teams.iter().any(|t| t == abbreviation);
                this.button(name, BS_AUTOCHECKBOX, FIRST_TEAM + i, area, favorite);
            }
            this.add("STATIC", "Vị trí trên taskbar", 0, 0, [24, 308, 500, 24], true);
            let group = BS_AUTORADIOBUTTON | WS_GROUP as i32;
            this.button("Bên phải, cạnh đồng hồ", group, RIGHT, [24, 334, 500, 21], settings.side == Side::Right);
            this.button("Bên trái (hợp với Windows 11 có nút Start ở giữa)", BS_AUTORADIOBUTTON, LEFT,
                [24, 357, 500, 21], settings.side == Side::Left);
            this.add("STATIC", "Khởi động", WS_GROUP, 0, [24, 392, 500, 24], true);
            this.button("Chạy cùng Windows", BS_AUTOCHECKBOX, AUTOSTART, [24, 418, 500, 21], autostart::is_enabled());
            this.layout(None);
            this
        }
    }

    fn add(&mut self, class: &str, text: &str, style: u32, id: usize, area: [i32; 4], heading: bool) -> HWND {
        let window = unsafe {
            CreateWindowExW(0, wide(class).as_ptr(), wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style,
                0, 0, 0, 0, self.window, id as HMENU, instance(), null())
        };
        self.controls.push(Control { window, area, heading });
        window
    }

    fn button(&mut self, text: &str, style: i32, id: usize, area: [i32; 4], checked: bool) {
        let window = self.add("BUTTON", text, style as u32 | WS_TABSTOP, id, area, false);
        unsafe { SendMessageW(window, BM_SETCHECK, checked as usize, 0) };
    }

    /// Sizes everything for the display the window is on. `at`: position to keep, else the screen's center.
    pub fn layout(&mut self, at: Option<(i32, i32)>) {
        unsafe {
            let dpi = GetDpiForWindow(self.window).max(96);
            let scaled = |value: i32| value * dpi as i32 / 96;
            let font = |size: i32, weight: i32| {
                CreateFontW(-scaled(size), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0,
                    wide("Segoe UI").as_ptr())
            };
            let fonts = [font(12, 400), font(15, 600)];
            for control in &self.controls {
                let [x, y, width, height] = control.area.map(scaled);
                SendMessageW(control.window, WM_SETFONT, fonts[control.heading as usize] as usize, 1);
                SetWindowPos(control.window, null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            self.delete_fonts();
            self.fonts = fonts;

            let mut frame = RECT { left: 0, top: 0, right: scaled(WIDTH), bottom: scaled(HEIGHT) };
            AdjustWindowRectExForDpi(&mut frame, STYLE, 0, 0, dpi);
            let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
            let (x, y) = at.unwrap_or_else(|| {
                ((GetSystemMetrics(SM_CXSCREEN) - width) / 2, (GetSystemMetrics(SM_CYSCREEN) - height).max(0) / 2)
            });
            SetWindowPos(self.window, null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn show(&self) {
        unsafe {
            ShowWindow(self.window, SW_SHOWNORMAL);
            SetForegroundWindow(self.window);
        }
    }

    /// Applies a click on the control with this id. False if Windows refused the change.
    pub fn clicked(&self, id: usize, settings: &mut Settings) -> bool {
        let checked = unsafe {
            let control = GetDlgItem(self.window, id as i32);
            SendMessageW(control, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
        };
        match id {
            RIGHT => settings.side = Side::Right,
            LEFT => settings.side = Side::Left,
            AUTOSTART => {
                if !autostart::set(checked) {
                    let actual = autostart::is_enabled() as usize;
                    unsafe { SendMessageW(GetDlgItem(self.window, id as i32), BM_SETCHECK, actual, 0) };
                    return actual == checked as usize;
                }
            }
            _ => {
                if let Some((team, _)) = id.checked_sub(FIRST_TEAM).and_then(|i| teams::ALL.get(i)) {
                    settings.favorite_teams.retain(|t| t != team);
                    if checked {
                        settings.favorite_teams.push(team.to_string());
                    }
                }
            }
        }
        true
    }

    fn delete_fonts(&self) {
        for font in self.fonts {
            if !font.is_null() {
                unsafe { DeleteObject(font) };
            }
        }
    }

    pub fn close(self) {
        unsafe { DestroyWindow(self.window) };
        self.delete_fonts();
    }
}
