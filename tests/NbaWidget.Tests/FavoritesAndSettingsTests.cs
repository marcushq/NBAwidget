using NbaWidget.Core;

namespace NbaWidget.Tests;

public class FavoritesAndSettingsTests
{
    private static readonly DateTimeOffset Start = new(2026, 12, 22, 0, 0, 0, TimeSpan.Zero);

    private static Game G(string away, string home, GameState state, int minutes = 0) =>
        new(away + home, Start.AddMinutes(minutes), true, state, "", new Team(away, "", null), new Team(home, "", null));

    private static GameRotator Rotator(params string[] favorites)
    {
        var rotator = new GameRotator();
        rotator.SetFavorites(favorites);
        rotator.Update([
            G("PHI", "CHA", GameState.Finished), G("NY", "CLE", GameState.Finished, 1),
            G("IND", "LAL", GameState.Live), G("DEN", "LAC", GameState.Live, 1), G("BOS", "MIA", GameState.Scheduled, 90)]);
        return rotator;
    }

    [Fact]
    public void Favorites_come_first_within_their_group() =>
        Assert.Equal(["DENLAC", "INDLAL", "BOSMIA", "NYCLE", "PHICHA"], Rotator("LAC", "NY").Games.Select(g => g.Id));

    [Fact]
    public void Changing_favorites_reorders_at_once()
    {
        var rotator = Rotator();
        Assert.Equal("INDLAL", rotator.Games[0].Id);
        rotator.SetFavorites(["DEN"]);
        Assert.Equal("DENLAC", rotator.Games[0].Id);
    }

    [Fact]
    public void Rotation_stays_on_live_favorite()
    {
        var rotator = Rotator("DEN");
        rotator.Move(1);
        rotator.AutoAdvance();
        Assert.Equal("DENLAC", rotator.Current!.Id);
        rotator.AutoAdvance();
        Assert.Equal("DENLAC", rotator.Current!.Id);
    }

    [Fact]
    public void Pin_holds_until_removed()
    {
        var rotator = Rotator("DEN");
        rotator.TogglePin("PHICHA");
        rotator.AutoAdvance();
        Assert.Equal("PHICHA", rotator.Current!.Id);
        rotator.Move(-1);
        Assert.NotEqual("PHICHA", rotator.Current!.Id);
        rotator.AutoAdvance();
        Assert.Equal("PHICHA", rotator.Current!.Id);
        rotator.TogglePin("PHICHA");
        Assert.Null(rotator.PinnedId);
        rotator.AutoAdvance();
        Assert.Equal("DENLAC", rotator.Current!.Id);
    }

    [Fact]
    public void Pin_is_dropped_when_the_game_leaves_the_list()
    {
        var rotator = Rotator();
        rotator.TogglePin("PHICHA");
        rotator.Update([G("BOS", "MIA", GameState.Live)]);
        Assert.Null(rotator.PinnedId);
        Assert.Equal("BOSMIA", rotator.Current!.Id);
        rotator.TogglePin("unknown");
        Assert.Null(rotator.PinnedId);
    }

    [Fact]
    public void Settings_round_trip_and_survive_bad_files()
    {
        var folder = Directory.CreateTempSubdirectory();
        try
        {
            var path = Path.Combine(folder.FullName, "new", "settings.json");
            var store = new SettingsStore(path);
            Assert.True(store.Load().WidgetVisible);

            store.Save(new Settings { FavoriteTeams = ["LAL", "GS"], Side = WidgetSide.Left, WidgetVisible = false });
            store.Save(store.Load());
            var loaded = store.Load();
            Assert.Equal(["LAL", "GS"], loaded.FavoriteTeams);
            Assert.Equal(WidgetSide.Left, loaded.Side);
            Assert.False(loaded.WidgetVisible);

            foreach (var bad in new[] { "", "{", "null", """{"FavoriteTeams":null}""", """{"Side":"Up"}""" })
            {
                File.WriteAllText(path, bad);
                Assert.Empty(store.Load().FavoriteTeams);
            }
        }
        finally { folder.Delete(recursive: true); }
    }
}
