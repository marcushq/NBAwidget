use crate::game::{Game, State, Team};

/// Orders the games and decides which one the widget shows.
#[derive(Default)]
pub struct Rotator {
    /// Live, then scheduled, then finished; favorite teams first within each group.
    games: Vec<Game>,
    favorites: Vec<String>,
    current: Option<String>,
    pinned: Option<String>,
}

impl Rotator {
    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn current(&self) -> Option<&Game> {
        self.games.iter().find(|g| Some(&g.id) == self.current.as_ref())
    }

    /// The game to show large: the pinned one, else a live one, else a favorite's, else the first.
    pub fn featured(&self) -> Option<usize> {
        let favorite = |g: &Game| self.is_favorite(&g.away) || self.is_favorite(&g.home);
        let find = |wanted: &dyn Fn(&Game) -> bool| self.games.iter().position(wanted);
        // Within the live games favorites already come first.
        find(&|g| self.is_pinned(g)).or_else(|| find(&|g| g.state == State::Live)).or_else(|| find(&favorite))
            .or(if self.games.is_empty() { None } else { Some(0) })
    }

    pub fn is_pinned(&self, game: &Game) -> bool {
        self.pinned.as_ref() == Some(&game.id)
    }

    pub fn is_favorite(&self, team: &Team) -> bool {
        self.favorites.contains(&team.abbreviation)
    }

    /// Replaces the games, staying on the current one if it still exists.
    pub fn update(&mut self, games: Vec<Game>) {
        self.games = games;
        self.sort();
        if !self.games.iter().any(|g| Some(&g.id) == self.pinned.as_ref()) {
            self.pinned = None;
        }
        if self.current().is_none() {
            self.current = self.games.first().map(|g| g.id.clone());
        }
    }

    pub fn set_favorites(&mut self, abbreviations: &[String]) {
        self.favorites = abbreviations.to_vec();
        self.sort();
    }

    /// Pins a game so rotation stays on it, or unpins it if it is already pinned.
    pub fn toggle_pin(&mut self, index: usize) {
        let Some(game) = self.games.get(index) else { return };
        if self.is_pinned(game) {
            self.pinned = None;
        } else {
            self.pinned = Some(game.id.clone());
            self.current = self.pinned.clone();
        }
    }

    /// Manual step through every game. With a pin, the next timed step goes back to it.
    pub fn step(&mut self, step: isize) {
        self.step_among(step, |_| true);
    }

    /// Timed step: the pinned game, else live favorites, else live games, else everything.
    pub fn auto_advance(&mut self) {
        if self.pinned.is_some() {
            self.current = self.pinned.clone();
            return;
        }
        let live = |g: &Game| g.state == State::Live;
        let favorites = self.favorites.clone();
        let favorite = |g: &Game| favorites.contains(&g.away.abbreviation) || favorites.contains(&g.home.abbreviation);
        if self.games.iter().any(|g| live(g) && favorite(g)) {
            self.step_among(1, |g| live(g) && favorite(g));
        } else if self.games.iter().any(live) {
            self.step_among(1, live);
        } else {
            self.step_among(1, |_| true);
        }
    }

    fn sort(&mut self) {
        let favorites = &self.favorites;
        self.games.sort_by_key(|g| {
            let favorite = favorites.contains(&g.away.abbreviation) || favorites.contains(&g.home.abbreviation);
            (g.state, !favorite, g.start)
        });
    }

