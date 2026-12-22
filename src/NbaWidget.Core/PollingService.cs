namespace NbaWidget.Core;

/// <param name="Games">Latest known games; null until the first successful request.</param>
/// <param name="Error">Set when the latest request failed, meaning Games may be out of date.</param>
public sealed record ScoreSnapshot(IReadOnlyList<Game>? Games, DateTimeOffset? UpdatedAt, string? Error);

public sealed class PollingService(IScoreProvider provider, TimeProvider? timeProvider = null)
{
    private readonly TimeProvider _time = timeProvider ?? TimeProvider.System;
    private readonly SemaphoreSlim _refresh = new(0, 1);
    private ScoreSnapshot _last = new(null, null, null);

    /// <summary>Raised on a background thread after every request.</summary>
    public event Action<ScoreSnapshot>? Updated;

    public void RequestRefresh()
    {
        try { _refresh.Release(); }
        catch (SemaphoreFullException) { /* a refresh is already pending */ }
    }

    public async Task RunAsync(CancellationToken cancellationToken)
    {
        var failures = 0;
        while (!cancellationToken.IsCancellationRequested)
        {
            TimeSpan delay;
            try
            {
                var games = await provider.GetGamesAsync(cancellationToken).ConfigureAwait(false);
                failures = 0;
                var now = _time.GetUtcNow();
                _last = new ScoreSnapshot(games, now, null);
                delay = PollingSchedule.AfterSuccess(games, now);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { return; }
            catch (Exception e)
            {
                // Keep polling whatever went wrong: network, HTTP status or a changed format.
                _last = _last with { Error = e.Message };
                delay = PollingSchedule.AfterFailure(++failures);
            }

            Updated?.Invoke(_last);
            try { await _refresh.WaitAsync(delay, cancellationToken).ConfigureAwait(false); }
            catch (OperationCanceledException) { return; }
        }
    }
}
