using System.Text.Json.Nodes;
using NbaWidget.Core;

namespace NbaWidget.Tests;

public class EspnParserTests
{
    private static readonly string Json =
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", "espn-scoreboard.json"));

    private static Game ParseEdited(int index, Action<JsonNode> edit)
    {
        var root = JsonNode.Parse(Json)!;
        edit(root["events"]![index]!);
        return EspnProvider.Parse(root.ToJsonString())[index];
    }

    [Fact]
    public void Parses_real_finished_game()
    {
        var game = EspnProvider.Parse(Json)[0];
        Assert.Equal(GameState.Finished, game.State);
        Assert.Equal(("PHI", 96), (game.Away.Abbreviation, game.Away.Score));
        Assert.Equal(("CHA", 107), (game.Home.Abbreviation, game.Home.Score));
        Assert.Equal("Final", game.StatusText);
    }

    [Fact]
    public void Parses_real_live_game()
    {
        var game = EspnProvider.Parse(Json)[1];
        Assert.Equal(GameState.Live, game.State);
        Assert.Equal(("IND", "LAL"), (game.Away.Abbreviation, game.Home.Abbreviation));
        Assert.Equal("Q2 8:33", game.StatusText);
        Assert.True(game.HasScore);
    }

    [Fact]
    public void Reads_logo_for_light_and_dark_backgrounds()
    {
        var home = EspnProvider.Parse(Json)[1].Home;
        Assert.Equal("https://a.espncdn.com/i/teamlogos/nba/500/scoreboard/lal.png", home.GetLogoUrl(dark: false));
        Assert.Equal("https://a.espncdn.com/i/teamlogos/nba/500-dark/scoreboard/lal.png", home.GetLogoUrl(dark: true));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("file:///c:/x.png")]
    public void Missing_or_unsafe_logo_is_ignored(string? logo) =>
        Assert.Null(ParseEdited(0, g => g["competitions"]![0]!["competitors"]![0]!["team"]!["logo"] = logo).Home.GetLogoUrl(true));

    [Theory]
    [InlineData("9", "10", false, true)] // compared as numbers, not text
    [InlineData("101", "99", true, false)]
    [InlineData("53", "53", false, false)]
    public void Knows_who_leads(string away, string home, bool awayLeads, bool homeLeads)
    {
        var game = ParseEdited(1, g =>
        {
            foreach (var c in g["competitions"]![0]!["competitors"]!.AsArray())
                c!["score"] = (string?)c["homeAway"] == "home" ? home : away;
        });
        Assert.Equal((awayLeads, homeLeads), (game.AwayLeads, game.HomeLeads));
    }

    [Fact]
    public void Scheduled_game_has_no_score_and_shows_local_time()
    {
        var game = EspnProvider.Parse(Json)[3];
        Assert.False(game.HasScore);
        Assert.False(game.AwayLeads || game.HomeLeads);
        Assert.Equal(new DateTimeOffset(2026, 12, 23, 0, 0, 0, TimeSpan.Zero), game.StartTime);
        var vietnam = TimeZoneInfo.CreateCustomTimeZone("vn", TimeSpan.FromHours(7), "vn", "vn");
        Assert.Equal("07:00", game.DisplayStatus(vietnam, game.StartTime.AddHours(-1)));
        Assert.Equal("23/12 07:00", game.DisplayStatus(vietnam, game.StartTime.AddHours(-12)));
    }

    [Theory]
    [InlineData(4, "Q4 1:00")]
    [InlineData(5, "OT 1:00")]
    [InlineData(6, "2OT 1:00")]
    public void Formats_period(int period, string expected) =>
        Assert.Equal(expected, ParseEdited(1, g =>
        {
            g["status"]!["period"] = period;
            g["status"]!["displayClock"] = "1:00";
        }).StatusText);

    [Fact]
    public void Halftime_uses_espn_text() =>
        Assert.Equal("Halftime", ParseEdited(1, g =>
        {
            g["status"]!["type"]!["name"] = "STATUS_HALFTIME";
            g["status"]!["type"]!["shortDetail"] = "Halftime";
        }).StatusText);

    [Fact]
    public void Postponed_game_has_no_score() =>
        Assert.False(ParseEdited(0, g => g["status"]!["type"]!["completed"] = false).HasScore);

    [Fact]
    public void Home_and_away_do_not_depend_on_order() =>
        Assert.Equal("CHA", ParseEdited(0, g =>
        {
            var teams = g["competitions"]![0]!["competitors"]!.AsArray();
            var first = teams[0];
            teams.RemoveAt(0);
            teams.Add(first);
        }).Home.Abbreviation);

    [Fact]
    public void One_broken_game_does_not_hide_the_rest()
    {
        var root = JsonNode.Parse(Json)!;
        root["events"]![0]!.AsObject().Remove("status");
        Assert.Equal(3, EspnProvider.Parse(root.ToJsonString()).Count);
    }

    [Fact]
    public void Day_without_games_is_valid() => Assert.Empty(EspnProvider.Parse("""{"events":[]}"""));

    [Theory]
    [InlineData("{}")]
    [InlineData("[]")]
    [InlineData("""{"events":[{}]}""")]
    public void Unrecognised_format_throws(string json) =>
        Assert.Throws<FormatException>(() => EspnProvider.Parse(json));
}
