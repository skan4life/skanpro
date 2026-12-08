# Try SKANPro on a person's own Windows computer: what a test machine in a
# data centre cannot show. How fast it starts on real hardware, how it
# looks on a real screen, and what real YouTube does with Shield on, on the
# network of someone's home.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File try-on-pc.ps1 -Program <path to skanpro.exe>
#
# What it does and does not do:
# - It starts the browser a number of times with profiles of its own (in
#   the folder -Out, taken away again at the end; one of them, to compare
#   disks, in the system's folder for temporary files, taken away at once).
#   The person's own profile is never used, and no account is signed in to
#   anything.
# - It sends no key and no click to the screen. Pages are opened by handing
#   their address to the program, the way a link from another program
#   arrives.
# - The pictures it keeps are of the browser's own window, drawn by Windows
#   for this script: nothing else that is on the screen is in them.
# - For the questions to the YouTube page the engine's debugging port is
#   open on this computer only (127.0.0.1) while those starts run: the
#   environment variable WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, set for the
#   starts of this script alone. The same variable mutes the engine, so
#   that nothing plays aloud. Through that port the script may answer
#   YouTube's question about cookies with "Reject all", inside its own
#   profile: only then can a start with Shield and one without be compared.
# - The part "consent" starts the browser with its lists against cookie
#   notices switched on, in a profile of this script's own. There it is
#   the browser that answers YouTube's question, the way those lists say
#   (they press "Accept all" on YouTube); the script presses nothing.
# - The part "autoplay" asks why a video stands still after the browser
#   has answered YouTube's question by itself: whether the engine lets a
#   page start sound that nobody clicked on. In one of its starts the page
#   is told that its user touched it (no button is pressed for that), in
#   another the engine is started with the switch that lets every page
#   start sound by itself. It also reads what the profile of its own has
#   learnt about sites and sound, from that profile's file of preferences.
# - The part "edge" opens the same video in Microsoft Edge, in a guest
#   window on a profile of this script's own, to weigh the two side by side.
#   It ends only the Edge it started.
# Everything is written to <Out>\report.txt. The file is plain ASCII and
# uses nothing newer than Windows PowerShell 5.1, which every Windows has.
param(
    [Parameter(Mandatory = $true)][string]$Program,
    # (Windows PowerShell 5.1 does not know $PSScriptRoot here yet when the
    # script is started with -File: the folder is worked out below.)
    [string]$Out = "",
    [string]$Video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    [int]$Port = 9347,
    # The parts to run, of: start, first, youtube, mini, refused, consent,
    # autoplay, edge. (What the computer is, is always written down.)
    [string]$Parts = "start,first,youtube,mini,refused,edge"
)
$ErrorActionPreference = "Continue"
if (-not $Out) { $Out = Join-Path (Split-Path -Parent $MyInvocation.MyCommand.Path) "out" }
$wanted = @($Parts -split "," | ForEach-Object { $_.Trim() } | Where-Object { $_ })
function Part($name) { $wanted -contains $name }
$Program = (Resolve-Path $Program).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$log = Join-Path $Out "report.txt"
Remove-Item $log -ErrorAction Ignore
$kept = Join-Path $Out "profiles"
function Say($text) { Add-Content -Path $log -Value $text -Encoding UTF8; Write-Host $text }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class Pc {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out RECT r, int size);
    public static string Place(IntPtr h) {
        RECT r;
        if (!GetWindowRect(h, out r)) return "no window";
        return r.Left + " " + r.Top + " " + (r.Right - r.Left) + " " + (r.Bottom - r.Top);
    }
    // A picture of one window as Windows draws it, whatever lies over it.
    // No other window is in the picture.
    public static string Picture(IntPtr h, string file) {
        RECT r;
        if (!GetWindowRect(h, out r)) return "no window";
        int w = r.Right - r.Left, hgt = r.Bottom - r.Top;
        if (w <= 0 || hgt <= 0) return "an empty window";
        // What can be seen of the window. Around a window that can be made
        // larger Windows keeps a border nobody sees, for the pointer to take
        // hold of (9: DWMWA_EXTENDED_FRAME_BOUNDS, the window without it).
        RECT seen;
        if (DwmGetWindowAttribute(h, 9, out seen, Marshal.SizeOf(typeof(RECT))) != 0) seen = r;
        Rectangle part = Rectangle.Intersect(new Rectangle(seen.Left - r.Left, seen.Top - r.Top, seen.Right - seen.Left, seen.Bottom - seen.Top), new Rectangle(0, 0, w, hgt));
        if (part.Width <= 0 || part.Height <= 0) part = new Rectangle(0, 0, w, hgt);
        using (Bitmap b = new Bitmap(w, hgt)) {
            bool ok;
            using (Graphics g = Graphics.FromImage(b)) {
                IntPtr dc = g.GetHdc();
                ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
            }
            if (!ok) return "Windows would not draw it";
            using (Bitmap cut = b.Clone(part, b.PixelFormat)) {
                cut.Save(file, System.Drawing.Imaging.ImageFormat.Png);
            }
        }
        return part.Width + " x " + part.Height + " pixels";
    }
}
'@
# Sizes in real pixels, also on a screen that is set to 125 or 150 percent.
[void][Pc]::SetProcessDPIAware()

function WaitFor($seconds, [scriptblock]$test) {
    $until = (Get-Date).AddSeconds($seconds)
    do { if (& $test) { return $true }; Start-Sleep -Milliseconds 200 } while ((Get-Date) -lt $until)
    return $false
}

