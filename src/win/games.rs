//! The panel with games, standings and settings, opened next to the taskbar and closed by clicking elsewhere.
//! It always has the same size: only the page between the bars at its top and bottom scrolls or changes.

use super::gfx::{rect, Canvas, Font, Fonts};
use super::logos::Logos;
use super::taskbar::primary_monitor;
use super::util::{animations_on, instance, to_local, wide};
use super::widget::{glow, ACCENT};
use nbacore::details::{Details, Player};
use nbacore::game::{Game, LocalTime, State, Team};
use nbacore::slate::Slate;
use nbacore::standings::Row;
use nbacore::{color, logo, teams};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Games";
const WIDTH: f32 = 380.0;
const HEIGHT: f32 = 560.0;
/// Distance to the taskbar and the screen's edges.
const GAP: f32 = 12.0;
const PADDING: f32 = 8.0;
const INNER: f32 = WIDTH - 2.0 * PADDING;
/// Edges of the content of a card.
const LEFT: f32 = PADDING + 14.0;
const RIGHT: f32 = WIDTH - LEFT;
const MIDDLE: f32 = WIDTH / 2.0;
const TOP_BAR: f32 = 48.0;
/// Names of the columns, which stay while the standings scroll.
const COLUMNS: f32 = 28.0;
const FOOTER: f32 = 48.0;
const CARD_GAP: f32 = 4.0;
/// The curves of the window and the cards inside run in parallel.
const CARD_RADIUS: f32 = 12.0;
const WINDOW_RADIUS: f32 = CARD_RADIUS + PADDING;
const BUTTON_RADIUS: f32 = 8.0;

const HEADING: f32 = 28.0;
const ROW: f32 = 40.0;
/// A game with the full nicknames: that of a followed team, or one that is open.
const LARGE: f32 = 116.0;
/// Any other game.
const GAME_ROW: f32 = 60.0;
/// Right edge of the scores in it.
const SCORES: f32 = 240.0;
const TABS: f32 = 40.0;
const MESSAGE: f32 = 48.0;
const STAT_ROW: f32 = 24.0;
const PLAY: f32 = 40.0;
/// A statistic of both teams.
const COMPARISON: f32 = 36.0;
const TILE_COLUMNS: usize = 6;
const TILE: (f32, f32) = (INNER / TILE_COLUMNS as f32, 52.0);
const SETTINGS_TOP: f32 = 52.0;
const SWITCH: f32 = 44.0;
/// Of growing and shrinking cards.
const ANIMATION: Duration = Duration::from_millis(170);

const ICON_BACK: &str = "\u{E76B}";
const ICON_FORWARD: &str = "\u{E76C}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_OPEN: &str = "\u{E70D}";
const ICON_CLOSE: &str = "\u{E70E}";
const ICON_STAR: &str = "\u{E735}";

const RECORD_HINT: &str = "Số trận thắng và số trận thua";
const BEHIND_HINT: &str = "Games behind: số trận kém đội đầu bảng";
const STREAK_HINT: &str = "Số trận thắng (T) hoặc thua (B) liên tiếp gần nhất";

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    /// Index into the games on screen.
    Game(usize),
    /// Shows that game on the taskbar.
    Pin(usize),
    /// The followed team's game on a later day. Nothing to click, but to be read out.
    NextGame,
    Tab(Tab),
    /// Index into all teams.
    Team(usize),
    SideSwitch,
    AutostartSwitch,
    Previous,
    Next,
    Today,
    Retry,
    East,
    West,
    /// Explains a column of the standings.
    Column(usize),
    GamesTab,
    StandingsTab,
    Settings,
}

/// What an open game shows.
#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Summary,
    Stats,
    BoxScore,
    Plays,
}

pub enum Page<'a> {
    Games {
        /// Of one day, grouped by state.
        games: &'a [Game],
        /// The one with a card above the others.
        followed: Option<usize>,
        /// Shown there if the followed team has no game to play that day.
        next: Option<&'a Game>,
        /// The id of the open game.
        opened: Option<&'a str>,
        tab: Tab,
        details: &'a Loaded<Details>,
        /// Only the current day's games can be shown on the taskbar.
        can_pin: bool,
        /// How brightly the away and home score of a game are lit up, from 0 to 100.
        flash: &'a dyn Fn(&Game) -> [u8; 2],
        /// The local date of the games, which need not repeat it.
        date: LocalTime,
    },
    Standings { rows: &'a [Row], west: bool },
    Settings { followed: &'a [String], on_left: bool, autostart: bool },
}

pub enum Loaded<T> {
    Loading,
    Failed,
    Ready(T),
}

pub struct Content<'a> {
    pub page: Page<'a>,
    /// Shown instead of an empty list.
    pub message: &'a str,
    pub title: &'a str,
    pub day: &'a str,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub away_from_today: bool,
    /// When the data is from.
    pub status: &'a str,
    /// The scores are old.
    pub offline: bool,
    /// There is nothing to show.
    pub failed: bool,
    pub slate: &'a Slate,
}

struct Hit {
    item: Item,
    area: RectF,
    /// Scrolls with the page, as opposed to the bars.
    in_page: bool,
    /// For screen readers, and as a tooltip where the control has no text.
    label: String,
    tooltip: bool,
}

struct Animation {
    start: Instant,
    /// The cards' heights before the change.
    from: Vec<(String, f32)>,
}

pub struct GamesWindow {
    pub window: HWND,
    anchor_right: i32,
    scale: f32,
    /// Under the mouse or chosen with the arrow keys.
    pub selected: Option<Item>,
    /// The last one that was; the keyboard goes on from there.
    last: Option<Item>,
    /// Everything that can be clicked, from top to bottom, at 100% scale.
    hits: Vec<Hit>,
    page_top: f32,
    page_height: f32,
    scroll: f32,
    /// Chosen with the keyboard, which needs a visible focus.
    focus: bool,
    /// Bring the open game into view.
    pub reveal: bool,
    heights: Vec<(String, f32)>,
    animation: Option<Animation>,
    /// Last seen on the screen.
    mouse: (i32, i32),
    tooltip: HWND,
    tooltip_item: Option<Item>,
    title: String,
    /// What the title was made for. It is not updated with every score, which screen readers would read out.
    title_of: (Option<Item>, String),
    canvas: Option<Canvas>,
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

impl GamesWindow {
    /// `anchor_right`: right edge to line up with, in physical pixels.
    pub fn open(anchor_right: i32, scale: f32) -> GamesWindow {
        let window = unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wide(CLASS).as_ptr(), null(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), instance(), null())
        };
        GamesWindow {
            window, anchor_right, scale, selected: None, last: None, hits: vec![], page_top: 0.0, page_height: 0.0, scroll: 0.0,
            focus: false, reveal: false, heights: vec![], animation: None, mouse: (0, 0), tooltip: create_tooltip(window),
            tooltip_item: None, title: String::new(), title_of: (None, String::new()), canvas: None,
        }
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

