use crate::game::{Game, State, Team};

/// The current day's games, and which of them the taskbar shows.
#[derive(Default)]
pub struct Slate {
    /// Live, then scheduled, then finished; within each, games of followed teams first, then by tip-off.
    games: Vec<Game>,
    followed: Vec<String>,
    /// Chosen by the user over the usual choice.
    pinned: Option<String>,
}

impl Slate {
    pub fn games(&self) -> &[Game] {
        &self.games
    }

    /// The pinned game, else a followed team's, else the first: a live one if there is any.
    /// It never changes by itself while that game is on the list, except to a followed team's game that goes live.
    pub fn current(&self) -> Option<&Game> {
        self.games.iter().find(|g| self.is_pinned(g))
            .or_else(|| self.games.iter().find(|g| self.is_followed_game(g)))
            .or(self.games.first())
    }

    /// The followed team's current or next game, which gets a card of its own.
    pub fn followed_game(&self) -> Option<usize> {
        self.games.iter().position(|g| g.state != State::Finished && self.is_followed_game(g))
    }

    pub fn is_pinned(&self, game: &Game) -> bool {
        self.pinned.as_ref() == Some(&game.id)
    }

    pub fn has_pin(&self) -> bool {
        self.pinned.is_some()
    }

    pub fn is_followed(&self, team: &Team) -> bool {
        self.followed.contains(&team.abbreviation)
    }

    fn is_followed_game(&self, game: &Game) -> bool {
        self.is_followed(&game.away) || self.is_followed(&game.home)
    }

    pub fn update(&mut self, games: Vec<Game>) {
        self.games = games;
        self.sort();
        if !self.games.iter().any(|g| self.is_pinned(g)) {
            self.pinned = None;
        }
    }

    pub fn follow(&mut self, abbreviations: &[String]) {
        self.followed = abbreviations.to_vec();
        self.sort();
    }

    pub fn toggle_pin(&mut self, index: usize) {
        let Some(game) = self.games.get(index) else { return };
        self.pinned = if self.is_pinned(game) { None } else { Some(game.id.clone()) };
    }

    /// Pins the next (1) or previous (-1) game.
    pub fn step(&mut self, step: isize) {
        let Some(current) = self.current().map(|g| g.id.clone()) else { return };
        let index = self.games.iter().position(|g| g.id == current).unwrap_or(0) as isize;
        let next = (index + step).rem_euclid(self.games.len() as isize) as usize;
        self.pinned = Some(self.games[next].id.clone());
    }

    /// For another day's games too.
    pub fn sort_games(&self, games: &mut [Game]) {
        games.sort_by_key(|g| (g.state, !self.is_followed_game(g), g.start));
    }

    fn sort(&mut self) {
        let mut games = std::mem::take(&mut self.games);
        self.sort_games(&mut games);
        self.games = games;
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

    fn slate(followed: &[&str]) -> Slate {
        let mut slate = Slate::default();
        slate.follow(&followed.iter().map(|f| f.to_string()).collect::<Vec<_>>());
        slate.update(vec![
            game("PHI", "CHA", State::Finished, 0),
            game("NY", "CLE", State::Finished, 1),
            game("IND", "LAL", State::Live, 0),
            game("DEN", "LAC", State::Live, 1),
            game("BOS", "MIA", State::Scheduled, 90),
        ]);
        slate
    }

    fn current(slate: &Slate) -> &str {
        &slate.current().unwrap().id
    }

    fn index(slate: &Slate, id: &str) -> usize {
        slate.games().iter().position(|g| g.id == id).unwrap()
    }

    #[test]
    fn groups_by_state_with_followed_teams_first() {
        let ids = |s: &Slate| s.games().iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&slate(&["LAC", "NY"])), ["DENLAC", "INDLAL", "BOSMIA", "NYCLE", "PHICHA"]);
        let mut changed = slate(&[]);
        assert_eq!(ids(&changed), ["INDLAL", "DENLAC", "BOSMIA", "PHICHA", "NYCLE"]);
        changed.follow(&["DEN".into()]);
        assert_eq!(ids(&changed)[0], "DENLAC");
    }

    #[test]
    fn taskbar_shows_the_followed_team_or_a_live_game() {
        assert_eq!(current(&slate(&[])), "INDLAL");
        assert_eq!(current(&slate(&["DEN"])), "DENLAC");
        assert_eq!(current(&slate(&["NY"])), "NYCLE"); // even when it is over
        assert_eq!(current(&slate(&["NY", "MIA"])), "BOSMIA");
        assert!(Slate::default().current().is_none());
    }

    #[test]
    fn followed_card_has_the_current_or_next_game() {
        let followed = |teams: &[&str]| {
            let slate = slate(teams);
            slate.followed_game().map(|index| slate.games()[index].id.clone())
        };
        assert_eq!(followed(&["DEN"]).as_deref(), Some("DENLAC"));
        assert_eq!(followed(&["MIA"]).as_deref(), Some("BOSMIA"));
        assert_eq!(followed(&["NY"]), None); // over: its next game comes from another feed
        assert_eq!(followed(&[]), None);
    }

    #[test]
    fn pin_holds_until_removed() {
        let mut s = slate(&["DEN"]);
        s.toggle_pin(index(&s, "PHICHA"));
        assert_eq!(current(&s), "PHICHA");
        s.follow(&["LAL".into()]);
        assert_eq!(current(&s), "PHICHA");
        s.toggle_pin(index(&s, "PHICHA"));
        assert_eq!(current(&s), "INDLAL");
        s.toggle_pin(99);
        s.toggle_pin(index(&s, "NYCLE"));
        s.update(vec![game("BOS", "MIA", State::Live, 0)]); // the next day
        assert_eq!(current(&s), "BOSMIA");
    }

    #[test]
    fn steps_through_all_games() {
        let mut s = slate(&[]);
        s.step(1);
        assert_eq!(current(&s), "DENLAC");
        s.step(-1);
        s.step(-1);
        assert_eq!(current(&s), "NYCLE");
        s.step(1);
        assert_eq!(current(&s), "INDLAL");
        s.update(vec![]);
        s.step(1);
        assert!(s.current().is_none());
    }
}
