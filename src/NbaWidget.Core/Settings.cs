using System.Text.Json;
using System.Text.Json.Serialization;

namespace NbaWidget.Core;

public enum WidgetSide { Right, Left }

public sealed record Settings
{
    public IReadOnlyList<string> FavoriteTeams { get; init; } = [];
    public WidgetSide Side { get; init; } = WidgetSide.Right;
    public bool WidgetVisible { get; init; } = true;
}

public sealed class SettingsStore(string path)
{
    private static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        Converters = { new JsonStringEnumConverter() },
    };

    /// <summary>A missing or damaged file gives the defaults: settings must never stop the widget from starting.</summary>
    public Settings Load()
    {
        try
        {
            var settings = JsonSerializer.Deserialize<Settings>(File.ReadAllText(path), Options) ?? new Settings();
            return settings.FavoriteTeams is null ? settings with { FavoriteTeams = [] } : settings;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            return new Settings();
        }
    }

    public void Save(Settings settings)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        // Write aside and swap, so a crash cannot leave half a file.
        var temporary = path + ".tmp";
        File.WriteAllText(temporary, JsonSerializer.Serialize(settings, Options));
        File.Move(temporary, path, overwrite: true);
    }
}
