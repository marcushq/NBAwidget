//! The flyout with games, standings and settings, opened next to the taskbar and closed by clicking elsewhere.
//! Follows Windows 11's Fluent look: cards, the user's accent color and Segoe Fluent Icons. It draws its own corners
//! and shadow, as Windows only offers corners of 8 px, and none before Windows 11.
//! Its controls are at the bottom, which stays in place while the page above changes height.

use super::gfx::{rect, Canvas, Font, Fonts};
use super::logos::Logos;
use super::taskbar::primary_monitor;
use super::widget::glow;
use super::util::{accent, animations_on, instance, now, to_local, wide};
use nbacore::game::{Game, State, Team};
use nbacore::rotator::Rotator;
use nbacore::standings::Row;
use nbacore::{color, logo, teams};
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Games";
const WIDTH: f32 = 380.0;
const PADDING: f32 = 8.0;
const INNER: f32 = WIDTH - 2.0 * PADDING;
const CARD: f32 = 60.0;
const LARGE_CARD: f32 = 116.0;
const CARD_GAP: f32 = 4.0;
/// The curves of the window and the cards inside run in parallel.
const WINDOW_RADIUS: f32 = CARD_RADIUS + PADDING;
const CARD_RADIUS: f32 = 12.0;
const BUTTON_RADIUS: f32 = 8.0;
/// Distance to the taskbar and the screen's edges, which the shadow may fill.
const GAP: f32 = 12.0;
/// The parts of an opened card.
const PERIODS: f32 = 76.0;
const LEADERS: f32 = 104.0;
/// Also the space for each group's name in the standings.
const HEADER: f32 = 28.0;
const RANK: f32 = 26.0;
const EMPTY: f32 = 52.0;
const TILE_COLUMNS: usize = 6;
const TILE: (f32, f32) = (INNER / TILE_COLUMNS as f32, 52.0);
const SETTINGS_TOP: f32 = 48.0;
const SWITCH: f32 = 44.0;
/// Day or conference, then the footer with tabs and settings.
const NAVIGATION: f32 = 44.0;
const FOOTER: f32 = 48.0;

const ICON_BACK: &str = "\u{E76B}";
const ICON_FORWARD: &str = "\u{E76C}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_OPEN: &str = "\u{E70D}";
const ICON_CLOSE: &str = "\u{E70E}";
const ICON_PIN: &str = "\u{E718}";
const ICON_UNPIN: &str = "\u{E77A}";
const ICON_STAR: &str = "\u{E735}";

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    /// Index into the games on screen.
    Game(usize),
    /// The pin of that game.
    Pin(usize),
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
    GamesTab,
    StandingsTab,
    Settings,
}

pub enum Page<'a> {
    Games {
        games: &'a [Game],
        /// Shown first and large. Only for the current day, whose games can also be pinned to the taskbar.
        featured: Option<usize>,
        /// The id of the game that shows its details.
        opened: Option<&'a str>,
        /// How brightly the away and home score of a game are lit up, from 0 to 100.
        flash: &'a dyn Fn(&Game) -> [u8; 2],
    },
    Standings { rows: &'a [Row], west: bool },
    Settings { favorites: &'a [String], on_left: bool, autostart: bool },
}

pub struct Content<'a> {
    pub page: Page<'a>,
    /// Shown instead of an empty list.
    pub message: &'a str,
    pub title: &'a str,
    pub day: &'a str,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// On another day, offers the way back.
    pub away_from_today: bool,
    pub status: &'a str,
    /// Offers to try again: the scores are old, or there is nothing to show.
    pub offline: bool,
    pub failed: bool,
    /// The list still shows the previous day.
    pub loading: bool,
    pub rotator: &'a Rotator,
    pub dark: bool,
}

struct Hit {
    item: Item,
    area: RectF,
    /// Scrolls with the page, as opposed to the controls below it.
    in_page: bool,
    /// For screen readers, and as a tooltip where the control has no text.
    label: String,
    tooltip: bool,
}

pub struct GamesWindow {
    pub window: HWND,
    anchor_right: i32,
    scale: f32,
    /// Lies below the window and owns it, so both stay together.
    shadow: HWND,
    shadow_size: (i32, i32),
    /// Under the mouse or chosen with the arrow keys.
    pub selected: Option<Item>,
    /// Everything that can be clicked, from top to bottom, at 100% scale.
    hits: Vec<Hit>,
    page_height: f32,
    scroll: f32,
    /// Chosen with the keyboard, which needs a visible focus.
    focus: bool,
    /// Bring the selected game into view, as its card has grown.
    pub reveal: bool,
    /// Last seen on the screen.
    mouse: (i32, i32),
    tooltip: HWND,
    tooltip_item: Option<Item>,
    title: String,
    canvas: Option<Canvas>,
}

fn create_tooltip(owner: HWND, dark: bool) -> HWND {
    unsafe {
        let classes = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_BAR_CLASSES };
        InitCommonControlsEx(&classes);
        // Windows destroys it together with its owner.
        let tooltip = CreateWindowExW(WS_EX_TOPMOST, TOOLTIPS_CLASSW, null(), WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
            CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, owner, null_mut(), instance(), null());
        if dark {
            SetWindowTheme(tooltip, wide("DarkMode_Explorer").as_ptr(), null());
        }
        tooltip
    }
}

