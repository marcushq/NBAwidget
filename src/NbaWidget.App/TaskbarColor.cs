using System.ComponentModel;
using System.Drawing;

namespace NbaWidget.App;

/// <summary>
/// Tells whether the taskbar looks dark, to pick a readable text color. Read from the screen because
/// a transparent taskbar shows the wallpaper, whatever the light or dark setting says.
/// </summary>
internal static class TaskbarColor
{
    /// <summary>Samples the column next to the widget; null if the screen cannot be read, e.g. while locked.</summary>
    public static bool? IsDark(Native.RECT widget, Native.RECT bar)
    {
        try
        {
            var x = widget.Right + 1 < bar.Right ? widget.Right + 1 : widget.Left - 2;
            return Brightness(x, bar) < 140;
        }
        catch (Exception e) when (e is Win32Exception or ArgumentException or System.Runtime.InteropServices.ExternalException)
        {
            return null;
        }
    }

    private static double Brightness(int x, Native.RECT bar)
    {
        var height = bar.Bottom - bar.Top;
        using var column = new Bitmap(1, height);
        using (var g = Graphics.FromImage(column)) g.CopyFromScreen(x, bar.Top, 0, 0, column.Size);
        // Between the taskbar's outline and its buttons, which leave a margin of 4 in 48.
        var margin = Math.Max(2, height / 18);
        return (Luminance(column.GetPixel(0, margin)) + Luminance(column.GetPixel(0, height - 1 - margin))) / 2;
    }

    private static double Luminance(Color c) => 0.299 * c.R + 0.587 * c.G + 0.114 * c.B;
}
