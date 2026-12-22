namespace NbaWidget.Core;

/// <summary>Orders the games and decides which one the widget shows.</summary>
public sealed class GameRotator
{
    private List<Game> _games = [];
    private HashSet<string> _favorites = [];
    private string? _currentId;

    /// <summary>Live, then scheduled, then finished; favorite teams first within each group.</summary>
    public IReadOnlyList<Game> Games => _games;

    public Game? Current => _games.Find(g => g.Id == _currentId);

    public string? PinnedId { get; private set; }

    public bool IsFavorite(Team team) => _favorites.Contains(team.Abbreviation);

    /// <summary>Replaces the games, staying on the current one if it still exists.</summary>
    public void Update(IReadOnlyList<Game> games)
    {
        _games = Sort(games);
        if (!_games.Exists(g => g.Id == PinnedId)) PinnedId = null;
        if (Current is null) _currentId = _games.FirstOrDefault()?.Id;
    }

    public void SetFavorites(IEnumerable<string> abbreviations)
    {
        _favorites = [.. abbreviations];
        _games = Sort(_games);
    }

    /// <summary>Pins a game so rotation stays on it, or unpins it if it is already pinned.</summary>
    public void TogglePin(string id)
    {
        if (PinnedId == id)
        {
            PinnedId = null;
        }
        else if (_games.Exists(g => g.Id == id))
        {
            PinnedId = _currentId = id;
        }
    }

    /// <summary>Manual step through every game. With a pin, the next timed step goes back to it.</summary>
    public void Move(int step) => Step(_games, step);

    /// <summary>Timed step: the pinned game, else live favorites, else live games, else everything.</summary>
    public void AutoAdvance()
    {
        if (PinnedId is not null)
        {
            _currentId = PinnedId;
            return;
        }
        var live = _games.FindAll(g => g.State == GameState.Live);
        var liveFavorites = live.FindAll(HasFavorite);
        Step(liveFavorites.Count > 0 ? liveFavorites : live.Count > 0 ? live : _games, 1);
    }

    private bool HasFavorite(Game game) => IsFavorite(game.Away) || IsFavorite(game.Home);

    private List<Game> Sort(IEnumerable<Game> games) => games
        .OrderBy(g => g.State switch { GameState.Live => 0, GameState.Scheduled => 1, _ => 2 })
        .ThenBy(g => HasFavorite(g) ? 0 : 1)
        .ThenBy(g => g.StartTime)
        .ToList();

    private void Step(List<Game> games, int step)
    {
        if (games.Count == 0) return;
        var index = games.FindIndex(g => g.Id == _currentId);
        _currentId = index < 0 ? games[0].Id : games[((index + step) % games.Count + games.Count) % games.Count].Id;
    }
}
