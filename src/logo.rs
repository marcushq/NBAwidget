//! Makes logos look equally large: a wide and a tall one get the same area, not the same box.

/// The space reserved for a logo at 100% scale, with some air around it.
pub const WIDTH: f32 = 30.0;
pub const HEIGHT: f32 = 24.0;
/// Side of a square logo; others get the same area as far as the space allows.
const SIDE: f32 = 17.5;
/// The largest size. Wider than tall because wide logos need it.
const LARGEST: (f32, f32) = (25.0, 20.0);

/// Size to draw a logo whose visible part is `width` x `height`, at 100% scale.
pub fn fit(width: f32, height: f32) -> (f32, f32) {
    let factor = (SIDE / (width * height).sqrt()).min(LARGEST.0 / width).min(LARGEST.1 / height);
    (width * factor, height * factor)
}

/// The part of a picture that is not transparent, as left, top, width, height.
/// `alpha(x, y)` gives the opacity of a pixel.
pub fn visible_part(width: usize, height: usize, alpha: impl Fn(usize, usize) -> u8) -> Option<(usize, usize, usize, usize)> {
    let visible = |x, y| alpha(x, y) >= 32; // ignores faint shadows
    let (mut left, mut right, mut top, mut bottom) = (width, 0, height, 0);
    for y in 0..height {
        if let Some(first) = (0..width).find(|x| visible(*x, y)) {
            let last = (first..width).rev().find(|x| visible(*x, y)).unwrap_or(first);
            (left, right) = (left.min(first), right.max(last));
            (top, bottom) = (top.min(y), y);
        }
    }
    (left <= right && top <= bottom).then(|| (left, top, right - left + 1, bottom - top + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_areas_within_the_space() {
        // Celtics, Lakers, Knicks, Kings, Magic: visible sizes of the real files.
        for (w, h) in [(460.0, 460.0), (460.0, 282.0), (460.0, 376.0), (402.0, 461.0), (461.0, 333.0)] {
            let (width, height) = fit(w, h);
            assert!((width * height - SIDE * SIDE).abs() < 1.0, "{w}x{h}");
            assert!((width / height - w / h).abs() < 0.01);
        }
        // The Pelicans' wings and the Rockets' R are too long for that and touch the edge instead.
        assert_eq!(fit(460.0, 178.0).0, LARGEST.0);
        assert_eq!(fit(347.0, 460.0).1, LARGEST.1);
    }

    #[test]
    fn finds_the_visible_part() {
        let alpha = |x, y| if (3..=6).contains(&x) && (2..=4).contains(&y) { 255 } else { 10 };
        assert_eq!(visible_part(10, 8, alpha), Some((3, 2, 4, 3)));
        assert_eq!(visible_part(10, 8, |_, _| 255), Some((0, 0, 10, 8)));
        assert_eq!(visible_part(10, 8, |x, y| if (x, y) == (0, 0) { 255 } else { 0 }), Some((0, 0, 1, 1)));
        assert_eq!(visible_part(10, 8, |_, _| 0), None);
    }
}
