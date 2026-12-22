using System.ComponentModel;
using System.Drawing;
using MediaColor = System.Windows.Media.Color;

namespace NbaWidget.App;

/// <summary>
/// Reads the taskbar's color from the screen. Accent colors, transparency and third-party
/// themes all change it, and no Windows API reports the result.
/// </summary>
internal static class TaskbarColor
{
    /// <summary>Samples the columns next to the widget; null if the screen cannot be read, e.g. while locked.</summary>
    public static (MediaColor Left, MediaColor Right)? Sample(Native.RECT widget, Native.RECT bar)
    {
        try
        {
            MediaColor? left = widget.Left - 2 >= bar.Left ? SampleColumn(widget.Left - 2, bar) : null;
            MediaColor? right = widget.Right + 1 < bar.Right ? SampleColumn(widget.Right + 1, bar) : null;
            return (left ?? right, right ?? left) is ({ } l, { } r) ? (l, r) : null;
        }
        catch (Exception e) when (e is Win32Exception or ArgumentException or System.Runtime.InteropServices.ExternalException)
        {
            return null;
        }
    }

    private static MediaColor SampleColumn(int x, Native.RECT bar)
    {
        var height = bar.Bottom - bar.Top;
        using var column = new Bitmap(1, height);
        using (var g = Graphics.FromImage(column)) g.CopyFromScreen(x, bar.Top, 0, 0, column.Size);
        // Between the taskbar's outline and its buttons, which leave a margin of 4 in 48.
        var margin = Math.Max(2, height / 18);
        Color top = column.GetPixel(0, margin), bottom = column.GetPixel(0, height - 1 - margin);
        return MediaColor.FromRgb((byte)((top.R + bottom.R) / 2), (byte)((top.G + bottom.G) / 2), (byte)((top.B + bottom.B) / 2));
    }
}
