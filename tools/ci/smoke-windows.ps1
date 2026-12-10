# Launch the freshly built app on the CI Windows machine and use it the way a
# person would: type an address, press shortcuts inside a page, let pages
# open and close windows, grab the window frame we draw ourselves, restart,
# start it a second time while it runs, let Shield filter pages, visit real
# sites. Screenshots, memory use and start-up timings are collected on the
# way.
#
# Never fails the job. The outcome is read from out\run.log (one PASS or FAIL
# line per check, "note:" lines for things that are looked at, not judged),
# out\trace*.txt (written by the app, see trace.rs) and the screenshots. The
# pages it uses are in tools\ci\www.
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force out | Out-Null
# What runs is the program as it ships: in a folder of its own, with
# Shield's data pack beside it (the workflow has put that into out\shield).
Copy-Item "target\release\skanpro.exe" out\
Get-ChildItem target\release -Filter *.dll | Copy-Item -Destination out\
$exe = "out\skanpro.exe"
$data = Join-Path $PWD "ci-data"
$log = Join-Path $PWD "out\run.log"
$site = "http://127.0.0.1:8017"
# More sites, for the Shield checks (tools\ci\serve.py says why)...
$site2 = "http://127.0.0.2:8017"; $site3 = "http://127.0.0.3:8017"; $site4 = "http://127.0.0.4:8017"; $site5 = "http://127.0.0.5:8017"
# ... and two that only the part about workers and views goes to.
$site6 = "http://127.0.0.6:8017"; $site7 = "http://127.0.0.7:8017"
# The profile the app is started with, and whether it may fetch newer
# filter lists by itself: not while things are measured or compared.
$script:folder = $data
$script:updates = $false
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
    $all = @("--data-dir", $script:folder, "--trace", $script:trace) + $arguments
    if (-not $script:updates) { $all += "--no-updates" }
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
# How many tabs there are, by the same line.
function TabCount { [int](((Tabs) -split " ")[0]) }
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
# How tall the top bar is, as last drawn: where the page starts.
function TopHeight {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "top" } | Select-Object -Last 1
    if (-not $line) { return 38 }
    [double]((($line -split "`t", 3)[2] | ConvertFrom-Json).height)
}
# The engine's windows that stand on the screen by themselves (the mini
# video is one; a tab's view is not): their titles, in the engine's
# language (D-088), and where they are. The mini player's window is the
# one that stays on top of the others.
function EngineWindows {
    @(Get-Process msedgewebview2 -ErrorAction Ignore | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | ForEach-Object { "'$($_.MainWindowTitle)'$(if ([Native]::OnTop($_.MainWindowHandle)) { ', on top,' }) at $([Native]::WindowRect($_.MainWindowHandle) -join ' ')" }) -join "; "
}
function MiniWindow { $w = EngineWindows; ($w -like "*, on top, at *") -or ($w -like "*'Picture in picture'*") }
function Rect { [Native]::WindowRect($script:h) -join " " }
# The lines of a trace up to the first page, without the chatter.
function Startup($file) {
    $chatter = "top", "tabs", "key", "address", "keyboard", "window-focus", "frame", "beat"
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
# The colour of a point of the window's content (logical pixels) on the screen, as #RRGGBB.
function ColourAt($x, $y) {
    $at = ToScreen $x $y
    $bmp = New-Object System.Drawing.Bitmap 1, 1
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($at[0], $at[1], 0, 0, $bmp.Size); $c = $bmp.GetPixel(0, 0); "#{0:X2}{1:X2}{2:X2}" -f $c.R, $c.G, $c.B }
    catch { "none ($($_.Exception.Message))" }
    finally { $g.Dispose(); $bmp.Dispose() }
}
# Whether two colours (#RRGGBB) differ by at most $by in each of red, green and blue.
function Near($colour, $want, $by) {
    if ("$colour" -notmatch '^#[0-9A-F]{6}$') { return $false }
    foreach ($at in 1, 3, 5) {
        if ([math]::Abs([Convert]::ToInt32($colour.Substring($at, 2), 16) - [Convert]::ToInt32($want.Substring($at, 2), 16)) -gt $by) { return $false }
    }
    $true
}
# The top bar's empty stretch, and the dock's pill just left of the first tab.
function BarColour { $gap = Gap; ColourAt $gap[0] 30 }
# The dock's pill between the last tab and the new tab button: left of the
# first tab lies the shadow of that tab when it is the one in front (runs 52
# and 55, where it was the only one).
function DockColour { $t = TabRect 0; if (-not $t) { return "none (the tabs never came to rest)" }; $g = $script:tiles[-1].Groups; ColourAt ([double]$g[1].Value + [double]$g[3].Value + 8) ($t[1] + $t[3] / 2) }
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
# The test pages put their controls 20 px in, 360 x 50, the first 20 px down
# and one every 70 px from there; the page itself starts under the 38 px top
# bar.
function PageButton($n) { Click 200 (38 + 45 + 70 * $n) }
# One of those controls clicked another way: with the middle button
# ("middle"), or with the left one ("left") while keys are held down (their
# key codes; the last one held comes up first).
function PageClick($n, $button, [byte[]]$keysDown = @()) {
    Hover 200 (38 + 45 + 70 * $n)
    foreach ($k in $keysDown) { [Native]::Hold($k) }
    if ($button -eq "middle") { [Native]::MiddleDown(); Start-Sleep -Milliseconds 70; [Native]::MiddleUp() }
    else { [Native]::Down(); Start-Sleep -Milliseconds 70; [Native]::Up() }
    Start-Sleep -Milliseconds 100
    for ($at = $keysDown.Count - 1; $at -ge 0; $at--) { [Native]::Release($keysDown[$at]) }
    Start-Sleep -Milliseconds 300
}
# An empty part of a page: the click gives the page the keyboard.
function ClickPage { Click 30 500 }
function TypeText($text) { [Native]::Text($text, 12); Start-Sleep -Milliseconds 300 }
function Press($key) { [Native]::Press([byte[]]@(), $key); Start-Sleep -Milliseconds 300 }
function Ctrl($letter) { [Native]::Press([byte[]]@(0x11), [byte][char]$letter); Start-Sleep -Milliseconds 300 }
$Enter = 0x0D; $Esc = 0x1B; $Alt = 0x12; $Control = 0x11; $Shift = 0x10
function Go($address) { Ctrl "L"; TypeText $address; Press $Enter }
# Close the tab in front, but never the last one: that would close the browser.
function CloseExtraTab { if ((Tabs) -like "2 *") { Ctrl "W" } }
# Close every tab but the first, the last one first: never the only one.
function CloseExtraTabs {
    foreach ($round in 1..6) {
        $open = TabCount
        if ($open -le 1) { return }
        Ctrl "9"; Ctrl "W"
        [void](WaitFor 3 { (TabCount) -lt $open })
    }
}
$InBar = { (Keyboard) -eq "the window itself" }
$InPage = { (Keyboard) -match '^a page \([^()]*\)$' }

# ----- starting and stopping -----
# Start the app, wait for its window and give it the keyboard.
function StartApp($name, $arguments) {
    Launch $name $arguments
    [void](WaitFor 20 { Traced "window-shown" })
    Start-Sleep -Seconds 2
    $script:p.Refresh(); $script:h = $script:p.MainWindowHandle
    $gap = Gap; Click $gap[0] $gap[1]
}
function StopApp {
    if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
    [void]$script:p.WaitForExit(5000)
    # The engine's own processes take a moment to notice and leave.
    Start-Sleep -Seconds 2
}
# The settings the next start finds. What the text leaves out has its default.
function Settings($json) { [System.IO.File]::WriteAllText((Join-Path $script:folder "settings.json"), $json) }
# The trace lines of a kind, each without its time.
function Lines($kind) {
    @(Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $kind } | ForEach-Object { (($_ -split "`t") | Select-Object -Skip 1) -join " " })
}
# How many pages have finished loading since the app started.
function Loads { @(Lines "load-finished").Count }
# The engine's processes that serve a profile: their command lines name
# its folder. The main one is the one without a --type.
function EngineOf($folder) {
    $mark = [regex]::Escape($folder)
    @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" -ErrorAction Ignore | Where-Object { $_.CommandLine -and $_.CommandLine -match $mark })
}
function EngineMain($folder) { @(EngineOf $folder | Where-Object { $_.CommandLine -notmatch '--type=' }) }
function EngineSaid($folder) { (@(EngineOf $folder) | ForEach-Object { "$($_.ProcessId) (parent $($_.ParentProcessId)$(if ($_.CommandLine -notmatch '--type=') { ', main' }))" }) -join ', ' }

# ----- Shield -----
# tools\ci\www\shield.html says in its title what Shield did to it, one
# field per thing. What each field means on a page that is filtered:
$ShieldFields = [ordered]@{
    start   = "runs its scriptlets before the page's first script"
    site    = "hides what a rule for the site names"
    generic = "hides what a general rule names"
    late    = "hides what a general rule names when it is added later"
    plain   = "leaves alone what no rule names"
    blank   = "is at work in an empty frame"
    frame   = "is at work in a frame from another site, from its start"
    bframe  = "keeps a blocked frame from loading"
    img     = "keeps a blocked picture from loading"
    fetch   = "keeps out what the page asks for by script"
    script  = "answers a script with its stand-in"
    worker  = "keeps out what a worker of the page asks for"
    sw      = "keeps out what the site's service worker asks for"
}
# (sw2 and sw3: what the service worker asks for again 0.3 s and 1.5 s later.)
$Filtered = @{ start = "true"; site = "hidden"; generic = "hidden"; late = "hidden"; plain = "shown"; blank = "true"; frame = "start/hidden"; bframe = "blocked"; img = "blocked"; fetch = "blocked"; script = "stand-in"; worker = "blocked"; sw = "blocked"; sw2 = "blocked"; sw3 = "blocked" }
$Untouched = @{ start = "false"; site = "shown"; generic = "shown"; late = "shown"; plain = "shown"; blank = "false"; frame = "late/shown"; bframe = "loaded"; img = "loaded"; fetch = "loaded"; script = "loaded"; worker = "loaded"; sw = "loaded"; sw2 = "loaded"; sw3 = "loaded" }
# A page whose site the browser learns of only while the page is on its way,
# and which the engine starts where the page before it was: the engine takes
# no script for it in time (docs\RESEARCH.md, 9), so the app sends its script
# after the page. Everything is filtered there, but the scriptlets run a
# moment after the page's start, and an empty frame made in that moment has
# none. How long the moment was is noted with each such page.
$FilteredLate = @{}
foreach ($field in $Filtered.Keys) { if ($field -ne "start" -and $field -ne "blank") { $FilteredLate[$field] = $Filtered[$field] } }
# What Shield does to the page itself, without what the site's service
# worker asks for. A worker belongs to its site, not to a tab: the engine
# tells its requests to the view whose page set it to work, but never to a
# view made for a window that a page opened (WebView2 158; the part "workers
# and views" further down, docs\RESEARCH.md 9.2). In such a window this is
# what is expected.
$FilteredPage = @{}
foreach ($field in $Filtered.Keys) { if ($field -notlike "sw*") { $FilteredPage[$field] = $Filtered[$field] } }
# What the page in front says it found, field by field.
function ShieldSays {
    $found = @{}
    if ((Title) -match "^Shield: (.+) - SKANPro`$") {
        foreach ($pair in ($Matches[1] -split " ")) { $field, $value = $pair -split "=", 2; $found[$field] = $value }
    }
    $found
}
# For reading: when the scriptlets ran, and what became of the requests of
# the page's service worker (at once, then 25, 50, 100 and 200 ms, 0.3 s and
# 1.5 s later; tools\ci\www\shield-sw.js says why).
function ShieldNote($found) {
    Say "note: there: scriptlets at the page's start $($found['start']) (ms after its first script: $($found['startlate'])), in an empty frame $($found['blank']); the service worker's requests: at once $($found['sw']), 25/50/100/200 ms later $($found['early']), 0.3 s later $($found['sw2']), 1.5 s later $($found['sw3']); the worker had been running for $($found['swage']) ms, and was there before this visit: $($found['swold'])"
}
# A service worker kept from an earlier visit that the engine started again
# less than a second ago: WebView2 shows the browser what such a worker asks
# for only from a moment after its start, so its very first request is not
# judged (docs\RESEARCH.md, 9). What it asks for 0.3 s later is.
function JustStarted($found) { ($found['swold'] -eq 'true') -and ($found['swage'] -match '^\d+$') -and ([int]$found['swage'] -lt 1000) }
$script:unseen = 0
$script:lateStarts = @()
# One check per thing Shield does, so that a run says which of them work.
function ShieldChecks($when, $expected) {
    $found = ShieldSays
    ShieldNote $found
    foreach ($field in $ShieldFields.Keys) {
        Check "${when}: Shield $($ShieldFields[$field])" ($found[$field] -eq $expected[$field]) "$field is '$($found[$field])', not '$($expected[$field])'"
    }
}
# Does the page in front say all of that, field for field?
function ShieldIs($expected) {
    $found = ShieldSays
    ShieldNote $found
    if ($expected['sw'] -eq 'blocked' -and $found['start'] -eq 'false') { $script:lateStarts += "$($found['startlate']) ms" }
    foreach ($field in $expected.Keys) {
        if ($field -eq "sw" -and (JustStarted $found)) {
            if ($expected['sw'] -eq 'blocked' -and $found['sw'] -ne 'blocked') { $script:unseen++ }
            continue
        }
        if ($found[$field] -ne $expected[$field]) { return $false }
    }
    return $true
}
# Has shield.html said what it found? (Two and a half seconds after it
# loaded at the earliest; until then its title is "Shield: waiting".)
$ShieldSaid = { (Title) -like "Shield: start=*" }
# Go to an address that ends at shield.html and wait for what it finds.
function ShieldVisit($address) {
    $before = Loads
    Go $address
    [void](WaitFor 20 { (Loads) -gt $before })
    Start-Sleep -Milliseconds 500
    [void](WaitFor 15 $ShieldSaid)
}

