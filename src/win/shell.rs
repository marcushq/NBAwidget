//! The widget on the taskbar, the icon in the tray and the message loop.

use super::buttons;
use super::gfx;
use super::panel_window;
use super::taskbar;
use super::tray::{self, Tray};
use super::util::*;
use super::widget::{self, Content, Detail, Look};
use crate::app::{self, dispatch, App, Command, Event, Key, Timer, Widget};
use crate::worker::{self, Job};
use nbacore::brand;
use nbacore::hover::Hover;
use nbacore::room;
use nbacore::settings::{Settings, Side};
use std::cell::Cell;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_APP_EVENT: u32 = WM_APP + 1;
pub const WM_APP_TRAY: u32 = WM_APP + 3;
const CLASS: &str = if brand::PUBLIC { "BallTaskbar.Taskbar" } else { "NbaWidget.Taskbar" };
const PLACE_TIMER: usize = 1;
const PANEL_TIMER: usize = 2;
const BUTTONS_TIMER: usize = 3;
const FLASH_TIMER: usize = 4;
const HOVER_TIMER: usize = 5;
/// Opening or closing an app moves the taskbar's buttons; look once their animation is over.
const BUTTONS_MS: u32 = 600;
/// Also look regularly, for changes that move the focus nowhere.
const BUTTONS_AGE: Duration = Duration::from_secs(30);

/// Edges of the taskbar's buttons.
pub type Buttons = Vec<(i32, i32)>;

pub enum ShellEvent {
    PlaceTimer,
    ButtonsTimer,
    Buttons(Buttons),
    ForegroundChanged,
    ExplorerStarted,
    Hover(bool),
    HoverTimer,
}

pub struct Shell {
    window: HWND,
    tray: Tray,
    dark: bool,
    look: Option<Look>,
    width: i32,
    /// Right edge in physical pixels; None while hidden.
    right_edge: Option<i32>,
    under_mouse: bool,
    hover: Hover<()>,
    buttons: Buttons,
    /// Edges of what other programs show on the taskbar.
    others: Buttons,
    /// When and for which taskbar they were asked for.
    buttons_requested: Option<(Instant, i32)>,
}

thread_local! {
    static WIDGET_VISIBLE: Cell<bool> = const { Cell::new(true) };
    static EXPLORER_STARTED: Cell<u32> = const { Cell::new(0) };
}

/// Hands events from the worker's thread to the window's.
#[derive(Clone, Copy)]
pub struct Poster(isize);

impl Poster {
    pub fn post(self, event: Event) {
        let raw = Box::into_raw(Box::new(event));
        unsafe {
            if PostMessageW(self.0 as HWND, WM_APP_EVENT, 0, raw as isize) == 0 {
                drop(Box::from_raw(raw));
            }
        }
    }
}

pub fn run() {
    unsafe {
        CreateMutexW(null(), 1, wide(&format!(r"Local\{}.SingleInstance", brand::ID)).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        gfx::start();
        register_class(CLASS, Some(widget_procedure), null_mut());
        register_class(panel_window::CLASS, Some(panel_procedure), null_mut());
        allow_dark_menus();
        EXPLORER_STARTED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

        let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(CLASS).as_ptr(), wide(brand::NAME).as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance(), null());
        if window.is_null() {
            return;
        }
        let folder = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap_or_default()).join(brand::ID);
        let settings_path = folder("APPDATA").join("settings.json");
        let settings = Settings::load(&settings_path);
        autostart::refresh_path();
        let shell = Shell {
            window,
            tray: Tray::new(window),
            dark: system_is_dark(),
            look: None,
            width: 0,
            right_edge: None,
            under_mouse: false,
            hover: Hover::new(),
            buttons: vec![],
            others: vec![],
            buttons_requested: None,
        };
        let jobs = worker::start(Poster(window as isize));
        app::set(Some(App::new(shell, settings, settings_path, folder("LOCALAPPDATA").join("logos"), jobs)));

        // Clicking the taskbar raises it above the widget; react at once instead of waiting for the timer.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(foreground_changed), 0, 0,
            WINEVENT_OUTOFCONTEXT);
        SetTimer(window, PLACE_TIMER, 1_000, None);
        dispatch(Event::Shell(ShellEvent::PlaceTimer));

        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        app::set(None); // removes the tray icon
    }
}

fn timer_id(timer: Timer) -> usize {
    if timer == Timer::Flash { FLASH_TIMER } else { PANEL_TIMER }
}

