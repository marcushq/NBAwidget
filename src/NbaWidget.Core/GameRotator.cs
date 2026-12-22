namespace NbaWidget.Core;

/// <summary>Decides which game the widget shows.</summary>
public sealed class GameRotator
{
    private List<Game> _games = [];
    private string? _currentId;

    public Game? Current => _games.Find(g => g.Id == _currentId);

    /// <summary>Replaces the games, staying on the current one if it still exists.</summary>
    public void Update(IReadOnlyList<Game> games)
    {
        _games = games.OrderBy(g => g.State switch
        {
            GameState.Live => 0,
            GameState.Scheduled => 1,
            _ => 2,
        }).ThenBy(g => g.StartTime).ToList();
        if (Current is null) _currentId = _games.FirstOrDefault()?.Id;
    }

    /// <summary>Manual step through every game.</summary>
    public void Move(int step) => Step(_games, step);

    /// <summary>Timed step: only live games while any are being played.</summary>
    public void AutoAdvance()
    {
        var live = _games.FindAll(g => g.State == GameState.Live);
        Step(live.Count > 0 ? live : _games, 1);
    }

    private void Step(List<Game> games, int step)
    {
        if (games.Count == 0) return;
        var index = games.FindIndex(g => g.Id == _currentId);
        _currentId = index < 0 ? games[0].Id : games[((index + step) % games.Count + games.Count) % games.Count].Id;
    }
}
