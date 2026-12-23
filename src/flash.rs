//! Remembers which scores have just changed, to light them up for a moment.

use crate::game::{Game, State};
use std::time::{Duration, Instant};

pub const DURATION: Duration = Duration::from_millis(1500);
/// How long the light stays full before it fades.
const HOLD: f32 = 0.4;

#[derive(Default)]
pub struct Flashes(Vec<(String, [Option<Instant>; 2])>);

impl Flashes {
    pub fn update(&mut self, old: &[Game], new: &[Game], now: Instant) {
        self.0.retain(|(_, sides)| sides.iter().flatten().any(|start| now.duration_since(*start) < DURATION));
        for game in new.iter().filter(|g| g.state != State::Scheduled) {
            let Some(before) = old.iter().find(|g| g.id == game.id) else { continue };
            let changed = [(&before.away, &game.away), (&before.home, &game.home)]
                .map(|(old, new)| old.score.is_some() && new.score.is_some() && old.score != new.score);
            if changed != [false, false] {
                self.0.retain(|(id, _)| *id != game.id);
                self.0.push((game.id.clone(), changed.map(|changed| changed.then_some(now))));
            }
        }
    }

    pub fn active(&self, now: Instant) -> bool {
        self.0.iter().any(|(id, _)| self.levels(id, now) != [0, 0])
    }

    /// Brightness of the away and home score, from 0 to 100.
    pub fn levels(&self, id: &str, now: Instant) -> [u8; 2] {
        let Some((_, sides)) = self.0.iter().find(|(other, _)| other == id) else { return [0, 0] };
        sides.map(|start| {
            let Some(start) = start else { return 0 };
            let progress = now.duration_since(start).as_secs_f32() / DURATION.as_secs_f32();
            (100.0 * ((1.0 - progress) / (1.0 - HOLD)).clamp(0.0, 1.0)) as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotator::tests::game;

    fn scored(away: i32, home: i32) -> Vec<Game> {
        let mut game = game("DET", "OKC", State::Live, 0);
        (game.away.score, game.home.score) = (Some(away), Some(home));
        vec![game]
    }

    #[test]
    fn lights_up_only_the_changed_score_and_fades() {
        let start = Instant::now();
        let mut flashes = Flashes::default();
        flashes.update(&[], &scored(10, 8), start); // first look: nothing is new
        assert!(!flashes.active(start));
        flashes.update(&scored(10, 8), &scored(10, 8), start);
        assert!(!flashes.active(start));
        flashes.update(&scored(10, 8), &scored(10, 11), start);
        assert_eq!(flashes.levels("DETOKC", start), [0, 100]);
        assert_eq!(flashes.levels("other", start), [0, 0]);
        let later = flashes.levels("DETOKC", start + DURATION * 7 / 10)[1];
        assert!((30..70).contains(&later), "{later}");
        assert!(!flashes.active(start + DURATION));
        flashes.update(&[game("DET", "OKC", State::Scheduled, 0)], &scored(0, 0), start + DURATION);
        assert!(!flashes.active(start + DURATION));
    }
}