# ----- starting and stopping -----
# Start the program on a profile folder of this script's own, with a trace.
function Launch($name, $folder, $arguments) {
    $script:trace = Join-Path $Out "$name.trace.txt"
    Remove-Item $script:trace -ErrorAction Ignore
    # (Quoted by hand: Start-Process hands the words on as they are, and
    # these folders may have spaces in their names.)
    $all = @("--data-dir", "`"$folder`"", "--trace", "`"$($script:trace)`"") + $arguments
    $script:clock = [System.Diagnostics.Stopwatch]::StartNew()
    $script:p = Start-Process -FilePath $Program -ArgumentList $all -PassThru
}
# Close it as a person does, by its window; by force only if that fails.
function Close {
    if ($script:p -and -not $script:p.HasExited) {
        [void]$script:p.CloseMainWindow()
        if (-not $script:p.WaitForExit(8000)) { Stop-Process -Id $script:p.Id -Force -ErrorAction Ignore; [void]$script:p.WaitForExit(5000) }
    }
    # The engine's own processes take a moment to notice and leave.
    Start-Sleep -Seconds 2
}
function Traced($pattern) { (Test-Path $script:trace) -and [bool](Select-String -Path $script:trace -Pattern $pattern -Quiet -ErrorAction Ignore) }
# The trace lines of a kind, each without its time.
function Lines($kind) {
    @(Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq $kind } | ForEach-Object { (($_ -split "`t") | Select-Object -Skip 1) -join " " })
}
function Last($kind) { $all = @(Lines $kind); if ($all.Count) { $all[-1] } else { "" } }
# When the trace first has a line of a kind, in milliseconds since Windows
# made the process; nothing if it never had one.
function Mark($kind) {
    foreach ($line in (Get-Content $script:trace -ErrorAction Ignore)) {
        $f = $line -split "`t"
        if ($f[1] -eq $kind) { return [double]$f[0] }
    }
    return $null
}
function Title { $script:p.Refresh(); $script:p.MainWindowTitle }
function Picture($name) {
    $script:p.Refresh()
    $said = [Pc]::Picture($script:p.MainWindowHandle, (Join-Path $Out "$name.png"))
    Say "picture ${name}.png: $said"
}
# The program and every process it started, the engine's among them.
function Family {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId)
    $ids = @([uint32]$script:p.Id); $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($one in $all) {
            if (($ids -contains $one.ParentProcessId) -and ($ids -notcontains $one.ProcessId)) { $ids += $one.ProcessId; $grew = $true }
        }
    }
    $ids
}
function Memory($label, $named = "skanpro.exe") {
    $rows = @(Get-Process -Id (Family) -ErrorAction Ignore)
    $sum = ($rows | Measure-Object PrivateMemorySize64 -Sum).Sum
    $set = ($rows | Measure-Object WorkingSet64 -Sum).Sum
    $own = $rows | Where-Object { $_.Id -eq $script:p.Id } | Select-Object -First 1
    Say ("{0}: {1:0} MB of private memory in {2} processes (their working sets together {3:0} MB); the process of {4} that was started {5:0} MB (working set {6:0} MB)" -f $label, ($sum / 1MB), $rows.Count, ($set / 1MB), $named, ($own.PrivateMemorySize64 / 1MB), ($own.WorkingSet64 / 1MB))
}

