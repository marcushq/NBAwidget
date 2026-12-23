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
    let (background, target) = if dark { (0x38_3838, 0xFF_FFFF) } else { (0xF7_F7F7, 0) };
    if let Some(color) = colors.iter().find(|color| contrast(**color, background) >= 3.0) {
        return Some(*color);
    }
    let first = *colors.first()?;
    let mix = |step: u32| {
        [16, 8, 0].iter().fold(0, |color, shift| {
            let (from, to) = (first >> shift & 0xFF, target >> shift & 0xFF);
            color | (from * (10 - step) + to * step) / 10 << shift
        })
    };
    (1..=10).map(mix).find(|color| contrast(*color, background) >= 3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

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
