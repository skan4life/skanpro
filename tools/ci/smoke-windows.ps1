# Launch the freshly built app on the CI Windows machine and use it the way a
# person would: type an address, press shortcuts inside a page, let pages
# open and close windows, grab the window frame we draw ourselves, restart.
# Screenshots, memory use and start-up timings are collected on the way.
#
# Never fails the job. The outcome is read from out\run.log (one PASS or FAIL
# line per check), out\trace*.txt (written by the app, see trace.rs) and the
# screenshots. The pages it uses are in tools\ci\www.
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
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Native {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int command);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    // Left, top, width, height of the whole window, in screen pixels.
    public static int[] WindowRect(IntPtr h) {
        RECT r; GetWindowRect(h, out r);
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }
    // The same for the part the program draws.
    public static int[] ClientRect(IntPtr h) {
        RECT r; GetClientRect(h, out r);
        POINT p = new POINT(); ClientToScreen(h, ref p);
        return new int[] { p.X, p.Y, r.Right, r.Bottom };
    }
    public static void MoveTo(int x, int y) {
        SetCursorPos(x, y);
        // And as input, which is what a window being dragged listens to.
        int w = GetSystemMetrics(0), hgt = GetSystemMetrics(1);
        mouse_event(0x8001, (uint)((x * 65536 + w / 2) / w), (uint)((y * 65536 + hgt / 2) / hgt), 0, UIntPtr.Zero);
    }
    public static void Down() { mouse_event(2, 0, 0, 0, UIntPtr.Zero); }
    public static void Up() { mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
    static void Key(byte key, bool up) {
        keybd_event(key, (byte)MapVirtualKey(key, 0), up ? 2u : 0u, UIntPtr.Zero);
        System.Threading.Thread.Sleep(50);
    }
    // A key pressed the way fingers do it: the modifiers go down first and
    // come up last, and everything takes a moment.
    public static void Press(byte[] modifiers, byte key) {
        foreach (byte m in modifiers) Key(m, false);
        Key(key, false); Key(key, true);
        for (int i = modifiers.Length - 1; i >= 0; i--) Key(modifiers[i], true);
    }
}
"@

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
function Traced($pattern) { [bool](Select-String -Path $script:trace -Pattern $pattern -Quiet -ErrorAction SilentlyContinue) }
function Title { $script:p.Refresh(); $script:p.MainWindowTitle }
# "<count> <active>" from the last tabs line of the trace.
function Tabs {
    $line = Get-Content $script:trace -ErrorAction SilentlyContinue | Where-Object { ($_ -split "`t")[1] -eq "tabs" } | Select-Object -Last 1
    if ($line) { $f = $line -split "`t"; "$($f[2]) $($f[4])" } else { "" }
}
function State { "(title: $(Title) | tabs: $(Tabs))" }
# A named part of the top bar as last drawn: x, y, width, height in logical pixels.
function Part($name) {
    $line = Get-Content $script:trace -ErrorAction SilentlyContinue | Where-Object { ($_ -split "`t")[1] -eq "top" } | Select-Object -Last 1
    if (-not $line) { return $null }
    (($line -split "`t", 3)[2] | ConvertFrom-Json).parts.$name
}
function Center($part) { @(($part[0] + $part[2] / 2), ($part[1] + $part[3] / 2)) }
# The empty stretch of the top bar between the reload button and the address field.
function Gap { $r = Part "reload"; $f = Part "field"; @((($r[0] + $r[2] + $f[0]) / 2), 22) }
function Rect { [Native]::WindowRect($script:h) -join " " }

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
function Drag($x, $y, $dx, $dy) {
    $at = ToScreen $x $y
    [Native]::MoveTo($at[0], $at[1]); Start-Sleep -Milliseconds 250
    [Native]::Down(); Start-Sleep -Milliseconds 200
    foreach ($i in 1..10) { [Native]::MoveTo($at[0] + [int]($dx * $i / 10), $at[1] + [int]($dy * $i / 10)); Start-Sleep -Milliseconds 40 }
    Start-Sleep -Milliseconds 200; [Native]::Up(); Start-Sleep -Milliseconds 500
}
# The test pages put their controls 20 px in, 360 x 50, starting 20, 90, 160
# and 230 px down; the page itself starts under the 44 px top bar.
function PageButton($n) { Click 200 (44 + 45 + 70 * $n) }
# Text, all at once.
function Type($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 300 }
function Ctrl($letter) { [Native]::Press([byte[]]@(0x11), [byte][char]$letter); Start-Sleep -Milliseconds 300 }
function Go($address) { Ctrl "L"; Type $address; Type "{ENTER}" }

