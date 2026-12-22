//! The window with all games and the standings, opened next to the taskbar and closed by clicking elsewhere.
//! Its controls are at the bottom, which stays in place while the list above changes height.

use super::gfx::{rect, Canvas, Fonts};
use super::logos::Logos;
use super::taskbar::primary_monitor;
use super::util::{instance, now, to_local, wide};
use super::widget::LOGO;
use nbacore::game::{Game, Team};
use nbacore::rotator::Rotator;
use nbacore::standings::Row;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Games";
const WIDTH: f32 = 340.0;
const PADDING: f32 = 9.0;
const INNER: f32 = WIDTH - 2.0 * PADDING;
const GAME: f32 = 56.0;
const HEADER: f32 = 24.0;
const RANK: f32 = 26.0;
const EMPTY: f32 = 44.0;
/// Two lines of controls: day or conference, then tabs and settings.
const CONTROLS: f32 = 74.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    /// Index into the games of the current day.
    Game(usize),
    Previous,
    Next,
    Today,
    East,
    West,
    GamesTab,
    StandingsTab,
    Settings,
}

pub enum List<'a> {
    /// `pinnable`: only games of the current day can be shown on the taskbar.
    Games { games: &'a [Game], pinnable: bool },
    Standings { rows: &'a [Row], west: bool },
}

pub struct Content<'a> {
    pub list: List<'a>,
    /// Shown instead of an empty list.
    pub message: &'a str,
    pub title: &'a str,
    pub day: &'a str,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// On another day, offers the way back.
    pub away_from_today: bool,
    pub status: &'a str,
    /// The list still shows the previous day.
    pub loading: bool,
    pub rotator: &'a Rotator,
    pub dark: bool,
}

pub struct GamesWindow {
    pub window: HWND,
    anchor_right: i32,
    scale: f32,
    /// Under the mouse or chosen with the arrow keys.
    pub selected: Option<Item>,
    /// Everything that can be clicked, from top to bottom, at 100% scale.
    items: Vec<(Item, RectF)>,
    list_height: f32,
    scroll: f32,
    title: String,
}

