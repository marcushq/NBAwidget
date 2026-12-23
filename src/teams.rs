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

/// ESPN's main and second color of each team, in the order of `ALL`.
const COLORS: [[u32; 2]; 30] = [
    [0xC8102E, 0xFDB927], // ATL
    [0x008348, 0xFFFFFF], // BOS
    [0x000000, 0xFFFFFF], // BKN
    [0x008CA8, 0x1D1060], // CHA
    [0xCE1141, 0x000000], // CHI
    [0x860038, 0xBC945C], // CLE
    [0x0064B1, 0xBBC4CA], // DAL
    [0x0E2240, 0xFEC524], // DEN
    [0x1D428A, 0xC8102E], // DET
    [0xFDB927, 0x1D428A], // GS
    [0xCE0E2D, 0x000000], // HOU
    [0x0C2340, 0xFFD520], // IND
    [0x12173F, 0xC8102E], // LAC
    [0x552583, 0xFDB927], // LAL
    [0x5D76A9, 0x12173F], // MEM
    [0x98002E, 0x000000], // MIA
    [0x00471B, 0xEEE1C6], // MIL
    [0x266092, 0x79BC43], // MIN
    [0x0A2240, 0xB4975A], // NO
    [0x1D428A, 0xF58426], // NY
    [0x007AC1, 0xEF3B24], // OKC
    [0x0150B5, 0x9CA0A3], // ORL
    [0x1D428A, 0xE01234], // PHI
    [0x29127A, 0xE56020], // PHX
    [0xE03A3E, 0x000000], // POR
    [0x5A2D81, 0x6A7A82], // SAC
    [0x000000, 0xC4CED4], // SA
    [0xD91244, 0x000000], // TOR
    [0x4E008E, 0x79A3DC], // UTAH
    [0xE31837, 0x002B5C], // WSH
];

pub fn colors(abbreviation: &str) -> Option<&'static [u32; 2]> {
    ALL.iter().position(|(team, _)| *team == abbreviation).map(|index| &COLORS[index])
}

const WEST: [&str; 15] =
    ["DAL", "DEN", "GS", "HOU", "LAC", "LAL", "MEM", "MIN", "NO", "OKC", "PHX", "POR", "SA", "SAC", "UTAH"];

pub fn is_west(abbreviation: &str) -> bool {
    WEST.contains(&abbreviation)
}

pub fn logo_url(abbreviation: &str, dark: bool) -> String {
    let folder = if dark { "500-dark" } else { "500" };
    format!("https://a.espncdn.com/i/teamlogos/nba/{folder}/scoreboard/{}.png", abbreviation.to_ascii_lowercase())
}