# ===== the computer =====
Say "SKANPro tried on this computer, $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
$about = (Get-Item $Program).VersionInfo
Say "the program: version $($about.ProductVersion), $([math]::Round((Get-Item $Program).Length / 1MB, 1)) MB, Shield's data beside it: $(Test-Path (Join-Path (Split-Path $Program) 'shield\resources.json'))"
$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$cards = @(Get-CimInstance Win32_VideoController | ForEach-Object { $_.Name }) -join "; "
Say "Windows: $($os.Caption), build $($os.BuildNumber); processor: $("$($cpu.Name)".Trim()), $($cpu.NumberOfLogicalProcessors) threads; memory: $([math]::Round($os.TotalVisibleMemorySize / 1MB)) GB; graphics: $cards"
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$light = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" -ErrorAction Ignore).AppsUseLightTheme
Say "main screen: $($screen.Width) x $($screen.Height) pixels; programs are shown $(if ($light -eq 0) { 'dark' } else { 'light' })"
$typing = @(Get-Process -ErrorAction Ignore | Where-Object { $_.ProcessName -match '^(UniKey|EVKey|OpenKey|GoTiengViet|WinVNKey)' } | ForEach-Object { $_.ProcessName } | Sort-Object -Unique) -join ", "
Say "Vietnamese typing programs running: $(if ($typing) { $typing } else { 'none found' })"
$role = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Say "this script runs as an administrator: $role"
$power = [System.Windows.Forms.SystemInformation]::PowerStatus
Say "power: $(if ("$($power.PowerLineStatus)" -eq 'Online') { 'on the mains' } elseif ("$($power.PowerLineStatus)" -eq 'Offline') { 'on its battery' } else { 'not known' })"
# The disk this folder is on, and how quick it is with many small files: a
# new profile of the engine is hundreds of them.
function DiskOf($letter) {
    $mark = $Error.Count
    $kind = "could not be read"
    try {
        $piece = Get-Partition -DriveLetter $letter -ErrorAction Stop
        $disk = Get-PhysicalDisk -ErrorAction Stop | Where-Object { "$($_.DeviceId)" -eq "$($piece.DiskNumber)" } | Select-Object -First 1
        if ($disk) { $kind = "$($disk.MediaType), $($disk.BusType), '$($disk.FriendlyName)'" }
    } catch {
        $kind = "could not be read ($($_.Exception.Message))"
    }
    while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    $kind
}
function SmallFiles($where) {
    $probe = Join-Path $where ("skanpro-probe-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
    New-Item -ItemType Directory -Force $probe | Out-Null
    $block = New-Object byte[] 4096
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    foreach ($n in 1..200) { [System.IO.File]::WriteAllBytes((Join-Path $probe "$n.bin"), $block) }
    $took = $timer.ElapsedMilliseconds
    Remove-Item $probe -Recurse -Force -ErrorAction Ignore
    $took
}
$here = $Out.Substring(0, 1).ToUpper()
$system = "$env:TEMP".Substring(0, 1).ToUpper()
Say "the disk of this folder (${here}:): $(DiskOf $here); making 200 small files here took $(SmallFiles $Out) ms"
if ($system -ne $here) { Say "the system's disk (${system}:): $(DiskOf $system); making 200 small files in its folder for temporary files took $(SmallFiles $env:TEMP) ms" }
$mark = $Error.Count
$guard = "could not be asked"
try {
    $av = Get-MpComputerStatus -ErrorAction Stop
    $guard = "it looks at files as they are made: $($av.RealTimeProtectionEnabled)"
} catch { }
$others = "not known"
try { $others = @(Get-CimInstance -Namespace "root/SecurityCenter2" -ClassName AntiVirusProduct -ErrorAction Stop | ForEach-Object { $_.displayName }) -join ", " } catch { }
while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
Say "Windows' own guard against viruses: $guard; the guards Windows knows of: $others"
# How Windows is told to find its way to the web (the engine follows it).
$net = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings" -ErrorAction Ignore
$blob = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings\Connections" -ErrorAction Ignore).DefaultConnectionSettings
$looks = "not known"
if ($blob -and $blob.Length -gt 8) { $looks = [bool]($blob[8] -band 8) }
Say "the way to the web: a proxy is set: $([bool]$net.ProxyEnable); a script that names one is set: $([bool]$net.AutoConfigURL); Windows looks for one by itself: $looks"

# ===== how fast it starts =====
# Five starts on one fresh profile. The first also makes the profile and
# may be the engine's first start since the computer was turned on.
if (Part "start") {
Say ""
Say "--- starting (milliseconds since Windows made the process) ---"
$folder = Join-Path $kept "start"
$shown = @(); $loaded = @()
foreach ($n in 1..5) {
    Launch "start$n" $folder @("--no-updates", "--window-size", "1100x720")
    $up = WaitFor 40 { Traced "load-finished" }
    $a = Mark "window-shown"; $b = Mark "view-created"; $c = Mark "load-finished"
    Say "start ${n}: window on the screen after $a ms, the engine's first view after $b ms, the first page loaded after $c ms (loaded: $up)"
    if ($n -gt 1 -and $a -ne $null -and $c -ne $null) { $shown += $a; $loaded += $c }
    if ($n -eq 1) {
        Start-Sleep -Seconds 3
        $script:p.Refresh()
        $dpi = [Pc]::GetDpiForWindow($script:p.MainWindowHandle)
        Say "the window: scale $([math]::Round($dpi / 96 * 100)) percent, at (left top width height) $([Pc]::Place($script:p.MainWindowHandle)), title '$(Title)'"
        $engine = Get-Process -Id (Family) -ErrorAction Ignore | Where-Object { $_.ProcessName -eq "msedgewebview2" } | Select-Object -First 1
        if ($engine) { Say "the engine: WebView2 $($engine.MainModule.FileVersionInfo.ProductVersion)" } else { Say "the engine: none of its processes found" }
        Picture "01-new-tab"
        Memory "memory, the new tab page only"
    }
    Close
}
if ($shown.Count) {
    $middle = { param($list) $sorted = @($list | Sort-Object); $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)] }
    Say "the middle one of starts 2 to 5: window on the screen after $(& $middle $shown) ms, first page loaded after $(& $middle $loaded) ms"
}
}

