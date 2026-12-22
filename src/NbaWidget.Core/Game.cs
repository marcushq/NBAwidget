using System.Globalization;

namespace NbaWidget.Core;

public enum GameState { Scheduled, Live, Finished }

public sealed record Team(string Abbreviation, string Name, int? Score, string? LogoUrl = null)
{
    /// <summary>ESPN keeps a version of every logo for dark backgrounds in a parallel folder.</summary>
    public string? GetLogoUrl(bool dark) =>
        dark ? LogoUrl?.Replace("/teamlogos/nba/500/", "/teamlogos/nba/500-dark/") : LogoUrl;
}

public sealed record Game(
    string Id,
    DateTimeOffset StartTime,
    bool StartTimeKnown,
    GameState State,
    string StatusText,
    Team Away,
    Team Home)
{
    /// <summary>False before tip-off and for postponed or cancelled games.</summary>
    public bool HasScore => Away.Score is not null && Home.Score is not null;

    /// <summary>Status for display; tip-off times are converted to <paramref name="zone"/>.</summary>
    public string DisplayStatus(TimeZoneInfo zone, DateTimeOffset now)
    {
        if (State != GameState.Scheduled) return StatusText;
        if (!StartTimeKnown) return "TBD";
        var local = TimeZoneInfo.ConvertTime(StartTime, zone);
        var today = TimeZoneInfo.ConvertTime(now, zone).Date;
        return local.ToString(local.Date == today ? "HH:mm" : "dd/MM HH:mm", CultureInfo.InvariantCulture);
    }
}