impl Shell {
    pub fn scale(&self) -> f32 {
        taskbar::scale()
    }

    /// What the panel lines up with, in physical pixels.
    pub fn right_edge(&self) -> i32 {
        self.right_edge.unwrap_or(i32::MAX)
    }

    pub fn start_timer(&mut self, timer: Timer) {
        unsafe { SetTimer(self.window, timer_id(timer), timer.milliseconds(), None) };
    }

    pub fn stop_timer(&mut self, timer: Timer) {
        unsafe { KillTimer(self.window, timer_id(timer)) };
    }

    pub fn set_tip(&mut self, tip: &str) {
        self.tray.set_tip(tip);
    }

    pub fn quit(&self) {
        unsafe { PostQuitMessage(0) };
    }

    /// The platform's own choice on the settings page.
    pub fn switched(settings: &Settings) -> bool {
        settings.side == Side::Left
    }

    pub fn switch(settings: &mut Settings) {
        settings.side = if settings.side == Side::Left { Side::Right } else { Side::Left };
    }

    /// True if the widget must be placed again.
    pub fn handle(&mut self, event: ShellEvent, _: &Sender<Job>) -> bool {
        match event {
            ShellEvent::PlaceTimer => {
                self.others = taskbar::slot().map_or(vec![], |slot| taskbar::other_programs(&slot.bar));
                self.match_taskbar();
            }
            ShellEvent::ForegroundChanged => unsafe {
                SetTimer(self.window, BUTTONS_TIMER, BUTTONS_MS, None);
            },
            ShellEvent::ButtonsTimer => {
                unsafe { KillTimer(self.window, BUTTONS_TIMER) };
                self.buttons_requested = None;
            }
            ShellEvent::Buttons(buttons) => {
                let changed = self.buttons != buttons;
                self.buttons = buttons;
                return changed;
            }
            ShellEvent::ExplorerStarted => self.tray.add(),
            ShellEvent::HoverTimer => {}
            ShellEvent::Hover(hover) => {
                let changed = self.under_mouse != hover;
                self.under_mouse = hover;
                return changed;
            }
        }
        true
    }

    fn match_taskbar(&mut self) {
        let (Some(_), Some(slot)) = (self.right_edge, taskbar::slot()) else { return };
        if let Some(dark) = taskbar::looks_dark(&taskbar::window_rect(self.window), &slot.bar) {
            self.dark = dark;
        }
    }

