using System.Windows.Media;
using Microsoft.Win32;

namespace NbaWidget.App;

/// <summary>Colors of the games list, which follows Windows' own light or dark setting.</summary>
public sealed record Theme(bool IsDark, Brush Background, Brush Foreground, Brush Hover, Brush Border)
{
    public static Theme FromSystem()
    {
        var light = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme", 0) is 1;
        var background = light ? Color.FromRgb(0xF3, 0xF3, 0xF3) : Color.FromRgb(0x20, 0x20, 0x20);
        var text = light ? Colors.Black : Colors.White;
        return new Theme(!light, Frozen(background), Frozen(text),
            Frozen(Mix(background, text, 0.1)), Frozen(Mix(background, text, 0.2)));
    }

    private static Color Mix(Color a, Color b, double amount)
    {
        byte Channel(byte x, byte y) => (byte)Math.Round(x + (y - x) * amount);
        return Color.FromRgb(Channel(a.R, b.R), Channel(a.G, b.G), Channel(a.B, b.B));
    }

    private static SolidColorBrush Frozen(Color color)
    {
        var brush = new SolidColorBrush(color);
        brush.Freeze();
        return brush;
    }
}
