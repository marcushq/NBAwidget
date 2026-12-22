/// All teams with ESPN's abbreviations, which differ from the NBA's for a few (GS, NO, NY, SA, UTAH, WSH).
pub const ALL: [(&str, &str); 30] = [
    ("ATL", "Atlanta Hawks"),
    ("BOS", "Boston Celtics"),
    ("BKN", "Brooklyn Nets"),
    ("CHA", "Charlotte Hornets"),
    ("CHI", "Chicago Bulls"),
    ("CLE", "Cleveland Cavaliers"),
    ("DAL", "Dallas Mavericks"),
    ("DEN", "Denver Nuggets"),
    ("DET", "Detroit Pistons"),
    ("GS", "Golden State Warriors"),
    ("HOU", "Houston Rockets"),
    ("IND", "Indiana Pacers"),
    ("LAC", "LA Clippers"),
    ("LAL", "Los Angeles Lakers"),
    ("MEM", "Memphis Grizzlies"),
    ("MIA", "Miami Heat"),
    ("MIL", "Milwaukee Bucks"),
    ("MIN", "Minnesota Timberwolves"),
    ("NO", "New Orleans Pelicans"),
    ("NY", "New York Knicks"),
    ("OKC", "Oklahoma City Thunder"),
    ("ORL", "Orlando Magic"),
    ("PHI", "Philadelphia 76ers"),
    ("PHX", "Phoenix Suns"),
    ("POR", "Portland Trail Blazers"),
    ("SAC", "Sacramento Kings"),
    ("SA", "San Antonio Spurs"),
    ("TOR", "Toronto Raptors"),
    ("UTAH", "Utah Jazz"),
    ("WSH", "Washington Wizards"),
];

const WEST: [&str; 15] =
    ["DAL", "DEN", "GS", "HOU", "LAC", "LAL", "MEM", "MIN", "NO", "OKC", "PHX", "POR", "SA", "SAC", "UTAH"];

pub fn is_west(abbreviation: &str) -> bool {
    WEST.contains(&abbreviation)
}

pub fn logo_url(abbreviation: &str, dark: bool) -> String {
    let folder = if dark { "500-dark" } else { "500" };
    format!("https://a.espncdn.com/i/teamlogos/nba/{folder}/scoreboard/{}.png", abbreviation.to_ascii_lowercase())
}