    /// Puts the widget on top of the taskbar, drawing it only if something changed.
    pub fn place(&mut self, widget: Widget, jobs: &Sender<Job>) {
        WIDGET_VISIBLE.set(widget.settings.widget_visible);
        let slot = if widget.settings.widget_visible { taskbar::slot() } else { None };
        let Some(slot) = slot else {
            self.right_edge = None;
            unsafe { ShowWindow(self.window, SW_HIDE) };
            return;
        };
        if self.look.as_ref().is_some_and(|look| look.dark != self.dark) {
            widget.logos.clear(); // the other color's logos are no longer needed
        }
        let content = match widget.game {
            Some(game) => Content::of(game, self.dark, slot.scale, widget.logos),
            None => Content::Message(widget.message),
        };
        let height = slot.bar.bottom - slot.bar.top;
        if self.buttons_requested.is_none_or(|(at, right)| at.elapsed() > BUTTONS_AGE || right != slot.right) {
            self.buttons_requested = Some((Instant::now(), slot.right));
            // Explorer may take its time, so this is asked on the worker's thread.
            let poster = Poster(self.window as isize);
            let _ = jobs.send(Job::Run(Box::new(move || {
                buttons::start();
                // Without an answer, the places known so far are the best guess.
                if let Some(buttons) = buttons::find() {
                    poster.post(Event::Shell(ShellEvent::Buttons(buttons)));
                }
            })));
        }
        let at_left = widget.settings.side == Side::Left;
        // On a full taskbar covering something is unavoidable; stay where the user wants it.
        let room = room::find(&[&self.buttons[..], &self.others].concat(), slot.bar.left, slot.right, at_left, (Detail::MINIMUM * slot.scale) as i32);
        let detail = room.map_or(Detail::ScoreOnly, |(from, to)| Detail::for_width((to - from) as f32 / slot.scale));
        let (room_left, room_right) = room.unwrap_or((slot.bar.left, slot.right));
        self.hover.advance(self.under_mouse.then_some(()), Instant::now(), animations_on());
        unsafe {
            if self.hover.active() {
                SetTimer(self.window, HOVER_TIMER, 15, None);
            } else {
                KillTimer(self.window, HOVER_TIMER);
            }
        }
        let look = Look {
            flash: widget.flash, height, detail, scale: slot.scale, dark: self.dark, stale: widget.stale, content,
            hover: (self.hover.level(()) * 100.0) as u8,
        };
        let left = |width: i32| if at_left { room_left } else { room_right - width };
        if self.look.as_ref() != Some(&look) {
            let canvas = widget::draw(&look, widget.fonts, widget.logos);
            self.width = canvas.width;
            // Dimmed while the numbers may be out of date.
            canvas.present(self.window, left(canvas.width), slot.bar.top, if look.stale { 128 } else { 255 });
            unsafe { SetWindowTextW(self.window, wide(&look.content.title()).as_ptr()) };
            self.look = Some(look);
        }
        let x = left(self.width);
        self.right_edge = Some(x + self.width);
        unsafe {
            SetWindowPos(self.window, HWND_TOPMOST, x, slot.bar.top, self.width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

unsafe extern "system" fn foreground_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    dispatch(Event::Shell(ShellEvent::ForegroundChanged));
}

fn open_menu(window: HWND) {
    // Outside of dispatch, so scores keep updating while the menu is open.
    if let Some(command) = tray::show_menu(window, WIDGET_VISIBLE.get()) {
        dispatch(Event::Command(command));
    }
}

/// Asks for one WM_MOUSELEAVE.
fn track_leaving(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0,
    };
    unsafe { TrackMouseEvent(&mut track) };
}

unsafe extern "system" fn widget_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TIMER => dispatch(match wparam {
            PLACE_TIMER => Event::Shell(ShellEvent::PlaceTimer),
            BUTTONS_TIMER => Event::Shell(ShellEvent::ButtonsTimer),
            FLASH_TIMER => Event::Timer(Timer::Flash),
            HOVER_TIMER => Event::Shell(ShellEvent::HoverTimer),
            _ => Event::Timer(Timer::Panel),
        }),
        // SAFETY: only `Poster` sends these, each with a box it has given up.
        WM_APP_EVENT => dispatch(*unsafe { Box::from_raw(lparam as *mut Event) }),
        WM_APP_TRAY => match lparam as u32 {
            WM_LBUTTONUP => dispatch(Event::Command(Command::Games)),
            WM_RBUTTONUP => open_menu(window),
            _ => {}
        },
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_LBUTTONUP => dispatch(Event::Command(Command::Games)),
        WM_RBUTTONUP => open_menu(window),
        WM_MOUSEMOVE => {
            track_leaving(window);
            dispatch(Event::Shell(ShellEvent::Hover(true)));
        }
        WM_MOUSELEAVE => dispatch(Event::Shell(ShellEvent::Hover(false))),
        WM_MOUSEWHEEL => dispatch(Event::Step(if (wparam >> 16) as i16 > 0 { -1 } else { 1 })),
        WM_POWERBROADCAST if wparam as u32 == PBT_APMRESUMEAUTOMATIC => {
            dispatch(Event::Resumed);
            return 1;
        }
        _ if message != 0 && message == EXPLORER_STARTED.get() => dispatch(Event::Shell(ShellEvent::ExplorerStarted)),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

unsafe extern "system" fn panel_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_ACTIVATE if wparam & 0xFFFF == WA_INACTIVE as usize => dispatch(Event::ClickAway(window as isize)),
        WM_MOUSEMOVE => {
            track_leaving(window);
            dispatch(Event::Pointer(Some(point(lparam))));
        }
        WM_MOUSELEAVE => dispatch(Event::Pointer(None)),
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            dispatch(Event::Click(x, y));
        }
        WM_MOUSEWHEEL => dispatch(Event::Scroll((wparam >> 16) as i16 as f32 / -120.0 * 56.0)),
        WM_KEYDOWN => {
            let key = match wparam as u16 {
                VK_ESCAPE => Key::Escape,
                VK_RETURN | VK_SPACE => Key::Enter,
                VK_P => Key::P,
                VK_TAB => Key::Tab,
                VK_LEFT => Key::Left,
                VK_RIGHT => Key::Right,
                VK_UP => Key::Up,
                VK_DOWN => Key::Down,
                _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
            };
            let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key as i32) } < 0;
            dispatch(Event::Key { key, shift: down(VK_SHIFT), control: down(VK_CONTROL) });
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}