# ===== the first page of a new profile =====
# On the first computer this ran on, the first page of a profile that had
# just been made took seconds to begin, and 15 ms on every later start. Each
# start here is on a new profile and changes one thing about the engine;
# two of them have the engine write down what it does.
function Removed($folder) {
    foreach ($try in 1..6) {
        Remove-Item $folder -Recurse -Force -ErrorAction Ignore
        if (-not (Test-Path $folder)) { return $true }
        Start-Sleep -Seconds 2
    }
    $false
}
function FirstPage($name, $says, $folder, $engine, $stay) {
    if ($engine) { $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $engine }
    Launch "first-$name" $folder @("--no-updates", "--window-size", "1100x720")
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    $up = WaitFor 40 { Traced "load-finished" }
    $made = Mark "view-created"; $set = Mark "nav-start"; $began = Mark "load-started"; $done = Mark "load-finished"
    $wait = "?"
    if ($set -ne $null -and $began -ne $null) { $wait = [math]::Round($began - $set) }
    Say "${says}: the engine's first view after $made ms; the first page was sent for at $set ms, began to arrive $wait ms later and was loaded at $done ms (loaded: $up)$(if ($engine) { '; the engine was started with ' + $engine })"
    # (What the engine writes down, it writes for so many seconds.)
    if ($stay) { Start-Sleep -Seconds $stay }
    Close
}
if (Part "first") {
    Say ""
    Say "--- the first page of a new profile (milliseconds since Windows made the process) ---"
    $netlog = Join-Path $Out "first-netlog.json"
    $work = Join-Path $Out "first-trace.json"
    Remove-Item $netlog, $work -ErrorAction Ignore
    $ways = @(
        @{ name = "plain"; says = "a new profile, as it ships"; engine = ""; stay = 0 },
        @{ name = "no-proxy"; says = "a new profile, no proxy looked for"; engine = "--no-proxy-server"; stay = 0 },
        @{ name = "quiet"; says = "a new profile, nothing fetched in the background"; engine = "--disable-background-networking --disable-component-update"; stay = 0 },
        @{ name = "no-gpu"; says = "a new profile, the graphics card left alone"; engine = "--disable-gpu"; stay = 0 },
        @{ name = "netlog"; says = "a new profile, its network written down"; engine = "--log-net-log=`"$netlog`""; stay = 2 },
        @{ name = "traced"; says = "a new profile, its work written down"; engine = "--trace-startup=navigation,loading,startup,toplevel,browser,gpu,net,netlog,benchmark,ui,disk_cache --trace-startup-file=`"$work`" --trace-startup-duration=10 --trace-startup-format=json"; stay = 12 },
        @{ name = "plain-again"; says = "a new profile, as it ships, once more"; engine = ""; stay = 0 }
    )
    foreach ($way in $ways) {
        FirstPage $way.name $way.says (Join-Path $kept "first-$($way.name)") $way.engine $way.stay
    }
    FirstPage "old" "the first of those profiles, started a second time" (Join-Path $kept "first-plain") "" 0
    foreach ($file in @($netlog, $work)) {
        if (Test-Path $file) { Say "the engine wrote $(Split-Path -Leaf $file): $([math]::Round((Get-Item $file).Length / 1MB, 1)) MB" } else { Say "the engine wrote no $(Split-Path -Leaf $file)" }
    }
    # The same on the system's disk, if this folder is on another: is it
    # the disk? (The one thing this script puts outside its folder; it is
    # taken away at once.)
    if ($system -ne $here) {
        $apart = Join-Path $env:TEMP ("skanpro-trial-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
        FirstPage "system-disk" "a new profile on the system's disk (${system}:)" $apart "" 0
        Say "... that profile was taken away again: $(Removed $apart)"
    }
}

# ----- asking a page what it sees (as tools\ci\smoke-windows.ps1 does) -----
# The port the questions go to: this script's own starts of SKANPro, or of
# Edge.
$script:door = $Port
# One question to a page, by the engine's debugging port. The answer is
# what the engine gave, or a line of words that says what went wrong.
function Engine($like, $method, $with) {
    $socket = $null
    $mark = $Error.Count
    try {
        $web = New-Object System.Net.WebClient
        $web.Proxy = $null
        $pages = @(($web.DownloadString("http://127.0.0.1:$($script:door)/json/list") | ConvertFrom-Json) | ForEach-Object { $_ })
        $page = $pages | Where-Object { $_.type -eq "page" -and $_.url -like $like } | Select-Object -First 1
        if (-not $page) { return "no such page (the engine lists: $(@($pages | ForEach-Object { $_.url }) -join ', '))" }
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new(8000)
        [void]$socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $limit.Token).GetAwaiter().GetResult()
        $ask = @{ id = 1; method = $method; params = $with } | ConvertTo-Json -Depth 5 -Compress
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($ask)
        [void]$socket.SendAsync([System.ArraySegment[byte]]::new($bytes, 0, $bytes.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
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
        return $answer.result
    } catch {
        $why = "could not ask: $($_.Exception.Message)"
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        return $why
    } finally {
        if ($socket) { $socket.Dispose() }
    }
}
# Run a line of script in the page; `$gesture`: as if a click had asked.
function AskPage($like, $expression, $gesture = $false) {
    $got = Engine $like "Runtime.evaluate" @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture }
    if ($got -is [string]) { return $got }
    if ($got.exceptionDetails) {
        $threw = "$($got.exceptionDetails.exception.description)"
        return "the page threw: $(($threw -split "`n")[0])"
    }
    return "$($got.result.value)"
}
# How YouTube's cookie that holds the answer to its question begins (the
# rest of it is nobody's business): CAI for yes, CAE for no.
function Answered($like) {
    $got = Engine $like "Network.getCookies" @{}
    if ($got -is [string]) { return $got }
    $one = @($got.cookies | Where-Object { $_.name -eq "SOCS" }) | Select-Object -First 1
    if (-not $one) { return "no such cookie" }
    $value = "$($one.value)"
    return "begins $($value.Substring(0, [math]::Min(3, $value.Length))), on $($one.domain), hidden from the page's scripts: $($one.httpOnly)"
}
$Watch = "*youtube.com/watch*"
# What YouTube's player is doing, as one line of JSON.
$VideoState = @'
(function () {
  var p = document.querySelector('#movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  var q = v && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
  var has = function (name) { return !!(p && p.classList.contains(name)); };
  // (The element of the question stays in the page after an answer, laid
  // out but empty: what counts is the dialog inside it.)
  var box = document.querySelector('ytd-consent-bump-v2-lightbox');
  var dialog = box && (box.querySelector('tp-yt-paper-dialog') || box);
  var seen = function (el) {
    if (!el) return false;
    if (el.checkVisibility && !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    var r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  var count = function (rule) { try { return document.querySelectorAll(rule).length; } catch (e) { return -1; } };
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
    ask: seen(dialog),
    box: !!box,
    one: count('ytd-button-renderer.ytd-consent-bump-v2-lightbox + ytd-button-renderer.ytd-consent-bump-v2-lightbox button[aria-label]'),
    two: count('.ytd-consent-bump-v2-lightbox > yt-button-shape > button[aria-label="Accept the use of cookies and other data for the purposes described"]')
  });
})()
'@
# The buttons of YouTube's question about cookies, each with the way down
# to it: what a rule that is to press one of them has to name.
$Buttons = @'
(function () {
  var box = document.querySelector('ytd-consent-bump-v2-lightbox');
  if (!box) return 'no question about cookies in the page';
  var all = Array.prototype.slice.call(box.querySelectorAll('button'));
  return all.map(function (b) {
    var path = [], el = b;
    while (el && el !== box && path.length < 8) {
      var names = (typeof el.className === 'string' ? el.className : '').split(/\s+/).filter(Boolean).slice(0, 3).join('.');
      path.unshift(el.tagName.toLowerCase() + (names ? '.' + names : ''));
      el = el.parentElement;
    }
    return '[' + (b.getAttribute('aria-label') || b.textContent.trim().slice(0, 40)) + '] ' + path.join(' > ');
  }).join(' || ');
})()
'@
# Answer that question with no, as a click on "Reject all" would.
$SayNo = @'
(function () {
  var box = document.querySelector('ytd-consent-bump-v2-lightbox');
  if (!box) return 'no question about cookies in the page';
  var all = Array.prototype.slice.call(box.querySelectorAll('button[aria-label]'));
  var no = all.filter(function (b) { return /reject|ablehnen|refuser|rechazar|t\u1eeb ch\u1ed1i/i.test(b.getAttribute('aria-label')); })[0];
  if (!no) return 'no button that says no; the buttons say: ' + all.map(function (b) { return b.getAttribute('aria-label'); }).join(' | ');
  no.click();
  return 'pressed "' + no.getAttribute('aria-label') + '"';
})()
'@
# The advertisements YouTube planned for this video, as the player holds
# them. No advertisement on the screen says little by itself: YouTube does
# not show one before every video. Whether it meant to, the player knows,
# and what Shield took out of its plan is missing here.
$Planned = @'
(function () {
  var p = document.getElementById('movie_player');
  var r = p && p.getPlayerResponse ? p.getPlayerResponse() : null;
  if (!r) return 'the player gave no answer';
  var n = function (x) { return Array.isArray(x) ? x.length : (x ? 1 : 0); };
  var keys = Object.keys(r).filter(function (k) { return /ad/i.test(k); });
  return 'adPlacements ' + n(r.adPlacements) + ', adSlots ' + n(r.adSlots) + ', playerAds ' + n(r.playerAds) + '; all that the plan names with "ad" in it: ' + (keys.join(' ') || 'nothing');
})()
'@
$VideoPlay = @'
(function () {
  var v = document.querySelector('#movie_player video') || document.querySelector('video');
  if (!v) return 'no video in the page';
  if (!v.paused) return 'it was playing';
  return v.play().then(function () { return 'it waited, and plays now'; }, function (e) { return 'it would not start: ' + e.name + ': ' + e.message; });
})()
'@
# Does the page count as touched by its user, and what is its video doing?
$Touched = @'
(function () {
  var a = navigator.userActivation;
  var p = document.getElementById('movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  var state = (p && p.getPlayerState) ? p.getPlayerState() : 'none';
  return 'the page counts as touched by its user: ' + (a ? a.hasBeenActive : 'unknown') +
    ', within the last seconds: ' + (a ? a.isActive : 'unknown') +
    '; the video: ' + (v ? ((v.paused ? 'halted' : 'playing') + ' at ' + (Math.round(v.currentTime * 10) / 10) + ' s, muted ' + v.muted + ', loudness ' + v.volume) : 'none') +
    '; the player says its state is ' + state + ' (-1 not started, 1 playing, 2 halted, 3 waiting, 5 ready)';
})()
'@
# Nothing but a word back. Asked as a click would ask, it makes the page
# count as touched by its user, with no button pressed.
$Touch = "'so told'"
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
# Ask the player every half second for so many seconds. `$answer`: "no"
# answers YouTube's question about cookies with no as soon as it stands;
# "touch" tells the page once, as soon as it answers at all, that its user
# touched it, and leaves the question alone; anything else leaves it alone.
$script:samples = @()
$script:answered = ""
$script:described = $false
function Sampled($seconds, $answer) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        $said = "$(AskPage $Watch $VideoState)"
        $at = [math]::Round($script:clock.Elapsed.TotalSeconds, 1)
        $script:samples += [pscustomobject]@{ at = $at; said = $said }
        if ($answer -eq "touch" -and -not $script:answered -and $said.StartsWith("{")) {
            $script:answered = "$(AskPage $Watch $Touch $true)"
            Say "... the page was told $at s after the start that its user had touched it (no button pressed): $($script:answered)"
        }
        if ($said.Contains('"ask":true')) {
            if (-not $script:described) {
                $script:described = $true
                Say "... YouTube's question about cookies stood $at s after the start; its buttons: $(AskPage $Watch $Buttons)"
            }
            if ($answer -eq "no" -and -not $script:answered) {
                $script:answered = "$(AskPage $Watch $SayNo $true)"
                Say "... answered for this trial $at s after the start: $($script:answered)"
            }
        }
        Start-Sleep -Milliseconds 400
    }
}
# What the answers add up to.
function VideoNote($what) {
    $rows = @(); $trouble = @()
    foreach ($one in $script:samples) {
        if ($one.said.StartsWith("{")) {
            $row = $one.said | ConvertFrom-Json
            $row | Add-Member -NotePropertyName at -NotePropertyValue $one.at
            $rows += $row
        } else {
            $trouble += $one.said
        }
    }
    $moving = @($rows | Where-Object { $_.time -gt 0 -and -not $_.ad }) | Select-Object -First 1
    $began = "not within the time watched"
    if ($moving) {
        $began = "about {0:0.0} s after the start (seen {1:0.0} s after it, {2} s into the video)" -f ($moving.at - $moving.time), $moving.at, $moving.time
    }
    $times = { param($field) @($rows | Where-Object { $_.$field }).Count }
    $end = $rows | Select-Object -Last 1
    Say "${what}: the video itself began to play $began; of $($rows.Count) answers, an advertisement was showing in $(& $times 'ad'), the player was waiting for data in $(& $times 'waiting'), YouTube's notice against ad blockers stood in $(& $times 'wall'), the player showed an error in $(& $times 'error'); frames shown by the end $($end.frames), dropped $($end.dropped)"
    $asked = @($rows | Where-Object { $_.ask })
    if ($asked.Count) {
        $most = { param($field) ($asked | Measure-Object $field -Maximum).Maximum }
        Say "... the question about cookies stood from $($asked[0].at) s to $($asked[-1].at) s after the start; while it stood, the buttons that the two rules of uBlock's list name were there (most at one time): $(& $most 'one') and $(& $most 'two')"
    } else {
        Say "... the question about cookies was not seen"
    }
    $series = @($rows | ForEach-Object { "{0:0.0}:{1}{2}{3}{4}{5}" -f $_.at, $_.time, $(if ($_.ad) { "A" } else { "" }), $(if ($_.waiting) { "w" } else { "" }), $(if ($_.paused) { "p" } else { "" }), $(if ($_.ask) { "c" } else { "" }) }) -join " "
    Say "... answer by answer (seconds since the start:seconds into the video; A an advertisement, w waiting for data, p halted, c the question about cookies stands): $series"
    if ($trouble.Count) { Say "... the page could not be asked $($trouble.Count) times; the first time: $($trouble[0])" }
}
# The engine's windows that stand on the screen by themselves (the mini
# video is one; a tab's view is not).
function EngineWindows {
    @(Get-Process -Id (Family) -ErrorAction Ignore | Where-Object { $_.ProcessName -eq "msedgewebview2" -and $_.MainWindowHandle -ne [IntPtr]::Zero } | ForEach-Object { "'$($_.MainWindowTitle)' at $([Pc]::Place($_.MainWindowHandle))" }) -join "; "
}
# Start the program on a video page with the engine's port open and its
# sound off, and watch the player for a little over half a minute.
# `$answer`: what to do about YouTube's question about cookies (`Sampled`).
# `$rest`: the seconds watched after the first twelve. `$engine`: more
# switches for the engine.
function Watched($name, $folder, $what, $answer, $rest = 25, $engine = "") {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --mute-audio$(if ($engine) { ' ' + $engine })"
    Launch $name $folder @("--window-size", "1100x720", $Video)
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    [void](WaitFor 30 { Traced "window-shown" })
    $script:samples = @(); $script:answered = ""; $script:described = $false
    Sampled 12 $answer
    Picture "$name-after-12-s"
    Sampled $rest $answer
    Picture "$name-at-the-end"
    VideoNote $what
    if ($engine) { Say "... the engine was started with $engine" }
    Say "... advertisements YouTube planned for this video, as the player holds them: $(AskPage $Watch $Planned)"
    Say "... title '$(Title)'; kept out of the page (tab, count): '$(Last 'blocked')'; scripts given $(@(Lines 'shield-script').Count); advertisements the guard saw play: $(@(Lines 'shield-slip').Count); the answer YouTube holds about cookies: $(Answered $Watch)"
    Say "... Shield's filters (ms to make ready, lists, lists missing): '$(Last 'shield-ready')'"
    Say "... the tab's journeys (ms since the process was made): $((@(Get-Content $script:trace -ErrorAction Ignore | Where-Object { ($_ -split "`t")[1] -eq 'nav-start' -and $_ -like '*youtube.com/watch*' } | ForEach-Object { [math]::Round([double](($_ -split "`t")[0])) }) -join ', '))"
}
# Does the video stand still because nobody clicked? The engine's own
# word: the video is asked to start with no click behind the asking, then
# as a click would ask.
function Asked {
    Say "... $(AskPage $Watch $Touched)"
    Say "... the video, asked to start with no click behind the asking: $(AskPage $Watch $VideoPlay)"
    Start-Sleep -Seconds 3
    Say "... three seconds later, $(AskPage $Watch $Touched)"
    Say "... the video, asked to start as a click on it would: $(AskPage $Watch $VideoPlay $true)"
    Start-Sleep -Seconds 3
    Say "... three seconds later, $(AskPage $Watch $Touched)"
}
# Chromium keeps a count, site by site, of how often sound was played there
# (media engagement), and lets a site with a high count start sound by
# itself; a list of such sites comes with Chrome for people who are new.
# Does this engine have that list?
function EngineKnows($folder) {
    $one = Get-Process -Id (Family) -ErrorAction Ignore | Where-Object { $_.ProcessName -eq "msedgewebview2" } | Select-Object -First 1
    if (-not $one) { Say "... the engine: none of its processes found"; return }
    $seat = Split-Path -Parent $one.MainModule.FileName
    $list = Join-Path $seat "MEIPreload"
    $version = ""
    $note = Join-Path $list "manifest.json"
    if (Test-Path $note) { $version = ", version $((Get-Content $note -Raw | ConvertFrom-Json).version)" }
    Say "... the engine: WebView2 $($one.MainModule.FileVersionInfo.ProductVersion) in $seat; a list of sites that may start sound by themselves came with it (a folder MEIPreload there): $(Test-Path $list)$version; such a folder in this profile: $(Test-Path (Join-Path $folder 'webview\EBWebView\MEIPreload'))"
}
# What a profile of this script's own has learnt about sites and sound, as
# its file of preferences has it (read once the program has left).
function Learnt($folder) {
    $file = Join-Path $folder "webview\EBWebView\Default\Preferences"
    if (-not (Test-Path $file)) { return "no file of preferences ($file)" }
    $text = [System.IO.File]::ReadAllText($file)
    $key = '"media_engagement":'
    $from = $text.IndexOf($key)
    if ($from -lt 0) { return "nothing about media engagement in its preferences ($($text.Length) characters)" }
    $i = $from + $key.Length; $depth = 0; $end = -1
    while ($i -lt $text.Length) {
        $c = [string]$text[$i]
        if ($c -eq "{") { $depth++ }
        elseif ($c -eq "}") { $depth--; if ($depth -eq 0) { $end = $i; break } }
        $i++
    }
    if ($end -lt 0) { return "its preferences end inside what they say about media engagement" }
    $said = $text.Substring($from, $end - $from + 1)
    if ($said.Length -gt 700) { $said = $said.Substring(0, 700) + " ..." }
    return $said
}

if (Part "youtube") {
    # ===== real YouTube, Shield as it ships =====
    # The question about cookies is left to Shield, as a person would see
    # it who does nothing: when is it answered, and how?
    Say ""
    Say "--- YouTube with Shield on, as it ships: $Video ---"
    $folder = Join-Path $kept "youtube"
    Watched "02-youtube" $folder "with Shield on, the question about cookies left to Shield" "leave"
    Say "the video, asked to play as a click on it would: $(AskPage $Watch $VideoPlay $true)"
    Start-Sleep -Seconds 3
    Memory "memory, a YouTube video page (Shield on, as it ships)"

    if (Part "mini") {
        # ----- the mini video -----
        # Does the engine's own picture-in-picture come up, and does the
        # video go on in it while another tab is in front?
        Say "the mini video, asked for as a click in the page would: $(AskPage $Watch $MiniOn $true)"
        Start-Sleep -Seconds 2
        Say "... the engine's windows on the screen now: $(EngineWindows)"
        # Another tab, in front: a second start hands its address to the
        # browser that runs and leaves.
        $other = Start-Process -FilePath $Program -ArgumentList @("--data-dir", "`"$folder`"", "https://example.com/") -PassThru
        [void]$other.WaitForExit(15000)
        Start-Sleep -Seconds 3
        $first = AskPage $Watch $VideoState
        Start-Sleep -Seconds 3
        $second = AskPage $Watch $VideoState
        Say "... with another tab in front (tabs, as count and place of the one in front: '$(Last 'tabs')'), the video's page says $first and three seconds later $second"
        Say "... the engine's windows then: $(EngineWindows)"
        Picture "03-other-tab-in-front"
        Say "... and asked to close: $(AskPage $Watch $MiniOff $true); the engine's windows after: $(EngineWindows)"
    }
    Close
}

if (Part "refused") {
    # ===== the same video, the question about cookies answered with no =====
    # Once with Shield and once with Shield paused on YouTube, both in the
    # same state towards YouTube: only side by side does "no advertisement"
    # mean anything.
    Say ""
    Say "--- the same video, cookies refused, Shield on ---"
    Watched "04-youtube-refused" (Join-Path $kept "youtube-refused") "with Shield on, cookies refused" "no"
    Memory "memory, a YouTube video page (Shield on, cookies refused)"
    Close
    Say ""
    Say "--- the same video, cookies refused, Shield paused on YouTube ---"
    $folder = Join-Path $kept "youtube-plain"
    New-Item -ItemType Directory -Force $folder | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $folder "settings.json"), '{"shield":{"allowlist":["youtube.com"]}}')
    Watched "05-youtube-shield-paused" $folder "with Shield paused on YouTube, cookies refused" "no"
    Memory "memory, a YouTube video page (Shield paused, cookies refused)"
    Close
}

