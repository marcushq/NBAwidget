# Drives the published widget with real mouse input and checks the result.
# It changes the user's widget settings and startup entry, so it only runs on CI.
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This script changes user settings; it is meant for CI only.' }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System; using System.Runtime.InteropServices;
public struct RECT { public int Left, Top, Right, Bottom; }
public static class W {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, IntPtr extra);
}
'@
$settingsFile = "$env:APPDATA\NbaWidget\settings.json"
$logoFolder = "$env:LOCALAPPDATA\NbaWidget\logos"
$themeKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds

function Find($class) { [W]::FindWindow($class, [NullString]::Value) }
function Shown($title) { $h = Find $title; $h -ne 0 -and [W]::IsWindowVisible($h) }
function Title($class) { $s = [System.Text.StringBuilder]::new(200); [void][W]::GetWindowText((Find $class), $s, 200); "$s" }
function Rect($handle) { $r = [RECT]::new(); [void][W]::GetWindowRect($handle, [ref]$r); $r }
function Text($r) { "$($r.Left),$($r.Top) - $($r.Right),$($r.Bottom)" }
function WaitFor($what, [scriptblock]$condition) {
  foreach ($i in 1..50) { if (& $condition) { "OK: $what"; return }; Start-Sleep -Milliseconds 200 }
  Shot 'failure'
  throw "FAILED: $what"
}
function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }
# The widget must not cover any button of the taskbar.
function AssertNoOverlap($what) {
  $r = Rect (Find $widget)
  $root = [System.Windows.Automation.AutomationElement]::FromHandle([W]::FindWindow('Shell_TrayWnd', [NullString]::Value))
  $isButton = [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
  $buttons = @($root.FindAll('Descendants', $isButton) | ForEach-Object { $_.Current } | Where-Object { $_.BoundingRectangle.Width -gt 0 })
  "Widget ($what): $(Text $r), $($buttons.Count) taskbar buttons"
  if (-not $buttons) { throw 'No taskbar buttons found' }
  foreach ($b in $buttons) {
    if ($b.BoundingRectangle.Left -lt $r.Right -and $b.BoundingRectangle.Right -gt $r.Left) { Shot 'failure'; throw "Widget covers '$($b.Name)' ($what)" }
  }
}
function Click($x, $y, [switch]$right) {
  [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 200
  $down, $up = if ($right) { 8, 16 } else { 2, 4 }
  [W]::mouse_event($down, 0, 0, 0, 0); [W]::mouse_event($up, 0, 0, 0, 0)
}
function ClickCenter($r, [switch]$right) { Click (($r.Left + $r.Right) / 2) (($r.Top + $r.Bottom) / 2) -right:$right }
# Something on the settings page, by distance from its left and top edges.
function ClickSetting($x, $y) { $r = Rect (Find $games); Click ($r.Left + $x) ($r.Top + $y) }
# A control of the games window, by distance from its left and bottom edges.
function ClickControl($x, $up) { $r = Rect (Find $games); Click ($r.Left + $x) ($r.Bottom - $up) }
# Screenshots also go to the log as base64, readable even when artifact uploads fail.
function Shot($name) {
  $bitmap = [System.Drawing.Bitmap]::new($screen.Width, $screen.Height)
  [System.Drawing.Graphics]::FromImage($bitmap).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  New-Item -ItemType Directory -Force screenshots | Out-Null
  $file = "$PWD/screenshots/$name.jpg"
  $bitmap.Save($file, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Host "SHOT:${name}:$([Convert]::ToBase64String([IO.File]::ReadAllBytes($file)))"
}

# The widget is see-through, so it must look like the taskbar right beside it.
function AssertColorMatches($what) {
  $r = Rect (Find $widget)
  $strip = [System.Drawing.Bitmap]::new(12, 1)
  [System.Drawing.Graphics]::FromImage($strip).CopyFromScreen($r.Right - 6, $r.Top + 3, 0, 0, $strip.Size)
  $inside = $strip.GetPixel(2, 0); $outside = $strip.GetPixel(9, 0)
  "Colors ($what): widget $($inside.Name), taskbar $($outside.Name)"
  foreach ($c in 'R', 'G', 'B') {
    if ([Math]::Abs([int]$inside.$c - [int]$outside.$c) -gt 6) { Shot 'failure'; throw "Widget color does not match the $what taskbar" }
  }
}

$games = 'NbaWidget.Games'; $widget = 'NbaWidget.Taskbar'
$app = Start-Process publish/NbaWidget.exe -PassThru
try {
  WaitFor 'widget appears' { Shown $widget }
  Start-Sleep 6 # first scores
  $bar = Rect ([W]::FindWindow('Shell_TrayWnd', [NullString]::Value))
  $place = Rect (Find $widget)
  "Taskbar: $(Text $bar)"; "Widget:  $(Text $place)"
  if ($place.Top -ne $bar.Top -or $place.Bottom -ne $bar.Bottom -or $place.Left -lt $bar.Left -or $place.Right -gt $bar.Right) {
    throw 'Widget is not on the taskbar'
  }

  AssertColorMatches 'default'
  AssertNoOverlap 'default'

  ClickCenter $place
  WaitFor 'left click opens the games list' { Shown $games }
  Start-Sleep 1
  $list = Rect (Find $games)
  "List:    $(Text $list)"
  if ($list.Bottom -gt $bar.Top -or $list.Top -lt 0 -or $list.Right -gt $screen.Width) { throw 'Games list is off screen or covers the taskbar' }
  # At 100% scale: 8 px of padding, 120 for the large game, 64 per other game, 88 for the controls.
  $rows = [Math]::Floor(($list.Bottom - $list.Top - 152) / 64)
  "Title:   $(Title $widget)"
  "Rows:    $rows"
  $playing = (Title $widget) -like '* ? *'
  if ($playing) {
    $before = Title $widget
    Click ($list.Left + 60) ($list.Top + 30)
    Start-Sleep 1
    Shot 'details'
    $opened = Rect (Find $games)
    if ($rows -lt 6 -and $opened.Bottom - $opened.Top -le $list.Bottom - $list.Top) { throw 'Clicking a game does not open it' }
    'OK: clicking a game opens its details'
    [void][W]::SetCursorPos($opened.Left + 60, $opened.Top + 30); Click ($opened.Left + 61) ($opened.Top + 30)
    Start-Sleep 1
    $before = Title $widget
    if ($rows -gt 1) { Click ($list.Left + 330) ($list.Top + 172) } else { Click ($list.Left + 180) ($list.Top + 98) }
    Start-Sleep 1
    Keys '{UP}{UP}{UP}' # to the first card, where the pinned game now is; the title describes it
    WaitFor 'the pin pins the game' { (Title $games) -like '*, đang ghim' }
    $pinned = (Title $widget).Substring(0, 4)
    WaitFor 'logos of all listed teams are downloaded' { @(Get-ChildItem $logoFolder -Filter '*.png' -ErrorAction Ignore).Count -ge 2 * $rows }
    Start-Sleep 9 # one turn of the rotation
    if ((Title $widget).Substring(0, 4) -ne $pinned) { throw 'The pinned game was rotated away' }
    'OK: pinned game stays'
    $r = Rect (Find $games); [void][W]::SetCursorPos($r.Left + 100, $r.Top + 60); Start-Sleep -Milliseconds 500
    WaitFor 'moving the mouse ends the keyboard focus' { (Title $games) -match ' trận$' }
  }
  Shot 'games'
  # Browse the days; the controls stay put at the bottom while the list changes height.
  $today = Title $games
  "Title:   $today"
  ClickControl 24 70
  WaitFor 'left arrow shows an earlier day' { (Title $games) -ne $today -and (Title $games) -match ' trận$' }
  $earlier = Title $games
  "Title:   $earlier"
  $r = Rect (Find $games); Click ($r.Left + 60) ($r.Top + 30)
  Start-Sleep 1
  Shot 'earlier'
  ClickControl 24 70
  WaitFor 'left arrow again goes further back' { (Title $games) -ne $earlier -and (Title $games) -match ' trận$' }
  "Title:   $(Title $games)"
  ClickControl 326 70
  WaitFor 'back to the current day' { (Title $games) -eq $today }
  ClickControl 184 70
  WaitFor 'right arrow shows a later day' { (Title $games) -notin $today, $earlier -and (Title $games) -match ' trận$' }
  "Title:   $(Title $games)"
  Start-Sleep 1
  Shot 'later'
  ClickControl 144 24
  WaitFor 'standings load' { (Title $games) -eq 'Bảng xếp hạng NBA, miền Đông, 15 đội' }
  ClickControl 144 70
  WaitFor 'western conference' { (Title $games) -eq 'Bảng xếp hạng NBA, miền Tây, 15 đội' }
  Start-Sleep 2
  Shot 'standings'
  ClickControl 52 24
  WaitFor 'games tab returns' { (Title $games) -like 'Các trận NBA*' }
  # The same with the keyboard, from the later day that was left open.
  [System.Windows.Forms.SendKeys]::SendWait('{LEFT}')
  WaitFor 'left key goes back to the current day' { (Title $games) -eq $today }
  Keys '^{TAB}'
  WaitFor 'ctrl+tab opens the standings' { (Title $games) -like 'Bảng xếp hạng NBA, miền Đông*' }
  [System.Windows.Forms.SendKeys]::SendWait('{RIGHT}')
  WaitFor 'right key changes the conference' { (Title $games) -like 'Bảng xếp hạng NBA, miền Tây*' }
  Keys '{TAB}'
  WaitFor 'tab key moves the focus' { (Title $games) -like '*: *' }
  Keys '+{TAB}'

  ClickCenter (Rect (Find $widget))
  WaitFor 'clicking the widget again closes the list' { -not (Shown $games) }
  Start-Sleep -Milliseconds 500 # clicks within 300 ms of closing are ignored on purpose

  ClickCenter (Rect (Find $widget))
  WaitFor 'list reopens' { Shown $games }
  ClickControl 354 24
  WaitFor 'settings page opens' { (Title $games) -like 'Cài đặt*' }
  # Only hovering: Windows hides a tooltip once its control is clicked.
  $r = Rect (Find $games)
  foreach ($i in 0..4) { [void][W]::SetCursorPos($r.Left + 95 + $i, $r.Top + 184); Start-Sleep -Milliseconds 100 }
  Start-Sleep 1
  Shot 'tooltip'
  Start-Sleep 1
  ClickSetting 97 184 # Los Angeles Lakers
  WaitFor 'favorite is saved' { (Test-Path $settingsFile) -and (Get-Content $settingsFile -Raw | ConvertFrom-Json).FavoriteTeams -contains 'LAL' }
  ClickSetting 180 384
  WaitFor 'startup entry is written' { (Get-ItemProperty $runKey).NbaWidget -like '*NbaWidget.exe*' }
  ClickSetting 180 384
  WaitFor 'startup entry is removed' { -not (Get-ItemProperty $runKey).PSObject.Properties['NbaWidget'] }
  ClickSetting 180 340
  WaitFor 'widget moves to the left' { (Rect (Find $widget)).Left -eq $bar.Left }
  Start-Sleep 2 # logos
  Shot 'settings'
  Keys '{DOWN}'
  Start-Sleep 1 # long enough for the mouse to take the focus back, which it must not
  Shot 'focus'
  WaitFor 'down key moves the focus' { (Title $games) -like 'Cài đặt*: *' }
  Keys '{ESC}'
  WaitFor 'escape closes the window' { -not (Shown $games) }

  # Offline: the scores stay, marked as old, with a way to try again.
  New-NetFirewallRule -DisplayName NbaWidgetTest -Direction Outbound -Program (Resolve-Path publish/NbaWidget.exe).Path -Action Block | Out-Null
  Get-NetFirewallProfile | Where-Object Enabled -eq 'False' | Set-NetFirewallProfile -Enabled True
  ClickCenter (Rect (Find $widget))
  Start-Sleep 1
  ClickControl 144 24 # standings are recent, so they still show
  Start-Sleep 1
  ClickControl 52 24
  ClickControl 24 70 # a day that cannot be loaded
  Start-Sleep 5
  Shot 'offline'
  "Title offline: $(Title $games)"
  Remove-NetFirewallRule -DisplayName NbaWidgetTest
  $r = Rect (Find $games); Click ($r.Right - 56) ($r.Top + 34)
  WaitFor 'try again loads the day' { (Title $games) -match '[1-9]\d* trận$' }
  Keys '{ESC}'
  Start-Sleep 1

  ClickCenter (Rect (Find $widget)) -right
  Start-Sleep 1
  Shot 'menu'
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}')

  # Dark, see-through taskbar; Explorer picks it up for certain when it restarts.
  Set-ItemProperty $themeKey SystemUsesLightTheme 0
  Set-ItemProperty $themeKey EnableTransparency 1
  Stop-Process -Name explorer -Force
  Start-Sleep 3
  if (-not (Get-Process explorer -ErrorAction Ignore)) { Start-Process explorer }
  WaitFor 'widget returns after Explorer restarts' { (Shown $widget) -and (Rect (Find $widget)).Left -eq $bar.Left }
  Start-Sleep 4
  AssertColorMatches 'dark'
  AssertNoOverlap 'dark'
  ClickCenter (Rect (Find $widget))
  WaitFor 'list opens in dark mode' { Shown $games }
  if ($playing) {
    WaitFor 'dark logos are downloaded' { @(Get-ChildItem $logoFolder -Filter '*500-dark*').Count -ge 2 * $rows }
    Start-Sleep 1
  }
  Shot 'dark'
  ClickCenter (Rect (Find $widget))
  WaitFor 'list closes' { -not (Shown $games) }

  $form = [System.Windows.Forms.Form]@{ FormBorderStyle = 'None'; StartPosition = 'Manual'; Bounds = $screen; TopMost = $true }
  $form.Show(); $form.Activate(); [System.Windows.Forms.Application]::DoEvents()
  Click 500 300
  WaitFor 'widget hides under a full-screen app' { [System.Windows.Forms.Application]::DoEvents(); -not (Shown $widget) }
  $form.Close(); [System.Windows.Forms.Application]::DoEvents()
  WaitFor 'widget returns afterwards' { Shown $widget }

  $used = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess = $($app.Id)").WorkingSetPrivate / 1MB
  "MEMORY after using everything: $([Math]::Round($used, 1)) MB"
  if ($used -gt 10) { throw 'Uses more than 10 MB' }

  Stop-Process -Id $app.Id; $app.WaitForExit()
  $app = Start-Process publish/NbaWidget.exe -PassThru
  WaitFor 'settings survive a restart' { (Shown $widget) -and (Rect (Find $widget)).Left -eq $bar.Left }
  if ($app.HasExited) { throw 'Widget crashed' }
  Stop-Process -Id $app.Id; $app.WaitForExit()

  # A new score lights up and fades. The debug build takes its scores from a file.
  $env:NBAWIDGET_SCORES = "$PWD/scores.json"
  $feed = Get-Content tests/fixtures/espn-scoreboard.json -Raw -Encoding utf8
  Set-Content $env:NBAWIDGET_SCORES $feed
  $app = Start-Process target/$env:TARGET/debug/NbaWidget.exe -PassThru
  WaitFor 'scores come from the file' { (Title $widget) -like 'IND 29 - 37 LAL*' }
  Start-Sleep 2
  ClickCenter (Rect (Find $widget))
  WaitFor 'list opens' { Shown $games }
  Start-Sleep 1
  function Light { # corner of the box behind the home score of the large game
    $r = Rect (Find $games); $dot = [System.Drawing.Bitmap]::new(1, 1)
    [System.Drawing.Graphics]::FromImage($dot).CopyFromScreen($r.Right - 144, $r.Top + 8 + 22, 0, 0, $dot.Size)
    $dot.GetPixel(0, 0).Name
  }
  $before = Light
  Set-Content $env:NBAWIDGET_SCORES $feed.Replace('"score": "37"', '"score": "40"')
  [void][W]::PostMessage((Find $widget), 0x218, 0x12, 0) # "the PC woke up" makes it fetch the scores
  foreach ($i in 1..100) { if ((Title $widget) -like 'IND 29 - 40*') { break }; Start-Sleep -Milliseconds 10 }
  Start-Sleep -Milliseconds 100
  $lit = Light
  Shot 'flash'
  ClickControl 144 24
  Start-Sleep 2
  Shot 'favorite'
  ClickControl 52 24
  Start-Sleep 2
  "Light:   $before, lit $lit, after $(Light)"
  if ($lit -eq $before) { throw 'A new score does not light up' }
  if ((Light) -ne $before) { throw 'The light does not go out' }
  'OK: a new score lights up and fades'
  if ($app.HasExited) { throw 'Widget crashed' }
}
finally { if (-not $app.HasExited) { Stop-Process -Id $app.Id } }
