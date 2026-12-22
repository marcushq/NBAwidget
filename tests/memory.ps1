# Prints the widget's memory as Task Manager shows it (private working set), after scores have been polled for a while.
param([string]$Exe = 'publish/NbaWidget.exe', [int]$Seconds = 40, [int]$LimitMB = 0)
$ErrorActionPreference = 'Stop'
$app = Start-Process $Exe -PassThru
try {
  Start-Sleep $Seconds
  $p = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess = $($app.Id)"
  $private = [Math]::Round($p.WorkingSetPrivate / 1MB, 1)
  "MEMORY ${Exe}: task manager $private MB, working set $([Math]::Round($p.WorkingSet / 1MB)) MB, committed $([Math]::Round($p.PrivateBytes / 1MB)) MB"
  $app.Refresh()
  "MEMORY CPU time in $Seconds s: $([Math]::Round($app.TotalProcessorTime.TotalMilliseconds)) ms, threads: $($app.Threads.Count)"
  if ($LimitMB -and $private -gt $LimitMB) { throw "Uses $private MB, limit is $LimitMB MB" }
}
finally { if (-not $app.HasExited) { Stop-Process -Id $app.Id; $app.WaitForExit() } }
