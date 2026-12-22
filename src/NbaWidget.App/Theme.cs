using System.Windows.Media;
using Microsoft.Win32;

namespace NbaWidget.App;

/// <summary>Colors that match the taskbar.</summary>
public sealed record Theme(bool IsDark, Brush Bar, Brush Background, Brush Foreground, Brush Hover, Brush Border)
{
    /// <summary>Windows' default taskbar colors, for when the real ones cannot be read from the screen.</summary>
    public static Theme FromSystem()
    {
        var light = Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme", 0) is 1;
        var color = light ? Color.FromRgb(0xEE, 0xF2, 0xF8) : Color.FromRgb(0x1F, 0x1F, 0x1F);
        return FromColors(color, color);
    }

    /// <param name="left">Taskbar color just left of the widget.</param>
    /// <param name="right">Taskbar color just right of it; differs when the wallpaper shines through.</param>
    public static Theme FromColors(Color left, Color right)
    {
        var middle = Mix(left, right, 0.5);
        var dark = 0.299 * middle.R + 0.587 * middle.G + 0.114 * middle.B < 140;
        var text = dark ? Colors.White : Colors.Black;
        return new Theme(dark,
            Frozen(new LinearGradientBrush(left, right, 0)),
            Frozen(new SolidColorBrush(middle)),
            Frozen(new SolidColorBrush(text)),
            Frozen(new SolidColorBrush(Mix(middle, text, 0.1))),
            Frozen(new SolidColorBrush(Mix(middle, text, 0.2))));
    }

    private static Color Mix(Color a, Color b, double amount)
    {
        byte Channel(byte x, byte y) => (byte)Math.Round(x + (y - x) * amount);
        return Color.FromRgb(Channel(a.R, b.R), Channel(a.G, b.G), Channel(a.B, b.B));
    }

    private static Brush Frozen(Brush brush)
    {
        brush.Freeze();
        return brush;
    }
}