if (Part "consent") {
    # ===== the same video, the question about cookies left to the lists =====
    # The lists against cookie notices are off as the browser ships. With
    # them on, a rule of uBlock's list presses a button of YouTube's
    # question. Does that work here, how soon after the question comes up,
    # and which answer does YouTube keep?
    Say ""
    Say "--- the same video, Shield on with its lists against cookie notices ---"
    $folder = Join-Path $kept "youtube-cookie-lists"
    New-Item -ItemType Directory -Force $folder | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $folder "settings.json"), '{"shield":{"lists":{"cookies":true}}}')
    Watched "07-youtube-cookie-lists" $folder "with Shield on and its lists against cookie notices, the question left to them" "leave"
    Memory "memory, a YouTube video page (Shield on, lists against cookie notices on)"
    Close

    # The same with nothing but the rules of that list that are about
    # YouTube alone, as the person's own filters: Shield as it ships
    # otherwise. (The list is the copy that came with the program.)
    Say ""
    Say "--- the same video, Shield as it ships plus uBlock's rules for YouTube's question alone ---"
    $list = Join-Path (Split-Path -Parent $Program) "shield\lists\ublock-cookies.txt"
    $rules = @(Get-Content $list -Encoding UTF8 -ErrorAction Ignore | Where-Object { $_ -match '^([a-z0-9-]+\.)*youtube\.com(,([a-z0-9-]+\.)*youtube\.com)*#[@?]?#' })
    Say "the rules of the list that name YouTube and nothing else: $($rules.Count)"
    foreach ($rule in $rules) { Say "    $rule" }
    if ($rules.Count) {
        $folder = Join-Path $kept "youtube-own-rules"
        New-Item -ItemType Directory -Force (Join-Path $folder "shield") | Out-Null
        [System.IO.File]::WriteAllLines((Join-Path $folder "shield\user.txt"), [string[]]$rules)
        Watched "08-youtube-own-rules" $folder "with Shield as it ships and those rules, the question left to them" "leave"
        Close
    }
}