    /// Lets the cards grow or shrink from their present heights to those they will have. True if that takes time.
    pub fn animate(&mut self) -> bool {
        let on = animations_on();
        self.animation = on.then(|| Animation { start: Instant::now(), from: self.heights.clone() });
        on
    }

    pub fn animating(&self) -> bool {
        self.animation.is_some()
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<Item> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let in_page = y >= self.page_top && y < self.page_top + self.page_height;
        self.hits.iter()
            .filter(|hit| hit.in_page == in_page) // the page can be scrolled below the bars
            // The last one, because buttons lie on top of their card.
            .rfind(|Hit { area: r, .. }| x >= r.X && x < r.X + r.Width && y >= r.Y && y < r.Y + r.Height)
            .map(|hit| hit.item)
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount; // draw() keeps it in range
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll = 0.0;
        self.animation = None;
    }

    /// The mouse is at a position in the window, or left it. True if that selects something else.
    pub fn point_at(&mut self, at: Option<(i32, i32)>) -> bool {
        let mut mouse = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut mouse) };
        // Windows also reports a mouse that lies still, e.g. after drawing; it must not take the focus back.
        let moved = (mouse.x, mouse.y) != self.mouse;
        self.mouse = (mouse.x, mouse.y);
        if self.focus && !moved {
            return false;
        }
        let item = at.and_then(|(x, y)| self.item_at(x, y));
        // Any real move ends the keyboard's turn, also one within the focused control.
        let changed = item != self.selected || self.focus;
        self.selected = item;
        self.focus = false;
        changed
    }

    /// Moves the focus to the nearest control above (-1) or below (1).
    pub fn select_vertically(&mut self, step: f32) {
        let center = |r: &RectF| (r.X + r.Width / 2.0, r.Y + r.Height / 2.0);
        let Some(current) = self.hits.iter().find(|hit| Some(hit.item) == self.current()) else {
            return self.select_next(step as isize);
        };
        let (x, y) = center(&current.area);
        let distance = |hit: &Hit| {
            let (other_x, other_y) = center(&hit.area);
            let rows = (other_y - y) * step;
            // Any control in the next row is closer than one further on.
            (rows > 4.0).then_some(rows * 100.0 + (other_x - x).abs())
        };
        let nearest = (0..self.hits.len()).filter_map(|index| Some((distance(&self.hits[index])?, index)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, index)) = nearest {
            self.focus_on(index);
        }
    }

    /// The selected control, or the last one after the mouse has moved away.
    pub fn current(&self) -> Option<Item> {
        self.selected.or(self.last)
    }

    pub fn select_next(&mut self, step: isize) {
        if self.hits.is_empty() {
            return;
        }
        let current = self.hits.iter().position(|hit| Some(hit.item) == self.current());
        let index = match current {
            Some(index) => (index as isize + step).rem_euclid(self.hits.len() as isize) as usize,
            None if step > 0 => 0,
            None => self.hits.len() - 1,
        };
        self.focus_on(index);
    }

    fn focus_on(&mut self, index: usize) {
        let hit = &self.hits[index];
        self.selected = Some(hit.item);
        self.focus = true;
        let mut mouse = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut mouse) };
        self.mouse = (mouse.x, mouse.y); // from here on, only a move counts
        if hit.in_page {
            let top = hit.area.Y - self.page_top + self.scroll;
            self.scroll = self.scroll.clamp((top + hit.area.Height - self.page_height).min(top), top);
        }
    }

    pub fn draw(&mut self, content: &Content, fonts: &Fonts, logos: &mut Logos) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, s) = (monitor.rcWork, self.scale);
        let total = HEIGHT.min((work.bottom - work.top) as f32 / s - 2.0 * GAP);
        self.page_top = TOP_BAR + if matches!(content.page, Page::Standings { .. }) { COLUMNS } else { 0.0 };
        self.page_height = total - self.page_top - FOOTER;

        let progress = self.animation.as_ref().map_or(1.0, |animation| eased(animation.start));
        let mut blocks = blocks(&content.page, content.offline && !content.failed);
        let mut y = 0.0;
        self.heights.clear();
        for block in &mut blocks {
            if let Kind::Game { game, .. } = &block.kind {
                let from = self.animation.iter().flat_map(|a| &a.from).find(|(id, _)| *id == game.id);
                if let Some((_, from)) = from {
                    block.height = from + (block.height - from) * progress;
                }
                self.heights.push((game.id.clone(), block.height));
            }
            block.top = y;
            y += block.height + if matches!(block.kind, Kind::Heading(_)) { 0.0 } else { CARD_GAP };
        }
        let full = match &content.page {
            Page::Games { games, .. } if !games.is_empty() => y,
            Page::Standings { rows, .. } if !rows.is_empty() => rows.len() as f32 * ROW + 3.0 * HEADING + PADDING,
            Page::Settings { .. } => {
                SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0 + 2.0 * SWITCH
            }
            _ => y + MESSAGE,
        };
        if self.reveal {
            let opened = blocks.iter().find(|b| matches!(b.kind, Kind::Game { opened: true, .. }));
            if let Some(block) = opened {
                self.scroll = self.scroll.clamp((block.top + block.height - self.page_height).min(block.top), block.top);
            }
        }
        if progress >= 1.0 {
            self.animation = None;
            self.reveal = false;
        }
        self.scroll = self.scroll.clamp(0.0, (full - self.page_height).max(0.0));
        self.hits.clear();
        self.last = self.current();

        let (width, height) = ((WIDTH * s) as i32, (total * s) as i32);
        let canvas = match self.canvas.take() {
            Some(canvas) if (canvas.width, canvas.height) == (width, height) => canvas,
            _ => Canvas::new(width, height),
        };
        canvas.clear(0);
        let whole = rect(0.5, 0.5, width as f32 - 1.0, height as f32 - 1.0);
        canvas.round_rect(whole, WINDOW_RADIUS * s, BACKGROUND, Some(BORDER));
        let page = (self.page_top, self.page_top + self.page_height);
        let mut pen = Pen { canvas: &canvas, fonts, logos, s, page, hits: &mut self.hits, selected: self.selected };

        pen.top_bar(content);
        pen.clip(page.0, page.1);
        let top = self.page_top - self.scroll;
        for block in &blocks {
            pen.block(block, top + block.top, content);
        }
        match &content.page {
            Page::Games { games, .. } if !games.is_empty() => {}
            Page::Standings { rows, .. } if !rows.is_empty() => pen.standings(rows, top + y, content.slate),
            Page::Settings { followed, on_left, autostart } => pen.settings(top, followed, *on_left, *autostart),
            _ => pen.message(content, top + y),
        }
        if full > self.page_height {
            let length = (self.page_height * self.page_height / full).max(24.0);
            let offset = self.scroll / (full - self.page_height) * (self.page_height - length);
            pen.fill(WIDTH - 5.0, self.page_top + offset, 3.0, length, 1.5, FAINT);
        }
        canvas.clip(None);
        pen.footer(content, total - FOOTER);

        let selected = self.selected;
        let hit = self.hits.iter().find(|hit| Some(hit.item) == selected).filter(|_| self.focus);
        if let Some(hit) = hit {
            if hit.in_page {
                canvas.clip(Some(rect(0.0, page.0 * s, WIDTH * s, self.page_height * s)));
            }
            let r = &hit.area;
            let area = rect((r.X + 1.0) * s, (r.Y + 1.0) * s, (r.Width - 2.0) * s, (r.Height - 2.0) * s);
            let on_card = matches!(hit.item, Item::Game(_) | Item::NextGame | Item::Team(_) | Item::SideSwitch | Item::AutostartSwitch);
            canvas.outline(area, (if on_card { CARD_RADIUS } else { BUTTON_RADIUS } - 1.0) * s, 2.0 * s, TEXT);
            canvas.clip(None);
        }

        // Screen readers read the title aloud when it changes, which tells what the keyboard is on.
        let title_of = (hit.map(|hit| hit.item), content.title.to_string());
        if self.title_of != title_of || matches!(selected, Some(Item::Pin(_) | Item::Team(_) | Item::SideSwitch | Item::AutostartSwitch)) {
            let title = match hit {
                Some(hit) => format!("{}: {}", content.title, hit.label),
                None => content.title.to_string(),
            };
            if self.title != title {
                unsafe { SetWindowTextW(self.window, wide(&title).as_ptr()) };
                self.title = title;
            }
            self.title_of = title_of;
        }
        self.update_tooltip();
        let gap = (GAP * s) as i32;
        let x = (self.anchor_right.min(work.right - gap) - width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - height };
        canvas.present(self.window, x, y, 255);
        self.canvas = Some(canvas);
    }

    /// Shows the name of the icon under the mouse, after the usual delay.
    fn update_tooltip(&mut self) {
        let hit = self.hits.iter().find(|hit| hit.tooltip && !self.focus && Some(hit.item) == self.selected);
        let item = hit.map(|hit| hit.item);
        if item == self.tooltip_item {
            return;
        }
        self.tooltip_item = item;
        unsafe {
            let mut tool: TTTOOLINFOW = std::mem::zeroed();
            tool.cbSize = size_of::<TTTOOLINFOW>() as u32;
            tool.uFlags = TTF_SUBCLASS;
            tool.hwnd = self.window;
            tool.uId = 1;
            SendMessageW(self.tooltip, TTM_DELTOOLW, 0, &tool as *const _ as isize);
            if let Some(hit) = hit {
                let (r, s) = (&hit.area, self.scale);
                tool.rect = RECT {
                    left: (r.X * s) as i32, top: (r.Y * s) as i32,
                    right: ((r.X + r.Width) * s) as i32, bottom: ((r.Y + r.Height) * s) as i32,
                };
                let mut text = wide(&hit.label);
                tool.lpszText = text.as_mut_ptr(); // copied by the tooltip
                SendMessageW(self.tooltip, TTM_ADDTOOLW, 0, &tool as *const _ as isize);
            }
        }
    }
}

