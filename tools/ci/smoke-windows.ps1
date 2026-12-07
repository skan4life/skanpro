# Launch the freshly built app on the CI Windows machine and use it the way a
# person would: type an address, press shortcuts inside a page, let pages
# open and close windows, grab the window frame we draw ourselves, restart.
# Screenshots, memory use and start-up timings are collected on the way.
#
# Never fails the job. The outcome is read from out\run.log (one PASS or FAIL
# line per check, "note:" lines for things that are looked at, not judged),
# out\trace*.txt (written by the app, see trace.rs) and the screenshots. The
# pages it uses are in tools\ci\www.
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force out | Out-Null
$exe = "target\release\skanpro.exe"
Copy-Item $exe out\
Get-ChildItem target\release -Filter *.dll | Copy-Item -Destination out\
$data = Join-Path $PWD "ci-data"
$log = Join-Path $PWD "out\run.log"
$site = "http://127.0.0.1:8017"
$script:fails = 0
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path (Join-Path $PSScriptRoot "native.cs")

function Say($text) { Add-Content -Path $log -Value $text -Encoding utf8 }
function Check($name, $ok, $detail = "") {
    if ($ok) { Say "PASS  $name" } else { $script:fails++; Say "FAIL  $name   $detail" }
}
function WaitFor($seconds, [scriptblock]$test) {
    $until = (Get-Date).AddSeconds($seconds)
    do { if (& $test) { return $true }; Start-Sleep -Milliseconds 200 } while ((Get-Date) -lt $until)
    return $false
}
function Shot($name) {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); $bmp.Save((Join-Path $PWD "out\$name.png")) }
    catch { Say "screenshot $name failed: $_" }
}
function Memory($label) {
    Say $label
    $rows = Get-Process | Where-Object { $_.ProcessName -match "skanpro|msedgewebview2" } |
        Select-Object ProcessName, Id, @{n="WS_MB";e={[math]::Round($_.WorkingSet64/1MB,1)}}, @{n="Private_MB";e={[math]::Round($_.PrivateMemorySize64/1MB,1)}}
    Say (($rows | Format-Table | Out-String).TrimEnd())
    $sum = ($rows | Measure-Object Private_MB -Sum).Sum
    Say ("total private: {0} MB in {1} processes" -f [math]::Round($sum, 1), @($rows).Count)
}

# ----- what the app says about itself -----
function Launch($name, $arguments) {
    $script:trace = Join-Path $PWD "out\$name.txt"
    $all = @("--data-dir", $data, "--trace", $script:trace) + $arguments
    $script:p = Start-Process -FilePath $exe -ArgumentList $all -PassThru -RedirectStandardError "out\$name.stderr.log" -RedirectStandardOutput "out\$name.stdout.log"
}
function Traced($pattern) { (Test-Path $script:trace) -and [bool](Select-String -Path $script:trace -Pattern $pattern -Quiet -ErrorAction Ignore) }
function Title { $script:p.Refresh(); $script:p.MainWindowTitle }
# What the last trace line of a kind says: Last "keyboard" is "shell" or
# "page", Last "address" is "off" or "on <characters in it>".
function Last($kind) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $kind } | Select-Object -Last 1
    if ($line) { (($line -split "`t") | Select-Object -Skip 2) -join " " } else { "" }
}
# "<count> <active>" from the last tabs line of the trace.
function Tabs {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "tabs" } | Select-Object -Last 1
    if ($line) { $f = $line -split "`t"; "$($f[2]) $($f[4])" } else { "" }
}
# How many keys the app has had from the window ("shell") or handed over by
# a page ("page"), of a kind: "text", "edit" or "command".
function Keys($from, $kind) {
    @(Get-Content $script:trace -ErrorAction Ignore | Where-Object { $f = $_ -split "`t"; $f[1] -eq "key" -and $f[2] -eq $from -and $f[3] -like "$kind *" }).Count
}
# Who has the keyboard, by Windows' account.
function Keyboard { [Native]::Focus($script:h) }
function State { "(title: $(Title) | tabs: $(Tabs) | keyboard: $(Keyboard) | the app: keyboard $(Last 'keyboard'), address $(Last 'address'))" }
function Note($when) { Say "note: ${when}: $(State)" }
# A named part of the top bar as last drawn: x, y, width, height in logical pixels.
function Part($name) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "top" } | Select-Object -Last 1
    if (-not $line) { return $null }
    (($line -split "`t", 3)[2] | ConvertFrom-Json).parts.$name
}
function Center($part) { @(($part[0] + $part[2] / 2), ($part[1] + $part[3] / 2)) }
# The empty stretch of the top bar between the reload button and the address field.
function Gap { $r = Part "reload"; $f = Part "field"; @((($r[0] + $r[2] + $f[0]) / 2), 22) }
function Rect { [Native]::WindowRect($script:h) -join " " }
# The lines of a trace up to the first page, without the chatter.
function Startup($file) {
    $chatter = "top", "tabs", "key", "address", "keyboard", "window-focus", "frame"
    foreach ($line in (Get-Content (Join-Path $PWD "out\$file") -ErrorAction Ignore)) {
        $kind = ($line -split "`t")[1]
        if ($chatter -notcontains $kind) { Say $line }
        if ($kind -eq "load-finished") { break }
    }
}