# ----- the pages -----
# (What reaches the server is written to out\served.txt: a request that a
# test page calls failed and that is not in there never arrived.)
$www = Start-Process python -ArgumentList "tools\ci\serve.py", "8017", "tools\ci\www", "out\served.txt" -PassThru -WindowStyle Hidden
function Served($address) { try { (Invoke-WebRequest $address -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200 } catch { $false } }
$up = WaitFor 15 { Served "$site/opener.html" }
Check "the test pages are served" $up
Check "... on the addresses of the other test sites too" ((Served "$site2/shield.html") -and (Served "$site3/shield.html") -and (Served "$site4/shield.html") -and (Served "$site5/shield.html") -and (Served "$site6/shield.html") -and (Served "$site7/shield.html"))
Check "Shield's data pack is beside the program" (Test-Path "out\shield\resources.json")
Check "... with what answers cookie boxes (D-143)" ((Test-Path "out\shield\consent\engine.js") -and (Test-Path "out\shield\consent\rules.json") -and (Test-Path "out\shield\consent\LICENSE"))
# Asking before the server was up has left errors behind that are none.
$Error.Clear()
# Nothing else on the screen: what shows around our window is the desktop.
try { (New-Object -ComObject Shell.Application).MinimizeAll() } catch { Say "could not minimise the other windows: $_" }
Start-Sleep -Seconds 1
# This machine runs everything as an administrator; a person's computer
# does not. Where that makes a difference it is said (the engine, for one,
# takes no word from the environment of a program started that way).
$script:admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Say "note: this script, and so the program it starts, runs as an administrator: $($script:admin)"

# ===== 1. A fresh profile =====
$clock = [System.Diagnostics.Stopwatch]::StartNew()
# (One of the test sites may start sound by itself, as YouTube may: see
# "sound that nobody clicked for" below.)
Launch "trace1" @("--window-size", "900x620", "--sound-from", $site5)
Check "the window comes up" (WaitFor 20 { Traced "window-shown" })
Say "window shown $($clock.ElapsedMilliseconds) ms after the launch, by this script's clock"
Check "the new tab page loads" (WaitFor 30 { Traced "load-finished.*newtab" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
$dpi = [Native]::GetDpiForWindow($script:h); $s = $dpi / 96.0
Say "window handle $($script:h), dpi $dpi, title '$(Title)'"
Shot "01-newtab"
Memory "memory, new tab page only:"

# ----- the program's face: its icon, and what it says about itself -----
# How much of a picture is the red of our icon's glasses (the owner's logo,
# from preview 4 on), and how much the white of its eyes: red, white and
# all pixels. Transparent pixels count as neither.
function IconColours($picture) {
    $red = 0; $white = 0
    foreach ($y in 0..($picture.Height - 1)) {
        foreach ($x in 0..($picture.Width - 1)) {
            $c = $picture.GetPixel($x, $y)
            if ($c.A -lt 128) { continue }
            if ($c.R -gt 170 -and $c.G -lt 110 -and $c.B -lt 110) { $red++ }
            if ($c.R -gt 200 -and $c.G -gt 200 -and $c.B -gt 200) { $white++ }
        }
    }
    @($red, $white, ($picture.Width * $picture.Height))
}
# Saves an icon as out\<name>.png and says whether it is ours: red glasses
# with white eyes (at 32 pixels, a tenth of it red and a fourteenth white).
function OurIcon($icon, $name) {
    if (-not $icon) { Say "note: ${name}: no icon"; return $false }
    try {
        $picture = $icon.ToBitmap()
        $picture.Save((Join-Path $PWD "out\$name.png"))
        $c = IconColours $picture
        Say "note: ${name}: $($picture.Width) x $($picture.Height), $($c[0]) red and $($c[1]) white pixels of $($c[2])"
        ($c[0] * 100 -ge $c[2] * 6) -and ($c[1] * 100 -ge $c[2] * 3)
    } catch { Say "note: ${name}: $_"; $false }
}
$file = (Resolve-Path $exe).Path
Say "note: the exe carries $([Native]::IconsIn($file)) icon(s)"
Check "the exe shows our icon" (OurIcon ([System.Drawing.Icon]::ExtractAssociatedIcon($file)) "icon-exe")
$small = [Native]::WindowIcon($script:h, 0); $large = [Native]::WindowIcon($script:h, 1)
Check "the window shows it too, in lists of windows" (($small -ne [IntPtr]::Zero) -and (OurIcon ([System.Drawing.Icon]::FromHandle($small)) "icon-window-small"))
Check "... and on the taskbar" (($large -ne [IntPtr]::Zero) -and (OurIcon ([System.Drawing.Icon]::FromHandle($large)) "icon-window-large"))
$about = (Get-Item $exe).VersionInfo
Check "the exe says what it is" ($about.FileDescription -eq "SKANPro" -and $about.ProductName -eq "SKANPro" -and $about.ProductVersion -match '^\d+\.\d+\.\d+') "description '$($about.FileDescription)', product '$($about.ProductName)', version '$($about.ProductVersion)'"
# The manifest lies in the exe as the text it is.
$inside = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($file))
Check "... and carries its manifest, with the version filled in" ($inside.Contains('name="SKANPro" version="' + $about.ProductVersion + '.0"') -and $inside.Contains("PerMonitorV2") -and $inside.Contains("SegmentHeap"))
# Microsoft's C and C++ runtime libraries are no part of Windows: a person's
# computer has them only if some other program brought them along, and
# without them a program that asks for them does not start at all. Ours
# has to carry what it needs of them. (The names of the libraries that a
# program asks Windows for lie in it as text.)
$runtime = @([regex]::Matches($inside, '(?i)\b(vcruntime|msvcp|concrt|vcomp)[0-9a-z_]*\.dll') | ForEach-Object { $_.Value.ToLower() } | Sort-Object -Unique)
Check "the program starts on a computer that has nothing but Windows (it asks for no runtime libraries)" ($runtime.Count -eq 0) "it asks for: $($runtime -join ', ')"
# Windows hands its current controls only to a program whose manifest asks.
try {
    $controls = @($script:p.Modules | Where-Object { $_.ModuleName -eq "comctl32.dll" } | ForEach-Object { $_.FileName }) -join ", "
    Say "note: the system's controls (comctl32.dll) come from: '$controls'"
} catch { Say "note: could not list the program's libraries: $_" }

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
# A new tab's keyboard waits in the address bar until its page is there,
# then goes to the page's own search box (D-130), with what was typed
# meanwhile. ("newtab-typed": how many characters that box holds.)
Check "a new tab hands the keyboard to the search box on its page" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" -and (Traced "`tnewtab-keys`t") }) (State)
TypeText "ab"
Check "what is typed goes into that box, not into the address bar" (WaitFor 3 { (Last "newtab-typed") -eq "2" -and (Last "address") -eq "off" -and (& $InPage) }) "$(State) the box: $(Last 'newtab-typed')"
ClickPage
Check "a click elsewhere in the page leaves the keyboard with the page" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" }) (State)
TypeText "c"
Check "a letter typed anywhere on the new tab page goes on in its search box" (WaitFor 3 { (Last "newtab-typed") -eq "3" -and (Last "address") -eq "off" }) "$(State) the box: $(Last 'newtab-typed')"
Shot "01b-newtab-typed"
Ctrl "L"
Check "Ctrl+L inside a page takes it for the address bar, and types nothing there" (WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" }) (State)
$address = "$site/opener.html"
TypeText $address
Check "an address typed there arrives whole" (WaitFor 3 { (Last "address") -eq "on $($address.Length)" }) (State)
Press $Enter
Check "Enter loads it" (WaitFor 15 { (Title) -eq "Opener - SKANPro" }) (State)
Check "... and the page has the keyboard" (WaitFor 3 { & $InPage }) (State)
Shot "02-opener"
$handed = @(Lines "newtab-keys").Count
Ctrl "T"
Check "Ctrl+T inside a page opens a tab" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
Check "... whose search box takes the keyboard" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" -and @(Lines "newtab-keys").Count -gt $handed }) (State)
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

# ----- tabs that open behind the page -----
# The middle button, or Ctrl with a click, opens a link in a tab behind the
# page; Shift with either brings that tab to the front. The engine does not
# say which button or keys a window was asked for with, so the browser goes
# by what Windows tells the window around a page when a button goes down
# over it ("press" in the trace: the button, Ctrl, Shift) and never by what
# the page says (DECISIONS.md, D-062).
$pressedBefore = @(Lines "press").Count
PageClick 3 "middle"
Check "a link clicked with the middle button opens its tab behind the page" (WaitFor 10 { (Tabs) -eq "2 0" }) (State)
Check "... which stays in front and keeps the keyboard" ((Title) -like "Opener*" -and (& $InPage)) (State)
Start-Sleep -Milliseconds 600
Shot "04b-behind"
PageClick 5 "left" @($Control)
Check "Ctrl with a click opens the next one behind as well" (WaitFor 10 { (Tabs) -eq "3 0" }) (State)
Ctrl "2"
Check "... in the order they were clicked: the first beside the page" (WaitFor 5 { (Title) -eq "Popup - SKANPro" }) (State)
Ctrl "3"
Check "... then the second" (WaitFor 5 { (Title) -eq "Other - SKANPro" }) (State)
CloseExtraTabs
Check "(both closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
PageClick 3 "left" @($Control, $Shift)
Check "Shift with them brings the tab to the front" (WaitFor 10 { (Tabs) -eq "2 1" -and (Title) -eq "Popup - SKANPro" }) (State)
CloseExtraTabs
Check "(closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
PageClick 0 "left" @($Control)
Check "a window that a script opens for a click with Ctrl goes behind too" (WaitFor 10 { (Tabs) -eq "2 0" }) (State)
Check "... and the two pages can talk all the same" (WaitFor 10 { (Title) -eq "Opener: message ?from=open from the popup: true - SKANPro" }) (State)
CloseExtraTabs
Check "(closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
# A plain link, which a click alone follows in place.
PageClick 4 "middle"
Check "a plain link clicked with the middle button opens in a tab behind the page" (WaitFor 10 { (Tabs) -eq "2 0" }) (State)
Check "... and the page stays where it was" ((Title) -like "Opener*") (State)
Ctrl "2"
Check "... with the link's page in the new tab" (WaitFor 8 { (Title) -eq "Plain - SKANPro" }) (State)
CloseExtraTabs
Check "(closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
# (Had the engine followed the link in place, the next click would land on
# the wrong page.)
if ((Title) -notlike "Opener*") { Go "$site/opener.html"; [void](WaitFor 10 { (Title) -eq "Opener - SKANPro" }) }
PageClick 4 "left" @($Control)
Check "... and so with Ctrl and a click" (WaitFor 10 { (Tabs) -eq "2 0" -and (Title) -like "Opener*" }) (State)
CloseExtraTabs
Check "(closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
# What the browser was told on the way. Six clicks were made over a page:
# each is one line, with the button and the keys held.
$pressed = @(@(Lines "press") | Select-Object -Skip $pressedBefore)
$expected = "press Middle false false", "press Left true false", "press Left true true", "press Left true false", "press Middle false false", "press Left true false"
Check "the browser's window was told of every button that went down over a page, and of the keys held with it" (($pressed -join "; ") -eq ($expected -join "; ")) "told: $($pressed -join '; ')"
Say "note: what the browser made of each window that was asked for (who asked, where the tab goes, ms since the button went down): $(@(Lines 'window-asked') -join '; ')"
# ----- sound that nobody clicked for -----
# A page that starts sound when it opens, the way a video site starts its
# video. The engine lets a site do that once it has seen people play things
# there, or when the site is on a list of its own, which it has not always
# read yet when it has just started: YouTube's video then stood still on a
# person's computer. So the browser names YouTube to the engine (web.rs,
# SOUND_SITES), and this start named one of the test sites the same way.
# The page asks twice: with its first script, and a quarter of a second
# later.
Go "$site/sound.html"
[void](WaitFor 12 { (Title) -like "Sound on 127.0.0.1: *" })
Check "a page nobody clicked on may not start sound" ((Title) -eq "Sound on 127.0.0.1: refused, later refused - SKANPro") "title '$(Title)' $(State)"
Go "$site5/sound.html"
[void](WaitFor 12 { (Title) -like "Sound on 127.0.0.5: *" })
# (The first of the two askings is not judged. In a tab that came from
# another site the engine's word for the named site takes hold a few
# thousandths of a second after the document began, so a sound started
# with the document's very first script is still refused there: measured,
# RESEARCH.md 10.5. A video site's player asks later than that. What the
# first asking got is written down.)
Check "... but on a site the browser has named to the engine it plays, a moment after the page began" ((Title) -like "Sound on 127.0.0.5: *, later plays - SKANPro") "title '$(Title)' $(State)"
Say "note: sound on the named site, with the page's first script and a quarter of a second later: '$(Title)'"
$named = @(Lines "sound-from")
Check "... and the engine took every site it was told: YouTube's three and the test's" ($named.Count -eq 4 -and @($named | Where-Object { $_ -notlike "* yes" }).Count -eq 0 -and ($named -contains "sound-from https://www.youtube.com yes") -and ($named -contains "sound-from $site5 yes")) "sound-from: $($named -join '; ')"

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
$engineBefore = EngineSaid $script:folder
$clock = [System.Diagnostics.Stopwatch]::StartNew()
Click $close[0] $close[1]
Check "our close button closes the browser" (WaitFor 8 { $script:p.HasExited }) (State)
$closing = $clock.ElapsedMilliseconds
$leftAfter = EngineSaid $script:folder
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
# Closing ends everything (D-140): by the time SKANPro's own process has
# gone, so have the engine's, and nothing of it runs on.
Check "... and when it has gone, none of its engine's processes is left" ($leftAfter -eq "") "left: $leftAfter; before the close: $engineBefore; the app said: $((Lines 'engine-ended') -join '; ')"
Say "note: the close took $closing ms to the end of SKANPro's process, by this script's clock (it looks every 200 ms); the app said: $((Lines 'engine-ended') -join '; ')"

# ===== 2. A second start, straight after: one new tab, plus a page from the command line =====
Launch "trace2" @("https://example.com")
Check "starts again" (WaitFor 20 { Traced "window-shown" })
Check "the address on the command line loads" (WaitFor 40 { Traced "load-finished`thttps://example.com" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
Check "the window is where it was, and as big" ((Rect) -eq $last) "was $last, is $(Rect)"
# The tabs of the last time do not come back by themselves (D-140)...
Check "the tab of the last time stays closed: only the page asked for is open" ((Tabs) -eq "1 0") (State)
# ... and the engine is this SKANPro's own: Windows' Task Manager counts an
# engine under the program that started it, and one left over from the
# SKANPro before is nobody's ("WebView2 Manager").
$main = @(EngineMain $script:folder)
Check "... and the engine is this SKANPro's own: its main process was started by this one" (($main.Count -eq 1) -and ($main[0].ParentProcessId -eq $script:p.Id)) "SKANPro $($script:p.Id); engine: $(EngineSaid $script:folder); the app said: $((Lines 'engine-process') -join '; ') / $((Lines 'engine-left-over') -join '; ')"
Note "second start"
Shot "11-second-start"
Memory "memory, example.com only:"
# What Windows' Task Manager makes of it, for a person to look at.
$tm = Start-Process taskmgr -PassThru -ErrorAction Ignore
Start-Sleep -Seconds 5
Shot "11-task-manager"
if ($tm) { Stop-Process -Id $tm.Id -Force -ErrorAction Ignore }
Start-Sleep -Seconds 1
# The tab of the last time waits behind "Reopen closed tab".
ClickPage
Ctrl "L"
[Native]::Press([byte[]]@(0x11, 0x10), [byte][char]'T'); Start-Sleep -Milliseconds 300
Check "... and Ctrl+Shift+T brings it back" (WaitFor 5 { (TabCount) -eq 2 }) (State)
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
# (The SKANPro before was ended by force a moment ago: its engine may still
# be on its way out, and this start waits for it, D-144.)
$leftOver = EngineSaid $script:folder
Launch "trace4" @("--window-size", "900x620", "$site/opener.html")
[void](WaitFor 30 { Traced "load-finished`t$site/opener.html" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
$main = @(EngineMain $script:folder)
Check "after a SKANPro ended by force, the next one still gets an engine of its own" (($main.Count -eq 1) -and ($main[0].ParentProcessId -eq $script:p.Id)) "left over at the start: $leftOver; SKANPro $($script:p.Id); engine: $(EngineSaid $script:folder); the app said: $((Lines 'engine-left-over') -join '; ')"
$gap = Gap; Click $gap[0] $gap[1]
ClickPage
[void](WaitFor 3 { & $InPage })
$tabs = Tabs
[void][Native]::Burst([byte[]]@(0x11), "t")
Check "Ctrl+T in one go, inside a page, opens a tab" (WaitFor 3 { (Tabs) -ne $tabs }) (State)
Check "... whose search box takes the keyboard" (WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" }) (State)
[void][Native]::Burst([byte[]]@(), "abc123:/.")
Check "nine characters in one go arrive whole there" (WaitFor 3 { (Last "newtab-typed") -eq "9" }) "$(State) the box: $(Last 'newtab-typed')"
# Letters typed while a new tab is being made (its view takes about 90 ms
# here) wait in its address bar, and go over to its search box with the
# keyboard once its page is there (D-130), not to the page left behind.
# Ctrl+T pressed inside a page goes through the engine before the app hears
# of it (some 6 to 28 ms in run 48358894009, trace `newtab-hold`); what is
# typed before that is the page's, as the engine has already handed it
# over. Letters 16 to 31 ms behind Ctrl+T (Start-Sleep 30 is that coarse:
# Windows sleeps in 15.6 ms ticks) raced it, and one of three was lost in
# the switch. So the letters go 60 ms behind, timed by native.cs to the
# millisecond: after the app has the keyboard, and inside the 90 to 135 ms
# the new tab's view takes to make, which is what this checks.
$tabs = Tabs; $handed = @(Lines "newtab-keys").Count
$behind = [Native]::BurstThen([byte[]]@(0x11), "t", 60, "xyz")
Check "letters typed while the new tab is made, after Ctrl+T inside a page, all reach its search box" (WaitFor 3 { ((Tabs) -ne $tabs) -and @(Lines "newtab-keys").Count -gt $handed -and (Last "newtab-typed") -eq "3" -and (Last "newtab-keys") -eq "3" -and (Last "address") -eq "off" -and (& $InPage) }) "$(State) the box: $(Last 'newtab-typed'); handed over from the address bar: $(Last 'newtab-keys'); typed $behind ms after Ctrl+T; view made in $(Last 'view-created') ms"
Ctrl "L"
[void](WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" })
$tabs = Tabs; $handed = @(Lines "newtab-keys").Count
[void][Native]::Burst([byte[]]@(0x11), "t")
[void][Native]::Burst([byte[]]@(), "uvw")
Check "Ctrl+T in one go, in the address bar, opens a tab" (WaitFor 3 { (Tabs) -ne $tabs }) (State)
Check "... and letters right behind it reach its search box" (WaitFor 3 { @(Lines "newtab-keys").Count -gt $handed -and (Last "newtab-typed") -eq "3" -and (Last "newtab-keys") -eq "3" -and (Last "address") -eq "off" -and (& $InPage) }) "$(State) the box: $(Last 'newtab-typed'); handed over from the address bar: $(Last 'newtab-keys')"
Ctrl "L"
[void](WaitFor 3 { (& $InBar) -and (Last "address") -eq "on 0" })
[void][Native]::Burst([byte[]]@(), "abc123:/.")
Check "nine characters in one go arrive whole in the address bar too" (WaitFor 3 { (Last "address") -eq "on 9" }) (State)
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
# A site's big icon, for its tile on the new tab page (D-131): the page
# names a 180 px apple-touch-icon, kept at 64 px. (On a site of its own,
# which no part before has visited.)
Go "http://localhost:8017/icons.html"
Check "a site's big icon is fetched and kept, 64 px square" (WaitFor 10 { Traced "`tsite-icon`t64x64$" }) "looked: $((Lines 'site-icon-look') -join '; '); kept: $((Lines 'site-icon') -join '; ')"
Ctrl "T"
Start-Sleep -Seconds 1
Shot "13b-newtab-big-icon"
# Alt+Space still brings up the window's own menu.
ClickPage
[Native]::Press([byte[]]@($Alt), 0x20)
Start-Sleep -Milliseconds 600
Note "after Alt+Space"
Shot "14-window-menu"
Press $Esc
Note "after Esc"
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

# ===== One SKANPro per profile =====
# Started again while it runs, the program opens no second browser: the one
# that runs gets what the new start was asked to open, as tabs, and comes
# to the front. (In a profile of its own, so that nothing else is touched.)
#
# Start the program once more on the profile in use; true if it handed over
# and left by itself.
function Again($name, $arguments) {
    $file = Join-Path $PWD "out\$name.txt"
    $all = @("--data-dir", $script:folder, "--trace", $file, "--no-updates") + $arguments
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $other = Start-Process -FilePath $exe -ArgumentList $all -PassThru -RedirectStandardError "out\$name.stderr.log"
    $left = $other.WaitForExit(15000)
    $took = $watch.ElapsedMilliseconds
    if (-not $left) { Stop-Process -Id $other.Id -Force }
    $said = @(Get-Content $file -ErrorAction Ignore | ForEach-Object { ($_ -split "`t", 2) -join " " }) -join "; "
    Say "note: start '$name': gone by itself: $left, after $took ms; its trace: $said"
    $left -and ($said -match "handed-over")
}
$script:folder = Join-Path $PWD "ci-data-again"
StartApp "again" @("--window-size", "900x620", "$site/opener.html")
[void](WaitFor 30 { (Title) -eq "Opener - SKANPro" })
$handed = Again "again1" @("$site/popup.html?one")
Check "started again with an address, the program hands it over and leaves" $handed
Check "... and the address opens as a tab of the browser that runs" (WaitFor 15 { (Title) -eq "Popup - SKANPro" -and (Tabs) -eq "2 1" }) (State)
$running = @(Get-Process skanpro -ErrorAction Ignore).Count
Check "... which is still the only one" ($running -eq 1) "$running running"
$handed = Again "again2" @("$site/popup.html?two", "$site/fullscreen.html")
Check "two addresses open two tabs, the last one in front" ($handed -and (WaitFor 15 { (Title) -like "Fullscreen*" -and (Tabs) -eq "4 3" })) (State)
Shot "14b-handed-over"
[void][Native]::ShowWindow($script:h, 6)
[void](WaitFor 5 { [Native]::IsIconic($script:h) })
$handed = Again "again3" @()
Check "started again with nothing to open, it brings the minimised browser back" ($handed -and (WaitFor 5 { -not [Native]::IsIconic($script:h) })) (State)
Start-Sleep -Milliseconds 500
Check "... and opens nothing" ((Tabs) -eq "4 3") (State)
Say "note: the browser is in front after that: $([Native]::GetForegroundWindow() -eq $script:h)"
# Another profile is another browser.
$one = @($script:p, $script:trace, $script:folder)
$script:folder = Join-Path $PWD "ci-data-other"
Launch "again-other" @("--window-size", "700x500")
Check "a start on another profile is a browser of its own" (WaitFor 25 { Traced "window-shown" })
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
[void]$script:p.WaitForExit(5000)
$script:p = $one[0]; $script:trace = $one[1]; $script:folder = $one[2]
# Once the browser is closed, its profile is free for the next start.
$gap = Gap; Click $gap[0] $gap[1]
$close = Center (Part "close")
Click $close[0] $close[1]
Launch "again-next" @("--window-size", "900x620")
Check "a start right after the browser was closed is a browser again" (WaitFor 25 { Traced "window-shown" })
# Closing ended everything (D-140): the start is one new tab, and the four
# tabs of the last time wait behind "Reopen closed tab".
Check "... with one new tab, the tabs of the last time put away" (WaitFor 10 { (Tabs) -like "1 *" }) (State)
# The window is a new one (the clicks went to the old one's place before).
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
ClickPage
Ctrl "L"
[Native]::Press([byte[]]@(0x11, 0x10), [byte][char]'T'); Start-Sleep -Milliseconds 300
Check "... which Ctrl+Shift+T brings back" (WaitFor 5 { (TabCount) -eq 2 }) (State)
Say "--- that start, by the app's clock (ms) ---"
Startup "again-next.txt"
StopApp
$script:folder = $data

# ===== A site that serves its pages from its service worker's cache =====
# As Gmail does. WebView2 has left such a worker "starting" for ever after
# a restart of the program, and everything the page asked for hung
# (tools\ci\www\routed\index.html tells the story). The browser watches for
# that and stops the worker after three seconds; what the page asked for
# then arrives. One start installs the worker; the starts after it are the
# ones that count.
$script:folder = Join-Path $PWD "ci-data-routed"
# One start: to the page by way of a script on another site, as in the
# reports. Says what the page's title said in the end.
function Routed($name) {
    StartApp $name @("--window-size", "900x620", "$site2/routed-start.html")
    [void](WaitFor 45 { (Title) -like "Routed: installed*" -or (Title) -like "Routed: data*" -or (Title) -like "Routed: no*" })
    $title = Title
    Say "note: ${name}: '$title'; the watch on workers: $((Lines 'workers-watch') -join ', '); reports about workers: $(@(Lines 'workers').Count); workers stopped (ms starting, version, script): $((Lines 'worker-stopped') -join '; '); answers: $((Lines 'worker-stop') -join '; '); requests from workers seen: $(@(Lines 'worker-request').Count)"
    if (Traced "`tworker-stopped`t") { $script:stopped++ }
    # Closed the way a person closes it, so that the engine keeps the worker.
    $close = Center (Part "close")
    Click $close[0] $close[1]
    [void](WaitFor 8 { $script:p.HasExited })
    if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
    Start-Sleep -Seconds 2
    $title
}
$script:stopped = 0
$routed = @(Routed "routed1")[-1]
Check "a site installs a worker that serves its pages from a cache" ($routed -like "Routed: installed*") "'$routed'"
Check "the engine tells the browser about its service workers" (Traced "`tworkers-watch`ton") "the watch: $((Lines 'workers-watch') -join '; ')"
$routed = @(Routed "routed2")[-1]
Check "... and after a restart its page still gets what it asks for" ($routed -like "Routed: data arrived*") "'$routed'"
$routed = @(Routed "routed3")[-1]
Check "... and after another restart" ($routed -like "Routed: data arrived*") "'$routed'"
# A worker that had to be stopped is in Shield's log, for the person to see.
$shieldLog = Join-Path $script:folder "shield\log.jsonl"
if ($script:stopped -gt 0) {
    Check "a worker that hung and was stopped is noted in Shield's log" ((Test-Path $shieldLog) -and [bool](Select-String -Path $shieldLog -Pattern '"kind":"worker"' -Quiet)) "the log: $((Get-Content $shieldLog -ErrorAction Ignore) -join ' | ')"
} else {
    Say "note: no worker hung in these starts, so none was stopped"
}
$script:folder = $data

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

# ===== 6. Shield =====
# A profile of its own, with the filters the test page counts on as the
# person's own filters (tools\ci\shield-user.txt names them).
$script:folder = Join-Path $PWD "ci-data-shield"
New-Item -ItemType Directory -Force (Join-Path $script:folder "shield") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "shield-user.txt") (Join-Path $script:folder "shield\user.txt")
# The very first page of a fresh profile: when it sets off, the engine is
# still being built and the site has never been seen.
StartApp "shield1" @("--window-size", "900x620", "$site2/shield.html")
Check "Shield has its engine, from the lists that came with the program" (WaitFor 30 { Traced "shield-ready`t[\d.]+`t\d\d+`t0`$" }) "shield-ready: $((Lines 'shield-ready') -join '; ')"
[void](WaitFor 40 $ShieldSaid)
ShieldChecks "the first page of all" $Filtered
Say "note: the first page waited $((Lines 'shield-waited') -join ', ') ms for the engine ($((Lines 'shield-ready') -join '; ')); scripts given: $((Lines 'shield-script') -join '; ')"
$count = [int](((Last "blocked") -split " ")[1])
Check "what was kept out is counted for the tab" ($count -ge 4) "blocked: '$(Last 'blocked')'"
Check "... and the trace names each request that was kept out" ((Traced "kept-out`tblocked`t\S+/shield-blocked\.png") -and (Traced "kept-out`treplaced`t\S+/shield-standin\.js")) "kept-out: $((Lines 'kept-out') -join '; ')"
$badge = Part "shield"
Check "... and the count stands beside the shield" ($badge -and $badge[2] -gt 32) "the shield's part of the top bar: $($badge -join ' ')"
Shot "15-shield"
Memory "memory, the Shield test page:"
ShieldVisit "$site2/shield.html"
Check "a second visit is filtered the same" (ShieldIs $Filtered) (State)
ShieldVisit "$site3/shield.html"
Check "... and so is the first page of the next site in the same tab" (ShieldIs $Filtered) (State)
# By way of a redirect: the site the page ends at is one this tab has not
# been to.
ShieldVisit "$site2/go?to=$site4/shield.html"
Check "... and a page reached through a redirect" (ShieldIs $Filtered) (State)
# By a link in a page: of that journey the browser only hears when it has
# begun, and it ends on a site this tab has not been to.
Go "$site2/shield-opener.html"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
$before = Loads
PageButton 1
[void](WaitFor 20 { (Loads) -gt $before })
Start-Sleep -Milliseconds 500
[void](WaitFor 15 $ShieldSaid)
Check "... and a page reached by a link" (ShieldIs $Filtered) (State)
# In a window that a page opens: a view of its own, which has seen no site
# at all, and which the engine sends on its way itself.
Go "$site2/shield-opener.html"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
PageButton 0
[void](WaitFor 15 { (Tabs) -eq "2 1" })
[void](WaitFor 20 $ShieldSaid)
Check "... and a page in a window that a page opened (all but what its site's service worker asks for)" (((Tabs) -eq "2 1") -and (ShieldIs $FilteredPage)) (State)
CloseExtraTab
[void](WaitFor 5 { (Tabs) -eq "1 0" })
# What the person asks for by its address is never kept from loading, even
# where the filters would block it as a frame of some page.
Go "$site3/shield-blocked-frame.html"
Check "an address the person typed loads, though the filters block it as a frame" (WaitFor 15 { (Title) -eq "frame alone: start/hidden - SKANPro" }) (State)
Say "note: how the documents were told apart: $((Lines 'doc-request') -join '; ')"
# What waits for the engine to confirm a script (a frame's document, a
# journey the browser starts, a window a page opens) waits a quarter of a
# second at most. That limit is for an engine that never answers: here it
# must not be what lets anything go.
Check "nothing was let go before the engine had confirmed its script" (-not (Traced "`treleased`t[^`t]+`tlate`t")) "let go: $((Lines 'released') -join '; ')"
Say "note: the engine confirmed scripts after (ms): $((Lines 'shield-script-ready') -join ', '); what waited for that: $((Lines 'held') -join '; '); let go: $((Lines 'released') -join '; ')"
Say "note: scripts sent after a page: $((Lines 'shield-script-late') -join '; ')"
Say "note: what workers asked for: $((Lines 'worker-request') -join '; ')"
# Back to a page Shield kept something out of. The engine keeps no page
# whole on the way back (D-097: a page WebView2 gave back so could not say
# a word to the browser any more), so it asks the site afresh, Shield
# keeps the same out again and the count stands by the shield as before.
# (Where WebKit keeps pages whole, D-096 gives the count back; the Linux
# smoke test checks that.) www\bf-kept.html loads one picture that the
# filters keep out; its title would say "(kept)" if the engine kept it.
$before = @(Lines "blocked").Count
Go "$site2/bf-kept.html"
[void](WaitFor 15 { (Title) -eq "Kept: shown - SKANPro" })
[void](WaitFor 5 { @(Lines "blocked").Count -gt $before })
$keptOut = Last "blocked"
Go "$site2/bf-b.html"
[void](WaitFor 15 { (Title) -like "Back and forward: B*" })
Start-Sleep -Milliseconds 500
$before = @(Lines "blocked").Count
$back = Part "back"; if ($back) { $c = Center $back; Click $c[0] $c[1] }
Check "Back to a page Shield kept something out of: the page loads afresh and Shield counts it again (D-097)" (($keptOut -like "0 *") -and ($keptOut -ne "0 0") -and (WaitFor 5 { (Title) -eq "Kept: shown - SKANPro" }) -and (WaitFor 5 { (@(Lines "blocked").Count -gt $before) -and ((Last "blocked") -eq $keptOut) })) "kept out before: '$keptOut'; title '$(Title)'; counted since Back: $((@(Lines 'blocked') | Select-Object -Skip $before) -join '; '); page-kept: $((Lines 'page-kept') -join '; ')"
Check "... and the count stands beside the shield again" (WaitFor 3 { $b = Part "shield"; $b -and $b[2] -gt 32 }) "the shield's part of the top bar: $((Part 'shield') -join ' ')"
# What page.js says from a page reached by Back reaches the browser: a
# press in it says so (the message "focus", trace page-pressed).
Start-Sleep -Milliseconds 500
$pressed = @(Lines "page-pressed").Count
Click 450 ((TopHeight) + 150)
Check "... and what the page says reaches the browser (a press in it)" (WaitFor 3 { @(Lines "page-pressed").Count -gt $pressed }) "presses heard: $(@(Lines 'page-pressed').Count), before $pressed"
# A cookie box of a kind the consent engine knows, put in by the page's
# script a moment after it loads: answered "accept all" for the person, as
# he chose (D-143), and only the rule of that box brought into the page.
$before = @(Lines "consent-engine").Count
Go "$site2/consent.html"
Check "a cookie box is answered with 'accept all' by itself" (WaitFor 10 { (Title) -eq "Consent: accepted - SKANPro" }) "$(State); the app: engine $((Lines 'consent-engine') -join '; '), found $((Lines 'consent-found') -join '; '), done $((Lines 'consent-done') -join '; ')"
Check "... by the rule of that box alone, and the page said so" ((@(Lines "consent-engine").Count -eq $before + 1) -and ((Last "consent-engine") -like "1 *") -and (Traced "consent-done`tcookiebot.be`tok")) "engine: $((Lines 'consent-engine') -join '; '); done: $((Lines 'consent-done') -join '; ')"
Shot "15b-cookie-box-answered"
# A page without a box gets nothing of it.
$before = @(Lines "consent-engine").Count
ShieldVisit "$site3/shield.html"
Check "... and a page without one does not get the engine" (@(Lines "consent-engine").Count -eq $before) "engine: $((Lines 'consent-engine') -join '; ')"
# A box that lives in a frame of another site, as Sourcepoint's does on
# many big news sites: nothing in the page shows its marks, so the app
# knows the frame by its address and answers the box in there (D-148).
$before = @(Lines "consent-frame").Count
Go "$site2/consent-frame.html"
Check "a cookie box in a frame of another site (Sourcepoint's) is answered with 'accept all' too" (WaitFor 12 { (Title) -eq "Consent frame: accepted - SKANPro" }) "$(State); frames: $((Lines 'consent-frame') -join '; '); ran: $((Lines 'frame-script') -join '; ')"
Check "... with the engine brought into that frame alone" ((@(Lines "consent-frame").Count -eq $before + 1) -and ((Last "consent-frame") -like "127.0.0.5 *") -and ((Last "frame-script") -like "ran *")) "frames: $((Lines 'consent-frame') -join '; '); ran: $((Lines 'frame-script') -join '; ')"
Shot "15c-cookie-box-in-frame"
# A site whose own script piles up cookies until its server turns the page
# away, as nginx does past 8 KB (tools\ci\serve.py): SKANPro drops the
# biggest of the cookies the script set, loads the page again, and the
# sign-in (a cookie only the server sees) stays (D-145).
Go "$site4/cookies/signin"
Check "a page refused for its piled-up cookies loads again by itself" (WaitFor 15 { (Title) -eq "Cookies: fine, signed in - SKANPro" }) "$(State); refused: $((Lines 'refused') -join '; '); trimmed: $((Lines 'cookie-fix') -join '; ')"
Check "... with as few cookies dropped as it took, the sign-in kept" (((Lines 'refused') -contains "refused 400 says why") -and ((Last "cookie-fix") -match '^1 \d+ (\d+) ([1-9]\d*) 0$') -and ([int]$Matches[1] -le 4096)) "refused: $((Lines 'refused') -join '; '); trimmed: $((Lines 'cookie-fix') -join '; ')"
StopApp

# A tab's very first journey that ends somewhere else than it set off for.
# The script for the site it ends at can only be handed to the engine when
# the journey is under way, and the view has never shown anything.
StartApp "shield-hop" @("--window-size", "900x620", "$site2/go?to=$site5/shield.html")
[void](WaitFor 40 $ShieldSaid)
Check "the first page of a tab is filtered when a redirect led to it, a moment after its start" (ShieldIs $FilteredLate) (State)
Check "... with the script that the app sent after it" (Traced "`tshield-script-late`tran`t") "scripts sent after a page: $((Lines 'shield-script-late') -join '; ')"
# The same for a window that a page opens.
Go "$site2/shield-opener.html"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
$had = TabCount
PageButton 3
[void](WaitFor 15 { (TabCount) -eq ($had + 1) })
[void](WaitFor 20 $ShieldSaid)
Check "... and so is a page in a window that a page opened, when a redirect led to it (from its start; all but its service worker's requests)" (((TabCount) -eq ($had + 1)) -and (ShieldIs $FilteredPage)) (State)
if ((TabCount) -gt $had) { Ctrl "W" }
[void](WaitFor 5 { (TabCount) -eq $had })
# ... and for a window with no tie to the page that asked for it, which is
# how a link that wants a new tab opens one. (The engine starts such a
# window for the site it first sets off for, and afresh for the site the
# redirect leads to: the scriptlets are there from the page's start.)
Go "$site2/shield-opener.html"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
PageButton 4
[void](WaitFor 15 { (TabCount) -eq ($had + 1) })
[void](WaitFor 20 $ShieldSaid)
Check "... and in a window with no tie to the page that asked for it (the same)" (((TabCount) -eq ($had + 1)) -and (ShieldIs $FilteredPage)) (State)
if ((TabCount) -gt $had) { Ctrl "W" }
[void](WaitFor 5 { (TabCount) -eq $had })
# A new tab shows the browser's own page first. A journey from there starts
# the page afresh, and the engine gives a page that it starts afresh every
# script it has been handed, also one handed while the page was on its way.
Ctrl "T"
[void](WaitFor 10 { (TabCount) -eq ($had + 1) })
Start-Sleep -Seconds 1
ShieldVisit "$site3/go?to=$site4/shield.html"
Check "a new tab that a redirect sends on is filtered from the page's start" (((TabCount) -eq ($had + 1)) -and (ShieldIs $Filtered)) (State)
if ((TabCount) -gt $had) { Ctrl "W" }
[void](WaitFor 5 { (TabCount) -eq $had })
Say "note: journeys through a redirect: $((Lines 'nav-start') -join '; ')"
Say "note: ... scripts given: $((Lines 'shield-script') -join '; '); confirmed after (ms): $((Lines 'shield-script-ready') -join ', '); sent after a page: $((Lines 'shield-script-late') -join '; '); waited: $((Lines 'held') -join '; '); let go: $((Lines 'released') -join '; ')"
Say "note: what workers asked for: $((Lines 'worker-request') -join '; ')"
StopApp

# One site with several hosts (names that end in .localhost are this
# machine). A journey from one host to another stays inside the site, and
# between the pages of one site the engine may keep more than it does
# between sites.
$siteA = "http://a.shield.localhost:8017"; $siteB = "http://b.shield.localhost:8017"
StartApp "shield-hosts" @("--window-size", "900x620", "$siteA/go?to=$siteB/shield.html")
[void](WaitFor 40 $ShieldSaid)
Check "... and the first page of a tab when the redirect led to another host of the same site" (ShieldIs $FilteredLate) (State)
ShieldVisit "$siteA/shield.html"
Check "a page on another host of the site the tab is on is filtered" (ShieldIs $Filtered) (State)
# By a link, to a host of the site that this tab has not been to.
Go "$siteA/shield-opener.html"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
$before = Loads
PageButton 2
[void](WaitFor 20 { (Loads) -gt $before })
Start-Sleep -Milliseconds 500
[void](WaitFor 15 $ShieldSaid)
Check "... and so is one reached by a link from another host of its site, a moment after its start" (ShieldIs $FilteredLate) (State)
# From a new tab the same redirect starts the page afresh.
$had = TabCount
Ctrl "T"
[void](WaitFor 10 { (TabCount) -eq ($had + 1) })
Start-Sleep -Seconds 1
ShieldVisit "$siteA/go?to=$siteB/shield.html"
Check "a new tab that a redirect inside one site sends on is filtered from the page's start" (((TabCount) -eq ($had + 1)) -and (ShieldIs $Filtered)) (State)
if ((TabCount) -gt $had) { Ctrl "W" }
[void](WaitFor 5 { (TabCount) -eq $had })
Say "note: journeys inside one site: $((Lines 'nav-start') -join '; ')"
Say "note: ... scripts given: $((Lines 'shield-script') -join '; '); confirmed after (ms): $((Lines 'shield-script-ready') -join ', '); sent after a page: $((Lines 'shield-script-late') -join '; '); waited: $((Lines 'held') -join '; '); let go: $((Lines 'released') -join '; ')"
Say "note: what workers asked for: $((Lines 'worker-request') -join '; ')"
StopApp

# Paused on a site: nothing is done to its pages, their frames and their
# workers. As a frame of some other site's page it is filtered like the rest
# of that page.
Settings '{"shield":{"allowlist":["127.0.0.2"],"accept_cookies":false}}'
StartApp "shield2" @("--window-size", "900x620", "$site2/shield.html")
[void](WaitFor 40 $ShieldSaid)
Check "a paused site is left alone, its frames and its workers too" (ShieldIs $Untouched) (State)
$badge = Part "shield"
Check "... and nothing is counted there" ((Last "blocked") -eq "" -and $badge -and $badge[2] -le 32) "blocked: '$(Last 'blocked')', the shield's part of the top bar: $($badge -join ' ')"
Shot "16-shield-paused"
ShieldVisit "$site3/shield.html"
Check "... while other sites are filtered, also where they frame the paused one" (ShieldIs $Filtered) (State)
# For reading: the same on another site whose service worker dates from the
# run before, and on this one a second time.
ShieldVisit "$site4/shield.html"
Say "note: with a site paused, a third site: $(Title)"
ShieldVisit "$site3/shield.html"
Say "note: ... and the second site again: $(Title)"
# With the switch off (set above), the box stays for the person.
Go "$site3/consent.html"
Start-Sleep -Seconds 4
Check "with 'Answer cookie boxes' off, the box stays unanswered" ((Title) -eq "Consent: asked - SKANPro" -and @(Lines "consent-engine").Count -eq 0) "$(State); engine: $((Lines 'consent-engine') -join '; ')"
Go "$site3/consent-frame.html"
Start-Sleep -Seconds 3
Check "... and so does a box in a frame" ((Title) -eq "Consent frame: asked - SKANPro" -and @(Lines "consent-frame").Count -eq 0) "$(State); frames: $((Lines 'consent-frame') -join '; ')"
Say "note: what workers asked for in this run: $((Lines 'worker-request') -join '; ')"
Say "note: scripts in this run: confirmed after (ms) $((Lines 'shield-script-ready') -join ', '); waited: $((Lines 'held') -join '; '); let go: $((Lines 'released') -join '; ')"
StopApp

Settings '{"shield":{"enabled":false}}'
StartApp "shield3" @("--window-size", "900x620", "$site2/shield.html")
[void](WaitFor 40 $ShieldSaid)
Check "with Shield turned off nothing is touched" (ShieldIs $Untouched) (State)
Check "... and no engine is built" (-not (Traced "shield-ready"))
StopApp

# Workers and views: which view the engine tells what a site's service
# worker asks for. Every view asks to be told, and the engine's makers say no
# more than that any of them "may" be. WebView2 158 tells one view of each
# request, the one whose page set the worker to work: also when another view
# started that worker, and when another view shows the same site. A view
# made for a window that a page opened is told nothing, not even after the
# person has sent it somewhere else (docs\RESEARCH.md, 9.2). Each visit
# below is judged by what the page found, and a note says which views were
# told of what (views are numbered in the order they were made; a name alone
# was kept out, "let through" says the other). A profile of its own, so
# that no site has a worker before its first visit here.
$script:folder = Join-Path $PWD "ci-data-views"
New-Item -ItemType Directory -Force (Join-Path $script:folder "shield") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "shield-user.txt") (Join-Path $script:folder "shield\user.txt")
# What workers have asked for since the app started, as the trace has it.
function WorkerAsks {
    Get-Content $script:trace -ErrorAction Ignore | ForEach-Object {
        $f = $_ -split "`t"
        if ($f[1] -eq "worker-request") { [pscustomobject]@{ Fate = $f[4]; Address = $f[5]; View = $f[7] } }
    }
}
$script:asksRead = 0
function ViewsNote($when) {
    $found = ShieldSays
    $asks = @(WorkerAsks)
    $new = @($asks | Select-Object -Skip $script:asksRead)
    $script:asksRead = $asks.Count
    $told = @($new | Group-Object View | ForEach-Object {
        $names = @($_.Group | ForEach-Object {
            $name = if ($_.Address -match '\?(\w+)=') { $Matches[1] } else { ($_.Address -split '/')[-1] }
            if ($_.Fate -eq 'kept out') { $name } else { "$name (let through)" }
        })
        "view $($_.Name) of $($names -join ', ')"
    }) -join "; "
    if (-not $told) { $told = "no view of anything" }
    $twice = @($new | Group-Object Address | Where-Object { $_.Count -gt 1 }).Count
    Say "note: workers and views: ${when}: the page says sw=$($found['sw']) sw2=$($found['sw2']) sw3=$($found['sw3']) early=$($found['early']), its worker had been running for $($found['swage']) ms (there before this visit: $($found['swold'])); the engine told $told; requests told more than once: $twice; tabs: $(Tabs)"
}
# One visit: the note, then the check.
function ViewsCheck($name, $expected, $when) {
    ViewsNote $when
    Check $name (ShieldIs $expected) (State)
}
StartApp "shield-views" @("--window-size", "900x620", "$site2/shield.html")
[void](WaitFor 40 $ShieldSaid)
ViewsCheck "what a site's service worker asks for is kept out in the first tab" $Filtered "view 1, the first tab, on a site new to the browser"
ShieldVisit "$site4/shield.html"
ViewsCheck "... and on the next site there" $Filtered "view 1 on a second new site, where it stays"
Ctrl "T"
[void](WaitFor 10 { (TabCount) -eq 2 })
Start-Sleep -Seconds 1
ShieldVisit "$site3/shield.html"
ViewsCheck "... and in a second tab" $Filtered "view 2, a second tab, on a site new to the browser"
ShieldVisit "$site2/shield.html"
ViewsCheck "... also there for a worker that the first tab started" $Filtered "view 2 on the site that view 1 has left, whose worker view 1 started"
ShieldVisit "$site4/shield.html"
ViewsCheck "... and with two tabs on one site" $Filtered "view 2 on the site that view 1 is showing"
# A window that a page opens (view 3), on a site new to the browser; then
# that view sent on by its address bar: to another new site, and to one whose
# worker view 2 started. Of the workers' requests such a view is told
# nothing, so they are not judged here: the notes say what became of them,
# and will show it when an engine tells this view too.
Go "$site2/shield-opener.html?to=127.0.0.6"
[void](WaitFor 15 { (Title) -eq "Shield opener - SKANPro" })
PageButton 0
[void](WaitFor 15 { (TabCount) -eq 3 })
[void](WaitFor 20 $ShieldSaid)
ViewsCheck "a window that a page opened is filtered, all but what its site's service worker asks for" $FilteredPage "view 3, a window that a page opened, on a site new to the browser"
ShieldVisit "$site7/shield.html"
ViewsCheck "... and so is the next site the person sends it to" $FilteredPage "view 3 sent on to another new site"
ShieldVisit "$site3/shield.html"
ViewsCheck "... and a site whose worker another tab started" $FilteredPage "view 3 on the site whose worker view 2 started"
if ((TabCount) -eq 3) { Ctrl "W" }
[void](WaitFor 5 { (TabCount) -eq 2 })
# The first tab goes: view 2 is the oldest view there is.
Ctrl "1"
[void](WaitFor 5 { (Tabs) -eq "2 0" })
Ctrl "W"
[void](WaitFor 5 { (Tabs) -eq "1 0" })
ShieldVisit "$site5/shield.html"
ViewsCheck "with the first tab closed, service workers are kept out in the tab that is left" $Filtered "view 2 alone, the first tab closed, on a site new to the browser"
ShieldVisit "$site2/shield.html"
ViewsCheck "... also one that dates from before" $Filtered "view 2 alone on a site whose worker dates from before"
Say "note: workers and views: the views made, in order: $((Lines 'view') -join ', '); the journeys (new or redirect, address, view): $((Lines 'nav-start') -join '; ')"
Say "note: ... all that workers asked for, as the engine told it (kinds, context, what became of it, address, from, view): $((Lines 'worker-request') -join '; ')"
StopApp
Say "note: pages whose scriptlets came after their start in this run, and by how much: $($script:lateStarts -join ', ')"
Say "note: a worker that the engine had just started again had its first request pass unseen $($script:unseen) times (a limit of the engine)"

# ===== 6b. The menus =====
# SKANPro draws its menus itself (D-089), in its window over the page where
# its panels go: a menu springs out of what opened it, and its rows dip
# under a press. What stands in a menu and what each line does is the same
# code as before (its own tests go through it). So each menu is read from
# two sides: what the app says it put up and where its rows are (the
# trace's "menu" and "menu-parts" lines), and what Windows has at those
# places (one of SKANPro's windows over the page). Rows are picked as a
# person picks them, with the mouse, and once with the keys.
#
# The words are the ones the program ships with, read from its Vietnamese
# texts: this file is plain ASCII and could not spell them.
$vi = Get-Content (Join-Path $PSScriptRoot "..\..\assets\locales\vi.json") -Raw -Encoding utf8 | ConvertFrom-Json
function Word($key) { "$($vi.$key)" }
function MainLines($reopen) {
    $again = Word "menu.reopen_tab"
    if (-not $reopen) { $again = "($again)" }
    # The page in front is a web page: its video can go into the mini
    # player (D-063), whether it has one or not, and the page can be
    # looked at for a video to download (D-120).
    $mini = Word "menu.mini_player"
    # (Extensions have a line of their own: this window runs them, D-079.)
    # The page can be pinned, and is not (D-093).
    @((Word "menu.new_tab"), (Word "menu.new_incognito"), $again, "-", (Word "menu.history"), (Word "menu.downloads"), (Word "menu.pin"), (Word "menu.pins_always"), (Word "menu.extensions"), (Word "menu.passwords"), "-", $mini, (Word "video.title"), "-", (Word "menu.shield"), (Word "menu.tasks"), (Word "menu.settings"), (Word "menu.feedback"), "-", (Word "menu.quit")) -join " | "
}
# Where a line is in the main menu, counted from 0 as ClickLine counts.
function MainAt($word) { [array]::IndexOf(@((MainLines $true) -split ' \| '), $word) }
function TabLines($others) {
    $rest = Word "tabmenu.close_others"
    if (-not $others) { $rest = "($rest)" }
    @((Word "tabmenu.reload"), (Word "tabmenu.duplicate"), "-", (Word "tabmenu.close"), $rest) -join " | "
}
# What the app last said it put up ("<which>: <its lines>"); how many menus
# it has put up and how many of them have gone; the lines of the menu that
# is up now ("" when none is).
function MenuSaid {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "menu" } | Select-Object -Last 1
    if ($line) { $f = $line -split "`t"; "$($f[2]): $($f[3])" } else { "" }
}
function MenusPut { @(Lines "menu").Count }
function MenusGone { @(Lines "menu-closed").Count }
function MenuUp {
    if ((MenusPut) -le (MenusGone)) { return "" }
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "menu" } | Select-Object -Last 1
    if ($line) { ($line -split "`t")[3] } else { "" }
}
# Where row $n of the menu up last is: x, y, width, height in the window's
# logical pixels, the rows counted from 0 with the rules among them. Only a
# row that can be picked has a place.
function MenuParts {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "menu-parts" } | Select-Object -Last 1
    if (-not $line) { return $null }
    ($line -split "`t", 3)[2] | ConvertFrom-Json
}
function MenuRow($n) { $parts = MenuParts; if ($parts) { $parts."row$n" } else { $null } }
# Where its rows are together: from the first one's top left corner to the
# last one's bottom right (the menu's body is 6 pixels bigger all round).
function MenuBox {
    $parts = MenuParts
    if (-not $parts) { return $null }
    $rects = @($parts.PSObject.Properties | ForEach-Object { , @($_.Value) })
    if ($rects.Count -eq 0) { return $null }
    $left = ($rects | ForEach-Object { $_[0] } | Measure-Object -Minimum).Minimum
    $top = ($rects | ForEach-Object { $_[1] } | Measure-Object -Minimum).Minimum
    $right = ($rects | ForEach-Object { $_[0] + $_[2] } | Measure-Object -Maximum).Maximum
    $bottom = ($rects | ForEach-Object { $_[1] + $_[3] } | Measure-Object -Maximum).Maximum
    @($left, $top, ($right - $left), ($bottom - $top))
}
# What Windows has at a point of the window (logical pixels).
function OnScreenAt($x, $y) { $at = ToScreen $x $y; [Native]::At($script:h, $at[0], $at[1]) }
# Row $n of the menu up is drawn where the app says, in a window over the page.
function MenuShown($n) {
    $r = MenuRow $n
    if (-not $r) { return $false }
    $c = Center $r
    (OnScreenAt $c[0] $c[1]) -eq "over the page"
}
# Where a tab's tile is in the dock (x, y, width, height in logical pixels,
# the tabs counted from 0) once the tabs have come to rest: the app says
# "moving" from the moment they have somewhere else to go, and where they
# are when they have arrived. Nothing, if the tab never came to rest there.
function TabRect($n) {
    $script:tiles = @()
    [void](WaitFor 8 {
        $script:tiles = @([regex]::Matches((Last "dock"), '\[(-?[\d.]+),(-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\]'))
        $script:tiles.Count -gt $n
    })
    if ($script:tiles.Count -le $n) { return $null }
    $g = $script:tiles[$n].Groups
    @([double]$g[1].Value, [double]$g[2].Value, [double]$g[3].Value, [double]$g[4].Value)
}
function RightClick($x, $y) { Hover $x $y; [Native]::RightDown(); Start-Sleep -Milliseconds 70; [Native]::RightUp(); Start-Sleep -Milliseconds 300 }
# Open a menu and wait until the app has it up: the main menu and the
# shield's by a click on their button in the top bar, a tab's by a right
# click on the tab. It springs out of what opened it: its rows are where
# they stay a moment later.
function OpenMenu($part) {
    $c = Center (Part $part)
    Click $c[0] $c[1]
    [void](WaitFor 3 { (MenuUp) -ne "" })
    Start-Sleep -Milliseconds 400
}
function OpenTabMenu($n) {
    $t = TabRect $n
    if (-not $t) { Say "note: tab $n never came to rest in the dock (the app last said: $(Last 'dock'))"; return }
    $c = Center $t
    RightClick $c[0] $c[1]
    [void](WaitFor 3 { (MenuUp) -ne "" })
    Start-Sleep -Milliseconds 400
}
# Click row $n of the menu that is up (the rows counted from 0, the rules
# among them). PickLine also waits until the app says the menu has gone.
function ClickLine($n) {
    $r = MenuRow $n
    if (-not $r) { Say "note: there was no row $n to click (the menu up: '$(MenuUp)')"; return }
    $c = Center $r
    Click $c[0] $c[1]
}
function PickLine($n) {
    $gone = MenusGone
    ClickLine $n
    [void](WaitFor 4 { (MenusGone) -gt $gone })
    Start-Sleep -Milliseconds 300
}
# What the app last counted as kept out of the tab at a place in the dock.
function Kept($tab) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { $f = $_ -split "`t"; $f[1] -eq "blocked" -and $f[2] -eq "$tab" } | Select-Object -Last 1
    if ($line) { [int](($line -split "`t")[3]) } else { 0 }
}
# Wait for shield.html to have loaded once more and to say what it found.
function ShieldAgain($loads) {
    [void](WaitFor 20 { (Loads) -gt $loads })
    Start-Sleep -Milliseconds 500
    [void](WaitFor 15 $ShieldSaid)
}
# A menu that is still up when it should be gone would swallow the keys
# that follow: said, and put away with a click beside it.
function NoMenuLeft($when) {
    if ((MenuUp) -eq "") { return }
    Say "note: a menu was still up ${when}: '$(MenuUp)'; put away with a click beside it"
    $beside = Gap; Click $beside[0] $beside[1]
    Start-Sleep -Milliseconds 500
}
$ArrowDown = 0x28

# A profile of its own, with the test filters: SKANFkinAD's panel is about
# what Shield does on the page in front.
$script:folder = Join-Path $PWD "ci-data-menus"
New-Item -ItemType Directory -Force (Join-Path $script:folder "shield") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "shield-user.txt") (Join-Path $script:folder "shield\user.txt")
StartApp "menus" @("--window-size", "900x620", "$site2/shield.html")
[void](WaitFor 40 $ShieldSaid)
$had = TabCount
$page = [int](((Tabs) -split " ")[1])

# ----- the main menu -----
$held = Keyboard
OpenMenu "menu"
Check "the menu button puts up the main menu, with nothing to reopen yet" ((MenuSaid) -eq "main: $(MainLines $false)") "the app says: '$(MenuSaid)'"
# (Its last line, Quit, counted from 0 as the rows are: rules count too.)
$lastLine = @((MainLines $false) -split ' \| ').Count - 1
Check "... drawn by SKANPro in its window over the page, where the app says its rows are" ((MenuShown 0) -and (MenuShown $lastLine)) "at its first row: '$(if (MenuRow 0) { $c = Center (MenuRow 0); OnScreenAt $c[0] $c[1] })'; its rows: $(Last 'menu-parts')"
Check "... the line that cannot be picked has no row to press" ($null -eq (MenuRow 2)) "its rows: $(Last 'menu-parts')"
Check "... and holds the keyboard, as menus do" (((Keyboard) -eq "the window itself") -and ((Last "keyboard") -eq "menu")) (State)
$b = Part "menu"; $m = MenuBox
Check "... under its button, their right edges in line" ($m -and ([math]::Abs($m[0] + $m[2] + 6 - ($b[0] + $b[2])) -le 8) -and ($m[1] - 6 -ge $b[1] + $b[3]) -and (($m[1] - 6 - ($b[1] + $b[3])) -le 12)) "its rows (x, y, width, height): $($m -join ' '); the button: $($b -join ' ')"
Shot "28-main-menu"
# A click on the menu's own button while it is up closes it, and does not
# open it again.
$put = MenusPut
$c = Center (Part "menu"); Click $c[0] $c[1]
Start-Sleep -Milliseconds 700
Check "a click on the button while its menu is up closes the menu, and does not open it again" (((MenuUp) -eq "") -and ((MenusPut) -eq $put) -and ((Last "menu-closed") -eq "-1")) "the menu up: '$(MenuUp)'; menus put up: $(MenusPut), before the click: $put; the last one ended with: '$(Last 'menu-closed')'"
Check "... and the keyboard is where it was" (WaitFor 3 { (Keyboard) -eq $held }) "before: $held; now: $(Keyboard)"
$put = MenusPut
$c = Center (Part "menu"); Click $c[0] $c[1]
Check "... and the click after that opens it" ((WaitFor 3 { (MenuUp) -ne "" }) -and ((MenusPut) -eq ($put + 1))) "the menu up: '$(MenuUp)'; menus put up: $(MenusPut), before the click: $put"
Start-Sleep -Milliseconds 400
$gone = MenusGone
Press $ArrowDown; Press $Enter
[void](WaitFor 4 { (MenusGone) -gt $gone })
Check "with the keys: Down and Enter pick the first line" ((Last "menu-closed") -eq "0") "the last menu ended with: '$(Last 'menu-closed')'"
Check "... which opens a tab" (WaitFor 5 { (Tabs) -eq "$($had + 1) $had" }) (State)
NoMenuLeft "after the main menu"

# ----- a tab's menu -----
OpenTabMenu $page
Check "a right click on a tab puts up that tab's menu" ((MenuSaid) -eq "tab ${page}: $(TabLines $true)") "the app says: '$(MenuSaid)'"
Check "... drawn by SKANPro over the page" (MenuShown 0) "its rows: $(Last 'menu-parts')"
Check "... without switching to that tab" ((Tabs) -eq "$($had + 1) $had") (State)
$t = TabRect $page; $m = MenuBox
if ($t -and $m) {
    Check "... above the tab, their left edges in line" (([math]::Abs($m[0] - 6 - $t[0]) -le 8) -and (($m[1] + $m[3] + 6) -le $t[1]) -and (($t[1] - $m[1] - $m[3] - 6) -le 12)) "its rows (x, y, width, height): $($m -join ' '); the tab: $($t -join ' ')"
} else {
    Check "... above the tab, their left edges in line" $false "the tab: '$($t -join ' ')'; its rows: '$($m -join ' ')'"
}
Shot "29-tab-menu"
PickLine 4
Check "its last line closes the other tabs" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
Check "... leaving the tab that was clicked" (WaitFor 5 $ShieldSaid) (State)
OpenTabMenu 0
Check "a lone tab has no others to close" ((MenuUp) -eq (TabLines $false)) "the menu up: '$(MenuUp)'"
# The greyed line has no row to press: a click where it is, just under
# "Close tab".
$close = MenuRow 3
if ($close) { $c = Center $close; Click $c[0] ($c[1] + $close[3]) }
Start-Sleep -Milliseconds 500
Say "note: after a click on the greyed line the menu up is: '$(MenuUp)'"
Check "... and a click on that line closes nothing" ((Tabs) -eq "1 0" -and -not $script:p.HasExited) (State)
if ((MenuUp) -eq "") { OpenTabMenu 0 }
$gone = MenusGone
Press $Esc
Check "Escape closes a menu and nothing happens" ((WaitFor 3 { (MenusGone) -gt $gone }) -and ((Last "menu-closed") -eq "-1") -and ((MenuUp) -eq "") -and ((Tabs) -eq "1 0")) "the last menu ended with: '$(Last 'menu-closed')'; the menu up: '$(MenuUp)' $(State)"
$loads = Loads
OpenTabMenu 0
PickLine 1
Check "Duplicate opens the same page in a tab beside it, in front" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
ShieldAgain $loads
Check "... a page of its own, filtered like the first (what its site's service worker asks for apart: another part looks at that)" (ShieldIs $FilteredPage) (State)
OpenTabMenu 1
Check "(the second tab's menu is the second tab's)" ((MenuSaid) -like "tab 1: *") "the app says: '$(MenuSaid)'"
PickLine 3
Check "Close tab closes the tab that was clicked" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
OpenMenu "menu"
Check "now the main menu can reopen a tab" ((MenuUp) -eq (MainLines $true)) "the menu up: '$(MenuUp)'"
PickLine 2
Check "... and does, where the tab was" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
NoMenuLeft "after the tabs' menus"
$gap = Gap; Click $gap[0] $gap[1]
Ctrl "W"
Check "(closed again)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)

# ----- SKANFkinAD's panel -----
# Where the dock floats over the page (D-064), the shield button opens a
# panel of its own over the page, not a menu. The app says what it holds
# and where its parts are ("panel open {json}"), in the window's logical
# pixels.
function PanelSaid {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "panel" } | Select-Object -Last 1
    if (-not $line) { return $null }
    $f = $line -split "`t", 4
    if ($f[2] -ne "open") { return $null }
    $f[3] | ConvertFrom-Json
}
function PanelsOpened { @(Lines "panel" | Where-Object { $_ -like "panel open*" }).Count }
function OpenPanel {
    $opened = PanelsOpened
    $c = Center (Part "shield"); Click $c[0] $c[1]
    [void](WaitFor 3 { (PanelsOpened) -gt $opened })
    Start-Sleep -Milliseconds 400
}
function PanelClick($name) {
    $said = PanelSaid
    if (-not $said -or -not $said.parts.$name) { Say "note: the panel has no part '$name' (the app last said: $(Last 'panel'))"; return }
    $c = Center $said.parts.$name; Click $c[0] $c[1]
}
function PanelClosed { (Last "panel") -eq "closed" }

[void](WaitFor 20 $ShieldSaid)
ClickPage
[void](WaitFor 3 $InPage)
# (What the tab that just closed had asked for has arrived by now.)
Start-Sleep -Seconds 2
$count = Kept 0
OpenPanel
$said = PanelSaid
Check "the shield button opens SKANFkinAD's panel over the page" ($null -ne $said) "the app last said: '$(Last 'panel')'"
Check "... which says how much was kept out of the page, the number beside the shield" ($said -and $count -ge 1 -and $said.blocked -eq (Word "panel.blocked").Replace("{n}", "$count")) "the panel says: '$($said.blocked)'; kept out: $count"
Check "... that it is on for this site, with a switch to pause it" ($said -and $said.on -eq $true -and $said.site -eq "127.0.0.2" -and $said.parts.toggle) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
$sp = Part "shield"; $tg = if ($said) { $said.parts.toggle } else { $null }
Check "... and hangs under the shield button, inside the window" ($sp -and $tg -and $tg[1] -gt ($sp[1] + $sp[3]) -and ($tg[0] + $tg[2]) -le ($sp[0] + $sp[2] + 4)) "the shield button: $($sp -join ' '); the switch: $($tg -join ' ')"
Start-Sleep -Milliseconds 600
Shot "30-shield-panel"
$loads = Loads
PanelClick "toggle"
ShieldAgain $loads
Check "its switch pauses SKANFkinAD on the site: the page loads again and is left alone, at once" (ShieldIs $Untouched) (State)
$said = PanelSaid
Check "... the panel stays open and says so" ($said -and $said.on -eq $false -and $said.state -eq (Word "panel.off")) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
$badge = Part "shield"
Check "... with no count beside the shield" ($badge -and $badge[2] -le 32) "the shield's part of the top bar: $($badge -join ' ')"
$remembered = Join-Path $script:folder "settings.json"
Check "... and the browser remembers the pause" (WaitFor 10 { "$(Get-Content $remembered -Raw -ErrorAction Ignore)" -match '"allowlist"\s*:\s*\[\s*"127\.0\.0\.2"\s*\]' }) "settings.json: $(Get-Content $remembered -Raw -ErrorAction Ignore)"
Shot "30b-shield-panel-off"
$loads = Loads
PanelClick "toggle"
ShieldAgain $loads
Check "the switch again filters the page again, from its start" (ShieldIs $Filtered) (State)
$gap = Gap; Click $gap[0] $gap[1]
Check "a click beside the panel closes it" (WaitFor 3 { PanelClosed }) "the app last said: '$(Last 'panel')'"
OpenPanel
$c = Center (Part "shield"); Click $c[0] $c[1]
Start-Sleep -Milliseconds 500
Check "a click on the shield button while the panel is open closes it, and does not open it again" ((PanelClosed)) "the app last said: '$(Last 'panel')'"
# SKANFkinAD's settings and its log are inside the panel (D-102): its two
# lines turn the panel to them, and only its last line opens the page.
OpenPanel
PanelClick "settings"
[void](WaitFor 3 { (PanelSaid).view -eq "settings" })
$said = PanelSaid
Check "its settings line shows SKANFkinAD's settings inside the panel, with no page opened" ($said -and $said.view -eq "settings" -and $said.parts.'switch(0)' -and $said.parts.'info(0)' -and $said.parts.more -and ((Tabs) -eq "1 0")) "the panel: $($said | ConvertTo-Json -Compress -Depth 4); $(State)"
Check "... every one of them, with the groups of lists" ($said -and @($said.switches | Where-Object { "$($_[0])" -like "group:*" }).Count -eq 7) "the switches: $($said.switches | ConvertTo-Json -Compress -Depth 4)"
Start-Sleep -Milliseconds 500
Shot "31-shield-panel-settings"
PanelClick "info(0)"
[void](WaitFor 3 { (PanelSaid).explain -eq "info(0)" })
$said = PanelSaid
Check "... a setting's dot says what on and off do, there, and turns nothing" ($said -and $said.explain -eq "info(0)" -and $said.switches[0][1] -eq $true -and $said.on -eq $true) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
Start-Sleep -Milliseconds 400
Shot "31b-shield-panel-dot"
PanelClick "info(0)"
[void](WaitFor 3 { $null -eq (PanelSaid).explain })
PanelClick "back"
Check "... its back arrow shows the first face again" (WaitFor 3 { (PanelSaid).view -eq "main" }) "the app last said: '$(Last 'panel')'"
PanelClick "log"
[void](WaitFor 3 { (PanelSaid).view -eq "log" })
$said = PanelSaid
$logSwitch = if ($said) { "switch($(@($said.switches).Count - 1))" } else { "" }
Check "its log line shows the log inside the panel, with the switch that keeps it" ($said -and $said.view -eq "log" -and $said.parts.$logSwitch -and "$($said.switches[-1][0])" -eq "diagnostics") "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
Start-Sleep -Milliseconds 400
Shot "31c-shield-panel-log"
PanelClick $logSwitch
Check "... a press on that switch turns the log off, and the browser remembers" (WaitFor 10 { "$(Get-Content $remembered -Raw -ErrorAction Ignore)" -match '"diagnostics"\s*:\s*false' }) "settings.json: $(Get-Content $remembered -Raw -ErrorAction Ignore)"
[void](WaitFor 3 { (PanelSaid).switches[-1][1] -eq $false })
PanelClick $logSwitch
Check "... and a second press on again" (WaitFor 10 { "$(Get-Content $remembered -Raw -ErrorAction Ignore)" -match '"diagnostics"\s*:\s*true' }) "settings.json: $(Get-Content $remembered -Raw -ErrorAction Ignore)"
Check "... with the panel still open on the log" ((PanelSaid).view -eq "log") "the app last said: '$(Last 'panel')'"
PanelClick "back"
[void](WaitFor 3 { (PanelSaid).view -eq "main" })
PanelClick "settings"
[void](WaitFor 3 { (PanelSaid).view -eq "settings" })
PanelClick "more"
Check "the settings' last line opens the settings page in a tab, in front" (WaitFor 8 { ((Title) -eq "$(Word 'settings.title') - SKANPro") -and ((Tabs) -eq "2 1") }) (State)
Check "... and the panel has gone" (PanelClosed) "the app last said: '$(Last 'panel')'"
Start-Sleep -Seconds 1
Shot "31d-shield-settings"
OpenPanel
$said = PanelSaid
Check "on one of the browser's own pages the panel has no switch" ($said -and -not $said.parts.toggle -and $null -eq $said.site) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
$gap = Gap; Click $gap[0] $gap[1]
[void](WaitFor 3 { PanelClosed })
Ctrl "W"
Check "(the settings closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)

# ----- an address that is a file to keep, not a page -----
# The engine keeps the file and stays on the page it was on. So does the
# tab: its address, its name and what was kept out of the page are those of
# the page, not of a journey that led nowhere.
[void](WaitFor 20 $ShieldSaid)
$titled = Title; $badge = Part "shield"
$saved = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads\skanpro-download-test.txt"
Remove-Item $saved -ErrorAction Ignore
$loads = Loads
Go "$site/download"
Check "a file that a site offers for keeping lands in the person's Downloads folder" (WaitFor 10 { Test-Path $saved }) "the folder holds: $(@(Get-ChildItem (Split-Path $saved) -Name -ErrorAction Ignore) -join ', ')"
[void](WaitFor 10 { (Loads) -gt $loads })
Start-Sleep -Milliseconds 500
Check "... and the tab still shows the page it was on, under its name" (((Title) -eq $titled) -and ((Tabs) -eq "1 0")) "before: '$titled'; $(State)"
$after = Part "shield"
Check "... with what was kept out of that page still beside the shield" ($after -and $badge -and ($after[2] -eq $badge[2]) -and ($after[2] -gt 32)) "the shield's part of the top bar before: $($badge -join ' '); now: $($after -join ' ')"

# ----- the downloads (D-073) -----
# The browser follows the file itself: it says when one starts and when it
# is done, a button for them comes into the top bar, and its panel and the
# downloads page list them.
function DownloadsSaid {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "downloads-panel" } | Select-Object -Last 1
    if (-not $line) { return $null }
    ($line -split "`t", 4)[3] | ConvertFrom-Json
}
Check "... and the browser follows it: it started, and it is done" (WaitFor 5 { (Traced "`tdownload-started`t") -and (Traced "`tdownload-done`t") }) "the app said: $((Lines 'download-started') -join '; ') | $((Lines 'download-done') -join '; ') | $((Lines 'download-failed') -join '; ')"
$button = $null
[void](WaitFor 5 { $script:button = Part "downloads"; $script:button -and ($script:button[2] -gt 0) })
Check "... and a button for the downloads has come into the top bar" ($script:button -and ($script:button[2] -gt 0)) "the top bar's part 'downloads': $($script:button -join ' ')"
if ($script:button -and ($script:button[2] -gt 0)) {
    $opened = @(Lines "downloads-panel").Count
    $c = Center $script:button; Click $c[0] $c[1]
    Check "a click on it opens the downloads panel, with the file in it" ((WaitFor 5 { @(Lines "downloads-panel").Count -gt $opened }) -and ((DownloadsSaid).rows -ge 1)) "the app said: '$(Last 'downloads-panel')'"
    Start-Sleep -Milliseconds 600
    Shot "26b-downloads-panel"
    $said = DownloadsSaid
    if ($said -and $said.parts.showall) {
        $c = Center $said.parts.showall; Click $c[0] $c[1]
        Check "... and its last line opens the downloads page in a tab, in front" (WaitFor 8 { ((Title) -eq "$(Word 'downloads.title') - SKANPro") -and ((Tabs) -eq "2 1") }) "$(State); picked: $((Lines 'downloads-picked') -join '; ')"
        Start-Sleep -Seconds 1
        Shot "26c-downloads-page"
        CloseExtraTab
        [void](WaitFor 5 { (Tabs) -eq "1 0" })
    } else {
        Check "... and its last line opens the downloads page in a tab, in front" $false "the panel has no such line: '$(Last 'downloads-panel')'"
    }
}
Remove-Item $saved -ErrorAction Ignore

