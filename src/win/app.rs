use super::games::{self, GamesWindow, Item};
use super::gfx::{self, Fonts};
use super::logos::Logos;
use super::tray::{self, Command, Tray};
use super::util::*;
use super::widget::{self, Content, Look};
use super::worker::{self, Day, Job, Scores, StandingsResult, WANTED_DAY};
use super::taskbar;
use nbacore::days;
use nbacore::game::{Game, State};
use nbacore::rotator::Rotator;
use nbacore::settings::{Settings, Side};
use nbacore::standings::Standings;
use nbacore::teams;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_SCORES: u32 = WM_APP + 1;
pub const WM_APP_LOGO: u32 = WM_APP + 2;
pub const WM_APP_TRAY: u32 = WM_APP + 3;
pub const WM_APP_DAY: u32 = WM_APP + 4;
pub const WM_APP_STANDINGS: u32 = WM_APP + 5;
const CLASS: &str = "NbaWidget.Taskbar";
const PLACE_TIMER: usize = 1;
const ROTATE_TIMER: usize = 2;
const ROTATE_MS: u32 = 8_000;
const STANDINGS_AGE: Duration = Duration::from_secs(5 * 60);

enum Event {
    PlaceTimer,
    RotateTimer,
    ForegroundChanged,
    ExplorerStarted,
    Resumed,
    Scores(Scores),
    Day(Day),
    Standings(StandingsResult),
    Logo(String),
    Step(isize),
    Command(Command),
    GamesClosedByClickAway(HWND),
    GamesPointer(Option<(i32, i32)>),
    GamesClick(i32, i32),
    GamesScroll(f32),
    GamesKey(VIRTUAL_KEY),
    GamesPaint,
    WidgetHover(bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Games,
    Standings { west: bool },
    Settings,
}

/// A day other than the current one, being looked at in the games window.
struct OtherDay {
    day: u32,
    /// Those of the day before while loading.
    games: Vec<Game>,
    loading: bool,
    error: bool,
}

struct App {
    window: HWND,
    settings: Settings,
    settings_path: PathBuf,
    rotator: Rotator,
    jobs: Sender<Job>,
    logos: Logos,
    fonts: Fonts,
    tray: Tray,
    loaded: bool,
    updated: String,
    error: Option<String>,
    dark: bool,
    look: Option<Look>,
    width: i32,
    /// Right edge in physical pixels; None while hidden.
    right_edge: Option<i32>,
    games: Option<GamesWindow>,
    /// The current NBA day and the days that have games.
    today: Option<u32>,
    calendar: Vec<u32>,
    other_day: Option<OtherDay>,
    page: Page,
    standings: Option<Standings>,
    standings_error: bool,
    standings_requested: Option<Instant>,
    closed_by_click_away: Option<Instant>,
    hover: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static WIDGET_VISIBLE: Cell<bool> = const { Cell::new(true) };
    static EXPLORER_STARTED: Cell<u32> = const { Cell::new(0) };
}

/// Handles an event now, or after the current one: Windows often calls back in the middle of our own calls.
fn dispatch(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
    if BUSY.replace(true) {
        return;
    }
    while let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
        APP.with_borrow_mut(|app| {
            if let Some(app) = app {
                app.handle(event);
                WIDGET_VISIBLE.set(app.settings.widget_visible);
            }
        });
    }
    BUSY.set(false);
}

pub fn run() {
    unsafe {
        CreateMutexW(null(), 1, wide(r"Local\NbaWidget.SingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        gfx::start();
        register_class(CLASS, Some(widget_procedure), null_mut());
        register_class(games::CLASS, Some(games_procedure), null_mut());
        allow_dark_menus();
        EXPLORER_STARTED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

        let window = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wide(CLASS).as_ptr(), wide("NBA Widget").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance(), null());
        if window.is_null() {
            return;
        }
        let folder = |variable: &str| PathBuf::from(std::env::var_os(variable).unwrap_or_default()).join("NbaWidget");
        let settings_path = folder("APPDATA").join("settings.json");
        let settings = Settings::load(&settings_path);
        WIDGET_VISIBLE.set(settings.widget_visible);
        let mut rotator = Rotator::default();
        rotator.set_favorites(&settings.favorite_teams);
        autostart::refresh_path();
        let jobs = worker::start(window);
        APP.set(Some(App {
            window,
            settings,
            settings_path,
            rotator,
            logos: Logos::new(folder("LOCALAPPDATA").join("logos"), jobs.clone()),
            jobs,
            fonts: Fonts::new(taskbar::scale()),
            tray: Tray::new(window),
            loaded: false,
            updated: String::new(),
            error: None,
            dark: system_is_dark(),
            look: None,
            width: 0,
            right_edge: None,
            games: None,
            today: None,
            calendar: vec![],
            other_day: None,
            page: Page::Games,
            standings: None,
            standings_error: false,
            standings_requested: None,
            closed_by_click_away: None,
            hover: false,
        }));

        // Clicking the taskbar raises it above the widget; react at once instead of waiting for the timer.
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(foreground_changed), 0, 0,
            WINEVENT_OUTOFCONTEXT);
        SetTimer(window, PLACE_TIMER, 1_000, None);
        SetTimer(window, ROTATE_TIMER, ROTATE_MS, None);
        dispatch(Event::PlaceTimer);

        let mut message = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        APP.set(None); // removes the tray icon
    }
}

