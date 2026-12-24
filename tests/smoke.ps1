# Drives the published widget with real mouse input and checks the result.
# 'real' uses the release build and today's games, 'states' the debug build and games from a file.
# It changes the user's widget settings and startup entry, so it only runs on CI.
param([ValidateSet('real', 'states')][string]$Part = 'real')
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
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int height, uint flags);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int index);
  [DllImport("user32.dll")] public static extern IntPtr SetParent(IntPtr child, IntPtr parent);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int height, bool repaint);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action, uint number, IntPtr value, uint flags);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, IntPtr extra);
}
'@
# The edition to test: NbaWidget, or BallTaskbar without logos.
$id = if ($env:APP_ID) { $env:APP_ID } else { 'NbaWidget' }
$public = $id -eq 'BallTaskbar'
$settingsFile = "$env:APPDATA\$id\settings.json"
$logoFolder = "$env:LOCALAPPDATA\$id\logos"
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
# The games window has one size and one place, whatever it shows.
function AssertSamePlace($what) {
  if ((Text (Rect (Find $games))) -ne (Text $list)) { Shot 'failure'; throw "The window moved or changed its size: $what" }
}
# By distance from its left and top edges.
function ClickPanel($x, $y) { $r = Rect (Find $games); Click ($r.Left + $x) ($r.Top + $y) }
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

