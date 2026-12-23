//! The line of text on the taskbar.

use super::gfx::{rect, Canvas, Fonts};
use super::logos::Logos;
use super::util::{now, to_local};
use nbacore::{game::Game, logo};

/// Windows' own blue on dark backgrounds, whatever color the user has chosen there.
pub const ACCENT: u32 = 0xFF60_CDFF;

/// Everything that decides how the widget looks. It is only drawn again when this changes.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub height: i32,
    pub detail: Detail,
    pub scale: f32,
    pub dark: bool,
    pub stale: bool,
    pub hover: bool,
    /// How brightly the away and home score are lit up, from 0 to 100.
    pub flash: [u8; 2],
    pub content: Content,
}

/// How much fits between the taskbar's buttons.
#[derive(Clone, Copy, PartialEq)]
pub enum Detail {
    Full,
    NoLogos,
    /// Also without the status.
    ScoreOnly,
}

impl Detail {
    /// The least room worth using, at 100% scale.
    pub const MINIMUM: f32 = 180.0;

    /// Judged by the widest possible game, so the layout stays the same when the game changes.
    pub fn for_width(width: f32) -> Detail {
        match width {
            310.0.. => Detail::Full,
            235.0.. => Detail::NoLogos,
            _ => Detail::ScoreOnly,
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Content {
    Message(&'static str),
    Game { away: Side, home: Side, status: String },
}

#[derive(Clone, PartialEq)]
pub struct Side {
    name: String,
    score: Option<i32>,
    leads: bool,
    logo: Option<String>,
    /// Only to notice when it has arrived.
    logo_ready: bool,
}

impl Content {
    pub fn of(game: &Game, dark: bool, scale: f32, logos: &mut Logos) -> Content {
        let mut side = |team: &nbacore::game::Team, leads| {
            let logo = team.logo_url(dark);
            logos.load(logo.as_deref(), scale);
            let logo_ready = logos.ready(logo.as_deref()).is_some();
            Side { name: team.abbreviation.clone(), score: team.score, leads, logo, logo_ready }
        };
        Content::Game {
            away: side(&game.away, game.away_leads()),
            home: side(&game.home, game.home_leads()),
            status: game.display_status(to_local(game.start), now().0),
        }
    }

    /// The window's title, which screen readers can read out.
    pub fn title(&self) -> String {
        match self {
            Content::Message(text) => text.to_string(),
            Content::Game { away, home, status } => match (away.score, home.score) {
                (Some(a), Some(h)) => format!("{} {a} - {h} {}, {status}", away.name, home.name),
                _ => format!("{} @ {}, {status}", away.name, home.name),
            },
        }
    }
}

pub fn draw(look: &Look, fonts: &Fonts, logos: &Logos) -> Canvas {
    let s = look.scale;
    let rgb = if look.dark { 0x00FF_FFFF } else { 0 };
    let (strong, soft) = (0xFF00_0000 | rgb, 0xC000_0000 | rgb);
    let height = look.height as f32;

    let (away, home, status) = match &look.content {
        Content::Message(text) => {
            let width = fonts.width(text, &fonts.widget) + 1.0;
            let canvas = blank(width + 20.0 * s, look);
            canvas.text(fonts, text, &fonts.widget, strong, rect(10.0 * s, 0.0, width, height), 0);
            return canvas;
        }
        Content::Game { away, home, status } => (away, home, status),
    };

    // Minimum widths keep the text from jumping around as the numbers change.
    let font = |side: &Side| if side.leads { &fonts.strong_widget } else { &fonts.widget };
    let width = |text: &str, side: &Side, minimum: f32| (fonts.width(text, font(side)) + 1.0).max(minimum * s);
    let score = |side: &Side| side.score.map(|n| n.to_string()).unwrap_or_default();
    let (away_score, home_score) = (score(away), score(home));
    let separator = if away.score.is_some() { "-" } else { "@" };

    let (away_name_width, home_name_width) = (width(&away.name, away, 32.0), width(&home.name, home, 32.0));
    let score_width = |text: &str, side| if text.is_empty() { 0.0 } else { width(text, side, 26.0) + 6.0 * s };
    let (away_score_width, home_score_width) = (score_width(&away_score, away), score_width(&home_score, home));
    let separator_width = fonts.width(separator, &fonts.widget) + 1.0;
    let show_status = look.detail != Detail::ScoreOnly || away.score.is_none();
    let status_width = if !show_status { 0.0 } else { (fonts.width(status, &fonts.widget) + 1.0).max(56.0 * s) + 10.0 * s };

    let logo = if look.detail == Detail::Full { (logo::WIDTH * s).round() + 2.0 * s } else { 0.0 };
    let total = 10.0 * s + logo + away_name_width + away_score_width + 10.0 * s + separator_width
        + home_score_width + home_name_width + 6.0 * s + logo + status_width + 10.0 * s;
    let canvas = blank(total, look);

    let mut x = 10.0 * s;
    let image = |x: f32, side: &Side| {
        if let Some(image) = logos.ready(side.logo.as_deref()).filter(|_| logo > 0.0) {
            canvas.logo(image, x, (height - logo::HEIGHT * s) / 2.0, s);
        }
    };
    let text = |x: f32, width: f32, text: &str, font, color, align| {
        canvas.text(fonts, text, font, color, rect(x, 0.0, width, height), align);
    };
    let light = |x: f32, width: f32, level: u8| {
        if level > 0 {
            let area = rect(x - 4.0 * s, height / 2.0 - 12.0 * s, width + 8.0 * s, 24.0 * s);
            canvas.round_rect(area, 4.0 * s, glow(ACCENT, level), None);
        }
    };
    image(x, away);
    x += logo;
    // Without logos the names stand next to the scores.
    let hug = logo == 0.0;
    text(x, away_name_width, &away.name, font(away), strong, if hug { 2 } else { 0 });
    x += away_name_width;
    light(x + 6.0 * s, away_score_width - 6.0 * s, look.flash[0]);
    text(x, away_score_width, &away_score, font(away), strong, 2);
    x += away_score_width + 5.0 * s;
    text(x, separator_width, separator, &fonts.widget, soft, 0);
    x += separator_width + 5.0 * s;
    light(x, home_score_width - 6.0 * s, look.flash[1]);
    text(x, home_score_width, &home_score, font(home), strong, 0);
    x += home_score_width;
    text(x, home_name_width, &home.name, font(home), strong, if hug { 0 } else { 2 });
    x += home_name_width + if logo > 0.0 { 2.0 * s } else { 0.0 };
    image(x, home);
    x += logo + if logo > 0.0 { 4.0 * s } else { 6.0 * s };
    if show_status {
        text(x, status_width, status, &fonts.widget, soft, 0);
    }
    canvas
}

/// The light behind a score that has just changed; weak enough to keep the number readable.
pub fn glow(color: u32, level: u8) -> u32 {
    color & 0x00FF_FFFF | (level as u32 * 110 / 100) << 24
}

fn blank(width: f32, look: &Look) -> Canvas {
    let canvas = Canvas::new(width.ceil() as i32, look.height);
    // Shows the taskbar through, but fully transparent pixels would let clicks fall through too.
    canvas.clear(0x0100_0000);
    if look.hover {
        // Like the taskbar's own buttons.
        let (s, height) = (look.scale, look.height as f32);
        let color = if look.dark { 0x14FF_FFFF } else { 0x80FF_FFFF };
        canvas.round_rect(rect(2.0 * s, 4.0 * s, width - 4.0 * s, height - 8.0 * s), 4.0 * s, color, None);
    }
    canvas
}
