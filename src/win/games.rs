//! The flyout with games, standings and settings, opened next to the taskbar and closed by clicking elsewhere.
//! Follows Windows 11's Fluent look: acrylic, cards, the user's accent color and Segoe Fluent Icons.
//! Its controls are at the bottom, which stays in place while the page above changes height.

use super::gfx::{rect, Canvas, Font, Fonts};
use super::logos::Logos;
use super::taskbar::primary_monitor;
use super::util::{accent, instance, now, to_local, wide};
use nbacore::game::{Game, State, Team};
use nbacore::rotator::Rotator;
use nbacore::standings::Row;
use nbacore::{logo, teams};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Games";
const WIDTH: f32 = 360.0;
const PADDING: f32 = 8.0;
const INNER: f32 = WIDTH - 2.0 * PADDING;
const GAME: f32 = 56.0; // of which 4 between cards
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
const ICON_PIN: &str = "\u{E718}";
const ICON_UNPIN: &str = "\u{E77A}";
const ICON_STAR: &str = "\u{E735}";

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    /// Index into the games of the current day.
    Game(usize),
    /// Index into all teams.
    Team(usize),
    SideSwitch,
    AutostartSwitch,
    Previous,
    Next,
    Today,
    East,
    West,
    GamesTab,
    StandingsTab,
    Settings,
}

pub enum Page<'a> {
    /// `pinnable`: only games of the current day can be shown on the taskbar.
    Games { games: &'a [Game], pinnable: bool },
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
}

pub struct GamesWindow {
    pub window: HWND,
    anchor_right: i32,
    scale: f32,
    /// Windows blurs what is behind the window; otherwise it needs a background of its own.
    acrylic: bool,
    /// Under the mouse or chosen with the arrow keys.
    pub selected: Option<Item>,
    /// Everything that can be clicked, from top to bottom, at 100% scale.
    hits: Vec<Hit>,
    page_height: f32,
    scroll: f32,
    title: String,
    canvas: Option<Canvas>,
}

fn set_attribute(window: HWND, attribute: i32, value: i32) -> bool {
    unsafe { DwmSetWindowAttribute(window, attribute as u32, (&value as *const i32).cast(), 4) >= 0 }
}

impl GamesWindow {
    /// `anchor_right`: right edge to line up with, in physical pixels.
    pub fn open(anchor_right: i32, scale: f32, dark: bool) -> GamesWindow {
        let window = unsafe {
            CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wide(CLASS).as_ptr(), null(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), instance(), null())
        };
        // Each of these is simply refused by versions of Windows that do not have it.
        set_attribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
        set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        let acrylic = set_attribute(window, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
        if acrylic {
            let everywhere = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            unsafe { DwmExtendFrameIntoClientArea(window, &everywhere) };
        }
        GamesWindow {
            window, anchor_right, scale, acrylic, selected: None, hits: vec![], page_height: 0.0, scroll: 0.0,
            title: String::new(), canvas: None,
        }
    }

