using System.Windows;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Microsoft.Win32;
using NbaWidget.Core;

namespace NbaWidget.App;

/// <summary>A borderless topmost window kept on top of the primary taskbar, left of the tray.</summary>
public partial class TaskbarWindow : Window
{
    private static readonly Brush LightBackground = Frozen(Color.FromArgb(0xF5, 0xEE, 0xF2, 0xF8));
    private static readonly Brush DarkBackground = Frozen(Color.FromArgb(0xF5, 0x1F, 0x1F, 0x1F));

    private readonly GameRotator _rotator = new();
    private readonly DispatcherTimer _placement = new() { Interval = TimeSpan.FromSeconds(1) };
    private readonly DispatcherTimer _rotation = new() { Interval = TimeSpan.FromSeconds(8) };
    private readonly Native.WinEventProc _foregroundChanged; // held so the GC does not collect the callback
    private nint _hook;
    private nint _handle;
    private bool _userVisible = true;

    public event Action? MenuRequested;

    public TaskbarWindow()
    {
        InitializeComponent();
        _foregroundChanged = (_, _, _, _, _, _, _) => Place();
        _placement.Tick += (_, _) => Place();
        _rotation.Tick += (_, _) => { _rotator.AutoAdvance(); ShowCurrent(); };
        MouseWheel += (_, e) => Step(e.Delta > 0 ? -1 : 1);
        MouseLeftButtonUp += (_, _) => Step(1);
        MouseRightButtonUp += (_, _) =>
        {
            // Without foreground the menu would not close when clicking elsewhere.
            Native.SetForegroundWindow(_handle);
            MenuRequested?.Invoke();
        };
    }

    public void Start()
    {
        _handle = new WindowInteropHelper(this).EnsureHandle();
        var style = Native.GetWindowLongPtr(_handle, Native.GWL_EXSTYLE);
        Native.SetWindowLongPtr(_handle, Native.GWL_EXSTYLE, style | Native.WS_EX_TOOLWINDOW | Native.WS_EX_NOACTIVATE);
        // Clicking the taskbar raises it above us; react at once instead of waiting for the timer.
        _hook = Native.SetWinEventHook(Native.EVENT_SYSTEM_FOREGROUND, Native.EVENT_SYSTEM_FOREGROUND,
            0, _foregroundChanged, 0, 0, Native.WINEVENT_OUTOFCONTEXT);
        _placement.Start();
        _rotation.Start();
        Place();
    }

    public void SetUserVisible(bool visible)
    {
        _userVisible = visible;
        Place();
    }

    public void Render(ScoreSnapshot snapshot)
    {
        if (snapshot.Games is not null) _rotator.Update(snapshot.Games);
        Root.Opacity = snapshot.Error is null ? 1 : 0.5;
        Message.Text = snapshot.Games is null ? "NBA: mất kết nối" : "NBA: không có trận";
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
            Separator.Text = game.HasScore ? "-" : "@";
            Status.Text = game.DisplayStatus(TimeZoneInfo.Local, DateTimeOffset.Now);
        }
        Place();
    }

    private void Place()
    {
        if (!_userVisible || !TaskbarLocator.TryGetSlot(out var slot))
        {
            if (IsVisible) Hide();
            return;
        }

        // Opaque enough to stay readable when the taskbar buttons reach under the widget.
        var light = TaskbarUsesLightTheme();
        TextElement.SetForeground(Root, light ? Brushes.Black : Brushes.White);
        Background = light ? LightBackground : DarkBackground;
        if (!IsVisible) Show();

        // Position in physical pixels, so monitor scaling cannot misplace the window.
        Root.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var width = (int)Math.Ceiling(Root.DesiredSize.Width * VisualTreeHelper.GetDpi(this).DpiScaleX);
        Native.SetWindowPos(_handle, Native.HWND_TOPMOST, slot.Right - width, slot.Top, width, slot.Bottom - slot.Top,
            Native.SWP_NOACTIVATE);
    }

    private static SolidColorBrush Frozen(Color color)
    {
        var brush = new SolidColorBrush(color);
        brush.Freeze();
        return brush;
    }

    private static bool TaskbarUsesLightTheme() =>
        Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "SystemUsesLightTheme", 0) is 1;

    protected override void OnClosed(EventArgs e)
    {
        _placement.Stop();
        _rotation.Stop();
        if (_hook != 0) Native.UnhookWinEvent(_hook);
        base.OnClosed(e);
    }
}
