use super::app::WM_APP_TRAY;
use super::gfx::Canvas;
use super::util::wide;
use std::ptr::null;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Games = 1,
    Refresh,
    ToggleWidget,
    Settings,
    Exit,
}

pub struct Tray {
    data: NOTIFYICONDATAW,
    tip: String,
}

impl Tray {
    pub fn new(window: HWND) -> Tray {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = window;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = WM_APP_TRAY;
        data.hIcon = Canvas::ball_icon(unsafe { GetSystemMetrics(SM_CXSMICON) });
        let mut tray = Tray { data, tip: String::new() };
        tray.set_tip("NBA Widget");
        tray.add();
        tray
    }

    /// Also needed again whenever Explorer restarts.
    pub fn add(&self) {
        unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) };
    }

    pub fn set_tip(&mut self, tip: &str) {
        if self.tip == tip {
            return;
        }
        self.tip = tip.into();
        let room = self.data.szTip.len() - 1;
        self.data.szTip.fill(0);
        for (target, unit) in self.data.szTip[..room].iter_mut().zip(tip.encode_utf16()) {
            *target = unit;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyIcon(self.data.hIcon);
        }
    }
}

/// Shows the menu at the mouse and waits for a choice.
pub fn show_menu(owner: HWND, widget_visible: bool) -> Option<Command> {
    use Command::*;
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        let add = |command: Command, text: &str, checked: bool| {
            AppendMenuW(menu, if checked { MF_CHECKED } else { MF_STRING }, command as usize, wide(text).as_ptr());
        };
        let line = || AppendMenuW(menu, MF_SEPARATOR, 0, null());
        add(Games, "Tất cả các trận", false);
        add(Refresh, "Làm mới", false);
        line();
        add(ToggleWidget, "Hiện trên taskbar", widget_visible);
        add(Settings, "Cài đặt…", false);
        line();
        add(Exit, "Thoát", false);
        let mut mouse = POINT { x: 0, y: 0 };
        GetCursorPos(&mut mouse);
        // Without this the menu would not close when clicking elsewhere.
        SetForegroundWindow(owner);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, mouse.x, mouse.y, 0, owner, null());
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen
    };
    [Games, Refresh, ToggleWidget, Settings, Exit].into_iter().find(|c| *c as i32 == chosen)
}
