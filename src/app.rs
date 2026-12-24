//! What the program knows and does, the same on every platform.

use crate::logos::Logos;
use crate::panel::{self, Item, Loaded, Panel, Tab};
use crate::platform::gfx::Fonts;
use crate::platform::shell::{Shell, ShellEvent};
use crate::platform::util::*;
use crate::platform::AUTOSTART_FAILED;
use crate::worker::{Day, DetailsResult, Job, Next, Scores, StandingsResult, WANTED_DAY};
use nbacore::brand;
use nbacore::days;
use nbacore::details::Details;
use nbacore::flash::Flashes;
use nbacore::game::{Game, LocalTime, State};
use nbacore::settings::Settings;
use nbacore::slate::Slate;
use nbacore::standings::Standings;
use nbacore::teams;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const STANDINGS_AGE: Duration = Duration::from_secs(5 * 60);
/// The box score of a live game is a large download.
const DETAILS_AGE: Duration = Duration::from_secs(30);
const NEXT_AGE: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Copy, PartialEq)]
pub enum Timer {
    /// While a new score is lit up.
    Flash,
    /// While cards in the panel grow or shrink.
    Panel,
}

impl Timer {
    pub fn milliseconds(self) -> u32 {
        if self == Timer::Flash { 50 } else { 15 }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Games = 1,
    Refresh,
    #[cfg(windows)]
    ToggleWidget,
    Settings,
    Exit,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Escape,
    Enter,
    P,
    Tab,
    Left,
    Right,
    Up,
    Down,
}

pub enum Event {
    /// Something that only concerns the place where the scores are shown.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Shell(ShellEvent),
    Timer(Timer),
    Resumed,
    Scores(Scores),
    Day(Day),
    Standings(StandingsResult),
    Details(DetailsResult),
    Next(Next),
    Logo(String),
    #[cfg(windows)]
    Step(isize),
    Command(Command),
    /// The panel with this id has lost the focus.
    ClickAway(isize),
    Pointer(Option<(i32, i32)>),
    Click(i32, i32),
    Scroll(f32),
    Key { key: Key, shift: bool, control: bool },
}

/// What the taskbar or menu bar shows.
pub struct Widget<'a> {
    pub game: Option<&'a Game>,
    /// Instead of a game.
    pub message: &'static str,
    /// The scores are old.
    pub stale: bool,
    /// How brightly the away and home score are lit up, from 0 to 100.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub flash: [u8; 2],
    pub settings: &'a Settings,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fonts: &'a Fonts,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub logos: &'a mut Logos,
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
    games: Vec<Game>,
    loading: bool,
    error: bool,
}

pub struct App {
    shell: Shell,
    settings: Settings,
    settings_path: PathBuf,
    slate: Slate,
    jobs: Sender<Job>,
    logos: Logos,
    fonts: Fonts,
    loaded: bool,
    updated: String,
    error: Option<String>,
    games: Option<Panel>,
    /// The current NBA day and the days that have games.
    today: Option<u32>,
    calendar: Vec<u32>,
    other_day: Option<OtherDay>,
    page: Page,
    /// The id of the game whose details are shown.
    opened: Option<String>,
    tab: Tab,
    /// Of the game with this id, and when they were asked for.
    details: Loaded<Details>,
    details_of: Option<(String, Instant)>,
    /// The next game of the first followed team, for days on which it does not play.
    next: Option<Game>,
    next_requested: Option<(String, Instant)>,
    flashes: Flashes,
    standings: Option<Standings>,
    standings_error: bool,
    standings_updated: String,
    standings_requested: Option<Instant>,
    closed_by_click_away: Option<Instant>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Handles an event now, or after the current one: the system often calls back in the middle of our own calls.
pub fn dispatch(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push_back(event));
    if BUSY.replace(true) {
        return;
    }
    while let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
        APP.with_borrow_mut(|app| {
            if let Some(app) = app {
                app.handle(event);
            }
        });
    }
    BUSY.set(false);
}

/// Hands the program over to `dispatch`, or ends it.
pub fn set(app: Option<App>) {
    APP.set(app);
}