# ----- downloading a page's video (D-120) -----
# A page that plays a video, and whose player fetched an HLS playlist
# (tools/ci/www/video: 320x180 and 160x90, their sound apart): the top
# bar's video button comes, its panel lists the qualities, largest first,
# then the sound; the first one is downloaded, its pieces four at a time,
# and joined into one MP4 file in the Downloads folder.
function TracedJson($kind) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $kind } | Select-Object -Last 1
    if (-not $line) { return $null }
    try { ($line -split "`t", 3)[2] | ConvertFrom-Json } catch { $null }
}
$videoFile = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads\SKANPro video test (180p).mp4"
$videoWork = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads\.SKANPro video test (180p).skanpro"
Remove-Item $videoFile -ErrorAction Ignore
Remove-Item $videoWork -Recurse -Force -ErrorAction Ignore
Go "$site/video.html"
$script:vb = $null
Check "a page that plays a video gets the video button in the top bar" (WaitFor 15 { $script:vb = Part "video"; $script:vb -and ($script:vb[2] -gt 0) }) "the app said: $((Lines 'video-seen') -join '; '); top bar: '$(Last 'top')'"
if ($script:vb -and ($script:vb[2] -gt 0)) {
    Check "... seen in what the page fetched, as the engine tells of it" (Traced "`tvideo-seen`t0`thls") "the app said: $((Lines 'video-seen') -join '; ')"
    $c = Center $script:vb; Click $c[0] $c[1]
    Check "a click on it looks at the page and finds the video's qualities" (WaitFor 20 { Traced "`tvideo-found`t\d+`toffers" }) "the app said: $((Lines 'video-look') -join '; ') | $((Lines 'video-scanned') -join '; ') | $((Lines 'video-cookies') -join '; ') | $((Lines 'video-found') -join '; ')"
    $found = @()
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "video-found" } | Select-Object -Last 1
    if ($line) { try { $found = @(($line -split "`t", 5)[4] | ConvertFrom-Json) } catch { $found = @() } }
    $heights = @($found | ForEach-Object { $_[1] }) -join ","
    Check "... largest first, then the smaller, then the sound alone" (($heights -eq "180,90,0") -and $found[2][5]) "the app found: $line"
    Start-Sleep -Milliseconds 700
    Shot "26v-video-panel"
    $parts = TracedJson "video-panel"
    if ($parts -and $parts.'pick(0)') {
        $c = Center $parts.'pick(0)'; Click $c[0] $c[1]
        Check "picking the first downloads it, beside the other downloads" (WaitFor 30 { (Traced "`tvideo-started`t") -and (Test-Path $videoFile) }) "the app said: $((Lines 'video-picked') -join '; ') | $((Lines 'video-started') -join '; ') | $((Lines 'download-done') -join '; ') | $((Lines 'download-failed') -join '; ') | $((Lines 'video-failed') -join '; ')"
        Start-Sleep -Milliseconds 500
        $bytes = if (Test-Path $videoFile) { [System.IO.File]::ReadAllBytes($videoFile) } else { [byte[]]@() }
        $head = if ($bytes.Length -gt 8) { [System.Text.Encoding]::ASCII.GetString($bytes, 4, 4) } else { "" }
        $text = [System.Text.Encoding]::ASCII.GetString($bytes)
        Check "... as one MP4 file, its pictures and its sound in it" (($head -eq "ftyp") -and $text.Contains("moov") -and $text.Contains("avc1") -and $text.Contains("mp4a") -and ($bytes.Length -gt 60000)) "the file: $($bytes.Length) bytes, starting '$head'"
        Check "... and nothing of the pieces is left beside it" (-not (Test-Path $videoWork)) "left: $videoWork"
        Shot "26w-video-downloaded"
    } else {
        Check "picking the first downloads it, beside the other downloads" $false "the panel has no such row: '$(Last 'video-panel')'"
    }
}
Remove-Item $videoFile -ErrorAction Ignore

# ----- Chrome's and Edge's keys for the browser's own pages, as panels (D-170, D-171) -----
# Ctrl+J and Ctrl+H open small panels beside the top bar, as Edge does, not
# tabs. They take the keyboard (the history panel's search box has it from
# the start); Escape, a press on the page or the same key again puts them
# away, and nothing needs an X.
function FlyoutSaid($kind) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $kind } | Select-Object -Last 1
    if (-not $line) { return $null }
    try { ($line -split "`t", 4)[3] | ConvertFrom-Json } catch { $null }
}
ClickPage
[void](WaitFor 3 $InPage)
$opened = @(Lines "downloads-panel").Count
Ctrl "J"
Check "Ctrl+J opens the downloads panel beside the top bar, not a tab" ((WaitFor 5 { @(Lines "downloads-panel").Count -gt $opened }) -and ((Tabs) -eq "1 0")) "$(State); the app said: '$(Last 'downloads-panel')'"
Start-Sleep -Milliseconds 600
Shot "26d-downloads-flyout"
Check "... with the keyboard, so that Escape reaches it" ((Last "keyboard") -eq "shell") (State)
Press 0x1B
Check "... and Escape puts it away, the keyboard back to the page" ((WaitFor 3 { PanelClosed }) -and (WaitFor 3 $InPage)) "$(State); panel: '$(Last 'panel')'"
$opened = @(Lines "downloads-panel").Count
Ctrl "J"
[void](WaitFor 5 { @(Lines "downloads-panel").Count -gt $opened })
ClickPage
Check "... and a press on the page puts it away too, without an X" ((WaitFor 3 { PanelClosed }) -and ((Tabs) -eq "1 0")) "$(State); panel: '$(Last 'panel')'"
[void](WaitFor 3 $InPage)
$opened = @(Lines "history-panel" | Where-Object { $_ -like "history-panel open*" }).Count
Ctrl "H"
Check "Ctrl+H opens the history panel beside the top bar, not a tab" ((WaitFor 5 { @(Lines "history-panel" | Where-Object { $_ -like "history-panel open*" }).Count -gt $opened }) -and ((Tabs) -eq "1 0")) "$(State); the app said: '$(Last 'history-panel')'"
$said = FlyoutSaid "history-panel"
Check "... with the pages seen so far, and its search box has the keyboard" ($said -and ($said.rows -ge 2) -and $said.parts.field -and ((Last "keyboard") -eq "shell")) "$(State); the app said: '$(Last 'history-panel')'"
Start-Sleep -Milliseconds 600
Shot "26e-history-flyout"
$typed = Keys "shell" "text"
TypeText "video test"
Check "typing goes into its search box and narrows the list" ((WaitFor 3 { (Keys "shell" "text") -gt $typed }) -and (WaitFor 3 { $l = Last "history-panel"; $l -like "list *" -and (FlyoutSaid "history-panel").rows -ge 1 })) "$(State); the app said: '$(Last 'history-panel')'"
Start-Sleep -Milliseconds 400
Shot "26f-history-search"
$loads = Loads
Press 0x0D
# (The page found is the one in front, loaded again: its title comes a
# moment after the load starts, the address standing in for it until then.)
Check "... and Enter opens the first page found in this tab" ((WaitFor 5 { Traced "`thistory-picked`trow0`tleft" }) -and (WaitFor 10 { (Loads) -gt $loads }) -and ((Tabs) -eq "1 0") -and (WaitFor 8 { (Title) -eq "SKANPro video test - SKANPro" })) "$(State); picked: $((Lines 'history-picked') -join '; ')"
Check "... and the panel has gone" (PanelClosed) "panel: '$(Last 'panel')'"
$opened = @(Lines "history-panel" | Where-Object { $_ -like "history-panel open*" }).Count
Ctrl "H"
[void](WaitFor 5 { @(Lines "history-panel" | Where-Object { $_ -like "history-panel open*" }).Count -gt $opened })
Start-Sleep -Milliseconds 500
$said = FlyoutSaid "history-panel"
if ($said -and $said.parts.showall) {
    $c = Center $said.parts.showall; Click $c[0] $c[1]
    Check "its last line opens the history page in a tab, in front" (WaitFor 8 { ((Title) -eq "$(Word 'history.title') - SKANPro") -and ((Tabs) -eq "2 1") }) "$(State); picked: $((Lines 'history-picked') -join '; ')"
} else {
    Check "its last line opens the history page in a tab, in front" $false "the panel has no such line: '$(Last 'history-panel')'"
}
Start-Sleep -Seconds 1
Shot "26d-history"
CloseExtraTab
[void](WaitFor 5 { (Tabs) -eq "1 0" })

# ----- an incognito window (D-074) -----
# SKANPro once more, as a program of its own, with a profile in a folder
# among the temporary files that goes when its window does.
function Incognito { @(Get-CimInstance Win32_Process -Filter "Name='skanpro.exe'" -ErrorAction Ignore | Where-Object { $_.CommandLine -like "*--incognito*" }) }
[Native]::Press([byte[]]@($Control, $Shift), [byte][char]'N'); Start-Sleep -Milliseconds 300
Check "Ctrl+Shift+N opens an incognito window" ((WaitFor 8 { Traced "`tincognito`tstarted" }) -and (WaitFor 10 { (Incognito).Count -eq 1 })) "the app said: '$(Last 'incognito')'; such programs running: $((Incognito).Count)"
$secret = $null
if ((Incognito).Count -eq 1) { $secret = Get-Process -Id (Incognito)[0].ProcessId -ErrorAction Ignore }
if ($secret) {
    [void](WaitFor 15 { $secret.Refresh(); ($secret.MainWindowHandle -ne [IntPtr]::Zero) -and $secret.MainWindowTitle })
    Check "... whose window says it is one" ($secret.MainWindowTitle -eq "SKANPro ($(Word 'window.incognito'))") "its window: '$($secret.MainWindowTitle)'"
    Start-Sleep -Seconds 2
    Shot "26e-incognito"
    $kept = @(Get-ChildItem ([System.IO.Path]::GetTempPath()) -Directory -Filter "SKANPro-incognito-$($secret.Id)-*" -ErrorAction Ignore)
    Check "... and keeps what it sees in a folder of its own among the temporary files" ($kept.Count -eq 1) "found: $(@($kept | ForEach-Object { $_.Name }) -join ', ')"
    [void]$secret.CloseMainWindow()
    $gone = WaitFor 20 { $secret.HasExited }
    Check "... which goes with its window" ($gone -and ($kept.Count -eq 1) -and -not (Test-Path $kept[0].FullName)) "the program ended: $gone; the folder still there: $(if ($kept.Count -eq 1) { Test-Path $kept[0].FullName } else { 'none was found' })"
    if (-not $gone) { Stop-Process -Id $secret.Id -Force -ErrorAction Ignore }
}
Check "... and the window it came from has kept its one tab" ((Tabs) -eq "1 0") (State)
$gap = Gap; Click $gap[0] $gap[1]

# ----- the dock steps aside (D-070) -----
# A long page with a chat's field fixed at its bottom middle, under the
# floating dock: reading on (the wheel turned down) or the field taking the
# keyboard tucks the dock away; scrolling back up or the pointer at the
# bottom edge brings it back.
Go "$site/long.html"
Check "(the long page, with a field at its bottom middle)" (WaitFor 10 { (Title) -like "Long*" }) (State)
Start-Sleep -Milliseconds 500
function DockSaid { "the app said: $((Lines 'dock-tuck') -join '; ')" }
Hover 450 300
[Native]::Wheel(-3); Start-Sleep -Milliseconds 300
Check "reading on (the wheel turned down) tucks the dock away" (WaitFor 3 { (Last "dock-tuck") -eq "tucked scroll" }) (DockSaid)
Start-Sleep -Milliseconds 600
Shot "26f-dock-tucked"
[Native]::Wheel(2); Start-Sleep -Milliseconds 300
Check "... and turning it back up brings the dock back" (WaitFor 3 { (Last "dock-tuck") -eq "shown scroll" }) (DockSaid)
ClickPage
Press 0x09
Check "the field at the bottom taking the keyboard tucks the dock away, so that the dock covers nothing of it" (WaitFor 3 { (Last "dock-tuck") -eq "tucked field" }) (DockSaid)
TypeText "hello"
Check "... and what is typed goes into the field" (WaitFor 3 { (Title) -eq "Long: typed 5 - SKANPro" }) (State)
Start-Sleep -Milliseconds 400
Shot "26g-dock-typing"
$c = [Native]::ClientRect($script:h); $s = [Native]::GetDpiForWindow($script:h) / 96.0
Hover 120 ([math]::Floor($c[3] / $s) - 2)
Check "the pointer at the bottom edge brings the dock up for a look" (WaitFor 3 { (Last "dock-tuck") -like "peek *" }) (DockSaid)
Hover 450 300
Check "... and it goes down again a moment after the pointer has left" (WaitFor 5 { (Last "dock-tuck") -eq "tucked peek over" }) (DockSaid)
StopApp
$script:folder = $data

# ----- a page's size (D-090) -----
# Ctrl and the wheel over a page make it bigger, as in every browser. The
# size then shows in the address bar; the site keeps it from page to page,
# through a reload and to the next start, while another site keeps its own;
# pressing the size in the address bar, or Ctrl+0, brings the default back.
# www\zoom.html says in its title how big the engine shows it (how many of
# the screen's pixels one of its own takes, times 100), so what is checked
# is what the page gets, not what the app believes. The app says what the
# engine reported ("zoom <tab> <percent> person|engine"), what it put on a
# view ("zoom-put <tab> <percent>", "zoom-view" for a new one) and what was
# asked of it ("zoom-asked in|out|reset <percent>").
$script:folder = Join-Path $PWD "ci-data-zoom"
StartApp "zoom" @("--window-size", "900x620", "$site/zoom.html")
$zoomBase = [Native]::GetDpiForWindow($script:h) / 96.0 * 100
# The page's size in percent, by its own title; -1 before it has said.
function PageSize { if ((Title) -match '^Zoom (\d+) - ') { [int][math]::Round([int]$Matches[1] * 100 / $zoomBase) } else { -1 } }
function ZoomSaid { "(page at $(PageSize) | engine: $((Lines 'zoom') -join '; ') | put: $((Lines 'zoom-put') -join '; ') | asked: $((Lines 'zoom-asked') -join '; ') | in the bar: $(Part 'zoom') | $(State))" }
# The page has come to a size and stays at it for a second.
function SettledAt($percent) { (WaitFor 6 { (PageSize) -eq $percent }) -and -not (WaitFor 1 { (PageSize) -ne $percent }) }
function NoSizeInBar { WaitFor 3 { $null -eq (Part "zoom") } }
function Visit($address) { $loads = Loads; Go $address; [void](WaitFor 10 { (Loads) -gt $loads }) }
function EngineSince($from) { @(Lines "zoom" | Select-Object -Skip $from) -join "; " }
function CtrlWheel($notches) {
    Hover 450 300
    [Native]::Hold($Control); Start-Sleep -Milliseconds 100
    [Native]::Wheel($notches); Start-Sleep -Milliseconds 400
    [Native]::Release($Control); Start-Sleep -Milliseconds 300
}
function CtrlKey($key) { [Native]::Press([byte[]]@($Control), $key); Start-Sleep -Milliseconds 300 }
$Plus = 0xBB; $Minus = 0xBD
Check "(a page that says how big it is shown: at 100 %, with no size in the address bar)" ((SettledAt 100) -and (NoSizeInBar)) (ZoomSaid)
CtrlWheel 1
Check "Ctrl and the wheel turned up over the page make it one step bigger: 110 %" (SettledAt 110) (ZoomSaid)
Check "... the app knows that the person did it" ((Last "zoom") -eq "0 110 person") (ZoomSaid)
Check "... and the size shows in the address bar" ($null -ne (Part "zoom")) (ZoomSaid)
Start-Sleep -Milliseconds 400
Shot "26h-zoom-in-the-bar"
# The wheel over that size steps it too. The window itself takes the
# keyboard first, so that the wheel is ours wherever Windows sends it.
$gap = Gap; Click $gap[0] $gap[1]
$z = Part "zoom"
if ($z) { $c = Center $z; Hover $c[0] $c[1]; [Native]::Wheel(1); Start-Sleep -Milliseconds 300 }
Check "the wheel turned up over the size in the address bar makes the page a step bigger: 125 %" (SettledAt 125) (ZoomSaid)
[Native]::Wheel(-1); Start-Sleep -Milliseconds 300
Check "... and turned down, a step smaller again: 110 %" (SettledAt 110) (ZoomSaid)
$from = @(Lines "zoom").Count
Visit "$site/zoom.html?2"
Check "another page of the same site comes at the size the person chose" (SettledAt 110) (ZoomSaid)
Say "note: what the engine said of the size while the page changed (nothing when it kept the size SKANPro made its own): $(EngineSince $from)"
$from = @(Lines "zoom").Count
$loads = Loads; Ctrl "R"; [void](WaitFor 10 { (Loads) -gt $loads })
Check "... and so does a page loaded again" (SettledAt 110) (ZoomSaid)
Say "note: what the engine said of the size at the reload: $(EngineSince $from)"
Visit "$site2/zoom.html"
Check "a page of another site comes at the default size, with no size in the address bar" ((SettledAt 100) -and (NoSizeInBar)) (ZoomSaid)
Visit "$site/zoom.html"
Check "... and back on the first site, its size comes back with it" ((SettledAt 110) -and ($null -ne (Part "zoom"))) (ZoomSaid)
$z = Part "zoom"
if ($z) { $c = Center $z; Click $c[0] $c[1] }
Check "pressing the size in the address bar brings the page back to 100 %" (SettledAt 100) (ZoomSaid)
Check "... the size leaves the address bar, which does not take the keyboard for it" ((NoSizeInBar) -and ((Last "address") -eq "off")) (ZoomSaid)
Check "... as the app says" ((Last "zoom-asked") -eq "reset 100") (ZoomSaid)
ClickPage
CtrlKey $Plus
Check "Ctrl and + in the page make it bigger: 110 %" (SettledAt 110) (ZoomSaid)
CtrlKey $Plus
Check "... once more: 125 %" (SettledAt 125) (ZoomSaid)
Ctrl "0"
Check "Ctrl+0 in the page brings it back to 100 %, and the size leaves the address bar" ((SettledAt 100) -and (NoSizeInBar)) (ZoomSaid)
# After a change of page the view's own size is the site's (the engine
# goes back to it under its own Ctrl+0): SKANPro's Ctrl+0 still goes to
# the default.
CtrlWheel 1
Visit "$site/zoom.html?3"
ClickPage
CtrlKey $Plus
Check "(a size the person chose, taken to another page of the site, and one step more: 125 %)" (SettledAt 125) (ZoomSaid)
Ctrl "0"
Check "... where Ctrl+0 brings the page to 100 % too, not to the site's size" ((SettledAt 100) -and (NoSizeInBar)) (ZoomSaid)
CtrlKey $Minus
Check "Ctrl and - make it smaller: 90 %" (SettledAt 90) (ZoomSaid)
Start-Sleep -Seconds 3
$kept = Get-Content (Join-Path $script:folder "zoom.json") -Raw -ErrorAction Ignore
Check "the site's size is written down a moment later" ($kept -like '*"127.0.0.1"*') "(zoom.json: $kept)"
StopApp
# The next start, with a default size of 125 % in the settings.
Settings '{"zoom":{"default":125}}'
StartApp "zoom-2" @("--window-size", "900x620", "$site/zoom.html")
Check "at the next start the site comes at the size kept for it (90 %)" ((SettledAt 90) -and ($null -ne (Part "zoom"))) (ZoomSaid)
Check "... from the start: its view was made at that size, and never showed 100 %" ((Traced "zoom-view\t\d+\t90") -and -not (Traced "zoom\t\d+\t100\t")) (ZoomSaid)
Visit "$site2/zoom.html"
Check "a site with no size of its own comes at the default size of the settings (125 %), and the address bar shows no size for it" ((SettledAt 125) -and (NoSizeInBar)) (ZoomSaid)
ClickPage
Ctrl "0"
Check "... where Ctrl+0 leaves it" (SettledAt 125) (ZoomSaid)
Shot "26i-zoom-default-125"

