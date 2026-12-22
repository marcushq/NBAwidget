using System.Globalization;
using System.Net;
using System.Text.Json;

namespace NbaWidget.Core;

/// <summary>Reads ESPN's public but undocumented scoreboard feed.</summary>
public sealed class EspnProvider(HttpClient http) : IScoreProvider
{
    // No "dates" parameter: ESPN picks the current NBA day, which is not the user's local date.
    private const string Url = "https://site.api.espn.com/apis/site/v2/sports/basketball/nba/scoreboard";

    public static HttpClient CreateHttpClient()
    {
        var client = new HttpClient(new SocketsHttpHandler
        {
            AutomaticDecompression = DecompressionMethods.All,
            PooledConnectionLifetime = TimeSpan.FromMinutes(5),
        })
        { Timeout = TimeSpan.FromSeconds(10) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("NbaWidget/0.1");
        return client;
    }

    public async Task<IReadOnlyList<Game>> GetGamesAsync(CancellationToken cancellationToken)
    {
        using var response = await http.GetAsync(Url, HttpCompletionOption.ResponseHeadersRead, cancellationToken).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        // Parsed from the stream: a 200 KB string every 10 seconds would bloat the heap.
        await using var stream = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        using var document = await JsonDocument.ParseAsync(stream, default, cancellationToken).ConfigureAwait(false);
        return Parse(document);
    }

    public static IReadOnlyList<Game> Parse(string json)
    {
        using var document = JsonDocument.Parse(json);
        return Parse(document);
    }

    private static List<Game> Parse(JsonDocument document)
    {
        if (document.RootElement.ValueKind != JsonValueKind.Object ||
            !document.RootElement.TryGetProperty("events", out var events) ||
            events.ValueKind != JsonValueKind.Array)
            throw new FormatException("ESPN response has no 'events' array.");

        var games = new List<Game>();
        Exception? firstError = null;
        foreach (var item in events.EnumerateArray())
        {
            // One odd game should not hide the others.
            try { games.Add(ParseGame(item)); }
            catch (Exception e) when (e is KeyNotFoundException or InvalidOperationException or FormatException or IndexOutOfRangeException)
            {
                firstError ??= e;
            }
        }
        if (games.Count == 0 && firstError is not null)
            throw new FormatException("ESPN response format was not recognised.", firstError);
        return games;
    }

    private static Game ParseGame(JsonElement item)
    {
        var status = item.GetProperty("status");
        var type = status.GetProperty("type");
        var state = type.GetProperty("state").GetString() switch
        {
            "pre" => GameState.Scheduled,
            "in" => GameState.Live,
            "post" => GameState.Finished,
            var other => throw new FormatException($"Unknown game state '{other}'."),
        };
        var competition = item.GetProperty("competitions")[0];
        var competitors = competition.GetProperty("competitors").EnumerateArray().ToList();
        // Postponed games are "post" but not completed, with meaningless 0-0 scores.
        var hasScore = state == GameState.Live ||
                       (state == GameState.Finished && type.GetProperty("completed").GetBoolean());

        Team Side(string side)
        {
            var competitor = competitors.Find(c => c.GetProperty("homeAway").GetString() == side);
            if (competitor.ValueKind == JsonValueKind.Undefined)
                throw new FormatException($"Game has no {side} team.");
            var team = competitor.GetProperty("team");
            var abbreviation = Text(team, "abbreviation");
            var logo = Text(team, "logo");
            return new Team(
                abbreviation.Length > 0 ? abbreviation : "TBD",
                Text(team, "displayName"),
                hasScore ? int.Parse(competitor.GetProperty("score").GetString()!, CultureInfo.InvariantCulture) : null,
                logo.StartsWith("https://", StringComparison.Ordinal) ? logo : null);
        }

        return new Game(
            item.GetProperty("id").GetString()!,
            DateTimeOffset.Parse(item.GetProperty("date").GetString()!, CultureInfo.InvariantCulture, DateTimeStyles.AssumeUniversal),
            !competition.TryGetProperty("timeValid", out var valid) || valid.ValueKind != JsonValueKind.False,
            state,
            StatusText(status, type),
            Side("away"),
            Side("home"));
    }

    private static string StatusText(JsonElement status, JsonElement type)
    {
        // Halftime, end of quarter, final, postponed: ESPN's own short text is already right.
        if (Text(type, "name") != "STATUS_IN_PROGRESS") return Text(type, "shortDetail");
        var period = status.GetProperty("period").GetInt32();
        var label = period switch { <= 4 => $"Q{period}", 5 => "OT", _ => $"{period - 4}OT" };
        return $"{label} {Text(status, "displayClock")}";
    }

    private static string Text(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String ? value.GetString()! : "";
}
