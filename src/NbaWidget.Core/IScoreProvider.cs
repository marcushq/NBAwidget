namespace NbaWidget.Core;

public interface IScoreProvider
{
    Task<IReadOnlyList<Game>> GetGamesAsync(CancellationToken cancellationToken);
}
