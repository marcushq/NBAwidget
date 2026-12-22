namespace NbaWidget.Core;

public sealed record TeamInfo(string Abbreviation, string Name);

public static class NbaTeams
{
    /// <summary>All teams with ESPN's abbreviations, which differ from the NBA's for a few (GS, NO, NY, SA, UTAH, WSH).</summary>
    public static readonly IReadOnlyList<TeamInfo> All =
    [
        new("ATL", "Atlanta Hawks"),
        new("BOS", "Boston Celtics"),
        new("BKN", "Brooklyn Nets"),
        new("CHA", "Charlotte Hornets"),
        new("CHI", "Chicago Bulls"),
        new("CLE", "Cleveland Cavaliers"),
        new("DAL", "Dallas Mavericks"),
        new("DEN", "Denver Nuggets"),
        new("DET", "Detroit Pistons"),
        new("GS", "Golden State Warriors"),
        new("HOU", "Houston Rockets"),
        new("IND", "Indiana Pacers"),
        new("LAC", "LA Clippers"),
        new("LAL", "Los Angeles Lakers"),
        new("MEM", "Memphis Grizzlies"),
        new("MIA", "Miami Heat"),
        new("MIL", "Milwaukee Bucks"),
        new("MIN", "Minnesota Timberwolves"),
        new("NO", "New Orleans Pelicans"),
        new("NY", "New York Knicks"),
        new("OKC", "Oklahoma City Thunder"),
        new("ORL", "Orlando Magic"),
        new("PHI", "Philadelphia 76ers"),
        new("PHX", "Phoenix Suns"),
        new("POR", "Portland Trail Blazers"),
        new("SAC", "Sacramento Kings"),
        new("SA", "San Antonio Spurs"),
        new("TOR", "Toronto Raptors"),
        new("UTAH", "Utah Jazz"),
        new("WSH", "Washington Wizards"),
    ];
}
