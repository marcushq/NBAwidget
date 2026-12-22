using System.Windows.Media;
using Microsoft.Win32;

namespace NbaWidget.App;

/// <summary>Colors that match the taskbar, which has its own light or dark setting.</summary>
public sealed record Theme(bool IsDark, Brush Background, Brush Foreground, Brush Hover, Brush Border)
{
    private static readonly Theme Light = new(false, Rgb(0xEE, 0xF2, 0xF8), Brushes.Black, Rgb(0xDD, 0xE4, 0xEE), Rgb(0xC4, 0xCB, 0xD6));
    private static readonly Theme Dark = new(true, Rgb(0x1F, 0x1F, 0x1F), Brushes.White, Rgb(0x35, 0x35, 0x35), Rgb(0x48, 0x48, 0x48));

    public static Theme Current =>
        Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme", 0) is 1 ? Light : Dark;

    private static SolidColorBrush Rgb(byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromRgb(r, g, b));
        brush.Freeze();
        return brush;
    }
}
