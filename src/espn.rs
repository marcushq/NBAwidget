//! ESPN's public but undocumented scoreboard feed.

use crate::days;
use crate::game::{Game, Leader, State, Team};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::borrow::Cow;

/// No "dates" parameter: ESPN picks the current NBA day, which is not the user's local date.
pub const URL: &str = "https://site.api.espn.com/apis/site/v2/sports/basketball/nba/scoreboard";

pub fn day_url(day: u32) -> String {
    format!("{URL}?dates={day}")
}

#[derive(Debug, Default, PartialEq)]
pub struct Scoreboard {
    pub games: Vec<Game>,
    /// The current NBA day. ESPN leaves it out when asked for a specific day.
    pub day: Option<u32>,
    /// The season's days with games.
    pub calendar: Vec<u32>,
}

// The feed is about 200 KB. Only the fields below are ever copied out of it.
#[derive(Deserialize)]
struct Feed<'a> {
    #[serde(borrow)]
    events: Vec<&'a RawValue>,
    #[serde(borrow)]
    day: Option<&'a RawValue>,
    #[serde(borrow, default)]
    leagues: Vec<League<'a>>,
}

#[derive(Deserialize)]
struct League<'a> {
    #[serde(borrow, default)]
    calendar: Vec<&'a RawValue>,
}

#[derive(Deserialize)]
struct Day<'a> {
    #[serde(borrow)]
    date: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Event<'a> {
    #[serde(borrow)]
    id: Cow<'a, str>,
    #[serde(borrow)]
    date: Cow<'a, str>,
    #[serde(borrow)]
    status: Status<'a>,
    #[serde(borrow)]
    competitions: Vec<Competition<'a>>,
}

#[derive(Deserialize)]
struct Status<'a> {
    #[serde(borrow, rename = "displayClock", default)]
    clock: Cow<'a, str>,
    #[serde(default)]
    period: i32,
    #[serde(borrow, rename = "type")]
    kind: StatusType<'a>,
}

#[derive(Deserialize)]
struct StatusType<'a> {
    #[serde(borrow, default)]
    name: Cow<'a, str>,
    #[serde(borrow)]
    state: Cow<'a, str>,
    completed: bool,
    #[serde(borrow, rename = "shortDetail", default)]
    short_detail: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Competition<'a> {
    #[serde(rename = "timeValid")]
    time_valid: Option<bool>,
    #[serde(borrow)]
    competitors: Vec<Competitor<'a>>,
}

#[derive(Deserialize)]
struct Competitor<'a> {
    #[serde(borrow, rename = "homeAway")]
    side: Cow<'a, str>,
    #[serde(borrow)]
    score: Option<Cow<'a, str>>,
    #[serde(borrow)]
    team: TeamInfo<'a>,
    // Extras: read separately, so an unexpected format costs only the details and not the score.
    #[serde(borrow)]
    linescores: Option<&'a RawValue>,
    #[serde(borrow)]
    leaders: Option<&'a RawValue>,
    #[serde(borrow)]
    records: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Period {
    value: f32,
}

#[derive(Deserialize)]
struct Record<'a> {
    #[serde(borrow)]
    summary: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Category<'a> {
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(borrow, default)]
    leaders: Vec<Best<'a>>,
}

#[derive(Deserialize)]
struct Best<'a> {
    #[serde(borrow, rename = "displayValue")]
    value: Cow<'a, str>,
    #[serde(borrow)]
    athlete: Athlete<'a>,
}

#[derive(Deserialize)]
struct Athlete<'a> {
    #[serde(borrow, rename = "shortName")]
    name: Cow<'a, str>,
}

#[derive(Deserialize)]
struct TeamInfo<'a> {
    #[serde(borrow, rename = "shortDisplayName")]
    short_name: Option<Cow<'a, str>>,
    #[serde(borrow)]
    abbreviation: Option<Cow<'a, str>>,
    #[serde(borrow, rename = "displayName")]
    name: Option<Cow<'a, str>>,
    #[serde(borrow)]
    logo: Option<Cow<'a, str>>,
}

