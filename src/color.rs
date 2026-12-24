//! Team colors that stay visible on the dark background.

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

/// The tints of two teams side by side. If they would look alike, one team takes its other color,
/// preferably not a gray.
pub fn tints(away: &[u32], home: &[u32]) -> Option<[u32; 2]> {
    let ([a, other_a], [h, other_h]) = (both_tints(away)?, both_tints(home)?);
    let options = [[a, h], [a, other_h], [other_a, h], [other_a, other_h]];
    let differ = |[a, h]: &&[u32; 2]| distance(*a, *h) >= DIFFERENT;
    if differ(&&options[0]) {
        return Some(options[0]);
    }
    options.iter().filter(differ).find(|[a, h]| colorful(*a) && colorful(*h))
        .or_else(|| options.iter().max_by(|a, b| distance(a[0], a[1]).total_cmp(&distance(b[0], b[1]))))
        .copied()
}

/// The team's main and other color, made fit for a tint. The main one is the color people know the team by:
/// the first that is not black, white or gray.
fn both_tints(colors: &[u32]) -> Option<[u32; 2]> {
    let (first, second) = (*colors.first()?, *colors.get(1).unwrap_or(&colors[0]));
    let (first, second) = if !colorful(first) && colorful(second) { (second, first) } else { (first, second) };
    // White and cream would be so bright on the dark background that text on them is hard to read.
    let soften = |color| {
        let bright = contrast(color, BACKGROUND) > 5.5;
        if bright { [16, 8, 0].iter().fold(0, |c, shift| c | (color >> shift & 0xFF) * 4 / 5 << shift) } else { color }
    };
    Some([until(soften(first), 1.6)?, until(soften(second), 1.6)?])
}

/// The color people know the team by, visible on a card, and black or white for text on it.
pub fn badge(colors: &[u32]) -> Option<(u32, u32)> {
    let [color, _] = both_tints(colors)?;
    let text = if contrast(color, 0xFF_FFFF) >= 4.5 { 0xFF_FFFF } else { 0 };
    Some((0xFF00_0000 | color, 0xFF00_0000 | text))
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
pub const TINT_ALPHA: u32 = 0x48;

/// A card in the window.
const BACKGROUND: u32 = 0x30_302E;

/// Mixed with white as little as needed for this contrast.
fn until(first: u32, least: f32) -> Option<u32> {
    let mix = |step: u32| {
        [16, 8, 0].iter().fold(0, |color, shift| {
            let (from, to) = (first >> shift & 0xFF, 0xFF);
            color | (from * (10 - step) + to * step) / 10 << shift
        })
    };
    (0..=10).map(mix).find(|color| contrast(*color, BACKGROUND) >= least)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(team: &str) -> &'static [u32; 2] {
        crate::teams::colors(team).unwrap()
    }

    #[test]
    fn tints_with_the_known_color() {
        let [blue, _] = both_tints(colors("DAL")).unwrap(); // not the silver
        assert!(blue & 0xFF > (blue >> 16 & 0xFF) + 0x40, "{blue:x}");
        assert_eq!(both_tints(&[]), None);
    }

    #[test]
    fn text_on_a_tint_is_readable() {
        // Soft white, as in panel.rs, on a card under the mouse at the strongest point of the tint.
        let mix = |over: u32, under: u32, alpha: u32| (over * alpha + under * (255 - alpha)) / 255;
        for (abbreviation, _) in crate::teams::ALL {
            for color in both_tints(colors(abbreviation)).unwrap() {
                let (mut back, mut front) = (0, 0);
                for shift in [16, 8, 0] {
                    let tinted = mix(color >> shift & 0xFF, 0x39, TINT_ALPHA);
                    back |= tinted << shift;
                    front |= mix(0xF5, tinted, 0xD8) << shift;
                }
                let ratio = contrast(front, back);
                assert!(ratio >= 4.5, "{abbreviation}: {ratio}");
            }
        }
    }

    #[test]
    fn badges_are_readable() {
        for (abbreviation, _) in crate::teams::ALL {
            let (color, text) = badge(colors(abbreviation)).unwrap();
            assert!(contrast(color, text) >= 4.5, "{abbreviation}");
            assert!(contrast(color, BACKGROUND) >= 1.5, "{abbreviation}");
        }
    }

    #[test]
    fn all_teams_differ_side_by_side() {
        let mut alike = vec![];
        for (away, _) in crate::teams::ALL {
            for (home, _) in crate::teams::ALL.iter().filter(|(home, _)| *home != away) {
                let [a, h] = tints(colors(away), colors(home)).unwrap();
                // Memphis and Sacramento only have muted colors: grayish blue and purple is the best there is.
                let muted = ["MEM", "SAC"].contains(&away) && ["MEM", "SAC"].contains(home);
                if distance(a, h) < if muted { 0.15 } else { DIFFERENT } {
                    alike.push(format!("{away}-{home} {a:x} {h:x}"));
                }
            }
        }
        assert!(alike.is_empty(), "{alike:#?}");
    }

    #[test]
    fn the_main_color_is_kept_unless_both_are_alike() {
        let main = |team| both_tints(colors(team)).unwrap()[0];
        assert_eq!(tints(colors("DAL"), colors("GS")), Some([main("DAL"), main("GS")]));
        let [toronto, washington] = tints(colors("TOR"), colors("WSH")).unwrap(); // both red
        assert_eq!(toronto, main("TOR"));
        assert_ne!(washington, main("WSH"));
    }
}
