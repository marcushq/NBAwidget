//! Team colors that stay visible on the light and dark background.

fn luminance(rgb: u32) -> f32 {
    let channel = |shift: u32| {
        let value = (rgb >> shift & 0xFF) as f32 / 255.0;
        if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The first of the team's colors that stands out (3:1, as WCAG asks of graphics), else the first one
/// mixed with white or black until it does.
pub fn visible(colors: &[u32], dark: bool) -> Option<u32> {
    let background = background(dark);
    if let Some(color) = colors.iter().find(|color| contrast(**color, background) >= 3.0) {
        return Some(*color);
    }
    until(*colors.first()?, dark, 3.0)
}

/// For a wide tint, which needs less contrast than a thin line but should be the color people know the team by:
/// the first one that is not black, white or gray.
pub fn tint(colors: &[u32], dark: bool) -> Option<u32> {
    let colorful = |color: &&u32| {
        let channels = [16, 8, 0].map(|shift| **color >> shift & 0xFF);
        channels.iter().max().unwrap() - channels.iter().min().unwrap() >= 0x40
    };
    until(*colors.iter().find(colorful).or(colors.first())?, dark, 1.6)
}

/// How strong a tint is at its edge, from 0 to 255: the text on it must stay readable.
pub fn tint_alpha(dark: bool) -> u32 {
    if dark { 0x40 } else { 0x30 }
}

fn background(dark: bool) -> u32 {
    if dark { 0x38_3838 } else { 0xF7_F7F7 }
}

/// Mixed with white or black as little as needed for this contrast.
fn until(first: u32, dark: bool, least: f32) -> Option<u32> {
    let target: u32 = if dark { 0xFF_FFFF } else { 0 };
    let mix = |step: u32| {
        [16, 8, 0].iter().fold(0, |color, shift| {
            let (from, to) = (first >> shift & 0xFF, target >> shift & 0xFF);
            color | (from * (10 - step) + to * step) / 10 << shift
        })
    };
    (0..=10).map(mix).find(|color| contrast(*color, background(dark)) >= least)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tints_with_the_known_color() {
        let blue = tint(&[0x0064B1, 0xBBC4CA], true).unwrap(); // Mavericks: blue, not the silver
        assert!(blue & 0xFF > (blue >> 16 & 0xFF) + 0x40, "{blue:x}");
        assert_eq!(tint(&[0, 0xC4CED4], false), Some(0)); // Spurs
        assert_eq!(tint(&[], false), None);
    }

    #[test]
    fn text_on_a_tint_is_readable() {
        // The strongest tint and the soft text of the cards, as in win/games.rs.
        for (dark, card, text, text_alpha) in [(false, 0xFB, 0, 0x9E), (true, 0x38, 0xFF, 0xC5)] {
            let mix = |over: u32, under: u32, alpha: u32| (over * alpha + under * (255 - alpha)) / 255;
            for (abbreviation, _) in crate::teams::ALL {
                let color = tint(crate::teams::colors(abbreviation).unwrap(), dark).unwrap();
                let alpha = tint_alpha(dark);
                let (mut back, mut front) = (0, 0);
                for shift in [16, 8, 0] {
                    let tinted = mix(color >> shift & 0xFF, card, alpha);
                    back |= tinted << shift;
                    front |= mix(text, tinted, text_alpha) << shift;
                }
                let ratio = contrast(front, back);
                assert!(ratio >= 4.5, "{abbreviation} dark={dark}: {ratio}");
            }
        }
    }

    #[test]
    fn stands_out() {
        assert_eq!(visible(&[0xD91244, 0], false), Some(0xD91244)); // Raptors
        assert_eq!(visible(&[0, 0xFFFFFF], true), Some(0xFFFFFF)); // Nets: black does not show
        assert_eq!(visible(&[], true), None);
        for colors in [[0xFDB927, 0xFDB927], [0x98002E, 0], [0x0E2240, 0x12173F], [0xBBC4CA, 0xFFFFFF]] {
            for (dark, background) in [(false, 0xF7F7F7), (true, 0x383838)] {
                assert!(contrast(visible(&colors, dark).unwrap(), background) >= 3.0, "{colors:x?} {dark}");
            }
        }
    }
}