impl GamesWindow {
    /// `anchor_right`: right edge to line up with, in physical pixels.
    pub fn open(anchor_right: i32, scale: f32, dark: bool) -> GamesWindow {
        let create = |class: &str, style: u32, owner: HWND| unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | style, wide(class).as_ptr(), null(), WS_POPUP,
                0, 0, 0, 0, owner, null_mut(), instance(), null())
        };
        let shadow = create("Static", WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, null_mut()); // clicks fall through
        let window = create(CLASS, 0, shadow);
        GamesWindow {
            window, anchor_right, scale, shadow, shadow_size: (0, 0), selected: None, hits: vec![], page_height: 0.0, scroll: 0.0,
            focus: false, reveal: false, mouse: (0, 0), tooltip: create_tooltip(window, dark), tooltip_item: None, title: String::new(), canvas: None,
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
                let margin = (GAP * self.scale) as i32;
                for (window, margin) in [(self.shadow, margin), (self.window, 0)] {
                    SetWindowPos(window, null_mut(), target.left - margin, target.top - margin + offset as i32, 0, 0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            };
            const DURATION: f32 = 0.167;
            if animate {
                move_to(distance);
            }
            ShowWindow(self.shadow, SW_SHOWNOACTIVATE);
            ShowWindow(self.window, SW_SHOW);
            SetForegroundWindow(self.window);
            if animate {
                let start = Instant::now();
                loop {
                    DwmFlush(); // waits for the next screen refresh, however fast the screen is
                    let left = (1.0 - start.elapsed().as_secs_f32() / DURATION).max(0.0);
                    move_to(distance * left * left * left);
                    if left == 0.0 {
                        break;
                    }
                }
            }
        }
    }

    /// Redrawn only when the window's size changes.
    fn draw_shadow(&mut self, x: i32, y: i32, width: i32, height: i32) {
        const STEPS: i32 = 12;
        let margin = (GAP * self.scale) as i32;
        if self.shadow_size != (width, height) {
            self.shadow_size = (width, height);
            let canvas = Canvas::new(width + 2 * margin, height + 2 * margin);
            canvas.clear(0);
            for step in 0..STEPS {
                // Each a little smaller than the last one, so they add up towards the window.
                let inset = margin as f32 * step as f32 / STEPS as f32;
                let area = rect(inset, inset, canvas.width as f32 - 2.0 * inset, canvas.height as f32 - 2.0 * inset);
                let alpha = 1 + step as u32 / 2;
                canvas.round_rect(area, WINDOW_RADIUS * self.scale + margin as f32 - inset, alpha << 24, None);
            }
            canvas.present(self.shadow, x - margin, y - margin, 255);
        }
        unsafe { SetWindowPos(self.shadow, null_mut(), x - margin, y - margin, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    pub fn close(self) {
        unsafe { DestroyWindow(self.shadow) }; // and the window it owns
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<Item> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let in_page = y < PADDING + self.page_height;
        self.hits.iter()
            .filter(|hit| hit.in_page == in_page) // the page can be scrolled below the controls
            // The last one, because a pin lies on top of its card.
            .rfind(|Hit { area: r, .. }| x >= r.X && x < r.X + r.Width && y >= r.Y && y < r.Y + r.Height)
            .map(|hit| hit.item)
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount; // draw() keeps it in range
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll = 0.0;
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
        let Some(current) = self.hits.iter().find(|hit| Some(hit.item) == self.selected) else {
            return self.select_next(step as isize);
        };
        let (x, y) = center(&current.area);
        let distance = |hit: &Hit| {
            let (other_x, other_y) = center(&hit.area);
            if matches!(hit.item, Item::Pin(_)) {
                return None; // reached with Tab, or P for the selected game
            }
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

    pub fn select_next(&mut self, step: isize) {
        if self.hits.is_empty() {
            return;
        }
        let current = self.hits.iter().position(|hit| Some(hit.item) == self.selected);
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
            let top = hit.area.Y - PADDING + self.scroll;
            self.scroll = self.scroll.clamp((top + hit.area.Height - self.page_height).min(top), top);
        }
    }

    pub fn draw(&mut self, content: &Content, fonts: &Fonts, logos: &mut Logos) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, s, gap) = (monitor.rcWork, self.scale, GAP);
        let cards = match &content.page {
            Page::Games { games, featured, opened, .. } => lay_out(games, *featured, *opened),
            _ => vec![],
        };
        let full = match &content.page {
            Page::Games { .. } if !cards.is_empty() => cards.last().map_or(0.0, |card| card.top + card.height),
            Page::Standings { rows, .. } if !rows.is_empty() => HEADER + rows.len() as f32 * RANK + 2.0 * HEADER + 6.0,
            Page::Settings { .. } => {
                SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0 + 2.0 * SWITCH
            }
            _ => EMPTY,
        };
        // The settings have nothing to navigate.
        let navigation = if matches!(content.page, Page::Settings { .. }) { PADDING } else { NAVIGATION };
        let room = (work.bottom - work.top) as f32 / s - 2.0 * gap - PADDING - navigation - FOOTER;
        self.page_height = full.min(room.max(CARD));
        if std::mem::take(&mut self.reveal) {
            let selected = cards.iter().find(|c| matches!(self.selected, Some(Item::Game(i) | Item::Pin(i)) if i == c.index));
            if let Some(card) = selected {
                self.scroll = self.scroll.clamp((card.top + card.height - self.page_height).min(card.top), card.top);
            }
        }
        self.scroll = self.scroll.clamp(0.0, full - self.page_height);
        self.hits.clear();

        let total = PADDING + self.page_height + navigation + FOOTER;
        let (width, height) = ((WIDTH * s) as i32, (total * s) as i32);
        let canvas = match self.canvas.take() {
            Some(canvas) if (canvas.width, canvas.height) == (width, height) => canvas,
            _ => Canvas::new(width, height),
        };
        let colors = Colors::new(content.dark);
        canvas.clear(0);
        let whole = rect(0.5, 0.5, width as f32 - 1.0, height as f32 - 1.0);
        canvas.round_rect(whole, WINDOW_RADIUS * s, colors.background, None);
        let mut pen = Pen { canvas: &canvas, fonts, logos, s, dark: content.dark, colors, hits: &mut self.hits, selected: self.selected };

        canvas.clip(Some(pen.area(0.0, PADDING, WIDTH, self.page_height)));
        let top = PADDING - self.scroll;
        match &content.page {
            Page::Games { games, featured, flash, .. } if !games.is_empty() => {
                if content.loading {
                    (pen.colors.text, pen.colors.soft) = (pen.colors.faint, pen.colors.faint);
                }
                for card in &cards {
                    let (game, y) = (&games[card.index], top + card.top);
                    let label = describe(game, content.rotator);
                    let area = rect(PADDING, y, INNER, card.height);
                    if game.has_details() || featured.is_some() {
                        pen.hits.push(Hit { item: Item::Game(card.index), area, in_page: true, label, tooltip: false });
                    }
                    if y + card.height > PADDING && y < PADDING + self.page_height {
                        pen.game(game, card, y, featured.is_some(), flash(game), content.rotator);
                    } else if featured.is_some() {
                        pen.pin_hit(game, card, y, content.rotator);
                    }
                }
                pen.colors = Colors::new(content.dark);
            }
            Page::Standings { rows, .. } if !rows.is_empty() => pen.standings(rows, top, full, content.rotator),
            Page::Settings { favorites, on_left, autostart } => pen.settings(top, favorites, *on_left, *autostart),
            _ => {
                pen.card(PADDING, PADDING, INNER, EMPTY, false);
                if content.failed {
                    pen.text(content.message, &fonts.regular, pen.colors.soft, PADDING + 12.0, PADDING, INNER - 108.0, EMPTY, 0);
                    pen.button(Item::Retry, "Thử lại", PADDING + INNER - 88.0, PADDING + 10.0, 80.0, pen.colors.accent);
                    if let Some(hit) = pen.hits.last_mut() {
                        hit.in_page = true;
                    }
                } else {
                    pen.text(content.message, &fonts.regular, pen.colors.soft, PADDING, PADDING, INNER, EMPTY, 1);
                }
            }
        }
        if full > self.page_height {
            let length = (self.page_height * self.page_height / full).max(24.0);
            let offset = self.scroll / (full - self.page_height) * (self.page_height - length);
            canvas.round_rect(pen.area(WIDTH - 5.0, PADDING + offset, 3.0, length), 1.5 * s, pen.colors.faint, None);
        }
        canvas.clip(None);

        let y = PADDING + self.page_height + 6.0;
        match &content.page {
            Page::Games { .. } => {
                pen.icon_button(Item::Previous, ICON_BACK, "Xem ngày trước", PADDING, y, content.can_go_back);
                pen.icon_button(Item::Next, ICON_FORWARD, "Xem ngày sau", PADDING + 160.0, y, content.can_go_forward);
                pen.text(content.day, &fonts.semibold, pen.colors.text, PADDING + 32.0, y, 128.0, 32.0, 1);
                if content.away_from_today {
                    pen.button(Item::Today, "Về hiện tại", PADDING + INNER - 92.0, y, 92.0, pen.colors.accent);
                }
            }
            Page::Standings { west, .. } => {
                pen.choice(Item::East, "Miền Đông", PADDING, y, !west);
                pen.choice(Item::West, "Miền Tây", PADDING + 92.0, y, *west);
            }
            Page::Settings { .. } => {}
        }
        if !content.away_from_today && !matches!(content.page, Page::Settings { .. }) {
            let (x, width) = (PADDING + 200.0, INNER - 200.0 - 8.0);
            if content.offline && !content.failed {
                pen.text("Mất kết nối", &fonts.small, pen.colors.live, x, y, width - 72.0, 32.0, 2);
                pen.button(Item::Retry, "Thử lại", PADDING + INNER - 72.0, y, 72.0, pen.colors.accent);
            } else if matches!(content.page, Page::Games { .. }) {
                pen.text(content.status, &fonts.small, pen.colors.soft, x, y, width, 32.0, 2);
            }
        }

        let y = total - FOOTER;
        canvas.clip(Some(pen.area(0.0, y, WIDTH, FOOTER + 1.0)));
        canvas.round_rect(whole, WINDOW_RADIUS * s, pen.colors.footer, None);
        canvas.clip(None);
        canvas.outline(whole, WINDOW_RADIUS * s, 1.0, pen.colors.border);
        canvas.fill(pen.area(0.0, y, WIDTH, 1.0 / s), pen.colors.stroke);
        pen.tab(Item::GamesTab, "Trận đấu", PADDING, y + 6.0, matches!(content.page, Page::Games { .. }));
        pen.tab(Item::StandingsTab, "Xếp hạng", PADDING + 92.0, y + 6.0, matches!(content.page, Page::Standings { .. }));
        let on_settings = matches!(content.page, Page::Settings { .. });
        let x = PADDING + INNER - 36.0;
        pen.hit(Item::Settings, "Cài đặt", true, x, y + 6.0, 36.0, 36.0);
        pen.text(ICON_SETTINGS, &fonts.icon, pen.colors.text, x, y + 6.0, 36.0, 34.0, 1);
        if on_settings {
            pen.fill(x + 10.0, y + 37.0, 16.0, 3.0, 1.5, pen.colors.accent);
        }
        let (text_color, selected) = (pen.colors.text, self.selected);
        let hit = self.hits.iter().find(|hit| Some(hit.item) == selected);
        if let Some(hit) = hit.filter(|_| self.focus) {
            if hit.in_page {
                canvas.clip(Some(rect(0.0, (PADDING - 2.0) * s, WIDTH * s, (self.page_height + 4.0) * s)));
            }
            let r = &hit.area;
            let area = rect((r.X + 1.0) * s, (r.Y + 1.0) * s, (r.Width - 2.0) * s, (r.Height - 2.0) * s);
            let on_card = hit.in_page && !matches!(hit.item, Item::Pin(_) | Item::Retry);
            let radius = if on_card { CARD_RADIUS } else { BUTTON_RADIUS } - 1.0;
            canvas.outline(area, radius * s, 2.0 * s, text_color);
            canvas.clip(None);
        }

        // Screen readers read the title aloud when it changes, which tells what the keyboard is on.
        let title = match hit.filter(|_| self.focus) {
            Some(hit) => format!("{}: {}", content.title, hit.label),
            None => content.title.to_string(),
        };
        if self.title != title {
            unsafe { SetWindowTextW(self.window, wide(&title).as_ptr()) };
            self.title = title;
        }
        self.update_tooltip();
        let gap = (gap * s) as i32;
        let x = (self.anchor_right.min(work.right - gap) - width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - height };
        self.draw_shadow(x, y, width, height);
        canvas.present(self.window, x, y, 255);
        self.canvas = Some(canvas);
    }
}

impl GamesWindow {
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

/// The pin, followed by the arrow that says the card can be opened.
fn pin_place(card: &Card, top: f32) -> (f32, f32) {
    if card.large { (PADDING + INNER / 2.0 - 24.0, top + 78.0) } else { (PADDING + INNER - 8.0 - 48.0, top + 32.0) }
}

/// Where a game's card goes on the page.
struct Card {
    index: usize,
    top: f32,
    height: f32,
    large: bool,
    opened: bool,
}

fn lay_out(games: &[Game], featured: Option<usize>, opened: Option<&str>) -> Vec<Card> {
    let others = (0..games.len()).filter(|index| Some(*index) != featured);
    let mut top = 0.0;
    featured.into_iter().chain(others).map(|index| {
        let game = &games[index];
        let (large, opened) = (Some(index) == featured, opened == Some(&*game.id) && game.has_details());
        let mut height = if large { LARGE_CARD } else { CARD };
        if opened {
            height += if has_periods(game) { PERIODS } else { 0.0 } + if has_leaders(game) { LEADERS } else { 0.0 };
        }
        let card = Card { index, top, height, large, opened };
        top += height + CARD_GAP;
        card
    }).collect()
}

fn live_leader(game: &Game) -> Option<&Team> {
    match (game.state, game.away_leads(), game.home_leads()) {
        (State::Live, true, _) => Some(&game.away),
        (State::Live, _, true) => Some(&game.home),
        _ => None,
    }
}

fn has_periods(game: &Game) -> bool {
    !game.away.periods.is_empty() && !game.home.periods.is_empty()
}

fn has_leaders(game: &Game) -> bool {
    [&game.away, &game.home].iter().any(|team| team.leaders.iter().any(Option::is_some))
}

fn describe(game: &Game, rotator: &Rotator) -> String {
    let side = |team: &Team| match team.score {
        Some(score) => format!("{} {score}", team.display_name()),
        None => team.display_name().to_string(),
    };
    let pinned = if rotator.is_pinned(game) { ", đang ghim" } else { "" };
    let status = game.display_status(to_local(game.start), now().0);
    format!("{}, {}, {status}{pinned}", side(&game.away), side(&game.home))
}

/// Windows 11's own values for these roles.
#[derive(Clone, Copy)]
struct Colors {
    background: u32,
    border: u32,
    text: u32,
    soft: u32,
    faint: u32,
    card: u32,
    card_hover: u32,
    hover: u32,
    stroke: u32,
    footer: u32,
    accent: u32,
    on_accent: u32,
    live: u32,
}

impl Colors {
    fn new(dark: bool) -> Colors {
        if dark {
            Colors {
                background: 0xFF2C_2C2C, border: 0x2EFF_FFFF, text: 0xFFFF_FFFF, soft: 0xC5FF_FFFF, faint: 0x5DFF_FFFF, card: 0x0DFF_FFFF,
                card_hover: 0x1AFF_FFFF, hover: 0x14FF_FFFF, stroke: 0x1500_0000, footer: 0x2600_0000, accent: accent(true),
                on_accent: 0xFF00_0000, live: 0xFFFF_6B6B,
            }
        } else {
            Colors {
                background: 0xFFF3_F3F3, border: 0x2600_0000, text: 0xE400_0000, soft: 0x9E00_0000, faint: 0x5C00_0000, card: 0xB3FF_FFFF,
                card_hover: 0xFFFF_FFFF, hover: 0x0F00_0000, stroke: 0x1400_0000, footer: 0x0A00_0000, accent: accent(false),
                on_accent: 0xFFFF_FFFF, live: 0xFFC4_2B1C,
            }
        }
    }
}

/// Draws in units of 100% scale.
struct Pen<'a> {
    canvas: &'a Canvas,
    fonts: &'a Fonts,
    logos: &'a mut Logos,
    s: f32,
    dark: bool,
    colors: Colors,
    hits: &'a mut Vec<Hit>,
    selected: Option<Item>,
}

impl<'a> Pen<'a> {
    fn area(&self, x: f32, y: f32, width: f32, height: f32) -> RectF {
        let s = self.s;
        rect(x * s, y * s, width * s, height * s)
    }

    fn fill(&self, x: f32, y: f32, width: f32, height: f32, radius: f32, color: u32) {
        self.canvas.round_rect(self.area(x, y, width, height), radius * self.s, color, None);
    }

    fn card(&self, x: f32, y: f32, width: f32, height: f32, hover: bool) {
        // Half a pixel in, so the one-pixel outline is sharp.
        let mut area = self.area(x, y, width, height);
        area = rect(area.X.round() + 0.5, area.Y.round() + 0.5, area.Width.round() - 1.0, area.Height.round() - 1.0);
        let color = if hover { self.colors.card_hover } else { self.colors.card };
        self.canvas.round_rect(area, CARD_RADIUS * self.s, color, Some(self.colors.stroke));
    }

    /// `align`: 0 left, 1 center, 2 right.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, text: &str, font: &Font, color: u32, x: f32, y: f32, width: f32, height: f32, align: i32) {
        self.canvas.text(self.fonts, text, font, color, self.area(x, y, width, height), align);
    }

    /// Makes an area below the page clickable and lights it up under the mouse.
    #[allow(clippy::too_many_arguments)]
    fn hit(&mut self, item: Item, label: &str, tooltip: bool, x: f32, y: f32, width: f32, height: f32) {
        self.hits.push(Hit { item, area: rect(x, y, width, height), in_page: false, label: label.into(), tooltip });
        if self.selected == Some(item) {
            self.fill(x, y, width, height, BUTTON_RADIUS, self.colors.hover);
        }
    }

    fn button(&mut self, item: Item, label: &str, x: f32, y: f32, width: f32, color: u32) {
        self.hit(item, label, false, x, y, width, 32.0);
        self.text(label, &self.fonts.regular, color, x, y, width, 32.0, 1);
    }

    fn icon_button(&mut self, item: Item, icon: &str, label: &str, x: f32, y: f32, enabled: bool) {
        if enabled {
            self.hit(item, label, true, x, y, 32.0, 32.0);
        }
        let color = if enabled { self.colors.text } else { self.colors.faint };
        self.text(icon, &self.fonts.small_icon, color, x, y, 32.0, 32.0, 1);
    }

    /// One of several; the current one is filled with the accent color.
    fn choice(&mut self, item: Item, label: &str, x: f32, y: f32, current: bool) {
        self.hit(item, label, false, x, y, 88.0, 32.0);
        if current {
            self.fill(x, y, 88.0, 32.0, BUTTON_RADIUS, self.colors.accent);
        }
        let color = if current { self.colors.on_accent } else { self.colors.text };
        self.text(label, &self.fonts.regular, color, x, y, 88.0, 32.0, 1);
    }

    /// The current one is underlined with the accent color.
    fn tab(&mut self, item: Item, label: &str, x: f32, y: f32, current: bool) {
        self.hit(item, label, false, x, y, 88.0, 36.0);
        let font = if current { &self.fonts.semibold } else { &self.fonts.regular };
        let color = if current { self.colors.text } else { self.colors.soft };
        self.text(label, font, color, x, y, 88.0, 34.0, 1);
        if current {
            self.fill(x + 36.0, y + 31.0, 16.0, 3.0, 1.5, self.colors.accent);
        }
    }

    fn logo(&mut self, url: Option<&str>, x: f32, y: f32) {
        self.logos.load(url, self.s);
        if let Some(image) = self.logos.ready(url) {
            self.canvas.logo(image, x * self.s, y * self.s, self.s);
        }
    }

    /// `behind`: grayed, as the team that is losing or has lost.
    #[allow(clippy::too_many_arguments)]
    fn team(&mut self, team: &Team, strong: bool, behind: bool, x: f32, y: f32, width: f32, stars: Option<&Rotator>) {
        self.logo(team.logo_url(self.dark).as_deref(), x, y);
        let font = if strong { &self.fonts.semibold } else { &self.fonts.regular };
        let color = if behind { self.colors.soft } else { self.colors.text };
        let (x, name) = (x + 38.0, team.display_name());
        self.text(name, font, color, x, y, width - 38.0, logo::HEIGHT, 0);
        if stars.is_some_and(|rotator| rotator.is_favorite(team)) {
            let end = x + self.fonts.width(name, font) / self.s + 5.0;
            self.text(ICON_STAR, &self.fonts.tiny_icon, self.colors.accent, end, y, 14.0, logo::HEIGHT, 0);
        }
    }

    fn game(&mut self, game: &Game, card: &Card, top: f32, pinnable: bool, flash: [u8; 2], rotator: &Rotator) {
        let hover = matches!(self.selected, Some(Item::Game(i) | Item::Pin(i)) if i == card.index);
        self.card(PADDING, top, INNER, card.height, hover);
        if card.large {
            if let Some([away, home]) = color::tints(&game.away.colors, &game.home.colors, self.dark) {
                self.team_glow(away, top, card.height, false);
                self.team_glow(home, top, card.height, true);
            }
        } else if let Some(tint) = live_leader(game).and_then(|team| color::tint(&team.colors, self.dark)) {
            self.team_glow(tint, top, card.height, false);
        }
        if card.large {
            self.large_game(game, top, flash, rotator);
        } else {
            self.small_game(game, top, flash, rotator);
        }
        self.leader_strip(game, card.large, top);

        let (pin_x, y) = pin_place(card, top);
        if game.has_details() {
            let icon = if card.opened { ICON_CLOSE } else { ICON_OPEN };
            self.text(icon, &self.fonts.tiny_icon, self.colors.soft, pin_x + 28.0, y, 20.0, 24.0, 1);
        }
        if pinnable {
            let pinned = rotator.is_pinned(game);
            self.pin_hit(game, card, top, rotator);
            let on_pin = self.selected == Some(Item::Pin(card.index));
            if on_pin {
                self.fill(pin_x, y, 28.0, 24.0, BUTTON_RADIUS, self.colors.hover);
            }
            if pinned || hover {
                let icon = if pinned && on_pin { ICON_UNPIN } else { ICON_PIN };
                let color = if pinned { self.colors.accent } else { self.colors.soft };
                self.text(icon, &self.fonts.small_icon, color, pin_x, y, 28.0, 24.0, 1);
            }
        }
        if card.opened {
            let mut y = top + if card.large { LARGE_CARD } else { CARD };
            if has_periods(game) {
                self.periods(game, y);
                y += PERIODS;
            }
            if has_leaders(game) {
                self.leaders(game, y);
            }
        }
    }

    fn pin_hit(&mut self, game: &Game, card: &Card, top: f32, rotator: &Rotator) {
        let (x, y) = pin_place(card, top);
        let label = if rotator.is_pinned(game) { "Bỏ ghim" } else { "Ghim lên taskbar" };
        self.hits.push(Hit {
            item: Item::Pin(card.index), area: rect(x, y, 28.0, 24.0), in_page: true, label: label.into(), tooltip: true,
        });
    }

    /// A tint of the team's color from one side, weak enough to keep the text readable.
    fn team_glow(&self, tint: u32, y: f32, height: f32, from_right: bool) {
        let alpha = color::tint_alpha(self.dark) << 24;
        let area = self.area(PADDING, y, INNER, height);
        self.canvas.glow_from_edge(area, CARD_RADIUS.min(height / 3.0) * self.s, area.Width * 0.48, alpha | tint, from_right);
    }

    /// In a live game, the leading team's color at its edge of the card.
    fn leader_strip(&self, game: &Game, large: bool, top: f32) {
        let Some(team) = live_leader(game) else { return };
        let Some(color) = color::visible(&team.colors, self.dark) else { return };
        let (x, y, height) = match (large, game.home_leads()) {
            (true, false) => (PADDING + 2.0, top + 14.0, 48.0),
            (true, true) => (PADDING + INNER - 5.0, top + 14.0, 48.0),
            (false, home) => (PADDING + 2.0, top + if home { 36.0 } else { 8.0 }, 16.0),
        };
        self.fill(x, y, 3.0, height, 1.5, 0xFF00_0000 | color);
    }

    fn light(&self, level: u8, x: f32, y: f32, width: f32, height: f32) {
        if level > 0 {
            self.fill(x, y, width, height, BUTTON_RADIUS, glow(self.colors.accent, level));
        }
    }

    /// `align`: of the text within the width.
    fn status(&self, game: &Game, x: f32, y: f32, width: f32, align: i32) {
        let status = game.display_status(to_local(game.start), now().0);
        let live = game.state == State::Live;
        let (font, color) = if live { (&self.fonts.semibold, self.colors.live) } else { (&self.fonts.regular, self.colors.soft) };
        self.text(&status, font, color, x, y, width, 24.0, align);
        if live {
            let text = self.fonts.width(&status, font) / self.s;
            let start = if align == 2 { x + width - text } else { x + (width - text) / 2.0 };
            self.fill(start - 11.0, y + 9.0, 6.0, 6.0, 3.0, self.colors.live);
        }
    }

    fn small_game(&mut self, game: &Game, top: f32, flash: [u8; 2], rotator: &Rotator) {
        let left = PADDING + 12.0;
        // Without a leader both teams are equally strong.
        let tied = !game.away_leads() && !game.home_leads();
        let sides = [(&game.away, game.away_leads(), flash[0]), (&game.home, game.home_leads(), flash[1])];
        for (line, (team, leads, flash)) in sides.into_iter().enumerate() {
            let y = top + 4.0 + line as f32 * 28.0;
            let behind = !leads && !tied;
            self.team(team, leads, behind, left, y, 204.0, Some(rotator));
            if let Some(score) = team.score {
                let font = if leads { &self.fonts.strong_score } else { &self.fonts.score };
                let color = if behind { self.colors.soft } else { self.colors.text };
                let text = score.to_string();
                let width = self.fonts.width(&text, font) / self.s;
                self.light(flash, left + 240.0 - width - 4.0, y + 1.0, width + 8.0, 22.0);
                self.text(&text, font, color, left + 200.0, y, 40.0, 24.0, 2);
            }
        }
        self.status(game, PADDING + INNER - 12.0 - 96.0, top + 4.0, 96.0, 2);
    }

    fn large_game(&mut self, game: &Game, top: f32, flash: [u8; 2], rotator: &Rotator) {
        let (left, right) = (PADDING + 12.0, PADDING + INNER - 12.0);
        let logo_width = 2.0 * logo::WIDTH;
        let tied = !game.away_leads() && !game.home_leads();
        for (team, leads, flash, home) in
            [(&game.away, game.away_leads(), flash[0], false), (&game.home, game.home_leads(), flash[1], true)]
        {
            let url = team.logo_url(self.dark);
            self.logos.load(url.as_deref(), self.s);
            if let Some(image) = self.logos.large(url.as_deref()) {
                // The air around the logo reaches into the margin, so the logo lines up better with the name.
                let x = if home { right - logo_width + 6.0 } else { left - 6.0 };
                self.canvas.logo(image, x * self.s, (top + 14.0) * self.s, self.s * 2.0);
            }
            let color = if leads || tied { self.colors.text } else { self.colors.soft };
            if let Some(score) = team.score {
                let x = if home { right - logo_width - 68.0 } else { left + logo_width + 4.0 };
                self.light(flash, x, top + 18.0, 64.0, 40.0);
                self.text(&score.to_string(), &self.fonts.display, color, x, top + 18.0, 64.0, 40.0, 1);
            }
            let align = if home { 2 } else { 0 };
            let name = team.nickname();
            self.text(name, &self.fonts.semibold, color, left, top + 66.0, right - left, 20.0, align);
            if rotator.is_favorite(team) {
                let width = self.fonts.width(name, &self.fonts.semibold) / self.s + 5.0;
                let x = if home { right - width - 12.0 } else { left + width };
                self.text(ICON_STAR, &self.fonts.tiny_icon, self.colors.accent, x, top + 66.0, 14.0, 20.0, 0);
            }
            self.text(&team.record, &self.fonts.small, self.colors.soft, left, top + 86.0, right - left, 16.0, align);
        }
        if game.state == State::Scheduled {
            let start = game.display_status(to_local(game.start), now().0);
            self.text(&start, &self.fonts.strong_score, self.colors.text, left + 68.0, top + 26.0, right - left - 136.0, 24.0, 1);
        } else {
            self.status(game, left + 122.0, top + 26.0, right - left - 244.0, 1);
        }
    }

    fn periods(&self, game: &Game, top: f32) {
        let (left, right) = (PADDING + 12.0, PADDING + INNER - 12.0);
        self.canvas.fill(self.area(left, top, right - left, 1.0 / self.s), self.colors.stroke);
        let count = game.away.periods.len().max(game.home.periods.len()).max(4);
        let width = ((right - left - 56.0) / count as f32).min(56.0);
        let first = right - width * count as f32;
        for index in 0..count {
            let name = match index {
                0..=3 => format!("Q{}", index + 1),
                4 => "OT".into(),
                _ => format!("{}OT", index - 3),
            };
            let x = first + index as f32 * width;
            self.text(&name, &self.fonts.small, self.colors.soft, x, top + 6.0, width, 20.0, 2);
            let points = [&game.away, &game.home].map(|team| team.periods.get(index).copied());
            for line in 0..2 {
                let y = top + 26.0 + line as f32 * 22.0;
                // The better one of each period stands out.
                let (font, color) = if points[line] > points[1 - line] {
                    (&self.fonts.semibold, self.colors.text)
                } else {
                    (&self.fonts.regular, self.colors.soft)
                };
                let text = points[line].map_or("–".into(), |points| points.to_string());
                self.text(&text, font, color, x, y, width, 22.0, 2);
            }
        }
        for (line, team) in [&game.away, &game.home].into_iter().enumerate() {
            let y = top + 26.0 + line as f32 * 22.0;
            self.text(&team.abbreviation, &self.fonts.regular, self.colors.text, left, y, 56.0, 22.0, 0);
        }
    }

    fn leaders(&self, game: &Game, top: f32) {
        const LABEL: f32 = 52.0;
        // Averages like "26,6" are longer than totals, so they are smaller.
        let averages = game.state == State::Scheduled;
        let (value_font, value_width) = if averages { (&self.fonts.small, 28.0) } else { (&self.fonts.semibold, 26.0) };
        let (left, right) = (PADDING + 12.0, PADDING + INNER - 12.0);
        let (middle, name) = ((left + right) / 2.0, (right - left - LABEL) / 2.0 - value_width - 2.0);
        self.canvas.fill(self.area(left, top, right - left, 1.0 / self.s), self.colors.stroke);
        let title = if averages { "Trung bình mùa này" } else { "Dẫn đầu trận" };
        let (small, soft) = (&self.fonts.small, self.colors.soft);
        self.text(title, small, soft, left, top + 6.0, right - left, 20.0, 1);
        self.text(&game.away.abbreviation, small, soft, left, top + 6.0, name, 20.0, 0);
        self.text(&game.home.abbreviation, small, soft, left, top + 6.0, right - left, 20.0, 2);
        for (index, label) in ["Điểm", "Rebound", "Kiến tạo"].into_iter().enumerate() {
            let y = top + 28.0 + index as f32 * 22.0;
            self.text(label, small, soft, middle - LABEL / 2.0, y, LABEL, 22.0, 1);
            for (team, home) in [(&game.away, false), (&game.home, true)] {
                let Some(leader) = &team.leaders[index] else { continue };
                // "S. Gilgeous-Alexander" loses the initial if it does not fit.
                let fits = self.fonts.width(&leader.player, small) / self.s <= name;
                let player = if fits { &*leader.player } else { leader.player.split_once(". ").map_or(&*leader.player, |p| p.1) };
                let (name_x, value_x, align) = if home {
                    (right - name, middle + LABEL / 2.0, 2)
                } else {
                    (left, middle - LABEL / 2.0 - value_width, 0)
                };
                self.text(player, small, self.colors.text, name_x, y, name, 22.0, align);
                self.text(&leader.value, value_font, self.colors.text, value_x, y, value_width, 22.0, 1);
            }
        }
    }

    fn standings(&mut self, rows: &[Row], top: f32, height: f32, rotator: &Rotator) {
        self.card(PADDING, top, INNER, height, false);
        let left = PADDING + 12.0;
        // Position from `left` and width: thắng-bại, số trận kém đội đầu, chuỗi.
        let columns = [(220.0, 44.0), (264.0, 36.0), (300.0, 40.0)];
        for ((x, width), label) in columns.into_iter().zip(["T-B", "Kém", "Chuỗi"]) {
            self.text(label, &self.fonts.small, self.colors.soft, left + x, top, width, HEADER, 2);
        }
        let mut y = top;
        for (index, row) in rows.iter().enumerate() {
            let group = match index {
                0 => "Vào thẳng playoffs",
                6 => "Đá play-in",
                10 => "Ngoài playoffs",
                _ => "",
            };
            if !group.is_empty() {
                if index > 0 {
                    self.canvas.fill(self.area(left, y + 2.0, INNER - 24.0, 1.0 / self.s), self.colors.faint);
                }
                self.text(group, &self.fonts.small, self.colors.soft, left, y + 1.0, 200.0, HEADER, 0);
                y += HEADER;
            }
            let favorite = rotator.is_favorite(&row.team);
            let colors = teams::colors(&row.team.abbreviation).filter(|_| favorite);
            if let Some(tint) = colors.and_then(|colors| color::tint(colors, self.dark)) {
                self.team_glow(tint, y, RANK, false);
            }
            let color = if favorite { self.colors.accent } else { self.colors.soft };
            self.text(&(index + 1).to_string(), &self.fonts.small, color, left - 2.0, y, 18.0, RANK, 2);
            // Bold with a colored rank; there is no room for the star.
            self.team(&row.team, favorite, false, left + 22.0, y + 1.0, 212.0, None);
            let font = if favorite { &self.fonts.semibold } else { &self.fonts.regular };
            for ((x, width), value) in columns.into_iter().zip([&row.record, &row.games_behind, &row.streak]) {
                self.text(value, font, self.colors.text, left + x, y, width, RANK, 2);
            }
            y += RANK;
        }
    }

    fn settings(&mut self, top: f32, favorites: &[String], on_left: bool, autostart: bool) {
        self.text("Đội yêu thích", &self.fonts.semibold, self.colors.text, PADDING + 4.0, top, INNER, 24.0, 0);
        self.text("Khi đội yêu thích đang đấu, widget chỉ hiện các trận đó.", &self.fonts.small,
            self.colors.soft, PADDING + 4.0, top + 22.0, INNER, 20.0, 0);
        for (index, (abbreviation, name)) in teams::ALL.iter().enumerate() {
            let x = PADDING + (index % TILE_COLUMNS) as f32 * TILE.0;
            let y = top + SETTINGS_TOP + (index / TILE_COLUMNS) as f32 * TILE.1;
            let (width, height) = (TILE.0 - 4.0, TILE.1 - 4.0);
            let item = Item::Team(index);
            let favorite = favorites.iter().any(|team| team == abbreviation);
            let label = if favorite { format!("{name}, yêu thích") } else { name.to_string() };
            self.hits.push(Hit { item, area: rect(x, y, width, height), in_page: true, label, tooltip: true });
            self.card(x, y, width, height, self.selected == Some(item));
            if favorite {
                let area = self.area(x + 1.0, y + 1.0, width - 2.0, height - 2.0);
                self.canvas.outline(area, (CARD_RADIUS - 1.0) * self.s, 2.0 * self.s, self.colors.accent);
            }
            self.logo(Some(&teams::logo_url(abbreviation, self.dark)), x + (width - logo::WIDTH) / 2.0, y + 5.0);
            let color = if favorite { self.colors.text } else { self.colors.soft };
            self.text(abbreviation, &self.fonts.small, color, x, y + 28.0, width, 18.0, 1);
        }
        let y = top + SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0;
        self.switch(Item::SideSwitch, "Đặt widget bên trái taskbar", y, on_left);
        self.switch(Item::AutostartSwitch, "Khởi động cùng Windows", y + SWITCH, autostart);
    }

    fn switch(&mut self, item: Item, label: &str, y: f32, on: bool) {
        let height = SWITCH - 4.0;
        let state = format!("{label}, {}", if on { "bật" } else { "tắt" });
        self.hits.push(Hit { item, area: rect(PADDING, y, INNER, height), in_page: true, label: state, tooltip: false });
        self.card(PADDING, y, INNER, height, self.selected == Some(item));
        self.text(label, &self.fonts.regular, self.colors.text, PADDING + 12.0, y, INNER - 80.0, height, 0);
        let (x, y) = (PADDING + INNER - 52.0, y + (height - 20.0) / 2.0);
        if on {
            self.fill(x, y, 40.0, 20.0, 10.0, self.colors.accent);
            self.fill(x + 24.0, y + 4.0, 12.0, 12.0, 6.0, self.colors.on_accent);
        } else {
            self.canvas.outline(self.area(x + 0.5, y + 0.5, 39.0, 19.0), 9.5 * self.s, self.s, self.colors.soft);
            self.fill(x + 4.0, y + 4.0, 12.0, 12.0, 6.0, self.colors.soft);
        }
    }
}