# ----- the pages -----
$www = Start-Process python -ArgumentList "-m", "http.server", "8017", "--bind", "127.0.0.1", "--directory", "tools\ci\www" -PassThru -WindowStyle Hidden
$up = WaitFor 15 { try { (Invoke-WebRequest "$site/opener.html" -UseBasicParsing -TimeoutSec 2).StatusCode -eq 200 } catch { $false } }
Check "the test pages are served" $up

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

# An empty corner of the new tab page: the window comes to the front and
# the page, not the address bar, has the keyboard.
Click 30 500
Go "$site/opener.html"
Check "Ctrl+L inside a page, then an address typed into the bar" (WaitFor 15 { (Title) -eq "Opener - SKANPro" }) (State)
Shot "02-opener"
Ctrl "T"
Check "Ctrl+T inside a page opens a tab" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
Start-Sleep -Seconds 1
Shot "03-ctrl-t"
Ctrl "W"
Check "Ctrl+W closes it" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
# The same chord sent all at once, as on-screen keyboards and voice control do.
Start-Sleep -Milliseconds 500
Type "^t"
Check "a chord typed faster than fingers can still counts inside a page" (WaitFor 5 { (Tabs) -eq "2 1" }) (State)
if ((Tabs) -eq "2 1") { Ctrl "W"; [void](WaitFor 5 { (Tabs) -eq "1 0" }) }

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
Ctrl "W"
Check "... and closed" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
PageButton 3
Check "a target=_blank link opens a tab" (WaitFor 10 { (Title) -eq "Popup - SKANPro" }) (State)
Ctrl "W"
Check "... which closes" (WaitFor 5 { (Tabs) -eq "1 0" }) (State)
Go "$site/opener.html?nogesture"
Check "a window nobody clicked for is refused" (WaitFor 12 { (Title) -eq "Opener: timer returned null - SKANPro" }) (State)
Start-Sleep -Seconds 1
Check "... and no tab appears" ((Tabs) -eq "1 0") (State)
Shot "05-refused"

Go "$site/fullscreen.html"
Check "the fullscreen test page loads" (WaitFor 10 { (Title) -eq "Fullscreen: off - SKANPro" }) (State)
$before = Rect
PageButton 0
$on = WaitFor 8 { Traced "fullscreen`ton" }
Start-Sleep -Seconds 1
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Check "a page can fill the screen" ($on -and (Rect) -eq "$($screen.X) $($screen.Y) $($screen.Width) $($screen.Height)") "window $(Rect) $(State)"
Shot "06-fullscreen"
[Native]::Press([byte[]]@(), 0x1B)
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
Drag 450 2 0 -20
$now = [Native]::WindowRect($script:h)
Check "the top edge resizes the window" ([math]::Abs($was[1] - $now[1] - 20) -le 2 -and [math]::Abs($now[3] - $was[3] - 20) -le 2) "was $($was -join ' '), is $($now -join ' ')"
$min = Center (Part "minimize")
Click $min[0] $min[1]
Check "our minimise button minimises" (WaitFor 5 { [Native]::IsIconic($script:h) })
[void][Native]::ShowWindow($script:h, 9); Start-Sleep -Seconds 1
Check "... and the window comes back" (-not [Native]::IsIconic($script:h))
[void][Native]::SetForegroundWindow($script:h)

# The session is written two seconds after the last change.
Start-Sleep -Seconds 3
$last = Rect
Shot "09-before-close"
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
Shot "10-second-start"
Memory "memory, example.com + one tab asleep:"
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue | ForEach-Object { Say "WebView2 runtime $($_.pv)" }
Click 30 500
$gap = Gap
DoubleClick $gap[0] $gap[1]
Check "maximised for the next start" (WaitFor 5 { [Native]::IsZoomed($script:h) })
Start-Sleep -Seconds 3
Click 30 500
[Native]::Press([byte[]]@(0x12), 0x73)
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
Shot "11-third-start"
if (-not $script:p.HasExited) { Stop-Process -Id $script:p.Id -Force }

Say "$($script:fails) failed"
Say "--- start-up, first run (milliseconds since Windows created the process) ---"
Get-Content (Join-Path $PWD "out\trace1.txt") -ErrorAction SilentlyContinue | Where-Object { ($_ -split "`t")[1] -ne "top" -and ($_ -split "`t")[1] -ne "tabs" } | Select-Object -First 12 | ForEach-Object { Say $_ }
Say "--- start-up, third run ---"
Get-Content (Join-Path $PWD "out\trace3.txt") -ErrorAction SilentlyContinue | Where-Object { ($_ -split "`t")[1] -ne "top" -and ($_ -split "`t")[1] -ne "tabs" } | Select-Object -First 12 | ForEach-Object { Say $_ }
Get-ChildItem $data -ErrorAction SilentlyContinue | Select-Object Name, Length | Format-Table | Out-String | ForEach-Object { Say $_.TrimEnd() }
if ($www -and -not $www.HasExited) { Stop-Process -Id $www.Id -Force }
exit 0