if (Part "autoplay") {
    # ===== does the video start by itself? =====
    # After Shield's rules had answered YouTube's question, YouTube loaded
    # the page again and the video stood still at its start. Four starts
    # to find out why.
    Say ""
    Say "--- does the video start by itself? 1: nothing to answer, no click ---"
    # A profile that has answered the question before (with no, by this
    # script), then the program started again on the same video: YouTube
    # asks nothing, and nobody clicks.
    $folder = Join-Path $kept "youtube-settled"
    Watched "09-settled-first" $folder "a new profile, cookies refused, to settle the question" "no" 10
    EngineKnows $folder
    Close
    Say "... what that profile has learnt about sites and sound: $(Learnt $folder)"
    Watched "09-settled-again" $folder "the same profile started again, nothing to answer, no click" "leave" 13
    Asked
    Close
    Say "... what that profile has learnt about sites and sound by now: $(Learnt $folder)"

    $list = Join-Path (Split-Path -Parent $Program) "shield\lists\ublock-cookies.txt"
    $rules = @(Get-Content $list -Encoding UTF8 -ErrorAction Ignore | Where-Object { $_ -match '^([a-z0-9-]+\.)*youtube\.com(,([a-z0-9-]+\.)*youtube\.com)*#[@?]?#' })
    Say ""
    Say "the rules of uBlock's list that name YouTube and nothing else: $($rules.Count) (they are the person's own filters in the next three starts)"
    $ruled = {
        param($name)
        $made = Join-Path $kept $name
        New-Item -ItemType Directory -Force (Join-Path $made "shield") | Out-Null
        [System.IO.File]::WriteAllLines((Join-Path $made "shield\user.txt"), [string[]]$rules)
        $made
    }
    if ($rules.Count) {
        Say ""
        Say "--- 2: the rules answer the question; then the engine's own word ---"
        $folder = & $ruled "youtube-rules-asked"
        Watched "10-rules" $folder "with those rules, the question left to them" "leave"
        Asked
        Close

        Say ""
        Say "--- 3: the same, but the page is told beforehand that its user touched it ---"
        $folder = & $ruled "youtube-rules-touched"
        Watched "11-rules-touched" $folder "with those rules, the page told beforehand that its user touched it" "touch"
        Asked
        Close

        Say ""
        Say "--- 4: the same as 2, the engine started so that every page may start sound by itself ---"
        $folder = & $ruled "youtube-rules-flag"
        Watched "12-rules-flag" $folder "with those rules, every page allowed to start sound by itself" "leave" 25 "--autoplay-policy=no-user-gesture-required"
        Asked
        Close
    }
}

