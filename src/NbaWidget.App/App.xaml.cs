using System.IO;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using Microsoft.Win32;
using NbaWidget.Core;

namespace NbaWidget.App;

public partial class App : Application
{
    private readonly CancellationTokenSource _stop = new();
    private readonly GameRotator _rotator = new();
    private readonly SettingsStore _store = new(Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "NbaWidget", "settings.json"));
    private Settings _settings = new();
    private ScoreSnapshot _snapshot = new(null, null, null);
    private Mutex? _singleInstance;
    private PollingService? _polling;
    private TrayIcon? _tray;
    private TaskbarWindow? _widget;
    private GamesWindow? _gamesWindow;
    private SettingsWindow? _settingsWindow;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        // A line of text needs no GPU, and the graphics driver would cost tens of MB.
        RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly;
        _singleInstance = new Mutex(true, @"Local\NbaWidget.SingleInstance", out var isFirst);
        if (!isFirst)
        {
            Shutdown();
            return;
        }

        _settings = _store.Load();
        _rotator.SetFavorites(_settings.FavoriteTeams);
        try { Autostart.RefreshPath(); }
        catch (Exception ex) when (ex is UnauthorizedAccessException or System.Security.SecurityException or IOException) { }

        var http = EspnProvider.CreateHttpClient();
        var logos = new LogoCache(http, Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "NbaWidget", "logos"));
        logos.Loaded += RenderAll;
        _polling = new PollingService(new EspnProvider(http));
        _widget = new TaskbarWindow(_rotator, logos);
        _gamesWindow = new GamesWindow(_rotator, logos);
        _tray = new TrayIcon(_settings.WidgetVisible);

        _tray.GamesRequested += ToggleGames;
        _tray.SettingsRequested += ShowSettings;
        _tray.RefreshRequested += _polling.RequestRefresh;
        _tray.VisibilityChanged += visible => Change(s => s with { WidgetVisible = visible });
        _tray.ExitRequested += Shutdown;
        _widget.GamesRequested += ToggleGames;
        _widget.MenuRequested += _tray.ShowMenu;
        _gamesWindow.SettingsRequested += ShowSettings;
        _gamesWindow.PinToggled += id =>
        {
            _rotator.TogglePin(id);
            RenderAll();
        };
        _polling.Updated += snapshot => Dispatcher.BeginInvoke(() =>
        {
            _snapshot = snapshot;
            if (snapshot.Games is not null) _rotator.Update(snapshot.Games);
            RenderAll();
        });
        SystemEvents.PowerModeChanged += OnPowerModeChanged;

        _widget.Start(_settings);
        _ = Task.Run(() => _polling.RunAsync(_stop.Token));
    }

    private void RenderAll()
    {
        _widget?.Render(_snapshot);
        if (_gamesWindow is { IsVisible: true }) _gamesWindow.Render(_snapshot);
        _tray?.Render(_snapshot);
    }

    private void ToggleGames() => _gamesWindow?.Toggle(_widget?.RightEdge ?? int.MaxValue, _snapshot);

    private void ShowSettings()
    {
        if (_settingsWindow is null)
        {
            _settingsWindow = new SettingsWindow(_settings, Change);
            _settingsWindow.Closed += (_, _) => _settingsWindow = null;
            _settingsWindow.Show();
        }
        _settingsWindow.Activate();
    }

    private void Change(Func<Settings, Settings> change)
    {
        _settings = change(_settings);
        _rotator.SetFavorites(_settings.FavoriteTeams);
        _widget?.Apply(_settings);
        RenderAll();
        try { _store.Save(_settings); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            MessageBox.Show("Không lưu được cài đặt: " + e.Message, "NBA Widget");
        }
    }

    private void OnPowerModeChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode == PowerModes.Resume) _polling?.RequestRefresh();
    }

    protected override void OnExit(ExitEventArgs e)
    {
        SystemEvents.PowerModeChanged -= OnPowerModeChanged;
        _stop.Cancel();
        _tray?.Dispose();
        _singleInstance?.Dispose();
        base.OnExit(e);
    }
}
