//! The window of the panel. What is in it comes from `panel`.

use super::gfx::{Canvas, RectF};
use super::shell::Shell;
use super::taskbar::primary_monitor;
use super::util::{animations_on, instance, wide};
use crate::panel::eased;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = if nbacore::brand::PUBLIC { "BallTaskbar.Games" } else { "NbaWidget.Games" };
/// Distance to the taskbar and the screen's edges.
const GAP: f32 = 12.0;

pub struct PanelWindow {
    window: HWND,
    tooltip: HWND,
    /// Right edge to line up with, in physical pixels.
    anchor_right: i32,
    scale: f32,
}

fn create_tooltip(owner: HWND) -> HWND {
    unsafe {
        let classes = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
        InitCommonControlsEx(&classes);
        // Windows destroys it together with its owner.
        let tooltip = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, null(), WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
            CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, owner, null_mut(), instance(), null());
        SetWindowTheme(tooltip, wide("DarkMode_Explorer").as_ptr(), null());
        tooltip
    }
}

impl PanelWindow {
    pub fn open(shell: &Shell) -> PanelWindow {
        let window = unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wide(CLASS).as_ptr(), null(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), instance(), null())
        };
        PanelWindow { window, tooltip: create_tooltip(window), anchor_right: shell.right_edge(), scale: shell.scale() }
    }

    pub fn id(&self) -> isize {
        self.window as isize
    }

    /// Slides in from the taskbar, unless animations are turned off in Windows.
    pub fn show(&self) {
        let animate = animations_on();
        let mut target = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            GetWindowRect(self.window, &mut target);
            let from_top = primary_monitor().is_some_and(|m| m.rcWork.top > m.rcMonitor.top);
            let distance = 24.0 * self.scale * if from_top { -1.0 } else { 1.0 };
            let move_to = |offset: f32| {
                SetWindowPos(self.window, null_mut(), target.left, target.top + offset as i32, 0, 0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            };
            if animate {
                move_to(distance);
            }
            ShowWindow(self.window, SW_SHOW);
            SetForegroundWindow(self.window);
            if animate {
                let start = Instant::now();
                loop {
                    DwmFlush(); // waits for the next screen refresh, however fast the screen is
                    let left = 1.0 - eased(start);
                    move_to(distance * left);
                    if left == 0.0 {
                        break;
                    }
                }
            }
        }
    }

    pub fn close(self) {
        unsafe { DestroyWindow(self.window) };
    }

    /// What to draw over a see-through background; Windows has none.
    pub fn glass(&self) -> Option<u32> {
        None
    }

    /// The greatest possible height, at 100% scale.
    pub fn room(&self) -> f32 {
        primary_monitor().map_or(0.0, |m| (m.rcWork.bottom - m.rcWork.top) as f32 / self.scale - 2.0 * GAP)
    }

    /// Where the mouse is on the screen.
    pub fn mouse() -> (i32, i32) {
        let mut mouse = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut mouse) };
        (mouse.x, mouse.y)
    }

    pub fn set_title(&self, title: &str) {
        unsafe { SetWindowTextW(self.window, wide(title).as_ptr()) };
    }

    pub fn present(&self, canvas: &Canvas) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, gap) = (monitor.rcWork, (GAP * self.scale) as i32);
        let x = (self.anchor_right.min(work.right - gap) - canvas.width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - canvas.height };
        canvas.present(self.window, x, y, 255);
    }

    /// Shows a text when the mouse rests in an area.
    pub fn set_tooltip(&self, tip: Option<(&RectF, &str)>) {
        unsafe {
            let mut tool: TTTOOLINFOW = std::mem::zeroed();
            tool.cbSize = size_of::<TTTOOLINFOW>() as u32;
            tool.uFlags = TTF_SUBCLASS;
            tool.hwnd = self.window;
            tool.uId = 1;
            SendMessageW(self.tooltip, TTM_DELTOOLW, 0, &tool as *const _ as isize);
            if let Some((r, text)) = tip {
                let s = self.scale;
                tool.rect = RECT {
                    left: (r.X * s) as i32, top: (r.Y * s) as i32,
                    right: ((r.X + r.Width) * s) as i32, bottom: ((r.Y + r.Height) * s) as i32,
                };
                let mut text = wide(text);
                tool.lpszText = text.as_mut_ptr(); // copied by the tooltip
                SendMessageW(self.tooltip, TTM_ADDTOOLW, 0, &tool as *const _ as isize);
            }
        }
    }
}