# ----- the top bar takes the page's colour (D-092) -----
# The top bar has no strip of its own: its ground takes the colour at the
# top of the page in front (page.js says it; the app traces "band <tab>
# <colour>" when the one in front changes), and its controls float on it in
# glass pills like the dock's. www\band.html has a green header that a
# press on the page turns dark (a class on its root, as dark mode switches
# do); SKANPro's own pages keep the theme's ground.
function BandSaid { "the app: $((Lines 'band') -join '; ') | the bar: $(BarColour)" }
Visit "$site/band.html"
Check "the top bar takes the colour at the top of the page" ((WaitFor 5 { (Last "band") -like "* #1e6b52" }) -and (WaitFor 3 { Near (BarColour) "#1E6B52" 3 })) (BandSaid)
Shot "26j-top-follows-page"
ClickPage
Check "... and follows it when the page changes it (its dark mode)" ((WaitFor 5 { (Last "band") -like "* #0f0f0f" }) -and (WaitFor 3 { Near (BarColour) "#0F0F0F" 3 })) (BandSaid)
Shot "26k-top-follows-dark"
Ctrl "T"
Check "... while SKANPro's own pages keep the theme's ground" (WaitFor 5 { $b = BarColour; -not (Near $b "#0F0F0F" 24) -and -not (Near $b "#1E6B52" 24) }) (BandSaid)
CloseExtraTab

# ----- pinned shortcuts in the top bar (D-093, D-160, D-161) -----
# Ctrl+D pins the page in front. The pins stand in a glass pill right
# beside the address bar, the newest nearest it (inside out), and stay
# there with the pointer anywhere. A press on the address bar makes it
# wide and pushes them aside, never under it. The star at the address
# bar's right end says whether the page is pinned, the pointer on it or
# not. Ctrl+Shift+B puts them out of sight until the pointer calls them
# out (the bar's empty stretch, the window's caption, which Windows tells
# only the frame about), and again brings them back for good. The app says
# "pin added|removed <at> <how many>", "pin-open <at> here|behind" and
# "pins-always on|off", never a page's address or title; the trace's "top"
# lines have the chips (pin0, pin1...) while they are out, and the star
# ("pin") while it shows.
function PinsSaid { "the app: $((Lines 'pin') -join '; ') | $((Lines 'pin-open') -join '; ') | $((Lines 'pins-always') -join '; ') | the chips: $(Part 'pin0') / $(Part 'pin1') | the address bar: $(Part 'field') | $(State)" }
function PinsOut { $null -ne (Part "pin0") }
# Every chip shown left of the address bar and right of the buttons.
function PinsBeside {
    $f = Part "field"; $r = Part "reload"
    foreach ($i in 0..1) {
        $c = Part "pin$i"
        if ($c -and (($c[0] + $c[2] -gt $f[0]) -or ($c[0] -lt $r[0] + $r[2]))) { return $false }
    }
    $true
}
Visit "$site/long.html"
Hover 450 400
Check "the star is in the address bar with the pointer away from it" (WaitFor 3 { $null -ne (Part "pin") }) (PinsSaid)
ClickPage
Ctrl "D"
Check "Ctrl+D in a page pins it" (WaitFor 3 { (Last "pin") -eq "added 0 1" }) (PinsSaid)
Check "... its shortcut stands beside the address bar and stays there" ((WaitFor 3 { PinsOut }) -and -not (WaitFor 4 { -not (PinsOut) })) (PinsSaid)
$chip = Part "pin0"; $field = Part "field"
Check "... right against the address bar, clear of the buttons" ($chip -and $field -and (PinsBeside) -and (($field[0] - $chip[0] - $chip[2]) -le 24)) (PinsSaid)
Visit "$site/zoom.html"
ClickPage
Ctrl "D"
Check "a second pin" (WaitFor 3 { (Last "pin") -eq "added 1 2" }) (PinsSaid)
[void](WaitFor 3 { $null -ne (Part "pin1") })
Start-Sleep -Milliseconds 600
$rest = @((Part "pin0"), (Part "pin1"))
Check "... the newest nearest the address bar, the older one further out" ($rest[0] -and $rest[1] -and ($rest[1][0] -gt $rest[0][0]) -and (PinsBeside)) (PinsSaid)
Shot "26l-pinned"
# In this 900 px window the wide address leaves no room for a chip (run
# 73): what fits stays, the newest first; here that is none, and they
# come back when it lets go. (In a window 1366 px wide about six fit.)
$f = Part "field"; Click ($f[0] + $f[2] / 2) ($f[1] + $f[3] / 2)
$pushedOk = (WaitFor 3 { (Last "address") -like "on *" })
foreach ($i in 1..8) { if (-not (PinsBeside)) { $pushedOk = $false }; Start-Sleep -Milliseconds 80 }
$wide = Part "field"
Check "a press on the address bar makes it wide and pushes the pins aside, never under it" ($pushedOk -and ($wide[2] -gt $f[2]) -and (PinsBeside)) "before: $($f -join ' '); $(PinsSaid)"
Check "... what still fits is the newest, and the star stays in it" (((-not (PinsOut)) -or ($null -ne (Part "pin1"))) -and ($null -ne (Part "pin"))) (PinsSaid)
Shot "26m-pins-pushed"
ClickPage
Check "... and when it lets go they come back where they were" (WaitFor 3 { $a = Part "pin0"; $b = Part "pin1"; $a -and $b -and ([math]::Abs($a[0] - $rest[0][0]) -le 1) -and ([math]::Abs($b[0] - $rest[1][0]) -le 1) }) "before: $($rest[0] -join ' ') / $($rest[1] -join ' '); $(PinsSaid)"
Visit "$site2/zoom.html"
$loads = Loads
$chip = Part "pin0"
if ($chip) { $c = Center $chip; Click $c[0] $c[1] }
Check "a press on one opens its page in the tab in front" ((WaitFor 5 { (Last "pin-open") -eq "0 here" }) -and (WaitFor 10 { ((Loads) -gt $loads) -and ((Last "load-finished") -like "*/long.html*") }) -and ((TabCount) -eq 1)) (PinsSaid)
Hover 450 400
[Native]::Press([byte[]]@($Control, $Shift), 0x42); Start-Sleep -Milliseconds 300
Check "Ctrl+Shift+B puts them out of sight" ((WaitFor 3 { (Last "pins-always") -eq "off" }) -and (WaitFor 4 { -not (PinsOut) })) (PinsSaid)
$gap = Gap
Hover $gap[0] $gap[1]
Check "... then the pointer in the top bar's empty stretch calls them out" (WaitFor 3 { PinsOut }) (PinsSaid)
Start-Sleep -Milliseconds 400
Shot "26n-pins-called"
Hover 450 400
Check "... and when the pointer leaves the bar they go back" (WaitFor 4 { -not (PinsOut) }) (PinsSaid)
[Native]::Press([byte[]]@($Control, $Shift), 0x42); Start-Sleep -Milliseconds 300
Check "Ctrl+Shift+B again brings them back for good" ((WaitFor 3 { (Last "pins-always") -eq "on" }) -and (WaitFor 3 { PinsOut }) -and -not (WaitFor 3 { -not (PinsOut) })) (PinsSaid)
Start-Sleep -Milliseconds 1500
$kept = Get-Content (Join-Path $script:folder "pins.json") -Raw -ErrorAction Ignore
Check "the pins are written down" (($kept -like "*long.html*") -and ($kept -like "*zoom.html*")) "(pins.json: $kept)"
ClickPage
Ctrl "D"
Check "Ctrl+D on a pinned page takes its pin away" (WaitFor 3 { (Last "pin") -eq "removed 0 1" }) (PinsSaid)
Visit "$site/zoom.html"
ClickPage
Ctrl "D"
Check "... and with none left, nothing stands beside the address bar" ((WaitFor 3 { (Last "pin") -eq "removed 0 0" }) -and (WaitFor 3 { -not (PinsOut) })) (PinsSaid)

# A pin of the site in front goes through the page's own link to it
# (D-200): www/spa.html changes pages itself, as YouTube does, and its
# title counts the times its document was loaded. The app says "pin-link
# taken" (the page took the click), "followed" (a plain link: the engine
# goes there) or "none" (no such link: the address is loaded as before),
# then "shown" or "late" (the page did not move: loaded after all); never
# an address.
function PressPin0 {
    $gap = Gap; Hover $gap[0] $gap[1]
    [void](WaitFor 3 { PinsOut })
    $chip = Part "pin0"
    if ($chip) { $c = Center $chip; Click $c[0] $c[1] }
}
Visit "$site/spa.html"
ClickPage
Ctrl "D"
[void](WaitFor 3 { (Last "pin") -eq "added 0 1" })
Visit "$site/spa.html?p=two"
$spaLoads = if ((Title) -match 'loads ([0-9]+)') { $Matches[1] } else { "?" }
$loads = Loads
PressPin0
Check "a pin of the site in front presses the page's own link to it (D-200)" (WaitFor 5 { (Last "pin-link") -eq "taken" }) (PinsSaid)
Check "... and the site shows the pinned page without loading its document again" ((WaitFor 5 { (Title) -like "SPA: home (loads $spaLoads)*" }) -and ((Loads) -eq $loads)) "title '$(Title)', pages loaded since: $((Loads) - $loads) | $(PinsSaid)"
Check "... nor does the app load it after all" ((WaitFor 5 { (Last "pin-link") -eq "shown" }) -and ((Loads) -eq $loads)) "the app: $((Lines 'pin-link') -join '; '); pages loaded since: $((Loads) - $loads)"
Visit "$site/bf-b.html"
PressPin0
Check "a pin of the site in front whose page has no link to it loads its address, as before" ((WaitFor 5 { (Last "pin-link") -eq "none" }) -and (WaitFor 10 { (Last "load-finished") -like "*/spa.html" })) "the app: $((Lines 'pin-link') -join '; ') | $(PinsSaid)"
ClickPage
Ctrl "D"
[void](WaitFor 3 { (Last "pin") -eq "removed 0 0" })

# ----- Back and Forward (D-097) -----
# The engine's back/forward cache stays off: a page WebView2 gave back
# whole could not say a word to the browser any more (D-201, withdrawn in
# D-097). Back and Forward load the page afresh, the app follows, and the
# page talks to the browser as any page does. www\bf-a.html and bf-b.html
# would say "(kept)" in their titles if the engine had kept them.
function DocsOf($like) { @(Lines "doc-request" | Where-Object { $_ -like $like }).Count }
function PressTop($name) { $part = Part $name; if ($part) { $c = Center $part; Click $c[0] $c[1] } }
Visit "$site/bf-a.html"
Visit "$site/bf-b.html"
$docsA = DocsOf "*/bf-a.html"; $docsB = DocsOf "*/bf-b.html"
PressTop "back"
Check "Back shows the page before, loaded afresh: the engine keeps no page whole (D-097)" (WaitFor 5 { (Title) -eq "Back and forward: A - SKANPro" }) "title '$(Title)'; documents asked for since: $((DocsOf '*/bf-a.html') - $docsA)"
Check "... and the app follows it there" (WaitFor 3 { (Last "load-finished") -like "*/bf-a.html" }) "last page loaded: $(Last 'load-finished')"
Start-Sleep -Milliseconds 300
$pressed = @(Lines "page-pressed").Count
ClickPage
Check "... and what the page says reaches the browser (a press in it)" (WaitFor 3 { @(Lines "page-pressed").Count -gt $pressed }) "presses heard: $(@(Lines 'page-pressed').Count), before $pressed"
[void](WaitFor 3 { Part "forward" })
PressTop "forward"
Check "... and Forward the page after, the same way" ((WaitFor 5 { (Title) -eq "Back and forward: B - SKANPro" }) -and (WaitFor 3 { (Last "load-finished") -like "*/bf-b.html" })) "title '$(Title)', documents asked for since: $((DocsOf '*/bf-b.html') - $docsB); last page loaded: $(Last 'load-finished')"

# ----- tabs dragged in the dock (D-162) -----
# The owner (2026-12-09): after two or three drags back and forth a tab
# no longer bounced and stayed stuck to the pointer. A tab picked up rises
# and follows the pointer; let go, it lands in its new place with a
# bounce. The app says "dock-drag start|drop <its place>" (the place after
# the drop), and "press-lost <button>" if it had to end a press whose
# release went elsewhere. After every drop the tiles come to rest and stay
# put while the pointer moves on: nothing sticks to it.
function DockSaid { "the app: $((Lines 'dock-drag') -join '; ') | lost: $((Lines 'press-lost') -join '; ') | the dock: $(Last 'dock') | $(State)" }
# Drag the tab at place $from to place $to and let go there; $shot takes a
# picture while it is held. Picked up, the tab in front folds into a tile
# and the pill closes up (run 73 aimed at where the tiles had been and let
# go a place off): so first a short pull to pick it up, then, once the
# others stand still in their places ("dock-held", the held tile null),
# on to the place it should go to.
function DragTab([int]$from, [int]$to, $shot = "") {
    $a = TabRect $from
    if (-not $a) { Say "note: the tabs never came to rest in the dock ($(Last 'dock'))"; return }
    $way = if ($to -gt $from) { 1 } else { -1 }
    $start = ToScreen ($a[0] + $a[2] / 2) ($a[1] + $a[3] / 2)
    [Native]::MoveTo($start[0], $start[1]); Start-Sleep -Milliseconds 200
    $held = @(Lines "dock-held").Count
    [Native]::Down(); Start-Sleep -Milliseconds 120
    foreach ($i in 1..4) { [Native]::MoveTo($start[0] + $way * 4 * $i, $start[1]); Start-Sleep -Milliseconds 25 }
    [void](WaitFor 3 { @(Lines "dock-held").Count -gt $held })
    Start-Sleep -Milliseconds 100
    $places = (Last "dock-held") | ConvertFrom-Json
    $b = if ($places) { $places[$to] } else { $null }
    if (-not $b) { Say "note: no place $to while a tab was held (the app last said: $(Last 'dock-held'))"; [Native]::Up(); return }
    # A tab takes a place once its middle has passed the middle of the
    # tile there: so half a place past that (run 83 let go on the middle
    # itself and stayed a place short).
    $end = ToScreen ($b[0] + $b[2] / 2 + $way * ($b[2] / 2 + 3)) ($b[1] + $b[3] / 2)
    $now = @(($start[0] + $way * 16), $start[1])
    foreach ($i in 1..16) { [Native]::MoveTo($now[0] + [int](($end[0] - $now[0]) * $i / 16), $now[1] + [int](($end[1] - $now[1]) * $i / 16)); Start-Sleep -Milliseconds 25 }
    Start-Sleep -Milliseconds 150
    if ($shot) { Shot $shot }
    [Native]::Up()
}
# The dock at rest, and still so (the same tiles) after the pointer has
# moved on over the page.
function DockStill {
    if (-not (TabRect 0)) { return $false }
    $was = Last "dock"
    Hover 450 300; Hover 300 320
    Start-Sleep -Milliseconds 500
    ((Last "dock") -eq $was) -and ($was -ne "moving")
}
foreach ($i in 1..3) { Ctrl "T"; Start-Sleep -Milliseconds 300 }
Check "four tabs to drag" (WaitFor 5 { (TabCount) -eq 4 }) (State)
$wrong = @()
$starts = @(Lines "dock-drag" | Where-Object { $_ -like "* start *" }).Count
foreach ($round in 1..3) {
    $drops = @(Lines "dock-drag" | Where-Object { $_ -like "* drop *" }).Count
    DragTab 0 2 $(if ($round -eq 3) { "26o-dock-drag-held" } else { "" })
    if (-not (WaitFor 3 { @(Lines "dock-drag" | Where-Object { $_ -like "* drop *" }).Count -gt $drops })) { $wrong += "round $round right: no drop" }
    elseif ((Last "dock-drag") -ne "drop 2") { $wrong += "round $round right: $(Last 'dock-drag')" }
    if (-not (DockStill)) { $wrong += "round $round right: not still ($(Last 'dock'))" }
    $drops = @(Lines "dock-drag" | Where-Object { $_ -like "* drop *" }).Count
    DragTab 2 0
    if (-not (WaitFor 3 { @(Lines "dock-drag" | Where-Object { $_ -like "* drop *" }).Count -gt $drops })) { $wrong += "round $round left: no drop" }
    elseif ((Last "dock-drag") -ne "drop 0") { $wrong += "round $round left: $(Last 'dock-drag')" }
    if (-not (DockStill)) { $wrong += "round $round left: not still ($(Last 'dock'))" }
}
Check "a tab dragged back and forth six times lands where it is let go every time" ($wrong.Count -eq 0) "$($wrong -join '; ') | $(DockSaid)"
Check "... and is picked up each time" ((@(Lines "dock-drag" | Where-Object { $_ -like "* start *" }).Count - $starts) -eq 6) (DockSaid)
Check "... and nothing sticks to the pointer afterwards" (DockStill) (DockSaid)
DragTab 0 3
Check "a tab can be dragged to the last place" ((WaitFor 3 { (Last "dock-drag") -eq "drop 3" }) -and (DockStill)) (DockSaid)
DragTab 3 0
[void](WaitFor 3 { (Last "dock-drag") -eq "drop 0" })
# Let go over the page, far above the dock: the release goes to the
# window that had the press (or, lost, the app ends the press itself).
# The tab in front, so that the press switches nothing.
$before = TabRect 0; $was = Last "dock"
if ($before) {
    $start = ToScreen ($before[0] + $before[2] / 2) ($before[1] + $before[3] / 2)
    [Native]::MoveTo($start[0], $start[1]); Start-Sleep -Milliseconds 200
    [Native]::Down(); Start-Sleep -Milliseconds 120
    foreach ($i in 1..12) { [Native]::MoveTo($start[0] + 3 * $i, $start[1] - 20 * $i); Start-Sleep -Milliseconds 25 }
    Start-Sleep -Milliseconds 150; [Native]::Up()
}
Check "a tab let go over the page goes back to its place and stays there" ((WaitFor 3 { (Last "dock") -eq $was }) -and (DockStill)) "before: $was | $(DockSaid)"
CloseExtraTabs
StopApp
$script:folder = $data

# ----- a page's right-click menu, and Google Lens (D-089) -----
# A right click on a page puts up SKANPro's own menu too. Its own lines for
# what was clicked come first (a link into a tab or a private window, a
# picture or the frame a video shows into Google Lens, the mini player for
# a video, selected words into a search), then the engine's own lines in
# the engine's words, in SKANPro's language (D-088); the engine waits until
# it hears what its menu came to. The app says which lines it put up by
# what they do and by the engine's names for them (copy, saveImageAs),
# never with anything of the page in them. www\menu.html has a picture that
# is a link, a word and a video where the clicks go (given here in the
# page's pixels: the page starts under the top bar).
function PageMenuAt($x, $y) {
    $put = MenusPut
    RightClick $x ($y + (TopHeight))
    [void](WaitFor 3 { ((MenusPut) -gt $put) -and ((MenuUp) -ne "") })
    Start-Sleep -Milliseconds 400
}
# Where a line is in the menu up, counted from 0 as ClickLine counts; -1
# when it has none.
function RowOf($word) { [array]::IndexOf(@((MenuUp) -split ' \| '), $word) }
# The trace lines of a kind without the kind: what they say.
function Told($kind) { @(Lines $kind | ForEach-Object { $_.Substring($kind.Length).TrimStart() }) }
function LensSaid { "the app: $((Told 'lens') -join '; ') | failed: $((Told 'lens-failed') -join '; ') | the engine said the menus were about: $((Told 'page-menu-target') -join '; ') | tabs: $(Tabs)" }
# The addresses pages began to load at since the $from'th, without what
# follows a '?' (Google's answer carries a session in it).
function LoadedSince($from) { @(Told "load-started" | Select-Object -Skip $from | ForEach-Object { ($_ -split '\?')[0] }) -join ", " }
# The pictures the browser has posted to Lens, by Lens's answers to the
# posts. The upload's address never starts loading as a page of its own:
# Lens answers 303 and the tab goes on to Google's page of results (run 43).
function LensPosts { @(Told "doc-response" | Where-Object { $_ -like "POST * document https://lens.google.com/v3/upload?*" }).Count }
# The engine's line for its own picture-in-picture window, by the names
# the engine gives it (the runtime spells it "pictureInPciture"), or
# SKANPro's own line for the mini player where the engine has none.
function PipRow { foreach ($name in "pictureInPciture", "pictureInPicture", "MiniPlayer") { $at = RowOf $name; if ($at -ge 0) { return $at } }; -1 }
function Started { @(Lines "load-started").Count }
# Close the tab in front and come back to the first one.
function BackToFirst($tabs) {
    Ctrl "W"
    [void](WaitFor 5 { (TabCount) -eq $tabs })
    Ctrl "1"
    [void](WaitFor 3 { (Tabs) -like "* 0" })
    Start-Sleep -Milliseconds 300
}

$script:folder = Join-Path $PWD "ci-data-pagemenu"
StartApp "pagemenu" @("--window-size", "900x620", "$site2/menu.html")
[void](WaitFor 15 { (Title) -like "Menu: ready*" })
Check "the engine tells pages that it speaks SKANPro's language (D-088)" ((Title) -like "Menu: ready vi*") (State)
$top = TopHeight
ClickPage
[void](WaitFor 3 $InPage)

# A picture that is a link.
PageMenuAt 200 130
Check "a right click on a picture that is a link puts up SKANPro's menu: the link into a tab or a private window, the picture into Google Lens, then the engine's lines" ((MenuSaid) -like "page: open-link-tab | open-link-incognito | lens | - | *saveImageAs*") "the app says: '$(MenuSaid)'"
$m = MenuBox
Check "... drawn by SKANPro over the page, where it was clicked" ((MenuShown 0) -and $m -and ([math]::Abs($m[0] - 6 - 200) -le 10) -and ($m[1] - 6 -le 130 + $top + 2) -and ($m[1] + $m[3] + 6 -ge 130 + $top - 2)) "its rows (x, y, width, height): $($m -join ' '); the click: 200 $(130 + $top); its rows: $(Last 'menu-parts')"
Check "... and holds the keyboard while it is up" (((Keyboard) -eq "the window itself") -and ((Last "keyboard") -eq "menu")) (State)
Shot "29b-page-menu"
$gone = MenusGone
Press $Esc
Check "Escape puts it away, and the engine hears that nothing was picked" ((WaitFor 3 { (MenusGone) -gt $gone }) -and ((Last "menu-closed") -eq "-1") -and ((Last "page-menu-done") -eq "-")) "the last menu ended with: '$(Last 'menu-closed')'; the engine was told: '$(Last 'page-menu-done')'"
Check "... and the page has the keyboard back" (WaitFor 3 $InPage) (State)

# Another right click while the menu is up: the menu for that place, in
# the first one's stead.
PageMenuAt 200 130
$put = MenusPut
RightClick 580 (130 + $top)
[void](WaitFor 3 { (MenusPut) -gt $put })
Start-Sleep -Milliseconds 400
Check "a right click elsewhere while a page's menu is up puts up the menu for that place in its stead" (((MenuSaid) -like "page: lens | *") -and (((MenusPut) - (MenusGone)) -eq 1) -and (MenuShown 0)) "the app says: '$(MenuSaid)'; menus put up: $(MenusPut), gone: $(MenusGone)"
Check "... a video's: the frame it shows into Google Lens, the mini player, and its download" ((MenuSaid) -match '^page: lens \| (MiniPlayer|pictureInPicture|pictureInPciture) \| download-video \| - \| ') "the app says: '$(MenuSaid)'"
$gone = MenusGone
Press $Esc
[void](WaitFor 3 { (MenusGone) -gt $gone })
NoMenuLeft "after the video's menu"

# The link, into a tab behind the page.
$loads = Started
PageMenuAt 200 130
PickLine (RowOf "open-link-tab")
Check "'Open link in new tab' opens the linked page in a tab behind this one" ((WaitFor 5 { (Tabs) -eq "2 0" }) -and (WaitFor 10 { (LoadedSince $loads) -like "*/long.html*" })) "$(State); loaded since: $(LoadedSince $loads)"

# The picture, into Google Lens: fetched again from its address, made no
# bigger than Lens needs (this one is 1920 x 1080), and posted by the
# browser itself as the first page of a tab beside the page, in front, as
# Chrome's own menu sends it (D-091).
$lens = @(Lines "lens").Count
$loads = Started
$posts = LensPosts
$finished = @(Lines "load-finished").Count
PageMenuAt 200 130
PickLine (RowOf "lens")
[void](WaitFor 15 { (LensPosts) -gt $posts })
# (Where the engine names no address with its menu, the page names the
# picture's: "named-by-page".)
$said = @(Told "lens" | Select-Object -Skip $lens | Where-Object { $_ -ne "named-by-page" })
Check "'Search image with Google Lens' takes the picture from its address, and the browser posts it" (($said.Count -ge 3) -and ($said[0] -eq "asked image") -and ($said[1] -like "ready image/jpeg *") -and ($said[2] -eq ($said[1] -replace '^ready', 'sent'))) (LensSaid)
Check "... in a tab of its own beside the page, in front" (((TabCount) -eq 3) -and ((Tabs) -ne "3 0")) (State)
Check "... which sends it to Google Lens, as Chrome's right-click menu does" ((LensPosts) -gt $posts) "Lens answered: $((Told 'doc-response' | Where-Object { $_ -like 'POST * https://lens.google.com/*' } | ForEach-Object { ($_ -split '\?')[0] }) -join '; '); loaded since: $(LoadedSince $loads)"
$answered = WaitFor 20 { @(Told "load-finished" | Select-Object -Skip $finished | Where-Object { $_ -like "https://*google.com/*" }).Count -ge 1 }
Start-Sleep -Seconds 2
Check "... and Google Lens answers with what it found, not with an error" ($answered -and ((Title) -notlike "Error *") -and ((Title) -notlike "*403*")) "the window says: '$(Title)'; what came back: $((Told 'doc-response') -join '; '); loaded since: $(LoadedSince $loads)"
Shot "29c-lens"
$posted = LensPosts
[Native]::Press([byte[]]@($Alt), 0x25); Start-Sleep -Seconds 2
Check "Back in Lens's tab never sends the picture a second time" ((LensPosts) -eq $posted) "loaded since: $(LoadedSince $loads)"
BackToFirst 2

# A word, selected with a double click: into a search, and the engine's
# own lines do what they say.
DoubleClick 70 (270 + $top)
PageMenuAt 70 270
Check "a right click on selected words puts up a search for them first, then the engine's lines" ((MenuSaid) -like "page: search-text | - | *copy*") "the app says: '$(MenuSaid)'"
$clip = $true
try { Set-Clipboard -Value "nothing yet" } catch { $clip = $false; Say "note: the clipboard could not be used here: $_" }
PickLine (RowOf "copy")
if ($clip) {
    Check "the engine's Copy copies the selected word" (WaitFor 3 { "$(Get-Clipboard -Raw)".Trim() -eq "morning" }) "the clipboard holds: '$(Get-Clipboard -Raw)'; the engine was told: '$(Last 'page-menu-done')'"
}
Check "... and the page has the keyboard back" (WaitFor 3 $InPage) (State)
$loads = Started
PageMenuAt 70 270
PickLine (RowOf "search-text")
Check "'Search Google for ...' searches the selected word in a new tab, in front" ((WaitFor 5 { ((TabCount) -eq 3) -and ((Tabs) -ne "3 0") }) -and (WaitFor 10 { @(Told "load-started" | Select-Object -Skip $loads | Where-Object { $_ -like "https://www.google.com/search?q=morning*" }).Count -ge 1 })) "$(State); loaded since: $(LoadedSince $loads)"
BackToFirst 2

# The frame a video shows, into Google Lens: cut out of a picture of what
# the page shows, where the page says the video is.
$lens = @(Lines "lens").Count
$loads = Started
$posts = LensPosts
PageMenuAt 580 130
PickLine (RowOf "lens")
[void](WaitFor 15 { @(Told "lens" | Select-Object -Skip $lens | Where-Object { $_ -like "sent *" }).Count -ge 1 })
$said = @(Told "lens" | Select-Object -Skip $lens)
Check "'Search this frame with Google Lens' cuts the video out of a picture of the page, and sends that" (($said.Count -ge 4) -and ($said[0] -eq "asked frame") -and ($said[1] -like "captured *") -and ($said[2] -like "ready image/jpeg *") -and ($said[3] -eq ($said[2] -replace '^ready', 'sent'))) (LensSaid)
Check "... to Google Lens, in a tab of its own" ((WaitFor 15 { (LensPosts) -gt $posts }) -and ((TabCount) -eq 3)) "$(State); loaded since: $(LoadedSince $loads)"
BackToFirst 2

# The mini player, for the video that was clicked: the engine's own line
# for it, in SKANPro's words.
$told = @(Lines "mini-told").Count
PageMenuAt 580 130
Check "the video's menu has one line for the mini player, not the engine's beside SKANPro's" (@((MenuUp) -split ' \| ' | Where-Object { $_ -in "pictureInPciture", "pictureInPicture", "MiniPlayer" }).Count -eq 1) "the app says: '$(MenuSaid)'"
PickLine (PipRow)
Check "'Mini player' puts the video that was clicked into the mini player" ((WaitFor 6 { (@(Lines "mini-told").Count -gt $told) -and ((Last "mini-told") -eq "0 in") }) -and (WaitFor 4 { MiniWindow })) "told: $((Lines 'mini-told') -join '; '); the engine's windows: $(EngineWindows)"
Shot "29d-page-menu-mini"
PageMenuAt 580 130
Check "... and then the video's menu has the engine's ticked line that brings it back" (((RowOf "pictureInPciture") -ge 0) -or ((RowOf "pictureInPicture") -ge 0)) "the app says: '$(MenuSaid)'"
PickLine (PipRow)
Check "... which does" ((WaitFor 6 { (Last "mini-told") -eq "0 out" }) -and (WaitFor 4 { -not (MiniWindow) })) "told: $((Lines 'mini-told') -join '; '); the engine's windows: $(EngineWindows)"

# The video's file, from its menu (D-120): the video panel opens over the
# page and looks at it, as the top bar's video button does.
$looks = @(Lines "video-look").Count
$found = @(Lines "video-found").Count
PageMenuAt 580 130
$row = RowOf "download-video"
Check "the video's menu has a line to download it" ($row -ge 0) "the app says: '$(MenuSaid)'"
if ($row -ge 0) {
    PickLine $row
    Check "... which looks at the page for its video, the video panel open over it" ((WaitFor 5 { @(Lines "video-look").Count -gt $looks }) -and (WaitFor 15 { @(Lines "video-found").Count -gt $found })) "the app said: $((Told 'video-look') -join '; ') | $((Told 'video-scanned') -join '; ') | $((Told 'video-found') -join '; ') | $((Told 'video-panel') -join '; ')"
    Start-Sleep -Milliseconds 500
    Shot "29e-page-menu-video"
    $beside = Gap; Click $beside[0] $beside[1]
    Start-Sleep -Milliseconds 500
}
NoMenuLeft "after a page's menus"
StopApp
$script:folder = $data

