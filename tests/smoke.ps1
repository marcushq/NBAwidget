# Starts the published widget, checks that its window sits on the taskbar, and saves a screenshot.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public struct RECT { public int Left, Top, Right, Bottom; }
public static class W {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
}
'@
$app = Start-Process publish/NbaWidget.exe -PassThru
Start-Sleep 15
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bitmap = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
[System.Drawing.Graphics]::FromImage($bitmap).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$bitmap.Save("$PWD/screenshot.png")
if ($app.HasExited) { throw "Widget exited with code $($app.ExitCode)" }

$bar = [RECT]::new(); $widget = [RECT]::new()
$taskbar = [W]::FindWindow('Shell_TrayWnd', [NullString]::Value)
$window = [W]::FindWindow([NullString]::Value, 'NBA Widget')
[void][W]::GetWindowRect($taskbar, [ref]$bar)
[void][W]::GetWindowRect($window, [ref]$widget)
"Screen:  $screen"
"Taskbar: $($bar.Left),$($bar.Top) - $($bar.Right),$($bar.Bottom)"
"Widget:  $($widget.Left),$($widget.Top) - $($widget.Right),$($widget.Bottom)"
# The taskbar strip also goes to the log (base64 PNG), readable even when artifact uploads fail.
$strip = $bitmap.Clone([System.Drawing.Rectangle]::new(0, $bar.Top, $screen.Width, $screen.Height - $bar.Top), $bitmap.PixelFormat)
$stream = [IO.MemoryStream]::new()
$strip.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
"SHOT:" + [Convert]::ToBase64String($stream.ToArray())
$visible = [W]::IsWindowVisible($window)
Stop-Process -Id $app.Id
if (-not $visible) { throw 'Widget window is not visible' }
if ($widget.Top -ne $bar.Top -or $widget.Bottom -ne $bar.Bottom -or $widget.Left -lt $bar.Left -or $widget.Right -gt $bar.Right) {
  throw 'Widget is not on the taskbar'
}
