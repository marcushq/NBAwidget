//! Lets the light under the mouse come and go softly, also when the mouse turns back halfway.

use std::time::{Duration, Instant};

const RISE: Duration = Duration::from_millis(130);
/// Slower, so that a mouse passing over a list leaves a soft trail instead of flicker.
const FALL: Duration = Duration::from_millis(220);

pub struct Hover<T> {
    target: Option<T>,
    /// What is lit or still fading, from 0 to 1.
    lit: Vec<(T, f32)>,
    last: Instant,
}

impl<T: Copy + PartialEq> Hover<T> {
    pub fn new() -> Hover<T> {
        Hover { target: None, lit: vec![], last: Instant::now() }
    }

    /// The mouse is on `target` at this moment. Without `softly`, everything changes at once.
    pub fn advance(&mut self, target: Option<T>, now: Instant, softly: bool) {
        // After a rest, time starts to count with this change.
        let passed = if self.active() { now.duration_since(self.last).as_secs_f32() } else { 0.0 };
        self.last = now;
        self.target = target;
        if let Some(item) = target.filter(|item| !self.lit.iter().any(|(lit, _)| lit == item)) {
            self.lit.push((item, 0.0));
        }
        for (item, level) in &mut self.lit {
            let on = Some(*item) == target;
            *level = match (softly, on) {
                (true, true) => (*level + passed / RISE.as_secs_f32()).min(1.0),
                (true, false) => (*level - passed / FALL.as_secs_f32()).max(0.0),
                (false, on) => f32::from(on),
            };
        }
        self.lit.retain(|(item, level)| *level > 0.0 || Some(*item) == target);
    }

    /// True while something still has to change.
    pub fn active(&self) -> bool {
        self.lit.iter().any(|(item, level)| *level != f32::from(Some(*item) == self.target))
    }

    /// How brightly an item is lit, from 0 to 1, with a gentle start and end.
    pub fn level(&self, item: T) -> f32 {
        let level = self.lit.iter().find(|(lit, _)| *lit == item).map_or(0.0, |(_, level)| *level);
        level * level * (3.0 - 2.0 * level)
    }
}

impl<T: Copy + PartialEq> Default for Hover<T> {
    fn default() -> Self {
        Hover::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_and_goes_softly() {
        let start = Instant::now();
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut hover = Hover::new();
        hover.advance(Some('a'), at(5_000), true); // a long rest before must not count
        assert_eq!(hover.level('a'), 0.0);
        assert!(hover.active());
        hover.advance(Some('a'), at(5_065), true);
        assert!((hover.level('a') - 0.5).abs() < 0.01);
        // The next one rises while this one falls from where it was.
        hover.advance(Some('b'), at(5_065), true);
        hover.advance(Some('b'), at(5_100), true);
        assert!(hover.level('a') > 0.0 && hover.level('a') < 0.5 && hover.level('b') > 0.0);
        hover.advance(Some('b'), at(5_400), true);
        assert_eq!((hover.level('a'), hover.level('b')), (0.0, 1.0));
        assert!(!hover.active());
        hover.advance(None, at(9_000), true);
        assert_eq!(hover.level('b'), 1.0);
        hover.advance(None, at(9_300), true);
        assert_eq!(hover.level('b'), 0.0);
        assert!(!hover.active());
    }

    #[test]
    fn changes_at_once_when_asked() {
        let mut hover = Hover::new();
        hover.advance(Some('a'), Instant::now(), false);
        assert_eq!(hover.level('a'), 1.0);
        hover.advance(Some('b'), Instant::now(), false);
        assert_eq!((hover.level('a'), hover.level('b')), (0.0, 1.0));
        assert!(!hover.active());
    }
}