# ----- busy tabs out of sight nap, and wake before they are wanted (D-086) -----
# A tab out of sight whose page keeps the processor busy naps after five
# seconds: the engine freezes its page, which keeps everything and uses no
# processor. A quiet page stays awake: it costs next to nothing out of
# sight, and it may be waiting to ring or to show what comes. A napping tab
# wakes before it is wanted: when the pointer comes onto its tile in the
# dock, or when Ctrl goes down for Ctrl+Tab. And a page that would stop
# doing what the person counts on never naps: one that keeps a line open to
# its site (a chat), one that counts in its title (a timer), one that sends
# a file in pieces.
# The same ten tabs three times: with naps put off for an hour (as good as
# none), as shipped, and with quiet pages napping too (--nap-quiet, for
# measuring; there the chat, the timer and the file must stay awake by
# their own rules). Each time the engine's memory and processor time with
# nine tabs out of sight, and how long coming back to a tab takes, the same
# ways: Ctrl+3 with no warning, the pointer on a tile and a click, Ctrl+Tab
# with Ctrl held a moment as fingers do, Ctrl+2, and after half a minute
# Ctrl+5 and Ctrl+1 with no warning. (Ctrl+2's tab is not one with no
# warning: the Ctrl of Ctrl+3 woke it, as a neighbour of the first tab, and
# a tab woken ahead naps again only after half a minute. Ctrl+5's is.)
# The engine's processes: the private working set (what Task Manager
# shows) in MB, processor time used so far in ms, and the private memory
# committed in MB. A page that naps is asked to use less memory, and the
# engine may then only page some of it out: the working set falls, the
# committed memory does not. Both are noted, so that paging out is not
# taken for memory given back.
function EngineUse {
    $ids = @(Get-Process -ErrorAction Ignore | Where-Object { $_.ProcessName -match "^(skanpro|msedgewebview2)$" } | ForEach-Object { $_.Id })
    $set = 0.0
    foreach ($row in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -ErrorAction Ignore)) {
        if ($ids -contains [int]$row.IDProcess) { $set += [double]$row.WorkingSetPrivate }
    }
    $cpu = 0.0; $committed = 0.0
    foreach ($id in $ids) { $one = Get-Process -Id $id -ErrorAction Ignore; if ($one) { $cpu += $one.TotalProcessorTime.TotalMilliseconds; $committed += $one.PrivateMemorySize64 } }
    @([math]::Round($set / 1MB, 1), $cpu, [math]::Round($committed / 1MB, 1))
}
# Memory now, and processor time over the next ten seconds.
function UseOverTen {
    $a = EngineUse; Start-Sleep -Seconds 10; $b = EngineUse
    "$($b[0]) MB in memory ($($b[2]) MB committed), $([math]::Round($b[1] - $a[1])) ms of processor time in 10 s"
}
# The rounds a busy page's worker has done, by the title, while it is in front.
function BusyRounds { if ((Title) -match '^Busy (\d+)') { [int]$Matches[1] } else { -1 } }
# The chat page's longest wait between two messages, in seconds, by the
# title, while it is in front.
function ChatWait { if ((Title) -match '^Chat (\d+) ([\d.]+)') { [double]$Matches[2] } else { -1 } }
function LoadsOf($like) { @(Lines "load-started" | Where-Object { $_ -like $like }).Count }
function Back($index) { Last "tab-back" | Where-Object { $_ -like "$index *" } }
function BackLike($pattern) { @(Lines "tab-back" | Where-Object { $_ -like "tab-back $pattern" }).Count -ge 1 }
function FrozenAt($index) { @(Lines "tab-frozen" | Where-Object { $_ -like "tab-frozen $index *" }).Count }
function SaidOf($kind, $index) { (@(Lines $kind | Where-Object { $_ -like "$kind $index *" }) -join "; ") }
# The ticks the timer page has counted, by the title, while it is in front.
function TimerTicks { if ((Title) -match '^Timer (\d+) ') { [int]$Matches[1] } else { -1 } }
# The pieces of a file the upload page sent that reached the server.
function UploadParts { @(Get-Content "out\served.txt" -ErrorAction Ignore | Select-Object -Skip $script:uploadFrom | Where-Object { $_ -like "*POST /upload?part=*`t200*" }).Count }
# Ten tabs, the first in front: 0 a test page; 1 a busy page (a worker
# that works 30 ms in every 100); 2 a quiet page on another site; 3 and 4
# busy pages on two more sites; 5 and 6 two real sites; 7 a chat; 8 a timer
# that counts in its title; 9 a page sending a file in ten pieces over
# 20 s, on the first tab's site. Then the first in front for 20 s.
function NapTabs($label, $more) {
    $script:folder = Join-Path $PWD "ci-data-naps-$label"
    New-Item -ItemType Directory -Force $script:folder | Out-Null
    StartApp "naps-$label" (@("--window-size", "900x620") + $more + @("$site/long.html"))
    Check "(naps ${label}: a test page in the first tab)" (WaitFor 15 { (Title) -like "Long*" }) (State)
    foreach ($busySite in @($site4, $site3, $site2, $site5)) {
        Ctrl "T"
        if ($busySite -eq $site3) {
            Go "$site3/long.html"
            [void](WaitFor 15 { (Title) -like "Long*" })
        } else {
            Go "$busySite/busy.html"
            [void](WaitFor 15 { (BusyRounds) -ge 10 })
        }
    }
    Ctrl "T"; Go "https://en.wikipedia.org/wiki/Web_browser"
    [void](WaitFor 30 { @(Lines "load-finished" | Where-Object { $_ -like "*wikipedia*" }).Count -ge 1 })
    Ctrl "T"; Go "https://vnexpress.net"
    [void](WaitFor 30 { @(Lines "load-finished" | Where-Object { $_ -like "*vnexpress*" }).Count -ge 1 })
    Ctrl "T"; Go "$site6/chat.html"
    [void](WaitFor 15 { (Title) -like "Chat *" })
    Ctrl "T"; Go "$site7/timer.html"
    [void](WaitFor 15 { (TimerTicks) -ge 1 })
    $script:timerFrom = (Get-Date).AddSeconds(-(TimerTicks))
    $script:uploadFrom = @(Get-Content "out\served.txt" -ErrorAction Ignore).Count
    Ctrl "T"; Go "$site/upload.html"
    [void](WaitFor 15 { (Title) -like "Upload *" })
    Ctrl "1"
    [void](WaitFor 5 { (Tabs) -eq "10 0" })
    Start-Sleep -Seconds 20
}
# The ways back to a tab, the same in every round.
function SwitchAround($label) {
    $script:quietLoads = LoadsOf "*127.0.0.3*long.html*"; $script:busyLoads = LoadsOf "*busy.html*"
    Ctrl "3"
    [void](WaitFor 8 { Back 2 })
    $script:quietBack = Back 2
    $t = TabRect 3
    if ($t) {
        $c = Center $t
        Hover $c[0] $c[1]; Start-Sleep -Milliseconds 300; Click $c[0] $c[1]
        [void](WaitFor 8 { Back 3 })
    } else { Say "note: the tabs never came to rest in the dock ($(Last 'dock'))" }
    [Native]::Hold($Control); Start-Sleep -Milliseconds 150
    [Native]::Press([byte[]]@(), 0x09); Start-Sleep -Milliseconds 50
    [Native]::Release($Control); Start-Sleep -Milliseconds 300
    [void](WaitFor 8 { Back 4 })
    Ctrl "2"
    [void](WaitFor 8 { Back 1 })
    $script:busyBack = BusyRounds
    Start-Sleep -Seconds 35
    Ctrl "5"
    [void](WaitFor 8 { @(Lines "tab-back" | Where-Object { $_ -like "tab-back 4 *" }).Count -ge 2 })
    Ctrl "1"
    [void](WaitFor 8 { Back 0 })
    Say "note: coming back to a tab, naps ${label} (index, ms from the key or click to its page drawn, how it was): $((Lines 'tab-back') -join '; ')"
    Say "note: naps ${label}, the pages' share of one processor out of sight when they could nap (index, %): $((Lines 'tab-cpu') -join '; ')"
    Say "note: naps ${label}, napped: $((Lines 'tab-frozen') -join '; '); woken ahead: $((Lines 'tab-woken') -join '; '); kept awake: $((Lines 'tab-live') -join '; ')"
}
# After a round with naps: the busy page in tab 1 came back as it was, and
# goes on (it is brought to the front again to be read).
function BusyWentOn {
    Ctrl "2"
    Check "... and its page goes on where it was, not loaded again" (($script:busyBack -gt 10) -and (WaitFor 5 { (BusyRounds) -gt $script:busyBack }) -and ((LoadsOf "*busy.html*") -eq $script:busyLoads)) "rounds when it came back: $($script:busyBack), now: $(BusyRounds); loads since: $((LoadsOf '*busy.html*') - $script:busyLoads)"
}

NapTabs "off" @("--freeze-after", "3600")
foreach ($i in 1..3) { Say "note: naps off, nine tabs out of sight, sample ${i} of 3: $(UseOverTen)" }
SwitchAround "off"
Check "(naps off: no tab napped)" (@(Lines "tab-frozen").Count -eq 0) "frozen: $((Lines 'tab-frozen') -join '; ')"
# What the timer counts out of sight with no naps at all: Chromium's own
# rule for timers out of sight (RESEARCH 13.6), the measure for the round
# where every page may nap. (Ctrl+9 is the last tab, as in Chrome: the
# timer, the ninth, is Ctrl+8's neighbour.)
Ctrl "8"
[void](WaitFor 5 { (Title) -like "Chat *" })
[Native]::Press([byte[]]@(0x11), 0x09); Start-Sleep -Milliseconds 300
[void](WaitFor 5 { (TimerTicks) -ge 0 })
$script:timerOffTicks = TimerTicks
$script:timerOffOn = [math]::Round(((Get-Date) - $script:timerFrom).TotalSeconds)
Say "note: naps off: the timer out of sight counted $($script:timerOffTicks) in $($script:timerOffOn) s"
StopApp

NapTabs "busy" @()
Check "a busy tab out of sight naps within seconds" (@(Lines "tab-frozen" | Where-Object { $_ -eq "tab-frozen 1 yes" }).Count -ge 1) "its share: $(SaidOf 'tab-cpu' 1); napped: $((Lines 'tab-frozen') -join '; ')"
Check "... and a quiet one stays awake, looked at" (((FrozenAt 2) -eq 0) -and (@(Lines "tab-cpu" | Where-Object { $_ -like "tab-cpu 2 *" }).Count -ge 1)) "its share: $(SaidOf 'tab-cpu' 2); napped: $(SaidOf 'tab-frozen' 2)"
foreach ($i in 1..3) { Say "note: naps as shipped, nine tabs out of sight, sample ${i} of 3: $(UseOverTen)" }
SwitchAround "busy"
Check "the pointer on a napping tab's tile wakes it before the click" ((@(Lines "tab-woken" | Where-Object { $_ -eq "tab-woken 3 hover" }).Count -ge 1) -and (BackLike "3 * woken")) "woken: $((Lines 'tab-woken') -join '; '); back: $((Lines 'tab-back') -join '; ')"
Check "Ctrl going down wakes the tab that Ctrl+Tab brings" ((@(Lines "tab-woken" | Where-Object { $_ -eq "tab-woken 4 ctrl" }).Count -ge 1) -and (BackLike "4 * woken")) "woken: $((Lines 'tab-woken') -join '; '); back: $((Lines 'tab-back') -join '; ')"
Check "a napping tab brought back with no warning comes back without loading its page again" ((BackLike "4 * frozen") -and ((LoadsOf "*busy.html*") -eq $script:busyLoads)) "back: $((Lines 'tab-back') -join '; ')"
BusyWentOn
# Run 40: after the switches every page out of sight was found "not yet"
# every two seconds for good (a look taken for one page started the
# others' time again), and no busy page napped again.
$notYet = @(Lines "tab-cpu" | Where-Object { $_ -like "tab-cpu * not-yet" }).Count
Check "... and the pages out of sight are judged, not looked at again and again" ($notYet -le 10) "not yet judged: $notYet times; judged: $(@(Lines 'tab-cpu').Count - $notYet) times"
Shot "26h-napped-tab-back"
StopApp

NapTabs "all" @("--nap-quiet")
Check "(every page napping: a quiet tab out of sight naps as well)" (@(Lines "tab-frozen" | Where-Object { $_ -eq "tab-frozen 2 yes" }).Count -ge 1) "napped: $((Lines 'tab-frozen') -join '; ')"
Check "a chat (a page with a line open to its site) does not nap" ((@(Lines "tab-live" | Where-Object { $_ -eq "tab-live 7 socket" }).Count -ge 1) -and ((FrozenAt 7) -eq 0)) "live: $((Lines 'tab-live') -join '; '); frozen: $((Lines 'tab-frozen') -join '; ')"
Check "a timer counting in its title does not nap" ((@(Lines "tab-live" | Where-Object { $_ -eq "tab-live 8 title" }).Count -ge 1) -and ((FrozenAt 8) -eq 0)) "live: $((Lines 'tab-live') -join '; '); frozen: $((Lines 'tab-frozen') -join '; ')"
Check "a page sending a file in pieces does not nap, and every piece arrives" ((@(Lines "tab-live" | Where-Object { $_ -eq "tab-live 9 upload" }).Count -ge 1) -and ((FrozenAt 9) -eq 0) -and (WaitFor 15 { (UploadParts) -ge 10 })) "live: $((Lines 'tab-live') -join '; '); frozen: $((Lines 'tab-frozen') -join '; '); pieces arrived: $(UploadParts) of 10"
foreach ($i in 1..3) { Say "note: every page napping, nine tabs out of sight, sample ${i} of 3: $(UseOverTen)" }
SwitchAround "all"
Check "(every page napping: the quiet tab came back without loading again)" (($script:quietBack -like "2 * frozen") -and ((LoadsOf "*127.0.0.3*long.html*") -eq $script:quietLoads)) "back: $($script:quietBack); loads of the page since: $((LoadsOf '*127.0.0.3*long.html*') - $script:quietLoads)"
BusyWentOn
Ctrl "8"
[void](WaitFor 5 { (Title) -like "Chat *" })
Start-Sleep -Milliseconds 500
Check "... and the chat out of sight heard its site all along" (((ChatWait) -ge 0) -and ((ChatWait) -lt 2.5)) "title '$(Title)' (messages, the longest wait between two in s)"
# The timer: Chromium itself wakes the timers of a page out of sight at
# most once a second for its first minute out of sight, then once a minute
# (intensive wake-up throttling; RESEARCH 13.6), and on this machine it
# also skips some in that first minute: never napped, it counted 61, 50
# and 89 in about 100 s with no naps at all (runs 39, 40, 42) and 41 in
# the round where every page may nap (run 42). A page that napped after
# five seconds would have counted about five; so 15 is the bar.
[Native]::Press([byte[]]@(0x11), 0x09); Start-Sleep -Milliseconds 300
[void](WaitFor 5 { (TimerTicks) -ge 0 })
$timerOn = [math]::Round(((Get-Date) - $script:timerFrom).TotalSeconds)
Check "... and the timer out of sight counted on, as with no naps at all" (($script:timerOffTicks -ge 10) -and ((TimerTicks) -ge 15)) "ticks: $(TimerTicks) in $timerOn s; with no naps: $($script:timerOffTicks) in $($script:timerOffOn) s"
Ctrl "9"
Check "... and the file's pieces all went, the page says so" (WaitFor 5 { (Title) -like "Upload 10 *" }) "title '$(Title)'"
StopApp
$script:folder = $data

# ----- the new tab page's picture (D-081) -----
# Bing's picture of the day, from a feed on this computer that stands in for
# Bing's (tools\ci\serve.py): fetched once chosen, served to the new tab
# page through the engine's own skanpro: scheme and drawn there; after a
# restart the kept one is drawn at once, without asking again. Then one's
# own picture, where the settings page leaves it.
$script:folder = Join-Path $PWD "ci-data-wallpaper"
New-Item -ItemType Directory -Force $script:folder | Out-Null
function PictureSaid { "the app said: $(@((Lines 'wallpaper-on') + (Lines 'wallpaper-daily') + (Lines 'wallpaper-failed') + (Lines 'wallpaper-shown') + (Lines 'wallpaper-none') + (Lines 'wallpaper-drawn')) -join '; ')" }
Settings '{"wallpaper":"daily","reopen_tabs":false}'
StartApp "wallpaper" @("--window-size", "1100x700", "--wallpaper-feed", "$site/wallpaper/feed")
Check "the day's picture is fetched once it is chosen" (WaitFor 15 { Traced "`twallpaper-daily`t20261208`t57834$" }) (PictureSaid)
Check "... and the new tab page draws it, served through the engine's own scheme" (WaitFor 10 { Traced "`twallpaper-drawn`t1920$" }) (PictureSaid)
Start-Sleep -Milliseconds 700
Shot "26i-newtab-picture"
StopApp
StartApp "wallpaper-again" @("--window-size", "1100x700", "--wallpaper-feed", "$site/wallpaper/feed")
Check "after a restart the kept picture is drawn at once" (WaitFor 15 { Traced "`twallpaper-drawn`t1920$" }) (PictureSaid)
Start-Sleep -Seconds 5
Check "... and the feed is not asked again so soon" (-not (Traced "`twallpaper-(daily|same|failed)`t")) (PictureSaid)
StopApp
Copy-Item "tools\ci\www\wallpaper.jpg" (Join-Path $script:folder "wallpaper\own.jpg")
Settings '{"wallpaper":"own","reopen_tabs":false}'
StartApp "wallpaper-own" @("--window-size", "1100x700")
Check "one's own picture is drawn on the new tab page" (WaitFor 15 { Traced "`twallpaper-drawn`t1920$" }) (PictureSaid)
StopApp
$script:folder = $data

