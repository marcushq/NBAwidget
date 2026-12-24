use crate::game::Team;
use serde::Deserialize;
use std::borrow::Cow;

pub const URL: &str = "https://site.api.espn.com/apis/v2/sports/basketball/nba/standings";

#[derive(Debug, PartialEq)]
pub struct Row {
    pub team: Team,
    pub record: String,
    pub games_behind: String,
    pub streak: String,
}

/// Both conferences, best team first.
#[derive(Debug, PartialEq)]
pub struct Standings {
    pub east: Vec<Row>,
    pub west: Vec<Row>,
}

#[derive(Deserialize)]
struct Feed<'a> {
    #[serde(borrow)]
    children: Vec<Conference<'a>>,
}

#[derive(Deserialize)]
struct Conference<'a> {
    #[serde(borrow)]
    abbreviation: Cow<'a, str>,
    #[serde(borrow)]
    standings: Entries<'a>,
}

#[derive(Deserialize)]
struct Entries<'a> {
    #[serde(borrow)]
    entries: Vec<Entry<'a>>,
}

#[derive(Deserialize)]
struct Entry<'a> {
    #[serde(borrow)]
    team: TeamInfo<'a>,
    #[serde(borrow)]
    stats: Vec<Stat<'a>>,
}

#[derive(Deserialize)]
struct TeamInfo<'a> {
    #[serde(borrow)]
    abbreviation: Cow<'a, str>,
    #[serde(borrow, rename = "displayName")]
    name: Cow<'a, str>,
    #[serde(borrow, rename = "shortDisplayName", default)]
    short_name: Cow<'a, str>,
    #[serde(borrow, default)]
    logos: Vec<Logo<'a>>,
}

#[derive(Deserialize)]
struct Logo<'a> {
    #[serde(borrow)]
    href: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Stat<'a> {
    #[serde(borrow, rename = "type", default)]
    kind: Cow<'a, str>,
    #[serde(borrow, rename = "displayValue", default)]
    value: Cow<'a, str>,
}

/// None when the response is not in the expected format.
pub fn parse(json: &[u8]) -> Option<Standings> {
    let feed: Feed = serde_json::from_slice(json).ok()?;
    let conference = |name: &str| {
        let entries = &feed.children.iter().find(|c| c.abbreviation == name)?.standings.entries;
        let mut rows: Vec<(u32, Row)> = entries.iter().map(row).collect();
        rows.sort_by_key(|(seed, _)| *seed);
        Some(rows.into_iter().map(|(_, row)| row).collect())
    };
    Some(Standings { east: conference("East")?, west: conference("West")? })
}

fn row(entry: &Entry) -> (u32, Row) {
    let stat = |kind: &str| entry.stats.iter().find(|s| s.kind == kind).map_or("", |s| &*s.value);
    // The scoreboard's version of the logo, so both views share one download.
    let logo = entry.team.logos.iter().map(|l| &*l.href)
        .find(|url| url.starts_with("https://") && url.contains("/teamlogos/nba/500/"))
        .map(|url| if url.contains("/scoreboard/") { url.into() } else { url.replace("/nba/500/", "/nba/500/scoreboard/") });
    let row = Row {
        team: Team {
            abbreviation: entry.team.abbreviation.to_string(),
            name: entry.team.name.to_string(),
            short_name: entry.team.short_name.to_string(),
            logo,
            ..Team::default()
        },
        record: format!("{}-{}", stat("wins"), stat("losses")),
        games_behind: stat("gamesbehind").replace('.', ","),
        streak: stat("streak").replace('W', "T").replace('L', "B"), // thắng, bại
    };
    (stat("playoffseed").parse().unwrap_or(u32::MAX), row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_standings() {
        let standings = parse(include_bytes!("../tests/fixtures/espn-standings.json")).unwrap();
        assert_eq!((standings.east.len(), standings.west.len()), (15, 15));
        let top: Vec<_> = standings.west[..3].iter().map(|r| r.team.abbreviation.as_str()).collect();
        assert_eq!(top, ["SA", "LAL", "HOU"]);
        let lakers = &standings.west[1];
        assert_eq!((&*lakers.record, &*lakers.games_behind, &*lakers.streak), ("23-6", "1", "T5"));
        assert_eq!(lakers.team.logo.as_deref(), Some("https://a.espncdn.com/i/teamlogos/nba/500/scoreboard/lal.png"));
        assert!(standings.west.iter().all(|r| crate::teams::is_west(&r.team.abbreviation)));
        assert!(!standings.east.iter().any(|r| crate::teams::is_west(&r.team.abbreviation)));
        for row in standings.east.iter().chain(&standings.west) {
            for dark in [false, true] {
                assert_eq!(row.team.logo_url(dark).unwrap(), crate::teams::logo_url(&row.team.abbreviation, dark));
            }
        }
        assert_eq!(standings.east[14].team.abbreviation, "MIL");
    }

    #[test]
    fn broken_input() {
        for bad in ["", "{}", r#"{"children":[]}"#, r#"{"children":3}"#] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad}");
        }
    }
}
