//! How long to wait before the next request, in seconds.

use crate::game::{Game, State};

/// ESPN caches the feed for 10 seconds, so polling faster gains nothing.
pub const LIVE: u64 = 10;
pub const NEAR_TIP_OFF: u64 = 60;
pub const IDLE: u64 = 15 * 60;
pub const MAX_BACKOFF: u64 = 5 * 60;
const TIP_OFF_WINDOW: i64 = 15 * 60;

pub fn after_success(games: &[Game], now: i64) -> u64 {
    if games.iter().any(|g| g.state == State::Live) {
        return LIVE;
    }
    match games.iter().filter(|g| g.state == State::Scheduled).map(|g| g.start).min() {
        Some(start) => (start - now - TIP_OFF_WINDOW).clamp(NEAR_TIP_OFF as i64, IDLE as i64) as u64,
        None => IDLE,
    }
}

pub fn after_failure(consecutive: u32) -> u64 {
    (LIVE << consecutive.saturating_sub(1).min(10)).min(MAX_BACKOFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotator::tests::game;

    #[test]
    fn waits() {
        // Late tip-off, near, waking when the 15-minute window opens, far away.
        for (starts_in_minutes, expected) in [(-5, 60), (10, 60), (20, 300), (600, 900)] {
            assert_eq!(after_success(&[game("A", "B", State::Scheduled, starts_in_minutes)], 0), expected);
        }
        assert_eq!(after_success(&[game("A", "B", State::Finished, 0), game("C", "D", State::Live, 0)], 0), LIVE);
        assert_eq!(after_success(&[game("A", "B", State::Finished, 0)], 0), IDLE);
        assert_eq!(after_success(&[], 0), IDLE);
    }

    #[test]
    fn backs_off() {
        for (failures, expected) in [(1, 10), (2, 20), (3, 40), (5, 160), (500, 300)] {
            assert_eq!(after_failure(failures), expected);
        }
    }
}