# The top of the first card without JPEG's losses, which would show stripes of their own.
function ShotGradient {
  $r = Rect (Find $games)
  $card = [System.Drawing.Bitmap]::new($r.Right - $r.Left, 120)
  [System.Drawing.Graphics]::FromImage($card).CopyFromScreen($r.Left, $r.Top + 74, 0, 0, $card.Size)
  $stream = [IO.MemoryStream]::new(); $card.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Host "SHOT:gradient:$([Convert]::ToBase64String($stream.ToArray()))"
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

$games = "$id.Games"; $widget = "$id.Taskbar"
$app = $null
try {
  if ($Part -eq 'real') {
  $app = Start-Process publish/$id.exe -PassThru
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
  "Title:   $(Title $widget)"
  $playing = (Title $widget) -like '* ? *'
  if ($playing) {
    ClickPanel 60 96 # the first game: below the bar at the top and a heading
    Start-Sleep 1
    Shot 'details'
    ShotGradient
    ClickPanel 148 212
    Start-Sleep 4
    Shot 'teamstats'
    ClickPanel 232 212
    Start-Sleep 1
    Shot 'boxscore'
    ClickPanel 316 212
    Start-Sleep 1
    Shot 'plays'
    AssertSamePlace 'open game'
    ClickPanel 60 96
    Start-Sleep 1
    if ($public) {
      if (Test-Path $logoFolder) { throw 'The public edition downloads logos' }
      'OK: no logos are downloaded'
    } else {
      WaitFor 'logos are downloaded' { @(Get-ChildItem $logoFolder -Filter '*.png' -ErrorAction Ignore).Count -ge 2 }
    }
  }
  Shot 'games'
  # Browse the days.
  $today = Title $games
  "Title:   $today"
  ClickPanel 24 24
  WaitFor 'left arrow shows an earlier day' { (Title $games) -ne $today -and (Title $games) -match ' trận$' }
  $earlier = Title $games
  "Title:   $earlier"
  ClickPanel 60 96
  Start-Sleep 1
  Shot 'earlier'
  AssertSamePlace 'another day'
  ClickPanel 24 24
  WaitFor 'left arrow again goes further back' { (Title $games) -ne $earlier -and (Title $games) -match ' trận$' }
  "Title:   $(Title $games)"
  ClickPanel 252 24
  WaitFor 'back to the current day' { (Title $games) -eq $today }
  ClickPanel 188 24
  WaitFor 'right arrow shows a later day' { (Title $games) -notin $today, $earlier -and (Title $games) -match ' trận$' }
  "Title:   $(Title $games)"
  Start-Sleep 1
  Shot 'later'
  ClickPanel 60 96
  Start-Sleep 1
  ClickPanel 148 212
  Start-Sleep 3
  Shot 'pregame'
  ClickControl 118 24
  WaitFor 'standings load' { (Title $games) -eq 'Bảng xếp hạng NBA, miền Đông, 15 đội' }
  ClickPanel 150 24
  WaitFor 'western conference' { (Title $games) -eq 'Bảng xếp hạng NBA, miền Tây, 15 đội' }
  Start-Sleep 2
  Shot 'standings'
  AssertSamePlace 'standings'
  ClickControl 44 24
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
  ClickPanel 356 24
  WaitFor 'settings page opens' { (Title $games) -like 'Cài đặt*' }
  # Only hovering: Windows hides a tooltip once its control is clicked.
  $r = Rect (Find $games)
  foreach ($i in 0..4) { [void][W]::SetCursorPos($r.Left + 95 + $i, $r.Top + 228); Start-Sleep -Milliseconds 100 }
  Start-Sleep 1
  Shot 'tooltip'
  Start-Sleep 1
  ClickPanel 99 228 # Los Angeles Lakers
  WaitFor 'favorite is saved' { (Test-Path $settingsFile) -and (Get-Content $settingsFile -Raw | ConvertFrom-Json).FavoriteTeams -contains 'LAL' }
  ClickPanel 180 428
  WaitFor 'startup entry is written' { (Get-ItemProperty $runKey).$id -like "*$id.exe*" }
  ClickPanel 180 428
  WaitFor 'startup entry is removed' { -not (Get-ItemProperty $runKey).PSObject.Properties[$id] }
  ClickPanel 180 384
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
  New-NetFirewallRule -DisplayName NbaWidgetTest -Direction Outbound -Program (Resolve-Path publish/$id.exe).Path -Action Block | Out-Null
  Get-NetFirewallProfile | Where-Object Enabled -eq 'False' | Set-NetFirewallProfile -Enabled True
  ClickCenter (Rect (Find $widget))
  Start-Sleep 1
  ClickControl 118 24 # standings are recent, so they still show
  Start-Sleep 1
  ClickControl 44 24
  ClickPanel 24 24 # a day that cannot be loaded
  Start-Sleep 5
  Shot 'offline'
  "Title offline: $(Title $games)"
  Remove-NetFirewallRule -DisplayName NbaWidgetTest
  ClickPanel 320 72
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
  Start-Sleep 1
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
  $app = Start-Process publish/$id.exe -PassThru
  WaitFor 'settings survive a restart' { (Shown $widget) -and (Rect (Find $widget)).Left -eq $bar.Left }
  if ($app.HasExited) { throw 'Widget crashed' }
  exit 0 # the program is stopped below
  }

  # Every state of a game, with Los Angeles followed. The debug build takes its scores from a file.
  New-Item -ItemType Directory -Force (Split-Path $settingsFile) | Out-Null
  Set-Content $settingsFile '{"FavoriteTeams":["LAL","MIN","DEN"],"Side":"Left"}'
  # Without the search box there is room for the logos.
  Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Search SearchboxTaskbarMode 0
  Stop-Process -Name explorer -Force; Start-Sleep 4
  if (-not (Get-Process explorer -ErrorAction Ignore)) { Start-Process explorer; Start-Sleep 4 }
  $env:NBAWIDGET_SCORES = "$PWD/scores.json"
  $feed = Get-Content tests/fixtures/espn-scoreboard.json -Raw -Encoding utf8
  Set-Content $env:NBAWIDGET_SCORES $feed
  $app = Start-Process target/$env:TARGET/debug/NbaWidget.exe -PassThru
  WaitFor 'scores come from the file' { (Title $widget) -like 'IND 29 - 37 LAL*' }
  Start-Sleep 2
  ClickCenter (Rect (Find $widget))
  WaitFor 'list opens' { Shown $games }
  Start-Sleep 2
  $list = Rect (Find $games)
  Shot 'states'
  ClickPanel 100 346 # the game that has not started
  Start-Sleep 1
  Shot 'upcoming'
  ClickPanel 100 346
  Start-Sleep 1
  function Light { # beside the home score of the followed team's game, inside its light
    $r = Rect (Find $games); $dot = [System.Drawing.Bitmap]::new(1, 1)
    [System.Drawing.Graphics]::FromImage($dot).CopyFromScreen($r.Left + 209, $r.Top + 132, 0, 0, $dot.Size)
    $dot.GetPixel(0, 0).Name
  }
  function Refresh { [void][W]::PostMessage((Find $widget), 0x218, 0x12, 0) } # "the PC woke up"
  $before = Light
  Set-Content $env:NBAWIDGET_SCORES $feed.Replace('"score": "37"', '"score": "40"')
  Refresh
  foreach ($i in 1..100) { if ((Title $widget) -like 'IND 29 - 40*') { break }; Start-Sleep -Milliseconds 10 }
  Start-Sleep -Milliseconds 100
  $lit = Light
  Shot 'flash'
  Start-Sleep 4
  "Light:   $before, lit $lit, after $(Light)"
  if ($lit -eq $before) { throw 'A new score does not light up' }
  if ((Light) -ne $before) { throw 'The light does not go out' }
  'OK: a new score lights up and fades'

  # The light under the mouse comes and goes in steps, unless animations are turned off.
  function Watch($from, $to, $spot) { # the brightness of a spot while the mouse goes from one place to another
    [void][W]::SetCursorPos($from[0], $from[1]); Start-Sleep -Milliseconds 700
    $dot = [System.Drawing.Bitmap]::new(1, 1); $g = [System.Drawing.Graphics]::FromImage($dot); $seen = @()
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    [void][W]::SetCursorPos($to[0], $to[1])
    while ($clock.ElapsedMilliseconds -lt 500) { $g.CopyFromScreen($spot[0], $spot[1], 0, 0, $dot.Size); $seen += $dot.GetPixel(0, 0).G }
    , @($seen | Select-Object -Unique)
  }
  $r = Rect (Find $games); $bar = Rect (Find $widget)
  $row = ($r.Left + 170), ($r.Top + 346); $empty = ($r.Left + 170), ($r.Top + 530)
  $onWidget = ($bar.Left + 30), ($bar.Top + 24); $widgetSpot = ($bar.Left + 8), ($bar.Top + 24)
  $cpu = (Get-Process -Id $app.Id).TotalProcessorTime.TotalMilliseconds
  foreach ($on in 1, 0) {
    [void][W]::SystemParametersInfo(0x1043, 0, [IntPtr]$on, 0)
    foreach ($case in @(('row lights up', $empty, $row, $row), ('row fades', $row, $empty, $row),
        ('widget lights up', $empty, $onWidget, $widgetSpot), ('widget fades', $onWidget, $empty, $widgetSpot))) {
      $levels = Watch $case[1] $case[2] $case[3]
      "Hover:   animations $on, $($case[0]): $levels"
      if ($on -and $levels.Count -lt 4) { throw "Not soft: $($case[0])" }
      if (-not $on -and $levels.Count -ne 2) { throw "Not at once: $($case[0])" }
    }
  }
  [void][W]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 0)
  "MEMORY hovering: CPU $([int]((Get-Process -Id $app.Id).TotalProcessorTime.TotalMilliseconds - $cpu)) ms for 16 moves"
  'OK: hovering is soft'

  # What is on the widget, as groups of pixels, and the gaps between them.
  function Gaps($what) {
    Start-Sleep -Milliseconds 600
    $r = Rect (Find $widget); $width = $r.Right - $r.Left; $height = 24; $image = [System.Drawing.Bitmap]::new($width, $height)
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen($r.Left, [int](($r.Top + $r.Bottom - $height) / 2), 0, 0, $image.Size)
    $groups = @(); $last = -99
    foreach ($x in 0..($width - 1)) {
      $back = $image.GetPixel($x, 0); $ink = $false
      foreach ($y in 1..($height - 1)) { if ([Math]::Abs($image.GetPixel($x, $y).G - $back.G) -gt 60) { $ink = $true; break } }
      if ($ink) { if ($x - $last -gt 6) { $groups += , @($x, $x) } else { $groups[-1][1] = $x }; $last = $x }
    }
    $script:gaps = @(for ($i = 1; $i -lt $groups.Count; $i++) { $groups[$i][0] - $groups[$i - 1][1] - 1 })
    Write-Host "Gaps:    $what, $width wide, from $($groups[0][0]) to $($groups[-1][1]): $script:gaps"
  }
  [void][W]::SetCursorPos($empty[0], $empty[1])
  Gaps 'live'
  Shot 'widgetlive'
  ClickPanel 100 346
  Start-Sleep 1
  Keys 'p'
  WaitFor 'P shows a game that has not started' { (Title $widget) -like 'TOR @ WSH*' }
  [void][W]::SetCursorPos($empty[0], $empty[1])
  Gaps 'scheduled'
  Shot 'widgetnext'
  $at = if (-not $public -and $gaps.Count -ge 5) { 1 } else { 0 } # after the logo, if there is room for one
  if ([Math]::Abs($gaps[$at] - $gaps[$at + 1]) -gt 2) { throw 'The @ is not in the middle' }
  'OK: the @ is in the middle'
  Keys 'p'
  WaitFor 'P shows the followed team again' { (Title $widget) -like 'IND *' }
  ClickPanel 100 346
  Start-Sleep 1

  # Another program's window on the taskbar, above it or inside it, is not covered.
  $taskbar = [W]::FindWindow('Shell_TrayWnd', [NullString]::Value); $b = Rect $taskbar
  $before = Text (Rect (Find $widget))
  foreach ($kind in 'above', 'inside') {
    $other = [System.Windows.Forms.Form]@{ FormBorderStyle = 'None'; StartPosition = 'Manual'; ShowInTaskbar = $false; TopMost = $true; BackColor = 'Green' }
    $other.Show()
    if ($kind -eq 'inside') { [void][W]::SetParent($other.Handle, $taskbar); [void][W]::MoveWindow($other.Handle, 0, 4, 120, 40, $true) }
    else { [void][W]::SetWindowPos($other.Handle, [IntPtr]-1, $b.Left, $b.Top + 4, 120, 40, 0x50) }
    [System.Windows.Forms.Application]::DoEvents()
    "Other:   $kind the taskbar at $(Text (Rect $other.Handle)), shown $([W]::IsWindowVisible($other.Handle)), topmost $([W]::GetWindowLong($other.Handle, -20) -band 8)"
    WaitFor "the widget makes room for a program $kind the taskbar" {
      [System.Windows.Forms.Application]::DoEvents(); (Rect (Find $widget)).Left -ge (Rect $other.Handle).Right }
    Shot "beside$kind"
    $other.Close(); [System.Windows.Forms.Application]::DoEvents()
    WaitFor 'the widget returns' { (Text (Rect (Find $widget))) -eq $before }
  }

  # The finished game is the last row.
  ClickPanel 100 438
  Start-Sleep 1
  Keys 'p'
  WaitFor 'P shows the game on the taskbar' { (Title $widget) -like 'PHI 96 - 107 CHA*' }
  Shot 'final'
  Set-Content $env:NBAWIDGET_SCORES $feed
  Refresh
  Start-Sleep 1
  if ((Title $widget) -notlike 'PHI *') { throw 'The chosen game did not stay' }
  'OK: the chosen game stays'
  Keys '{TAB}{TAB}{TAB}{TAB}'
  WaitFor 'the tabs can be reached with the keyboard' { (Title $games) -like '*: Box score' }
  Keys '{ENTER}'
  Start-Sleep 4
  Shot 'finalbox'
  Keys '{RIGHT}{ENTER}'
  Start-Sleep 1
  Shot 'finalplays'
  Keys 'p'
  WaitFor 'P again goes back to the followed team' { (Title $widget) -like 'IND 29 - 37 LAL*' }
  ClickControl 118 24
  Start-Sleep 2
  Shot 'favorite'
  [void][W]::SetCursorPos($list.Left + 100, $list.Top + 300); Start-Sleep -Milliseconds 200
  foreach ($i in 1..12) { [W]::mouse_event(0x800, 0, 0, -120, 0) }
  Start-Sleep 1
  Shot 'scrolled'
  ClickControl 44 24

  Set-Content $env:NBAWIDGET_SCORES '{"events":[]}'
  Refresh
  WaitFor 'a day without games' { (Title $games) -like '*0 trận*' }
  Start-Sleep 3 # the followed team's next game
  Shot 'empty'
  Set-Content $env:NBAWIDGET_SCORES $feed
  Refresh
  WaitFor 'games are back' { (Title $games) -like '*4 trận*' }
  Remove-Item $env:NBAWIDGET_SCORES
  Refresh
  Start-Sleep 2
  Shot 'stale'
  AssertSamePlace 'every state'
  if ($app.HasExited) { throw 'Widget crashed' }
}
finally { if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id } }
