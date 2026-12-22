//! The list of all games, opened next to the taskbar and closed by clicking elsewhere.

use super::gfx::{rect, Canvas, Fonts};
use super::logos::Logos;
use super::taskbar::primary_monitor;
use super::util::{instance, now, to_local, wide};
use super::widget::LOGO;
use nbacore::rotator::Rotator;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "NbaWidget.Games";
const WIDTH: f32 = 340.0;
const PADDING: f32 = 9.0;
const ROW: f32 = 56.0;
const FOOTER: f32 = 36.0;
const EMPTY: f32 = 44.0;
const SETTINGS_WIDTH: f32 = 72.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Item {
    Game(usize),
    Settings,
}

pub struct GamesWindow {
    pub window: HWND,
    anchor_right: i32,
    scale: f32,
    /// Under the mouse or chosen with the arrow keys.
    pub selected: Option<Item>,
    count: usize,
    scroll: f32,
    list_height: f32,
}

pub struct Content<'a> {
    pub rotator: &'a Rotator,
    pub message: &'a str,
    pub footer: &'a str,
    pub dark: bool,
}

impl GamesWindow {
    /// `anchor_right`: right edge to line up with, in physical pixels.
    pub fn open(anchor_right: i32, scale: f32) -> GamesWindow {
        let window = unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, wide(CLASS).as_ptr(),
                wide("Các trận NBA").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), instance(), null())
        };
        GamesWindow { window, anchor_right, scale, selected: None, count: 0, scroll: 0.0, list_height: 0.0 }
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
        let (x, y) = (x as f32 / self.scale - PADDING, y as f32 / self.scale - PADDING);
        let inner = WIDTH - 2.0 * PADDING;
        if x < 0.0 || x >= inner || y < 0.0 {
            None
        } else if y < self.list_height {
            Some(((y + self.scroll) / ROW) as usize).filter(|row| *row < self.count).map(Item::Game)
        } else {
            (y < self.list_height + FOOTER && x >= inner - SETTINGS_WIDTH).then_some(Item::Settings)
        }
    }

    pub fn scroll_by(&mut self, amount: f32) {
        self.scroll += amount; // draw() keeps it in range
    }

    pub fn select_next(&mut self, step: isize) {
        let items = self.count as isize + 1;
        let index = match self.selected {
            Some(Item::Game(row)) => (row as isize + step).rem_euclid(items),
            Some(Item::Settings) => (self.count as isize + step).rem_euclid(items),
            None => if step > 0 { 0 } else { items - 1 },
        };
        self.selected = Some(if index as usize == self.count { Item::Settings } else { Item::Game(index as usize) });
        if let Some(Item::Game(row)) = self.selected {
            let top = row as f32 * ROW;
            self.scroll = self.scroll.clamp((top + ROW - self.list_height).min(top), top);
        }
    }

    pub fn draw(&mut self, content: &Content, fonts: &Fonts, logos: &mut Logos) {
        let Some(monitor) = primary_monitor() else { return };
        let (work, s, gap) = (monitor.rcWork, self.scale, 8.0);
        let games = content.rotator.games();
        self.count = games.len();
        let full = if games.is_empty() { EMPTY } else { games.len() as f32 * ROW };
        let room = (work.bottom - work.top) as f32 / s - 2.0 * gap - 2.0 * PADDING - FOOTER;
        self.list_height = full.min(room.max(ROW));
        self.scroll = self.scroll.clamp(0.0, full - self.list_height);

        let (background, hover, border, rgb) = if content.dark {
            (0xFF20_2020, 0xFF36_3636, 0xFF4D_4D4D, 0x00FF_FFFF)
        } else {
            (0xFFF3_F3F3, 0xFFDB_DBDB, 0xFFC2_C2C2, 0)
        };
        let (strong, soft) = (0xFF00_0000 | rgb, 0xC000_0000 | rgb);

        let (width, height) = (WIDTH * s, (self.list_height + 2.0 * PADDING + FOOTER) * s);
        let canvas = Canvas::new(width as i32, height as i32);
        canvas.clear(0);
        canvas.round_rect(rect(0.5, 0.5, width.floor() - 1.0, height.floor() - 1.0), 8.0 * s, background, Some(border));

        let area = |x: f32, y: f32, w: f32, h: f32| rect(x * s, y * s, w * s, h * s);
        let inner = WIDTH - 2.0 * PADDING;
        canvas.clip(Some(area(PADDING, PADDING, inner, self.list_height)));
        if games.is_empty() {
            canvas.text(fonts, content.message, &fonts.regular, strong, area(PADDING + 8.0, PADDING, inner - 16.0, EMPTY), 0);
        }
        let today = now().0;
        for (row, game) in games.iter().enumerate() {
            let top = PADDING + row as f32 * ROW - self.scroll;
            if top + ROW <= PADDING || top >= PADDING + self.list_height {
                continue;
            }
            let selected = self.selected == Some(Item::Game(row));
            if selected {
                canvas.round_rect(area(PADDING, top, inner, ROW), 4.0 * s, hover, None);
            }
            for (line, team, leads) in [(0.0, &game.away, game.away_leads()), (1.0, &game.home, game.home_leads())] {
                let (y, left, line_height) = (top + 4.0 + line * 24.0, PADDING + 8.0, 24.0);
                let url = team.logo_url(content.dark);
                logos.load(url.as_deref(), (LOGO * s).round() as i32);
                if let Some(image) = logos.ready(url.as_deref()) {
                    canvas.image(image, left * s, y * s, (LOGO * s).round());
                }
                let font = if leads { &fonts.bold } else { &fonts.regular };
                let star = if content.rotator.is_favorite(team) { "★ " } else { "" };
                let name = format!("{star}{}", team.display_name());
                canvas.text(fonts, &name, font, strong, area(left + 32.0, y, 146.0, line_height), 0);
                if let Some(score) = team.score {
                    canvas.text(fonts, &score.to_string(), font, strong, area(left + 178.0, y, 36.0, line_height), 2);
                }
            }
            let side = |line: f32| area(PADDING + inner - 8.0 - 88.0, top + 4.0 + line * 24.0, 88.0, 24.0);
            canvas.text(fonts, &game.display_status(to_local(game.start), today), &fonts.regular, strong, side(0.0), 2);
            let pin = match (content.rotator.is_pinned(game), selected) {
                (true, true) => "Bỏ ghim",
                (true, false) => "Đang ghim",
                (false, true) => "Ghim",
                (false, false) => "",
            };
            canvas.text(fonts, pin, &fonts.regular, soft, side(1.0), 2);
        }
        canvas.clip(None);

        let top = PADDING + self.list_height;
        let button = area(PADDING + inner - SETTINGS_WIDTH, top + 6.0, SETTINGS_WIDTH, FOOTER - 6.0);
        if self.selected == Some(Item::Settings) {
            canvas.round_rect(button, 4.0 * s, hover, None);
        }
        let label = area(PADDING + inner - SETTINGS_WIDTH, top + 6.0, SETTINGS_WIDTH - 8.0, FOOTER - 6.0);
        canvas.text(fonts, "Cài đặt…", &fonts.regular, strong, label, 2);
        let footer = area(PADDING + 8.0, top + 6.0, inner - SETTINGS_WIDTH - 16.0, FOOTER - 6.0);
        canvas.text(fonts, content.footer, &fonts.small, soft, footer, 0);

        let gap = (gap * s) as i32;
        let x = (self.anchor_right.min(work.right - gap) - canvas.width).max(work.left + gap);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        let y = if work.top > monitor.rcMonitor.top { work.top + gap } else { work.bottom - gap - canvas.height };
        canvas.present(self.window, x, y, 255);
    }
}
