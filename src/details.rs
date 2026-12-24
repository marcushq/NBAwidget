//! The team statistics, the box score and the play-by-play of one game, from a feed of about 500 KB of which little is kept.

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
    pub stats: Vec<Stat>,
    /// The latest first.
    pub plays: Vec<Play>,
}

/// Both teams compared: in this game, or this season before it starts.
#[derive(Debug, PartialEq)]
pub struct Stat {
    pub label: &'static str,
    pub away: String,
    pub home: String,
    /// The away team's part of both values together, from 0 to 1.
    pub share: f32,
    pub away_better: bool,
    pub home_better: bool,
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
    #[serde(borrow, default)]
    teams: Vec<TeamStats<'a>>,
}

#[derive(Deserialize)]
struct TeamStats<'a> {
    #[serde(borrow)]
    team: TeamName<'a>,
    #[serde(borrow, default)]
    statistics: Vec<StatInfo<'a>>,
}

#[derive(Deserialize)]
struct StatInfo<'a> {
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(borrow, rename = "displayValue")]
    value: Cow<'a, str>,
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

/// ESPN's name, ours, and whether less is better. The feed has different ones before a game and from its start.
const STATS: [(&str, &str, bool); 20] = [
    ("Last Ten Games", "10 trận gần nhất", false),
    ("avgPoints", "Điểm ghi được", false),
    ("avgPointsAgainst", "Điểm để thua", true),
    ("fieldGoalPct", "Ném rổ", false),
    ("threePointFieldGoalPct", "Ném 3 điểm", false),
    ("freeThrowPct", "Ném phạt", false),
    ("totalRebounds", "Rebound", false),
    ("avgRebounds", "Rebound", false),
    ("offensiveRebounds", "Rebound tấn công", false),
    ("assists", "Kiến tạo", false),
    ("avgAssists", "Kiến tạo", false),
    ("steals", "Cướp bóng", false),
    ("avgSteals", "Cướp bóng", false),
    ("blocks", "Chặn bóng", false),
    ("avgBlocks", "Chặn bóng", false),
    ("totalTurnovers", "Mất bóng", true),
    ("avgTotalTurnovers", "Mất bóng", true),
    ("pointsInPaint", "Điểm khu hình thang", false),
    ("fastBreakPoints", "Điểm phản công", false),
    ("fouls", "Phạm lỗi", true),
];

fn team_stats(away: &TeamStats, home: &TeamStats) -> Vec<Stat> {
    let find = |team: &TeamStats, name: &str| team.statistics.iter().find(|s| s.name == name).map(|s| s.value.to_string());
    STATS.iter().filter_map(|&(name, label, less)| {
        let (a, h) = (find(away, name)?, find(home, name)?);
        // "4-6" counts as 4.
        let number = |text: &str| text.split('-').next()?.parse::<f32>().ok();
        let (x, y) = (number(&a)?, number(&h)?);
        let shown = |team: &TeamStats, value: String| match name.strip_suffix("Pct") {
            // Before a game there are only percentages.
            Some(shots) => match find(team, &format!("{shots}sMade-{shots}sAttempted")) {
                Some(made) => format!("{value}% ({})", made.replace('-', "/")),
                None => format!("{value}%"),
            },
            None => value.replace('.', ","),
        };
        Some(Stat {
            label,
            away: shown(away, a),
            home: shown(home, h),
            share: if x + y > 0.0 { x / (x + y) } else { 0.5 },
            away_better: if less { x < y } else { x > y },
            home_better: if less { y < x } else { y > x },
        })
    }).collect()
}

/// `away` and `home` are the abbreviations of the teams. None when the response is not in the expected format;
/// empty parts when the game has not started.
pub fn parse(json: &[u8], away: &str, home: &str) -> Option<Details> {
    let feed: Feed = serde_json::from_slice(json).ok()?;
    let score = feed.boxscore.and_then(|json| serde_json::from_str::<BoxScore>(json.get()).ok()).unwrap_or(BoxScore { players: vec![], teams: vec![] });
    let players = |abbreviation: &str| -> Vec<Player> {
        let Some(table) = score.players.iter().find(|t| t.team.abbreviation == abbreviation).and_then(|t| t.statistics.first()) else {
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
    let team = |abbreviation: &str| score.teams.iter().find(|t| t.team.abbreviation == abbreviation);
    let stats = team(away).zip(team(home)).map_or(vec![], |(away, home)| team_stats(away, home));
    let plays = feed.plays.iter().rev().filter_map(|json| serde_json::from_str::<PlayInfo>(json.get()).ok()).take(PLAYS)
        .map(|play| Play {
            time: format!("{} {}", period_name(play.period.number), play.clock.value),
            text: play.text.to_string(),
            score: format!("{}–{}", play.away, play.home),
        }).collect();
    Some(Details { away: players(away), home: players(home), stats, plays })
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
    fn compares_teams() {
        let stats = parse(JSON.as_bytes(), "TOR", "WSH").unwrap().stats;
        let get = |label: &str| stats.iter().find(|s| s.label == label).unwrap();
        assert_eq!((&*get("Ném rổ").away, &*get("Ném rổ").home), ("37% (34/92)", "53% (41/77)"));
        assert!(get("Ném rổ").home_better && !get("Ném rổ").away_better);
        assert!(get("Mất bóng").away_better); // 12 against 18: fewer is better
        assert_eq!((stats.len(), get("Rebound").share), (12, 43.0 / 89.0));

        let before = parse(include_bytes!("../tests/fixtures/espn-summary-before.json"), "DEN", "LAL").unwrap();
        let first: Vec<_> = before.stats.iter().take(4).map(|s| (s.label, &*s.away, &*s.home)).collect();
        assert_eq!(first, [("10 trận gần nhất", "4-6", "8-2"), ("Điểm ghi được", "115,5", "117,4"),
            ("Điểm để thua", "115,0", "111,7"), ("Ném rổ", "48%", "48%")]);
        assert!(!before.stats[3].away_better && !before.stats[3].home_better);
        assert!(before.plays.is_empty());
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
