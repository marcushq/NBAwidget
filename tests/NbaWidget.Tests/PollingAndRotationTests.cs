using NbaWidget.Core;

namespace NbaWidget.Tests;

public class PollingAndRotationTests
{
    private static readonly DateTimeOffset Now = new(2026, 12, 22, 0, 0, 0, TimeSpan.Zero);

    private static Game G(string id, GameState state, double startsInMinutes = 0) =>
        new(id, Now.AddMinutes(startsInMinutes), true, state, "", new Team("A", "", null), new Team("B", "", null));

    [Theory]
    [InlineData(-5, 60)]    // late tip-off
    [InlineData(10, 60)]
    [InlineData(20, 300)]   // wake when the 15-minute window opens
    [InlineData(600, 900)]
    public void Scheduled_game_delay(double startsIn, double seconds) =>
        Assert.Equal(seconds, PollingSchedule.AfterSuccess([G("1", GameState.Scheduled, startsIn)], Now).TotalSeconds);

    [Fact]
    public void Live_and_idle_delay()
    {
        Assert.Equal(PollingSchedule.Live, PollingSchedule.AfterSuccess([G("1", GameState.Finished), G("2", GameState.Live)], Now));
        Assert.Equal(PollingSchedule.Idle, PollingSchedule.AfterSuccess([G("1", GameState.Finished)], Now));
        Assert.Equal(PollingSchedule.Idle, PollingSchedule.AfterSuccess([], Now));
    }

    [Theory]
    [InlineData(1, 10)]
    [InlineData(2, 20)]
    [InlineData(3, 40)]
    [InlineData(5, 160)]
    [InlineData(500, 300)]
    public void Failure_backoff(int failures, double seconds) =>
        Assert.Equal(seconds, PollingSchedule.AfterFailure(failures).TotalSeconds);

    [Fact]
    public void Rotation_stays_on_live_games_but_manual_reaches_all()
    {
        var rotator = new GameRotator();
        rotator.Update([G("done", GameState.Finished), G("a", GameState.Live), G("b", GameState.Live, 1)]);
        Assert.Equal("a", rotator.Current!.Id);
        rotator.AutoAdvance();
        Assert.Equal("b", rotator.Current!.Id);
        rotator.AutoAdvance();
        Assert.Equal("a", rotator.Current!.Id);
        rotator.Move(-1);
        Assert.Equal("done", rotator.Current!.Id);
        rotator.AutoAdvance();
        Assert.Equal("a", rotator.Current!.Id);
    }

    [Fact]
    public void Rotation_keeps_current_and_survives_empty_list()
    {
        var rotator = new GameRotator();
        rotator.Move(1);
        Assert.Null(rotator.Current);
        rotator.Update([G("a", GameState.Live), G("b", GameState.Live, 1)]);
        rotator.Move(1);
        rotator.Update([G("b", GameState.Finished), G("a", GameState.Live)]);
        Assert.Equal("b", rotator.Current!.Id);
        rotator.Update([]);
        Assert.Null(rotator.Current);
    }

    private sealed class FlakyProvider : IScoreProvider
    {
        private int _calls;
        public Task<IReadOnlyList<Game>> GetGamesAsync(CancellationToken cancellationToken) =>
            ++_calls == 2
                ? throw new HttpRequestException("offline")
                : Task.FromResult<IReadOnlyList<Game>>([G("1", GameState.Live)]);
    }

    [Fact]
    public async Task Failure_keeps_last_games_and_polling_recovers()
    {
        var snapshots = new List<ScoreSnapshot>();
        using var stop = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        var service = new PollingService(new FlakyProvider());
        service.Updated += s =>
        {
            snapshots.Add(s);
            if (snapshots.Count == 3) stop.Cancel(); else service.RequestRefresh();
        };
        await service.RunAsync(stop.Token);
        Assert.Equal([null, "offline", null], snapshots.Select(s => s.Error));
        Assert.Single(snapshots[1].Games!);
    }
}
