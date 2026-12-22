using System.Windows;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using NbaWidget.Core;

namespace NbaWidget.App;

/// <summary>A borderless topmost window kept on top of the primary taskbar.</summary>
public partial class TaskbarWindow : Window
{
    private readonly GameRotator _rotator;
    private readonly LogoCache _logos;
    private readonly DispatcherTimer _placement = new() { Interval = TimeSpan.FromSeconds(1) };
    private readonly DispatcherTimer _rotation = new() { Interval = TimeSpan.FromSeconds(8) };
    private readonly Native.WinEventProc _foregroundChanged; // held so the GC does not collect the callback
    private nint _hook;
    private nint _handle;
    private Settings _settings = new();
    private (Color Left, Color Right)? _taskbarColor;
    private Native.RECT _bar;

    public event Action? GamesRequested;
    public event Action? MenuRequested;

    /// <summary>Right edge in physical pixels; null while hidden.</summary>
    public int? RightEdge { get; private set; }

    public Theme Theme { get; private set; } = Theme.FromSystem();

    public TaskbarWindow(GameRotator rotator, LogoCache logos)
    {
        InitializeComponent();
        _rotator = rotator;
        _logos = logos;
        _foregroundChanged = (_, _, _, _, _, _, _) => Place();
        _placement.Tick += (_, _) => { Place(); MatchTaskbarColor(); };
        _rotation.Tick += (_, _) => { _rotator.AutoAdvance(); ShowCurrent(); };
        MouseWheel += (_, e) => Step(e.Delta > 0 ? -1 : 1);
        MouseLeftButtonUp += (_, _) => GamesRequested?.Invoke();
        MouseRightButtonUp += (_, _) =>
        {
            // Without foreground the menu would not close when clicking elsewhere.
            Native.SetForegroundWindow(_handle);
            MenuRequested?.Invoke();
        };
    }

    public void Start(Settings settings)
    {
        _settings = settings;
        _handle = new WindowInteropHelper(this).EnsureHandle();
        var style = Native.GetWindowLongPtr(_handle, Native.GWL_EXSTYLE);
        Native.SetWindowLongPtr(_handle, Native.GWL_EXSTYLE, style | Native.WS_EX_TOOLWINDOW | Native.WS_EX_NOACTIVATE);
        // Clicking the taskbar raises it above us; react at once instead of waiting for the timer.
        _hook = Native.SetWinEventHook(Native.EVENT_SYSTEM_FOREGROUND, Native.EVENT_SYSTEM_FOREGROUND,
            0, _foregroundChanged, 0, 0, Native.WINEVENT_OUTOFCONTEXT);
        _placement.Start();
        _rotation.Start();
        Place();
        MatchTaskbarColor();
    }

    public void Apply(Settings settings)
    {
        _settings = settings;
        Place();
    }

    public void Render(ScoreSnapshot snapshot)
    {
        Root.Opacity = snapshot.Error is null ? 1 : 0.5;
        Message.Text = snapshot.Games is not null ? "NBA: không có trận" : snapshot.Error is null ? "NBA…" : "NBA: mất kết nối";
        ShowCurrent();
    }

    private void Step(int step)
    {
        _rotator.Move(step);
        _rotation.Stop();
        _rotation.Start();
        ShowCurrent();
    }

    private void ShowCurrent()
    {
        var game = _rotator.Current;
        Message.Visibility = game is null ? Visibility.Visible : Visibility.Collapsed;
        GamePanel.Visibility = game is null ? Visibility.Collapsed : Visibility.Visible;
        if (game is not null)
        {
            AwayName.Text = game.Away.Abbreviation;
            HomeName.Text = game.Home.Abbreviation;
            AwayScore.Text = game.Away.Score?.ToString();
            HomeScore.Text = game.Home.Score?.ToString();
            AwayScore.Visibility = HomeScore.Visibility = game.HasScore ? Visibility.Visible : Visibility.Collapsed;
            AwayName.FontWeight = AwayScore.FontWeight = game.AwayLeads ? FontWeights.Bold : FontWeights.Normal;
            HomeName.FontWeight = HomeScore.FontWeight = game.HomeLeads ? FontWeights.Bold : FontWeights.Normal;
            Separator.Text = game.HasScore ? "-" : "@";
            Status.Text = game.DisplayStatus(TimeZoneInfo.Local, DateTimeOffset.Now);
        }
        Place();
    }

    private void Place()
    {
        if (!_settings.WidgetVisible || !TaskbarLocator.TryGetSlot(out var slot, out _bar))
        {
            RightEdge = null;
            if (IsVisible) Hide();
            return;
        }

        // Opaque, to stay readable when the taskbar buttons reach under the widget.
        TextElement.SetForeground(Root, Theme.Foreground);
        Background = Theme.Bar;
        if (_rotator.Current is { } game)
        {
            AwayLogo.Source = _logos.Get(game.Away, Theme.IsDark);
            HomeLogo.Source = _logos.Get(game.Home, Theme.IsDark);
        }
        if (!IsVisible) Show();

        // Position in physical pixels, so monitor scaling cannot misplace the window.
        Root.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var width = (int)Math.Ceiling(Root.DesiredSize.Width * VisualTreeHelper.GetDpi(this).DpiScaleX);
        var left = _settings.Side == WidgetSide.Left ? slot.Left : slot.Right - width;
        RightEdge = left + width;
        Native.SetWindowPos(_handle, Native.HWND_TOPMOST, left, slot.Top, width, slot.Bottom - slot.Top,
            Native.SWP_NOACTIVATE);
    }

    private void MatchTaskbarColor()
    {
        if (!IsVisible)
        {
            _taskbarColor = null;
            Theme = Theme.FromSystem();
            return;
        }
        if (!Native.GetWindowRect(_handle, out var widget) ||
            TaskbarColor.Sample(widget, _bar) is not { } color || color == _taskbarColor) return;
        _taskbarColor = color;
        Theme = Theme.FromColors(color.Left, color.Right);
        Place();
    }

    protected override void OnClosed(EventArgs e)
    {
        _placement.Stop();
        _rotation.Stop();
        if (_hook != 0) Native.UnhookWinEvent(_hook);
        base.OnClosed(e);
    }
}