/// None when the response is not in the expected format.
pub fn parse(json: &[u8]) -> Option<Scoreboard> {
    let feed: Feed = serde_json::from_slice(json).ok()?;
    // One odd game should not hide the others.
    let games: Vec<Game> = feed.events.iter().filter_map(|event| parse_game(event.get())).collect();
    // Never the same game twice; the later entry is the newer one.
    let mut unique: Vec<Game> = Vec::with_capacity(games.len());
    for game in games {
        match unique.iter_mut().find(|other| other.id == game.id) {
            Some(other) => *other = game,
            None => unique.push(game),
        }
    }
    let games = unique;
    if games.is_empty() && !feed.events.is_empty() {
        return None;
    }
    // Without these two the scores still work, only browsing by day does not.
    let day = feed.day.and_then(|day| serde_json::from_str::<Day>(day.get()).ok()).and_then(|day| days::parse(&day.date));
    let calendar = feed.leagues.iter().flat_map(|league| &league.calendar)
        .filter_map(|date| days::parse(&serde_json::from_str::<Cow<str>>(date.get()).ok()?)).collect();
    Some(Scoreboard { games, day, calendar })
}

fn parse_game(json: &str) -> Option<Game> {
    let event: Event = serde_json::from_str(json).ok()?;
    let kind = &event.status.kind;
    let state = match &*kind.state {
        "pre" => State::Scheduled,
        "in" => State::Live,
        "post" => State::Finished,
        _ => return None,
    };
    // Postponed games are "post" but not completed, with meaningless 0-0 scores.
    let has_score = state == State::Live || (state == State::Finished && kind.completed);
    let competition = event.competitions.first()?;

    let side = |wanted: &str| -> Option<Team> {
        let competitor = competition.competitors.iter().find(|c| c.side == wanted)?;
        let team = &competitor.team;
        Some(Team {
            abbreviation: team.abbreviation.as_deref().filter(|a| !a.is_empty()).unwrap_or("TBD").into(),
            name: team.name.as_deref().unwrap_or("").into(),
            score: if has_score { Some(competitor.score.as_deref()?.parse().ok()?) } else { None },
            logo: team.logo.as_deref().filter(|url| url.starts_with("https://")).map(Into::into),
            short_name: team.short_name.as_deref().unwrap_or("").into(),
            record: extra::<Vec<Record>>(competitor.records).first().map(|r| r.summary.to_string()).unwrap_or_default(),
            periods: if has_score {
                extra::<Vec<Period>>(competitor.linescores).iter().map(|period| period.value as u16).collect()
            } else {
                vec![]
            },
            leaders: leaders(&extra::<Vec<Category>>(competitor.leaders)),
        })
    };

    Some(Game {
        id: event.id.to_string(),
        start: parse_utc(&event.date)?,
        start_known: competition.time_valid != Some(false),
        state,
        status: status_text(&event.status),
        away: side("away")?,
        home: side("home")?,
    })
}

#[derive(Deserialize)]
struct TeamFeed<'a> {
    #[serde(borrow)]
    team: TeamEvents<'a>,
}

#[derive(Deserialize)]
struct TeamEvents<'a> {
    #[serde(borrow, rename = "nextEvent", default)]
    next: Vec<NextEvent<'a>>,
}

#[derive(Deserialize)]
struct NextEvent<'a> {
    #[serde(borrow)]
    id: Cow<'a, str>,
    #[serde(borrow)]
    date: Cow<'a, str>,
    #[serde(rename = "timeValid")]
    time_valid: Option<bool>,
    #[serde(borrow)]
    competitions: Vec<NextCompetition<'a>>,
}

#[derive(Deserialize)]
struct NextCompetition<'a> {
    #[serde(borrow)]
    status: NextStatus<'a>,
    #[serde(borrow)]
    competitors: Vec<NextCompetitor<'a>>,
}

#[derive(Deserialize)]
struct NextStatus<'a> {
    #[serde(borrow, rename = "type")]
    kind: NextStatusType<'a>,
}

#[derive(Deserialize)]
struct NextStatusType<'a> {
    #[serde(borrow)]
    state: Cow<'a, str>,
}

#[derive(Deserialize)]
struct NextCompetitor<'a> {
    #[serde(borrow, rename = "homeAway")]
    side: Cow<'a, str>,
    #[serde(borrow)]
    team: TeamInfo<'a>,
}