# ===== 7. As it ships, on real sites =====
# A fresh profile and no test filters; the app may look for newer lists as
# it does on a person's computer, half a minute after it started. What real
# sites do changes by the day, so of them nothing is judged: the pictures
# and the notes are for reading.
$script:folder = Join-Path $PWD "ci-data-live"
$script:updates = $true
# A history as full as SKANPro keeps one (5000 pages): what writing it costs
# on a real Windows, and that the window no longer waits for it (D-142).
New-Item -ItemType Directory -Force $script:folder | Out-Null
$full = [System.Text.StringBuilder]::new('{"visits":[')
for ($i = 0; $i -lt 5000; $i++) {
    if ($i) { [void]$full.Append(',') }
    [void]$full.Append("{""url"":""https://www.example$($i % 400).com/some/path/to/article-${i}?ref=front"",""title"":""An article title of a typical length, number $i - Example site"",""visits"":1,""last"":$(1700000000 + $i)}")
}
[void]$full.Append('],"hidden":[]}')
[System.IO.File]::WriteAllText((Join-Path $script:folder "history.json"), $full.ToString())
function Visit($address, $name, $seconds) {
    $before = Loads
    Go $address
    $loaded = WaitFor 45 { (Loads) -gt $before }
    Start-Sleep -Seconds $seconds
    Shot $name
    Say "note: ${address}: loaded $loaded, title '$(Title)', blocked '$(Last 'blocked')', scripts given $(@(Lines 'shield-script').Count), reports of classes $(@(Lines 'shield-seen').Count), advertisements that slipped $(@(Lines 'shield-slip').Count), videos that stayed held back $(@(Lines 'shield-wait').Count)"
}
# ----- asking a page what it sees -----
# The engine can open a debugging port: its makers' own way of looking
# into a page from outside. Through it a real page can be asked what its
# video is doing, which no picture tells. The program has no part in it
# and a person's start never opens one: the engine is told from outside,
# for the one start. For an ordinary program an environment variable does
# that. A program started by an administrator, as everything is on this
# machine, gets an engine that takes no word from the environment or from
# the person's own part of the registry, only from the machine's policy
# (Microsoft, "Develop secure WebView2 apps"; docs\RESEARCH.md 9.6: run
# 13 found the port shut for that reason). So both are set, for
# skanpro.exe alone, and taken away again once the engine is up.
$script:port = 0
$EnginePolicy = "HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
# What the engine's main process was started with and where it listens:
# noted after every watched start, so that a port that stays shut is
# explained by the run itself.
function EngineSaid {
    $mark = $Error.Count
    $answer = "no main process of the engine was found"
    try {
        # (The engine's other processes each say of what type they are.)
        $main = @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" -ErrorAction Stop | Where-Object { $_.CommandLine -and $_.CommandLine -notmatch '--type=' })
        $each = foreach ($one in $main) {
            $asked = "without a debugging port"
            if ($one.CommandLine -match '--remote-debugging-port=(\d+)') { $asked = "with the debugging port $($Matches[1])" }
            $open = "not to be had"
            try { $open = @(Get-NetTCPConnection -State Listen -OwningProcess $one.ProcessId -ErrorAction Ignore | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort)" }) -join ", " } catch { $open = "not to be had ($($_.Exception.Message))" }
            "process $($one.ProcessId) was started $asked and listens on [$open]; its command line: $($one.CommandLine)"
        }
        if ($main.Count -gt 0) { $answer = $each -join " || " }
    } catch {
        $answer = "could not look: $($_.Exception.Message)"
    }
    # Said in the note; none of it is one of this script's own errors.
    while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    $answer
}
function StartWatched($name, $port, $more = @()) {
    $script:port = $port
    $flag = "--remote-debugging-port=$port"
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $flag
    $made = $false; $told = $false
    if ($script:admin) {
        $mark = $Error.Count
        try {
            # (Made only if it is not there: making a key anew empties it.)
            if (-not (Test-Path $EnginePolicy)) { New-Item -Path $EnginePolicy -Force -ErrorAction Stop | Out-Null; $made = $true }
            New-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -Value $flag -PropertyType String -Force -ErrorAction Stop | Out-Null
            $told = $true
        } catch {
            Say "note: the machine's policy for the engine could not be written: $($_.Exception.Message)"
            while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        }
    }
    StartApp $name (@("--window-size", "900x620", "--sound-from", $site5) + $more)
    # The engine is up when it has shown its first page.
    $up = WaitFor 30 { (Loads) -ge 1 }
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    if ($told) { Remove-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -ErrorAction Ignore }
    if ($made) { Remove-Item -Path $EnginePolicy -ErrorAction Ignore }
    Say "note: start '$name', to be watched through port ${port}: the engine was told through the environment, and through the machine's policy: $told; its first page loaded: $up; $(EngineSaid)"
}
# What a script says in the page whose address is like $like; with
# $gesture, as if a click in the page had run it. Always text: the answer,
# or why there is none. ($types: the kinds of target the engine may list
# it as; an extension's window is not always a "page".)
function AskPage($like, $expression, $gesture = $false, $types = @("page")) {
    $socket = $null
    try {
        # (One level is taken off by hand: whether the list arrives as one
        # thing or thing by thing has differed between PowerShells.)
        $pages = @(@(Invoke-RestMethod "http://127.0.0.1:$($script:port)/json/list" -TimeoutSec 3 -NoProxy) | ForEach-Object { $_ })
        $page = $pages | Where-Object { ($types -contains $_.type) -and $_.url -like $like } | Select-Object -First 1
        if (-not $page) { return "no such page (the engine lists: $(@($pages | ForEach-Object { $_.url }) -join ', '))" }
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new(8000)
        [void]$socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $limit.Token).GetAwaiter().GetResult()
        $ask = @{ id = 1; method = "Runtime.evaluate"; params = @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture } } | ConvertTo-Json -Depth 4 -Compress
        $out = [System.Text.Encoding]::UTF8.GetBytes($ask)
        [void]$socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
        $part = [byte[]]::new(65536)
        while ($true) {
            $all = [System.IO.MemoryStream]::new()
            do {
                $got = $socket.ReceiveAsync([System.ArraySegment[byte]]::new($part, 0, $part.Length), $limit.Token).GetAwaiter().GetResult()
                $all.Write($part, 0, $got.Count)
            } until ($got.EndOfMessage)
            $answer = [System.Text.Encoding]::UTF8.GetString($all.ToArray()) | ConvertFrom-Json
            if ($answer.id -eq 1) { break }
        }
        if ($answer.error) { return "the engine refused: $($answer.error.message)" }
        if ($answer.result.exceptionDetails) {
            $threw = "$($answer.result.exceptionDetails.exception.description)"
            return "the page threw: $(($threw -split "`n")[0])"
        }
        return "$($answer.result.result.value)"
    } catch {
        # Said in the note that asked; not one of this script's own errors.
        $why = "could not ask: $($_.Exception.Message)"
        $Error.RemoveAt(0)
        return $why
    } finally {
        if ($socket) { $socket.Dispose() }
    }
}
$Video = "*youtube.com/watch*"
# What YouTube's player is doing, as one line of JSON.
$VideoState = @'
(function () {
  var p = document.querySelector('#movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  var q = v && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
  var has = function (name) { return !!(p && p.classList.contains(name)); };
  var codec = '';
  try { codec = (p && p.getStatsForNerds && p.getStatsForNerds().codecs) || ''; } catch (e) {}
  return JSON.stringify({
    now: Math.round(performance.now()),
    time: v ? Math.round(v.currentTime * 10) / 10 : -1,
    paused: v ? v.paused : true,
    ad: has('ad-showing') || has('ad-interrupting'),
    waiting: has('buffering-mode'),
    wall: !!document.querySelector('ytd-enforcement-message-view-model'),
    error: !!document.querySelector('.ytp-error'),
    frames: q ? q.totalVideoFrames : -1,
    dropped: q ? q.droppedVideoFrames : -1,
    mini: !!document.pictureInPictureElement,
    hidden: document.hidden,
    codec: codec
  });
})()
'@
# Which codecs a page is told the engine plays (D-084 tells YouTube's
# pages that AV1 is not to be had where no graphics card decodes it).
$CodecsOffered = @'
(function () {
  var t = function (type) { return !!(window.MediaSource && MediaSource.isTypeSupported(type)); };
  return 'av1 ' + t('video/mp4; codecs="av01.0.08M.08"') + ' vp9 ' + t('video/webm; codecs="vp9"') + ' h264 ' + t('video/mp4; codecs="avc1.640028"');
})()
'@
# Whether this machine's graphics card decodes AV1, as the engine says.
$Av1Hardware = @'
(function () {
  if (!navigator.mediaCapabilities) return 'not asked';
  return navigator.mediaCapabilities.decodingInfo({ type: 'media-source', video: { contentType: 'video/mp4; codecs="av01.0.08M.08"', width: 1920, height: 1080, bitrate: 2500000, framerate: 30 } })
    .then(function (r) { return 'supported ' + r.supported + ', smooth ' + r.smooth + ', power-efficient ' + r.powerEfficient; }, function (e) { return 'failed: ' + e.name; });
})()
'@
# Start the video if it waits for a click.
$VideoPlay = @'
(function () {
  var v = document.querySelector('#movie_player video') || document.querySelector('video');
  if (!v) return 'no video in the page';
  if (!v.paused) return 'it was playing';
  return v.play().then(function () { return 'it waited, and plays now'; }, function (e) { return 'it would not start: ' + e.name + ': ' + e.message; });
})()
'@
# The engine's own mini video (picture-in-picture), and its end.
$MiniOn = @'
(function () {
  var v = document.querySelector('#movie_player video') || document.querySelector('video');
  if (!v) return 'no video in the page';
  if (!document.pictureInPictureEnabled) return 'the engine has no picture-in-picture';
  if (v.disablePictureInPicture) return 'the page forbids it for this video';
  return v.requestPictureInPicture().then(
    function (w) { return 'opened, ' + w.width + ' x ' + w.height; },
    function (e) { return 'refused: ' + e.name + ': ' + e.message; });
})()
'@
$MiniOff = @'
(function () {
  if (!document.pictureInPictureElement) return 'there was none';
  return document.exitPictureInPicture().then(function () { return 'closed'; }, function (e) { return 'not closed: ' + e.name + ': ' + e.message; });
})()
'@
# Ask the player every half second for so many seconds.
$script:samples = @()
function Sampled($seconds) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        $script:samples += AskPage $Video $VideoState
        Start-Sleep -Milliseconds 400
    }
}
# What the answers add up to.
function VideoNote($what) {
    $rows = @(); $trouble = @()
    foreach ($one in $script:samples) {
        if ("$one".StartsWith("{")) { $rows += ($one | ConvertFrom-Json) } else { $trouble += "$one" }
    }
    $moving = @($rows | Where-Object { $_.time -gt 0 -and -not $_.ad }) | Select-Object -First 1
    $began = "not within the time watched"
    if ($moving) {
        $began = "about {0:0.0} s after its page began (seen {1:0.0} s after, {2} s into the video)" -f (($moving.now - 1000 * $moving.time) / 1000), ($moving.now / 1000), $moving.time
    }
    $times = { param($field) @($rows | Where-Object { $_.$field }).Count }
    $last = $rows | Select-Object -Last 1
    $script:videoCodec = "$(@($rows | Where-Object { $_.codec } | Select-Object -Last 1).codec)"
    Say "note: ${what}: the codec it came in, as YouTube's Stats for nerds say: '$($script:videoCodec)'"
    Say "note: ${what}: the video itself began to play $began; of $($rows.Count) answers, an advertisement was showing in $(& $times 'ad'), the player was waiting for data in $(& $times 'waiting'), YouTube's notice against ad blockers stood in $(& $times 'wall'), the player showed an error in $(& $times 'error'); frames shown by the end $($last.frames), dropped $($last.dropped)"
    $series = @($rows | ForEach-Object { "{0:0.0}:{1}{2}{3}{4}" -f ($_.now / 1000), $_.time, $(if ($_.ad) { "A" } else { "" }), $(if ($_.waiting) { "w" } else { "" }), $(if ($_.paused) { "p" } else { "" }) }) -join " "
    Say "note: ... answer by answer (seconds since the page began:seconds into the video; A an advertisement, w waiting for data, p halted): $series"
    if ($trouble.Count) { Say "note: ... the page could not be asked $($trouble.Count) times; the first time: $($trouble[0])" }
}

StartWatched "live" 9333
Visit "https://vnexpress.net" "17-vnexpress" 8
Visit "https://www.youtube.com/" "18-youtube" 8
# The video page is watched from the moment its address is entered. How
# soon the video starts is YouTube's call, and for people who block
# advertisements it has made videos wait since 2025 (RESEARCH.md 4).
$before = Loads
Go "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
Sampled 6
Shot "19-youtube-watch"
# (Google sometimes shows this machine a robot check instead of the page.)
if ((Title) -like "* - YouTube - SKANPro") {
    Check "a YouTube video page asks for its dislike count" (WaitFor 10 { @(Lines "dislikes-asked").Count -ge 1 }) "asked: $(@(Lines 'dislikes-asked').Count)"
} else {
    Say "note: no YouTube video page to ask for its dislike count (title '$(Title)')"
}
Say "note: https://www.youtube.com/watch?v=dQw4w9WgXcQ: loaded $((Loads) -gt $before), title '$(Title)', blocked '$(Last 'blocked')', scripts given $(@(Lines 'shield-script').Count), reports of classes $(@(Lines 'shield-seen').Count), advertisements that slipped $(@(Lines 'shield-slip').Count), videos that stayed held back $(@(Lines 'shield-wait').Count)"
Sampled 16
Shot "20-youtube-later"
VideoNote "the video with Shield on"
# Whether a video starts by itself is the site's call and the engine's.
Say "note: the video, asked to play as a click on it would: $(AskPage $Video $VideoPlay $true)"
Start-Sleep -Seconds 4
Shot "21-youtube-after-click"
Say "note: the video page in the end: title '$(Title)', blocked '$(Last 'blocked')', advertisements that slipped $(@(Lines 'shield-slip').Count), videos that stayed held back $(@(Lines 'shield-wait').Count); the engine's word on sound: $((Lines 'audible') -join '; ')"
# The count is written into the element SKANPro marks on the dislike button
# in sight (YouTube keeps other, hidden dislike buttons in the page too:
# D-141).
$CountInSight = "Array.from(document.querySelectorAll('[data-skanpro=dislikes]')).filter(function (e) { return e.getClientRects().length > 0 && e.textContent; }).map(function (e) { return e.textContent; }).join('|')"
$CountLike = '^[0-9][0-9.,]*\s?[KMBkmb]?$|^[0-9][0-9.,]*\s?\S{1,4}$'
$shown = AskPage $Video $CountInSight $false
Say "note: the dislike count (Return YouTube Dislike): answered '$(Last 'dislikes-answer')', failed '$(Last 'dislikes-failed')'; beside the dislike button in sight: '$shown'"
if ((Last 'dislikes-answer') -and (Title) -like "* - YouTube - SKANPro") {
    Check "the dislike count is shown beside the dislike button in sight, once" ($shown -match $CountLike) "beside the button: '$shown'"
    Check "... and the page says so" (@(Lines "dislikes-shown").Count -ge 1) "shown: $(@(Lines 'dislikes-shown').Count)"
    # The next video, reached the way a person does (YouTube's own way, no
    # new page): the count of the video before must go, the new one come.
    $answers = @(Lines "dislikes-answer").Count
    $next = AskPage $Video "(function () { var a = Array.from(document.querySelectorAll('a[href*=watch]')).filter(function (e) { return e.getClientRects().length > 0 && e.href.indexOf('/watch?v=') >= 0 && e.href.indexOf(new URLSearchParams(location.search).get('v')) < 0; })[0]; if (!a) return 'none'; a.click(); return a.getAttribute('href'); })()" $true
    Start-Sleep -Seconds 10
    $shownNext = AskPage $Video $CountInSight $false
    Say "note: the next video ($next): answers $answers -> $(@(Lines 'dislikes-answer').Count), title '$(Title)', beside the dislike button in sight: '$shownNext'"
    if (($next -ne "none") -and (@(Lines "dislikes-answer").Count -gt $answers) -and (Title) -like "* - YouTube - SKANPro") {
        Check "the next video, opened from the page, shows its own count beside the button in sight" ($shownNext -match $CountLike) "beside the button: '$shownNext'"
    }
}
Memory "memory, a YouTube video page:"
# What YouTube is told of the codecs (D-084), judged below beside what
# another site is told on this same machine.
$script:youtubeOffered = ""
if ((Title) -like "* - YouTube - SKANPro") { $script:youtubeOffered = AskPage $Video $CodecsOffered }
Say "note: the codecs YouTube's page is told the engine has: '$($script:youtubeOffered)'"

# ----- the task manager -----
# Shift+Esc, as in Chrome and Edge, opens a page that says what each of the
# engine's processes costs, and which tabs it serves.
$asked = @(Lines "tasks").Count
[Native]::Press([byte[]]@($Shift), $Esc); Start-Sleep -Milliseconds 300
Check "Shift+Esc opens the task manager in a tab, in front" (WaitFor 8 { ((Title) -eq "$(Word 'tasks.title') - SKANPro") -and ((Tabs) -eq "2 1") }) (State)
Check "... which the app answers with the engine's processes, measured" (WaitFor 8 { @(Lines "tasks").Count -gt $asked }) "the app said: '$(Last 'tasks')'"
Start-Sleep -Seconds 3
$said = (Last "tasks") -split " "
Check "... SKANPro's own and at least three of the engine's, and the tabs' pages named" (($said.Count -eq 2) -and ([int]$said[0] -ge 4) -and ([int]$said[1] -ge 1)) "processes, rows naming tabs: '$(Last 'tasks')'"
Shot "21b-task-manager"
CloseExtraTab
Check "(the task manager closed)" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)

# ----- suggestions while typing -----
# The search engine is asked for what looks like a search, and its answer
# fills the rows under the address bar (at most three).
Ctrl "T"
[void](WaitFor 5 { (Tabs) -eq "2 1" })
# The new tab page's search box gets them too, the same rows (D-130).
[void](WaitFor 3 { (& $InPage) -and (Last "address") -eq "off" })
$answers = @(Lines "suggest-answer").Count
TypeText "rust programming"
Check "typing a search in the new tab page's box asks the search engine, which answers with suggestions" (WaitFor 8 { @(Lines "suggest-answer" | Select-Object -Skip $answers | Where-Object { $_ -ne "suggest-answer 0" }).Count -gt 0 }) "its answers: $((Lines 'suggest-answer') -join '; '); rows: $(Last 'newtab-suggestions')"
Check "... shown under the box" (WaitFor 3 { $r = (Last "newtab-suggestions") -split " "; ($r.Count -eq 2) -and ($r[0] -eq "16") -and ([int]$r[1] -ge 1) -and ([int]$r[1] -le 3) }) "rows: $(Last 'newtab-suggestions')"
$box = AskPage "*://localhost/newtab*" "document.activeElement.id + ' ' + document.hasFocus() + ' ' + document.getElementById('q').value.length + ' ' + document.querySelectorAll('#rows .hit').length + ' ' + document.getElementById('rows').hidden"
Check "... in the page: the box has the keyboard and what was typed, with the rows open under it" ($box -match '^q true 16 [1-3] false$') "the page: '$box'"
Start-Sleep -Milliseconds 500
Shot "21c-newtab-suggestions"
Press $Esc; Press $Esc
Ctrl "L"
$answers = @(Lines "suggest-answer").Count
TypeText "rust programming"
Check "typing a search in the address bar asks the search engine too" (WaitFor 8 { @(Lines "suggest-answer" | Select-Object -Skip $answers | Where-Object { $_ -ne "suggest-answer 0" }).Count -gt 0 }) "its answers: $((Lines 'suggest-answer') -join '; '); rows: $(Last 'suggestions')"
Check "... at most three rows" (WaitFor 3 { $r = (Last "suggestions") -split " "; ($r.Count -eq 2) -and ([int]$r[1] -ge 1) -and ([int]$r[1] -le 3) }) "rows: $(Last 'suggestions')"
Start-Sleep -Milliseconds 500
Shot "21d-suggestions"
Press $Esc; Press $Esc
CloseExtraTab
[void](WaitFor 5 { (Tabs) -eq "1 0" })

# ----- the mini video -----
# Does the engine's own picture-in-picture come up, and does the video go
# on in it while another tab is in front? (D-019: the engine's own first.)
Say "note: the mini video, asked for as a click in the page would: $(AskPage $Video $MiniOn $true)"
Start-Sleep -Seconds 2
Shot "24-mini-video"
Say "note: ... the engine's windows on the screen now: $(EngineWindows)"
$gap = Gap; Click $gap[0] $gap[1]
Ctrl "T"
Start-Sleep -Seconds 3
$first = AskPage $Video $VideoState
Start-Sleep -Seconds 3
$second = AskPage $Video $VideoState
Shot "25-mini-video-other-tab"
Say "note: ... with another tab in front (tabs: $(Tabs)), the video's page says $first and three seconds later $second"
Say "note: ... the engine's windows then: $(EngineWindows)"
CloseExtraTab
Start-Sleep -Seconds 1
Say "note: ... and asked to close: $(AskPage $Video $MiniOff $true) (tabs: $(Tabs)); the engine's windows after: $(EngineWindows)"

# ----- the mini player (D-063), and its button on the video (D-071) -----
# A page of the test's own (YouTube may show this machine a robot check):
# a short clip that loops, with sound, on a site the engine lets start
# sound by itself.
CloseExtraTabs
Go "$site5/mini.html"
Check "(the clip plays, with sound)" (WaitFor 15 { ((Title) -like "Mini: playing*") -and ((Last "audible") -eq "0 on") }) "title '$(Title)', audible: $((Lines 'audible') -join '; ')"
# The codecs (D-084): every other site is told the truth; YouTube is told
# of AV1 only where the graphics card decodes it, and then sends VP9 or
# H.264, which most graphics cards decode.
$offered = AskPage "*mini.html*" $CodecsOffered
$hardware = AskPage "*mini.html*" $Av1Hardware
Say "note: AV1 by the graphics card, as the engine answers a page: '$hardware'"
Check "another site is told of every codec the engine plays, AV1 too (D-084)" ($offered -eq "av1 true vp9 true h264 true") "told: '$offered'; AV1 by the graphics card: '$hardware'"
if ($script:youtubeOffered -like "av1 *") {
    $av1There = "$($hardware -like '*power-efficient true*')".ToLower()
    Check "... YouTube is told of AV1 only where the graphics card decodes it" ($script:youtubeOffered -eq "av1 $av1There vp9 true h264 true") "YouTube was told: '$($script:youtubeOffered)'; AV1 by the graphics card: '$hardware'"
    if ($script:videoCodec) {
        Check "... and sent its video in another codec" (($av1There -eq "true") -or ($script:videoCodec -notlike "av01*")) "the codec: '$($script:videoCodec)'"
    }
} else {
    Say "note: YouTube's page could not be asked which codecs it is told of: '$($script:youtubeOffered)'"
}
function MiniSaid { "the app: $((Lines 'mini') -join '; ') | asked: $((Lines 'mini-ask') -join '; ') | told: $((Lines 'mini-told') -join '; ') | audible: $(Last 'audible') | windows: $(EngineWindows) | tabs: $(Tabs)" }
Ctrl "T"
Start-Sleep -Seconds 3
Check "leaving a tab whose video plays with sound leaves the video in its page: the mini player waits to be asked (D-071)" ((@(Lines "mini-ask" | Where-Object { $_ -like "* auto" }).Count -eq 0) -and -not (MiniWindow)) (MiniSaid)
Ctrl "1"
Start-Sleep -Seconds 1
# The button on the video. The clip is four seconds long, and the button
# is for videos worth it (long ones, live ones): the page is told this
# one is three and a half minutes long.
$told = AskPage "*mini.html*" "Object.defineProperty(document.getElementById('v'), 'duration', { get: function () { return 212; } }), 'told'"
$box = AskPage "*mini.html*" "(function () { var r = document.getElementById('v').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].join(' '); })()"
$v = @("$box" -split " " | Where-Object { $_ -match '^-?[\d.]+$' } | ForEach-Object { [double]$_ })
if (($told -eq "told") -and ($v.Count -eq 4)) {
    $y = (TopHeight) + ($v[1] + $v[3]) / 2
    $toldBefore = @(Lines "mini-told").Count
    Hover (($v[0] + $v[2]) / 2) $y
    Start-Sleep -Milliseconds 600
    Shot "21c-mini-button"
    Click ($v[2] - 30) $y
    Check "the button on the video puts it into the mini player" ((WaitFor 6 { (@(Lines "mini-told").Count -gt $toldBefore) -and ((Last "mini-told") -eq "0 in") }) -and (WaitFor 4 { (MiniWindow) })) (MiniSaid)
    Start-Sleep -Seconds 1
    Shot "21e-mini-by-the-button"
    Check "... and the video plays on in it" ((Title) -like "Mini: playing inside*") "title '$(Title)'"
    Click ($v[2] - 30) $y
    Check "... and the same button brings it back to the page" ((WaitFor 6 { (Last "mini-told") -eq "0 out" }) -and (WaitFor 4 { -not (MiniWindow) })) (MiniSaid)
    # The switch above it (D-172): videos that play with sound go up by
    # themselves when their tab is left. The press is the person's own, and
    # its message carries the key the page never sees (D-173).
    function AutoSaid { "switch: $((Lines 'mini-auto') -join '; ') | $(MiniSaid)" }
    Hover (($v[0] + $v[2]) / 2) $y
    Start-Sleep -Milliseconds 600
    Hover ($v[2] - 30) ($y - 44)
    Start-Sleep -Milliseconds 700
    Shot "21f-mini-switch"
    Click ($v[2] - 30) ($y - 44)
    Check "the switch above the mini player's button turns on 'pop out when you switch tabs' (D-172)" (WaitFor 4 { (Last "mini-auto") -eq "on" }) (AutoSaid)
    Start-Sleep -Milliseconds 700
    Shot "21g-mini-switch-on"
    Ctrl "2"
    Check "... and leaving the tab, its video that plays with sound goes into the mini player by itself" (WaitFor 6 { ((Last "mini") -eq "0 auto opened") -and (MiniWindow) }) (AutoSaid)
    Shot "21h-mini-by-itself"
    Ctrl "1"
    Check "... and back with its tab" (WaitFor 6 { -not (MiniWindow) }) (AutoSaid)
    Hover (($v[0] + $v[2]) / 2) ($y + 10)
    Start-Sleep -Milliseconds 600
    Click ($v[2] - 30) ($y - 44)
    Check "pressed again, the switch turns it off" (WaitFor 4 { (Last "mini-auto") -eq "off" }) (AutoSaid)
    Check "... and a page's own message without the key changes nothing" ((AskPage "*mini.html*" "window.ipc.postMessage(JSON.stringify({ t: 'mini.auto', on: true, k: 'guess' })), 'sent'") -eq "sent" -and (WaitFor 3 { (Last "mini-auto") -eq "refused key" }) -and ((Last "mini-auto") -ne "on")) (AutoSaid)
    Hover 450 ((TopHeight) / 2)
} else {
    Check "the button on the video puts it into the mini player" $false "the page was not told the clip's length ('$told'), or its video is not where it says ('$box')"
}
OpenMenu "menu"
Check "the main menu offers the mini player for the video in front" ((MenuUp) -like "*| $(Word 'menu.mini_player') |*") "on the screen: '$(MenuUp)'"
$miniAt = MainAt (Word 'menu.mini_player')
PickLine $miniAt
Check "... and its line puts the video into the mini player" (WaitFor 6 { (Last "mini") -eq "0 open opened" }) (MiniSaid)
Ctrl "2"
Start-Sleep -Seconds 2
Check "... where it stays while another tab is in front, as asked" (((Last "mini") -eq "0 open opened") -and (MiniWindow)) (MiniSaid)
Ctrl "1"
Start-Sleep -Seconds 1
Check "... and when its tab comes back" (((Last "mini") -eq "0 open opened") -and (MiniWindow)) (MiniSaid)
OpenMenu "menu"
Check "then the menu's line says it puts the video back" ((MenuUp) -like "*| $(Word 'menu.mini_player_back') |*") "on the screen: '$(MenuUp)'"
PickLine $miniAt
Check "... which it does" (WaitFor 6 { (Last "mini") -eq "0 close closed" }) (MiniSaid)
[Native]::Press([byte[]]@($Alt), [byte][char]'P'); Start-Sleep -Milliseconds 300
Check "Alt+P puts the video in front into the mini player" (WaitFor 6 { (Last "mini") -eq "0 open opened" }) (MiniSaid)
[Native]::Press([byte[]]@($Alt), [byte][char]'P'); Start-Sleep -Milliseconds 300
Check "... and Alt+P again puts it back" (WaitFor 6 { (Last "mini") -eq "0 close closed" }) (MiniSaid)
CloseExtraTabs
[void](WaitFor 5 { (Tabs) -eq "1 0" })

# ----- a file that a site offers for keeping -----
# As a person keeps it (the parts before this one check the downloads
# button, its panel and page): here only what arrives where, for reading.
$saved = Join-Path ([Environment]::GetFolderPath("UserProfile")) "Downloads\skanpro-download-test.txt"
Remove-Item $saved -ErrorAction Ignore
Go "$site/download"
$arrived = WaitFor 10 { Test-Path $saved }
Start-Sleep -Seconds 1
Shot "26-download"
Say "note: a file that a site offers for keeping: in the person's Downloads folder within ten seconds: $arrived (the folder holds: $(@(Get-ChildItem (Split-Path $saved) -Name -ErrorAction Ignore) -join ', ')); title '$(Title)', tabs: $(Tabs)"
Check "the lists are looked after over the network" (WaitFor 60 { Traced "shield-checked" }) "shield-checked: $((Lines 'shield-checked') -join '; ')"
Check "... and all of them arrive" (Traced "shield-checked`t\d+`t0`$") "shield-checked (new, failed): $((Lines 'shield-checked') -join '; ')"
Say "note: engines built in this run: $((Lines 'shield-ready') -join '; ')"
Say "note: scripts on the real sites: given $((Lines 'shield-script') -join '; '); confirmed after (ms) $((Lines 'shield-script-ready') -join ', '); waited: $(@(Lines 'held').Count); let go: $((Lines 'released') -join '; '); requests of workers seen: $(@(Lines 'worker-request').Count)"
# What saving cost (D-142): the window's part (making the bytes) beside the
# writer's (the disk), which the window used to wait for, with the history
# at 5000 pages.
$handed = @(Lines "save-handed" | ForEach-Object { [double](($_ -split " ")[-1]) } | Sort-Object)
$histories = @(Lines "file-written" | Where-Object { $_ -like "file-written history.json *" } | ForEach-Object { [double](($_ -split " ")[3]) } | Sort-Object)
$failedWrites = @(Lines "file-written" | Where-Object { $_ -like "* failed" })
if ($handed.Count) { Say "note: saves $($handed.Count); the window's part (ms): median $($handed[[int]($handed.Count / 2)]), most $($handed[-1])" }
if ($histories.Count) { Say "note: history.json written $($histories.Count) times by the writer, (ms): median $($histories[[int]($histories.Count / 2)]), most $($histories[-1]); this is what the window waited for before" }
Check "the writer wrote every file it was given" ($failedWrites.Count -eq 0) "failed: $($failedWrites -join '; ')"
Check "... and the full history is still there" ((Get-Item (Join-Path $script:folder "history.json")).Length -gt 500000) "history.json: $((Get-Item (Join-Path $script:folder 'history.json')).Length) bytes"
# The real sites pushed the oldest tenth of the 5000 seeded pages out of the
# history at hand, into its archive, which is only added to (D-146). The
# history page's search still finds them ("number 3" is one), looked up
# away from the window.
Go "skanpro://history"
[void](WaitFor 10 { (AskPage "skanpro://*history*" "document.readyState") -eq "complete" })
$asked = AskPage "skanpro://*history*" "(function () { var box = document.getElementById('history-q'); box.value = 'number 3 - Example'; box.dispatchEvent(new Event('input')); return 'asked'; })()"
$FoundOld = { (AskPage "skanpro://*history*" "document.querySelectorAll('#history-days a[href*=`"article-3?ref`"]').length") -eq "1" }
Check "a page that fell out of the full history is found by the history page's search" (WaitFor 10 $FoundOld) "asked: $asked; looked up in the archive (pages, ms): $((Lines 'history-archive') -join '; ')"
Shot "27b-history-archive"
StopApp
$archive = @(Get-Content (Join-Path $script:folder "history-archive.jsonl") -ErrorAction Ignore)
Check "... and it is in the archive, the oldest first, with the rest of that tenth" (($archive.Count -ge 500) -and ($archive[0] -like '*article-0`?ref=front*')) "archive: $($archive.Count) lines; the first: $(if ($archive.Count) { $archive[0] })"
$shieldLog = Join-Path $script:folder "shield\log.jsonl"
if (Test-Path $shieldLog) {
    Say "--- Shield's own log after the real sites (last 40 lines) ---"
    Get-Content $shieldLog -Tail 40 | ForEach-Object { Say $_ }
} else { Say "Shield's own log after the real sites: empty" }

# The same video with Shield paused on YouTube, in a profile of its own:
# how long the site takes to start it when nothing is kept out, on this
# machine and on this day. Only for comparing with the note above.
$script:folder = Join-Path $PWD "ci-data-live-plain"
New-Item -ItemType Directory -Force $script:folder | Out-Null
Settings '{"shield":{"allowlist":["youtube.com"]}}'
StartWatched "live-plain" 9334
$script:samples = @()
Go "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
Sampled 25
Shot "27-youtube-shield-paused"
VideoNote "the same video with Shield paused on YouTube"
Say "note: ... title '$(Title)', blocked '$(Last 'blocked')', scripts given $(@(Lines 'shield-script').Count); the engine's word on sound: $((Lines 'audible') -join '; ')"
# Beside "memory, a YouTube video page" above: how much of the page's
# process is Shield's own work inside the page (D-075).
Memory "memory, the same video page with Shield paused on YouTube:"
StopApp

# ===== As a person keeps it and starts it =====
# Every start so far named its profile folder and wrote a trace. A person
# does neither. Two more starts, then, of the kind a person makes.
#
# The first: from a folder with Vietnamese letters and a space in its name
# (people name folders in their own language, and the name of a Windows
# account is part of where programs keep their data), with a file called
# "portable" beside the program, which makes it keep its data in "data"
# next to itself. The folder's name is put together from numbers, because
# this script is plain ASCII; it reads "Tao Web Dep" with its marks. The
# test filters are put where the program must look for the person's own:
# if it kept its data anywhere else, the page would not be filtered.
$named = "T" + [char]0x1EA1 + "o Web " + [char]0x0110 + [char]0x1EB9 + "p"
$kept = Join-Path $PWD "ci-kept\$named"
New-Item -ItemType Directory -Force (Join-Path $kept "data\shield") | Out-Null
Copy-Item "out\skanpro.exe" $kept
Get-ChildItem out -Filter *.dll | Copy-Item -Destination $kept
Copy-Item "out\shield" (Join-Path $kept "shield") -Recurse
New-Item -ItemType File -Force (Join-Path $kept "portable") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "shield-user.txt") (Join-Path $kept "data\shield\user.txt")
$roaming = Join-Path $env:APPDATA "SKANPro"
$roamed = Test-Path $roaming
$script:trace = Join-Path $PWD "out\kept.txt"
$script:p = Start-Process -FilePath (Join-Path $kept "skanpro.exe") -WorkingDirectory $env:TEMP -ArgumentList @("--trace", $script:trace, "--no-updates", "--window-size", "900x620", "$site2/shield.html") -PassThru
Check "the program starts from a folder with Vietnamese letters in its name" (WaitFor 25 { Traced "window-shown" })
Start-Sleep -Seconds 2
$script:p.Refresh(); $script:h = $script:p.MainWindowHandle
[void](WaitFor 40 $ShieldSaid)
Check "... finds Shield's data and the person's own filters beside itself, and filters" (ShieldIs $Filtered) (State)
Shot "22-kept-beside"
StopApp
Check "... and keeps its data there, nowhere else" ((Test-Path (Join-Path $kept "data\webview")) -and ((Test-Path $roaming) -eq $roamed)) "beside the program: $(@(Get-ChildItem (Join-Path $kept 'data') -Name -ErrorAction Ignore) -join ', '); the account's own folder was there before: $roamed, is there now: $(Test-Path $roaming)"

# The second: by a double click. No arguments at all, so the data goes
# where Windows keeps a person's own (%APPDATA%\SKANPro), and there is no
# trace: what can be seen from outside is the window, its title and that
# folder.
$plain = Start-Process -FilePath (Join-Path $PWD "out\skanpro.exe") -WorkingDirectory $env:TEMP -PassThru
$up = WaitFor 25 { $plain.Refresh(); $plain.MainWindowHandle -ne 0 }
[void](WaitFor 15 { Test-Path (Join-Path $roaming "session.json") })
Start-Sleep -Seconds 3
$plain.Refresh()
Check "started by a double click, with nothing said, the browser comes up" ($up -and (-not $plain.HasExited) -and ($plain.MainWindowTitle -eq "SKANPro")) "a window: $up, gone again: $($plain.HasExited), its title: '$($plain.MainWindowTitle)'"
Shot "23-double-click"
Check "... and keeps its data in the person's own folder" ((Test-Path (Join-Path $roaming "webview")) -and (Test-Path (Join-Path $roaming "session.json"))) "in ${roaming}: $(@(Get-ChildItem $roaming -Name -ErrorAction Ignore) -join ', ')"
[void]$plain.CloseMainWindow()
Check "... and leaves when its window is closed" ($plain.WaitForExit(10000))
if (-not $plain.HasExited) { Stop-Process -Id $plain.Id -Force }
Start-Sleep -Seconds 2

# ===== 8. Installed, updated, removed =====
# SKANPro-Setup.exe is the program with Shield's pack behind it (the
# workflow made it with tools\pack\make-setup.py). Started as a person
# starts it, it shows its window; the checks press its buttons where its
# page says they are (the trace's "setup-parts" lines).
$setup = Join-Path $PWD "out\SKANPro-Setup.exe"
$version = (Get-Item $exe).VersionInfo.ProductVersion
$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SKANPro"
$startLink = Join-Path ([Environment]::GetFolderPath("Programs")) "SKANPro.lnk"
$desktopLink = Join-Path ([Environment]::GetFolderPath("Desktop")) "SKANPro.lnk"
function Registered { Get-ItemProperty -Path $uninstallKey -ErrorAction Ignore }
# (WScript.Shell reads a shortcut in the machine's code page: a target with
# Vietnamese letters comes back with question marks. The shell's own
# objects read it whole.)
function LinkTarget($link) {
    if (-not (Test-Path $link)) { return "" }
    $item = (New-Object -ComObject Shell.Application).Namespace((Split-Path $link -Parent)).ParseName((Split-Path $link -Leaf))
    if ($item -and $item.IsLink) { "$($item.GetLink.Path)" } else { "" }
}
# A button of the installer's page, as the page last said: x, y, width, height.
function SetupPart($name) {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "setup-parts" } | Select-Object -Last 1
    if (-not $line) { return $null }
    (($line -split "`t", 3)[2] | ConvertFrom-Json).$name
}
function PressSetup($name) { $b = SetupPart $name; if ($b) { $c = Center $b; Click $c[0] $c[1] } }
# The SKANPro programs that run from a folder.
function RunningFrom($dir) {
    @(Get-Process skanpro -ErrorAction Ignore | Where-Object { $_.Path -and ((Split-Path $_.Path -Parent) -eq $dir) })
}
function Quoted($text) { "`"$text`"" }
# The installer without its window; its exit code (-1: it did not end).
function RunSetup($arguments) {
    $q = Start-Process -FilePath $setup -ArgumentList $arguments -PassThru -RedirectStandardError (Join-Path $PWD "out\setup-stderr.txt")
    $null = $q.Handle
    if (-not $q.WaitForExit(120000)) { Stop-Process -Id $q.Id -Force; return -1 }
    $q.ExitCode
}
# Vietnamese words, put together from numbers (this script is plain ASCII).
$setupTitle = "C" + [char]0x00E0 + "i " + [char]0x0111 + [char]0x1EB7 + "t SKANPro"

Check "the installer was made" (Test-Path $setup)
if (Test-Path $setup) {
    Check "... and is the program with Shield's pack behind it" ((Get-Item $setup).Length -gt ((Get-Item $exe).Length + 100000)) "$((Get-Item $setup).Length) bytes, the program $((Get-Item $exe).Length)"
    $default = Join-Path $env:LOCALAPPDATA "Programs\SKANPro"
    $installedThere = Join-Path $default "skanpro.exe"
    $script:trace = Join-Path $PWD "out\setup-window.txt"
    $script:p = Start-Process -FilePath $setup -ArgumentList @("--trace", $script:trace) -WorkingDirectory $env:TEMP -PassThru
    Check "started as a person starts it, the installer shows its window" (WaitFor 30 { Traced "setup-window`tinstall" })
    Check "... and its page, which says where its buttons are" (WaitFor 20 { $null -ne (SetupPart "go") })
    Start-Sleep -Seconds 1
    $script:p.Refresh(); $script:h = $script:p.MainWindowHandle
    Check "... under its Vietnamese title" ((Title) -eq $setupTitle) "title '$(Title)'"
    Shot "40-setup"
    PressSetup "go"
    Check "a press on Install puts SKANPro into the folder it offers, the person's own programs folder" (WaitFor 60 { Traced "setup-done`tok" }) "$(Lines 'setup-done') $(Lines 'setup-failed')"
    Check "... the program, Shield's pack, and the marker that keeps the data beside it" ((Test-Path $installedThere) -and (Test-Path (Join-Path $default "shield\resources.json")) -and (Test-Path (Join-Path $default "portable")) -and (Test-Path (Join-Path $default "data")))
    Check "... the program as it was built, without the pack" ((Get-Item $installedThere -ErrorAction Ignore).Length -eq (Get-Item $exe).Length)
    Check "... a shortcut in the Start menu and one on the desktop" (((LinkTarget $startLink) -eq $installedThere) -and ((LinkTarget $desktopLink) -eq $installedThere)) "Start menu: '$(LinkTarget $startLink)', desktop: '$(LinkTarget $desktopLink)'"
    $r = Registered
    Check "... and an entry in Installed apps, with the command that removes it" ($r -and $r.DisplayName -eq "SKANPro" -and $r.DisplayVersion -and $version.StartsWith($r.DisplayVersion) -and $r.InstallLocation -eq $default -and $r.UninstallString -eq "$(Quoted $installedThere) --uninstall") "name '$($r.DisplayName)', version '$($r.DisplayVersion)' ($version), folder '$($r.InstallLocation)', remover '$($r.UninstallString)'"
    Check "... which names no publisher" ($r -and -not $r.Publisher)
    Start-Sleep -Seconds 1
    Shot "41-setup-done"
    PressSetup "open"
    Check "Open SKANPro starts the browser just installed, and the installer leaves" ((WaitFor 25 { (RunningFrom $default).Count -gt 0 }) -and $script:p.WaitForExit(15000))
    if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }
    Start-Sleep -Seconds 4
    Shot "42-installed-first-start"
    foreach ($q in (RunningFrom $default)) { [void]$q.CloseMainWindow() }
    Check "... which closes when asked" (WaitFor 20 { (RunningFrom $default).Count -eq 0 })
    foreach ($q in (RunningFrom $default)) { Stop-Process -Id $q.Id -Force }
    Start-Sleep -Seconds 2

    # Removing it as Installed apps does: with the command it was given.
    # (Only if it is there: removing nothing proves nothing.)
    if (-not (Test-Path $installedThere)) { Check "SKANPro's remover (not tried: nothing was installed from the window)" $false }
    else {
    $script:trace = Join-Path $PWD "out\uninstall-window.txt"
    $script:p = Start-Process -FilePath $installedThere -ArgumentList @("--uninstall", "--trace", $script:trace) -PassThru
    Check "Uninstall in Installed apps shows SKANPro's remover" ((WaitFor 30 { Traced "setup-window`tuninstall" }) -and (WaitFor 20 { $null -ne (SetupPart "remove") }))
    Start-Sleep -Seconds 1
    $script:p.Refresh(); $script:h = $script:p.MainWindowHandle
    PressSetup "remove-data"
    Shot "43-uninstall"
    PressSetup "remove"
    Check "... which, asked to take the data too, takes everything away" (WaitFor 45 { -not (Test-Path $default) }) "left: $(@(Get-ChildItem $default -Recurse -Name -ErrorAction Ignore) -join ', ')"
    Check "... the shortcuts and the entry in Installed apps as well" (WaitFor 5 { -not (Test-Path $startLink) -and -not (Test-Path $desktopLink) -and -not (Registered) })
    Check "... and the copy that did it leaves nothing in the temporary folder" (WaitFor 15 { @(Get-ChildItem $env:TEMP -Directory -Filter "SKANPro-uninstall-*" -ErrorAction Ignore).Count -eq 0 })
    }

    # The same without a window, into a folder with Vietnamese letters and
    # a space in its name; then an update, as every SKANPro will get one:
    # a feed names a newer release, signed with a key made for this test
    # (the program takes a test's key only with a feed on this machine).
    $target = Join-Path $PWD "ci-install\$named\SKANPro"
    $installed = Join-Path $target "skanpro.exe"
    $code = RunSetup "--install-to $(Quoted $target) --no-desktop-shortcut --trace $(Quoted (Join-Path $PWD 'out\setup-quiet.txt'))"
    Check "told where, the installer installs without a window, into a folder with Vietnamese letters in its name" ($code -eq 0 -and (Test-Path $installed) -and (Test-Path (Join-Path $target "shield\resources.json"))) "exit code $code"
    Check "... with a Start menu shortcut and, as asked, none on the desktop" (((LinkTarget $startLink) -eq $installed) -and -not (Test-Path $desktopLink)) "Start menu: '$(LinkTarget $startLink)'"

    $work = Join-Path $PWD "ci-update"
    $served = Join-Path $work "www"
    New-Item -ItemType Directory -Force $served | Out-Null
    $key = "$(& python -I tools\pack\sign-feed.py --new-key (Join-Path $work 'test.key'))".Trim()
    & python -I tools\pack\make-setup.py $exe out\shield (Join-Path $served "SKANPro-Setup.exe") --pad 64 | Out-Null
    & python -I tools\pack\sign-feed.py --key (Join-Path $work "test.key") --version 99.0.0 --release (Join-Path $served "SKANPro-Setup.exe") --url "http://127.0.0.1:8019/SKANPro-Setup.exe" --os windows --out (Join-Path $served "latest.json") | Out-Null
    Check "a newer release and its signed feed are made for the test" ((Test-Path (Join-Path $served "latest.json")) -and ($key -match '^[0-9a-f]{64}$')) "key '$key'"
    $feedServer = Start-Process python -ArgumentList "-I", "tools\ci\serve.py", "8019", $served, "out\served-update.txt" -PassThru -WindowStyle Hidden
    $sizeBefore = (Get-Item $installed -ErrorAction Ignore).Length
    $script:trace = Join-Path $PWD "out\installed.txt"
    $after = Join-Path $PWD "out\installed-after-update.txt"
    $script:p = Start-Process -FilePath $installed -WorkingDirectory $env:TEMP -ArgumentList "--update-feed http://127.0.0.1:8019/latest.json --update-key $key --trace $(Quoted $script:trace) --no-updates --window-size 900x620 $site/opener.html $site2/shield.html" -PassThru
    Check "the installed program starts and keeps its data beside itself" ((WaitFor 25 { Traced "window-shown" }) -and (WaitFor 15 { Test-Path (Join-Path $target "data\webview") }))
    Start-Sleep -Seconds 2
    $script:p.Refresh(); $script:h = $script:p.MainWindowHandle
    $code = RunSetup "--install-to $(Quoted $target) --trace $(Quoted (Join-Path $PWD 'out\setup-refused.txt'))"
    Check "installing over a SKANPro that runs is refused, and changes nothing" ($code -eq 1 -and (Get-Item $installed).Length -eq $sizeBefore) "exit code $code"
    Check "the newer release is found, fetched, its signature and contents checked, and made ready" (WaitFor 60 { Traced "update-ready`t99.0.0" }) "$(Lines 'update-failed')"
    Check "... from the test's feed and nowhere else" ([bool](Select-String -Path "out\served-update.txt" -Pattern "GET /SKANPro-Setup.exe`t200" -Quiet -ErrorAction Ignore))
    Check "... and the update button comes into the top bar" (WaitFor 5 { $null -ne (Part "update") })
    Start-Sleep -Milliseconds 600
    Shot "44-update-button"
    $u = Part "update"
    if ($u) { $c = Center $u; Click $c[0] $c[1] }
    Check "a click on it puts the new program in place" (WaitFor 15 { Traced "update-applied`t99.0.0" }) "$(Lines 'update-not-applied')"
    Check "... the browser closes" ($script:p.WaitForExit(20000))
    $script:trace = $after
    Check "... and the new program starts once the old one has gone" (WaitFor 40 { Traced "waited-for-old" })
    Check "... finishes the update" (WaitFor 15 { Traced "updated`t" })
    Check "... and opens the same two tabs again" (WaitFor 30 { (TabCount) -eq 2 }) "tabs: $(Tabs)"
    Check "the program in the folder is the new one" ((Get-Item $installed).Length -eq ($sizeBefore + 64)) "$((Get-Item $installed).Length) bytes, was $sizeBefore"
    # (The new program, given the test's feed too, may be fetching 99.0.0
    # again by now: what it fetches is not what was left.)
    Check "... and nothing of the old one is left" (WaitFor 10 { @(Get-ChildItem (Join-Path $target "update") -Name -ErrorAction Ignore | Where-Object { $_ -like "old-*" -or $_ -eq "pending" }).Count -eq 0 }) "in the update folder: $(@(Get-ChildItem (Join-Path $target 'update') -Name -ErrorAction Ignore) -join ', ')"
    Say "note: the update, in the traces: $((@(Get-Content (Join-Path $PWD 'out\installed.txt'), $after -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -match '^(update|waited|updated)' }) -join ' | '))"
    $newer = @(RunningFrom $target)
    if ($newer.Count -gt 0) { $script:p = $newer[0]; $script:h = $script:p.MainWindowHandle }
    Start-Sleep -Seconds 2
    Shot "45-after-update"
    foreach ($q in $newer) { [void]$q.CloseMainWindow() }
    Check "... and the new program closes like the old one" (WaitFor 20 { (RunningFrom $target).Count -eq 0 })
    foreach ($q in (RunningFrom $target)) { Stop-Process -Id $q.Id -Force }
    Start-Sleep -Seconds 2

    $code = -1
    $q = Start-Process -FilePath $installed -ArgumentList "--uninstall --quiet --remove-data --trace $(Quoted (Join-Path $PWD 'out\uninstall-quiet.txt'))" -PassThru
    $null = $q.Handle
    if ($q.WaitForExit(30000)) { $code = $q.ExitCode }
    Check "removed without a window, data too, the folder goes" ($code -eq 0 -and (WaitFor 45 { -not (Test-Path $target) })) "exit code $code; left: $(@(Get-ChildItem $target -Recurse -Name -ErrorAction Ignore) -join ', ')"
    Check "... with its shortcut and its entry in Installed apps" (WaitFor 5 { -not (Test-Path $startLink) -and -not (Registered) })
    Check "... while the folder it was in stays" (Test-Path (Join-Path $PWD "ci-install\$named"))
    if ($feedServer -and -not $feedServer.HasExited) { Stop-Process -Id $feedServer.Id -Force }
}

# ===== 9. Extensions (D-079) =====
# Added as a person adds them: on an extension's page in a store the top
# bar offers "Add to SKANPro"; a press fetches the extension, a panel says
# what it may do, "Add" puts it in. First from the test store on the test
# server (tools\ci\www\store, made by tools\dev\make-test-extensions.py): a
# test extension in version 1.0, and 1.1, which asks for one thing more and
# so waits for the person's yes. The program takes a store on this machine
# only when told (--extension-store). Then from the two real stores. What
# an extension's own pages see is asked through the engine's debugging
# port; what it costs is measured with none and with three.
$extId = "$(Get-Content 'tools\ci\www\store\id.txt' -ErrorAction Ignore)".Trim()
$store = "$site/store/"
$script:folder = Join-Path $PWD "ci-data-ext"
$script:updates = $false
# What the app last said of its extensions panel: its face ("list", "ask"
# or "failed"), its rows and where its parts are, in logical pixels.
function ExtPanelSaid {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "ext-panel" } | Select-Object -Last 1
    if (-not $line) { return $null }
    $f = $line -split "`t", 4
    if ($f[2] -ne "open") { return $null }
    $f[3] | ConvertFrom-Json
}
function ExtPanels { @(Lines "ext-panel").Count }
# A trace line matching $then after the first one matching $first.
function SaidAfter($first, $then) {
    $all = @(Get-Content $script:trace -ErrorAction Ignore)
    $from = -1
    for ($n = 0; $n -lt $all.Count; $n++) { if ($all[$n] -match $first) { $from = $n; break } }
    if ($from -lt 0) { return $false }
    for ($n = $from + 1; $n -lt $all.Count; $n++) { if ($all[$n] -match $then) { return $true } }
    return $false
}
# The page an extension names for its removal, as the engine's preferences
# hold it (where SKANPro reads it), or nothing.
function UninstallUrl($id) {
    $profileDir = Join-Path $script:folder "webview\EBWebView\Default"
    foreach ($name in @("Secure Preferences", "Preferences")) {
        $file = Join-Path $profileDir $name
        if (-not (Test-Path $file)) { continue }
        try { $prefs = Get-Content $file -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop } catch { continue }
        $named = $prefs.extensions.settings.$id.uninstall_url
        if ($named) { return "${name}: $named" }
    }
    return ""
}
function ExtPanelClick($name) {
    $said = ExtPanelSaid
    if (-not $said -or -not $said.parts.$name) { Say "note: the extensions panel has no part '$name' (the app last said: $(Last 'ext-panel'))"; return }
    $c = Center $said.parts.$name; Click $c[0] $c[1]
}
function OpenExtPanel {
    $opened = ExtPanels
    $b = Part "extensions"
    if (-not $b) { Say "note: there is no puzzle button in the top bar ($(Last 'top'))"; return }
    $c = Center $b; Click $c[0] $c[1]
    [void](WaitFor 3 { (ExtPanels) -gt $opened })
    Start-Sleep -Milliseconds 400
}
function ClosePanels { $gap = Gap; Click $gap[0] $gap[1]; Start-Sleep -Milliseconds 300 }
# What the extension's window traced, in one line.
function PopupLines { (Lines "ext-popup") -join "; " }
function PopupsShown { @(Lines "ext-popup" | Where-Object { $_ -like "ext-popup shown*" }).Count }
# SKANPro and its engine together, in MB of private memory.
function MemoryTotal { [math]::Round(((Get-Process | Where-Object { $_.ProcessName -match "skanpro|msedgewebview2" } | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB), 1) }
function EngineProcesses { @(Get-Process msedgewebview2 -ErrorAction Ignore).Count }
# How long a page took, from its start: DOMContentLoaded/load, in ms.
$LoadTiming = "(function () { var n = performance.getEntriesByType('navigation')[0]; return n ? Math.round(n.domContentLoadedEventEnd) + '/' + Math.round(n.loadEventEnd) : 'none'; })()"
function GoAndWait($address, $seconds) {
    $before = Loads
    Go $address
    [void](WaitFor $seconds { (Loads) -gt $before })
}
# The same pages, timed, with and without extensions: a test page three
# times and a real news site twice (the first visit fills the caches).
function TimeLoads($label) {
    [void][Native]::SetForegroundWindow($script:h)
    $times = @()
    foreach ($i in 1..3) {
        GoAndWait "$site/long.html" 15
        Start-Sleep -Milliseconds 400
        $times += AskPage "*/long.html" $LoadTiming
    }
    $real = @()
    foreach ($i in 1..2) {
        GoAndWait "https://vnexpress.net/" 45
        Start-Sleep -Seconds 3
        $real += AskPage "https://vnexpress.net/*" $LoadTiming
    }
    Say "note: page loads ${label} (DOMContentLoaded/load, ms from the start): $site/long.html $($times -join ' '); vnexpress.net $($real -join ' ')"
}
# The browser at rest on one test page: memory and processes.
function AtRest($label) {
    [void][Native]::SetForegroundWindow($script:h)
    CloseExtraTabs
    GoAndWait "$site/long.html" 15
    Start-Sleep -Seconds 10
    Memory "memory, ${label}, one test page:"
    return (MemoryTotal)
}
# Add an extension from its page in a store, as a person does.
function AddFromStore($address, $id, $label, $shot) {
    GoAndWait $address 45
    $offered = WaitFor 15 { ((Last "ext-pill") -eq "offer") -and ($null -ne (Part "addextension")) }
    Check "${label}: on its page in the store, the top bar offers to add it" $offered "the offer: '$(Last 'ext-pill')'; title '$(Title)'"
    if (-not $offered) { return $false }
    Start-Sleep -Milliseconds 600
    Shot "$shot-offer"
    $opened = ExtPanels
    $c = Center (Part "addextension"); Click $c[0] $c[1]
    $fetched = WaitFor 90 { Traced "ext-fetched`t$id" }
    Check "${label}: a press fetches it, checks its signatures and unpacks it" $fetched "fetched: $((Lines 'ext-fetched') -join '; '); failed: $((Lines 'ext-failed') -join '; ')"
    $asked = WaitFor 5 { ((ExtPanels) -gt $opened) -and ((ExtPanelSaid).face -eq "ask") }
    $said = ExtPanelSaid
    Check "${label}: ... then the panel asks, with what it may do" ($asked -and $said.parts.confirm -and $said.parts.cancel) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
    Start-Sleep -Milliseconds 500
    Shot "$shot-ask"
    ExtPanelClick "confirm"
    $added = WaitFor 30 { Traced "ext-added`t$id" }
    Check "${label}: 'Add' puts it in" $added "failed: $((Lines 'ext-add-failed') -join '; ')"
    Check "${label}: ... the panel lists it, and the offer says it is there" ((WaitFor 5 { (ExtPanelSaid).face -eq "list" }) -and (WaitFor 5 { SaidAfter "ext-added`t$id" "ext-pill`tdone" })) "the panel: $(Last 'ext-panel'); the offer: '$(Last 'ext-pill')'"
    Start-Sleep -Seconds 1
    if ((Last "ext-pill") -ne "done") { Say "note: ${label}: the extension opened a page of its own in front: '$(Title)' ($(Tabs))" }
    Start-Sleep -Milliseconds 500
    Shot "$shot-added"
    ClosePanels
    return $added
}
# Something on the extensions page, done as a press there would do it.
function ExtPage($script) { AskPage "*://localhost/extensions*" $script $true }

StartWatched "extensions" 9335 @("--extension-store", $store, "$site/long.html")
Check "extensions: the engine runs them, and the top bar has the puzzle button" ((WaitFor 20 { Traced "ext-engine`t" }) -and (WaitFor 5 { $null -ne (Part "extensions") })) "the engine: '$((Lines 'ext-engine') -join '; ')'; the top bar: $(Last 'top')"
Start-Sleep -Seconds 3
TimeLoads "with no extension"
$restNone = AtRest "no extension"
$processesNone = EngineProcesses

if (AddFromStore "$($store)detail/test/$extId" $extId "the test extension" "50-ext-test") {
    GoAndWait "$site/long.html" 15
    Start-Sleep -Milliseconds 500
    $seen = AskPage "*/long.html" "(document.documentElement.dataset.skanproTestExt || 'none') + ' ' + (document.documentElement.dataset.skanproTestExtMain || 'none')"
    Check "its scripts run in web pages, in its own world and in the page's" ($seen -eq "1.0 1") "the page says: '$seen'"
    Ctrl "T"
    [void](WaitFor 10 { (TabCount) -eq 2 })
    Start-Sleep -Seconds 1
    $inside = AskPage "*://localhost/newtab*" "(document.documentElement.dataset.skanproTestExt || 'none') + ' ' + (document.documentElement.dataset.skanproTestExtMain || 'none')"
    Check "... but not in SKANPro's own pages" ($inside -eq "none none") "the new tab page says: '$inside'"

    # Two tabs at one address, and the one in front is the older one: the
    # extension must be told which of them it is.
    GoAndWait "$site/long.html" 15
    Ctrl "1"
    [void](WaitFor 5 { (Tabs) -eq "2 0" })
    Start-Sleep -Seconds 1
    OpenExtPanel
    $said = ExtPanelSaid
    Check "the puzzle button lists it" ($said -and $said.face -eq "list" -and $said.rows -eq 1 -and $said.parts.'row(0)') "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
    Shot "51-ext-list"
    ExtPanelClick "row(0)"
    $shown = WaitFor 6 { (PopupsShown) -ge 1 }
    Start-Sleep -Milliseconds 800
    Shot "52-ext-popup"
    Check "a press on it opens the extension's window" $shown "the window: $(PopupLines)"
    Check "... at the size its page asks for" ((@(Lines "ext-popup" | Where-Object { $_ -like "ext-popup size *" }).Count -ge 1) -and -not ((Lines "ext-popup") -contains "ext-popup no size")) "the window: $(PopupLines)"
    $script:popupSays = ""
    [void](WaitFor 10 { $script:popupSays = AskPage "chrome-extension://$extId/popup.html*" "window.__skanproTestResult || ''" $false @("page", "other"); "$($script:popupSays)".StartsWith("{") })
    Say "note: what the extension's window found: $($script:popupSays)"
    $r = $null
    if ("$($script:popupSays)".StartsWith("{")) { $r = $script:popupSays | ConvertFrom-Json }
    Check "... SKANPro's helper is in its page" ($r -and $r.shim -eq "number") "it found: $($script:popupSays)"
    Check "... chrome.tabs says the tab in front is the active one, and no other" ($r -and @($r.activeCurrent).Count -eq 1 -and @($r.activeCurrent)[0] -eq "$site/long.html") "it found: $($script:popupSays)"
    Check "... the very tab in front, not the other one at the same address" ($r -and $r.where -eq "$site/long.html visible") "it found: $($script:popupSays)"
    Check "... and what the extension keeps works (written when it was installed)" ($r -and $r.storage.installs -eq 1 -and $r.storage.reason -eq "install" -and $r.storage.version -eq "1.0") "it found: $($script:popupSays)"
    Press $Esc
    Check "Escape closes the extension's window" (WaitFor 3 { Traced "ext-popup`tclosed`tasked" }) "the window: $(PopupLines)"
    $before = PopupsShown
    OpenExtPanel
    ExtPanelClick "row(0)"
    [void](WaitFor 6 { (PopupsShown) -gt $before })
    Start-Sleep -Milliseconds 600
    ClickPage
    Check "... and so does a click on the page" (WaitFor 3 { Traced "ext-popup`tclosed`tblur" }) "the window: $(PopupLines)"
    CloseExtraTabs

    # Its card on the extensions page.
    OpenExtPanel
    ExtPanelClick "manage"
    Check "the panel's 'Manage extensions' opens the extensions page in a tab" (WaitFor 8 { ((Title) -eq "$(Word 'ext.title') - SKANPro") -and ((TabCount) -eq 2) }) (State)
    Start-Sleep -Seconds 1
    $card = ExtPage "(function () { var c = document.querySelector('#ext-list .ext'); return c ? c.dataset.id + ' ' + c.querySelector('.ext-version').textContent + ' ' + c.querySelector('.switch').checked : 'none'; })()"
    Check "... with a card for it, switched on" ($card -eq "$extId 1.0 true") "the page: '$card'"
    Shot "53-ext-page"
    [void](ExtPage "document.querySelector('#ext-list .ext-options').click()")
    Check "its Options open the extension's settings in a tab" (WaitFor 8 { (Title) -eq "Test options - SKANPro" }) (State)
    Ctrl "W"
    [void](WaitFor 5 { (Title) -eq "$(Word 'ext.title') - SKANPro" })
    [void](ExtPage "document.querySelector('#ext-list .switch').click()")
    Check "its switch turns it off" (WaitFor 5 { Traced "ext-enabled`t$extId`tfalse" }) "$((Lines 'ext-enabled') -join '; ')"
    Ctrl "1"
    GoAndWait "$site/long.html" 15
    Start-Sleep -Milliseconds 500
    $seen = AskPage "*/long.html" "(document.documentElement.dataset.skanproTestExt || 'none')"
    Check "... and then its scripts stay out of pages" ($seen -eq "none") "the page says: '$seen'"
    Ctrl "2"
    [void](WaitFor 5 { (Title) -eq "$(Word 'ext.title') - SKANPro" })
    [void](ExtPage "document.querySelector('#ext-list .switch').click()")
    Check "... and on again" (WaitFor 5 { Traced "ext-enabled`t$extId`ttrue" }) "$((Lines 'ext-enabled') -join '; ')"

    # A newer version that asks for more: it waits on the page for a yes,
    # and what the extension kept is still there after it.
    $answers = Join-Path $PWD "tools\ci\www\store\update"
    Copy-Item (Join-Path $answers "$extId-1.1.xml") (Join-Path $answers "$extId.xml") -Force
    [void](ExtPage "document.getElementById('ext-look').click()")
    Check "'Check for updates' finds 1.1, which asks for more and so waits" (WaitFor 30 { Traced "ext-update-waits`t$extId`t1.1" }) "found: $((Lines 'ext-update-found') -join '; '); failed: $((Lines 'ext-update-failed') -join '; ')"
    Start-Sleep -Seconds 1
    $waits = ExtPage "(document.querySelector('#ext-list .ext-wait') || {}).textContent || 'none'"
    Check "... its card says so, with what more it asks for" ($waits -ne "none" -and $waits -like "*1.1*") "the page: '$waits'"
    Shot "54-ext-update-waits"
    [void](ExtPage "document.querySelector('#ext-list .ext-wait button').click()")
    Check "'Update' puts 1.1 in" (WaitFor 30 { Traced "ext-updated`t$extId`t1.1" }) "failed: $((Lines 'ext-add-failed') -join '; ')"
    Ctrl "1"
    Start-Sleep -Seconds 1
    $before = PopupsShown
    OpenExtPanel
    ExtPanelClick "row(0)"
    [void](WaitFor 6 { (PopupsShown) -gt $before })
    $script:popupSays = ""
    [void](WaitFor 10 { $script:popupSays = AskPage "chrome-extension://$extId/popup.html*" "window.__skanproTestResult || ''" $false @("page", "other"); "$($script:popupSays)".StartsWith("{") })
    Say "note: what the extension's window found after the update: $($script:popupSays)"
    $r = $null
    if ("$($script:popupSays)".StartsWith("{")) { $r = $script:popupSays | ConvertFrom-Json }
    Check "... and what the extension kept is still there (the engine says it was updated, not installed anew)" ($r -and $r.storage.installs -eq 2 -and $r.storage.reason -eq "update" -and $r.storage.version -eq "1.1") "it found: $($script:popupSays)"
    Shot "55-ext-popup-1.1"
    Press $Esc
    Start-Sleep -Milliseconds 500
}

# The real stores. What the stores serve changes over time, but their
# packages are the ones every Chrome and Edge installs.
$chromeDark = "eimadpbcbfnmbkopoojfekhnkhdbieeh"; $chromeTranslate = "aapbdbdomjkkjkaonfhkkikfgjllcleb"; $edgeDark = "ifoakfbpdcdoeenechcleahebpibofpc"
[void](AddFromStore "https://chromewebstore.google.com/detail/dark-reader/$chromeDark" $chromeDark "Dark Reader, from the Chrome Web Store" "56-ext-chrome")
[void](AddFromStore "https://chromewebstore.google.com/detail/google-translate/$chromeTranslate" $chromeTranslate "Google Translate, from the Chrome Web Store" "57-ext-chrome2")
if (AddFromStore "https://microsoftedge.microsoft.com/addons/detail/dark-reader/$edgeDark" $edgeDark "Dark Reader, from Edge Add-ons" "58-ext-edge") {
    # Two Dark Readers would both darken every page: the Edge one goes again.
    if ((Title) -ne "$(Word 'ext.title') - SKANPro") { OpenExtPanel; ExtPanelClick "manage"; [void](WaitFor 8 { (Title) -eq "$(Word 'ext.title') - SKANPro" }) }
    Start-Sleep -Seconds 1
    # Dark Reader names a page for its removal (chrome.runtime.setUninstallURL).
    # The engine writes it into its preferences some seconds later; SKANPro
    # reads it there, to open that page in a tab rather than leave it in a
    # window of the engine's own (run 29 found one there).
    $script:named = ""
    $waited = [Diagnostics.Stopwatch]::StartNew()
    [void](WaitFor 25 { $script:named = UninstallUrl $edgeDark; [bool]$script:named })
    Say "note: the page Dark Reader names for its removal, in the engine's preferences after $([int]$waited.Elapsed.TotalSeconds) s: '$($script:named)'"
    $windowsBefore = EngineWindows
    $pressed = ExtPage "(function () { var b = document.querySelector('#ext-list .ext[data-id=$edgeDark] .btn.danger'); if (!b) return 'none'; b.click(); b.click(); return 'pressed twice'; })()"
    Check "Remove on its card, pressed twice, removes it" ((WaitFor 10 { Traced "ext-removed`t$edgeDark" }) -and $pressed -eq "pressed twice") "the page: '$pressed'; $((Lines 'ext-removed') -join '; ')"
    Check "... and its files go" (WaitFor 15 { -not (Test-Path (Join-Path $script:folder "extensions\$edgeDark")) }) "left: $(@(Get-ChildItem (Join-Path $script:folder "extensions\$edgeDark") -Recurse -Name -ErrorAction Ignore) -join ', ')"
    Check "... and the page it names for its removal opens in a tab of SKANPro, not in a window of the engine's" (WaitFor 10 { Traced "ext-stray`t$edgeDark`t.*closed, opened in a tab" }) "the app: $((Lines 'ext-stray') -join '; '); the engine's windows before: '$windowsBefore', now: '$(EngineWindows)'"
    Start-Sleep -Seconds 2
    Say "note: after the removal: the engine's windows '$(EngineWindows)'; the window in front '$(Title)'; tabs $(Tabs)"
    Shot "58-ext-edge-removed"
}

# ----- the person's own extensions (D-180) -----
# Made on this computer, as a developer makes one: a folder with a manifest
# and a script, loaded in developer mode with the extensions page's "Load
# unpacked" through the system's own dialog (the path written into its name
# box and its OK pressed, by Windows messages). The folder has Vietnamese
# letters and spaces in its name, as the owner's do. Then changed and
# loaded again with "Reload", a .zip of another one through "Add from a
# .crx or .zip file", a folder that holds no extension, and both removed.
function OwnExtension($folder, $name, $version, $mark, $value) {
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
    $manifest = "{ `"manifest_version`": 3, `"name`": `"$name`", `"version`": `"$version`", `"content_scripts`": [ { `"matches`": [ `"<all_urls>`" ], `"js`": [ `"mark.js`" ], `"run_at`": `"document_start`" } ] }"
    [System.IO.File]::WriteAllText((Join-Path $folder "manifest.json"), $manifest)
    [System.IO.File]::WriteAllText((Join-Path $folder "mark.js"), "document.documentElement.dataset.$mark = '$value';")
}
# Answers the dialog SKANPro has up with a path. A folder dialog may go into
# the folder rather than pick it: then OK with nothing written picks the
# folder it shows. A dialog still up after that is cancelled.
function AnswerDialog($path, $shot) {
    $script:dialog = [IntPtr]::Zero
    if (-not (WaitFor 10 { $script:dialog = [Native]::DialogOf($script:p.Id); $script:dialog -ne [IntPtr]::Zero })) { return "no dialog came" }
    Start-Sleep -Milliseconds 900
    $said = "'$([Native]::TitleOf($script:dialog))': "
    if ($shot) { Shot $shot }
    $said += [Native]::Choose($script:dialog, $path)
    if (WaitFor 4 { [Native]::DialogOf($script:p.Id) -eq [IntPtr]::Zero }) { return $said }
    $d = [Native]::DialogOf($script:p.Id)
    $said += "; still up, holding '$([Native]::NameIn($d))'; again with nothing written: $([Native]::Choose($d, ''))"
    if (WaitFor 4 { [Native]::DialogOf($script:p.Id) -eq [IntPtr]::Zero }) { return $said }
    [Native]::Cancel([Native]::DialogOf($script:p.Id))
    [void](WaitFor 4 { [Native]::DialogOf($script:p.Id) -eq [IntPtr]::Zero })
    return "$said; still up, so cancelled"
}
# What the page at the test address says the person's own scripts did.
$OwnMarks = "(document.documentElement.dataset.skanproOwn || 'none') + ' ' + (document.documentElement.dataset.skanproOwnZip || 'none')"
function OwnMarksNow {
    Ctrl "2"
    GoAndWait "$site/long.html" 15
    Start-Sleep -Milliseconds 500
    $seen = AskPage "*/long.html" $OwnMarks
    Ctrl "1"
    [void](WaitFor 5 { (Title) -eq "$(Word 'ext.title') - SKANPro" })
    Start-Sleep -Milliseconds 500
    return $seen
}
# The card of an extension on the page: its version, whether it has the
# "Added by you" badge and the Reload button, and the start of its chips.
function OwnCard($id) {
    ExtPage "(function () { var c = document.querySelector('#ext-list .ext[data-id=$id]'); if (!c) return 'none'; return c.querySelector('.ext-version').textContent + ' ' + !!c.querySelector('.ext-badge') + ' ' + !!c.querySelector('.ext-reload') + ' ' + c.querySelectorAll('.ext-chip').length; })()"
}
$ownRoot = Join-Path $PWD "ci-own"
$ownName = "SKANPro t$([char]0x1EF1) l$([char]0xE0)m"
$ownDir = Join-Path $ownRoot "D$([char]0x1EF1) $([char]0xE1)n c$([char]0x1EE7)a t$([char]0xF4)i"
$zipDir = Join-Path $ownRoot "zip-source"
$zipFile = Join-Path $ownRoot "own-test.zip"
$noneDir = Join-Path $ownRoot "not an extension"
Remove-Item $ownRoot -Recurse -Force -ErrorAction Ignore
OwnExtension $ownDir $ownName "1.0" "skanproOwn" "first"
OwnExtension $zipDir "SKANPro zip" "2.0" "skanproOwnZip" "zip"
Compress-Archive -Path (Join-Path $zipDir "*") -DestinationPath $zipFile -Force
New-Item -ItemType Directory -Path $noneDir -Force | Out-Null
[System.IO.File]::WriteAllText((Join-Path $noneDir "readme.txt"), "Nothing to load here.")
# The extensions page in the first tab, the test page in the second.
[void][Native]::SetForegroundWindow($script:h)
CloseExtraTabs
Go "skanpro://extensions"
[void](WaitFor 10 { (Title) -eq "$(Word 'ext.title') - SKANPro" })
Ctrl "T"
[void](WaitFor 10 { (TabCount) -eq 2 })
GoAndWait "$site/long.html" 15
Ctrl "1"
[void](WaitFor 5 { (Title) -eq "$(Word 'ext.title') - SKANPro" })
Start-Sleep -Seconds 1
# How tall the bar with the buttons is, and whether a press can reach them.
$OwnBar = "(function () { var b = document.getElementById('ext-dev-bar'); return b ? Math.round(b.getBoundingClientRect().height) + ' ' + (b.inert ? 'shut' : 'open') : 'none'; })()"
$hidden = ExtPage $OwnBar
[void](ExtPage "(function () { var s = document.getElementById('ext-dev'); if (!s.checked) s.click(); return s.checked; })()")
$script:bar = ""
$shown = WaitFor 5 { $script:bar = ExtPage $OwnBar; $script:bar -match '^([4-9]\d|\d{3}) open$' }
Check "own extensions: the buttons for them are hidden until developer mode is on, and show when it is" ($hidden -match '^[01] shut$' -and $shown) "the bar before: '$hidden', after: '$($script:bar)'"
Start-Sleep -Milliseconds 600
Shot "58a-ext-own-developer"
Check "... and the switch is kept in the settings" (WaitFor 5 { (Get-Content (Join-Path $script:folder "settings.json") -Raw -ErrorAction Ignore) -match '"ext_developer":\s*true' }) "settings.json: $((Get-Content (Join-Path $script:folder 'settings.json') -Raw -ErrorAction Ignore) -replace '\s+', ' ')"

