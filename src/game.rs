#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    // In display order.
    Live,
    Scheduled,
    Finished,
}

/// A team's best player in points, rebounds or assists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leader {
    pub player: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Team {
    pub abbreviation: String,
    pub name: String,
    /// None before tip-off and for postponed or cancelled games.
    pub score: Option<i32>,
    pub logo: Option<String>,
    /// Without the city; may be empty.
    pub short_name: String,
    /// Wins and losses, as "16-12".
    pub record: String,
    /// Points in each period so far.
    pub periods: Vec<u16>,
    /// In points, rebounds and assists: of this game, or per game this season before it starts.
    pub leaders: [Option<Leader>; 3],
}

impl Team {
    /// ESPN keeps a version of every logo for dark backgrounds in a parallel folder.
    pub fn logo_url(&self, dark: bool) -> Option<String> {
        let url = self.logo.as_ref()?;
        Some(if dark { url.replace("/teamlogos/nba/500/", "/teamlogos/nba/500-dark/") } else { url.clone() })
    }

    pub fn nickname(&self) -> &str {
        if self.short_name.is_empty() { self.display_name() } else { &self.short_name }
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() { &self.abbreviation } else { &self.name }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub id: String,
    /// Tip-off in seconds since 1970, UTC.
    pub start: i64,
    pub start_known: bool,
    pub state: State,
    pub status: String,
    pub away: Team,
    pub home: Team,
}

/// A local date and time, as Windows reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

impl Game {
    /// Ahead now, or the winner once finished. Neither leads in a tie or without a score.
    pub fn away_leads(&self) -> bool {
        matches!((self.away.score, self.home.score), (Some(a), Some(h)) if a > h)
    }

    pub fn home_leads(&self) -> bool {
        matches!((self.away.score, self.home.score), (Some(a), Some(h)) if h > a)
    }

    /// As one sentence, for screen readers.
    pub fn describe(&self, status: &str) -> String {
        let side = |team: &Team| match team.score {
            Some(score) => format!("{} {score}", team.nickname()),
            None => team.nickname().to_string(),
        };
        let state = match self.state {
            State::Live => "đang diễn ra, ",
            State::Scheduled => "sắp diễn ra, ",
            State::Finished => "",
        };
        format!("{}, {}, {state}{status}", side(&self.away), side(&self.home))
    }

    pub fn has_details(&self) -> bool {
        [&self.away, &self.home].iter().any(|team| !team.periods.is_empty() || team.leaders.iter().any(Option::is_some))
    }

    pub fn has_score(&self) -> bool {
        self.away.score.is_some() && self.home.score.is_some()
    }

    /// Status for display. `local` is the tip-off in the user's time zone; its date is left out if it is that of `shown`.
    pub fn display_status(&self, local: LocalTime, shown: LocalTime) -> String {
        if self.state != State::Scheduled {
            if self.status.is_empty() { "Chưa có dữ liệu".into() } else { self.status.clone() }
        } else if !self.start_known {
            "Chưa có giờ".into()
        } else {
            // "00:00" looks like a missing time, but games at noon in New York do start at midnight in Vietnam.
            let midnight = (local.hour, local.minute) == (0, 0);
            let time = if midnight { "Nửa đêm".into() } else { format!("{:02}:{:02}", local.hour, local.minute) };
            if (local.year, local.month, local.day) == (shown.year, shown.month, shown.day) {
                time
            } else {
                format!("{:02}/{:02} {}", local.day, local.month, if midnight { "nửa đêm" } else { &time })
            }
        }
    }
}