/// From 0 to 1 during an animation, fast at first.
fn eased(start: Instant) -> f32 {
    let left = (1.0 - start.elapsed().as_secs_f32() / ANIMATION.as_secs_f32()).max(0.0);
    1.0 - left * left * left
}

/// A part of the games page.
struct Block<'a> {
    kind: Kind<'a>,
    top: f32,
    height: f32,
}

enum Kind<'a> {
    Offline,
    Heading(&'static str),
    /// `index` is None for the followed team's game on a later day.
    Game { game: &'a Game, index: Option<usize>, large: bool, opened: bool },
}

fn blocks<'a>(page: &Page<'a>, offline: bool) -> Vec<Block<'a>> {
    let mut blocks = vec![];
    let mut add = |kind, height| blocks.push(Block { kind, top: 0.0, height });
    if offline && !matches!(page, Page::Settings { .. }) {
        add(Kind::Offline, MESSAGE);
    }
    let Page::Games { games, followed, next, opened, tab, details, .. } = page else { return blocks };
    let game = |index: Option<usize>, game: &'a Game| {
        let opened = index.is_some() && *opened == Some(&*game.id);
        let large = opened || index.is_none() || index == *followed;
        let height = if large { LARGE } else { GAME_ROW } + if opened { TABS + body_height(game, *tab, details) } else { 0.0 };
        (Kind::Game { game, index, large, opened }, height)
    };
    if followed.is_some() || next.is_some() {
        let (kind, height) = match followed {
            Some(index) => game(Some(*index), &games[*index]),
            None => game(None, next.unwrap()),
        };
        add(Kind::Heading("Đội theo dõi"), HEADING);
        add(kind, height);
    }
    for (state, heading) in
        [(State::Live, "Đang diễn ra"), (State::Scheduled, "Sắp diễn ra"), (State::Finished, "Kết thúc")]
    {
        let group = games.iter().enumerate().filter(|(index, game)| game.state == state && Some(*index) != *followed);
        for (count, (index, entry)) in group.enumerate() {
            if count == 0 {
                add(Kind::Heading(heading), HEADING);
            }
            let (kind, height) = game(Some(index), entry);
            add(kind, height);
        }
    }
    blocks
}

/// Below the tabs of an open game.
fn body_height(game: &Game, tab: Tab, details: &Loaded<Details>) -> f32 {
    let height = match (tab, details) {
        (Tab::Summary, _) => {
            let periods = if has_periods(game) { 92.0 } else { 0.0 };
            periods + if has_leaders(game) { 112.0 } else { 0.0 }
        }
        (Tab::Stats, Loaded::Ready(details)) if !details.stats.is_empty() => {
            STAT_ROW + details.stats.len() as f32 * COMPARISON + 8.0
        }
        (Tab::BoxScore, Loaded::Ready(details)) => {
            let tables = [&details.away, &details.home].map(|players| if players.is_empty() { 0 } else { players.len() + 1 });
            tables.iter().sum::<usize>() as f32 * STAT_ROW + if tables[0] > 0 { 16.0 } else { 0.0 }
        }
        (Tab::Plays, Loaded::Ready(details)) => details.plays.len() as f32 * PLAY + 8.0 * (!details.plays.is_empty()) as u8 as f32,
        _ => 0.0,
    };
    if height == 0.0 { MESSAGE } else { height }
}