impl App {
    pub fn new(shell: Shell, settings: Settings, settings_path: PathBuf, logo_folder: PathBuf, jobs: Sender<Job>) -> App {
        let mut slate = Slate::default();
        slate.follow(&settings.favorite_teams);
        App {
            fonts: Fonts::new(shell.scale()),
            shell,
            settings,
            settings_path,
            slate,
            logos: Logos::new(logo_folder, jobs.clone()),
            jobs,
            loaded: false,
            updated: String::new(),
            error: None,
            games: None,
            today: None,
            calendar: vec![],
            other_day: None,
            page: Page::Games,
            opened: None,
            tab: Tab::Summary,
            details: Loaded::Loading,
            details_of: None,
            next: None,
            next_requested: None,
            flashes: Flashes::default(),
            standings: None,
            standings_error: false,
            standings_updated: String::new(),
            standings_requested: None,
            closed_by_click_away: None,
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Shell(event) => {
                if self.shell.handle(event, &self.jobs) {
                    self.place();
                }
            }
            Event::Timer(Timer::Flash) => {
                if !self.flashes.active(Instant::now()) {
                    self.shell.stop_timer(Timer::Flash);
                }
                self.render();
            }
            Event::Timer(Timer::Panel) => {
                self.draw_games();
                if !self.games.as_ref().is_some_and(Panel::animating) {
                    self.shell.stop_timer(Timer::Panel);
                }
            }
            #[cfg(windows)]
            Event::Step(step) => {
                self.slate.step(step);
                self.render();
            }
            Event::Resumed => self.request(Job::Refresh),
            Event::Scores(scores) => {
                match scores {
                    Ok(board) => {
                        self.flashes.update(self.slate.games(), &board.games, Instant::now());
                        if self.flashes.active(Instant::now()) {
                            self.shell.start_timer(Timer::Flash);
                        }
                        self.slate.update(board.games);
                        self.today = board.day;
                        self.calendar = board.calendar;
                        if self.other_day.as_ref().is_some_and(|other| Some(other.day) == self.today) {
                            self.other_day = None; // the day being looked at has just begun
                        }
                        self.refresh_other_day();
                        self.loaded = true;
                        self.error = None;
                        let (time, _) = now();
                        self.updated = format!("{:02}:{:02}", time.hour, time.minute);
                        self.request_next();
                        self.request_details();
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
                    self.slate.sort_games(&mut other.games);
                    self.request_details();
                    self.draw_games();
                }
            }
            Event::Standings(result) => {
                self.standings_error = result.is_err();
                match result {
                    Ok(standings) => {
                        self.standings = Some(standings);
                        let (time, _) = now();
                        self.standings_updated = format!("{:02}:{:02}", time.hour, time.minute);
                        self.fill_records();
                    }
                    Err(_) => self.standings_requested = None, // ask again next time
                }
                self.draw_games();
            }
            Event::Details((id, result)) => {
                if self.details_of.as_ref().is_some_and(|(of, _)| *of == id) {
                    match result {
                        Ok(details) => {
                            if !matches!(self.details, Loaded::Ready(_)) {
                                self.animate_games();
                                if let Some(games) = &mut self.games {
                                    games.reveal = true;
                                }
                            }
                            self.details = Loaded::Ready(details);
                        }
                        Err(_) if matches!(self.details, Loaded::Ready(_)) => {} // old ones are better than none
                        Err(_) => self.details = Loaded::Failed,
                    }
                    self.draw_games();
                }
            }
            Event::Next((team, game)) => {
                if self.settings.favorite_teams.first() == Some(&team) {
                    self.next = game;
                    self.request_standings(); // which know the teams' records
                    self.fill_records();
                    self.draw_games();
                }
            }
            Event::Logo(url) => {
                self.logos.downloaded(&url);
                self.render();
            }
            Event::Command(command) => self.command(command),
            Event::ClickAway(id) => {
                if self.games.as_ref().is_some_and(|g| g.id() == id) {
                    self.closed_by_click_away = Some(Instant::now());
                    self.close_games();
                }
            }
            Event::Pointer(at) => {
                let Some(games) = &mut self.games else { return };
                if games.point_at(at) {
                    self.draw_games();
                    if self.games.as_ref().is_some_and(Panel::animating) {
                        self.shell.start_timer(Timer::Panel);
                    }
                }
            }
            Event::Click(x, y) => {
                let item = self.games.as_ref().and_then(|g| g.item_at(x, y));
                self.activate(item);
            }
            Event::Scroll(amount) => {
                if let Some(games) = &mut self.games {
                    games.scroll_by(amount);
                    self.draw_games();
                }
            }
            Event::Key { key, shift, control } => {
                let Some(games) = &mut self.games else { return };
                match key {
                    Key::Escape => self.close_games(),
                    Key::Enter => {
                        let item = games.selected;
                        self.activate(item);
                    }
                    Key::P => {
                        let index = match games.current() {
                            Some(Item::Game(index) | Item::Pin(index)) => Some(index),
                            _ => self.listed_games().iter().position(|game| Some(&game.id) == self.opened.as_ref()),
                        };
                        if self.page == Page::Games {
                            self.activate(index.map(Item::Pin));
                        }
                    }
                    Key::Left | Key::Right => {
                        let right = key == Key::Right;
                        match self.page {
                            Page::Games if matches!(games.selected, Some(Item::Tab(_))) => {
                                games.select_next(if right { 1 } else { -1 });
                                self.draw_games();
                            }
                            Page::Games => self.activate(Some(if right { Item::Next } else { Item::Previous })),
                            Page::Standings { .. } => self.activate(Some(if right { Item::West } else { Item::East })),
                            Page::Settings => {
                                games.select_next(if right { 1 } else { -1 });
                                self.draw_games();
                            }
                        }
                    }
                    Key::Tab if control => self.activate(Some(match self.page {
                        Page::Games => Item::StandingsTab,
                        Page::Standings { .. } => Item::Settings,
                        Page::Settings => Item::GamesTab,
                    })),
                    Key::Tab => {
                        games.select_next(if shift { -1 } else { 1 });
                        self.draw_games();
                    }
                    _ => {
                        games.select_vertically(if key == Key::Up { -1.0 } else { 1.0 });
                        self.draw_games();
                    }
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
            #[cfg(windows)]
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
            Command::Exit => self.shell.quit(),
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
        self.slate.follow(&self.settings.favorite_teams);
        self.request_next();
        self.render();
        if let Err(error) = self.settings.save(&self.settings_path) {
            message_box(&format!("Không lưu được cài đặt: {error}"));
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

    /// Shows the current game on the taskbar or menu bar.
    fn place(&mut self) {
        self.set_scale(self.shell.scale());
        let game = self.slate.current();
        self.shell.place(Widget {
            game,
            message: if self.loaded { "NBA: không có trận" } else if self.error.is_some() { "NBA: mất kết nối" } else { "NBA…" },
            stale: self.error.is_some(),
            flash: game.map_or([0, 0], |game| flash_levels(&self.flashes, game)),
            settings: &self.settings,
            fonts: &self.fonts,
            logos: &mut self.logos,
        }, &self.jobs);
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
        self.set_scale(self.shell.scale());
        self.games = Some(Panel::open(&self.shell));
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
        self.opened = None;
        self.forget_details();
    }

    fn draw_games(&mut self) {
        let Some(games) = &mut self.games else { return };
        const LOADING: &str = "Đang tải…";
        const FAILED: &str = "Chưa tải được. Kiểm tra kết nối mạng.";
        let (page, message, title);
        let flash: &dyn Fn(&Game) -> [u8; 2] = &|game| flash_levels(&self.flashes, game);
        let failed = match self.page {
            Page::Games => self.other_day.as_ref().map_or(!self.loaded && self.error.is_some(), |other| other.error),
            Page::Standings { .. } => self.standings_error && self.standings.is_none(),
            Page::Settings => false,
        };
        let day = self.other_day.as_ref().map(|other| other.day).or(self.today);
        // The user's date when most of that day's games start, not the American one.
        let date = day.map_or(now().0, |day| to_local(days::evening(day)));
        let label = if day.is_some() { days::label(date.year, date.month, date.day) } else { String::new() };
        if self.page == Page::Settings {
            page = panel::Page::Settings {
                followed: &self.settings.favorite_teams,
                switched: Shell::switched(&self.settings),
                autostart: autostart::is_enabled(),
            };
            message = "";
            title = format!("Cài đặt {}", brand::NAME);
        } else if let Page::Standings { west } = self.page {
            let rows = self.standings.as_ref().map_or(&[][..], |s| if west { &s.west } else { &s.east });
            page = panel::Page::Standings { rows, west };
            message = if self.standings_error { FAILED } else { LOADING };
            let name = if west { "Tây" } else { "Đông" };
            title = format!("Bảng xếp hạng NBA, miền {name}, {} đội", rows.len());
        } else {
            let (list, state) = match &self.other_day {
                Some(other) if other.error => (&other.games[..], "chưa tải được".to_string()),
                Some(other) if other.loading => (&other.games[..], "đang tải".to_string()),
                Some(other) => (&other.games[..], format!("{} trận", other.games.len())),
                None => (self.slate.games(), format!("{} trận", self.slate.games().len())),
            };
            let current = self.other_day.is_none();
            let followed = if current { self.slate.followed_game() } else { None };
            page = panel::Page::Games {
                games: list,
                followed,
                next: self.next.as_ref().filter(|_| current && self.loaded && followed.is_none()),
                opened: self.opened.as_deref(),
                tab: self.tab,
                details: &self.details,
                can_pin: current,
                flash,
                date,
            };
            let loading = self.other_day.as_ref().map_or(!self.loaded, |other| other.loading);
            message = if failed { FAILED } else if loading { LOADING } else { "Không có trận nào trong ngày này." };
            title = format!("Các trận NBA {label}, {state}");
        }
        let status = match self.page {
            Page::Standings { .. } if self.standings_updated.is_empty() => String::new(),
            Page::Standings { .. } => {
                let LocalTime { year, month, .. } = now().0;
                format!("Mùa {} · Cập nhật {}", days::season(year, month), self.standings_updated)
            }
            _ if self.updated.is_empty() => time_zone_name().to_string(),
            _ => format!("Cập nhật {} · {}", self.updated, time_zone_name()),
        };
        let can_go = |step| day.is_some_and(|day| days::neighbor(&self.calendar, day, step).is_some());
        let content = panel::Content {
            page,
            message,
            title: &title,
            day: &label,
            can_go_back: can_go(-1),
            can_go_forward: can_go(1),
            away_from_today: self.page == Page::Games && self.other_day.is_some(),
            status: &status,
            offline: self.error.is_some(),
            failed,
            slate: &self.slate,
        };
        games.draw(&content, &self.fonts, &mut self.logos);
    }

    fn activate(&mut self, item: Option<Item>) {
        match item {
            Some(Item::Game(index)) => {
                let id = self.listed_games().get(index).map(|game| game.id.clone());
                self.animate_games();
                self.opened = if self.opened == id { None } else { id };
                self.tab = Tab::Summary;
                self.reveal();
            }
            Some(Item::Tab(tab)) => {
                self.animate_games();
                self.tab = tab;
                self.request_details();
                self.reveal();
            }
            Some(Item::Pin(index)) if self.other_day.is_none() => {
                self.slate.toggle_pin(index);
                self.render();
            }
            Some(Item::Pin(_) | Item::NextGame | Item::Column(_)) => {}
            Some(Item::Previous) => self.browse(-1),
            Some(Item::Next) => self.browse(1),
            Some(Item::Today) => {
                self.other_day = None;
                self.show_from_top();
            }
            Some(Item::Retry) => {
                self.request(Job::Refresh);
                if let Some(other) = self.other_day.as_mut().filter(|other| other.error) {
                    (other.loading, other.error) = (true, false);
                    let day = other.day;
                    self.request(Job::Day(day));
                }
                if matches!(self.page, Page::Standings { .. }) {
                    self.request_standings();
                }
                self.draw_games();
            }
            Some(Item::GamesTab) => self.open_page(Page::Games),
            Some(Item::StandingsTab) => {
                self.request_standings();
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
            Some(Item::WidgetSwitch) => {
                let mut settings = self.settings.clone();
                Shell::switch(&mut settings);
                self.apply(settings);
            }
            Some(Item::AutostartSwitch) => {
                if !autostart::set(!autostart::is_enabled()) {
                    message_box(AUTOSTART_FAILED);
                }
                self.draw_games();
            }
            None => {}
        }
    }

    fn request_standings(&mut self) {
        if self.standings_requested.is_none_or(|at| at.elapsed() > STANDINGS_AGE) {
            self.standings_requested = Some(Instant::now());
            self.standings_error = false;
            self.request(Job::Standings);
        }
    }

    fn listed_games(&self) -> &[Game] {
        self.other_day.as_ref().map_or(self.slate.games(), |other| &other.games)
    }

    /// Asks for the box score and plays if they are on screen and missing, or old while the game is on.
    fn request_details(&mut self) {
        if self.tab == Tab::Summary {
            return;
        }
        let Some(game) = self.listed_games().iter().find(|game| Some(&game.id) == self.opened.as_ref()) else { return };
        let same = self.details_of.as_ref().filter(|(id, _)| *id == game.id).map(|(_, at)| at.elapsed());
        let wanted = match (same, &self.details) {
            (None, _) | (_, Loaded::Failed) => true,
            (Some(age), Loaded::Ready(_)) => game.state == State::Live && age >= DETAILS_AGE,
            (Some(_), Loaded::Loading) => false,
        };
        if !wanted {
            return;
        }
        let (id, away, home) = (game.id.clone(), game.away.abbreviation.clone(), game.home.abbreviation.clone());
        if same.is_none() || matches!(self.details, Loaded::Failed) {
            self.details = Loaded::Loading;
        }
        self.details_of = Some((id.clone(), Instant::now()));
        self.request(Job::Details { id, away, home });
    }

    fn forget_details(&mut self) {
        self.tab = Tab::Summary;
        self.details = Loaded::Loading;
        self.details_of = None;
    }

    /// Asks for the followed team's next game if today's list has none.
    fn request_next(&mut self) {
        let Some(team) = self.settings.favorite_teams.first().cloned() else {
            (self.next, self.next_requested) = (None, None);
            return;
        };
        let changed = self.next_requested.as_ref().is_none_or(|(of, _)| *of != team);
        if changed || self.next.as_ref().is_some_and(|game| game.start <= unix_now()) {
            self.next = None;
        }
        let recent = !changed && self.next_requested.as_ref().is_some_and(|(_, at)| at.elapsed() < NEXT_AGE);
        if self.loaded && self.slate.followed_game().is_none() && !recent {
            self.next_requested = Some((team.clone(), Instant::now()));
            self.request(Job::Next(team));
        }
    }

    /// The feed with the next game has no records, but the standings do.
    fn fill_records(&mut self) {
        let (Some(game), Some(standings)) = (&mut self.next, &self.standings) else { return };
        for team in [&mut game.away, &mut game.home] {
            let row = standings.east.iter().chain(&standings.west).find(|row| row.team.abbreviation == team.abbreviation);
            if let Some(row) = row {
                team.record = row.record.clone();
            }
        }
    }

    /// Call before a change that makes cards grow or shrink.
    fn animate_games(&mut self) {
        if self.games.as_mut().is_some_and(Panel::animate) {
            self.shell.start_timer(Timer::Panel);
        }
    }

    fn open_page(&mut self, page: Page) {
        self.page = page;
        self.show_from_top();
    }

    fn reveal(&mut self) {
        if let Some(games) = &mut self.games {
            games.reveal = true;
        }
        self.draw_games();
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
            self.other_day = Some(OtherDay { day, games: vec![], loading: true, error: false });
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
        let live = self.slate.games().iter().filter(|g| g.state == State::Live).count();
        let mut tip = format!("{}: {live} trận đang đấu\nCập nhật {}", brand::NAME, self.updated);
        if let Some(error) = &self.error {
            tip += &format!("\nLỗi: {error}");
        }
        self.shell.set_tip(&tip);
    }
}

/// Without animations a new score is lit up steadily instead of fading.
fn flash_levels(flashes: &Flashes, game: &Game) -> [u8; 2] {
    let levels = flashes.levels(&game.id, Instant::now());
    if levels == [0, 0] || animations_on() { levels } else { levels.map(|level| if level > 0 { 100 } else { 0 }) }
}

