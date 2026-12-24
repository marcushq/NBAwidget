//! Finds free room on the taskbar between its buttons.

/// The free stretch nearest to the wanted end of `left..right` that is at least `minimum` wide.
/// `taken`: left and right edges of the buttons, in any order.
pub fn find(taken: &[(i32, i32)], left: i32, right: i32, at_left: bool, minimum: i32) -> Option<(i32, i32)> {
    let mut taken = taken.to_vec();
    taken.sort_unstable();
    taken.push((right, right));
    let mut free = vec![];
    let mut from = left;
    for (start, end) in taken {
        if start.min(right) - from >= minimum {
            free.push((from, start.min(right)));
        }
        from = from.max(end);
    }
    if at_left { free.first().copied() } else { free.last().copied() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_nearest_free_room() {
        let centered = [(600, 640), (400, 600), (640, 800)];
        assert_eq!(find(&centered, 0, 1200, false, 100), Some((800, 1200)));
        assert_eq!(find(&centered, 0, 1200, true, 100), Some((0, 400)));
        // The weather button is at the far left: start after it.
        assert_eq!(find(&[(0, 90), (400, 800)], 0, 1200, true, 100), Some((90, 400)));
        // Too crowded at the right: use the left.
        assert_eq!(find(&centered, 0, 850, false, 100), Some((0, 400)));
        assert_eq!(find(&[(0, 1150)], 0, 1200, false, 100), None);
        assert_eq!(find(&[], 0, 1200, false, 100), Some((0, 1200)));
        assert_eq!(find(&[(1100, 1300)], 0, 1200, false, 100), Some((0, 1100)));
    }
}
