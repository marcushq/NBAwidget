namespace NbaWidget.App;

internal static class TaskbarLocator
{
    /// <summary>
    /// Finds the taskbar area from its left edge to the tray, in physical pixels.
    /// Returns false when the widget should be hidden.
    /// </summary>
    public static bool TryGetSlot(out Native.RECT slot, out Native.RECT bar)
    {
        slot = bar = default;
        // Looked up every time because the handle changes when Explorer restarts.
        var taskbar = Native.FindWindow("Shell_TrayWnd", null);
        if (taskbar == 0 || !Native.GetWindowRect(taskbar, out bar)) return false;

        var monitor = Native.MONITORINFO.Create();
        if (!Native.GetMonitorInfo(Native.MonitorFromWindow(taskbar, Native.MONITOR_DEFAULTTOPRIMARY), ref monitor))
            return false;
        var screen = monitor.Monitor;

        var height = bar.Bottom - bar.Top;
        if (height <= 0 || height > bar.Right - bar.Left) return false; // vertical taskbar: no room for a line of text
        var visible = Math.Min(bar.Bottom, screen.Bottom) - Math.Max(bar.Top, screen.Top);
        if (visible < height / 2) return false; // auto-hidden
        if (IsFullScreenAppActive(screen)) return false;

        var right = bar.Right - 220 * (int)Native.GetDpiForWindow(taskbar) / 96; // guess, if the tray is not found
        var tray = Native.FindWindowEx(taskbar, 0, "TrayNotifyWnd", null);
        if (tray != 0 && Native.GetWindowRect(tray, out var trayRect) &&
            trayRect.Left > bar.Left && trayRect.Left < bar.Right)
            right = trayRect.Left;

        slot = new Native.RECT { Left = bar.Left, Top = bar.Top, Right = right, Bottom = bar.Bottom };
        return true;
    }

    public static bool TryGetPrimaryMonitor(out Native.MONITORINFO monitor)
    {
        monitor = Native.MONITORINFO.Create();
        return Native.GetMonitorInfo(Native.MonitorFromWindow(0, Native.MONITOR_DEFAULTTOPRIMARY), ref monitor);
    }

    private static bool IsFullScreenAppActive(Native.RECT screen)
    {
        var window = Native.GetForegroundWindow();
        if (window == 0 || !Native.GetWindowRect(window, out var rect)) return false;
        if (rect.Left > screen.Left || rect.Top > screen.Top || rect.Right < screen.Right || rect.Bottom < screen.Bottom)
            return false;
        // The desktop itself also covers the whole screen.
        return Native.GetClassName(window) is not ("Progman" or "WorkerW");
    }
}
