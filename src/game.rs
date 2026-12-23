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
    /// The team's colors as RGB, the main one first.
    pub colors: Vec<u32>,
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

    pub fn has_details(&self) -> bool {
        [&self.away, &self.home].iter().any(|team| !team.periods.is_empty() || team.leaders.iter().any(Option::is_some))
    }

    pub fn has_score(&self) -> bool {
        self.away.score.is_some() && self.home.score.is_some()
    }

    /// Status for display. `local` is the tip-off in the user's time zone.
    pub fn display_status(&self, local: LocalTime, now: LocalTime) -> String {
        if self.state != State::Scheduled {
            self.status.clone()
        } else if !self.start_known {
            "Chưa có giờ".into()
        } else if (local.year, local.month, local.day) == (now.year, now.month, now.day) {
            format!("{:02}:{:02}", local.hour, local.minute)
        } else {
            format!("{:02}/{:02} {:02}:{:02}", local.day, local.month, local.hour, local.minute)
        }
    }
}