pub fn team_url(abbreviation: &str) -> String {
    format!("https://site.api.espn.com/apis/site/v2/sports/basketball/nba/teams/{}", abbreviation.to_ascii_lowercase())
}

/// A team's next game that has not started. This feed has no records.
pub fn parse_next(json: &[u8]) -> Option<Game> {
    let feed: TeamFeed = serde_json::from_slice(json).ok()?;
    let event = feed.team.next.first()?;
    let competition = event.competitions.first().filter(|c| c.status.kind.state == "pre")?;
    let side = |wanted: &str| {
        let team = &competition.competitors.iter().find(|c| c.side == wanted)?.team;
        let abbreviation = team.abbreviation.as_deref()?;
        Some(Team {
            abbreviation: abbreviation.into(),
            name: team.name.as_deref().unwrap_or("").into(),
            short_name: team.short_name.as_deref().unwrap_or("").into(),
            logo: Some(crate::teams::logo_url(abbreviation, false)),
            ..Team::default()
        })
    };
    Some(Game {
        id: event.id.to_string(), start: parse_utc(&event.date)?, start_known: event.time_valid != Some(false),
        state: State::Scheduled, status: String::new(), away: side("away")?, home: side("home")?,
    })
}

fn extra<'a, T: Deserialize<'a> + Default>(json: Option<&'a RawValue>) -> T {
    json.and_then(|json| serde_json::from_str(json.get()).ok()).unwrap_or_default()
}

fn leaders(categories: &[Category]) -> [Option<Leader>; 3] {
    // "points" during and after the game, "pointsPerGame" before it.
    ["points", "rebounds", "assists"].map(|wanted| {
        let category = categories.iter().find(|c| c.name.strip_suffix("PerGame").unwrap_or(&c.name) == wanted)?;
        let best = category.leaders.first()?;
        Some(Leader { player: best.athlete.name.to_string(), value: best.value.replace('.', ",") })
    })
}

pub fn period_name(period: i32) -> String {
    match period {
        ..=4 => format!("Q{period}"),
        5 => "OT".into(),
        period => format!("{}OT", period - 4),
    }
}

fn status_text(status: &Status) -> String {
    let period = period_name(status.period);
    match &*status.kind.name {
        "STATUS_IN_PROGRESS" => format!("{period} {}", status.clock),
        "STATUS_END_PERIOD" => format!("{period} 0:00"),
        "STATUS_HALFTIME" => "Giữa trận".into(),
        "STATUS_FINAL" if status.period > 4 => format!("Kết thúc {period}"),
        "STATUS_FINAL" => "Kết thúc".into(),
        "STATUS_POSTPONED" => "Hoãn".into(),
        "STATUS_CANCELED" => "Hủy".into(),
        _ => status.kind.short_detail.to_string(), // rare ones, in ESPN's words
    }
}