[void](ExtPage "document.getElementById('ext-own-folder').click()")
$asked = WaitFor 5 { Traced "ext-own-asked`tfolder" }
$answered = AnswerDialog $ownDir "58b-ext-own-dialog"
Say "note: the folder dialog: $answered"
$loaded = WaitFor 30 { Traced "ext-own`t" }
$ownId = ((Last "ext-own") -split " ")[0]
$added = $ownId -and (WaitFor 20 { Traced "ext-added`t$ownId" })
Check "'Load unpacked' asks the system's folder dialog, and the folder picked there goes in" ($asked -and $loaded -and $added) "asked: $asked; the dialog: $answered; picked: $((Lines 'ext-own-picked') -join '; '); copied: $((Lines 'ext-own') -join '; '); failed: $((Lines 'ext-own-failed') -join '; ') $((Lines 'ext-add-failed') -join '; ')"
Check "... copied into SKANPro's own folder, under an id made from where it is" ($ownId -match '^[a-p]{32}$' -and (Test-Path (Join-Path $script:folder "extensions\$ownId\1.0\manifest.json"))) "id '$ownId'; there: $(@(Get-ChildItem (Join-Path $script:folder "extensions\$ownId") -Recurse -Name -ErrorAction Ignore) -join ', ')"
Check "... while the person's folder is left as it was" (-not (Select-String -Path (Join-Path $ownDir "manifest.json") -Pattern '"key"' -Quiet) -and @(Get-ChildItem $ownDir -Name).Count -eq 2) "in it: $(@(Get-ChildItem $ownDir -Name) -join ', ')"
Start-Sleep -Seconds 1
$card = OwnCard $ownId
Check "... its card says it was added by the person, and has Reload, its id and where it is from" ($card -eq "1.0 true true 2") "the card: '$card'"
$sight = ExtPage "(function () { var c = document.querySelector('#ext-list .ext[data-id=$ownId]'); if (!c) return 'none'; var r = c.getBoundingClientRect(); return String(r.top >= 0 && r.bottom <= innerHeight) + ' ' + c.classList.contains('landed'); })()"
Check "... and the page brings that card into sight, lit up" ($sight -eq "true true") "the card in sight, lit: '$sight'"
Shot "58c-ext-own-card"
$seen = OwnMarksNow
Check "... and its script runs in web pages" ($seen -eq "first none") "the page says: '$seen'"

# Its script changed where it is, its version not (as a developer works),
# and loaded again: the same id.
OwnExtension $ownDir $ownName "1.0" "skanproOwn" "changed"
[void](ExtPage "document.querySelector('#ext-list .ext[data-id=$ownId] .ext-reload').click()")
$again = WaitFor 30 { Traced "ext-updated`t$ownId`t1.0" }
Check "'Reload' on its card copies the changed folder again, under the same id, its version unchanged" ($again -and (Traced "ext-own-reload`t$ownId")) "reload: $((Lines 'ext-own-reload') -join '; '); copied: $((Lines 'ext-own') -join '; '); updated: $((Lines 'ext-updated') -join '; '); failed: $((Lines 'ext-own-failed') -join '; ') $((Lines 'ext-add-failed') -join '; ')"
$seen = OwnMarksNow
Check "... and pages get the changed script" ($seen -eq "changed none") "the page says: '$seen'"
Check "... and the copy it replaced is gone" (WaitFor 10 { @(Get-ChildItem (Join-Path $script:folder "extensions\$ownId") -Directory -Name -ErrorAction Ignore).Count -eq 1 }) "there: $(@(Get-ChildItem (Join-Path $script:folder "extensions\$ownId") -Name -ErrorAction Ignore) -join ', ')"

# A .zip, through the other button.
$before = @(Lines "ext-own").Count
[void](ExtPage "document.getElementById('ext-own-file').click()")
$asked = WaitFor 5 { Traced "ext-own-asked`tfile" }
$answered = AnswerDialog $zipFile "58d-ext-own-file-dialog"
Say "note: the file dialog: $answered"
[void](WaitFor 30 { (@(Lines "ext-own").Count -gt $before) -or (Traced "ext-own-failed`t") })
$zipId = ((Last "ext-own") -split " ")[0]
$added = $zipId -and $zipId -ne $ownId -and (WaitFor 20 { Traced "ext-added`t$zipId" })
Check "'Add from a .crx or .zip file' takes a .zip of one" ($asked -and $added) "asked: $asked; the dialog: $answered; picked: $((Lines 'ext-own-picked') -join '; '); copied: $((Lines 'ext-own') -join '; '); failed: $((Lines 'ext-own-failed') -join '; ') $((Lines 'ext-add-failed') -join '; ')"
$seen = OwnMarksNow
Check "... and its script runs too" ($seen -eq "changed zip") "the page says: '$seen'"

# A folder with no extension in it: said on the page, in words.
$ownFails = @(Lines "ext-own-failed").Count
[void](ExtPage "document.getElementById('ext-own-folder').click()")
$answered = AnswerDialog $noneDir ""
$failed = WaitFor 15 { @(Lines "ext-own-failed").Count -gt $ownFails }
Start-Sleep -Seconds 1
$box = ExtPage "(function () { var b = document.getElementById('ext-own-failed'); return b.hidden ? 'hidden' : document.getElementById('ext-own-failed-why').textContent; })()"
Check "a folder with no extension in it is refused, and the page says why in words" ($failed -and $box -eq (Word 'ext.own.why.no_manifest')) "the dialog: $answered; failed: $((Lines 'ext-own-failed') -join '; '); the page: '$box'"
Shot "58e-ext-own-failed"
[void](ExtPage "document.getElementById('ext-own-dismiss').click()")
Check "... until it is put away" (WaitFor 5 { (ExtPage "String(document.getElementById('ext-own-failed').hidden)") -eq "true" }) ""

# Both removed: their copies go, the person's folders stay.
foreach ($id in @($ownId, $zipId)) {
    if (-not $id) { continue }
    $pressed = ExtPage "(function () { var b = document.querySelector('#ext-list .ext[data-id=$id] .btn.danger'); if (!b) return 'none'; b.click(); b.click(); return 'pressed twice'; })()"
    Check "Remove takes the person's own one out ($id)" ((WaitFor 10 { Traced "ext-removed`t$id" }) -and $pressed -eq "pressed twice") "the page: '$pressed'; $((Lines 'ext-removed') -join '; ')"
    Check "... its copy goes" (WaitFor 15 { -not (Test-Path (Join-Path $script:folder "extensions\$id")) }) "left: $(@(Get-ChildItem (Join-Path $script:folder "extensions\$id") -Recurse -Name -ErrorAction Ignore) -join ', ')"
}
Check "... and the person's own folder and file are still there" ((Test-Path (Join-Path $ownDir "manifest.json")) -and (Test-Path $zipFile)) ""
[void](ExtPage "(function () { var s = document.getElementById('ext-dev'); if (s.checked) s.click(); return s.checked; })()")
CloseExtraTabs
Say "note: the extensions the engine had at the end: $((Lines 'ext-engine') -join '; '); added $((Lines 'ext-added') -join '; '); updated $((Lines 'ext-updated') -join '; '); failed $((Lines 'ext-add-failed') -join '; ') $((Lines 'ext-failed') -join '; ')"

# What three extensions cost: the same pages as before, and the browser
# at rest.
TimeLoads "with three extensions (the test one, Dark Reader, Google Translate)"
$restThree = AtRest "three extensions"
Say "note: at rest on one test page, SKANPro with its engine: $restNone MB in $processesNone of the engine's processes with no extension, $restThree MB in $(EngineProcesses) with three"
Shot "59-ext-three"

# A second start: the engine and SKANPro still agree. The engine also
# lists its own (its PDF viewer and the like), which SKANPro leaves alone.
$kept = @(Lines "ext-added").Count - @(Lines "ext-removed").Count
StopApp
StartApp "extensions-again" @("--window-size", "900x620", "--extension-store", $store)
$agreed = WaitFor 20 { (Last "ext-engine") -match '^\d+ again 0 unknown 0 gone 0 other \d+$' }
# (What -match finds inside WaitFor's block stays there: matched again here.)
$ours = if ((Last "ext-engine") -match '^(\d+) again 0 unknown 0 gone 0 other (\d+)$') { [int]$Matches[1] - [int]$Matches[2] } else { -1 }
Check "after a restart the engine still has them, as SKANPro does, and SKANPro leaves the engine's own alone" ($agreed -and $ours -eq $kept -and -not (Traced "ext-dropped")) "SKANPro had $kept; the engine: '$((Lines 'ext-engine') -join '; ')'; dropped: $((Lines 'ext-dropped') -join '; ')"
GoAndWait "$site/long.html" 15
Start-Sleep -Milliseconds 500
$seen = AskPage "*/long.html" "(document.documentElement.dataset.skanproTestExt || 'none')"
Say "note: after the restart (no debugging port this time, so the page cannot be asked): '$seen'"
OpenExtPanel
$said = ExtPanelSaid
Check "... and the puzzle button lists them all" ($said -and $said.face -eq "list" -and $said.rows -eq $kept) "SKANPro had $kept; the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
Shot "60-ext-after-restart"
ClosePanels
StopApp
# The store's answer as it was, for a run after this one on the same copy.
if (Test-Path (Join-Path $PWD "tools\ci\www\store\update\$extId.xml")) { & git checkout -- "tools/ci/www/store/update/$extId.xml" 2>$null }

