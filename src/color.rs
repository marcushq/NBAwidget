//! Team colors that stay visible on the light and dark background.

/// Red, green and blue as amounts of light.
fn linear(rgb: u32) -> [f32; 3] {
    channels(rgb).map(|value| {
        let value = value / 255.0;
        if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    })
}

fn luminance(rgb: u32) -> f32 {
    let [r, g, b] = linear(rgb);
    0.2126 * r + 0.7152 * g + 0.0722 * b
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

/// The two colors of a wide tint, from the edge inwards. It needs less contrast than a thin line, but should start
/// with the color people know the team by: the first one that is not black, white or gray.
pub fn tint(colors: &[u32], dark: bool) -> Option<[u32; 2]> {
    let (first, second) = (*colors.first()?, *colors.get(1).unwrap_or(&colors[0]));
    let (first, second) = if !colorful(first) && colorful(second) { (second, first) } else { (first, second) };
    // White and cream would be so bright on the dark background that text on them is hard to read.
    let soften = |color| {
        let bright = dark && contrast(color, background(true)) > 7.5;
        if bright { [16, 8, 0].iter().fold(0, |c, shift| c | (color >> shift & 0xFF) * 4 / 5 << shift) } else { color }
    };
    Some([until(soften(first), dark, 1.6)?, until(soften(second), dark, 1.6)?])
}

/// The tints of two teams side by side. If they would start alike, one team starts with its other color,
/// preferably not a gray.
pub fn tints(away: &[u32], home: &[u32], dark: bool) -> Option<[[u32; 2]; 2]> {
    let (a, h) = (tint(away, dark)?, tint(home, dark)?);
    let turned = |[first, second]: [u32; 2]| [second, first];
    // A gray between two colors looks like dirt, and a turned team's main color is the one to avoid.
    let clean = |[first, second]: [u32; 2], main: u32| {
        [first, if first != main || !colorful(second) { first } else { second }]
    };
    let options = [[a, h], [a, turned(h)], [turned(a), h], [turned(a), turned(h)]];
    let distance = |[a, h]: &[[u32; 2]; 2]| distance(a[0], h[0]);
    let differ = |option: &&[[u32; 2]; 2]| distance(option) >= DIFFERENT;
    let [away, home] = if differ(&&options[0]) { options[0] } else { *options.iter().filter(differ).find(|[a, h]| colorful(a[0]) && colorful(h[0]))
        .or_else(|| options.iter().max_by(|a, b| distance(a).total_cmp(&distance(b))))? };
    Some([clean(away, a[0]), clean(home, h[0])])
}

/// Colors at least this far apart are told apart at a glance, even as a weak tint.
const DIFFERENT: f32 = 0.2;

fn channels(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (color >> shift & 0xFF) as f32)
}

/// How different two colors look, by their place in the OKLab color space. The hue counts more than the
/// lightness, of which little is left in a weak tint.
fn distance(a: u32, b: u32) -> f32 {
    let lab = |color| {
        let [r, g, b] = linear(color);
        let l = (0.4122 * r + 0.5363 * g + 0.0515 * b).cbrt();
        let m = (0.2119 * r + 0.6807 * g + 0.1074 * b).cbrt();
        let s = (0.0883 * r + 0.2817 * g + 0.6300 * b).cbrt();
        [0.2105 * l + 0.7936 * m - 0.0041 * s, 2.0 * (1.9780 * l - 2.4286 * m + 0.4506 * s),
            2.0 * (0.0259 * l + 0.7828 * m - 0.8087 * s)]
    };
    lab(a).iter().zip(lab(b)).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
}

fn colorful(color: u32) -> bool {
    let [r, g, b] = channels(color);
    r.max(g).max(b) - r.min(g).min(b) >= 40.0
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
        let [blue, _] = tint(&[0x0064B1, 0xBBC4CA], true).unwrap(); // Mavericks: blue, not the silver
        assert!(blue & 0xFF > (blue >> 16 & 0xFF) + 0x40, "{blue:x}");
        assert_eq!(tint(&[0, 0xC4CED4], false), Some([0, tint(&[0xC4CED4], false).unwrap()[0]])); // Spurs
        assert_eq!(tint(&[], false), None);
    }

    #[test]
    fn text_on_a_tint_is_readable() {
        // The strongest tint and the soft text of the cards, as in win/games.rs.
        for (dark, card, text, text_alpha) in [(false, 0xFB, 0, 0x9E), (true, 0x38, 0xFF, 0xC5)] {
            let mix = |over: u32, under: u32, alpha: u32| (over * alpha + under * (255 - alpha)) / 255;
            let alpha = tint_alpha(dark);
            for (abbreviation, _) in crate::teams::ALL {
                for color in tint(crate::teams::colors(abbreviation).unwrap(), dark).unwrap() {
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
    }

    #[test]
    fn like_colors_are_avoided() {
        let start = |away, home, dark| {
            let colors = |team| crate::teams::colors(team).unwrap();
            let [a, h] = tints(colors(away), colors(home), dark).unwrap();
            (a[0], h[0])
        };
        assert_eq!(start("DAL", "GS", false), (0x0064B1, tint(&[0xFDB927], false).unwrap()[0]));
        assert_eq!(start("TOR", "WSH", false), (0xD91244, 0x002B5C)); // both red: Washington turns blue
        let colors = |team| crate::teams::colors(team).unwrap();
        let [toronto, washington] = tints(colors("TOR"), colors("WSH"), false).unwrap();
        assert_eq!(toronto, [0xD91244; 2]); // without its black
        assert_eq!(washington, [0x002B5C; 2]); // without the red that was avoided
        assert_eq!(start("DET", "OKC", false), (0x1D428A, 0xEF3B24)); // both blue: Oklahoma City turns red
    }

    #[test]
    fn all_teams_differ_side_by_side() {
        let colors = |abbreviation| crate::teams::colors(abbreviation).unwrap();
        let mut alike = vec![];
        for dark in [false, true] {
            for (away, _) in crate::teams::ALL {
                for (home, _) in crate::teams::ALL.iter().filter(|(home, _)| *home != away) {
                    let [a, h] = tints(colors(away), colors(home), dark).unwrap();
                    // Memphis and Sacramento only have muted colors: grayish blue and purple is the best there is.
                    let muted = dark && ["MEM", "SAC"].contains(&away) && ["MEM", "SAC"].contains(home);
                    if distance(a[0], h[0]) < if muted { 0.15 } else { DIFFERENT } {
                        alike.push(format!("{away}-{home} dark={dark} {:x} {:x}", a[0], h[0]));
                    }
                }
            }
        }
        assert!(alike.is_empty(), "{alike:#?}");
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