impl GamesWindow {
    /// `anchor_right`: right edge to line up with, in physical pixels.
    pub fn open(anchor_right: i32, scale: f32) -> GamesWindow {
        let window = unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wide(CLASS).as_ptr(), null(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), instance(), null())
        };
        GamesWindow {
            window, anchor_right, scale, selected: None, items: vec![], list_height: 0.0, scroll: 0.0, title: String::new(),
        }
    }

    pub fn show(&self) {
        unsafe {
            ShowWindow(self.window, SW_SHOW);
            SetForegroundWindow(self.window);
        }
    }

    pub fn close(self) {
        unsafe { DestroyWindow(self.window) };
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<Item> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let in_list = y < PADDING + self.list_height;
        self.items.iter()
            .filter(|(item, _)| matches!(item, Item::Game(_)) == in_list) // rows can be scrolled below the controls
            .find(|(_, r)| x >= r.X && x < r.X + r.Width && y >= r.Y && y < r.Y + r.Height)
            .map(|(item, _)| *item)
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount; // draw() keeps it in range
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll = 0.0;
    }

    pub fn select_next(&mut self, step: isize) {
        if self.items.is_empty() {
            return;
        }
        let current = self.items.iter().position(|(item, _)| Some(*item) == self.selected);
        let index = match current {
            Some(index) => (index as isize + step).rem_euclid(self.items.len() as isize) as usize,
            None if step > 0 => 0,
            None => self.items.len() - 1,
        };
        let (item, area) = &self.items[index];
        self.selected = Some(*item);
        if matches!(item, Item::Game(_)) {
            let top = area.Y - PADDING + self.scroll;
            self.scroll = self.scroll.clamp((top + area.Height - self.list_height).min(top), top);
        }
    }

    pub fn draw(&mut self, content: &Content, fonts: &Fonts, logos: &mut Logos) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, s, gap) = (monitor.rcWork, self.scale, 8.0);
        let full = match &content.list {
            List::Games { games, .. } if !games.is_empty() => games.len() as f32 * GAME,
            List::Standings { rows, .. } if !rows.is_empty() => HEADER + rows.len() as f32 * RANK,
            _ => EMPTY,
        };
        let room = (work.bottom - work.top) as f32 / s - 2.0 * gap - 2.0 * PADDING - CONTROLS;
        self.list_height = full.min(room.max(GAME));
        self.scroll = self.scroll.clamp(0.0, full - self.list_height);
        self.items.clear();

        let (background, hover, border, rgb) = if content.dark {
            (0xFF20_2020, 0xFF36_3636, 0xFF4D_4D4D, 0x00FF_FFFF)
        } else {
            (0xFFF3_F3F3, 0xFFDB_DBDB, 0xFFC2_C2C2, 0)
        };
        let (width, height) = (WIDTH * s, (self.list_height + 2.0 * PADDING + CONTROLS) * s);
        let canvas = Canvas::new(width as i32, height as i32);
        canvas.clear(0);
        canvas.round_rect(rect(0.5, 0.5, width.floor() - 1.0, height.floor() - 1.0), 8.0 * s, background, Some(border));
        let mut pen = Pen {
            canvas: &canvas, fonts, logos, s, hover, dark: content.dark,
            strong: if content.loading { 0x8000_0000 | rgb } else { 0xFF00_0000 | rgb },
            soft: 0xC000_0000 | rgb,
            faint: 0x5000_0000 | rgb,
        };

        canvas.clip(Some(pen.area(PADDING, PADDING, INNER, self.list_height)));
        let top = PADDING - self.scroll;
        match &content.list {
            List::Games { games, pinnable } if !games.is_empty() => {
                for (index, game) in games.iter().enumerate() {
                    let y = top + index as f32 * GAME;
                    let item = pinnable.then_some(Item::Game(index));
                    if let Some(item) = item {
                        self.items.push((item, rect(PADDING, y, INNER, GAME)));
                    }
                    if y + GAME > PADDING && y < PADDING + self.list_height {
                        pen.game(game, y, item.is_some() && item == self.selected, content.rotator);
                    }
                }
            }
            List::Standings { rows, .. } if !rows.is_empty() => pen.standings(rows, top, content.rotator),
            _ => pen.text(content.message, false, pen.strong, PADDING + 8.0, PADDING, INNER - 16.0, EMPTY, 0),
        }
        canvas.clip(None);
        pen.strong = 0xFF00_0000 | rgb;

        // The day or the conference.
        let y = PADDING + self.list_height + 6.0;
        let selected = self.selected;
        let mut button = |item: Item, label: &str, x: f32, y: f32, width: f32, enabled: bool, current: bool| {
            if enabled {
                self.items.push((item, rect(x, y, width, 30.0)));
            }
            if current || (enabled && selected == Some(item)) {
                canvas.round_rect(pen.area(x, y, width, 30.0), 4.0 * s, hover, None);
            }
            let color = if enabled { pen.strong } else { pen.faint };
            pen.text(label, current, color, x, y, width, 30.0, 1);
        };
        match &content.list {
            List::Games { .. } => {
                button(Item::Previous, "◀", PADDING, y, 34.0, content.can_go_back, false);
                button(Item::Next, "▶", PADDING + 152.0, y, 34.0, content.can_go_forward, false);
                if content.away_from_today {
                    button(Item::Today, "Về hiện tại", PADDING + INNER - 92.0, y, 92.0, true, false);
                }
                pen.text(content.day, true, pen.strong, PADDING + 34.0, y, 118.0, 30.0, 1);
            }
            List::Standings { west, .. } => {
                button(Item::East, "Miền Đông", PADDING, y, 90.0, true, !west);
                button(Item::West, "Miền Tây", PADDING + 94.0, y, 90.0, true, *west);
            }
        }
        if !content.away_from_today {
            pen.text(content.status, false, pen.soft, PADDING + 194.0, y, INNER - 194.0 - 8.0, 30.0, 2);
        }
        let on_games = matches!(content.list, List::Games { .. });
        let y = y + 36.0;
        let mut button = |item: Item, label: &str, x: f32, width: f32, current: bool| {
            self.items.push((item, rect(x, y, width, 30.0)));
            if current || selected == Some(item) {
                canvas.round_rect(pen.area(x, y, width, 30.0), 4.0 * s, hover, None);
            }
            pen.text(label, current, pen.strong, x, y, width, 30.0, 1);
        };
        button(Item::GamesTab, "Trận đấu", PADDING, 90.0, on_games);
        button(Item::StandingsTab, "Xếp hạng", PADDING + 94.0, 90.0, !on_games);
        button(Item::Settings, "Cài đặt…", PADDING + INNER - 80.0, 80.0, false);

        if self.title != content.title {
            self.title = content.title.into();
            unsafe { SetWindowTextW(self.window, wide(content.title).as_ptr()) };
        }
        let gap = (gap * s) as i32;
        let x = (self.anchor_right.min(work.right - gap) - canvas.width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - canvas.height };
        canvas.present(self.window, x, y, 255);
    }
}