# ----- a theme from the store (D-082) -----
# Added from its page in the test store as an extension is, but the panel
# asks "Use theme?" and nothing of it goes to the engine: its colours go on
# the top bar and the dock (the frame's colour comes from its picture, as
# Chrome takes it, since the theme gives none) and its picture onto the new
# tab page, where the theme puts it. It stays after a restart; "Remove
# theme" in the settings takes it off.
$themeId = "$(Get-Content 'tools\ci\www\store\theme-id.txt' -ErrorAction Ignore)".Trim()
function ThemeSaid { "the app said: $(@((Lines 'theme-on') + (Lines 'theme-refused') + (Lines 'theme-off') + (Lines 'ext-failed')) -join '; ')" }
StartWatched "theme" 9337 @("--extension-store", $store, "$site/long.html")
Start-Sleep -Seconds 1
# The top bar's ground is the page's colour (D-092): read once the page has
# said it, and the ground has faded to it.
[void](WaitFor 5 { (Last "band") -ne "" }); Start-Sleep -Milliseconds 600
$barBefore = BarColour; $dockBefore = DockColour
Say "note: before a theme: the top bar $barBefore, the dock $dockBefore"
GoAndWait "$($store)detail/theme/$themeId" 45
$offered = WaitFor 15 { ((Last "ext-pill") -eq "offer") -and ($null -ne (Part "addextension")) }
Check "a theme: on its page in the store, the top bar offers to add it" $offered "the offer: '$(Last 'ext-pill')'; title '$(Title)'"
if ($offered) {
    $opened = ExtPanels
    $c = Center (Part "addextension"); Click $c[0] $c[1]
    Check "... a press fetches it and checks its signatures" (WaitFor 60 { Traced "ext-fetched`t$themeId" }) "fetched: $((Lines 'ext-fetched') -join '; '); failed: $((Lines 'ext-failed') -join '; ')"
    $asked = WaitFor 5 { ((ExtPanels) -gt $opened) -and ((ExtPanelSaid).face -eq "theme") }
    $said = ExtPanelSaid
    Check "... then the panel asks 'Use theme?' and says what changes: the bars, the pages, the new tab page's picture" ($asked -and $said.rows -eq 3 -and $said.parts.confirm -and $said.parts.cancel) "the panel: $($said | ConvertTo-Json -Compress -Depth 4)"
    Start-Sleep -Milliseconds 500
    Shot "61-theme-ask"
    ExtPanelClick "confirm"
    Check "'Use theme' puts it on: the toolbar's colour from the theme, the frame's from its picture" (WaitFor 10 { Traced "theme-on`t$themeId`t#E8F0FE`t#1A73E8`tpicture" }) (ThemeSaid)
    Check "... the engine is not given it, and its package goes once its picture is kept" ((-not (Traced "ext-added`t$themeId")) -and (WaitFor 5 { -not (Test-Path (Join-Path $script:folder "extensions\$themeId")) }) -and (Test-Path (Join-Path $script:folder "wallpaper\theme"))) "added: $((Lines 'ext-added') -join '; '); its package's folder: $(Test-Path (Join-Path $script:folder "extensions\$themeId")); its picture kept: $(Test-Path (Join-Path $script:folder 'wallpaper\theme'))"
    Check "... and the offer says it is in use" (WaitFor 5 { (Last "ext-pill") -eq "done" }) "the offer: '$(Last 'ext-pill')'"
    Start-Sleep -Milliseconds 800
    $bar = BarColour; $dock = DockColour
    Check "... the top bar takes the theme's colour" (Near $bar "#E8F0FE" 6) "the top bar: $bar (before: $barBefore)"
    Check "... and the dock its frame's" (Near $dock "#1A73E8" 24) "the dock: $dock (before: $dockBefore)"
    Shot "62-theme-on"
    Ctrl "T"
    Check "... its picture is drawn on the new tab page" (WaitFor 15 { Traced "`twallpaper-drawn`t1200$" }) (PictureSaid)
    Start-Sleep -Milliseconds 800
    $placed = AskPage "*://localhost/newtab*" "document.documentElement.dataset.wallpaper + ' ' + getComputedStyle(document.getElementById('placed')).backgroundPosition + ' ' + getComputedStyle(document.documentElement).backgroundColor"
    Check "... where the theme puts it (the middle of the bottom), on the theme's ground" ($placed -eq "placed 50% 100% rgb(40, 30, 60)") "the page: '$placed'"
    # The eyes would sit on the picture: they go up to the calmest place at
    # the top of the page instead (D-132), and the search box stays put.
    $script:perch = ""
    [void](WaitFor 5 { $script:perch = AskPage "*://localhost/newtab*" "(document.getElementById('mascot').dataset.perch || 'none') + ' ' + Math.round(document.getElementById('mascot').getBoundingClientRect().top) + ' ' + Math.round(document.getElementById('mascot').getBoundingClientRect().width)"; $script:perch -match '^\S+ ([0-9]|1[0-9]|2[0-9]) 112$' })
    Check "... and the eyes go up out of its way, to the top of the page" ($script:perch -match '^\S+ ([0-9]|1[0-9]|2[0-9]) 112$' -and $script:perch -notlike "none *") "the page (where, top, width): '$($script:perch)'"
    Shot "63-theme-newtab"
}
StopApp
StartWatched "theme-again" 9338 @("--extension-store", $store, "$site/long.html")
Start-Sleep -Seconds 1
$bar = BarColour
Check "after a restart the theme is still on" ((Near $bar "#E8F0FE" 6) -and -not (Traced "theme-off")) "the top bar: $bar; $(ThemeSaid)"
Go "skanpro://settings"
[void](WaitFor 10 { (Title) -eq "$(Word 'settings.title') - SKANPro" })
Start-Sleep -Seconds 1
$row = AskPage "*://localhost/settings*" "document.getElementById('store-theme-hint').textContent + ' | ' + !document.getElementById('store-theme-remove').hidden"
Check "the settings name it and offer to remove it" ($row -like "*SKANPro Test Theme* | True") "the page: '$row'"
Shot "64-theme-settings"
[void](AskPage "*://localhost/settings*" "document.getElementById('store-theme-remove').click()" $true)
Check "'Remove theme' takes it off" (WaitFor 5 { Traced "theme-off" }) (ThemeSaid)
# On the page it was read on before the theme: the ground is that page's
# colour again (D-092), not the theme's.
$bands = @(Lines "band").Count
GoAndWait "$site/long.html" 15
[void](WaitFor 5 { @(Lines "band").Count -gt $bands }); Start-Sleep -Milliseconds 800
$bar = BarColour
Check "... the top bar has its own colour again" ((Near $bar $barBefore 6) -and -not (Near $bar "#E8F0FE" 3)) "the top bar: $bar (before the theme: $barBefore)"
Check "... and the theme's picture goes" (WaitFor 5 { -not (Test-Path (Join-Path $script:folder "wallpaper\theme")) }) "left: $(@(Get-ChildItem (Join-Path $script:folder 'wallpaper') -Name -ErrorAction Ignore) -join ', ')"
Shot "65-theme-removed"
StopApp

# ===== 10. Frames on the screen's beat (D-085) =====
# The shell (top bar, dock, panels) begins each frame just after the screen
# refreshes, so every refresh shows one new frame; before D-085 a timer at
# the screen's rate paced them, which drifts against the screen. Each way in
# turn, twice (the timer by --frame-timer), in a fresh profile with four
# tabs: the pointer swept along the dock and back for a few seconds, so the
# tiles swell under it. The trace has a "beat" line a frame (app.rs
# trace_frame):
# how many refreshes after the frame before it it was handed over. 1 is on
# time; 0, a frame no one saw; 2 or more, a refresh that showed the frame
# before once more.
function FrameCount($name, $from) {
    $all = @(Get-Content (Join-Path $PWD "out\$name.txt") -ErrorAction Ignore | Select-Object -Skip $from | Where-Object { ($_ -split "`t")[1] -eq "beat" } | ForEach-Object { ,($_ -split "`t") })
    $counted = @($all | Where-Object { $_[3] -ne "-" })
    $paints = @($all | ForEach-Object { [int]$_[4] } | Sort-Object)
    [pscustomobject]@{
        Way = $name; Frames = $all.Count; Counted = $counted.Count
        OnTime = @($counted | Where-Object { $_[3] -eq "1" }).Count
        Unseen = @($counted | Where-Object { $_[3] -eq "0" }).Count
        Late = @($counted | Where-Object { [int]$_[3] -ge 2 }).Count
        PaintMedian = $(if ($paints.Count) { $paints[[int][math]::Floor($paints.Count / 2)] } else { -1 })
        Paint95 = $(if ($paints.Count) { $paints[[int][math]::Floor(($paints.Count - 1) * 0.95)] } else { -1 })
        Paces = (@($all | ForEach-Object { $_[2] } | Group-Object | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ", ")
        Refresh = "$(@($all | Where-Object { $_[5] -and $_[5] -ne '-' } | ForEach-Object { $_[5] } | Select-Object -First 1))"
    }
}
function OnTimeShare($row) { if ($row.Counted -gt 0) { 100.0 * $row.OnTime / $row.Counted } else { 0.0 } }
$frameRows = @()
foreach ($way in @("blank-1", "timer-1", "timer-2", "blank-2")) {
    $script:folder = Join-Path $PWD "ci-data-frames-$way"
    $more = @("--window-size", "1000x660")
    if ($way -like "timer*") { $more += "--frame-timer" }
    StartApp "frames-$way" ($more + @("$site/long.html?a", "$site/long.html?b", "$site/long.html?c", "$site/long.html?d"))
    [void](WaitFor 20 { (TabCount) -ge 4 })
    # The tiles turn while their pages load: the sweep begins once they rest.
    Start-Sleep -Seconds 4
    $first = TabRect 0; $last = TabRect 3
    if (-not $first -or -not $last) {
        Say "note: frames, ${way}: the dock's tiles could not be found (tabs: $(Tabs))"
        StopApp
        continue
    }
    $from = @(Get-Content $script:trace -ErrorAction Ignore).Count
    $y = $first[1] + $first[3] / 2
    $x0 = $first[0] - 20; $x1 = $last[0] + $last[2] + 20
    $until = (Get-Date).AddSeconds(5)
    $step = 0
    while ((Get-Date) -lt $until) {
        $phase = ($step % 100) / 50.0
        $along = $(if ($phase -le 1) { $phase } else { 2 - $phase })
        $at = ToScreen ($x0 + ($x1 - $x0) * $along) $y
        [Native]::MoveTo($at[0], $at[1])
        Start-Sleep -Milliseconds 10
        $step++
    }
    Start-Sleep -Milliseconds 800
    Shot "66-frames-$way"
    StopApp
    $row = FrameCount "frames-$way" $from
    $frameRows += $row
    Say ("note: frames, {0}: {1} frames while the pointer swept the dock ({2}); of {3} after another, {4} on time, {5} never seen, {6} after a refresh that showed the one before again; painting took {7} us (median), {8} us (95th percentile); a refresh lasts {9} us" -f $way, $row.Frames, $row.Paces, $row.Counted, $row.OnTime, $row.Unseen, $row.Late, $row.PaintMedian, $row.Paint95, $row.Refresh)
}
$blankRows = @($frameRows | Where-Object { $_.Way -like "frames-blank*" -or $_.Way -like "blank*" })
$timerRows = @($frameRows | Where-Object { $_.Way -like "frames-timer*" -or $_.Way -like "timer*" })
if ($blankRows.Count -gt 0 -and $timerRows.Count -gt 0) {
    $blankPaced = @($blankRows | Where-Object { $_.Paces -like "blank *" -and $_.Paces -notlike "*timer*" }).Count -eq $blankRows.Count
    Check "the shell's frames are begun on the screen's refresh (D-085)" $blankPaced "paced: $(@($blankRows | ForEach-Object { $_.Paces }) -join ' | ')"
    $blankShare = (($blankRows | ForEach-Object { OnTimeShare $_ }) | Measure-Object -Average).Average
    $timerShare = (($timerRows | ForEach-Object { OnTimeShare $_ }) | Measure-Object -Average).Average
    Check "... and come on time at least as often as by the timer" ($blankShare -ge $timerShare - 2) ("on time: {0:n1} percent on the screen's beat, {1:n1} percent by the timer" -f $blankShare, $timerShare)
} else {
    Say "note: frames: too few runs to compare ($($frameRows.Count))"
}

# ===== 11. Saved passwords (D-110 to D-112) =====
# A sign-in on a test page, as a person does it: the name, the password,
# the button (tools\ci\www\login.html, which signs in by itself: the form
# goes and nothing is sent, so the password reaches no address and no
# log). SKANPro offers to keep it in a bubble under the top bar; the app
# says where the bubble's buttons are ("pw-box", places only). "Save" keeps
# it in passwords.vault, sealed with a key that Windows keeps for this
# person alone (DPAPI, passwords.key). After a restart the name field
# offers it in a list under the field, and a press there fills both
# fields. The passwords page lists it; showing it asks Windows Hello first,
# which this machine has not got: then nothing is shown and the page says
# how to set Hello up. The password is made for this run and looked for in
# every trace and log at the end: it must be in none.
$script:folder = Join-Path $PWD "ci-data-passwords"
$script:updates = $false
$pwName = "anna"
$pwSecret = "Ci-pw-" + [guid]::NewGuid().ToString("N").Substring(0, 10)
function BoxSaid {
    $line = Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq "pw-box" } | Select-Object -Last 1
    if (-not $line) { return $null }
    ($line -split "`t", 3)[2] | ConvertFrom-Json
}
function BoxClick($name) {
    $said = BoxSaid
    if (-not $said -or -not $said.parts.$name) { Say "note: the passwords box has no part '$name' (the app last said: $(Last 'pw-box'))"; return }
    $c = Center $said.parts.$name; Click $c[0] $c[1]
}
function PwSaid { "the app said: $(@(Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -like 'pw-*' -and ($_ -split "`t")[1] -ne 'pw-box' } | ForEach-Object { (($_ -split "`t") | Select-Object -Skip 1) -join ' ' }) -join '; ')" }
$pwTyped = "Login: $($pwName.Length) $($pwSecret.Length) - SKANPro"
StartApp "passwords-1" @("--window-size", "1000x660", "$site/login.html")
Check "(the sign-in page)" (WaitFor 10 { (Title) -like "Login*" }) (State)
Start-Sleep -Milliseconds 500
PageButton 0
TypeText $pwName
PageButton 1
TypeText $pwSecret
Check "(the name and the password typed in)" (WaitFor 3 { (Title) -eq $pwTyped }) (State)
PageButton 2
Check "signing in offers to keep the password, in a bubble under the top bar" (WaitFor 8 { (Last "pw-offer") -eq "save" }) (PwSaid)
$box = BoxSaid
Check "... with its three buttons, inside the window under the top bar" ($box -and $box.parts.save -and $box.parts.later -and $box.parts.never -and $box.parts.save[1] -ge 38) "the bubble: $(Last 'pw-box')"
Start-Sleep -Milliseconds 700
Shot "pw-1-offer"
BoxClick "save"
Check "'Save' keeps it" (WaitFor 5 { (Last "pw-kept") -eq "1" }) (PwSaid)
$vaultFile = Join-Path $script:folder "passwords.vault"; $keyFile = Join-Path $script:folder "passwords.key"
Check "... in a file of its own, beside the file of its key" ((Test-Path $vaultFile) -and (Test-Path $keyFile)) "in the profile: $(@(Get-ChildItem $script:folder -Name -ErrorAction Ignore) -join ', ')"
$pwPlain = ""
if (Test-Path $vaultFile) { $pwPlain = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($vaultFile)) }
Check "... where neither the name nor the password can be read" ($pwPlain -and -not $pwPlain.Contains($pwSecret) -and -not $pwPlain.Contains("`"$pwName`"")) "the file: $($pwPlain.Length) bytes"
$sealedKey = $null
if (Test-Path $keyFile) { $sealedKey = [System.IO.File]::ReadAllBytes($keyFile) }
$opened = $null; $bare = $null
if ($sealedKey) {
    $opened = [Native]::Unseal($sealedKey, [System.Text.Encoding]::UTF8.GetBytes("SKANPro saved passwords (D-110)"))
    $bare = [Native]::Unseal($sealedKey, $null)
}
Check "... the key sealed by Windows for this person (DPAPI), with SKANPro's own words to it" ($opened -and $opened.Length -eq 32) "the key file: $(if ($sealedKey) { $sealedKey.Length } else { 'none' }) bytes; opened: $(if ($opened) { $opened.Length } else { 'no' })"
Check "... and Windows does not open it without those words" ($sealedKey -and $null -eq $bare)
StopApp

# Again, as the next day: the name field offers what was kept.
StartWatched "passwords-2" 9341 @("--window-size", "1000x660", "$site/login.html")
Check "(the sign-in page again, after a restart)" (WaitFor 10 { (Title) -like "Login*" }) (State)
# The engine keeps what was typed into the name field and would offer it
# in a list of its own, over SKANPro's: the page is told not to, once it
# is read, for a site SKANPro keeps sign-ins for.
Check "the page is told that SKANPro keeps a sign-in for its site, before anything is pressed" (WaitFor 5 { Traced "`tpw-known" }) (PwSaid)
Start-Sleep -Milliseconds 500
PageButton 0
Check "the name field offers the kept sign-in, in a list under the field" (WaitFor 5 { (Last "pw-list") -eq "1" }) (PwSaid)
$box = BoxSaid
Check "... one row and the way to the passwords page, under the field" ($box -and $box.parts.row0 -and $box.parts.manage -and $box.parts.row0[1] -ge (38 + 20 + 50)) "the list: $(Last 'pw-box')"
Start-Sleep -Milliseconds 500
Shot "pw-2-list"
BoxClick "row0"
Check "a press on it fills the name and the password" ((WaitFor 5 { Traced "`tpw-filled" }) -and (WaitFor 3 { (Title) -eq $pwTyped })) "$(State); $(PwSaid)"
Check "... and the page keeps the keyboard" (WaitFor 3 $InPage) (State)
Start-Sleep -Milliseconds 800
Check "... with the list gone, not put up again when the keyboard comes back" (@(Lines "pw-list").Count -eq 1) (PwSaid)
Shot "pw-3-filled"

# The passwords page.
Go "skanpro://passwords"
Check "skanpro://passwords opens the passwords page" (WaitFor 10 { (Title) -eq "$(Word 'passwords.title') - SKANPro" }) (State)
Start-Sleep -Seconds 1
$rows = AskPage "*localhost/passwords*" "document.querySelectorAll('.pw-row').length + ' ' + document.querySelector('.pw-row .host').textContent + ' ' + document.querySelector('.pw-row .user').textContent + ' ' + document.body.innerHTML.includes('$pwSecret')"
Check "... which lists the sign-in by its site and name, with no password in the page" ($rows -eq "1 127.0.0.1 $pwName False") "the page: '$rows'"
Shot "pw-4-page"
$asked = @(Lines "pw-hello").Count
[void](AskPage "*localhost/passwords*" "document.querySelector('.pw-row [data-act=reveal]').click()" $true)
Check "the eye asks Windows Hello before a password is shown" (WaitFor 5 { @(Lines "pw-hello").Count -gt $asked -and (Last "pw-hello") -ne "" }) (PwSaid)
$answered = WaitFor 20 { (Last "pw-hello") -ne "asked" }
if (-not $answered) { Shot "pw-5-hello-asks"; Press $Esc }
Check "... which answers (a machine without Hello: at once)" $answered (PwSaid)
Say "note: Windows Hello on this machine: $(Last 'pw-hello')"
if ((Last "pw-hello") -eq "unavailable") {
    $notice = AskPage "*localhost/passwords*" "document.getElementById('pw-notice').hidden + ' ' + document.getElementById('pw-notice').dataset.kind + ' ' + document.querySelectorAll('.pw-row .secret.open').length"
    Check "... and without Hello nothing is shown: the page says how to set Hello up" ($notice -eq "False no-hello 0") "the page: '$notice'"
}
Start-Sleep -Milliseconds 600
Shot "pw-5-page-hello"
StopApp
$leaked = @(Select-String -Path (Join-Path $PWD "out\*.txt"), (Join-Path $PWD "out\*.log") -Pattern $pwSecret -SimpleMatch -List -ErrorAction Ignore | ForEach-Object { $_.Filename })
Check "the password is in no trace and no log" ($leaked.Count -eq 0) "found in: $($leaked -join ', ')"
$script:folder = $data

# ===== 11b. Bringing in another browser at every start (D-113) =====
# As Edge's "import browser data at every start": switched on in settings
# (its part "Import data", settings.import), SKANPro brings in what another browser on
# this computer has (its sign-ins, its history, the links on its bookmarks
# bar as pinned shortcuts) and looks again at every start and every half
# hour. It never asks by itself (the owner: no nagging). The runner has no
# browser data of its own, so the test makes a profile the way Edge keeps
# one: `Local State` with the key to its passwords sealed by Windows for
# this person (DPAPI), each password "v10" + AES-256-GCM in `Login Data`,
# `Bookmarks`, `History` (tools\ci\fake-browser.py writes the files).
# Then: nothing asked at the start; the switch in settings and what came;
# a change there (a password changed, a sign-in taken out, the bar
# changed) followed at the next start, the taking out at a second look;
# switching it off on the passwords page.
$fakeBrowser = "edge"; $fakeRoot = Join-Path $env:LOCALAPPDATA "Microsoft\Edge\User Data"
if (Test-Path $fakeRoot) {
    # Edge's own data is here: a browser of the same kind that is not.
    Say "note: this machine has Edge's own data ($(@(Get-ChildItem $fakeRoot -Name -ErrorAction Ignore).Count) entries): the test's browser is Chromium instead"
    $fakeBrowser = "chromium"; $fakeRoot = Join-Path $env:LOCALAPPDATA "Chromium\User Data"
}
$script:fakeKey = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
$sealedFake = [Native]::Seal($script:fakeKey)
Check "(Windows seals the other browser's key for this person)" ($null -ne $sealedFake)
$script:fakeKeyText = if ($sealedFake) { [Convert]::ToBase64String([byte[]]([System.Text.Encoding]::ASCII.GetBytes("DPAPI") + $sealedFake)) } else { "" }
# A password as Chromium seals it on Windows: "v10", a nonce of 12, the
# text in AES-256-GCM, its tag of 16.
function SealLikeChromium($text) {
    $plain = [System.Text.Encoding]::UTF8.GetBytes($text)
    $nonce = [System.Security.Cryptography.RandomNumberGenerator]::GetBytes(12)
    $cipher = [byte[]]::new($plain.Length); $tag = [byte[]]::new(16)
    $gcm = [System.Security.Cryptography.AesGcm]::new($script:fakeKey, 16)
    $gcm.Encrypt($nonce, $plain, $cipher, $tag, [byte[]]::new(0))
    $gcm.Dispose()
    [Convert]::ToHexString([byte[]]([System.Text.Encoding]::ASCII.GetBytes("v10") + $nonce + $cipher + $tag))
}
function FakeBrowser($bar, $logins, $visits) {
    $spec = [ordered]@{ root = $fakeRoot; key = $script:fakeKeyText; name = "Ci"; now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds(); bar = $bar; logins = $logins; visits = $visits }
    $file = Join-Path ([System.IO.Path]::GetTempPath()) "skanpro-fake-browser.json"
    [System.IO.File]::WriteAllText($file, ($spec | ConvertTo-Json -Depth 6 -Compress))
    $said = "$(& python -I tools\ci\fake-browser.py $file 2>&1)"
    $ok = $LASTEXITCODE -eq 0
    Remove-Item $file -ErrorAction Ignore
    Say "note: the other browser: $said"
    $ok
}
function FollowSaid { "the app said: $(@((Lines 'follow-look') + (Lines 'follow-off') + (Lines 'pw-box')) -join '; ')" }
function FollowSettings { "$(Get-Content (Join-Path $script:folder 'settings.json') -Raw -ErrorAction Ignore)" }
$followA = "Ci-follow-a-" + [guid]::NewGuid().ToString("N").Substring(0, 10)
$followA2 = "Ci-follow-a2-" + [guid]::NewGuid().ToString("N").Substring(0, 10)
$followB = "Ci-follow-b-" + [guid]::NewGuid().ToString("N").Substring(0, 10)
$hourAgo = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() - 3600
$made = FakeBrowser @(@("$site/login.html", "Ci sign-in"), @("$site/menu.html", "Ci menu")) @(@("http://follow-a.example/", "duy", (SealLikeChromium $followA)), @("http://follow-b.example/", "minh", (SealLikeChromium $followB))) @(@("$site/long.html", "Ci long", 3, $hourAgo), @("$site/zoom.html", "Ci zoom", 1, ($hourAgo + 60)))
Check "(a profile of another browser, as Edge keeps one: two sign-ins, two links on the bar, two pages)" $made

$script:folder = Join-Path $PWD "ci-data-follow"
StartWatched "follow-1" 9342 @("$site/long.html")
Start-Sleep -Seconds 6
Check "with another browser on the computer, a new profile asks nothing and brings in nothing by itself" ((@(Lines "follow-look").Count -eq 0) -and (@(Lines "pw-box").Count -eq 0) -and -not (Test-Path (Join-Path $script:folder "pins.json"))) (FollowSaid)
Go "skanpro://settings"
Check "(the settings page)" (WaitFor 10 { (Title) -eq "$(Word 'settings.title') - SKANPro" }) (State)
Start-Sleep -Seconds 1
$followSwitch = "Array.from(document.querySelectorAll('#import input')).find(function (i) { return i.dataset.setting === 'passwords.follow'; })"
$seen = AskPage "*://localhost/settings*" "(function () { var nav = Array.from(document.querySelectorAll('a.nav')).some(function (a) { return a.getAttribute('href') === '#import'; }); var go = Array.from(document.querySelectorAll('#import a')).some(function (a) { return a.getAttribute('href') === 'passwords#import'; }); var sw = $followSwitch; return nav && go && !!sw && !sw.checked; })()"
Check "the settings have a part for bringing things in from Edge or Chrome, with its switch off" ($seen -eq "True") "the page: '$seen'"
[void](AskPage "*://localhost/settings*" "document.getElementById('import').scrollIntoView(); $followSwitch.click()" $true)
Check "switching it on brings in both sign-ins (their passwords opened with the key Windows keeps), the pages, the bar's two links as pins" (WaitFor 15 { (Last "follow-look") -match "^$fakeBrowser added 2 updated 0 removed 0 waiting 0 locked 0 failed 0 whole true visits [1-9]\d* pinned 2 unpinned 0$" }) (FollowSaid)
Check "... from the browser used last, which it then follows" (WaitFor 5 { (FollowSettings) -match '"follow"\s*:\s*true' -and (FollowSettings) -match ('"follow_from"\s*:\s*"' + $fakeBrowser + '/Default"') }) "settings.json: $(FollowSettings)"
Start-Sleep -Milliseconds 600
Shot "follow-1-settings"
function PinsKept { "$(Get-Content (Join-Path $script:folder 'pins.json') -Raw -ErrorAction Ignore)" -replace '\s+', ' ' }
Check "... the bar's links pinned and kept at once, not the link inside a folder on it" (WaitFor 3 { (PinsKept) -like "*login.html*" -and (PinsKept) -like "*menu.html*" -and (PinsKept) -notlike "*long.html*" }) "pins.json: $(PinsKept)"
$vaultFile = Join-Path $script:folder "passwords.vault"
$vaultText = if (Test-Path $vaultFile) { [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($vaultFile)) } else { "" }
$stateText = "$(Get-Content (Join-Path $script:folder 'follow.json') -Raw -ErrorAction Ignore)"
Check "... the sign-ins kept sealed in SKANPro's own vault; what was brought written down without them" ($vaultText -and -not $vaultText.Contains($followA) -and $stateText -and -not $stateText.Contains($followA) -and -not $stateText.Contains("follow-a.example")) "the vault: $($vaultText.Length) bytes; follow.json: $stateText"
StopApp

# In the other browser: a password changed, a sign-in taken out, a link
# off the bar and another on it, a page visited.
$made = FakeBrowser @(@("$site/menu.html", "Ci menu"), @("$site/zoom.html", "Ci zoom")) @(, @("http://follow-a.example/", "duy", (SealLikeChromium $followA2))) @(@("$site/long.html", "Ci long", 3, $hourAgo), @("$site/zoom.html", "Ci zoom", 1, ($hourAgo + 60)), @("$site/menu.html", "Ci menu", 1, ($hourAgo + 120)))
Check "(then, in that browser: a password changed, a sign-in taken out, the bar changed, a page visited)" $made
StartWatched "follow-2" 9342 @("$site/long.html")
Check "at the next start SKANPro looks by itself: the changed password, the new page, the bar" (WaitFor 15 { (Last "follow-look") -match "^$fakeBrowser added 0 updated 1 removed 0 waiting 1 locked 0 failed 0 whole true visits 1 pinned 1 unpinned 1$" }) (FollowSaid)
Check "... with nothing put in front of the page" (@(Lines "pw-box").Count -eq 0) (FollowSaid)
Check "... the sign-in taken out there goes here at a second look, seconds later" (WaitFor 25 { (Last "follow-look") -match "^$fakeBrowser added 0 updated 0 removed 1 waiting 0 " }) (FollowSaid)
Check "... the link taken off the bar is no longer pinned, the new one is" (WaitFor 3 { (PinsKept) -like "*zoom.html*" -and (PinsKept) -like "*menu.html*" -and (PinsKept) -notlike "*login.html*" }) "pins.json: $(PinsKept)"
# (Typed, an address of SKANPro's own is a page's name alone: the import
# sheet is opened as its button opens it.)
Go "skanpro://passwords"
Check "(the passwords page)" (WaitFor 10 { (Title) -eq "$(Word 'passwords.title') - SKANPro" }) (State)
Start-Sleep -Seconds 1
[void](AskPage "*localhost/passwords*" "document.getElementById('pw-import').click()" $true)
Start-Sleep -Milliseconds 700
$seen = AskPage "*localhost/passwords*" "document.querySelectorAll('.pw-row').length + ' ' + document.querySelector('.pw-row .host').textContent + ' ' + document.getElementById('pw-follow').checked + ' ' + document.getElementById('pw-follow-from').value + ' ' + document.body.innerHTML.includes('$followA2')"
Check "the passwords page lists the one sign-in, says what it follows, and shows no password" ($seen -eq "1 follow-a.example true $fakeBrowser/Default false") "the page: '$seen'"
Shot "follow-2-page"
[void](AskPage "*localhost/passwords*" "document.getElementById('pw-follow').click()" $true)
Check "switching it off there stops following" ((WaitFor 5 { Traced "`tfollow-off" }) -and (WaitFor 5 { (FollowSettings) -match '"follow"\s*:\s*false' })) "$(FollowSaid); settings.json: $(FollowSettings)"
Start-Sleep -Milliseconds 800
$seen = AskPage "*localhost/passwords*" "document.querySelectorAll('.pw-row').length + ' ' + document.getElementById('pw-follow').checked"
Check "... and what came stays, as the person's own" ($seen -eq "1 false") "the page: '$seen'"
StopApp
Remove-Item $fakeRoot -Recurse -Force -ErrorAction Ignore
$leaked = @(Select-String -Path (Join-Path $PWD "out\*.txt"), (Join-Path $PWD "out\*.log") -Pattern $followA, $followA2, $followB -SimpleMatch -List -ErrorAction Ignore | ForEach-Object { $_.Filename })
Check "the other browser's passwords are in no trace and no log" ($leaked.Count -eq 0) "found in: $($leaked -join ', ')"
$script:folder = $data

# ===== 12. The feedback corner (D-190) =====
# On a page, Alt+Shift+I opens the corner in a tab of its own, with a
# picture of that page on offer (the engine's CapturePreview, made ready as
# a PNG). Words are typed, the picture is taken with the keyboard (Tab
# twice: past the add button to the offer, then Space), Ctrl+Enter sends.
# The form goes to serve.py's stand-in for the relay (--feedback-to), which
# says what it held: how long the words were, one PNG, the line about the
# system. The words are made for this run and looked for in every trace and
# log at the end: in none. The real relay (feedback.skanmine.com, on the
# owner's Cloudflare) is only asked whether it is ready: nothing is sent
# to it from here.
$script:folder = Join-Path $PWD "ci-data-feedback"
$fbWords = "Ci feedback " + [guid]::NewGuid().ToString("N").Substring(0, 10)
function FbSaid { "the app said: $((Lines 'feedback') -join '; ')" }
function FbRelay { try { Invoke-RestMethod "$site/feedback/last" -TimeoutSec 3 -NoProxy } catch { $null } }
StartWatched "feedback" 9342 @("--feedback-to", "$site/feedback", "$site/long.html")
Check "(a page to give feedback on)" (WaitFor 10 { (Title) -like "Long*" }) (State)
ClickPage
[Native]::Press([byte[]]@($Alt, $Shift), [byte][char]'I'); Start-Sleep -Milliseconds 300
Check "Alt+Shift+I on a page opens the feedback corner in a tab" (WaitFor 10 { (Title) -eq "$(Word 'feedback.title') - SKANPro" }) (State)
Check "... with a picture of that page on offer" (WaitFor 8 { (Last "feedback") -like "shot *" }) (FbSaid)
Check "... and the keyboard in the page" (WaitFor 3 $InPage) (State)
Start-Sleep -Milliseconds 800
$fbPage = AskPage "*localhost/feedback*" "!document.getElementById('fb-offer').hidden + ' ' + document.activeElement.id"
Check "... the offer shown, the caret in the box for the words" ($fbPage -eq "true fb-text") "the page: '$fbPage'"
Shot "fb-1-open"
TypeText $fbWords
Press 0x09; Press 0x09; Press 0x20
Check "Tab, Tab, Space takes the picture of the page" (WaitFor 5 { (Last "feedback") -like "added image/png *" }) (FbSaid)
Start-Sleep -Milliseconds 700
$fbPage = AskPage "*localhost/feedback*" "document.activeElement.id + ' ' + document.querySelectorAll('.fb-pic').length + ' ' + document.getElementById('fb-text').value.length"
Check "... which shows among the pictures, the caret back with the words" ($fbPage -eq "fb-text 1 $($fbWords.Length)") "the page: '$fbPage'"
Shot "fb-2-written"
[Native]::Press([byte[]]@($Control), $Enter); Start-Sleep -Milliseconds 300
Check "Ctrl+Enter sends it" (WaitFor 20 { (Last "feedback") -eq "sent 1 delivered" }) (FbSaid)
$fbGot = FbRelay
Check "... and the relay got the words, one PNG and the line about the system" ($fbGot -and $fbGot.words -eq $fbWords.Length -and @($fbGot.pictures).Count -eq 1 -and $fbGot.pictures[0].png -and $fbGot.system -and $fbGot.agent -eq "feedback") "the relay: $($fbGot | ConvertTo-Json -Compress -Depth 4)"
Start-Sleep -Milliseconds 900
$fbPage = AskPage "*localhost/feedback*" "!document.getElementById('fb-done').hidden + ' ' + document.getElementById('fb-text').value.length"
Check "... and the page thanks, the words gone from the box" ($fbPage -eq "true 0") "the page: '$fbPage'"
Shot "fb-3-sent"
# The menu has the line too (MainLines checks where); here, that it works.
Ctrl "W"
Check "(the corner closed)" (WaitFor 5 { (Title) -like "Long*" }) (State)
OpenMenu "menu"
ClickLine (MainAt (Word "menu.feedback"))
Check "the main menu's line opens the corner as well" (WaitFor 10 { (Title) -eq "$(Word 'feedback.title') - SKANPro" }) (State)
Check "... with a new picture of the page on offer" (WaitFor 8 { @(Lines "feedback" | Where-Object { $_ -like "feedback shot *" }).Count -eq 2 }) (FbSaid)
StopApp
$leaked = @(Select-String -Path (Join-Path $PWD "out\*.txt"), (Join-Path $PWD "out\*.log") -Pattern $fbWords -SimpleMatch -List -ErrorAction Ignore | ForEach-Object { $_.Filename })
Check "the words are in no trace and no log" ($leaked.Count -eq 0) "found in: $($leaked -join ', ')"
$mark = $Error.Count
try {
    $ready = Invoke-RestMethod "https://feedback.skanmine.com/v1/ping" -TimeoutSec 10
    Say "note: the feedback relay feedback.skanmine.com answers: $($ready | ConvertTo-Json -Compress)"
} catch {
    Say "note: the feedback relay feedback.skanmine.com did not answer: $($_.Exception.Message)"
}
# (Said in the note; not one of this script's own errors.)
while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
$script:folder = $data

# The engine's processes that failed, in every start (the app traces the
# engine's ProcessFailed): a browser process that went takes every view
# with it, and every check after that fails for that one reason.
$engineFailed = @(Select-String -Path (Join-Path $PWD "out\*.txt") -Pattern "`tengine-failed`t" -ErrorAction Ignore | ForEach-Object { "$($_.Filename): $($_.Line -replace "`t", ' ')" })
Say "note: the engine's processes that failed: $(if ($engineFailed.Count -gt 0) { $engineFailed -join '; ' } else { 'none' })"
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
Get-ChildItem (Join-Path $PWD "ci-data-live\shield") -Recurse -File -ErrorAction Ignore | Select-Object Name, Length | Format-Table | Out-String | ForEach-Object { Say $_.TrimEnd() }
if ($www -and -not $www.HasExited) { Stop-Process -Id $www.Id -Force }
exit 0
