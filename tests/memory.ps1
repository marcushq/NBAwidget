# Checks the widget's memory as Task Manager shows it (private working set): when idle, then after as many
# score updates as in several minutes of live games.
param([string]$Exe = 'publish/NbaWidget.exe', [int]$LimitMB = 0)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class M {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
function Measure-Widget($what) {
  $p = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess = $($app.Id)"
  $app.Refresh()
  $private = [Math]::Round($p.WorkingSetPrivate / 1MB, 1)
  "MEMORY ${what}: task manager $private MB, working set $([Math]::Round($p.WorkingSet / 1MB)) MB, " +
    "handles $($app.HandleCount), CPU so far $([Math]::Round($app.TotalProcessorTime.TotalMilliseconds)) ms"
  if ($LimitMB -and $private -gt $LimitMB) { throw "Uses $private MB, limit is $LimitMB MB" }
}
$app = Start-Process $Exe -PassThru
try {
  Start-Sleep 20
  Measure-Widget 'idle'
  $window = [M]::FindWindow('NbaWidget.Taskbar', [NullString]::Value)
  foreach ($round in 1..2) {
    foreach ($i in 1..20) {
      [void][M]::PostMessage($window, 0x218, 0x12, 0) # "the PC woke up" makes it fetch the scores
      Start-Sleep -Milliseconds 400
    }
    Start-Sleep 2
    Measure-Widget "after $($round * 20) updates"
  }
}
finally { if (-not $app.HasExited) { Stop-Process -Id $app.Id; $app.WaitForExit() } }
