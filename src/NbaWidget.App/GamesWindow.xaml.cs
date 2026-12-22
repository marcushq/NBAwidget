using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using NbaWidget.Core;

namespace NbaWidget.App;

/// <summary>The list of all games, opened next to the taskbar and closed by clicking elsewhere.</summary>
public partial class GamesWindow : Window
{
    private sealed record Row(
        string Id, string Away, string Home, string AwayScore, string HomeScore, string Status, string Pin, string PinHint,
        ImageSource? AwayLogo, ImageSource? HomeLogo, FontWeight AwayWeight, FontWeight HomeWeight)
    {
        public string Spoken => $"{Away} {AwayScore}, {Home} {HomeScore}, {Status} {Pin}";
    }

    private readonly GameRotator _rotator;
    private readonly LogoCache _logos;
    private readonly nint _handle;
    private int _anchorRight;
    private Theme _theme = Theme.FromSystem();
    private long _closedByClickAway;
    private List<Row> _rows = [];

    public event Action<string>? PinToggled;
    public event Action? SettingsRequested;

    public GamesWindow(GameRotator rotator, LogoCache logos)
    {
        InitializeComponent();
        _rotator = rotator;
        _logos = logos;
        _handle = new WindowInteropHelper(this).EnsureHandle();
        var style = Native.GetWindowLongPtr(_handle, Native.GWL_EXSTYLE);
        Native.SetWindowLongPtr(_handle, Native.GWL_EXSTYLE, style | Native.WS_EX_TOOLWINDOW);
        Deactivated += (_, _) =>
        {
            if (!IsVisible) return;
            _closedByClickAway = Environment.TickCount64;
            Hide();
        };
        SizeChanged += (_, _) => { if (IsVisible) Place(); };
        PreviewKeyDown += (_, e) => { if (e.Key == Key.Escape) Hide(); };
        SettingsButton.Click += (_, _) => { Hide(); SettingsRequested?.Invoke(); };
    }

    /// <param name="anchorRight">Right edge to line up with, in physical pixels.</param>
    public void Toggle(int anchorRight, ScoreSnapshot snapshot)
    {
        if (IsVisible)
        {
            Hide();
            _closedByClickAway = 0; // hiding also deactivates, but this was deliberate
            return;
        }
        // Clicking the tray icon first takes focus away, which already closed the list; do not reopen it.
        if (Environment.TickCount64 - _closedByClickAway < 300) return;
        _anchorRight = anchorRight;
        var theme = _theme = Theme.FromSystem();
        Frame.Background = theme.Background;
        Frame.BorderBrush = theme.Border;
        Foreground = theme.Foreground;
        Resources["HoverBrush"] = theme.Hover;
        Render(snapshot);
        Show();
        Place();
        Activate();
    }

    public void Render(ScoreSnapshot snapshot)
    {
        string Name(Team team) => (_rotator.IsFavorite(team) ? "★ " : "") + (team.Name.Length > 0 ? team.Name : team.Abbreviation);
        var dark = _theme.IsDark;
        var rows = _rotator.Games.Select(g => new Row(
            g.Id, Name(g.Away), Name(g.Home), g.Away.Score?.ToString() ?? "", g.Home.Score?.ToString() ?? "",
            g.DisplayStatus(TimeZoneInfo.Local, DateTimeOffset.Now),
            g.Id == _rotator.PinnedId ? "Đang ghim" : "",
            g.Id == _rotator.PinnedId ? "Bấm để bỏ ghim" : "Bấm để ghim trận này lên taskbar",
            _logos.Get(g.Away, dark), _logos.Get(g.Home, dark),
            g.AwayLeads ? FontWeights.Bold : FontWeights.Normal, g.HomeLeads ? FontWeights.Bold : FontWeights.Normal)).ToList();
        // Rebuilding the list drops keyboard focus and tooltips, so only do it for real changes.
        if (!rows.SequenceEqual(_rows)) Rows.ItemsSource = _rows = rows;

        Empty.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        Empty.Text = snapshot.Games is not null ? "Hôm nay không có trận nào."
            : snapshot.Error is null ? "Đang tải tỉ số…"
            : "Chưa tải được tỉ số. Widget sẽ tự thử lại.";
        var updated = snapshot.UpdatedAt is { } time ? $"Cập nhật {time.ToLocalTime():HH:mm:ss}" : "";
        Footer.Text = snapshot.Error is null || updated == "" ? updated : "Mất kết nối. " + updated;
    }

    private void OnRowClick(object sender, RoutedEventArgs e) =>
        PinToggled?.Invoke(((Row)((FrameworkElement)sender).DataContext).Id);

    private void Place()
    {
        if (!TaskbarLocator.TryGetPrimaryMonitor(out var monitor)) return;
        var scale = VisualTreeHelper.GetDpi(this).DpiScaleX;
        var gap = (int)(8 * scale);
        var work = monitor.Work;
        MaxHeight = (work.Bottom - work.Top - 2 * gap) / scale;
        UpdateLayout();
        var width = (int)Math.Ceiling(ActualWidth * scale);
        var height = (int)Math.Ceiling(ActualHeight * scale);
        var x = Math.Max(work.Left + gap, Math.Min(_anchorRight, work.Right - gap) - width);
        // The work area starts lower than the monitor only when the taskbar is at the top.
        var y = work.Top > monitor.Monitor.Top ? work.Top + gap : work.Bottom - gap - height;
        Native.SetWindowPos(_handle, Native.HWND_TOPMOST, x, y, 0, 0, Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
    }
}
