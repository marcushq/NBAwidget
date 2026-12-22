using System.Windows;
using Microsoft.Win32;
using NbaWidget.Core;

namespace NbaWidget.App;

public partial class App : Application
{
    private readonly CancellationTokenSource _stop = new();
    private Mutex? _singleInstance;
    private PollingService? _polling;
    private TrayIcon? _tray;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        _singleInstance = new Mutex(true, @"Local\NbaWidget.SingleInstance", out var isFirst);
        if (!isFirst)
        {
            Shutdown();
            return;
        }

        _polling = new PollingService(new EspnProvider(EspnProvider.CreateHttpClient()));
        var widget = new TaskbarWindow();
        _tray = new TrayIcon(_polling.RequestRefresh, widget.SetUserVisible, Shutdown);
        widget.MenuRequested += _tray.ShowMenu;
        _polling.Updated += snapshot => Dispatcher.BeginInvoke(() =>
        {
            widget.Render(snapshot);
            _tray.Render(snapshot);
        });
        SystemEvents.PowerModeChanged += OnPowerModeChanged;
        widget.Start();
        _ = Task.Run(() => _polling.RunAsync(_stop.Token));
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
