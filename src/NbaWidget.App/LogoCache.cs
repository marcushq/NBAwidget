using System.IO;
using System.Net.Http;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using NbaWidget.Core;

namespace NbaWidget.App;

/// <summary>Team logos, downloaded once and then kept on disk. Use from the UI thread only.</summary>
public sealed class LogoCache(HttpClient http, string folder)
{
    private const int DecodedHeight = 96; // sharp at 24 px even with 400% scaling, far smaller than the 500 px original
    private static readonly TimeSpan RetryAfter = TimeSpan.FromMinutes(5);
    private readonly Dictionary<string, ImageSource> _images = [];
    private readonly Dictionary<string, long> _attempts = [];

    /// <summary>Raised on the UI thread when another logo is ready.</summary>
    public event Action? Loaded;

    /// <summary>The logo if it is ready; otherwise null, and loading starts in the background.</summary>
    public ImageSource? Get(Team team, bool dark)
    {
        if (team.GetLogoUrl(dark) is not { } url) return null;
        if (_images.TryGetValue(url, out var image)) return image;
        var now = Environment.TickCount64;
        if (!_attempts.TryGetValue(url, out var last) || now - last > RetryAfter.TotalMilliseconds)
        {
            _attempts[url] = now;
            _ = LoadAsync(url);
        }
        return null;
    }

    private async Task LoadAsync(string url)
    {
        try
        {
            _images[url] = await Task.Run(() => ReadOrDownloadAsync(url));
            Loaded?.Invoke();
        }
        catch (Exception)
        {
            // Logos are decoration: without one the widget still shows the team's name. Get() retries later.
        }
    }

    private async Task<ImageSource> ReadOrDownloadAsync(string url)
    {
        // ".../nba/500-dark/scoreboard/lal.png" -> "nba-500-dark-scoreboard-lal.png"
        var name = string.Join('-', new Uri(url).Segments.TakeLast(4).Select(s => s.Trim('/')));
        var file = Path.Combine(folder, string.Join('_', name.Split(Path.GetInvalidFileNameChars())));
        try { return Decode(await File.ReadAllBytesAsync(file)); }
        catch (Exception) { /* missing or damaged: download it again */ }

        var bytes = await http.GetByteArrayAsync(url);
        var image = Decode(bytes);
        try
        {
            Directory.CreateDirectory(folder);
            await File.WriteAllBytesAsync(file, bytes);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { /* works without a disk copy */ }
        return image;
    }

    private static BitmapImage Decode(byte[] bytes)
    {
        var image = new BitmapImage();
        image.BeginInit();
        image.CacheOption = BitmapCacheOption.OnLoad;
        image.DecodePixelHeight = DecodedHeight;
        image.StreamSource = new MemoryStream(bytes);
        image.EndInit();
        image.Freeze();
        return image;
    }
}