/// Parses "2026-12-22T00:00Z", with or without seconds, to seconds since 1970.
fn parse_utc(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute) = (time.next()??, time.next()??);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day)
        || !(0..24).contains(&hour) || !(0..60).contains(&minute)
    {
        return None;
    }
    Some(days::unix(year, month, day) + hour * 3_600 + minute * 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::LocalTime;
    use serde_json::{json, Value};

    const JSON: &str = include_str!("../tests/fixtures/espn-scoreboard.json");

    fn games() -> Vec<Game> {
        parse(JSON.as_bytes()).unwrap().games
    }

    fn edited(index: usize, edit: impl FnOnce(&mut Value)) -> Game {
        let mut root: Value = serde_json::from_str(JSON).unwrap();
        edit(&mut root["events"][index]);
        parse(root.to_string().as_bytes()).unwrap().games.swap_remove(index)
    }

    #[test]
    fn real_finished_game() {
        let game = &games()[0];
        assert_eq!(game.state, State::Finished);
        assert_eq!((game.away.abbreviation.as_str(), game.away.score), ("PHI", Some(96)));
        assert_eq!((game.home.abbreviation.as_str(), game.home.score), ("CHA", Some(107)));
        assert_eq!(game.status, "Kết thúc");
    }

    #[test]
    fn real_live_game() {
        let game = &games()[1];
        assert_eq!(game.state, State::Live);
        assert_eq!((game.away.name.as_str(), game.home.name.as_str()), ("Indiana Pacers", "Los Angeles Lakers"));
        assert_eq!(game.status, "Q2 8:33");
        assert!(game.has_score());
    }

    #[test]
    fn scheduled_game() {
        let game = &games()[3];
        assert!(!game.has_score() && !game.away_leads() && !game.home_leads());
        assert_eq!(game.start, 1_797_984_000); // 2026-12-23T00:00Z
        let local = LocalTime { year: 2026, month: 12, day: 23, hour: 7, minute: 0 };
        assert_eq!(game.display_status(local, LocalTime { hour: 5, ..local }), "07:00");
        assert_eq!(game.display_status(local, LocalTime { day: 22, ..local }), "23/12 07:00");
        let midnight = LocalTime { hour: 0, ..local }; // a real tip-off time, but "00:00" looks like none
        assert_eq!(game.display_status(midnight, midnight), "Nửa đêm");
        assert_eq!(game.display_status(midnight, LocalTime { day: 22, ..local }), "23/12 nửa đêm");
        assert_eq!(game.describe("07:00"), "Raptors, Wizards, sắp diễn ra, 07:00");
        assert_eq!(games()[1].describe("Q2 8:33"), "Pacers 29, Lakers 37, đang diễn ra, Q2 8:33");
        let unknown = edited(3, |g| g["competitions"][0]["timeValid"] = json!(false));
        assert_eq!(unknown.display_status(local, local), "Chưa có giờ");
    }

    #[test]
    fn dates() {
        assert_eq!(parse_utc("1970-01-01T00:00Z"), Some(0));
        assert_eq!(parse_utc("2024-02-29T12:30:15Z"), Some(1_709_209_800));
        assert_eq!(parse_utc("2027-03-01T00:00Z"), Some(1_803_859_200));
        for bad in ["", "Z", "2026-12-22", "2026-13-01T00:00Z", "2026-12-22T25:00Z", "x-y-zT0:0Z"] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn periods() {
        for (period, expected) in [(4, "Q4 1:00"), (5, "OT 1:00"), (6, "2OT 1:00")] {
            let game = edited(1, |g| {
                g["status"]["period"] = json!(period);
                g["status"]["displayClock"] = json!("1:00");
            });
            assert_eq!(game.status, expected);
        }
        let game = edited(1, |g| {
            g["status"]["type"]["name"] = json!("STATUS_HALFTIME");
            g["status"]["type"]["shortDetail"] = json!("Halftime");
        });
        assert_eq!(game.status, "Giữa trận");
        for (name, period, expected) in [
            ("STATUS_END_PERIOD", 1, "Q1 0:00"),
            ("STATUS_FINAL", 6, "Kết thúc 2OT"),
            ("STATUS_POSTPONED", 0, "Hoãn"),
        ] {
            let game = edited(1, |g| {
                g["status"]["type"]["name"] = json!(name);
                g["status"]["period"] = json!(period);
            });
            assert_eq!(game.status, expected);
        }
    }

    #[test]
    fn details() {
        let game = &games()[0];
        assert_eq!((&game.away.periods[..], &game.home.periods[..]), (&[30, 25, 16, 25][..], &[27, 34, 26, 20][..]));
        assert_eq!((game.away.nickname(), &*game.away.record), ("76ers", "19-10"));
        let points = game.home.leaders[0].as_ref().unwrap();
        assert_eq!((&*points.player, &*points.value), ("G. Allen", "22"));
        assert_eq!(game.away.leaders[2].as_ref().unwrap().player, "L. James");
        let scheduled = games().into_iter().find(|g| g.state == State::Scheduled).unwrap();
        assert!(scheduled.home.periods.is_empty() && scheduled.home.leaders[0].as_ref().unwrap().value.contains(','));

        // Whatever happens to the details, the score stays.
        let broken = edited(0, |g| {
            for team in g["competitions"][0]["competitors"].as_array_mut().unwrap() {
                for key in ["linescores", "leaders", "records"] {
                    team[key] = json!({"new": "format"});
                }
            }
        });
        assert_eq!(broken.home.score, Some(107));
        assert!(!broken.has_details() && game.has_details());
    }

    #[test]
    fn leader() {
        // Compared as numbers, not text.
        for (away, home, expected) in [("9", "10", (false, true)), ("101", "99", (true, false)), ("53", "53", (false, false))] {
            let game = edited(1, |g| {
                for team in g["competitions"][0]["competitors"].as_array_mut().unwrap() {
                    team["score"] = json!(if team["homeAway"] == "home" { home } else { away });
                }
            });
            assert_eq!((game.away_leads(), game.home_leads()), expected);
        }
    }

    #[test]
    fn logos() {
        let home = &games()[1].home;
        assert_eq!(home.logo_url(false).unwrap(), "https://a.espncdn.com/i/teamlogos/nba/500/scoreboard/lal.png");
        assert_eq!(home.logo_url(true).unwrap(), "https://a.espncdn.com/i/teamlogos/nba/500-dark/scoreboard/lal.png");
        for bad in [Value::Null, json!("file:///c:/x.png")] {
            let game = edited(0, |g| g["competitions"][0]["competitors"][0]["team"]["logo"] = bad);
            assert_eq!(game.home.logo_url(true), None);
        }
    }

    #[test]
    fn postponed_game_has_no_score() {
        assert!(!edited(0, |g| g["status"]["type"]["completed"] = json!(false)).has_score());
    }

    #[test]
    fn sides_do_not_depend_on_order() {
        let game = edited(0, |g| g["competitions"][0]["competitors"].as_array_mut().unwrap().reverse());
        assert_eq!(game.home.abbreviation, "CHA");
    }

    #[test]
    fn next_game() {
        let json = include_str!("../tests/fixtures/espn-team.json");
        let game = parse_next(json.as_bytes()).unwrap();
        assert_eq!((&*game.away.abbreviation, game.home.nickname(), game.state), ("DEN", "Lakers", State::Scheduled));
        assert_eq!(game.start, 1_798_081_200); // 2026-12-24T03:00Z
        assert_eq!(game.home.logo_url(false), games()[1].home.logo_url(false));
        assert_eq!(parse_next(json.replace("\"pre\"", "\"in\"").as_bytes()), None);
        assert_eq!(parse_next(br#"{"team":{"nextEvent":[]}}"#), None);
        assert_eq!(team_url("UTAH").rsplit('/').next(), Some("utah"));
    }

    #[test]
    fn no_game_twice() {
        let mut root: Value = serde_json::from_str(JSON).unwrap();
        let mut newer = root["events"][1].clone();
        newer["status"]["displayClock"] = json!("8:00");
        root["events"].as_array_mut().unwrap().push(newer);
        let games = parse(root.to_string().as_bytes()).unwrap().games;
        assert_eq!((games.len(), &*games[1].status), (4, "Q2 8:00"));
    }

    #[test]
    fn escaped_text() {
        let game = edited(0, |g| g["competitions"][0]["competitors"][0]["team"]["displayName"] = json!("A \"B\" é"));
        assert_eq!(game.home.name, "A \"B\" é");
    }

    #[test]
    fn days_with_games() {
        let board = parse(JSON.as_bytes()).unwrap();
        assert_eq!(board.day, Some(20261221));
        assert!(board.calendar.contains(&20261223) && !board.calendar.contains(&20261224));
        let odd = parse(br#"{"events":[],"day":null,"leagues":[{"calendar":[{"a":1},"x","2026-12-25T08:00Z"]}]}"#).unwrap();
        assert_eq!((odd.day, odd.calendar), (None, vec![20261225]));
        assert_eq!(day_url(20261225), format!("{URL}?dates=20261225"));
    }

    #[test]
    fn broken_input() {
        let mut root: Value = serde_json::from_str(JSON).unwrap();
        root["events"][0].as_object_mut().unwrap().remove("status");
        assert_eq!(parse(root.to_string().as_bytes()).unwrap().games.len(), 3);
        assert_eq!(parse(br#"{"events":[]}"#), Some(Scoreboard::default()));
        for bad in ["", "{}", "[]", "<html>", r#"{"events":[{}]}"#, r#"{"events":3}"#] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad}");
        }
    }
}