    /// Slides in from the taskbar, unless animations are turned off in Windows.
    pub fn show(&self) {
        let mut animate = 0;
        let mut target = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut animate as *mut i32).cast(), 0);
            GetWindowRect(self.window, &mut target);
            let from_top = primary_monitor().is_some_and(|m| m.rcWork.top > m.rcMonitor.top);
            let distance = 24.0 * self.scale * if from_top { -1.0 } else { 1.0 };
            let move_to = |offset: f32| {
                SetWindowPos(self.window, null_mut(), target.left, target.top + offset as i32, 0, 0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            };
            const FRAMES: i32 = 9;
            if animate != 0 {
                move_to(distance);
            }
            ShowWindow(self.window, SW_SHOW);
            SetForegroundWindow(self.window);
            self.paint();
            if animate != 0 {
                for frame in 1..=FRAMES {
                    DwmFlush(); // waits for the next screen refresh
                    let left = 1.0 - frame as f32 / FRAMES as f32;
                    move_to(distance * left * left * left);
                }
            }
        }
    }

    pub fn paint(&self) {
        if let Some(canvas) = &self.canvas {
            canvas.paint(self.window);
        }
    }

    pub fn close(self) {
        unsafe { DestroyWindow(self.window) };
    }

    pub fn item_at(&self, x: i32, y: i32) -> Option<Item> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let in_page = y < PADDING + self.page_height;
        self.hits.iter()
            .filter(|hit| hit.in_page == in_page) // the page can be scrolled below the controls
            .find(|Hit { area: r, .. }| x >= r.X && x < r.X + r.Width && y >= r.Y && y < r.Y + r.Height)
            .map(|hit| hit.item)
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount; // draw() keeps it in range
    }

    pub fn scroll_to_top(&mut self) {
        self.scroll = 0.0;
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
        let hit = &self.hits[index];
        self.selected = Some(hit.item);
        if hit.in_page {
            let top = hit.area.Y - PADDING + self.scroll;
            self.scroll = self.scroll.clamp((top + hit.area.Height - self.page_height).min(top), top);
        }
    }

    pub fn draw(&mut self, content: &Content, fonts: &Fonts, logos: &mut Logos) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, s, gap) = (monitor.rcWork, self.scale, 12.0);
        let full = match &content.page {
            Page::Games { games, .. } if !games.is_empty() => games.len() as f32 * GAME - 4.0,
            Page::Standings { rows, .. } if !rows.is_empty() => HEADER + rows.len() as f32 * RANK + 6.0,
            Page::Settings { .. } => {
                SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0 + 2.0 * SWITCH
            }
            _ => EMPTY,
        };
        let room = (work.bottom - work.top) as f32 / s - 2.0 * gap - PADDING - NAVIGATION - FOOTER;
        self.page_height = full.min(room.max(GAME));
        self.scroll = self.scroll.clamp(0.0, full - self.page_height);
        self.hits.clear();

        let total = PADDING + self.page_height + NAVIGATION + FOOTER;
        let (width, height) = ((WIDTH * s) as i32, (total * s) as i32);
        let canvas = match self.canvas.take() {
            Some(canvas) if (canvas.width, canvas.height) == (width, height) => canvas,
            _ => Canvas::new(width, height),
        };
        let colors = Colors::new(content.dark);
        // Over the blur, a tint keeps text readable on any wallpaper, also when Windows shows plain gray instead.
        canvas.clear(if self.acrylic { colors.background & 0x00FF_FFFF | 0x9900_0000 } else { colors.background });
        let mut pen = Pen { canvas: &canvas, fonts, logos, s, dark: content.dark, colors, hits: &mut self.hits, selected: self.selected };

        canvas.clip(Some(pen.area(0.0, PADDING, WIDTH, self.page_height)));
        let top = PADDING - self.scroll;
        match &content.page {
            Page::Games { games, pinnable } if !games.is_empty() => {
                if content.loading {
                    (pen.colors.text, pen.colors.soft) = (pen.colors.faint, pen.colors.faint);
                }
                for (index, game) in games.iter().enumerate() {
                    let y = top + index as f32 * GAME;
                    let area = rect(PADDING, y, INNER, GAME - 4.0);
                    if *pinnable {
                        pen.hits.push(Hit { item: Item::Game(index), area, in_page: true });
                    }
                    if y + GAME > PADDING && y < PADDING + self.page_height {
                        pen.game(game, y, *pinnable && pen.selected == Some(Item::Game(index)), content.rotator);
                    }
                }
                pen.colors = Colors::new(content.dark);
            }
            Page::Standings { rows, .. } if !rows.is_empty() => pen.standings(rows, top, full, content.rotator),
            Page::Settings { favorites, on_left, autostart } => pen.settings(top, favorites, *on_left, *autostart),
            _ => {
                pen.card(PADDING, PADDING, INNER, EMPTY, false);
                pen.text(content.message, &fonts.regular, pen.colors.soft, PADDING, PADDING, INNER, EMPTY, 1);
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
                pen.icon_button(Item::Previous, ICON_BACK, PADDING, y, content.can_go_back);
                pen.icon_button(Item::Next, ICON_FORWARD, PADDING + 128.0, y, content.can_go_forward);
                pen.text(content.day, &fonts.semibold, pen.colors.text, PADDING + 32.0, y, 96.0, 32.0, 1);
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
        if !content.away_from_today {
            let (x, width) = (PADDING + 184.0, INNER - 184.0 - 8.0);
            pen.text(content.status, &fonts.small, pen.colors.soft, x, y, width, 32.0, 2);
        }

        let y = total - FOOTER;
        canvas.fill(pen.area(0.0, y, WIDTH, FOOTER + 1.0), pen.colors.footer);
        canvas.fill(pen.area(0.0, y, WIDTH, 1.0 / s), pen.colors.stroke);
        pen.tab(Item::GamesTab, "Trận đấu", PADDING, y + 6.0, matches!(content.page, Page::Games { .. }));
        pen.tab(Item::StandingsTab, "Xếp hạng", PADDING + 92.0, y + 6.0, matches!(content.page, Page::Standings { .. }));
        let on_settings = matches!(content.page, Page::Settings { .. });
        let x = PADDING + INNER - 36.0;
        pen.hit(Item::Settings, x, y + 6.0, 36.0, 36.0);
        let color = if on_settings { pen.colors.accent } else { pen.colors.text };
        pen.text(ICON_SETTINGS, &fonts.icon, color, x, y + 6.0, 36.0, 36.0, 1);

        if self.title != content.title {
            self.title = content.title.into();
            unsafe { SetWindowTextW(self.window, wide(content.title).as_ptr()) };
        }
        let gap = (gap * s) as i32;
        let x = (self.anchor_right.min(work.right - gap) - width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - height };
        unsafe { SetWindowPos(self.window, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE) };
        self.canvas = Some(canvas);
        self.paint();
    }
}