    fn step_among(&mut self, step: isize, allowed: impl Fn(&Game) -> bool) {
        let games: Vec<&Game> = self.games.iter().filter(|g| allowed(g)).collect();
        if games.is_empty() {
            return;
        }
        let next = match games.iter().position(|g| Some(&g.id) == self.current.as_ref()) {
            Some(index) => (index as isize + step).rem_euclid(games.len() as isize) as usize,
            None => 0,
        };
        self.current = Some(games[next].id.clone());
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn game(away: &str, home: &str, state: State, minutes: i64) -> Game {
        let team = |name: &str| Team { abbreviation: name.into(), ..Team::default() };
        Game {
            id: format!("{away}{home}"),
            start: minutes * 60,
            start_known: true,
            state,
            status: String::new(),
            away: team(away),
            home: team(home),
        }
    }

    fn rotator(favorites: &[&str]) -> Rotator {
        let mut rotator = Rotator::default();
        rotator.set_favorites(&favorites.iter().map(|f| f.to_string()).collect::<Vec<_>>());
        rotator.update(vec![
            game("PHI", "CHA", State::Finished, 0),
            game("NY", "CLE", State::Finished, 1),
            game("IND", "LAL", State::Live, 0),
            game("DEN", "LAC", State::Live, 1),
            game("BOS", "MIA", State::Scheduled, 90),
        ]);
        rotator
    }

    fn current(rotator: &Rotator) -> &str {
        &rotator.current().unwrap().id
    }

    fn index(rotator: &Rotator, id: &str) -> usize {
        rotator.games().iter().position(|g| g.id == id).unwrap()
    }

    #[test]
    fn favorites_come_first_within_their_group() {
        let ids = |r: &Rotator| r.games().iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&rotator(&["LAC", "NY"])), ["DENLAC", "INDLAL", "BOSMIA", "NYCLE", "PHICHA"]);
        let mut changed = rotator(&[]);
        assert_eq!(ids(&changed)[0], "INDLAL");
        changed.set_favorites(&["DEN".into()]);
        assert_eq!(ids(&changed)[0], "DENLAC");
    }

    #[test]
    fn rotates_among_live_games_but_steps_reach_all() {
        let mut r = rotator(&[]);
        assert_eq!(current(&r), "INDLAL");
        r.auto_advance();
        assert_eq!(current(&r), "DENLAC");
        r.auto_advance();
        assert_eq!(current(&r), "INDLAL");
        r.step(-1);
        assert_eq!(current(&r), "NYCLE");
        r.auto_advance();
        assert_eq!(current(&r), "INDLAL");
    }

    #[test]
    fn stays_on_live_favorite() {
        let mut r = rotator(&["DEN"]);
        r.step(1);
        for _ in 0..2 {
            r.auto_advance();
            assert_eq!(current(&r), "DENLAC");
        }
    }

    #[test]
    fn pin_holds_until_removed() {
        let mut r = rotator(&["DEN"]);
        r.toggle_pin(index(&r, "PHICHA"));
        r.auto_advance();
        assert_eq!(current(&r), "PHICHA");
        r.step(-1);
        assert_ne!(current(&r), "PHICHA");
        r.auto_advance();
        assert_eq!(current(&r), "PHICHA");
        r.toggle_pin(index(&r, "PHICHA"));
        r.auto_advance();
        assert_eq!(current(&r), "DENLAC");
    }

    #[test]
    fn features_the_most_interesting_game() {
        let featured = |r: &Rotator| r.featured().map(|index| r.games()[index].id.clone()).unwrap_or_default();
        assert_eq!(featured(&rotator(&[])), "INDLAL");
        assert_eq!(featured(&rotator(&["DEN", "NY"])), "DENLAC");
        let mut r = rotator(&["NY"]);
        assert_eq!(featured(&r), "INDLAL"); // live beats a favorite that is done
        r.toggle_pin(index(&r, "PHICHA"));
        assert_eq!(featured(&r), "PHICHA");
        r.update(vec![game("BOS", "MIA", State::Scheduled, 9), game("NY", "CLE", State::Finished, 1)]);
        assert_eq!(featured(&r), "NYCLE");
        r.update(vec![]);
        assert_eq!(r.featured(), None);
    }

    #[test]
    fn survives_changing_lists() {
        let mut r = rotator(&[]);
        r.toggle_pin(index(&r, "PHICHA"));
        r.toggle_pin(99);
        r.update(vec![game("BOS", "MIA", State::Live, 0), game("DEN", "LAC", State::Live, 1)]);
        assert!(!r.games().iter().any(|g| r.is_pinned(g)));
        assert_eq!(current(&r), "BOSMIA");
        r.step(1);
        r.update(vec![game("DEN", "LAC", State::Finished, 1), game("BOS", "MIA", State::Live, 0)]);
        assert_eq!(current(&r), "DENLAC");
        r.update(vec![]);
        assert!(r.current().is_none());
        r.step(1);
        r.auto_advance();
        assert!(r.current().is_none());
    }
}
