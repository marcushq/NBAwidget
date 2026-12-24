//! The tint of a card, calculated pixel by pixel.
//!
//! The tint is so weak that its color changes by only a few steps over hundreds of pixels, and the gradients of
//! Windows and macOS show each step as a stripe. Rounding each pixel up or down by a fixed pattern hides the steps.

/// An area by its left, top, right and bottom edges.
#[derive(Clone, Copy)]
pub struct Edges(pub f32, pub f32, pub f32, pub f32);

/// A picture with 4 bytes per pixel: blue, green, red and alpha, the colors already multiplied by alpha.
pub struct Picture<'a> {
    pub pixels: &'a mut [u8],
    /// Bytes from one row to the next.
    pub stride: usize,
    pub width: usize,
    pub height: usize,
}

/// Tints a rounded area from its left (or right) edge, fading out over `reach`. Leaves everything outside `clip`.
pub fn from_edge(picture: Picture, clip: Option<Edges>, area: Edges, radius: f32, reach: f32, argb: u32, from_right: bool) {
    let Edges(left, top, right, bottom) = area;
    let clip = clip.unwrap_or(Edges(0.0, 0.0, picture.width as f32, picture.height as f32));
    let (from, to) = if from_right { (right - reach, right) } else { (left, left + reach) };
    let range = |from: f32, to: f32, end: usize| (from.max(0.0) as usize).min(end)..(to.max(0.0).ceil() as usize).min(end);
    let columns = range(from.floor().max(clip.0.round()), to.ceil().min(clip.2.round()), picture.width);
    let rows = range(top.floor().max(clip.1.round()), bottom.ceil().min(clip.3.round()), picture.height);

    let color = [argb & 0xFF, argb >> 8 & 0xFF, argb >> 16 & 0xFF, 0xFF].map(|part| part as f32);
    // Slower towards the end, so that no end is visible.
    let strengths: Vec<f32> = columns.clone().map(|x| {
        let gone = if from_right { right - x as f32 - 0.5 } else { x as f32 + 0.5 - left } / reach;
        (argb >> 24) as f32 / 255.0 * (1.0 - gone.clamp(0.0, 1.0)).powf(1.2)
    }).collect();
    for y in rows {
        let middle = y as f32 + 0.5;
        let inside_y = (middle - top).min(bottom - middle);
        let row = &mut picture.pixels[y * picture.stride..][..picture.width * 4];
        for (x, strength) in columns.clone().zip(&strengths) {
            let middle = x as f32 + 0.5;
            let alpha = strength * cover((middle - left).min(right - middle), inside_y, radius);
            // The pattern moves along with the area, so it does not shimmer when scrolling.
            let threshold = threshold(x as f32 - left.floor(), y as f32 - top.floor());
            for (byte, color) in row[x * 4..][..4].iter_mut().zip(color) {
                *byte = (*byte as f32 + (color - *byte as f32) * alpha + threshold) as u8;
            }
        }
    }
}

/// How much of a pixel a rounded area covers, by the pixel's distance from the nearest edges.
fn cover(x: f32, y: f32, radius: f32) -> f32 {
    let inside = if x < radius && y < radius { radius - (radius - x).hypot(radius - y) } else { x.min(y) };
    (inside + 0.5).clamp(0.0, 1.0)
}

/// From just above 0 to just below 1, evenly spread with neighbors far apart ("interleaved gradient noise").
fn threshold(x: f32, y: f32) -> f32 {
    0.002 + 0.996 * (52.982_918 * (0.067_110_56 * x + 0.005_837_15 * y).fract()).fract().abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 400;
    const HEIGHT: usize = 128;

    fn tinted(back: [u8; 4], clip: Option<Edges>, from_right: bool) -> Vec<u8> {
        let mut pixels = back.repeat(WIDTH * HEIGHT);
        let picture = Picture { pixels: &mut pixels, stride: WIDTH * 4, width: WIDTH, height: HEIGHT };
        from_edge(picture, clip, Edges(10.0, 4.0, 390.0, 124.0), 12.0, 182.0, 0x4855_1082, from_right);
        pixels
    }

    fn at(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
        pixels[(y * WIDTH + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn has_no_stripes() {
        let pixels = tinted([0x2E, 0x30, 0x30, 0xFF], None, false);
        for channel in 0..3 {
            // Without the pattern, whole columns would keep one value and then jump by 1.
            let means: Vec<f32> = (12..190).map(|x| {
                (20..108).map(|y| at(&pixels, x, y)[channel] as f32).sum::<f32>() / 88.0
            }).collect();
            for pair in means.windows(2) {
                assert!((pair[0] - pair[1]).abs() < 0.75, "{pair:?}");
            }
            let exact = means.iter().filter(|mean| mean.fract() == 0.0).count();
            assert!(exact < 60, "{exact} columns of one value");
        }
    }

    #[test]
    fn stays_inside() {
        let back = [0x2E, 0x30, 0x30, 0xFF];
        let pixels = tinted(back, Some(Edges(0.0, 30.0, 400.0, 60.0)), true);
        for (x, y, changed) in [(389, 45, true), (391, 45, false), (100, 45, false), (380, 29, false), (380, 60, false), (380, 59, true)] {
            assert_eq!(at(&pixels, x, y) != back, changed, "{x} {y}");
        }
        assert_eq!(at(&tinted(back, None, false), 10, 4), back); // the rounded corner
        // Outside the picture there is nothing to tint.
        from_edge(Picture { pixels: &mut [0; 16], stride: 8, width: 2, height: 2 }, None,
            Edges(-50.0, -90.0, 80.0, -20.0), 12.0, 40.0, 0x48FF_FFFF, false);
    }

    #[test]
    fn colors_never_exceed_alpha() {
        for back in [[0x2E, 0x30, 0x30, 0xFF], [0, 0, 0, 0], [10, 10, 10, 0x66]] {
            for pixel in tinted(back, None, false).chunks(4) {
                assert!(pixel[..3].iter().all(|part| *part <= pixel[3]), "{pixel:?}");
                assert!(pixel[3] >= back[3]);
            }
        }
    }
}