# ===== the same video in Microsoft Edge =====
# What the browser that came with Windows needs for the same page, on this
# computer, on the same day: a guest window (no account, nothing kept), on
# a profile folder of this script's own.
if (Part "edge") {
    Say ""
    Say "--- the same video in Microsoft Edge, cookies refused ---"
    $edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $edge) {
        Say "Microsoft Edge was not found on this computer: nothing to compare with"
    } else {
        $folder = Join-Path $kept "edge"
        $script:door = $Port + 1
        # (Edge keeps no trace of ours: what is read from one comes back empty.)
        $script:trace = Join-Path $Out "no-such-trace.txt"
        Say "Microsoft Edge $((Get-Item $edge).VersionInfo.ProductVersion)"
        $script:clock = [System.Diagnostics.Stopwatch]::StartNew()
        $script:p = Start-Process -FilePath $edge -ArgumentList @("--user-data-dir=`"$folder`"", "--guest", "--no-first-run", "--no-default-browser-check", "--mute-audio", "--window-size=1100,720", "--remote-debugging-port=$($script:door)", $Video) -PassThru
        Start-Sleep -Seconds 3
        if ($script:p.HasExited) {
            Say "the Edge that was started left at once (it may have handed the address to another): nothing measured"
        } else {
            $script:samples = @(); $script:answered = ""; $script:described = $false
            Sampled 12 "no"
            Picture "06-edge-after-12-s"
            Sampled 25 "no"
            Picture "06-edge-at-the-end"
            VideoNote "in Microsoft Edge, cookies refused"
            Say "... advertisements YouTube planned for this video, as the player holds them: $(AskPage $Watch $Planned)"
            Say "... the answer YouTube holds about cookies: $(Answered $Watch)"
            Memory "memory, the same page in Microsoft Edge (cookies refused)" "msedge.exe"
            Close
        }
        # Whatever of that Edge still runs (it likes to stay, to start
        # faster next time): only processes whose own command line names
        # this trial's folder. Edge as the person uses it is not among them.
        $left = @(Get-CimInstance Win32_Process -Filter "Name = 'msedge.exe'" -ErrorAction Ignore | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($folder) })
        foreach ($one in $left) { Stop-Process -Id $one.ProcessId -Force -ErrorAction Ignore }
        Say "... processes of that Edge that had to be ended: $($left.Count)"
        Start-Sleep -Seconds 2
        $script:door = $Port
    }
}

# ===== tidying up =====
# The profiles were this script's own; nothing of the person's was in them.
if ($kept.StartsWith($Out) -and (Test-Path $kept)) {
    # (The engine's processes may hold a file for a moment after they were
    # told to leave.)
    Say ""
    Say "the profiles of this trial were taken away again: $(Removed $kept)"
}
Say "$($Error.Count) errors in this script itself"
foreach ($e in $Error) { Say "script error, line $($e.InvocationInfo.ScriptLineNumber): $e" }
