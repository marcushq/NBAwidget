namespace NbaWidget.Core;

public static class PollingSchedule
{
    /// <summary>ESPN caches the feed for 10 seconds, so polling faster gains nothing.</summary>
    public static readonly TimeSpan Live = TimeSpan.FromSeconds(10);
    public static readonly TimeSpan NearTipOff = TimeSpan.FromSeconds(60);
    public static readonly TimeSpan Idle = TimeSpan.FromMinutes(15);
    public static readonly TimeSpan MaxBackoff = TimeSpan.FromMinutes(5);
    private static readonly TimeSpan TipOffWindow = TimeSpan.FromMinutes(15);

    public static TimeSpan AfterSuccess(IReadOnlyList<Game> games, DateTimeOffset now)
    {
        if (games.Any(g => g.State == GameState.Live)) return Live;
        var scheduled = games.Where(g => g.State == GameState.Scheduled).ToList();
        if (scheduled.Count == 0) return Idle;
        var untilWindow = scheduled.Min(g => g.StartTime) - now - TipOffWindow;
        return untilWindow < NearTipOff ? NearTipOff : untilWindow > Idle ? Idle : untilWindow;
    }

    public static TimeSpan AfterFailure(int consecutiveFailures)
    {
        var seconds = Live.TotalSeconds * Math.Pow(2, Math.Clamp(consecutiveFailures - 1, 0, 10));
        return TimeSpan.FromSeconds(Math.Min(seconds, MaxBackoff.TotalSeconds));
    }
}