impl App {
    fn handle(&mut self, event: Event) {
        match event {
            Event::PlaceTimer => {
                self.place();
                self.match_taskbar();
            }
            Event::ForegroundChanged => self.place(),
            Event::RotateTimer => {
                self.rotator.auto_advance();
                self.place();
            }
            Event::Step(step) => {
                self.rotator.step(step);
                unsafe { SetTimer(self.window, ROTATE_TIMER, ROTATE_MS, None) }; // start the 8 seconds again
                self.place();
            }
            Event::ExplorerStarted => {
                self.tray.add();
                self.place();
            }
            Event::Resumed => self.request(Job::Refresh),
            Event::Scores(scores) => {
                match scores {
                    Ok(board) => {
                        self.rotator.update(board.games);
                        self.today = board.day;
                        self.calendar = board.calendar;
                        if self.other_day.as_ref().is_some_and(|other| Some(other.day) == self.today) {
                            self.other_day = None; // the day being looked at has just begun
                        }
                        self.refresh_other_day();
                        self.loaded = true;
                        self.error = None;
                        let (time, second) = now();
                        self.updated = format!("{:02}:{:02}:{second:02}", time.hour, time.minute);
                    }
                    Err(error) => self.error = Some(error),
                }
                self.update_tray();
                self.render();
            }
            Event::Day((day, scores)) => {
                if let Some(other) = self.other_day.as_mut().filter(|other| other.day == day) {
                    other.loading = false;
                    other.error = scores.is_err();
                    other.games = scores.map(|board| board.games).unwrap_or_default();
                    other.games.sort_by_key(|game| game.start);
                    self.draw_games();
                }
            }
            Event::Standings(result) => {
                self.standings_error = result.is_err();
                match result {
                    Ok(standings) => self.standings = Some(standings),
                    Err(_) => self.standings_requested = None, // ask again next time
                }
                self.draw_games();
            }
            Event::Logo(url) => {
                self.logos.downloaded(&url);
                self.render();
            }
            Event::Command(command) => self.command(command),
            Event::GamesClosedByClickAway(window) => {
                if self.games.as_ref().is_some_and(|g| g.window == window) {
                    self.closed_by_click_away = Some(Instant::now());
                    self.close_games();
                }
            }
            Event::GamesPointer(at) => {
                let Some(games) = &mut self.games else { return };
                let item = at.and_then(|(x, y)| games.item_at(x, y));
                if item != games.selected {
                    games.selected = item;
                    self.draw_games();
                }
            }
            Event::GamesClick(x, y) => {
                let item = self.games.as_ref().and_then(|g| g.item_at(x, y));
                self.activate(item);
            }
            Event::GamesScroll(amount) => {
                if let Some(games) = &mut self.games {
                    games.scroll_by(amount);
                    self.draw_games();
                }
            }
            Event::GamesKey(key) => {
                let Some(games) = &mut self.games else { return };
                match key {
                    VK_ESCAPE => self.close_games(),
                    VK_RETURN | VK_SPACE => {
                        let item = games.selected;
                        self.activate(item);
                    }
                    VK_LEFT | VK_RIGHT => {
                        let right = key == VK_RIGHT;
                        match self.page {
                            Page::Games => self.activate(Some(if right { Item::Next } else { Item::Previous })),
                            Page::Standings { .. } => self.activate(Some(if right { Item::West } else { Item::East })),
                            Page::Settings => {
                                games.select_next(if right { 1 } else { -1 });
                                self.draw_games();
                            }
                        }
                    }
                    VK_TAB => self.activate(Some(match self.page {
                        Page::Games => Item::StandingsTab,
                        Page::Standings { .. } => Item::Settings,
                        Page::Settings => Item::GamesTab,
                    })),
                    _ => {
                        // The teams in the settings are in rows of six.
                        let step = if self.page == Page::Settings { 6 } else { 1 };
                        games.select_next(if key == VK_UP { -step } else { step });
                        self.draw_games();
                    }
                }
            }
            Event::GamesPaint => {
                if let Some(games) = &self.games {
                    games.paint();
                }
            }
            Event::WidgetHover(hover) => {
                if self.hover != hover {
                    self.hover = hover;
                    self.place();
                }
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Games => self.toggle_games(),
            Command::Refresh => {
                self.request(Job::Refresh);
                self.standings_requested = None;
            }
            Command::ToggleWidget => {
                let widget_visible = !self.settings.widget_visible;
                self.apply(Settings { widget_visible, ..self.settings.clone() });
            }
            Command::Settings => {
                if self.games.is_none() {
                    self.open_games();
                }
                self.activate(Some(Item::Settings));
            }
            Command::Exit => unsafe { PostQuitMessage(0) },
        }
    }

    fn request(&self, job: Job) {
        let _ = self.jobs.send(job); // fails only if the thread is gone, while exiting
    }

    fn apply(&mut self, settings: Settings) {
        if settings == self.settings {
            return;
        }
        self.settings = settings;
        self.rotator.set_favorites(&self.settings.favorite_teams);
        self.render();
        if let Err(error) = self.settings.save(&self.settings_path) {
            message_box(null_mut(), &format!("Không lưu được cài đặt: {error}"));
        }
    }

    fn render(&mut self) {
        self.place();
        self.draw_games();
    }

    fn set_scale(&mut self, scale: f32) {
        if self.fonts.scale != scale {
            self.fonts = Fonts::new(scale);
        }
    }

    /// Puts the widget on top of the taskbar, drawing it only if something changed.
    fn place(&mut self) {
        let slot = if self.settings.widget_visible { taskbar::slot() } else { None };
        let Some(slot) = slot else {
            self.right_edge = None;
            unsafe { ShowWindow(self.window, SW_HIDE) };
            return;
        };
        self.set_scale(slot.scale);

        let content = match self.rotator.current() {
            Some(game) => Content::of(game, self.dark, slot.scale, &mut self.logos),
            None if self.loaded => Content::Message("NBA: không có trận"),
            None if self.error.is_some() => Content::Message("NBA: mất kết nối"),
            None => Content::Message("NBA…"),
        };
        let height = slot.bar.bottom - slot.bar.top;
        let look = Look { height, scale: slot.scale, dark: self.dark, stale: self.error.is_some(), hover: self.hover, content };
        let left = |width: i32| if self.settings.side == Side::Left { slot.bar.left } else { slot.right - width };
        if self.look.as_ref() != Some(&look) {
            let canvas = widget::draw(&look, &self.fonts, &self.logos);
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

    fn match_taskbar(&mut self) {
        let (Some(_), Some(slot)) = (self.right_edge, taskbar::slot()) else { return };
        let dark = taskbar::looks_dark(&taskbar::window_rect(self.window), &slot.bar);
        if dark.is_some_and(|dark| dark != self.dark) {
            self.dark = !self.dark;
            self.logos.clear(); // the other color's logos are no longer needed
            self.render();
        }
    }

    fn toggle_games(&mut self) {
        if self.games.is_some() {
            self.close_games();
            return;
        }
        // Clicking the tray icon first takes focus away, which already closed the list; do not reopen it.
        if self.closed_by_click_away.is_some_and(|at| at.elapsed() < Duration::from_millis(300)) {
            return;
        }
        self.open_games();
    }

    fn open_games(&mut self) {
        let scale = taskbar::scale();
        self.set_scale(scale);
        self.games = Some(GamesWindow::open(self.right_edge.unwrap_or(i32::MAX), scale, system_is_dark()));
        self.draw_games();
        if let Some(games) = &self.games {
            games.show();
        }
    }

    fn close_games(&mut self) {
        if let Some(games) = self.games.take() {
            games.close();
        }
        // Opens on the current games next time, and holds no memory until then.
        self.other_day = None;
        self.page = Page::Games;
    }

    fn draw_games(&mut self) {
        let Some(games) = &mut self.games else { return };
        const LOADING: &str = "Đang tải…";
        const FAILED: &str = "Chưa tải được, sẽ tự thử lại.";
        const FAILED_ONCE: &str = "Chưa tải được. Kiểm tra mạng rồi mở lại.";
        let (page, message, loading, title);
        let day = self.other_day.as_ref().map(|other| other.day).or(self.today);
        let label = day.map(days::label).unwrap_or_default();
        if self.page == Page::Settings {
            page = games::Page::Settings {
                favorites: &self.settings.favorite_teams,
                on_left: self.settings.side == Side::Left,
                autostart: autostart::is_enabled(),
            };
            loading = false;
            message = "";
            title = "Cài đặt NBA Widget".to_string();
        } else if let Page::Standings { west } = self.page {
            let rows = self.standings.as_ref().map_or(&[][..], |s| if west { &s.west } else { &s.east });
            page = games::Page::Standings { rows, west };
            loading = false;
            message = if self.standings_error { FAILED_ONCE } else { LOADING };
            let name = if west { "Tây" } else { "Đông" };
            title = format!("Bảng xếp hạng NBA, miền {name}, {} đội", rows.len());
        } else if let Some(other) = &self.other_day {
            page = games::Page::Games { games: &other.games, pinnable: false };
            loading = other.loading;
            message = if other.error { FAILED_ONCE } else if loading { LOADING } else { "Không có trận nào." };
            title = if loading { format!("Các trận NBA {label}, đang tải") } else { format!("Các trận NBA {label}, {} trận", other.games.len()) };
        } else {
            let games = self.rotator.games();
            page = games::Page::Games { games, pinnable: true };
            loading = false;
            message = if self.loaded { "Hôm nay không có trận nào." } else if self.error.is_some() { FAILED } else { LOADING };
            title = format!("Các trận NBA {label}, {} trận", games.len());
        }
        let status = if self.updated.is_empty() { String::new() } else { format!("Cập nhật {}", self.updated) };
        let can_go = |step| day.is_some_and(|day| days::neighbor(&self.calendar, day, step).is_some());
        let content = games::Content {
            page,
            message,
            title: &title,
            day: &label,
            can_go_back: can_go(-1),
            can_go_forward: can_go(1),
            away_from_today: self.page == Page::Games && self.other_day.is_some(),
            status: if self.error.is_some() { "Mất kết nối" } else { &status },
            loading,
            rotator: &self.rotator,
            dark: system_is_dark(),
        };
        games.draw(&content, &self.fonts, &mut self.logos);
    }

    fn activate(&mut self, item: Option<Item>) {
        match item {
            Some(Item::Game(index)) => {
                self.rotator.toggle_pin(index);
                self.render();
            }
            Some(Item::Previous) => self.browse(-1),
            Some(Item::Next) => self.browse(1),
            Some(Item::Today) => {
                self.other_day = None;
                self.show_from_top();
            }
            Some(Item::GamesTab) => self.open_page(Page::Games),
            Some(Item::StandingsTab) => {
                if self.standings_requested.is_none_or(|at| at.elapsed() > STANDINGS_AGE) {
                    self.standings_requested = Some(Instant::now());
                    self.standings_error = false;
                    self.request(Job::Standings);
                }
                if !matches!(self.page, Page::Standings { .. }) {
                    // Starts with the favorite team's conference.
                    let west = self.settings.favorite_teams.first().is_some_and(|team| teams::is_west(team));
                    self.open_page(Page::Standings { west });
                }
            }
            Some(Item::East) => self.open_page(Page::Standings { west: false }),
            Some(Item::West) => self.open_page(Page::Standings { west: true }),
            Some(Item::Settings) => self.open_page(Page::Settings),
            Some(Item::Team(index)) => {
                let Some((team, _)) = teams::ALL.get(index) else { return };
                let mut settings = self.settings.clone();
                let before = settings.favorite_teams.len();
                settings.favorite_teams.retain(|favorite| favorite != team);
                if settings.favorite_teams.len() == before {
                    settings.favorite_teams.push(team.to_string());
                }
                self.apply(settings);
            }
            Some(Item::SideSwitch) => {
                let side = if self.settings.side == Side::Left { Side::Right } else { Side::Left };
                self.apply(Settings { side, ..self.settings.clone() });
            }
            Some(Item::AutostartSwitch) => {
                if !autostart::set(!autostart::is_enabled()) {
                    message_box(null_mut(), "Windows không cho đổi mục khởi động.");
                }
                self.draw_games();
            }
            None => {}
        }
    }

    fn open_page(&mut self, page: Page) {
        self.page = page;
        self.show_from_top();
    }

    fn show_from_top(&mut self) {
        if let Some(games) = &mut self.games {
            games.scroll_to_top();
        }
        self.draw_games();
    }

    /// Goes to the nearest day with games before (-1) or after (1) the one on screen.
    fn browse(&mut self, step: i32) {
        let Some(from) = self.other_day.as_ref().map(|other| other.day).or(self.today) else { return };
        let Some(day) = days::neighbor(&self.calendar, from, step) else { return };
        if Some(day) == self.today {
            self.other_day = None;
        } else {
            let games = match self.other_day.take() {
                Some(other) => other.games,
                None => self.rotator.games().to_vec(),
            };
            self.other_day = Some(OtherDay { day, games, loading: true, error: false });
            WANTED_DAY.store(day, Relaxed);
            self.request(Job::Day(day));
        }
        self.show_from_top();
    }

    /// Keeps another day's games up to date if some of them are still being played, or if it failed to load.
    fn refresh_other_day(&self) {
        if let Some(other) = &self.other_day {
            let now = unix_now();
            let playing = other.games.iter().any(|g| g.state != State::Finished && g.start <= now);
            if !other.loading && (other.error || playing) {
                self.request(Job::Day(other.day));
            }
        }
    }

    fn update_tray(&mut self) {
        let live = self.rotator.games().iter().filter(|g| g.state == State::Live).count();
        let mut tip = format!("NBA Widget: {live} trận đang đấu\nCập nhật {}", self.updated);
        if let Some(error) = &self.error {
            tip += &format!("\nLỗi: {error}");
        }
        self.tray.set_tip(&tip);
    }
}

unsafe extern "system" fn foreground_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    dispatch(Event::ForegroundChanged);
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
        WM_TIMER => dispatch(if wparam == PLACE_TIMER { Event::PlaceTimer } else { Event::RotateTimer }),
        // SAFETY: only the worker sends these, each with a box it has given up.
        WM_APP_SCORES => dispatch(Event::Scores(*unsafe { Box::from_raw(lparam as *mut Scores) })),
        WM_APP_LOGO => dispatch(Event::Logo(*unsafe { Box::from_raw(lparam as *mut String) })),
        WM_APP_DAY => dispatch(Event::Day(*unsafe { Box::from_raw(lparam as *mut Day) })),
        WM_APP_STANDINGS => dispatch(Event::Standings(*unsafe { Box::from_raw(lparam as *mut StandingsResult) })),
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
            dispatch(Event::WidgetHover(true));
        }
        WM_MOUSELEAVE => dispatch(Event::WidgetHover(false)),
        WM_MOUSEWHEEL => dispatch(Event::Step(if (wparam >> 16) as i16 > 0 { -1 } else { 1 })),
        WM_POWERBROADCAST if wparam as u32 == PBT_APMRESUMEAUTOMATIC => {
            dispatch(Event::Resumed);
            return 1;
        }
        _ if message != 0 && message == EXPLORER_STARTED.get() => dispatch(Event::ExplorerStarted),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

unsafe extern "system" fn games_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            unsafe { ValidateRect(window, null()) };
            dispatch(Event::GamesPaint);
        }
        WM_ERASEBKGND => return 1,
        WM_ACTIVATE if wparam & 0xFFFF == WA_INACTIVE as usize => dispatch(Event::GamesClosedByClickAway(window)),
        WM_MOUSEMOVE => {
            track_leaving(window);
            dispatch(Event::GamesPointer(Some(point(lparam))));
        }
        WM_MOUSELEAVE => dispatch(Event::GamesPointer(None)),
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            dispatch(Event::GamesClick(x, y));
        }
        WM_MOUSEWHEEL => dispatch(Event::GamesScroll((wparam >> 16) as i16 as f32 / -120.0 * 56.0)),
        WM_KEYDOWN if matches!(wparam as u16, VK_ESCAPE | VK_RETURN | VK_SPACE | VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_TAB) => {
            dispatch(Event::GamesKey(wparam as u16));
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}