fn has_periods(game: &Game) -> bool {
    !game.away.periods.is_empty() && !game.home.periods.is_empty()
}

fn has_leaders(game: &Game) -> bool {
    [&game.away, &game.home].iter().any(|team| team.leaders.iter().any(Option::is_some))
}

// Always black, whatever the colors of Windows. SOFT on a card is 11:1.
const BACKGROUND: u32 = 0xFF0A_0A0A;
const BORDER: u32 = 0x2EFF_FFFF;
const CARD: u32 = 0x0FFF_FFFF;
const CARD_HOVER: u32 = 0x1CFF_FFFF;
const HOVER: u32 = 0x1AFF_FFFF;
const STROKE: u32 = 0x14FF_FFFF;
const TEXT: u32 = 0xFFFF_FFFF;
const SOFT: u32 = 0xC5FF_FFFF;
/// Only for lines and what cannot be used.
const FAINT: u32 = 0x5DFF_FFFF;
const ON_ACCENT: u32 = 0xFF00_0000;
const STAR: u32 = 0xFFFF_C83D;
const LIVE: u32 = 0xFFFF_7B7B;

/// Draws in units of 100% scale.
struct Pen<'a> {
    canvas: &'a Canvas,
    fonts: &'a Fonts,
    logos: &'a mut Logos,
    s: f32,
    /// Top and bottom of the page.
    page: (f32, f32),
    hits: &'a mut Vec<Hit>,
    selected: Option<Item>,
}

