//! The box score and the play-by-play of one game, from a feed of about 500 KB of which little is kept.

use crate::espn::period_name;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::borrow::Cow;

/// More would only cost memory; nobody scrolls further back in a panel this small.
const PLAYS: usize = 60;

#[derive(Debug, Default, PartialEq)]
pub struct Details {
    /// Those who have played, starters first.
    pub away: Vec<Player>,
    pub home: Vec<Player>,
    /// The latest first.
    pub plays: Vec<Play>,
}

#[derive(Debug, PartialEq)]
pub struct Player {
    pub name: String,
    /// Minutes, points, rebounds and assists.
    pub stats: [String; 4],
}

#[derive(Debug, PartialEq)]
pub struct Play {
    /// "Q4 0:12"
    pub time: String,
    /// In ESPN's words.
    pub text: String,
    /// "102–109"
    pub score: String,
}

pub fn url(id: &str) -> String {
    format!("https://site.api.espn.com/apis/site/v2/sports/basketball/nba/summary?event={id}")
}

#[derive(Deserialize)]
struct Feed<'a> {
    #[serde(borrow)]
    boxscore: Option<&'a RawValue>,
    #[serde(borrow, default)]
    plays: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
struct BoxScore<'a> {
    #[serde(borrow, default)]
    players: Vec<TeamPlayers<'a>>,
}

#[derive(Deserialize)]
struct TeamPlayers<'a> {
    #[serde(borrow)]
    team: TeamName<'a>,
    #[serde(borrow, default)]
    statistics: Vec<Statistics<'a>>,
}

#[derive(Deserialize)]
struct TeamName<'a> {
    #[serde(borrow)]
    abbreviation: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Statistics<'a> {
    #[serde(borrow)]
    names: Vec<Cow<'a, str>>,
    #[serde(borrow)]
    athletes: Vec<PlayerInfo<'a>>,
}

#[derive(Deserialize)]
struct PlayerInfo<'a> {
    #[serde(borrow)]
    athlete: Athlete<'a>,
    #[serde(borrow, default)]
    stats: Vec<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct Athlete<'a> {
    #[serde(borrow, rename = "shortName")]
    name: Cow<'a, str>,
}

#[derive(Deserialize)]
struct PlayInfo<'a> {
    #[serde(borrow)]
    text: Cow<'a, str>,
    #[serde(rename = "awayScore")]
    away: i32,
    #[serde(rename = "homeScore")]
    home: i32,
    period: Period,
    #[serde(borrow)]
    clock: Clock<'a>,
}

#[derive(Deserialize)]
struct Period {
    number: i32,
}

#[derive(Deserialize)]
struct Clock<'a> {
    #[serde(borrow, rename = "displayValue")]
    value: Cow<'a, str>,
}

/// `away` and `home` are the abbreviations of the teams. None when the response is not in the expected format;
/// empty parts when the game has not started.
pub fn parse(json: &[u8], away: &str, home: &str) -> Option<Details> {
    let feed: Feed = serde_json::from_slice(json).ok()?;
    let teams = feed.boxscore.and_then(|json| serde_json::from_str::<BoxScore>(json.get()).ok()).map_or(vec![], |b| b.players);
    let players = |abbreviation: &str| -> Vec<Player> {
        let Some(table) = teams.iter().find(|t| t.team.abbreviation == abbreviation).and_then(|t| t.statistics.first()) else {
            return vec![];
        };
        table.athletes.iter().filter_map(|player| {
            let stat = |name: &str| {
                let index = table.names.iter().position(|other| other == name)?;
                Some(player.stats.get(index)?.to_string()) // those who did not play have none
            };
            Some(Player { name: player.athlete.name.to_string(), stats: [stat("MIN")?, stat("PTS")?, stat("REB")?, stat("AST")?] })
        }).collect()
    };
    let plays = feed.plays.iter().rev().filter_map(|json| serde_json::from_str::<PlayInfo>(json.get()).ok()).take(PLAYS)
        .map(|play| Play {
            time: format!("{} {}", period_name(play.period.number), play.clock.value),
            text: play.text.to_string(),
            score: format!("{}–{}", play.away, play.home),
        }).collect();
    Some(Details { away: players(away), home: players(home), plays })
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = include_str!("../tests/fixtures/espn-summary.json");

    #[test]
    fn real_game() {
        let details = parse(JSON.as_bytes(), "TOR", "WSH").unwrap();
        let first = &details.away[0];
        assert_eq!((&*first.name, first.stats.each_ref().map(|s| &**s)), ("R. Barrett", ["33", "9", "5", "3"]));
        assert!(!details.home.is_empty() && details.home != details.away);
        assert_eq!(details.plays.len(), 6);
        assert_eq!(details.plays.last().unwrap().time, "Q1 12:00"); // the jump ball comes last
        assert!(details.plays[0].time.starts_with("Q4") && details.plays[0].score == "102–109");
    }

    #[test]
    fn missing_parts() {
        assert_eq!(parse(br#"{"plays":[{"odd":1}]}"#, "TOR", "WSH"), Some(Details::default()));
        assert_eq!(parse(br#"{"boxscore":{"players":3}}"#, "TOR", "WSH"), Some(Details::default()));
        assert_eq!(parse(JSON.as_bytes(), "LAL", "BOS").unwrap().away, []);
        for bad in ["", "[]", "<html>"] {
            assert_eq!(parse(bad.as_bytes(), "TOR", "WSH"), None, "{bad}");
        }
    }
}
