//! The line of text on the taskbar.

use super::gfx::{rect, Canvas, Fonts};
use super::logos::Logos;
use super::util::{now, to_local};
use nbacore::game::Game;

pub const LOGO: f32 = 24.0;

/// Everything that decides how the widget looks. It is only drawn again when this changes.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub height: i32,
    pub scale: f32,
    pub dark: bool,
    pub stale: bool,
    pub content: Content,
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
    logo_ready: bool,
}

impl Content {
    pub fn of(game: &Game, dark: bool, scale: f32, logos: &mut Logos) -> Content {
        let mut side = |team: &nbacore::game::Team, leads| {
            let logo = team.logo_url(dark);
            logos.load(logo.as_deref(), (LOGO * scale).round() as i32);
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
            let width = fonts.width(text, &fonts.regular) + 1.0;
            let canvas = blank(width + 20.0 * s, look.height);
            canvas.text(fonts, text, &fonts.regular, strong, rect(10.0 * s, 0.0, width, height), 0);
            return canvas;
        }
        Content::Game { away, home, status } => (away, home, status),
    };

    // Minimum widths keep the text from jumping around as the numbers change.
    let font = |side: &Side| if side.leads { &fonts.bold } else { &fonts.regular };
    let width = |text: &str, side: &Side, minimum: f32| (fonts.width(text, font(side)) + 1.0).max(minimum * s);
    let score = |side: &Side| side.score.map(|n| n.to_string()).unwrap_or_default();
    let (away_score, home_score) = (score(away), score(home));
    let separator = if away.score.is_some() { "-" } else { "@" };

    let away_name_width = width(&away.name, away, 32.0);
    let home_name_width = width(&home.name, home, 32.0);
    let score_width = |text: &str, side| if text.is_empty() { 0.0 } else { width(text, side, 26.0) + 6.0 * s };
    let (away_score_width, home_score_width) = (score_width(&away_score, away), score_width(&home_score, home));
    let separator_width = fonts.width(separator, &fonts.regular) + 1.0;
    let status_width = (fonts.width(status, &fonts.regular) + 1.0).max(56.0 * s);

    let logo = (LOGO * s).round();
    let total = 10.0 * s + logo + 6.0 * s + away_name_width + away_score_width + 10.0 * s + separator_width
        + home_score_width + home_name_width + 6.0 * s + logo + 10.0 * s + status_width + 10.0 * s;
    let canvas = blank(total, look.height);

    let mut x = 10.0 * s;
    let image = |x: f32, side: &Side| {
        if let Some(image) = logos.ready(side.logo.as_deref()) {
            canvas.image(image, x, (height - logo) / 2.0, logo);
        }
    };
    let text = |x: f32, width: f32, text: &str, font, color, align| {
        canvas.text(fonts, text, font, color, rect(x, 0.0, width, height), align);
    };
    image(x, away);
    x += logo + 6.0 * s;
    text(x, away_name_width, &away.name, font(away), strong, 0);
    x += away_name_width;
    text(x, away_score_width, &away_score, font(away), strong, 2);
    x += away_score_width + 5.0 * s;
    text(x, separator_width, separator, &fonts.regular, soft, 0);
    x += separator_width + 5.0 * s;
    text(x, home_score_width, &home_score, font(home), strong, 0);
    x += home_score_width;
    text(x, home_name_width, &home.name, font(home), strong, 2);
    x += home_name_width + 6.0 * s;
    image(x, home);
    x += logo + 10.0 * s;
    text(x, status_width, status, &fonts.regular, soft, 0);
    canvas
}

fn blank(width: f32, height: i32) -> Canvas {
    let canvas = Canvas::new(width.ceil() as i32, height);
    // Shows the taskbar through, but fully transparent pixels would let clicks fall through too.
    canvas.clear(0x0100_0000);
    canvas
}