# ----- hands -----
# A point of the window's content, given in logical pixels, on the screen.
function ToScreen($x, $y) {
    $c = [Native]::ClientRect($script:h); $s = [Native]::GetDpiForWindow($script:h) / 96.0
    @([int]($c[0] + $x * $s), [int]($c[1] + $y * $s))
}
function Hover($x, $y) { $at = ToScreen $x $y; [Native]::MoveTo($at[0], $at[1]); Start-Sleep -Milliseconds 250 }
function Click($x, $y) { Hover $x $y; [Native]::Down(); Start-Sleep -Milliseconds 70; [Native]::Up(); Start-Sleep -Milliseconds 300 }
function DoubleClick($x, $y) {
    Hover $x $y
    foreach ($i in 1..2) { [Native]::Down(); Start-Sleep -Milliseconds 40; [Native]::Up(); Start-Sleep -Milliseconds 60 }
    Start-Sleep -Milliseconds 300
}
# The numbers are typed: a bare -20 reaches a function as the text "-20",
# and text times two is "-20-20".
function Drag([double]$x, [double]$y, [double]$dx, [double]$dy) {
    $at = ToScreen $x $y
    [Native]::MoveTo($at[0], $at[1]); Start-Sleep -Milliseconds 250
    [Native]::Down(); Start-Sleep -Milliseconds 200
    foreach ($i in 1..10) { [Native]::MoveTo($at[0] + [int]($dx * $i / 10), $at[1] + [int]($dy * $i / 10)); Start-Sleep -Milliseconds 40 }
    Start-Sleep -Milliseconds 200; [Native]::Up(); Start-Sleep -Milliseconds 500
}
# The test pages put their controls 20 px in, 360 x 50, starting 20, 90, 160
# and 230 px down; the page itself starts under the 44 px top bar.
function PageButton($n) { Click 200 (44 + 45 + 70 * $n) }
# An empty part of a page: the click gives the page the keyboard.
function ClickPage { Click 30 500 }
function TypeText($text) { [Native]::Text($text, 12); Start-Sleep -Milliseconds 300 }
function Press($key) { [Native]::Press([byte[]]@(), $key); Start-Sleep -Milliseconds 300 }
function Ctrl($letter) { [Native]::Press([byte[]]@(0x11), [byte][char]$letter); Start-Sleep -Milliseconds 300 }
$Enter = 0x0D; $Esc = 0x1B; $Alt = 0x12
function Go($address) { Ctrl "L"; TypeText $address; Press $Enter }
# Close the tab in front, but never the last one: that would close the browser.
function CloseExtraTab { if ((Tabs) -like "2 *") { Ctrl "W" } }
$InBar = { (Keyboard) -eq "the window itself" }
$InPage = { (Keyboard) -match '^a page \([^()]*\)$' }