impl Pen<'_> {
    fn area(&self, x: f32, y: f32, width: f32, height: f32) -> RectF {
        rect(x * self.s, y * self.s, width * self.s, height * self.s)
    }

    /// Limits drawing to these lines, and to the page.
    fn clip(&self, top: f32, bottom: f32) {
        let (top, bottom) = (top.max(self.page.0), bottom.min(self.page.1));
        self.canvas.clip(Some(self.area(0.0, top, WIDTH, (bottom - top).max(0.0))));
    }

    fn fill(&self, x: f32, y: f32, width: f32, height: f32, radius: f32, color: u32) {
        self.canvas.round_rect(self.area(x, y, width, height), radius * self.s, color, None);
    }

    fn line(&self, y: f32) {
        self.canvas.fill(self.area(LEFT, y, RIGHT - LEFT, 1.0 / self.s), STROKE);
    }

    fn card(&self, x: f32, y: f32, width: f32, height: f32, hover: bool) {
        // Half a pixel in, so the one-pixel outline is sharp.
        let mut area = self.area(x, y, width, height);
        area = rect(area.X.round() + 0.5, area.Y.round() + 0.5, area.Width.round() - 1.0, area.Height.round() - 1.0);
        self.canvas.round_rect(area, CARD_RADIUS * self.s, if hover { CARD_HOVER } else { CARD }, Some(STROKE));
    }

    /// `align`: 0 left, 1 center, 2 right.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, text: &str, font: &Font, color: u32, x: f32, y: f32, width: f32, height: f32, align: i32) {
        self.canvas.text(self.fonts, text, font, color, self.area(x, y, width, height), align);
    }

    fn width(&self, text: &str, font: &Font) -> f32 {
        self.fonts.width(text, font) / self.s
    }

    /// Makes an area of a bar clickable and lights it up under the mouse.
    #[allow(clippy::too_many_arguments)]
    fn hit(&mut self, item: Item, label: &str, tooltip: bool, x: f32, y: f32, width: f32, height: f32) {
        self.hits.push(Hit { item, area: rect(x, y, width, height), in_page: false, label: label.into(), tooltip });
        if self.selected == Some(item) {
            self.fill(x, y, width, height, BUTTON_RADIUS, HOVER);
        }
    }

    fn page_hit(&mut self, item: Item, label: &str, tooltip: bool, area: RectF) {
        self.hits.push(Hit { item, area, in_page: true, label: label.into(), tooltip });
    }

    /// In the page, with an outline.
    fn button(&mut self, item: Item, text: &str, label: &str, on: bool, x: f32, y: f32, width: f32) {
        self.page_hit(item, label, label != text, rect(x, y, width, 28.0));
        let area = self.area(x + 0.5, y + 0.5, width - 1.0, 27.0);
        let fill = if self.selected == Some(item) { HOVER } else { 0 };
        self.canvas.round_rect(area, BUTTON_RADIUS * self.s, fill, Some(if on { ACCENT } else { FAINT }));
        self.text(text, &self.fonts.small, TEXT, x, y, width, 28.0, 1);
    }

    fn icon_button(&mut self, item: Item, icon: &str, label: &str, x: f32, enabled: bool) {
        if enabled {
            self.hit(item, label, true, x, 8.0, 32.0, 32.0);
        }
        self.text(icon, &self.fonts.icon, if enabled { TEXT } else { FAINT }, x, 8.0, 32.0, 32.0, 1);
    }

    /// One of several; the current one is filled with the accent color.
    fn choice(&mut self, item: Item, label: &str, x: f32, current: bool) {
        let read = if current { format!("{label}, đang chọn") } else { label.to_string() };
        self.hit(item, &read, false, x, 8.0, 92.0, 32.0);
        if current {
            self.fill(x, 8.0, 92.0, 32.0, BUTTON_RADIUS, ACCENT);
        }
        let (font, color) = if current { (&self.fonts.medium, ON_ACCENT) } else { (&self.fonts.regular, TEXT) };
        self.text(label, font, color, x, 8.0, 92.0, 32.0, 1);
    }

    /// The current one is underlined with the accent color.
    #[allow(clippy::too_many_arguments)]
    fn tab(&mut self, item: Item, label: &str, x: f32, y: f32, width: f32, in_page: bool, current: bool) {
        self.hit(item, label, false, x, y, width, 36.0);
        if let Some(hit) = self.hits.last_mut() {
            hit.in_page = in_page;
            if current {
                hit.label += ", đang mở";
            }
        }
        let (font, color) = if current { (&self.fonts.medium, TEXT) } else { (&self.fonts.regular, SOFT) };
        self.text(label, font, color, x, y, width, 34.0, 1);
        if current {
            self.fill(x + width / 2.0 - 10.0, y + 32.0, 20.0, 2.0, 1.0, ACCENT);
        }
    }

    fn logo(&mut self, url: Option<&str>, x: f32, y: f32) {
        self.logos.load(url, self.s);
        if let Some(image) = self.logos.ready(url) {
            self.canvas.logo(image, x * self.s, y * self.s, self.s);
        }
    }

    /// Marks a followed team. In a box 16 wide.
    fn star(&self, x: f32, y: f32, height: f32) {
        self.text(ICON_STAR, &self.fonts.tiny_icon, STAR, x, y, 16.0, height, 1);
    }

    fn top_bar(&mut self, content: &Content) {
        match &content.page {
            Page::Games { .. } => {
                self.icon_button(Item::Previous, ICON_BACK, "Ngày trước", PADDING, content.can_go_back);
                self.text(content.day, &self.fonts.heading, TEXT, 40.0, 8.0, 132.0, 32.0, 1);
                self.icon_button(Item::Next, ICON_FORWARD, "Ngày sau", 172.0, content.can_go_forward);
                if content.away_from_today {
                    self.hit(Item::Today, "Hôm nay", false, 212.0, 8.0, 80.0, 32.0);
                }
                let color = if content.away_from_today { ACCENT } else { FAINT };
                self.text("Hôm nay", &self.fonts.regular, color, 212.0, 8.0, 80.0, 32.0, 1);
            }
            Page::Standings { west, .. } => {
                self.choice(Item::East, "Miền Đông", PADDING, !west);
                self.choice(Item::West, "Miền Tây", PADDING + 96.0, *west);
                for (index, (name, hint, right, width)) in
                    [("Thắng–Thua", RECORD_HINT, WINS, 72.0), ("Cách (GB)", BEHIND_HINT, BEHIND, 62.0), ("Chuỗi", STREAK_HINT, STREAK, 40.0)]
                        .into_iter().enumerate()
                {
                    let area = rect(right - width + 4.0, TOP_BAR, width, COLUMNS - 4.0);
                    self.hits.push(Hit { item: Item::Column(index), area, in_page: false, label: format!("{name}: {hint}"), tooltip: true });
                    self.text(name, &self.fonts.small, SOFT, right - 100.0, TOP_BAR, 100.0, COLUMNS - 4.0, 2);
                }
                self.text("Đội", &self.fonts.small, SOFT, LEFT, TOP_BAR, 60.0, COLUMNS - 4.0, 0);
            }
            Page::Settings { .. } => self.text("Cài đặt", &self.fonts.heading, TEXT, LEFT, 8.0, 200.0, 32.0, 0),
        }
        self.icon_button(Item::Settings, ICON_SETTINGS, "Cài đặt", PADDING + INNER - 32.0, true);
        if matches!(content.page, Page::Settings { .. }) {
            self.fill(PADDING + INNER - 26.0, 41.0, 20.0, 2.0, 1.0, ACCENT);
        }
    }

    fn footer(&mut self, content: &Content, y: f32) {
        self.canvas.fill(self.area(1.0, y, WIDTH - 2.0, 1.0 / self.s), STROKE);
        self.tab(Item::GamesTab, "Trận đấu", PADDING, y + 6.0, 72.0, false, matches!(content.page, Page::Games { .. }));
        self.tab(Item::StandingsTab, "Xếp hạng", PADDING + 74.0, y + 6.0, 72.0, false, matches!(content.page, Page::Standings { .. }));
        self.text(content.status, &self.fonts.small, SOFT, 156.0, y + 6.0, RIGHT + 4.0 - 156.0, 34.0, 2);
    }

    fn message(&mut self, content: &Content, y: f32) {
        self.card(PADDING, y, INNER, MESSAGE, false);
        let room = if content.failed { 84.0 } else { 0.0 };
        self.text(content.message, &self.fonts.regular, SOFT, LEFT, y, RIGHT - LEFT - room, MESSAGE, 0);
        if content.failed {
            self.button(Item::Retry, "Thử lại", "Thử lại", false, RIGHT - 76.0, y + 10.0, 76.0);
        }
    }

    fn block(&mut self, block: &Block, y: f32, content: &Content) {
        match &block.kind {
            Kind::Offline => {
                self.card(PADDING, y, INNER, MESSAGE, false);
                self.text("Mất kết nối, dữ liệu có thể đã cũ", &self.fonts.regular, TEXT, LEFT, y, 250.0, MESSAGE, 0);
                self.button(Item::Retry, "Thử lại", "Thử lại", false, RIGHT - 76.0, y + 10.0, 76.0);
            }
            Kind::Heading(text) => self.text(text, &self.fonts.small, SOFT, LEFT, y, INNER, HEADING, 0),
            Kind::Game { game, index, large, opened } => {
                let Page::Games { tab, details, can_pin, flash, date, .. } = &content.page else { return };
                let status = game.display_status(to_local(game.start), *date);
                let item = index.map_or(Item::NextGame, Item::Game);
                let mut label = game.describe(&status);
                if *opened {
                    label += ", đang mở";
                }
                self.page_hit(item, &label, false, rect(PADDING, y, INNER, if *opened { LARGE } else { block.height }));
                // Drawing what is scrolled out of sight would only cost time, but the keyboard can still reach it.
                let bottom = y + block.height;
                let visible = bottom > self.page.0 && y < self.page.1;
                if visible {
                    self.card(PADDING, y, INNER, block.height, index.is_some() && self.selected == Some(item));
                    if *large {
                        self.team_glows(game, y, block.height);
                    }
                }
                self.clip(y, bottom);
                if *large {
                    self.large_game(game, *index, *opened, *can_pin, y, &status, flash(game), content.slate);
                } else if visible {
                    self.row(game, y, &status, flash(game), content.slate);
                }
                if *opened {
                    let width = (RIGHT - LEFT) / 4.0;
                    self.line(y + LARGE);
                    for (index, (tab_item, name)) in
                        [(Tab::Summary, "Tóm tắt"), (Tab::Stats, "Thống kê"), (Tab::BoxScore, "Box score"), (Tab::Plays, "Diễn biến")]
                            .into_iter().enumerate()
                    {
                        self.tab(Item::Tab(tab_item), name, LEFT + index as f32 * width, y + LARGE + 2.0, width, true, *tab == tab_item);
                    }
                    self.body(game, *tab, details, y + LARGE + TABS);
                }
                self.clip(self.page.0, self.page.1);
            }
        }
    }

    fn light(&self, level: u8, x: f32, y: f32, width: f32, height: f32) {
        if level > 0 {
            self.fill(x, y, width, height, BUTTON_RADIUS, glow(ACCENT, level));
        }
    }

    fn pill_width(&self, state: State, status: &str) -> f32 {
        self.width(status, &self.fonts.small) + if state == State::Live { 22.0 } else { 12.0 }
    }

    /// One look per state. `align`: 1 around x, 2 up to x.
    fn pill(&self, state: State, status: &str, x: f32, y: f32, align: i32) {
        let (color, back) = match state {
            State::Live => (LIVE, 0x33FF_5050),
            State::Scheduled => (ACCENT, 0x2960_CDFF),
            State::Finished => (SOFT, 0x1AFF_FFFF),
        };
        let dot = if state == State::Live { 10.0 } else { 0.0 };
        let width = self.pill_width(state, status);
        let x = if align == 1 { x - width / 2.0 } else { x - width };
        self.fill(x, y, width, 22.0, 11.0, back);
        if dot > 0.0 {
            self.fill(x + 6.0, y + 8.0, 6.0, 6.0, 3.0, color);
        }
        self.text(status, &self.fonts.small, color, x + 6.0 + dot, y, width, 22.0, 0);
    }

    /// The winner or leader stands out by its weight. Without one, both teams are equally strong.
    fn strength(&self, game: &Game) -> [(bool, u32); 2] {
        let (away, home) = (game.away_leads(), game.home_leads());
        [(away, home), (home, away)].map(|(leads, behind)| (leads, if behind { SOFT } else { TEXT }))
    }

    /// One line per team, the status beside them.
    fn row(&mut self, game: &Game, y: f32, status: &str, flash: [u8; 2], slate: &Slate) {
        const LINE: f32 = 26.0;
        let strength = self.strength(game);
        for (index, team) in [&game.away, &game.home].into_iter().enumerate() {
            let (strong, color) = strength[index];
            let y = y + (GAME_ROW - 2.0 * LINE) / 2.0 + index as f32 * LINE;
            self.logo(team.logo_url(true).as_deref(), LEFT - 3.0, y + (LINE - logo::HEIGHT) / 2.0);
            let font = if strong { &self.fonts.medium } else { &self.fonts.regular };
            self.text(team.nickname(), font, color, LEFT + 32.0, y, SCORES - LEFT - 80.0, LINE, 0);
            if slate.is_followed(team) {
                self.star(LEFT + 34.0 + self.width(team.nickname(), font), y, LINE);
            }
            if let Some(score) = team.score {
                self.light(flash[index], SCORES - 34.0, y + 1.0, 40.0, LINE - 2.0);
                let font = if strong { &self.fonts.strong_score } else { &self.fonts.score };
                self.text(&score.to_string(), font, color, SCORES - 40.0, y, 40.0, LINE, 2);
            } else {
                self.text(&team.record, &self.fonts.small, SOFT, SCORES - 46.0, y, 46.0, LINE, 2);
            }
        }
        self.pill(game.state, status, RIGHT - 20.0, y + (GAME_ROW - 22.0) / 2.0, 2);
        self.text(ICON_OPEN, &self.fonts.tiny_icon, SOFT, RIGHT - 12.0, y, 12.0, GAME_ROW, 1);
    }

    #[allow(clippy::too_many_arguments)]
    fn large_game(&mut self, game: &Game, index: Option<usize>, opened: bool, can_pin: bool, y: f32, status: &str,
        flash: [u8; 2], slate: &Slate)
    {
        let strength = self.strength(game);
        for (index, team) in [&game.away, &game.home].into_iter().enumerate() {
            let ((strong, color), home) = (strength[index], index == 1);
            let place = |x: f32, width: f32| if home { RIGHT - x - width } else { LEFT + x };
            let align = if home { 2 } else { 0 };
            self.logo(team.logo_url(true).as_deref(), place(-3.0, logo::WIDTH), y + 12.0);
            let font = if strong { &self.fonts.heading } else { &self.fonts.plain_heading };
            self.text(team.nickname(), font, color, place(32.0, 134.0), y + 12.0, 134.0, 24.0, align);
            if slate.is_followed(team) {
                self.star(place(35.0 + self.width(team.nickname(), font), 16.0), y + 12.0, 24.0);
            }
            self.text(&team.record, &self.fonts.small, SOFT, place(0.0, 80.0), y + 42.0, 80.0, 28.0, align);
            if let Some(score) = team.score {
                let x = if home { MIDDLE + 14.0 } else { MIDDLE - 14.0 - 60.0 };
                self.light(flash[index], x, y + 41.0, 60.0, 30.0);
                self.text(&score.to_string(), &self.fonts.display, color, x, y + 41.0, 60.0, 30.0, 1);
            }
        }
        let scored = game.has_score();
        if scored {
            self.text("–", &self.fonts.regular, SOFT, MIDDLE - 14.0, y + 41.0, 28.0, 30.0, 1);
        }
        self.pill(game.state, status, MIDDLE, y + if scored { 81.0 } else { 45.0 }, 1);
        let Some(index) = index else { return };
        // Without a choice, the taskbar shows the followed team's game already.
        if can_pin && (slate.has_pin() || slate.current().is_none_or(|current| current.id != game.id)) {
            let pinned = slate.is_pinned(game);
            let (text, label) = if pinned {
                ("Đang theo dõi", "Đang theo dõi: bấm để thôi hiện trận này trên taskbar")
            } else {
                ("Theo dõi", "Theo dõi: hiện trận này trên taskbar")
            };
            self.button(Item::Pin(index), text, label, pinned, LEFT, y + 78.0, if pinned { 100.0 } else { 76.0 });
        }
        self.text(if opened { ICON_CLOSE } else { ICON_OPEN }, &self.fonts.tiny_icon, SOFT, RIGHT - 12.0, y + 78.0, 12.0, 28.0, 1);
    }

    fn body(&mut self, game: &Game, tab: Tab, details: &Loaded<Details>, top: f32) {
        let message = match (tab, details) {
            (Tab::Summary, _) => {
                let mut y = top;
                if has_periods(game) {
                    self.periods(game, y);
                    y += 92.0;
                }
                if has_leaders(game) {
                    self.leaders(game, y);
                    return;
                }
                if y > top { return } else { "Chưa có dữ liệu" }
            }
            (_, Loaded::Loading) => "Đang tải…",
            (_, Loaded::Failed) => "Chưa tải được. Bấm tab để thử lại.",
            (Tab::Stats, Loaded::Ready(details)) if !details.stats.is_empty() => {
                self.comparison(game, details, top);
                return;
            }
            (Tab::BoxScore, Loaded::Ready(details)) if !details.away.is_empty() || !details.home.is_empty() => {
                let mut y = top;
                for (team, players) in [(&game.away, &details.away), (&game.home, &details.home)] {
                    y = self.box_score(team, players, y) + 8.0;
                }
                return;
            }
            (Tab::Plays, Loaded::Ready(details)) if !details.plays.is_empty() => {
                for (index, play) in details.plays.iter().enumerate() {
                    let y = top + index as f32 * PLAY;
                    if y + PLAY < self.page.0 || y > self.page.1 {
                        continue;
                    }
                    self.text(&play.time, &self.fonts.small, SOFT, LEFT, y, 58.0, PLAY, 0);
                    let area = self.area(LEFT + 60.0, y, 218.0, PLAY);
                    self.canvas.wrapped_text(self.fonts, &play.text, &self.fonts.small, TEXT, area);
                    self.text(&play.score, &self.fonts.small, SOFT, RIGHT - 56.0, y, 56.0, PLAY, 2);
                }
                return;
            }
            _ => "Chưa có dữ liệu",
        };
        self.text(message, &self.fonts.regular, SOFT, LEFT, top, RIGHT - LEFT, MESSAGE, 1);
    }

    fn periods(&mut self, game: &Game, top: f32) {
        let count = game.away.periods.len().max(game.home.periods.len()).max(4);
        // The last column is the total.
        let width = ((RIGHT - LEFT - 76.0) / (count + 1) as f32).min(48.0);
        let first = RIGHT - width * (count + 1) as f32;
        for index in 0..=count {
            let name = if index == count { "Tổng".into() } else { nbacore::espn::period_name(index as i32 + 1) };
            let x = first + index as f32 * width;
            self.text(&name, &self.fonts.small, SOFT, x - 10.0, top + 2.0, width + 10.0, 24.0, 2);
            let points = [&game.away, &game.home].map(|team| {
                if index == count { team.score } else { team.periods.get(index).map(|points| *points as i32) }
            });
            for line in 0..2 {
                // The better one of each period stands out.
                let better = points[line] > points[1 - line];
                let (font, color) = if better { (&self.fonts.strong_score, TEXT) } else { (&self.fonts.score, SOFT) };
                let text = points[line].map_or("–".into(), |points| points.to_string());
                self.text(&text, font, color, x, top + 26.0 + line as f32 * 28.0, width, 28.0, 2);
            }
        }
        for (line, team) in [&game.away, &game.home].into_iter().enumerate() {
            let y = top + 26.0 + line as f32 * 28.0;
            self.logo(team.logo_url(true).as_deref(), LEFT - 3.0, y + 2.0);
            self.text(&team.abbreviation, &self.fonts.regular, TEXT, LEFT + 30.0, y, 44.0, 28.0, 0);
        }
    }

    fn leaders(&self, game: &Game, top: f32) {
        const LABEL: f32 = 56.0;
        const VALUE: f32 = 34.0; // for averages like "26,6"
        let name = (RIGHT - LEFT - LABEL) / 2.0 - VALUE - 2.0;
        self.line(top);
        let title = if game.state == State::Scheduled { "Trung bình mùa này" } else { "Dẫn đầu trận" };
        let small = &self.fonts.small;
        self.text(title, small, SOFT, LEFT, top + 6.0, RIGHT - LEFT, 24.0, 1);
        self.text(&game.away.abbreviation, small, SOFT, LEFT, top + 6.0, name, 24.0, 0);
        self.text(&game.home.abbreviation, small, SOFT, LEFT, top + 6.0, RIGHT - LEFT, 24.0, 2);
        for (index, label) in ["Điểm", "Rebound", "Kiến tạo"].into_iter().enumerate() {
            let y = top + 30.0 + index as f32 * 24.0;
            self.text(label, small, SOFT, MIDDLE - LABEL / 2.0, y, LABEL, 24.0, 1);
            for (team, home) in [(&game.away, false), (&game.home, true)] {
                let Some(leader) = &team.leaders[index] else { continue };
                // "S. Gilgeous-Alexander" loses the initial if it does not fit.
                let fits = self.width(&leader.player, small) <= name;
                let player = if fits { &*leader.player } else { leader.player.split_once(". ").map_or(&*leader.player, |p| p.1) };
                let (name_x, value_x, align) = if home {
                    (RIGHT - name, MIDDLE + LABEL / 2.0, 2)
                } else {
                    (LEFT, MIDDLE - LABEL / 2.0 - VALUE, 0)
                };
                self.text(player, small, TEXT, name_x, y, name, 24.0, align);
                self.text(&leader.value, &self.fonts.medium, TEXT, value_x, y, VALUE, 24.0, 1);
            }
        }
    }

    fn comparison(&self, game: &Game, details: &Details, top: f32) {
        let small = &self.fonts.small;
        let title = if game.state == State::Scheduled { "Trung bình mùa này" } else { "Trong trận này" };
        self.text(&game.away.abbreviation, small, SOFT, LEFT, top, 60.0, STAT_ROW, 0);
        self.text(title, small, SOFT, LEFT, top, RIGHT - LEFT, STAT_ROW, 1);
        self.text(&game.home.abbreviation, small, SOFT, RIGHT - 60.0, top, 60.0, STAT_ROW, 2);
        for (index, stat) in details.stats.iter().enumerate() {
            let y = top + STAT_ROW + index as f32 * COMPARISON;
            if y + COMPARISON < self.page.0 || y > self.page.1 {
                continue;
            }
            self.text(stat.label, small, SOFT, LEFT, y, RIGHT - LEFT, 24.0, 1);
            // Two parts of one line, as long as the teams' values.
            let (gap, whole) = (4.0, RIGHT - LEFT);
            let away = ((whole - gap) * stat.share).clamp(3.0, whole - gap - 3.0);
            let bar = |better| if better { TEXT } else { FAINT };
            self.fill(LEFT, y + 26.0, away, 3.0, 1.5, bar(stat.away_better));
            self.fill(LEFT + away + gap, y + 26.0, whole - gap - away, 3.0, 1.5, bar(stat.home_better));
            for (value, better, align) in [(&stat.away, stat.away_better, 0), (&stat.home, stat.home_better, 2)] {
                let (font, color) = if better { (&self.fonts.medium, TEXT) } else { (&self.fonts.regular, SOFT) };
                self.text(value, font, color, LEFT, y, RIGHT - LEFT, 24.0, align);
            }
        }
    }

    /// Returns where it ends.
    fn box_score(&self, team: &Team, players: &[Player], top: f32) -> f32 {
        if players.is_empty() {
            return top;
        }
        let right = [RIGHT - 160.0, RIGHT - 118.0, RIGHT - 58.0, RIGHT];
        let small = &self.fonts.small;
        self.text(team.nickname(), &self.fonts.medium, TEXT, LEFT, top, 140.0, STAT_ROW, 0);
        for (x, name) in right.into_iter().zip(["Phút", "Điểm", "Rebound", "Kiến tạo"]) {
            self.text(name, small, SOFT, x - 60.0, top, 60.0, STAT_ROW, 2);
        }
        for (index, player) in players.iter().enumerate() {
            let y = top + (index + 1) as f32 * STAT_ROW;
            if y + STAT_ROW < self.page.0 || y > self.page.1 {
                continue;
            }
            self.text(&player.name, small, TEXT, LEFT, y, 144.0, STAT_ROW, 0);
            for (x, value) in right.into_iter().zip(&player.stats) {
                self.text(value, small, TEXT, x - 40.0, y, 40.0, STAT_ROW, 2);
            }
        }
        top + (players.len() + 1) as f32 * STAT_ROW
    }

    /// Each team's color from its side of the card, weak enough to keep the text readable.
    fn team_glows(&self, game: &Game, y: f32, height: f32) {
        let colors = |team: &Team| teams::colors(&team.abbreviation);
        let (Some(away), Some(home)) = (colors(&game.away), colors(&game.home)) else { return };
        let Some([away, home]) = color::tints(away, home) else { return };
        let area = self.area(PADDING, y, INNER, height);
        for (tint, from_right) in [(away, false), (home, true)] {
            self.canvas.glow_from_edge(area, CARD_RADIUS * self.s, area.Width * 0.48, color::TINT_ALPHA << 24 | tint, from_right);
        }
    }

    fn standings(&mut self, rows: &[Row], top: f32, slate: &Slate) {
        const NAME: f32 = PADDING + 51.0;
        let mut y = top;
        self.card(PADDING, y, INNER, rows.len() as f32 * ROW + 3.0 * HEADING + PADDING, false);
        for (index, row) in rows.iter().enumerate() {
            let group = match index {
                0 => "Vào thẳng playoffs",
                6 => "Đá play-in",
                10 => "Ngoài playoffs",
                _ => "",
            };
            if !group.is_empty() {
                if index > 0 {
                    self.canvas.fill(self.area(LEFT, y + 2.0, RIGHT - LEFT, 1.0 / self.s), FAINT);
                }
                self.text(group, &self.fonts.small, SOFT, LEFT, y + 2.0, 200.0, HEADING - 2.0, 0);
                y += HEADING;
            }
            let followed = slate.is_followed(&row.team);
            if followed {
                self.fill(PADDING + 2.0, y, INNER - 4.0, ROW, BUTTON_RADIUS, HOVER);
            }
            self.text(&(index + 1).to_string(), &self.fonts.small, SOFT, PADDING + 3.0, y, 17.0, ROW, 2);
            self.logo(row.team.logo_url(true).as_deref(), PADDING + 23.0, y + 8.0);
            let room = WINS - self.width(&row.record, &self.fonts.regular) - 2.0 - NAME - if followed { 18.0 } else { 0.0 };
            let name = row.team.display_name();
            // Slightly smaller than other text, so that even "Minnesota Timberwolves" fits.
            let name = if self.width(name, &self.fonts.widget) <= room { name } else { row.team.nickname() };
            self.text(name, &self.fonts.widget, TEXT, NAME, y, room, ROW, 0);
            if followed {
                self.star(NAME + 2.0 + self.width(name, &self.fonts.widget), y, ROW);
            }
            for (right, value) in [(WINS, &row.record), (BEHIND, &row.games_behind), (STREAK, &row.streak)] {
                self.text(value, &self.fonts.regular, TEXT, right - 60.0, y, 60.0, ROW, 2);
            }
            y += ROW;
        }
    }

    fn settings(&mut self, top: f32, followed: &[String], on_left: bool, autostart: bool) {
        self.text("Đội theo dõi", &self.fonts.heading, TEXT, LEFT, top, INNER, 24.0, 0);
        self.text("Trận của các đội này luôn hiện trước, cả trên taskbar.", &self.fonts.small, SOFT, LEFT, top + 24.0, INNER, 20.0, 0);
        for (index, (abbreviation, name)) in teams::ALL.iter().enumerate() {
            let (x, y) = (PADDING + (index % TILE_COLUMNS) as f32 * TILE.0 + 2.0,
                top + SETTINGS_TOP + (index / TILE_COLUMNS) as f32 * TILE.1);
            let (width, height) = (TILE.0 - 4.0, TILE.1 - 4.0);
            let item = Item::Team(index);
            let on = followed.iter().any(|team| team == abbreviation);
            let label = if on { format!("{name}, đang theo dõi") } else { name.to_string() };
            self.page_hit(item, &label, true, rect(x, y, width, height));
            self.card(x, y, width, height, self.selected == Some(item));
            self.logo(Some(&teams::logo_url(abbreviation, true)), x + (width - logo::WIDTH) / 2.0, y + 5.0);
            self.text(abbreviation, &self.fonts.small, TEXT, x, y + 28.0, width, 16.0, 1);
            if on {
                self.star(x + width - 16.0, y + 2.0, 16.0);
            }
        }
        let y = top + SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0;
        self.switch(Item::SideSwitch, "Đặt widget bên trái taskbar", y, on_left);
        self.switch(Item::AutostartSwitch, "Khởi động cùng Windows", y + SWITCH, autostart);
    }

    fn switch(&mut self, item: Item, label: &str, y: f32, on: bool) {
        let read = format!("{label}, {}", if on { "đang bật" } else { "đang tắt" });
        self.page_hit(item, &read, false, rect(PADDING, y, INNER, SWITCH - 4.0));
        self.card(PADDING, y, INNER, SWITCH - 4.0, self.selected == Some(item));
        self.text(label, &self.fonts.regular, TEXT, LEFT, y, INNER, SWITCH - 4.0, 0);
        let (x, y) = (RIGHT - 40.0, y + (SWITCH - 4.0 - 20.0) / 2.0);
        if on {
            self.fill(x, y, 40.0, 20.0, 10.0, ACCENT);
            self.fill(x + 24.0, y + 4.0, 12.0, 12.0, 6.0, ON_ACCENT);
        } else {
            self.canvas.outline(self.area(x + 0.5, y + 0.5, 39.0, 19.0), 9.5 * self.s, self.s, SOFT);
            self.fill(x + 4.0, y + 4.0, 12.0, 12.0, 6.0, SOFT);
        }
    }
}

/// Right edges of the columns of the standings.
const STREAK: f32 = RIGHT + 8.0;
const WINS: f32 = STREAK - 106.0;
const BEHIND: f32 = STREAK - 42.0;
