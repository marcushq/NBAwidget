using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;
using NbaWidget.Core;

namespace NbaWidget.App;

internal sealed class TrayIcon : IDisposable
{
    private readonly NotifyIcon _icon;
    private readonly ContextMenuStrip _menu = new();

    public event Action? GamesRequested;
    public event Action? SettingsRequested;
    public event Action? RefreshRequested;
    public event Action<bool>? VisibilityChanged;
    public event Action? ExitRequested;

    public TrayIcon(bool widgetVisible)
    {
        _menu.Items.Add("Tất cả các trận", null, (_, _) => GamesRequested?.Invoke());
        _menu.Items.Add("Làm mới", null, (_, _) => RefreshRequested?.Invoke());
        _menu.Items.Add(new ToolStripSeparator());
        var show = new ToolStripMenuItem("Hiện trên taskbar") { Checked = widgetVisible, CheckOnClick = true };
        show.CheckedChanged += (_, _) => VisibilityChanged?.Invoke(show.Checked);
        _menu.Items.Add(show);
        _menu.Items.Add("Cài đặt…", null, (_, _) => SettingsRequested?.Invoke());
        _menu.Items.Add(new ToolStripSeparator());
        _menu.Items.Add("Thoát", null, (_, _) => ExitRequested?.Invoke());
        _icon = new NotifyIcon { Icon = DrawBall(), Text = "NBA Widget", ContextMenuStrip = _menu, Visible = true };
        _icon.MouseClick += (_, e) => { if (e.Button == MouseButtons.Left) GamesRequested?.Invoke(); };
    }

    public void ShowMenu() => _menu.Show(Cursor.Position);

    public void Render(ScoreSnapshot snapshot)
    {
        var live = snapshot.Games?.Count(g => g.State == GameState.Live) ?? 0;
        var text = $"NBA Widget: {live} trận đang đấu";
        if (snapshot.UpdatedAt is { } updated) text += $"\nCập nhật {updated.ToLocalTime():HH:mm:ss}";
        if (snapshot.Error is not null) text += "\nLỗi: " + snapshot.Error;
        _icon.Text = text.Length > 127 ? text[..127] : text; // Windows limit
    }

    private static Icon DrawBall()
    {
        using var bitmap = new Bitmap(32, 32);
        using (var g = Graphics.FromImage(bitmap))
        using (var pen = new Pen(Color.FromArgb(60, 30, 10), 2))
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.FillEllipse(Brushes.DarkOrange, 1, 1, 30, 30);
            g.DrawEllipse(pen, 1, 1, 30, 30);
            g.DrawLine(pen, 16, 1, 16, 31);
            g.DrawLine(pen, 1, 16, 31, 16);
            g.DrawArc(pen, -14, 4, 24, 24, -70, 140);
            g.DrawArc(pen, 22, 4, 24, 24, 110, 140);
        }
        var handle = bitmap.GetHicon();
        try
        {
            using var borrowed = Icon.FromHandle(handle);
            return (Icon)borrowed.Clone();
        }
        finally { Native.DestroyIcon(handle); }
    }

    public void Dispose()
    {
        _icon.Visible = false;
        _icon.Icon?.Dispose();
        _icon.Dispose();
        _menu.Dispose();
    }
}