# ----- the pages -----
$www = Start-Process python -ArgumentList "-m", "http.server", "8017", "--bind", "127.0.0.1", "--directory", "tools\ci\www" -PassThru -WindowStyle Hidden
$up = WaitFor 15 { try { (Invoke-WebRequest "$site/opener.html" -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200 } catch { $false } }
Check "the test pages are served" $up
# Asking before the server was up has left errors behind that are none.
$Error.Clear()
# Nothing else on the screen: what shows around our window is the desktop.
try { (New-Object -ComObject Shell.Application).MinimizeAll() } catch { Say "could not minimise the other windows: $_" }
Start-Sleep -Seconds 1

# ===== 1. A fresh profile =====
$clock = [System.Diagnostics.Stopwatch]::StartNew()
Launch "trace1" @("--window-size", "900x620")
Check "the window comes up" (WaitFor 20 { Traced "window-shown" })
Say "window shown $($clock.ElapsedMilliseconds) ms after the launch, by this script's clock"
Check "the new tab page loads" (WaitFor 30 { Traced "load-finished.*newtab" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
$dpi = [Native]::GetDpiForWindow($script:h); $s = $dpi / 96.0
Say "window handle $($script:h), dpi $dpi, title '$(Title)'"
Shot "01-newtab"
Memory "memory, new tab page only:"

$w = [Native]::WindowRect($script:h); $c = [Native]::ClientRect($script:h)
$area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
Say "window $($w -join ' '), content $($c -join ' '), work area $($area.X) $($area.Y) $($area.Width) $($area.Height)"
Check "no title bar: the content starts at the window's top edge" ($c[1] -eq $w[1]) "content top $($c[1]), window top $($w[1])"
Check "the content has the size asked for" ($c[2] -eq [math]::Round(900 * $s) -and $c[3] -eq [math]::Round(620 * $s)) "$($c[2]) x $($c[3])"
Check "the window is whole on the screen" ($c[0] -ge $area.Left -and $c[1] -ge $area.Top -and ($c[0] + $c[2]) -le $area.Right -and ($c[1] + $c[3]) -le $area.Bottom)
Check "... and in the middle of it" ([math]::Abs(($c[0] - $area.Left) - ($area.Right - $c[0] - $c[2])) -le 2 -and [math]::Abs(($c[1] - $area.Top) - ($area.Bottom - $c[1] - $c[3])) -le 10) "content $($c -join ' ')"

# ----- the keyboard: the address bar or the page, never lost between them -----
# Whether a window started by a script comes up in front is Windows' call;
# from the Start menu it does. A click on its top bar settles it.
Note "as it started"
$gap = Gap; Click $gap[0] $gap[1]
Check "a new tab has the keyboard in its address bar" ((& $InBar) -and (Last "address") -eq "on 0") (State)
TypeText "ab"
Check "what is typed goes into the address bar" (WaitFor 3 { (Last "address") -eq "on 2" }) (State)
ClickPage
Check "a click in the page gives the page the keyboard" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" }) (State)
TypeText "c"
Check "a letter typed on the new tab page lands in the address bar, and the keyboard follows it" (WaitFor 3 { (Last "address") -eq "on 1" -and (& $InBar) }) (State)
TypeText "d"
Check "... so the next letter is typed there directly" (WaitFor 3 { (Last "address") -eq "on 2" -and (Keys "page" "text") -eq 1 }) "$(State) letters by way of the page: $(Keys 'page' 'text')"
Press $Esc
Check "Esc hands the keyboard back to the page" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" }) (State)
Ctrl "L"
Check "Ctrl+L inside a page takes it for the address bar, and types nothing there" (WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" }) (State)
$address = "$site/opener.html"
TypeText $address
Check "an address typed there arrives whole" (WaitFor 3 { (Last "address") -eq "on $($address.Length)" }) (State)
Press $Enter
Check "Enter loads it" (WaitFor 15 { (Title) -eq "Opener - SKANPro" }) (State)
Check "... and the page has the keyboard" (WaitFor 3 { & $InPage }) (State)
Shot "02-opener"
Ctrl "T"
Check "Ctrl+T inside a page opens a tab" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
Check "... with the keyboard in its address bar" (WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" }) (State)
Start-Sleep -Seconds 1
Shot "03-ctrl-t"
CloseExtraTab
Check "Ctrl+W closes it" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
Check "... and the page behind has the keyboard again" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" }) (State)

# ----- windows that pages open -----
PageButton 0
Check "window.open opens a tab, in front" (WaitFor 10 { (Title) -eq "Popup - SKANPro" -and (Tabs) -eq "2 1" }) (State)
Start-Sleep -Milliseconds 600
Shot "04-popup"
PageButton 0
Check "window.close() closes it; the two pages could talk" (WaitFor 10 { (Title) -eq "Opener: message ?from=open from the popup: true - SKANPro" -and (Tabs) -eq "1 0" }) (State)
PageButton 2
Check "a window that closes itself comes and goes" (WaitFor 12 { (Title) -eq "Opener: message ?from=auto&autoclose=1 from the popup: true - SKANPro" -and (Tabs) -eq "1 0" }) (State)
PageButton 1
Check "an empty window can be written into by its opener" (WaitFor 10 { (Title) -eq "Filled in - SKANPro" }) (State)
CloseExtraTab
Check "... and closed" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
PageButton 3
Check "a target=_blank link opens a tab" (WaitFor 10 { (Title) -eq "Popup - SKANPro" }) (State)
CloseExtraTab
Check "... which closes" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
Go "$site/opener.html?nogesture"
Check "a window nobody clicked for is refused" (WaitFor 12 { (Title) -eq "Opener: timer returned null - SKANPro" }) (State)
Start-Sleep -Seconds 1
Check "... and no tab appears" ((Tabs) -eq "1 0") (State)
Shot "05-refused"

# ----- a page that fills the screen -----
Go "$site/fullscreen.html"
Check "the fullscreen test page loads" (WaitFor 10 { (Title) -eq "Fullscreen: off - SKANPro" }) (State)
$before = Rect
PageButton 0
$on = WaitFor 8 { Traced "fullscreen`ton" }
Start-Sleep -Seconds 1
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Check "a page can fill the screen" ($on -and (Rect) -eq "$($screen.X) $($screen.Y) $($screen.Width) $($screen.Height)") "window $(Rect) $(State)"
Shot "06-fullscreen"
Press $Esc
$off = WaitFor 8 { Traced "fullscreen`toff" }
Start-Sleep -Seconds 1
Check "Esc gives the window back as it was" ($off -and (Rect) -eq $before) "before $before, after $(Rect) $(State)"

# ----- the frame -----
$max = Part "maximize"
if ($max) {
    $m = Center $max
    Hover $m[0] $m[1]; Start-Sleep -Milliseconds 1500
    Shot "07-over-maximize"
    $restored = Rect
    Click $m[0] $m[1]
    Check "our maximise button maximises" (WaitFor 5 { [Native]::IsZoomed($script:h) })
    Start-Sleep -Seconds 1
    $c = [Native]::ClientRect($script:h)
    Check "maximised, the content covers the work area and no more" (($c -join ' ') -eq "$($area.X) $($area.Y) $($area.Width) $($area.Height)") "content $($c -join ' ')"
    Shot "08-maximized"
    $m = Center (Part "maximize")
    Click $m[0] $m[1]
    Check "... and puts the window back" (WaitFor 5 { -not [Native]::IsZoomed($script:h) -and (Rect) -eq $restored }) "window $(Rect), was $restored"
} else { Check "the top bar has a maximise button" $false }

$gap = Gap
$was = [Native]::WindowRect($script:h)
Drag $gap[0] $gap[1] 40 30
$now = [Native]::WindowRect($script:h)
Check "the empty part of the top bar moves the window" ([math]::Abs($now[0] - $was[0] - 40) -le 2 -and [math]::Abs($now[1] - $was[1] - 30) -le 2 -and $now[2] -eq $was[2] -and $now[3] -eq $was[3]) "was $($was -join ' '), is $($now -join ' ')"
DoubleClick $gap[0] $gap[1]
Check "a double click there maximises" (WaitFor 5 { [Native]::IsZoomed($script:h) })
Start-Sleep -Milliseconds 800
$gap = Gap
DoubleClick $gap[0] $gap[1]
Check "... and another restores" (WaitFor 5 { -not [Native]::IsZoomed($script:h) })
Start-Sleep -Milliseconds 800
$was = [Native]::WindowRect($script:h)
Drag 450 2 0 (-20)
$now = [Native]::WindowRect($script:h)
Check "the top edge resizes the window" ([math]::Abs($was[1] - $now[1] - 20) -le 2 -and [math]::Abs($now[3] - $was[3] - 20) -le 2) "was $($was -join ' '), is $($now -join ' ')"
# The bottom edge is a border the system looks after by itself. Upwards:
# an edge dragged down to the taskbar makes Windows stretch the window
# over the whole height of the screen, which is another feature.
$c = [Native]::ClientRect($script:h)
$was = [Native]::WindowRect($script:h)
Drag 450 ($c[3] / $s + 3) 0 (-20)
$now = [Native]::WindowRect($script:h)
Check "the bottom edge resizes the window" ($now[1] -eq $was[1] -and [math]::Abs($was[3] - $now[3] - 20) -le 2) "was $($was -join ' '), is $($now -join ' ')"
# What the frame looks like with another window in front: the desktop, by a
# click on a bare corner of it.
[Native]::MoveTo($area.Left + 5, $area.Bottom - 20); Start-Sleep -Milliseconds 250
[Native]::Down(); Start-Sleep -Milliseconds 70; [Native]::Up(); Start-Sleep -Milliseconds 800
Note "after a click on the desktop"
Shot "09-inactive"
$gap = Gap; Click $gap[0] $gap[1]
Check "a click on the top bar brings the window back in front" ([Native]::GetForegroundWindow() -eq $script:h) (State)
$min = Center (Part "minimize")
Click $min[0] $min[1]
Check "our minimise button minimises" (WaitFor 5 { [Native]::IsIconic($script:h) })
[void][Native]::ShowWindow($script:h, 9); Start-Sleep -Seconds 1
Check "... and the window comes back" (-not [Native]::IsIconic($script:h))
[void][Native]::SetForegroundWindow($script:h)

# The session is written two seconds after the last change.
Start-Sleep -Seconds 3
$last = Rect
Shot "10-before-close"
Memory "memory, one small page open:"
$close = Center (Part "close")
Click $close[0] $close[1]
Check "our close button closes the browser" (WaitFor 8 { $script:p.HasExited }) (State)
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

# ===== 2. A second start: everything comes back, plus a page from the command line =====
Launch "trace2" @("https://example.com")
Check "starts again" (WaitFor 20 { Traced "window-shown" })
Check "the address on the command line loads" (WaitFor 40 { Traced "load-finished`thttps://example.com" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
Check "the window is where it was, and as big" ((Rect) -eq $last) "was $last, is $(Rect)"
Check "the tab came back, with the new one next to it" ((Tabs) -eq "2 1") (State)
Note "second start"
Shot "11-second-start"
Memory "memory, example.com + one tab asleep:"
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction Ignore | ForEach-Object { Say "WebView2 runtime $($_.pv)" }
ClickPage
$gap = Gap
DoubleClick $gap[0] $gap[1]
Check "maximised for the next start" (WaitFor 5 { [Native]::IsZoomed($script:h) })
Start-Sleep -Seconds 3
ClickPage
[Native]::Press([byte[]]@($Alt), 0x73)
Check "Alt+F4 inside a page closes the browser" (WaitFor 8 { $script:p.HasExited }) (State)
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

# ===== 3. A third start: maximised, as it was left =====
Launch "trace3" @()
Check "starts a third time" (WaitFor 20 { Traced "window-shown" })
Start-Sleep -Seconds 4
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
Check "comes back maximised" ([Native]::IsZoomed($script:h))
$c = [Native]::ClientRect($script:h)
Check "... covering the work area and no more" (($c -join ' ') -eq "$($area.X) $($area.Y) $($area.Width) $($area.Height)") "content $($c -join ' ')"
Shot "12-third-start"
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

# ===== 4. Keys that arrive all at once, and Alt on its own =====
# Macro keys, on-screen keyboards and password managers hand Windows a whole
# chord or a whole word in one go.
Launch "trace4" @("--window-size", "900x620", "$site/opener.html")
[void](WaitFor 30 { Traced "load-finished`t$site/opener.html" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
$gap = Gap; Click $gap[0] $gap[1]
ClickPage
[void](WaitFor 3 { & $InPage })
$tabs = Tabs
[void][Native]::Burst([byte[]]@(0x11), "t")
Check "Ctrl+T in one go, inside a page, opens a tab" (WaitFor 3 { (Tabs) -ne $tabs }) (State)
Check "... with the keyboard in its address bar" (WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" }) (State)
$tabs = Tabs
[void][Native]::Burst([byte[]]@(0x11), "t")
Check "Ctrl+T in one go, in the address bar, opens a tab" (WaitFor 3 { (Tabs) -ne $tabs }) (State)
[void](WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" })
[void][Native]::Burst([byte[]]@(), "abc123:/.")
Check "nine characters in one go arrive whole" (WaitFor 3 { (Last "address") -eq "on 9" }) (State)
# Alt on its own must not swallow the key after it: Windows would take it
# for the way into a menu bar, and the window has none.
Press $Alt
TypeText "a"
Check "a letter after Alt alone, in the address bar, is typed" (WaitFor 3 { (Last "address") -eq "on 10" }) (State)
Press $Esc
ClickPage
[void](WaitFor 3 { & $InPage })
Press $Alt
Start-Sleep -Milliseconds 300
Check "Alt alone inside a page opens no menu that nobody sees" ((Keyboard) -notmatch "menu") (State)
$tabs = Tabs
Ctrl "T"
Check "... and the shortcut after it works" (WaitFor 3 { (Tabs) -ne $tabs }) (State)

# Titles in other scripts and emoji are drawn with fonts that are looked up
# after the window is shown.
Check "the fonts for other scripts were found" (Traced "more-fonts")
Go "$site/scripts.html"
[void](WaitFor 10 { Traced "load-finished`t$site/scripts.html" })
Start-Sleep -Seconds 1
Shot "13-other-scripts"
# Alt+Space still brings up the window's own menu.
ClickPage
[Native]::Press([byte[]]@($Alt), 0x20)
Start-Sleep -Milliseconds 600
Note "after Alt+Space"
Shot "14-window-menu"
Press $Esc
Note "after Esc"
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

# ===== 5. Five starts in a row =====
# One start says little on a shared machine; the middle one of five does.
function Mark($name) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $name } | Select-Object -First 1
    if ($line) { [double]($line -split "`t")[0] } else { [double]::NaN }
}
$marks = "main", "on-screen", "window-shown", "view-created", "load-finished"
$starts = @()
foreach ($i in 1..5) {
    Launch "start$i" @()
    [void](WaitFor 30 { Traced "load-finished" })
    Start-Sleep -Milliseconds 300
    $starts += , @($marks | ForEach-Object { Mark $_ })
    if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
    [void]$script:p.WaitForExit(5000)
    # The engine's own processes take a moment to notice and leave.
    Start-Sleep -Seconds 2
}
Say "--- five starts in a row, milliseconds: $($marks -join ', ') ---"
foreach ($row in $starts) { Say (($row | ForEach-Object { "{0,7:F0}" -f $_ }) -join " ") }
$middle = foreach ($m in 0..($marks.Count - 1)) { (@($starts | ForEach-Object { $_[$m] }) | Sort-Object)[2] }
Say ((($middle | ForEach-Object { "{0,7:F0}" -f $_ }) -join " ") + "   the middle one of each")

Say "$($script:fails) failed"
# What went wrong in this script itself belongs in the log too: a check
# that could not run looks just like a check that failed. (Errors that are
# expected are asked for with -ErrorAction Ignore, which keeps them out.)
Say "$($Error.Count) script errors"
foreach ($e in $Error) { Say "script error, line $($e.InvocationInfo.ScriptLineNumber): $e" }
Say "--- start-up, first run (milliseconds since Windows created the process) ---"
Startup "trace1.txt"
Say "--- start-up, third run ---"
Startup "trace3.txt"
Get-ChildItem $data -ErrorAction Ignore | Select-Object Name, Length | Format-Table | Out-String | ForEach-Object { Say $_.TrimEnd() }
if ($www -and -not $www.HasExited) { Stop-Process -Id $www.Id -Force }
exit 0