/// Draws in units of 100% scale.
struct Pen<'a> {
    canvas: &'a Canvas,
    fonts: &'a Fonts,
    logos: &'a mut Logos,
    s: f32,
    hover: u32,
    dark: bool,
    strong: u32,
    soft: u32,
    faint: u32,
}

impl Pen<'_> {
    fn area(&self, x: f32, y: f32, width: f32, height: f32) -> RectF {
        let s = self.s;
        rect(x * s, y * s, width * s, height * s)
    }

    /// `align`: 0 left, 1 center, 2 right.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, text: &str, bold: bool, color: u32, x: f32, y: f32, width: f32, height: f32, align: i32) {
        let font = if bold { &self.fonts.bold } else { &self.fonts.regular };
        self.canvas.text(self.fonts, text, font, color, self.area(x, y, width, height), align);
    }

    fn team(&mut self, team: &Team, bold: bool, x: f32, y: f32, width: f32, rotator: &Rotator) {
        let url = team.logo_url(self.dark);
        let size = (LOGO * self.s).round();
        self.logos.load(url.as_deref(), size as i32);
        if let Some(image) = self.logos.ready(url.as_deref()) {
            self.canvas.image(image, x * self.s, y * self.s, size);
        }
        let star = if rotator.is_favorite(team) { "★ " } else { "" };
        self.text(&format!("{star}{}", team.display_name()), bold, self.strong, x + 32.0, y, width - 32.0, LOGO, 0);
    }

    fn game(&mut self, game: &Game, top: f32, selected: bool, rotator: &Rotator) {
        if selected {
            self.canvas.round_rect(self.area(PADDING, top, INNER, GAME), 4.0 * self.s, self.hover, None);
        }
        let left = PADDING + 8.0;
        for (line, team, leads) in [(0.0, &game.away, game.away_leads()), (1.0, &game.home, game.home_leads())] {
            let y = top + 4.0 + line * 24.0;
            self.team(team, leads, left, y, 178.0, rotator);
            if let Some(score) = team.score {
                self.text(&score.to_string(), leads, self.strong, left + 178.0, y, 36.0, 24.0, 2);
            }
        }
        let side = PADDING + INNER - 8.0 - 88.0;
        let status = game.display_status(to_local(game.start), now().0);
        self.text(&status, false, self.strong, side, top + 4.0, 88.0, 24.0, 2);
        let pin = match (rotator.is_pinned(game), selected) {
            (true, true) => "Bỏ ghim",
            (true, false) => "Đang ghim",
            (false, true) => "Ghim",
            (false, false) => "",
        };
        self.text(pin, false, self.soft, side, top + 28.0, 88.0, 24.0, 2);
    }

    fn standings(&mut self, rows: &[Row], top: f32, rotator: &Rotator) {
        let left = PADDING + 8.0;
        let columns = [(206.0, 46.0), (252.0, 30.0), (282.0, 24.0)]; // from `left`: position, width
        for ((x, width), label) in columns.into_iter().zip(["W-L", "GB", "Str"]) {
            self.text(label, false, self.soft, left + x - 8.0, top, width + 8.0, HEADER, 2);
        }
        for (index, row) in rows.iter().enumerate() {
            let y = top + HEADER + index as f32 * RANK;
            // Six teams go to the playoffs directly, the next four through the play-in.
            if index == 6 || index == 10 {
                self.canvas.round_rect(self.area(left, y - 0.5, INNER - 16.0, 1.0), 0.4 * self.s, self.faint, None);
            }
            let bold = rotator.is_favorite(&row.team);
            self.text(&(index + 1).to_string(), bold, self.soft, left, y, 18.0, RANK, 2);
            self.team(&row.team, bold, left + 26.0, y + 1.0, 182.0, rotator);
            for ((x, width), value) in columns.into_iter().zip([&row.record, &row.games_behind, &row.streak]) {
                self.text(value, bold, self.strong, left + x - 8.0, y, width + 8.0, RANK, 2);
            }
        }
    }
}
