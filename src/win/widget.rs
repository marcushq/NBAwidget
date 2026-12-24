//! The line of text on the taskbar.

use super::gfx::{rect, Canvas, Fonts};
use crate::logos::Logos;
use crate::panel::{glow, ACCENT};
use super::util::{now, to_local};
use nbacore::{brand, color, game::Game, logo, teams};

/// Everything that decides how the widget looks. It is only drawn again when this changes.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub height: i32,
    pub detail: Detail,
    pub scale: f32,
    pub dark: bool,
    pub stale: bool,
    /// How brightly the background is lit, from 0 to 100.
    pub hover: u8,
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

    // Names stay the same during a game and take only the room they need, so that the gaps on both sides are equal.
    // Both scores get the room of the longer one, and the clock has a minimum width, so that the text rarely moves.
    let scheduled = away.score.is_none();
    let font = |side: &Side| if side.leads { &fonts.strong_widget } else { &fonts.widget };
    let name_width = |side: &Side| fonts.width(&side.name, font(side)) + 1.0;
    let score = |side: &Side| side.score.map(|n| n.to_string()).unwrap_or_default();
    let (away_score, home_score) = (score(away), score(home));
    let separator = if scheduled { "@" } else { "-" };
    let gap = if scheduled { 8.0 * s } else { 5.0 * s };

    let (away_name_width, home_name_width) = (name_width(away), name_width(home));
    let score_width = |text: &str| if text.is_empty() { 0.0 } else { fonts.width(text, &fonts.widget_score) + 1.0 + 10.0 * s };
    let score_width = score_width(&away_score).max(score_width(&home_score));
    // The digits have only one weight, so the team behind has a softer score.
    let score_color = |other: &Side| if other.leads { soft } else { strong };
    let (away_score_width, home_score_width) = (score_width, score_width);
    let separator_width = fonts.width(separator, &fonts.widget) + 1.0;
    let show_status = look.detail != Detail::ScoreOnly || scheduled;
    let least = if scheduled { 0.0 } else { 56.0 * s };
    let status_width = if show_status { (fonts.width(status, &fonts.widget) + 1.0).max(least) + 4.0 * s } else { 0.0 };

    // The public edition has a stripe in the team's color instead of its logo.
    let logo = match look.detail {
        Detail::Full if brand::PUBLIC => 9.0 * s,
        Detail::Full => (logo::WIDTH * s).round() + 2.0 * s,
        _ => 0.0,
    };
    let total = 10.0 * s + logo + away_name_width + away_score_width + 2.0 * gap + separator_width
        + home_score_width + home_name_width + 6.0 * s + logo + status_width + 10.0 * s;
    let canvas = blank(total, look);

    let mut x = 10.0 * s;
    let image = |x: f32, side: &Side| {
        if brand::PUBLIC && logo > 0.0 {
            if let Some((color, _)) = teams::colors(&side.name).and_then(|colors| color::badge(colors)) {
                canvas.round_rect(rect(x, height / 2.0 - 8.0 * s, 4.0 * s, 16.0 * s), 2.0 * s, color, None);
            }
            return;
        }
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
    text(x, away_name_width, &away.name, font(away), strong, 0);
    x += away_name_width;
    light(x + 6.0 * s, away_score_width - 2.0 * s, look.flash[0]);
    text(x, away_score_width, &away_score, &fonts.widget_score, score_color(home), 2);
    x += away_score_width + gap;
    text(x, separator_width, separator, &fonts.widget, soft, 0);
    x += separator_width + gap;
    light(x - 4.0 * s, home_score_width - 2.0 * s, look.flash[1]);
    text(x, home_score_width, &home_score, &fonts.widget_score, score_color(away), 0);
    x += home_score_width;
    text(x, home_name_width, &home.name, font(home), strong, 0);
    x += home_name_width + if logo > 0.0 { 2.0 * s } else { 0.0 };
    image(if brand::PUBLIC { x + 3.0 * s } else { x }, home);
    x += logo + if logo > 0.0 { 4.0 * s } else { 6.0 * s };
    if show_status {
        text(x + 4.0 * s, status_width - 4.0 * s, status, &fonts.widget, soft, 0);
    }
    canvas
}

fn blank(width: f32, look: &Look) -> Canvas {
    let canvas = Canvas::new(width.ceil() as i32, look.height);
    // Shows the taskbar through, but fully transparent pixels would let clicks fall through too.
    canvas.clear(0x0100_0000);
    if look.hover > 0 {
        // Like the taskbar's own buttons.
        let (s, height) = (look.scale, look.height as f32);
        let full = if look.dark { 0x14 } else { 0x80 };
        let color = full * look.hover as u32 / 100 << 24 | 0x00FF_FFFF;
        canvas.round_rect(rect(2.0 * s, 4.0 * s, width - 4.0 * s, height - 8.0 * s), 4.0 * s, color, None);
    }
    canvas
}