/// Windows 11's own values for these roles.
#[derive(Clone, Copy)]
struct Colors {
    background: u32,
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
                background: 0xFF2C_2C2C, text: 0xFFFF_FFFF, soft: 0xC5FF_FFFF, faint: 0x5DFF_FFFF, card: 0x0DFF_FFFF,
                card_hover: 0x1AFF_FFFF, hover: 0x14FF_FFFF, stroke: 0x1500_0000, footer: 0x2600_0000, accent: accent(true),
                on_accent: 0xFF00_0000, live: 0xFFFF_6B6B,
            }
        } else {
            Colors {
                background: 0xFFF3_F3F3, text: 0xE400_0000, soft: 0x9E00_0000, faint: 0x5C00_0000, card: 0xB3FF_FFFF,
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
        self.canvas.round_rect(area, 4.0 * self.s, color, Some(self.colors.stroke));
    }

    /// `align`: 0 left, 1 center, 2 right.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, text: &str, font: &Font, color: u32, x: f32, y: f32, width: f32, height: f32, align: i32) {
        self.canvas.text(self.fonts, text, font, color, self.area(x, y, width, height), align);
    }

    /// Makes an area below the page clickable and lights it up under the mouse.
    fn hit(&mut self, item: Item, x: f32, y: f32, width: f32, height: f32) {
        self.hits.push(Hit { item, area: rect(x, y, width, height), in_page: false });
        if self.selected == Some(item) {
            self.fill(x, y, width, height, 4.0, self.colors.hover);
        }
    }

    fn button(&mut self, item: Item, label: &str, x: f32, y: f32, width: f32, color: u32) {
        self.hit(item, x, y, width, 32.0);
        self.text(label, &self.fonts.regular, color, x, y, width, 32.0, 1);
    }

    fn icon_button(&mut self, item: Item, icon: &str, x: f32, y: f32, enabled: bool) {
        if enabled {
            self.hit(item, x, y, 32.0, 32.0);
        }
        let color = if enabled { self.colors.text } else { self.colors.faint };
        self.text(icon, &self.fonts.small_icon, color, x, y, 32.0, 32.0, 1);
    }

    /// One of several; the current one is filled with the accent color.
    fn choice(&mut self, item: Item, label: &str, x: f32, y: f32, current: bool) {
        self.hit(item, x, y, 88.0, 32.0);
        if current {
            self.fill(x, y, 88.0, 32.0, 4.0, self.colors.accent);
        }
        let color = if current { self.colors.on_accent } else { self.colors.text };
        self.text(label, &self.fonts.regular, color, x, y, 88.0, 32.0, 1);
    }

    /// The current one is underlined with the accent color.
    fn tab(&mut self, item: Item, label: &str, x: f32, y: f32, current: bool) {
        self.hit(item, x, y, 88.0, 36.0);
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

    fn team(&mut self, team: &Team, strong: bool, x: f32, y: f32, width: f32, rotator: &Rotator) {
        self.logo(team.logo_url(self.dark).as_deref(), x, y);
        let (font, color) = self.emphasis(strong);
        let (x, name) = (x + 38.0, team.display_name());
        self.text(name, font, color, x, y, width - 38.0, logo::HEIGHT, 0);
        if rotator.is_favorite(team) {
            let end = x + self.fonts.width(name, font) / self.s + 5.0;
            self.text(ICON_STAR, &self.fonts.tiny_icon, self.colors.accent, end, y, 14.0, logo::HEIGHT, 0);
        }
    }

    fn emphasis(&self, strong: bool) -> (&'a Font, u32) {
        let fonts = self.fonts;
        if strong { (&fonts.semibold, self.colors.text) } else { (&fonts.regular, self.colors.soft) }
    }

    fn game(&mut self, game: &Game, top: f32, hover: bool, rotator: &Rotator) {
        self.card(PADDING, top, INNER, GAME - 4.0, hover);
        let left = PADDING + 10.0;
        // Without a leader both teams are equally strong.
        let tied = !game.away_leads() && !game.home_leads();
        for (line, team, leads) in [(0.0, &game.away, game.away_leads()), (1.0, &game.home, game.home_leads())] {
            let y = top + 2.0 + line * 24.0;
            self.team(team, leads, left, y, 200.0, rotator);
            if let Some(score) = team.score {
                let (font, mut color) = self.emphasis(leads);
                if tied {
                    color = self.colors.text;
                }
                self.text(&score.to_string(), font, color, left + 194.0, y, 36.0, 24.0, 2);
            }
        }
        let side = PADDING + INNER - 10.0 - 88.0;
        let status = game.display_status(to_local(game.start), now().0);
        let live = game.state == State::Live;
        let (font, color) = if live { (&self.fonts.semibold, self.colors.live) } else { (&self.fonts.regular, self.colors.soft) };
        self.text(&status, font, color, side, top + 2.0, 88.0, 24.0, 2);
        if live {
            let start = side + 88.0 - self.fonts.width(&status, font) / self.s - 11.0;
            self.fill(start, top + 11.0, 6.0, 6.0, 3.0, self.colors.live);
        }

        let pinned = rotator.is_pinned(game);
        if pinned || hover {
            let icon = if pinned && hover { ICON_UNPIN } else { ICON_PIN };
            let color = if pinned { self.colors.accent } else { self.colors.soft };
            self.text(icon, &self.fonts.small_icon, color, side, top + 26.0, 88.0, 24.0, 2);
            if hover {
                let label = if pinned { "Bỏ ghim" } else { "Ghim" };
                self.text(label, &self.fonts.small, self.colors.soft, side, top + 26.0, 70.0, 24.0, 2);
            }
        }
    }

    fn standings(&mut self, rows: &[Row], top: f32, height: f32, rotator: &Rotator) {
        self.card(PADDING, top, INNER, height, false);
        let left = PADDING + 10.0;
        // Position from `left` and width.
        let columns = [(214.0, 44.0), (258.0, 36.0), (294.0, 30.0)];
        for ((x, width), label) in columns.into_iter().zip(["W-L", "GB", "Str"]) {
            self.text(label, &self.fonts.small, self.colors.soft, left + x, top + 2.0, width, HEADER, 2);
        }
        for (index, row) in rows.iter().enumerate() {
            let y = top + HEADER + index as f32 * RANK;
            // Six teams go to the playoffs directly, the next four through the play-in.
            if index == 6 || index == 10 {
                self.canvas.fill(self.area(left, y, INNER - 20.0, 1.0 / self.s), self.colors.faint);
            }
            let favorite = rotator.is_favorite(&row.team);
            self.text(&(index + 1).to_string(), &self.fonts.small, self.colors.soft, left - 2.0, y, 18.0, RANK, 2);
            self.team(&row.team, favorite, left + 24.0, y + 1.0, 204.0, rotator);
            let (font, _) = self.emphasis(favorite);
            for ((x, width), value) in columns.into_iter().zip([&row.record, &row.games_behind, &row.streak]) {
                self.text(value, font, self.colors.text, left + x, y, width, RANK, 2);
            }
        }
    }

    fn settings(&mut self, top: f32, favorites: &[String], on_left: bool, autostart: bool) {
        self.text("Đội yêu thích", &self.fonts.semibold, self.colors.text, PADDING + 4.0, top, INNER, 24.0, 0);
        self.text("Khi đội yêu thích đang đấu, widget chỉ hiện trận của các đội đó.", &self.fonts.small,
            self.colors.soft, PADDING + 4.0, top + 22.0, INNER, 20.0, 0);
        for (index, (abbreviation, _)) in teams::ALL.iter().enumerate() {
            let x = PADDING + (index % TILE_COLUMNS) as f32 * TILE.0;
            let y = top + SETTINGS_TOP + (index / TILE_COLUMNS) as f32 * TILE.1;
            let (width, height) = (TILE.0 - 4.0, TILE.1 - 4.0);
            let item = Item::Team(index);
            self.hits.push(Hit { item, area: rect(x, y, width, height), in_page: true });
            self.card(x, y, width, height, self.selected == Some(item));
            let favorite = favorites.iter().any(|team| team == abbreviation);
            if favorite {
                let area = self.area(x + 1.0, y + 1.0, width - 2.0, height - 2.0);
                self.canvas.outline(area, 4.0 * self.s, 2.0 * self.s, self.colors.accent);
            }
            self.logo(Some(&teams::logo_url(abbreviation, self.dark)), x + (width - logo::WIDTH) / 2.0, y + 5.0);
            let color = if favorite { self.colors.text } else { self.colors.soft };
            self.text(abbreviation, &self.fonts.small, color, x, y + 28.0, width, 18.0, 1);
        }
        let y = top + SETTINGS_TOP + teams::ALL.len().div_ceil(TILE_COLUMNS) as f32 * TILE.1 + 4.0;
        self.switch(Item::SideSwitch, "Đặt widget bên trái taskbar", y, on_left);
        self.switch(Item::AutostartSwitch, "Chạy cùng Windows", y + SWITCH, autostart);
    }

    fn switch(&mut self, item: Item, label: &str, y: f32, on: bool) {
        let height = SWITCH - 4.0;
        self.hits.push(Hit { item, area: rect(PADDING, y, INNER, height), in_page: true });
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
