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
# - The parts "answer", "causes" and "again" follow a start more closely:
#   a line to the page stays open (the same port), and a small script of
#   this trial's own takes notes inside the page: when YouTube's question
#   comes, what is pressed in it and whether a person or a script pressed,
#   when the page leaves and comes back, when the video starts. It listens
#   and presses nothing. The engine tells which addresses the page asks
#   for and what became of each. In these parts it is the browser that
#   answers YouTube's question, as it ships (it presses "Accept all");
#   "causes" changes one thing at a time about Shield, in settings of the
#   trial's own profiles.
# - "again" starts the browser again on a profile that has its answer,
#   straight into the video: does the video start by itself? Three times
#   as it ships; twice with the page told that its user touched it (no
#   button is pressed for that); twice after this script wrote into that
#   profile's file of preferences, while the program was not running, that
#   YouTube is a site where sound was often played (what Chromium calls
#   media engagement, and goes by when it lets a site start sound).
# - "ways" asks the same where the engine's own list of sites that may
#   start sound no longer counts for YouTube. Chromium goes by that list
#   only until a site was visited twenty times: so this part writes into
#   the preferences of its profile, while the program is not running,
#   that YouTube was visited 25 times and no sound was counted there (the
#   state a profile is in after some weeks, if the engine counts none).
#   Then: as it ships; with the page told that its user touched it; with
#   YouTube written into the profile as a site whose sound is allowed by
#   name; and with YouTube written in as a site where sound is often played.
# - "named" asks what the browser's own way is worth: it names sites to
#   the engine as free to start sound (YouTube always; a test site with
#   --sound-from). On example.com, once not named and once named, a short
#   quiet tone is started with no click behind it: with the document, and
#   some seconds after the page has come.
# - "waits" asks why a video stands at 0:00 for some seconds before it
#   begins (docs\RESEARCH.md 4). On a profile that has its answer it
#   starts the browser straight into the video and asks the player, about
#   once a second, what it holds. In every start this script counts in
#   the page two things the player does that uBlock's rule against the
#   wait goes by (its signs), writes down what the player held at the
#   moment of each, when the rule's own code came into the page and how
#   long the player waited, and loads the page once more so that the
#   counting is there from the document's start. -Times starts are as the
#   browser ships. In twice as many, a sign that came while nobody else
#   listened, or before the player waited, is said once more as soon as
#   somebody else listens and the player waits (the script asks a list of
#   its own whether it holds a certain name, which the rule listens for).
#   At every answer the rule's own flag is read from outside (the engine
#   tells what a function was made among). Nothing is pressed.
# - "held" is for a build that carries the browser's own answer to that
#   wait (docs\DECISIONS.md D-061): Shield listens for the sign from the
#   start of the page and says it once more when the rule has come. For
#   that Shield must be the first to listen, so here this script puts
#   nothing between the page's functions and their callers and counts no
#   signs: it reads the player every 20 ms and nothing else. -Times
#   starts, as the browser ships: how long the video waited in each, and
#   whether the browser noted a video that stayed held back.
# - Addresses are written down without the values of their query, and the
#   names of video servers are left out: both can tell where on the
#   network this computer is. The browser's own traces are cut the same
#   way before they are kept. What the engine itself could write down
#   about the network (the part "first") stays on this computer: do not
#   pass first-netlog.json and first-trace.json on.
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
    # autoplay, answer, causes, again, ways, named, waits, held, edge.
    # (What the computer is, is always written down.)
    [string]$Parts = "start,first,youtube,mini,refused,edge",
    # How often the part "answer" starts the browser on each disk, the
    # part "held" as it ships, and the part "waits" as it ships (and twice
    # as often with a sign said once more).
    [int]$Times = 5
)
$ErrorActionPreference = "Continue"
# Numbers are written with a point, whatever this computer's language is.
[System.Threading.Thread]::CurrentThread.CurrentCulture = [System.Globalization.CultureInfo]::InvariantCulture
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
    # When Windows made the process, in milliseconds since 1970: the trace
    # counts from there, and the page and the engine have clocks of their own.
    $script:born = NowMs
    $mark = $Error.Count
    try { $script:born = ($script:p.StartTime.ToUniversalTime() - $script:epoch).TotalMilliseconds } catch { }
    while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
}
# Close it as a person does, by its window; by force only if that fails.
function Close {
    Unwire
    if ($script:p -and -not $script:p.HasExited) {
        [void]$script:p.CloseMainWindow()
        if (-not $script:p.WaitForExit(8000)) { Stop-Process -Id $script:p.Id -Force -ErrorAction Ignore; [void]$script:p.WaitForExit(5000) }
    }
    # The engine's own processes take a moment to notice and leave.
    Start-Sleep -Seconds 2
    Tidy $script:trace
}
# A line of text as it may be kept: an address in it loses the values of
# its query (they can hold what is nobody's business) and the name of a
# video server (it tells where on the network this computer is).
function Scrubbed($text) {
    $cut = [regex]::Replace("$text", '([?&][^=&#\s"]+)=[^&#\s"]*', '$1')
    $cut = [regex]::Replace($cut, '//[A-Za-z0-9.-]*\.googlevideo\.com', '//(a video server).googlevideo.com')
    # (The same servers under YouTube's own name, rr2---sn-....c.youtube.com:
    # the letters after "sn-" name the place the server stands in.)
    $cut = [regex]::Replace($cut, '//[A-Za-z0-9.-]*---sn-[A-Za-z0-9-]+\.', '//(a video server).')
    # (An address of this computer on the network can also stand in the
    # path of an address, or anywhere as four numbers.)
    $cut = [regex]::Replace($cut, '/ip/[^/\s"]+', '/ip/(left out)')
    [regex]::Replace($cut, '(?<![\d.])(?!127\.|0\.)\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(?![\d.])', '(numbers left out)')
}
# One address, cut the same way and not too long.
function Shown($address) {
    $text = "$address"
    if ($text.StartsWith("data:")) { return "data:(not kept)" }
    $text = Scrubbed ([regex]::Replace($text, '#.*$', ''))
    if ($text.Length -gt 170) { $text = $text.Substring(0, 170) + "..." }
    $text
}
# The browser's trace of a start, cut that way once the browser has left.
function Tidy($file) {
    if (-not $file -or -not (Test-Path $file)) { return }
    $lines = @(Get-Content $file -Encoding UTF8 | ForEach-Object { Scrubbed $_ })
    [System.IO.File]::WriteAllLines($file, [string[]]$lines)
}
$script:epoch = [DateTime]::new(1970, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
function NowMs { ([DateTime]::UtcNow - $script:epoch).TotalMilliseconds }
$script:born = 0.0
$script:wire = $null
$script:pending = $null
function Unwire {
    if ($script:wire) {
        $mark = $Error.Count
        try { $script:wire.Abort(); $script:wire.Dispose() } catch { }
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    }
    $script:wire = $null
    $script:pending = $null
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

# ----- a line to the page that stays open (the parts "answer", "causes", "again", "ways", "named") -----
# The notes a page takes of itself. The script is put into every document
# of the tab before the page's own scripts run; it listens and changes
# nothing. A note leaves the page through a function the engine puts
# there for this trial (skanproTrialNote); until that function is there,
# the note waits.
$NoteTaker = @'
(function () {
  if (window.top !== window || window.__skanproTrial) return;
  // What was noted and has not left yet. (The way out, a function the
  // script that listens puts into the page, is not there in the first
  // moments of a document.)
  var kept = [];
  Object.defineProperty(window, '__skanproTrial', { value: kept });
  // No kind of note may crowd out the others (a page can fail to load a
  // hundred pictures): so many of a kind from one document, and no more.
  var most = { 'not-loaded': 40, error: 40, rejection: 40, video: 60 };
  var noted = {};
  var send = function () {
    while (kept.length) {
      try { window.skanproTrialNote(kept[0]); } catch (e) { return; }
      kept.shift();
    }
  };
  var tell = function (kind, text) {
    var n = noted[kind] = (noted[kind] || 0) + 1;
    var limit = most[kind] || 150;
    if (n > limit) return;
    kept.push(JSON.stringify({
      t: performance.timeOrigin + performance.now(),
      k: kind,
      s: (n === limit ? '(the last note of this kind that is taken from this document) ' : '') + String(text === undefined ? '' : text).slice(0, 320)
    }));
    send();
  };
  var where = function (u) {
    try { var x = new URL(u, location.href); return x.host + x.pathname.slice(0, 80); } catch (e) { return 'somewhere'; }
  };
  var short = function (s, n) { return String(s || '').replace(/\s+/g, ' ').trim().slice(0, n); };
  var nav = (performance.getEntriesByType && performance.getEntriesByType('navigation')[0]) || {};
  tell('document', location.host + location.pathname + ', arrived by ' + (nav.type || 'unknown') + ', ' + document.readyState);
  var BOX = 'ytd-consent-bump-v2-lightbox';
  var ONE = 'ytd-button-renderer.ytd-consent-bump-v2-lightbox + ytd-button-renderer.ytd-consent-bump-v2-lightbox button[aria-label]';
  var TWO = '.ytd-consent-bump-v2-lightbox > yt-button-shape > button[aria-label="Accept the use of cookies and other data for the purposes described"]';
  window.addEventListener('click', function (e) {
    var path = e.composedPath ? e.composedPath() : [];
    var t = (path.length && path[0].tagName) ? path[0] : e.target;
    var b = (t && t.closest) ? (t.closest('button, a, [role="button"]') || t) : null;
    var inside = !!(t && t.closest && t.closest(BOX));
    tell('click', (e.isTrusted ? 'by a person (trusted)' : 'by a script (not trusted)') + ', ' + (inside ? 'inside' : 'outside') +
      ' the question, on ' + (b ? b.tagName.toLowerCase() + ' "' + short(b.getAttribute('aria-label') || b.textContent, 70) + '"' : 'nothing with a name'));
  }, true);
  window.addEventListener('pagehide', function (e) { tell('leaving', 'pagehide' + (e.persisted ? ', kept for going back' : '')); }, true);
  window.addEventListener('beforeunload', function () { tell('leaving', 'beforeunload'); }, true);
  window.addEventListener('error', function (e) {
    if (e && e.message !== undefined && e.message !== null) {
      tell('error', short(e.message, 160) + ' at ' + where(e.filename) + ':' + e.lineno);
    } else if (e && e.target && e.target.tagName) {
      tell('not-loaded', e.target.tagName.toLowerCase() + ' ' + where(e.target.src || e.target.href || ''));
    }
  }, true);
  window.addEventListener('unhandledrejection', function (e) {
    var r = e.reason;
    tell('rejection', short((r && (r.message || r.name)) || r, 160));
  }, true);
  ['play', 'playing', 'pause', 'ended'].forEach(function (name) {
    document.addEventListener(name, function (e) {
      var v = e.target;
      if (!v || v.tagName !== 'VIDEO') return;
      tell('video', name + ' at ' + (Math.round(v.currentTime * 10) / 10) + ' s' + (v.muted ? ', muted' : ''));
    }, true);
  });
  var seen = function (el) {
    if (!el) return false;
    if (el.checkVisibility && !el.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return false;
    var r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  var count = function (root, rule) { try { return root.querySelectorAll(rule).length; } catch (e) { return -1; } };
  var lastBox = '', lastTouch = 'x', lastCookie = 'x', ticks = 0;
  var look = function () {
    var box = document.querySelector(BOX);
    var dialog = box && (box.querySelector('tp-yt-paper-dialog') || box);
    var size = box ? (box.textContent || '').length : 0;
    var sig = !box ? 'none' : [seen(dialog), count(box, 'button'), count(document, ONE), count(document, TWO), size].join(' ');
    if (sig !== lastBox) {
      lastBox = sig;
      if (!box) {
        tell('question', 'not in the page');
      } else {
        var words = short(dialog.innerText, 4000);
        tell('question', (seen(dialog) ? 'on the screen' : 'in the page, not on the screen') + '; buttons ' + count(box, 'button') +
          '; the two rules find ' + count(document, ONE) + ' and ' + count(document, TWO) + '; ' + size + ' characters in it; what can be read begins "' +
          words.slice(0, 70) + '" and ends "' + words.slice(-50) + '"');
      }
    }
    var a = navigator.userActivation;
    var touch = a ? String(a.hasBeenActive) : 'unknown';
    if (touch !== lastTouch) { lastTouch = touch; tell('touched', 'the page counts as touched by its user: ' + touch); }
    // (Twice a second is often enough to ask for the cookies.)
    ticks++;
    if (ticks % 5 === 1) {
      var cookie = 'cannot be read';
      try {
        var m = /(?:^|; )SOCS=([^;]{0,3})/.exec(document.cookie || '');
        cookie = m ? 'begins ' + m[1] : 'not there';
      } catch (e) {}
      if (cookie !== lastCookie) { lastCookie = cookie; tell('answer', 'the cookie that holds the answer, as the page can read it: ' + cookie); }
    }
    send();
  };
  look();
  setInterval(look, 100);
  // The moment the question and its first button come into the page: a
  // rule that is to press one of them acts in that same moment.
  var stage = 0;
  var arrival = new MutationObserver(function () {
    var box = document.querySelector(BOX);
    if (!box) return;
    if (stage === 0) { stage = 1; tell('arrival', 'the question came into the page'); }
    if (box.querySelector('button')) {
      tell('arrival', 'its first button came into the page; buttons now ' + count(box, 'button') + '; the two rules find ' + count(document, ONE) + ' and ' + count(document, TWO));
      arrival.disconnect();
    }
  });
  arrival.observe(document, { childList: true, subtree: true });
  // (A question that has not come after a minute is not looked for at
  // every change of the page any more; the look ten times a second goes on.)
  setTimeout(function () { arrival.disconnect(); }, 60000);
})()
'@
# The question as it stands, for a start in which it never went away.
$Outline = @'
(function () {
  var box = document.querySelector('ytd-consent-bump-v2-lightbox');
  if (!box) return 'no question in the page';
  var dialog = box.querySelector('tp-yt-paper-dialog') || box;
  var words = String(dialog.innerText || '').replace(/\s+/g, ' ').trim();
  var buttons = Array.prototype.slice.call(box.querySelectorAll('button')).map(function (b) {
    return '[' + String(b.getAttribute('aria-label') || b.textContent || '').trim().slice(0, 40) + (b.disabled ? ', switched off' : '') + ']';
  }).join(' ');
  var turning = box.querySelectorAll('tp-yt-paper-spinner, tp-yt-paper-spinner-lite, yt-spinner, .spinner, [aria-busy="true"]').length;
  return 'what can be read of it (' + words.length + ' characters) begins "' + words.slice(0, 160) + '" and ends "' + words.slice(-120) +
    '"; its buttons: ' + buttons + '; things in it that turn while one waits: ' + turning + '; the document is ' + document.readyState +
    ' and ' + document.visibilityState + '; the network, as the page sees it, is ' + (navigator.onLine ? 'there' : 'gone');
})()
'@
# The kinds of line in the browser's own trace that belong into the story
# of a start.
$Kinds = @("nav-start", "load-started", "load-finished", "doc-request", "held", "released", "kept-out", "blocked",
    "shield-script", "shield-script-ready", "shield-script-late", "shield-slip", "shield-seen", "worker-request",
    "worker-stopped", "worker-stop", "workers", "audible", "sound-from", "title")
Add-Type -AssemblyName System.Web.Extensions
# (What the engine says is read with this and not with ConvertFrom-Json,
# which gives up on names that differ only in capitals.)
$script:reader = New-Object System.Web.Script.Serialization.JavaScriptSerializer
$script:reader.MaxJsonLength = [int]::MaxValue
$script:part = [byte[]]::new(262144)
$script:gathered = [System.IO.MemoryStream]::new()
$script:sent = 0            # questions sent on this line
$script:replies = @{}       # the number of a question -> the engine's answer
$script:broken = ""         # why the line is of no use any more, if it is
$script:deaf = 0            # what the engine said and this script could not read
$script:skew = $null        # seconds to add to the engine's clock for seconds since 1970
$script:calls = @{}         # what the page asked the network for, by the engine's number for it
$script:heard = New-Object System.Collections.ArrayList   # the same, in the order it was asked
$script:notes = New-Object System.Collections.ArrayList   # what the page noted, and what the engine told of the tab
$script:touching = $false   # tell every new video page that its user touched it?
$script:word = ""           # how the last start that was followed went
# Send the engine a question; the number it goes by, or 0 if it did not leave.
function Send($method, $with) {
    if (-not $script:wire -or $script:broken) { return 0 }
    $script:sent++
    $mine = $script:sent
    $mark = $Error.Count
    try {
        $ask = @{ id = $mine; method = $method; params = $with } | ConvertTo-Json -Depth 6 -Compress
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($ask)
        $limit = [System.Threading.CancellationTokenSource]::new(5000)
        [void]$script:wire.SendAsync([System.ArraySegment[byte]]::new($bytes, 0, $bytes.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
        return $mine
    } catch {
        $script:broken = "nothing could be sent: $($_.Exception.Message)"
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        return 0
    }
}
# One thing the engine said. Most of it is of no use here and is not even
# read: only its first words are looked at. (What the engine says of
# headers and of what a page sends is never read, and nothing is kept as
# it came: only what is made of it below.)
function Heard($text) {
    $mark = $Error.Count
    try {
        if ($text.StartsWith('{"id":')) {
            $m = $script:reader.DeserializeObject($text)
            $script:replies[[int]$m.id] = $m
            return
        }
        if (-not $text.StartsWith('{"method":"')) { return }
        $end = $text.IndexOf('"', 11)
        if ($end -lt 0) { return }
        $kind = $text.Substring(11, $end - 11)
        if ($kind -eq "Runtime.bindingCalled") {
            $m = $script:reader.DeserializeObject($text)
            if ("$($m.params.name)" -ne "skanproTrialNote") { return }
            $n = $script:reader.DeserializeObject("$($m.params.payload)")
            [void]$script:notes.Add([pscustomobject]@{ at = [double]$n.t; what = "page    $($n.k): $(Scrubbed $n.s)" })
        } elseif ($kind -eq "Network.requestWillBeSent") {
            $p = $script:reader.DeserializeObject($text).params
            $stamp = [double]$p.timestamp
            if ($null -eq $script:skew -and $p.wallTime) { $script:skew = [double]$p.wallTime - $stamp }
            $at = ($stamp + [double]$script:skew) * 1000
            $id = "$($p.requestId)"
            $old = $script:calls[$id]
            if ($old -and $p.redirectResponse) {
                $old.ended = $at
                $old.how = "sent on to another address ($($p.redirectResponse.status))"
            }
            $one = [pscustomobject]@{ at = $at; verb = "$($p.request.method)"; place = (Shown $p.request.url); kind = "$($p.type)"; answered = $null; ended = $null; how = "" }
            $script:calls[$id] = $one
            [void]$script:heard.Add($one)
        } elseif ($kind -eq "Network.responseReceived") {
            $p = $script:reader.DeserializeObject($text).params
            $one = $script:calls["$($p.requestId)"]
            if (-not $one) { return }
            $one.answered = ([double]$p.timestamp + [double]$script:skew) * 1000
            $how = "$($p.response.status)"
            if ("$($p.response.statusText)" -eq "Blocked") { $how += " (kept out by Shield)" }
            if ($p.response.fromServiceWorker) { $how += ", answered by the service worker of the site" }
            if ($p.response.fromDiskCache) { $how += ", out of the engine's store" }
            $one.how = $how
        } elseif ($kind -eq "Network.loadingFinished" -or $kind -eq "Network.loadingFailed") {
            $p = $script:reader.DeserializeObject($text).params
            $one = $script:calls["$($p.requestId)"]
            if (-not $one) { return }
            $one.ended = ([double]$p.timestamp + [double]$script:skew) * 1000
            if ($kind -eq "Network.loadingFailed") {
                $how = "failed: $($p.errorText)"
                if ($p.canceled) { $how += ", given up by the page" }
                if ($p.blockedReason) { $how += ", stopped by the engine ($($p.blockedReason))" }
                if ($one.how) { $how = "$($one.how), then $how" }
                $one.how = $how
            }
        } elseif ($kind -eq "Page.frameNavigated") {
            $f = $script:reader.DeserializeObject($text).params.frame
            if ($f.parentId) { return }
            # (The engine gives no time with this: the time it was heard.)
            [void]$script:notes.Add([pscustomobject]@{ at = (NowMs); what = "engine  the tab now shows $(Shown $f.url)" })
            if ($script:touching -and "$($f.url)" -like $Watch) {
                [void](Send "Runtime.evaluate" @{ expression = $Touch; returnByValue = $true; userGesture = $true })
                [void]$script:notes.Add([pscustomobject]@{ at = (NowMs); what = "trial   the page was told that its user touched it (no button pressed)" })
            }
        }
    } catch {
        $script:deaf++
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    }
}
# Listen on the line for so many milliseconds. (One receive is under way
# at any time and is waited for in pieces: a receive that is given up
# takes the whole line with it.)
function Listen($ms) {
    if (-not $script:wire -or $script:broken) {
        if ($ms -gt 0) { Start-Sleep -Milliseconds $ms }
        return
    }
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $mark = $Error.Count
    try {
        while ($true) {
            if (-not $script:pending) {
                $script:pending = $script:wire.ReceiveAsync([System.ArraySegment[byte]]::new($script:part, 0, $script:part.Length), [System.Threading.CancellationToken]::None)
            }
            $left = [int]($ms - $timer.ElapsedMilliseconds)
            if ($left -lt 0) { $left = 0 }
            if (-not $script:pending.Wait($left)) { break }
            $got = $script:pending.Result
            $script:pending = $null
            if ("$($got.MessageType)" -eq "Close") { $script:broken = "the engine closed the line"; break }
            $script:gathered.Write($script:part, 0, $got.Count)
            if ($got.EndOfMessage) {
                $text = [System.Text.Encoding]::UTF8.GetString($script:gathered.ToArray())
                $script:gathered.SetLength(0)
                Heard $text
            }
            # (Never longer than asked for by much, however much is said.)
            if ($timer.ElapsedMilliseconds -gt ($ms + 1500)) { break }
        }
    } catch {
        $script:broken = "the line broke: $($_.Exception.Message)"
        $script:pending = $null
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    }
}
# A question to the engine on that line and its answer: what the engine
# gave, or a line of words that says what went wrong.
function Tell($method, $with, $wait = 5000) {
    $mine = Send $method $with
    if (-not $mine) { return "there is no line to the page ($($script:broken))" }
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    while (-not $script:replies.ContainsKey($mine)) {
        if ($script:broken) { return "the line to the page is gone ($($script:broken))" }
        if ($timer.ElapsedMilliseconds -gt $wait) { return "no answer within $wait ms" }
        Listen 40
    }
    $answer = $script:replies[$mine]
    $script:replies.Remove($mine)
    if ($answer.error) { return "the engine refused: $($answer.error.message)" }
    return $answer.result
}
# Run a line of script in the page, over that line.
function Asks($expression, $gesture = $false) {
    $got = Tell "Runtime.evaluate" @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture }
    if ($got -is [string]) { return $got }
    if ($got.exceptionDetails) {
        $threw = "$($got.exceptionDetails.exception.description)"
        return "the page threw: $(($threw -split "`n")[0])"
    }
    return "$($got.result.value)"
}
# How YouTube's cookie that holds the answer begins, over that line.
function Cookie {
    $got = Tell "Network.getCookies" @{}
    if ($got -is [string]) { return $got }
    $one = @($got.cookies | Where-Object { "$($_.name)" -eq "SOCS" }) | Select-Object -First 1
    if (-not $one) { return "no such cookie" }
    $value = "$($one.value)"
    return "begins $($value.Substring(0, [math]::Min(3, $value.Length)))"
}
# Open the line: to the tab of the program that was just started.
# -> nothing if it stands, or why it does not.
function Wire($like, $seconds) {
    Unwire
    $script:sent = 0; $script:replies = @{}; $script:broken = ""; $script:deaf = 0; $script:skew = $null
    $script:calls = @{}
    $script:heard = New-Object System.Collections.ArrayList
    $script:notes = New-Object System.Collections.ArrayList
    $script:gathered.SetLength(0)
    $until = (Get-Date).AddSeconds($seconds)
    $why = "the engine showed no page within $seconds s"
    $mark = $Error.Count
    while ((Get-Date) -lt $until -and -not $script:wire) {
        # (The engine's port is open once the engine has made a view.)
        if (Traced "view-created") {
            try {
                $web = New-Object System.Net.WebClient
                $web.Proxy = $null
                $pages = @(($web.DownloadString("http://127.0.0.1:$($script:door)/json/list") | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_.type -eq "page" })
                $page = $pages | Where-Object { $_.url -like $like } | Select-Object -First 1
                if (-not $page -and $pages.Count -eq 1) { $page = $pages[0] }
                if ($page) {
                    $socket = [System.Net.WebSockets.ClientWebSocket]::new()
                    $limit = [System.Threading.CancellationTokenSource]::new(8000)
                    [void]$socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $limit.Token).GetAwaiter().GetResult()
                    $script:wire = $socket
                }
            } catch {
                $why = "the engine could not be reached: $($_.Exception.Message)"
            }
        }
        if (-not $script:wire) { Start-Sleep -Milliseconds 50 }
    }
    while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
    if (-not $script:wire) { return $why }
    $first = Tell "Page.enable" @{}
    if ($first -is [string]) { return "the engine did not answer on the line: $first" }
    # What the line needs, each of which the engine has to take. (Nothing
    # of what a page sends is asked for.)
    $steps = @(
        @("Network.enable", @{ maxPostDataSize = 0 }),
        @("Runtime.addBinding", @{ name = "skanproTrialNote" }),
        @("Page.addScriptToEvaluateOnNewDocument", @{ source = $NoteTaker }),
        @("Runtime.evaluate", @{ expression = $NoteTaker; returnByValue = $true })
    )
    $refused = @()
    foreach ($step in $steps) {
        # (A new profile on a slow disk has taken more than five seconds
        # for the first of these.)
        $got = Tell $step[0] $step[1] 20000
        if ($got -is [string]) { $refused += "$($step[0]): $got" } elseif ($got.exceptionDetails) { $refused += "$($step[0]): the page threw $($got.exceptionDetails.exception.description)" }
    }
    if ($refused.Count) { return "the engine did not take what the line needs: $($refused -join '; ')" }
    return ""
}
# The first note that reads like this, or nothing.
function Noted($like) {
    foreach ($n in $script:notes) { if ($n.what -like $like) { return $n } }
    return $null
}
# Everything known of this start in the order it happened: the notes of
# the page, what it asked the network for with what became of it, and the
# browser's own trace. Each with its time in milliseconds since 1970.
function Gathered {
    $all = New-Object System.Collections.ArrayList
    foreach ($n in $script:notes) { [void]$all.Add($n) }
    foreach ($c in $script:heard) {
        $took = "no answer by the end"
        if ($c.ended) { $took = "{0:0} ms" -f ($c.ended - $c.at) } elseif ($c.answered) { $took = "answered after {0:0} ms, not finished by the end" -f ($c.answered - $c.at) }
        $how = "$($c.how)"
        if (-not $how) { $how = "-" }
        # (Pictures, pieces of video and the like that simply arrived are
        # left out of the report; the file of the start has them.)
        $dull = [bool]$c.ended -and ($how -match '^(200|204|206|304)') -and ((@("Image", "Media", "Font", "Stylesheet") -contains $c.kind) -or ($c.place -like "*googlevideo.com/*"))
        [void]$all.Add([pscustomobject]@{ at = $c.at; what = "asked   $($c.verb) $($c.place) [$($c.kind)]: $how; $took"; dull = $dull })
    }
    foreach ($line in (Get-Content $script:trace -Encoding UTF8 -ErrorAction Ignore)) {
        $f = $line -split "`t"
        if ($f.Count -lt 2 -or ($Kinds -notcontains $f[1]) -or ($f[0] -notmatch '^[0-9.]+$')) { continue }
        [void]$all.Add([pscustomobject]@{ at = $script:born + [double]$f[0]; what = "browser $(Scrubbed (($f | Select-Object -Skip 1) -join ' '))"; dull = $false })
    }
    @($all | Sort-Object at)
}
# Write the part of that story between two moments into the report.
function Story($rows, $from, $to, $most) {
    $shown = 0; $more = 0
    foreach ($x in $rows) {
        if ($x.at -lt $from -or $x.at -gt $to -or $x.dull) { continue }
        if ($shown -ge $most) { $more++; continue }
        Say ("    {0,8:0.000}  {1}" -f (($x.at - $script:born) / 1000), $x.what)
        $shown++
    }
    if ($more) { Say "    ... and $more more lines in that time: the file of this start has all of them" }
}
# What the engine has open (tabs, frames of other sites, service workers).
function Targets {
    $mark = $Error.Count
    try {
        $web = New-Object System.Net.WebClient
        $web.Proxy = $null
        @(($web.DownloadString("http://127.0.0.1:$($script:door)/json/list") | ConvertFrom-Json) | ForEach-Object { $_ } | ForEach-Object { "$($_.type) $(Shown $_.url)" })
    } catch {
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        "could not be asked"
    }
}
# ----- the part "waits": a video that stands at 0:00 before it begins -----
# What the player holds, as one line of JSON. The first three are what
# uBlock's rule against the wait goes by (is the player waiting for data,
# how much video it has in store, how large the picture is); "mark" is
# what that rule writes into the page's settings before it has the video
# loaded again, "again" whether the player's answer came from such a
# second asking.
$Inside = @'
(function () {
  var p = document.getElementById('movie_player');
  var call = function (name) { try { return (p && p[name]) ? p[name]() : null; } catch (e) { return null; } };
  var s = call('getStatsForNerds'), o = call('getPlayerStateObject'), g = call('getProgressState'), r = call('getPlayerResponse');
  var ua = ''; try { ua = String(window.ytcfg.data_.INNERTUBE_CONTEXT.client.userAgent); } catch (e) {}
  var base = ''; try { base = String(r.playbackTracking.videostatsPlaybackUrl.baseUrl); } catch (e) {}
  var n = window.__skanproWaits || {};
  return JSON.stringify({
    buffering: o ? !!o.isBuffering : null,
    health: s ? String(s.buffer_health_seconds) : '',
    size: s ? String(s.resolution) : '',
    debug: (s && s.debug_info) ? String(s.debug_info).slice(0, 40) : '',
    current: g ? Math.round(g.current * 10) / 10 : -1,
    duration: g ? Math.round(g.duration) : -1,
    loaded: g ? Math.round(g.loaded * 10) / 10 : -1,
    mark: (ua.match(/; (channel|oaeb|eafg|yaf4)\b/) || [])[1] || '',
    again: base.indexOf('reloadxhr') >= 0,
    status: (r && r.playabilityStatus) ? String(r.playabilityStatus.status) : '',
    snack: n.snack || 0,
    piece: n.piece || 0
  });
})()
'@
# Did uBlock's rule against the wait get into this page? It rewrites the
# first of the page's own scripts that begins a certain way, and the code
# it writes in front goes between three of the engine's own functions and
# their callers. Both can be seen from the page: which script took the
# code and how that script goes on, and which others could have taken it.
$Patched = @'
(function () {
  var all = document.scripts, own = 0, fit = [], holds = [];
  for (var i = 0; i < all.length; i++) {
    if (all[i].src) continue;
    own++;
    var t = all[i].textContent || '';
    var end = t.indexOf('window.Promise.prototype.then,i)})();');
    if (t.indexOf('reloadxhr') >= 0) {
      holds.push('number ' + own + ' (' + t.length + ' characters; the rule.s code begins at character ' + t.indexOf('(()=>{if("YOUTUBE_PREMIUM_LOGO"') +
        '; after it the script goes on "' + (end >= 0 ? t.slice(end + 37, end + 97) : '?').replace(/\s+/g, ' ') + '")');
    } else if (/(\(function serverContract\(\)|^if \(window\.ytcsi|^writeEmbed)/.test(t) && /serverContract|js_ld|writeEmbed/.test(t) && t.indexOf('MutationObserver') < 0) {
      fit.push(own);
    }
  }
  var look = function (f) { try { return Function.prototype.toString.call(f).replace(/\s+/g, ' ').slice(0, 40); } catch (e) { return 'cannot be read'; } };
  return 'of the ' + own + ' scripts written into the page itself, the rule.s code is in ' + (holds.join(', ') || 'none') + '; others the rule could have taken: ' + (fit.join(', ') || 'none') +
    '; the document is ' + document.readyState + '; Map.has reads as "' + look(Map.prototype.has) + '", Array.push as "' + look(Array.prototype.push) +
    '", Promise.then as "' + look(Promise.prototype.then) + '", setTimeout as "' + look(window.setTimeout) + '", JSON.stringify as "' + look(JSON.stringify) +
    '", fetch as "' + look(window.fetch) + '"';
})()
'@
# The two things the player does that the rule takes as a sign of the
# wait, counted: it asks whether anyone listens for a snackbar message
# (the small notice at the foot of the page), and it puts a piece of 104
# or 105 bytes on a list. The counting goes between the same two
# functions and their callers as the rule does, and passes everything on.
# With each sign it writes down what the player held at that moment, read
# the way the rule reads it; the same reading is taken every 20 ms for
# half a minute and written down when it changes. It also notes when the
# rule's code came into the page (the rule alone goes between
# Promise.prototype.then and its callers), when the document was read to
# its end (the rule begins to watch the page at that event), how long the
# player waited with nothing in store, and how often the page calls the
# two functions. Where SAY_AGAIN is true, a sign that came while nobody
# else listened, or while the player did not wait yet, is said once more
# when somebody else listens and the player waits: the script asks a list
# of its own whether it holds the name the rule listens for. Where
# COUNT_SIGNS is false, nothing is put between the two functions and their
# callers and no sign is counted or said: the player is read every 20 ms,
# and that is all. (Both are filled in before the text goes to the page.)
$SignCounter = @'
(function () {
  if (window.top !== window || window.__skanproWaits) return;
  var sayAgain = SAY_AGAIN, counting = COUNT_SIGNS;
  var n = { counting: counting, snack: 0, piece: 0, when: [], turns: [], data: [], said: [], calls: [], since: Math.round(performance.now()),
    ruleAfter: -1, ruleBy: -1, ready: -1, loaded: -1, inTime: 'not known', waited: -1, begun: -1, hases: 0, pushes: 0 };
  Object.defineProperty(window, '__skanproWaits', { value: n });
  var now = function () { return Math.round(performance.now()) / 1000; };
  var busy = false, mine = false, pending = false, signAt = 0, ownHas = null;
  // Is the rule's code in the page yet? It is the only one that puts a
  // function of its own between Promise.prototype.then and its callers.
  var ruleIn = function () { try { return !/^function \w/.test(Function.prototype.toString.call(Promise.prototype.then)); } catch (e) { return false; } };
  var ruleSeen = function () {
    if (n.ruleBy >= 0) return true;
    if (ruleIn()) { n.ruleBy = now(); return true; }
    n.ruleAfter = now();
    return false;
  };
  // Does anyone but this script listen at Map.prototype.has? (Whoever
  // comes later puts his function around the one that is there.)
  var alone = function () { return Map.prototype.has === ownHas; };
  // (The rule begins to watch the page when this event comes: was its
  // code in the page by then?)
  document.addEventListener('DOMContentLoaded', function () {
    n.ready = now(); n.inTime = ruleSeen() ? 'yes' : 'NO';
    if (counting) n.calls.push('by the time the document was read to its end: has ' + n.hases + ', push ' + n.pushes);
  }, true);
  window.addEventListener('load', function () { n.loaded = now(); }, true);
  // What uBlock's rule reads when a sign comes, read the same way: is
  // there a player, does it wait for data, how much video has it in
  // store, how large is the picture. "fits": the rule would take the
  // sign. "begun": the player has video in store.
  var held = function () {
    if (busy) return { fits: false, begun: false, word: 'being read' };
    busy = true;
    try {
      var p = document.getElementById('movie_player'), o = null, s = null, st = null;
      if (!p) return { fits: false, begun: false, word: 'no player' };
      try { o = p.getPlayerStateObject ? p.getPlayerStateObject() : null; } catch (e) {}
      try { s = p.getStatsForNerds ? p.getStatsForNerds() : null; } catch (e) {}
      try { st = p.getPlayerState ? p.getPlayerState() : null; } catch (e) {}
      var fits = !!(o && o.isBuffering && s && s.buffer_health_seconds === '0.00 s' && s.resolution === '0x0');
      var begun = !!(s && s.buffer_health_seconds && s.buffer_health_seconds !== '0.00 s');
      return { fits: fits, begun: begun, word: 'state ' + st + ', ' + (o ? (o.isBuffering ? 'waiting' : 'not waiting') : 'no word on waiting') + ', ' +
        (s ? 'in store ' + s.buffer_health_seconds + ', picture ' + s.resolution : 'no figures') + (fits ? ', FITS' : '') };
    } finally { busy = false; }
  };
  // The sign said once more: the rule asks the player only at the moment
  // a sign comes, and hears no sign that came before its code did. So a
  // sign that came while nobody else listened, or while the player did
  // not wait yet, is said again as soon as somebody else listens and the
  // player waits with nothing in store; not at all once the video has
  // begun, and not later than 20 s after the sign.
  var again = function () {
    setTimeout(function () {
      var h = held();
      if (h.begun || performance.now() - signAt > 20000) {
        pending = false;
        if (n.said.length < 8) n.said.push((h.begun ? 'no need, the video had begun@' : 'given up@') + now());
        return;
      }
      if (alone() || !h.fits) { again(); return; }
      mine = true;
      try { Map.prototype.has.call(new Map(), 'onSnackbarMessage'); } catch (e) {} finally { mine = false; }
      pending = false;
      if (n.said.length < 8) n.said.push('said@' + now() + ' [' + h.word + ']');
    }, 50);
  };
  var sign = function (what) {
    var h = held(), there = ruleSeen(), lone = alone();
    if (n.when.length < 16) n.when.push(what + '@' + now() + ' [' + h.word + '; the document ' + document.readyState + (there ? '' : '; THE RULE NOT IN THE PAGE YET') + (lone ? '; nobody else listens' : '') + ']');
    if (what === 's' && sayAgain && !pending && (lone || !h.fits)) { pending = true; signAt = performance.now(); again(); }
  };
  if (counting) {
    ownHas = new Proxy(Map.prototype.has, { apply: function (f, me, args) {
      n.hases++;
      try { if (args && args[0] === 'onSnackbarMessage' && !mine) { n.snack++; sign('s'); } } catch (e) {}
      return Reflect.apply(f, me, args);
    } });
    Map.prototype.has = ownHas;
    Array.prototype.push = new Proxy(Array.prototype.push, { apply: function (f, me, args) {
      n.pushes++;
      try {
        var o = args && args[0];
        if (o && typeof o === 'object' && o.constructor && o.constructor.name === 'Uint8Array' && o.buffer && o.buffer.byteLength === o.length && (o.length === 104 || o.length === 105)) { n.piece++; sign('p' + o.length); }
      } catch (e) {}
      return Reflect.apply(f, me, args);
    } });
  }
  ruleSeen();
  // The same reading every 20 ms for half a minute, written down when it
  // changes: when did the player come to wait, against when a sign came?
  var last = '', ticks = 0;
  var watch = setInterval(function () {
    if (++ticks > 1500) { clearInterval(watch); return; }
    ruleSeen();
    var h = held();
    if (n.waited < 0 && h.fits) n.waited = now();
    if (n.waited >= 0 && n.begun < 0 && h.begun) n.begun = now();
    if (counting && (ticks === 250 || ticks === 500)) n.calls.push('by ' + now() + ' s: has ' + n.hases + ', push ' + n.pushes);
    if (h.word !== last) { last = h.word; if (n.turns.length < 40) n.turns.push(now() + ': ' + h.word); }
  }, 20);
  // The requests for the video's data that were answered to their end:
  // when each began and ended (the address is not kept).
  try {
    new PerformanceObserver(function (list) {
      list.getEntries().forEach(function (e) {
        if (String(e.name).indexOf('/videoplayback') < 0 || n.data.length >= 12) return;
        n.data.push((Math.round(e.startTime) / 1000) + ' to ' + (Math.round(e.responseEnd) / 1000));
      });
    }).observe({ type: 'resource', buffered: true });
  } catch (e) {}
})()
'@
$SignsCounted = @'
(function () {
  var n = window.__skanproWaits;
  if (!n) return 'not counted in this document';
  var signs = 'asked whether anyone listens for a snackbar message: ' + n.snack + ' times; a piece of 104 or 105 bytes put on a list: ' + n.piece + ' times; counted';
  if (!n.counting) signs = 'not counted, nothing of this script stood between the page.s functions and their callers; the player was read';
  return signs + ' from ' + (n.since / 1000) + ' s of the document on (all times: s of the document). The player waited with nothing in store from ' + n.waited +
    ' and had video in store at ' + n.begun + ' (-1: never). The rule.s code came into the page after ' + n.ruleAfter + ' and by ' + n.ruleBy +
    '; the document was read to its end (DOMContentLoaded) at ' + n.ready + ' and loaded at ' + n.loaded + ' (-1: not yet); the rule.s code was in the page when it was read to its end: ' + n.inTime +
    '. Each sign, with what the player held at that moment (s the snackbar, p a piece with its length): ' +
    (n.when.join(' | ') || 'none came') + ' || what the player held, read every 20 ms, written down when it changed: ' + (n.turns.join(' | ') || 'nothing read') +
    ' || requests for the video.s data answered to their end, from when to when: ' + (n.data.join(', ') || 'none') +
    ' || the sign said once more by this script: ' + (n.said.join(' | ') || 'not done') +
    ' || how often the page called the two functions: ' + (n.calls.join('; ') || 'not counted yet');
})()
'@
# How long the player waited with nothing in store, as the counting in
# the page measured it every 20 ms: seconds; 0 if it never waited, -1 if
# it never had video in store, -2 if nothing was counted.
$PageStood = @'
(function () {
  var n = window.__skanproWaits;
  if (!n) return -2;
  if (n.waited < 0) return 0;
  if (n.begun < 0) return -1;
  return Math.round((n.begun - n.waited) * 100) / 100;
})()
'@
# What uBlock's rule against the wait holds at this moment, read from
# outside. The rule puts a function of its own between Map.prototype.has
# and its callers, and the engine tells, of any function, the variables it
# was made among: the rule's flag (a sign came while the player waited:
# true or false) and the ways it has left to ask YouTube anew are among
# them. Nothing in the page is run for this but the naming of
# Map.prototype.has, and nothing is changed. Numbers, yes-or-no values
# and the lengths of lists are given, each with its name in the rule's
# code (there the flag is r, the ways left are o, all the ways t).
# A build with D-061 stands there too, from the start of the page, and
# the rule comes to stand in front of it: so what stands behind the
# outermost function is read the same way, up to three deep. Of the
# browser's own variables "since" is the one to read: the time (ms of the
# clock) it last kept a sign that came while nobody else listened, 0 if
# that never happened in this page.
function MadeAmong($maker) {
    $inner = Tell "Runtime.getProperties" @{ objectId = "$maker"; ownProperties = $true }
    if ($inner -is [string]) { return $inner }
    $among = @($inner.internalProperties | Where-Object { "$($_.name)" -eq "[[Scopes]]" }) | Select-Object -First 1
    if (-not $among) { return "the engine does not tell what that function was made among" }
    $rings = Tell "Runtime.getProperties" @{ objectId = "$($among.value.objectId)"; ownProperties = $true }
    if ($rings -is [string]) { return $rings }
    $told = @()
    foreach ($ring in @($rings.result)) {
        if ("$($ring.value.description)" -notlike "Closure*") { continue }
        $held = Tell "Runtime.getProperties" @{ objectId = "$($ring.value.objectId)"; ownProperties = $true }
        if ($held -is [string]) { $told += $held; continue }
        $values = @()
        foreach ($one in @($held.result)) {
            $sort = "$($one.value.type)"
            if ($sort -eq "boolean" -or $sort -eq "number") { $values += "$($one.name)=$($one.value.value)" }
            elseif ("$($one.value.subtype)" -eq "array") { $values += "$($one.name)=$($one.value.description)" }
        }
        $told += ($values -join " ")
    }
    if (-not $told.Count) { return "that function was made among no variables of a script" }
    return ($told -join " / ")
}
function RuleHolds {
    $top = Tell "Runtime.evaluate" @{ expression = "Map.prototype.has"; returnByValue = $false }
    if ($top -is [string]) { return $top }
    $named = "$($top.result.objectId)"
    if (-not $named) { return "Map.prototype.has could not be named" }
    $layers = @()
    foreach ($rank in 1..3) {
        $outer = Tell "Runtime.getProperties" @{ objectId = $named; ownProperties = $true }
        if ($outer -is [string]) { $layers += $outer; break }
        $handler = @($outer.internalProperties | Where-Object { "$($_.name)" -eq "[[Handler]]" }) | Select-Object -First 1
        if (-not $handler) { break }
        $parts = Tell "Runtime.getProperties" @{ objectId = "$($handler.value.objectId)"; ownProperties = $true }
        if ($parts -is [string]) { $layers += $parts; break }
        $apply = @($parts.result | Where-Object { "$($_.name)" -eq "apply" }) | Select-Object -First 1
        if (-not $apply) { $layers += "the function in between has no part named apply"; break }
        $layers += (MadeAmong "$($apply.value.objectId)")
        $behind = @($outer.internalProperties | Where-Object { "$($_.name)" -eq "[[Target]]" }) | Select-Object -First 1
        if (-not $behind) { break }
        $named = "$($behind.value.objectId)"
        if (-not $named) { break }
    }
    if (-not $layers.Count) { return "nothing stands between Map.prototype.has and its callers" }
    return ($layers -join " || behind it: ")
}
$script:deep = $false       # ask the player what it holds, at every answer of a start that is followed?
$script:signs = $false      # ... and count the two signs uBlock's rule goes by?
$script:sayAgain = $false   # ... and say a sign once more when the player has come to wait?
$script:counting = $true    # ... or count no signs at all and only read the player (the part "held")?
$script:stand = -1          # how long the video stood at its start in the last start that was followed (s), as this script saw it
$script:stood = "-2"        # ... and as the counting in the page measured it

# One start of the program on the video, followed over the line that stays
# open. This script presses nothing: what answers YouTube's question is
# the browser, as its settings in $folder say. `$longest`: the seconds to
# watch at most (longer only after an answer that came late). `$withTouch`:
# tell the video's page, as soon as the tab shows it, that its user
# touched it. How it went is left in $script:word; the program runs on.
function Followed($name, $folder, $what, $longest = 40, $withTouch = $false) {
    $script:word = "no line to the page"
    $script:touching = [bool]$withTouch
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --mute-audio"
    Launch $name $folder @("--window-size", "1100x720", $Video)
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    $wired = Wire $Watch 40
    Say ""
    Say "${what}:"
    if ($wired) {
        Say "RESULT ${name}: no line to the page ($wired)"
        return
    }
    $rows = @(); $trouble = @(); $good = 0
    $within = @()
    $script:stand = -1
    $script:stood = "-2"
    if ($script:signs) {
        # (From the next document on the counting is there before the
        # page's own scripts: so the page is loaded once more.)
        $saying = "false"
        if ($script:sayAgain) { $saying = "true" }
        $signing = "true"
        if (-not $script:counting) { $signing = "false" }
        [void](Tell "Page.addScriptToEvaluateOnNewDocument" @{ source = $SignCounter.Replace("SAY_AGAIN", $saying).Replace("COUNT_SIGNS", $signing) })
        [void](Tell "Page.reload" @{})
    }
    while ($true) {
        $now = $script:clock.Elapsed.TotalSeconds
        $press = Noted "page*click:*inside the question*"
        $back = $null
        if ($press) { $back = $script:notes | Where-Object { $_.at -gt $press.at -and ($_.what -like "page*document: *youtube.com/watch*" -or $_.what -like "page*question: not in the page*" -or $_.what -like "page*question: in the page, not on the screen*") } | Select-Object -First 1 }
        # Long enough to see what follows an answer that came late.
        $limit = $longest
        if ($press -and -not $back) { $limit = [math]::Max($longest, (($press.at - $script:born) / 1000) + 30) }
        # (A video that was started and waits for its data is given time:
        # YouTube makes some videos wait at their start, docs\RESEARCH.md 4.)
        $last = $rows | Select-Object -Last 1
        $waits = [bool]($last -and -not $last.paused -and $last.time -le 0)
        if ($waits) { $limit = [math]::Max($limit, 45) }
        if ($now -gt [math]::Min($limit, 90)) { break }
        # A video that stands halted twelve seconds after the page came
        # back will not start by itself any more.
        if ($back -and -not $waits -and ((NowMs) - $back.at) -gt 12000) { break }
        # (The way out for the page's notes is gone with every new document.)
        [void](Send "Runtime.addBinding" @{ name = "skanproTrialNote" })
        $said = "$(Asks $VideoState)"
        if ($said.StartsWith("{")) {
            $row = $said | ConvertFrom-Json
            $row | Add-Member -NotePropertyName at -NotePropertyValue ([math]::Round($now, 1))
            $rows += $row
            if ($row.time -gt 0 -and -not $row.paused -and -not $row.ask -and -not $row.ad) { $good++ } else { $good = 0 }
        } else {
            $trouble += $said
            $good = 0
        }
        if ($script:deep) {
            $look = $null
            $more = "$(Asks $Inside)"
            if ($more.StartsWith("{")) {
                $look = $more | ConvertFrom-Json
                $look | Add-Member -NotePropertyName at -NotePropertyValue ([math]::Round($now, 1))
                $look | Add-Member -NotePropertyName rule -NotePropertyValue "$(RuleHolds)"
                $within += $look
            }
        }
        if ($script:broken) { break }
        # Five answers in a row with the video running and no question: it
        # plays. (Where nothing was pressed yet, the question may still
        # come: it has come as late as thirteen seconds after the start.)
        if ($good -ge 5 -and ($press -or $now -gt 20)) { break }
        Listen 800
    }
    Listen 300
    Picture "$name-at-the-end"
    $since = { param($n) if ($n) { "{0:0.00} s after the start" -f (($n.at - $script:born) / 1000) } else { "never" } }
    $came = Noted "page*arrival: the question came*"
    $stood = Noted "page*question: on the screen*"
    $clicks = @($script:notes | Where-Object { $_.what -like "page*click:*inside the question*" })
    $byHand = @($clicks | Where-Object { $_.what -like "*by a person*" }).Count
    $again = $null
    # (Back: a new document of the video's page, or the question gone from the one that is there.)
    if ($clicks.Count) { $again = $script:notes | Where-Object { $_.at -gt $clicks[0].at -and ($_.what -like "page*document: *youtube.com/watch*" -or $_.what -like "page*question: not in the page*" -or $_.what -like "page*question: in the page, not on the screen*") } | Select-Object -First 1 }
    $anew = $null
    if ($clicks.Count) { $anew = $script:notes | Where-Object { $_.at -gt $clicks[0].at -and $_.what -like "page*document: *youtube.com/watch*" } | Select-Object -First 1 }
    $end = $rows | Select-Object -Last 1
    # (Halted: nothing started it. Started and not begun: it waits for data.)
    $did = "the video stood still"
    if ($end -and $end.time -gt 0 -and -not $end.paused) { $did = "the video played" } elseif ($end -and -not $end.paused) { $did = "the video was started and had not begun" }
    if (-not $rows.Count) { $script:word = "the page never answered this script" } elseif ($clicks.Count -and -not $again) { $script:word = "HUNG: answered, and the page did not come back" } elseif ($end.ask) { $script:word = "the question was left standing" } elseif ($clicks.Count) { $script:word = "answered, came back, $did" } else { $script:word = "nothing was asked, $did" }
    Say "RESULT ${name}: $($script:word)"
    $when = @($clicks | ForEach-Object { "{0:0.000}" -f (($_.at - $script:born) / 1000) }) -join ", "
    Say "... YouTube's question came into the page $(& $since $came) and was on the screen $(& $since $stood); pressed inside it: $($clicks.Count) times ($byHand of them by a person)$(if ($when) { ' at ' + $when + ' s' }); the question was gone or the page loaded again $(& $since $again); a new document of the video's page began $(& $since $anew)"
    $docs = @($script:notes | Where-Object { $_.what -like "page*document:*" } | ForEach-Object { "{0:0.00} s {1}" -f (($_.at - $script:born) / 1000), ($_.what -replace '^page\s+document: ', '') })
    $elsewhere = @($script:notes | Where-Object { $_.what -like "page*click:*outside the question*" }).Count
    Say "... the documents the tab went through: $($docs -join ' | '); pressed elsewhere in a page: $elsewhere times"
    if ($rows.Count) {
        $moving = @($rows | Where-Object { $_.time -gt 0 -and -not $_.ad }) | Select-Object -First 1
        $began = "not within the time watched"
        if ($moving) { $began = "about {0:0.0} s after the start" -f ($moving.at - $moving.time) }
        $state = "playing"
        if ($end.paused) { $state = "halted" }
        Say "... the video itself began to play $began; at the end ($($end.at) s after the start) it was $state at $($end.time) s; $(Asks $Touched)"
        $series = @($rows | ForEach-Object { "{0:0.0}:{1}{2}{3}{4}{5}" -f $_.at, $_.time, $(if ($_.ad) { "A" } else { "" }), $(if ($_.waiting) { "w" } else { "" }), $(if ($_.paused) { "p" } else { "" }), $(if ($_.ask) { "c" } else { "" }) }) -join " "
        Say "... answer by answer (seconds since the start:seconds into the video; A an advertisement, w waiting for data, p halted, c the question about cookies stands): $series"
        # How long the video stood at its start in the last document: from
        # the first answer that has it started and at 0 to the first that
        # has it moving.
        $zero = -1; $moved = -1
        foreach ($r in $rows) {
            if ($r.time -lt 0) { $zero = -1; $moved = -1; continue }
            if ($zero -lt 0 -and -not $r.paused -and $r.time -le 0) { $zero = $r.at }
            if ($moved -lt 0 -and $r.time -gt 0 -and -not $r.ad) { $moved = $r.at; if ($zero -lt 0) { $zero = $r.at } }
        }
        if ($zero -ge 0 -and $moved -ge 0) { $script:stand = [math]::Round($moved - $zero, 1) }
    }
    if ($script:deep) {
        $lines = @(); $before = ""
        foreach ($w in $within) {
            # (The player's word about itself has the time in it: not a change.)
            $key = "$($w.buffering)|$($w.health -eq '0.00 s')|$($w.size)|$($w.mark)|$($w.again)|$($w.status)|$($w.snack)|$($w.piece)|$($w.debug -replace ' t:.*$', '')|$($w.rule)"
            if ($key -ne $before) {
                $before = $key
                $lines += ("{0:0.0}: waiting for data {1}, in store '{2}', picture '{3}', loaded {4} of {5} s, mark '{6}', from a second asking {7}, the answer '{8}', signs {9}+{10}, '{11}'; the rule holds: {12}" -f $w.at, $w.buffering, $w.health, $w.size, $w.loaded, $w.duration, $w.mark, $w.again, $w.status, $w.snack, $w.piece, $w.debug, $w.rule)
            }
        }
        Say "... the video stood at its start for $($script:stand) s, as this script saw it with a question about once a second (-1: it never began, or never stood)"
        Say "... what the player held, answer by answer, written down when something changed ($($within.Count) answers):"
        foreach ($one in ($lines | Select-Object -First 18)) { Say "        $one" }
        if ($lines.Count -gt 18) { Say "        ... and $($lines.Count - 18) more changes" }
        Say "... uBlock's rule against the wait in this page: $(Asks $Patched)"
        if ($script:signs) {
            $script:stood = "$(Asks $PageStood)"
            Say "... the player waited with nothing in store for $($script:stood) s, as the counting in the page measured it (0: it did not wait; -1: it never had video in store)"
            Say "... the two signs that rule goes by, counted by this script: $(Asks $SignsCounted)"
        }
        Say "... the browser's own notes in this start: a video still held back five seconds after YouTube's order: $(@(Lines 'shield-wait').Count); an advertisement that started: $(@(Lines 'shield-slip').Count)"
        $asked = @(Gathered | Where-Object { $_.what -match '^asked\s+(GET|POST) https://.*?(youtubei/v1/player|youtubei/v1/get_watch|/videoplayback)' } | ForEach-Object {
            $which = "the video's data"
            if ($_.what -match 'youtubei/v1/player') { $which = "THE PLAYER'S ANSWER" } elseif ($_.what -match 'get_watch') { $which = "THE WATCH PAGE'S DATA" }
            "{0:0.00} {1} ({2})" -f (($_.at - $script:born) / 1000), $which, (($_.what -split '\]: ', 2)[-1])
        })
        Say "... what the player asked for, seconds since the start ($($asked.Count) askings, the first 24): $(($asked | Select-Object -First 24) -join ' | ')"
    }
    if ($trouble.Count) { Say "... the page could not be asked $($trouble.Count) times; the first time: $($trouble[0])" }
    Say "... the answer YouTube holds about cookies: $(Cookie); advertisements YouTube planned for this video, as the player holds them: $(Asks $Planned)"
    Say "... title '$(Title)'; kept out of the page (tab, count): '$(Last 'blocked')'; the sites the engine took as free to start sound: $(@(Lines 'sound-from') -join '; '); the engine's word on sound (tab, heard): '$(Last 'audible')'"
    $all = @(Gathered)
    [System.IO.File]::WriteAllLines((Join-Path $Out "$name.story.txt"), [string[]]@($all | ForEach-Object { "{0,9:0.000}  {1}" -f (($_.at - $script:born) / 1000), $_.what }))
    Say "... $($script:notes.Count) notes from the page and the engine, $($script:heard.Count) things asked of the network; could not be read: $($script:deaf)$(if ($script:broken) { '; the line to the page broke: ' + $script:broken }); all of it in $name.story.txt"
    if ($clicks.Count) {
        $from = $clicks[0].at - 1500
        if ($came -and ($came.at - 300) -lt $from) { $from = $came.at - 300 }
        $to = $clicks[0].at + 30000
        $most = 250
        if ($again) { $to = $again.at + 2500; $most = 80 }
        Say "... around the answer (seconds since the start; page: a note of the page, asked: asked of the network, browser: the browser's own trace):"
        Story $all $from $to $most
    }
    if ($script:word -like "HUNG*") {
        Say "... the question as it stands at the end: $(Asks $Outline)"
        $open = @($script:heard | Where-Object { -not $_.ended })
        Say "... asked of the network and not finished by the end: $($open.Count)"
        foreach ($c in ($open | Select-Object -First 40)) { Say ("        {0,8:0.000}  {1} {2} [{3}] {4}" -f (($c.at - $script:born) / 1000), $c.verb, $c.place, $c.kind, $c.how) }
        Say "... what the engine has open: $((Targets) -join '; ')"
    }
}
# Wait until the engine's processes of a profile have left: only then is
# that profile's file of preferences as they leave it, and only then does
# what is written into it stay. -> how that went, in words.
function Departed($folder) {
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $still = @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" -ErrorAction Ignore | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($folder) })
        if (-not $still.Count) { return ("the engine's processes of that profile had all left (waited {0:0.0} s more for that)" -f $timer.Elapsed.TotalSeconds) }
        if ($timer.Elapsed.TotalSeconds -gt 20) { return "$($still.Count) processes of the engine were still at that profile after 20 s more" }
        Start-Sleep -Milliseconds 250
    }
}
# What a profile of this script's own holds about YouTube among its
# settings for single sites, kind by kind (read once the program has left).
function Held($folder) {
    $file = Join-Path $folder "webview\EBWebView\Default\Preferences"
    if (-not (Test-Path $file)) { return "no file of preferences ($file)" }
    $mark = $Error.Count
    try {
        $kinds = $script:reader.DeserializeObject([System.IO.File]::ReadAllText($file))
        foreach ($step in @("profile", "content_settings", "exceptions")) {
            if (($kinds -is [System.Collections.IDictionary]) -and $kinds.ContainsKey($step)) { $kinds = $kinds[$step] } else { $kinds = $null }
        }
        if (-not ($kinds -is [System.Collections.IDictionary])) { return "no settings for single sites in its preferences" }
        $found = @()
        foreach ($kind in @($kinds.Keys)) {
            $sites = $kinds[$kind]
            if (-not ($sites -is [System.Collections.IDictionary])) { continue }
            foreach ($site in @($sites.Keys)) {
                if ("$site" -like "*youtube.com*") {
                    $said = $script:reader.Serialize($sites[$site])
                    if ($said.Length -gt 320) { $said = $said.Substring(0, 320) + "..." }
                    $found += "[$kind] $site = $said"
                }
            }
        }
        if (-not $found.Count) { return "nothing about YouTube (kinds of setting there: $(@($kinds.Keys) -join ', '))" }
        return ($found -join " || ")
    } catch {
        $why = "its preferences could not be read: $($_.Exception.Message)"
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        return $why
    }
}
# Chromium lets a site start sound by itself where sound was often played
# before (media engagement, counted site by site in the profile's file of
# preferences: visits, and visits on which sound was played for seven
# seconds and more). Write into a profile of this script's own, while the
# program is not running, what YouTube's count is to be. Whether that
# count is "high" is worked out as Chromium does it: sound on three of
# ten visits, the visits counted as twenty at least. -> what was done.
function Seeded($folder, $visits = 40, $played = 40) {
    $file = Join-Path $folder "webview\EBWebView\Default\Preferences"
    if (-not (Test-Path $file)) { return "no file of preferences ($file)" }
    $text = [System.IO.File]::ReadAllText($file)
    $rule = [regex]'("https://www\.youtube\.com:443,\*":\{[^{}]*"setting":)\{[^{}]*"mediaPlaybacks"[^{}]*\}'
    if (-not $rule.IsMatch($text)) { return "nothing about YouTube under media engagement in its preferences: nothing changed" }
    # (Time as Chromium writes it: millionths of a second since 1601.)
    $last = "0.0"
    if ($played -gt 0) { $last = "$([long](([DateTime]::UtcNow - [DateTime]::new(1601, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)).TotalMilliseconds) * 1000).0" }
    $high = "false"
    if (($played / [math]::Max($visits, 20)) -ge 0.3) { $high = "true" }
    $new = '{"hasHighScore":' + $high + ',"lastMediaPlaybackTime":' + $last + ',"mediaPlaybacks":' + "$played" + ',"visits":' + "$visits" + '}'
    $text = $rule.Replace($text, ('${1}' + $new), 1)
    [System.IO.File]::WriteAllText($file, $text)
    return "written into its preferences: YouTube visited $visits times, sound played there $played times"
}
# Where the value of a member sits in a JSON text: `$at` is the place of
# the opening brace of an object, `$key` the member's name. -> the place
# where its value begins, or -1. (The text is walked letter by letter:
# what is inside a string is never taken for a brace or a name, and what
# sits deeper than the object's own members is passed over.)
function Member($text, $at, $key) {
    $size = $text.Length
    if ($at -lt 0 -or $at -ge $size -or [string]$text[$at] -ne "{") { return -1 }
    $i = $at + 1; $depth = 0
    while ($i -lt $size) {
        $c = [string]$text[$i]
        if ($c -eq '"') {
            $j = $i + 1
            while ($j -lt $size -and [string]$text[$j] -ne '"') {
                if ([string]$text[$j] -eq '\') { $j++ }
                $j++
            }
            if ($depth -eq 0 -and ($text.Substring($i + 1, [math]::Max(0, $j - $i - 1)) -ceq $key)) {
                # (A name, and not a value that happens to read the same: a colon follows.)
                $k = $j + 1
                while ($k -lt $size -and [char]::IsWhiteSpace($text[$k])) { $k++ }
                if ($k -lt $size -and [string]$text[$k] -eq ":") {
                    $k++
                    while ($k -lt $size -and [char]::IsWhiteSpace($text[$k])) { $k++ }
                    return $k
                }
            }
            $i = $j + 1
            continue
        }
        if ($c -eq "{" -or $c -eq "[") { $depth++ }
        elseif ($c -eq "}" -or $c -eq "]") {
            if ($depth -eq 0) { return -1 }
            $depth--
        }
        $i++
    }
    return -1
}
# Chromium has a setting for sound, site by site. Where a person has
# allowed a site there by name, Chromium also lets that site start sound
# by itself. Write into a profile of this script's own, while the program
# is not running, that YouTube is allowed. -> what was done.
function SoundLet($folder) {
    $file = Join-Path $folder "webview\EBWebView\Default\Preferences"
    if (-not (Test-Path $file)) { return "no file of preferences ($file)" }
    $text = [System.IO.File]::ReadAllText($file)
    $at = 0
    foreach ($step in @("profile", "content_settings", "exceptions")) { $at = Member $text $at $step }
    if ($at -lt 0 -or [string]$text[$at] -ne "{") { return "no settings for single sites in its preferences: nothing changed" }
    $stamp = [long](([DateTime]::UtcNow - [DateTime]::new(1601, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)).TotalMilliseconds) * 1000
    $entry = '"https://www.youtube.com:443,*":{"last_modified":"' + "$stamp" + '","setting":1}'
    $kind = Member $text $at "sound"
    $where = "a kind of setting that was not there yet"
    if ($kind -ge 0 -and [string]$text[$kind] -eq "{") {
        if ((Member $text $kind "https://www.youtube.com:443,*") -ge 0) { return "YouTube has a setting for sound in its preferences already: nothing changed" }
        $where = "among the settings for sound that were there"
        $cut = $kind + 1
    } else {
        $entry = '"sound":{' + $entry + '}'
        $cut = $at + 1
    }
    $rest = $text.Substring($cut)
    $comma = ","
    if ($rest.TrimStart().StartsWith("}")) { $comma = "" }
    $text = $text.Substring(0, $cut) + $entry + $comma + $rest
    # (Only what still reads as JSON is written.)
    $mark = $Error.Count
    try {
        [void]$script:reader.DeserializeObject($text)
    } catch {
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        return "what would have been written no longer read as JSON: nothing changed"
    }
    [System.IO.File]::WriteAllText($file, $text)
    return "written into its preferences ($where): YouTube's sound is allowed, by name"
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

# ----- a check of this script's own tools -----
# The starts that are followed take minutes and each is a visit to
# YouTube. Before them: do the tools work on this computer? Without the
# network: the program on its own new tab page, in a profile of this
# script's own. The outcome is left in $script:checked.
$script:checked = $false
function Checked {
    $probe = $script:reader.DeserializeObject('{"a":{"b":[{"name":"x","value":"yz"}],"t":1.5,"id":7}}')
    $one = ("$($probe.a.b[0].value)" -eq "yz") -and ([double]$probe.a.t -eq 1.5) -and ([int]$probe.a.id -eq 7)
    Say "check: what the engine says can be read: $one"
    $cut = Scrubbed "https://rr1---sn-x.googlevideo.com/videoplayback?ip=203.0.113.9&id=1 /ip/203.0.113.9/x https://rr2---sn-abc7de.c.youtube.com/generate_204"
    $two = $cut -eq "https://(a video server).googlevideo.com/videoplayback?ip&id /ip/(left out)/x https://(a video server).c.youtube.com/generate_204"
    Say "check: addresses are cut before they are written down: $two ('$cut')"
    $sample = '{"profile":{"content_settings":{"exceptions":{"media_engagement":{"https://www.youtube.com:443,*":{"expiration":"1","last_modified":"2","lifetime":"3","setting":{"hasHighScore":false,"lastMediaPlaybackTime":0.0,"mediaPlaybacks":0,"visits":2}}}}}}}'
    $file = Join-Path $kept "check-preferences\webview\EBWebView\Default\Preferences"
    New-Item -ItemType Directory -Force (Split-Path -Parent $file) | Out-Null
    [System.IO.File]::WriteAllText($file, $sample)
    $did = Seeded (Join-Path $kept "check-preferences")
    $after = Held (Join-Path $kept "check-preferences")
    $three = $after -like '*media_engagement*"hasHighScore":true*"visits":40*'
    Say "check: a profile's file of preferences can be read and written: $three ($did; then: $after)"
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --mute-audio"
    Launch "00-check" (Join-Path $kept "check") @("--no-updates", "--window-size", "900x600")
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    $script:touching = $false
    $wired = Wire "skanpro://localhost/*" 40
    $sum = ""; $doc = $null; $cookie = ""
    if (-not $wired) {
        $sum = Asks "String(6 * 7)"
        [void](Send "Runtime.addBinding" @{ name = "skanproTrialNote" })
        Listen 1500
        $doc = Noted "page*document:*"
        $cookie = Cookie
    }
    $four = (-not $wired) -and ($sum -eq "42") -and [bool]$doc
    Say "check: a line to a page of the program stays open, the page answers and its notes arrive: $four (the line: '$wired'; six times seven: '$sum'; notes: $($script:notes.Count); the first: '$(if ($script:notes.Count) { $script:notes[0].what })'; heard of the network: $($script:heard.Count); could not be read: $($script:deaf); cookies asked for: '$cookie')"
    $all = @(Gathered)
    Say "check: the story of that start has $($all.Count) lines; its first three:"
    Story $all 0 ([double]::MaxValue) 3
    Close
    $script:checked = $one -and $two -and $three -and $four
}
if ((Part "answer") -or (Part "causes") -or (Part "again") -or (Part "ways") -or (Part "named") -or (Part "waits") -or (Part "held")) {
    Say ""
    Say "--- a check of this script's own tools, before the starts that are followed ---"
    Checked
    if (-not $script:checked) {
        Say "the tools of this script do not work on this computer as they should: the parts answer, causes, again, ways, named, waits and held are left out"
        $wanted = @($wanted | Where-Object { @("answer", "causes", "again", "ways", "named", "waits", "held") -notcontains $_ })
    }
}

# How often each ending came up, the most frequent first.
function Counted($words) {
    (@($words | Group-Object | Sort-Object Count -Descending | ForEach-Object { "$($_.Count) times '$($_.Name)'" })) -join "; "
}

if (Part "answer") {
    # ===== YouTube's question, left to the browser as it ships =====
    # A new profile each time and nothing changed about it: the browser
    # answers the question by itself. How often does the page come back
    # and the video play, and what happens around the answer?
    Say ""
    Say "--- YouTube's question about cookies, left to the browser as it ships: $Video ---"
    $words = @()
    foreach ($n in 1..$Times) {
        Followed ("20-answer-{0:00}" -f $n) (Join-Path $kept "answer-$n") "as it ships, a new profile on this disk (${here}:), start $n of $Times"
        $words += $script:word
        Close
    }
    Say ""
    Say "as it ships, on this disk, $Times starts: $(Counted $words)"
    if ($system -ne $here) {
        # The same with the profiles on the system's disk, where a new
        # profile is quick to make. (Outside this trial's folder, as in
        # the part "first"; taken away at once.)
        $apart = Join-Path $env:TEMP ("skanpro-trial-" + [guid]::NewGuid().ToString("N").Substring(0, 8))
        $words = @()
        foreach ($n in 1..$Times) {
            $folder = Join-Path $apart "answer-$n"
            New-Item -ItemType Directory -Force $folder | Out-Null
            Followed ("21-answer-system-disk-{0:00}" -f $n) $folder "as it ships, a new profile on the system's disk (${system}:), start $n of $Times"
            $words += $script:word
            Close
        }
        Say ""
        Say "as it ships, on the system's disk, $Times starts: $(Counted $words)"
        Say "... those profiles were taken away again: $(Removed $apart)"
    }
}

if (Part "causes") {
    # ===== what a page that does not come back depends on =====
    # One thing about Shield changed at a time, in settings of profiles
    # of this script's own.
    Say ""
    Say "--- YouTube's question, one thing about Shield changed at a time: $Video ---"
    # 1: nothing of Shield but the rules that press the button. No list
    # keeps anything out of the page, and the guard for YouTube is off.
    $words = @()
    foreach ($n in 1..3) {
        $folder = Join-Path $kept "causes-press-only-$n"
        New-Item -ItemType Directory -Force $folder | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $folder "settings.json"), '{"shield":{"youtube_guard":false,"lists":{"ads":false,"privacy":false,"malware":false,"vietnamese":false,"annoyances":false}}}')
        Followed ("22-press-only-{0:00}" -f $n) $folder "nothing of Shield but the pressing of the button, start $n of 3"
        $words += $script:word
        Close
    }
    Say ""
    Say "nothing of Shield but the pressing, 3 starts: $(Counted $words)"
    # 2: Shield as it ships, but one rule of uBlock's list presses in
    # place of two: the other is taken back by a rule among the person's
    # own filters.
    $list = Join-Path (Split-Path -Parent $Program) "shield\lists\ublock-cookies.txt"
    $both = @(Get-Content $list -Encoding UTF8 -ErrorAction Ignore | Where-Object { $_.StartsWith("www.youtube.com##+js(trusted-click-element") })
    Say ""
    Say "the rules of uBlock's list that press a button on www.youtube.com: $($both.Count)"
    foreach ($rule in $both) { Say "    $rule" }
    if ($both.Count -ge 2) {
        $back = $both[-1].Replace("##+js(", "#@#+js(")
        Say "the last of them is taken back in the next starts, by this rule among the person's own filters:"
        Say "    $back"
        $words = @()
        foreach ($n in 1..3) {
            $folder = Join-Path $kept "causes-one-rule-$n"
            New-Item -ItemType Directory -Force (Join-Path $folder "shield") | Out-Null
            [System.IO.File]::WriteAllLines((Join-Path $folder "shield\user.txt"), [string[]]@($back))
            Followed ("23-one-rule-{0:00}" -f $n) $folder "Shield as it ships, one rule pressing in place of two, start $n of 3"
            $words += $script:word
            Close
        }
        Say ""
        Say "one rule pressing, 3 starts: $(Counted $words)"
    }
}

if (Part "again") {
    # ===== started again on a profile that has its answer =====
    # Nobody clicks and nothing is asked: does the video start by itself?
    # As it ships; with the page told that its user touched it; and with
    # YouTube written into the profile as a site where sound is often played.
    Say ""
    Say "--- started again on a profile that has its answer: does the video start by itself? $Video ---"
    $folder = Join-Path $kept "again"
    Followed "30-again-first" $folder "a new profile, the question left to the browser, to have an answer in it"
    EngineKnows $folder
    Close
    Say "... $(Departed $folder); what that profile holds about YouTube, kind of setting by kind: $(Held $folder)"
    $words = @()
    foreach ($n in 1..3) {
        Followed "31-again-as-it-ships-$n" $folder "the same profile started again as it ships, nobody clicks ($n of 3)" 22
        $words += $script:word
        Asked
        Close
    }
    Say ""
    Say "started again as it ships, 3 starts: $(Counted $words)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "32-again-touched-$n" $folder "the same profile started again, the page told at once that its user touched it ($n of 2)" 22 $true
        $words += $script:word
        Close
    }
    Say ""
    Say "started again with the page told that its user touched it, 2 starts: $(Counted $words)"
    Say "... $(Departed $folder); what that profile holds about YouTube by now: $(Held $folder)"
    Say "... for the next starts, $(Seeded $folder)"
    Say "... what it holds after that: $(Held $folder)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "33-again-often-played-$n" $folder "the same profile started again, YouTube written into it as a site where sound is often played ($n of 2)" 22
        $words += $script:word
        Asked
        Close
    }
    Say ""
    Say "started again with YouTube written into the profile as a site where sound is often played, 2 starts: $(Counted $words)"
    Say "... $(Departed $folder); what that profile holds about YouTube in the end: $(Held $folder)"
}

if (Part "ways") {
    # ===== where the engine's list no longer counts: which way lets the video start? =====
    # Chromium goes by its list of sites that may start sound only until a
    # site was visited twenty times; from then on the count of this
    # profile decides (media engagement). The profile is put there at once.
    Say ""
    Say "--- where the engine's list of sites no longer counts for YouTube: which way lets the video start by itself? $Video ---"
    $folder = Join-Path $kept "ways"
    Followed "40-ways-first" $folder "a new profile, the question left to the browser, to have an answer in it"
    Close
    Say "... $(Departed $folder); what that profile holds about YouTube, kind of setting by kind: $(Held $folder)"
    Say "... for the next starts, $(Seeded $folder 25 0)"
    Say "... what it holds after that: $(Held $folder)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "41-ways-as-it-ships-$n" $folder "YouTube visited 25 times and no sound counted: started as it ships, nobody clicks ($n of 2)" 22
        $words += $script:word
        Asked
        Close
    }
    Say ""
    Say "the list not counting, as it ships, 2 starts: $(Counted $words)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "42-ways-touched-$n" $folder "the same, the page told at once that its user touched it ($n of 2)" 22 $true
        $words += $script:word
        Close
    }
    Say ""
    Say "the list not counting, the page told that its user touched it, 2 starts: $(Counted $words)"
    Say "... $(Departed $folder); what that profile holds about YouTube by now: $(Held $folder)"
    # (The preferences as they are now are put back after the two starts
    # with sound allowed: one thing at a time.)
    $prefs = Join-Path $folder "webview\EBWebView\Default\Preferences"
    $aside = Join-Path $folder "preferences-before-sound.json"
    Copy-Item $prefs $aside -Force -ErrorAction Ignore
    Say "... for the next starts, $(SoundLet $folder)"
    Say "... what it holds after that: $(Held $folder)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "43-ways-sound-allowed-$n" $folder "the same, YouTube's sound allowed by name in the profile ($n of 2)" 22
        $words += $script:word
        Asked
        Close
    }
    Say ""
    Say "the list not counting, YouTube's sound allowed by name in the profile, 2 starts: $(Counted $words)"
    Say "... $(Departed $folder); what that profile holds about YouTube after those: $(Held $folder)"
    $put = "the preferences from before could not be put back"
    if (Test-Path $aside) { Copy-Item $aside $prefs -Force -ErrorAction Ignore; $put = "the preferences from before were put back" }
    Say "... $put; for the next starts, $(Seeded $folder 40 40)"
    Say "... what it holds after that: $(Held $folder)"
    $words = @()
    foreach ($n in 1..2) {
        Followed "44-ways-often-played-$n" $folder "YouTube written into the profile as a site where sound is often played ($n of 2)" 22
        $words += $script:word
        Asked
        Close
    }
    Say ""
    Say "the list not counting, YouTube written into the profile as a site where sound is often played, 2 starts: $(Counted $words)"
    Say "... $(Departed $folder); what that profile holds about YouTube in the end: $(Held $folder)"
}

# Half a second of a quiet tone, made in the page, and started with no
# click behind it. -> what came of that, in words.
$Tone = @'
(function () {
  var rate = 8000, n = rate / 2, bytes = new Uint8Array(44 + n), view = new DataView(bytes.buffer);
  function text(at, s) { for (var i = 0; i < s.length; i++) bytes[at + i] = s.charCodeAt(i); }
  text(0, 'RIFF'); view.setUint32(4, 36 + n, true); text(8, 'WAVEfmt ');
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, rate, true); view.setUint32(28, rate, true); view.setUint16(32, 1, true); view.setUint16(34, 8, true);
  text(36, 'data'); view.setUint32(40, n, true);
  for (var i = 0; i < n; i++) bytes[44 + i] = 128 + Math.round(6 * Math.sin(i * 2 * Math.PI * 440 / rate));
  var sound = new Audio(URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' })));
  var played = sound.play().then(function () { return 'it plays'; }, function (e) { return e.name === 'NotAllowedError' ? 'refused (NotAllowedError)' : 'allowed, but ' + e.name; });
  var late = new Promise(function (done) { setTimeout(function () { done('allowed, and still waiting after 4 s'); }, 4000); });
  return Promise.race([played, late]);
})()
'@
# The same tone, started by every new document of the tab: once before
# the page's own scripts run, and again and again in its first seconds.
# What came of each waits in the page to be read.
$TonesAtStart = @'
(function () {
  if (window !== window.top) return;
  var said = [];
  window.__skanproTones = function () {
    return said.length ? said.map(function (x) { return x.at + ' ms: ' + x.what; }).join('; ') : 'no tone has been asked for';
  };
  function tone() {
    var rate = 8000, n = rate / 2, bytes = new Uint8Array(44 + n), view = new DataView(bytes.buffer);
    function text(at, s) { for (var i = 0; i < s.length; i++) bytes[at + i] = s.charCodeAt(i); }
    text(0, 'RIFF'); view.setUint32(4, 36 + n, true); text(8, 'WAVEfmt ');
    view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
    view.setUint32(24, rate, true); view.setUint32(28, rate, true); view.setUint16(32, 1, true); view.setUint16(34, 8, true);
    text(36, 'data'); view.setUint32(40, n, true);
    for (var i = 0; i < n; i++) bytes[44 + i] = 128 + Math.round(6 * Math.sin(i * 2 * Math.PI * 440 / rate));
    return URL.createObjectURL(new Blob([bytes], { type: 'audio/wav' }));
  }
  var began = performance.now();
  function ask() {
    var row = { at: Math.round(performance.now() - began), what: 'no answer yet' };
    said.push(row);
    new Audio(tone()).play().then(function () { row.what = 'plays'; }, function (e) { row.what = e.name === 'NotAllowedError' ? 'refused' : 'allowed, but ' + e.name; });
  }
  ask();
  [5, 20, 50, 100, 200, 400, 800, 1600].forEach(function (wait) { setTimeout(ask, wait); });
})()
'@

if (Part "named") {
    # ===== a site named to the engine as free to start sound =====
    # The browser names sites to the engine with the engine's own switch
    # for one site (DECISIONS.md, D-058). What does a page of such a site
    # get, and from when on: with its document, or only a while after?
    # In the third start the tab comes to the named site from another
    # site, the way a link leads to a video.
    Say ""
    Say "--- a site named to the engine as free to start sound: may its page start a tone that nobody clicked for? ---"
    $site = "https://example.com"
    $other = "https://example.org"
    $cases = @(
        @("50-named-not", "example.com, not named to the engine", @(), $site),
        @("51-named", "example.com, named to the engine (--sound-from)", @("--sound-from", $site), $site),
        @("52-named-arrived", "example.com, named to the engine, reached from example.org in the same tab", @("--sound-from", $site), $other)
    )
    foreach ($case in $cases) {
        $folder = Join-Path $kept $case[0]
        $script:touching = $false
        $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --mute-audio"
        Launch $case[0] $folder (@("--window-size", "1100x720") + $case[2] + @("$($case[3])/"))
        Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
        $wired = Wire "*example.*" 40
        Say ""
        Say "$($case[1]):"
        if ($wired) {
            Say "RESULT $($case[0]): no line to the page ($wired)"
            Close
            continue
        }
        [void](Tell "Page.addScriptToEvaluateOnNewDocument" @{ source = $TonesAtStart })
        Listen 3000
        $first = "on $(Asks 'location.hostname'), 3 s after the page came: $(Asks $Tone)"
        # (The next document: the same page again, or the named site
        # reached from the other one.)
        if ($case[3] -eq $site) { [void](Tell "Page.reload" @{}) } else { [void](Tell "Page.navigate" @{ url = "$site/" }) }
        Listen 4000
        $early = Asks "window.__skanproTones ? window.__skanproTones() : 'the tones were not asked for'"
        $later = Asks $Tone
        Say "RESULT $($case[0]): a tone started $first; in the next document, on $(Asks 'location.hostname'), tones started so long after the document began: $early; a tone started 4 s later: $later"
        Say "... $(Asks $Touched)"
        Say "... the sites the engine took as free to start sound: $(@(Lines 'sound-from') -join '; ')"
        Close
        Say "... $(Departed $folder)"
    }
}

# ===== the same video in Microsoft Edge =====
# What the browser that came with Windows needs for the same page, on this
# computer, on the same day: a guest window (no account, nothing kept), on
# a profile folder of this script's own.
if (Part "waits") {
    # ===== a video that stands at 0:00 before it begins =====
    # YouTube makes a video wait at its start when it planned advertisements
    # and none was shown (docs\RESEARCH.md 4). uBlock's lists hold a rule
    # against that: it listens for two signs of the wait and has the video
    # loaded again, with a question to YouTube that is answered without
    # advertisements. The rule's code is written into one of the page's own
    # scripts, far down the page: does it come before the signs do, and
    # does saying a sign once more help where it came after them?
    Say ""
    Say "--- a video that waits at its start: when the signs of the wait come, when the rule that listens for them comes, and what saying a sign once more does: $Video ---"
    $folder = Join-Path $kept "waits"
    $script:deep = $true
    Followed "60-waits-first" $folder "a new profile, the question left to the browser, to have an answer in it"
    Close
    Say "... $(Departed $folder)"
    $script:signs = $true
    $stands = @()
    foreach ($n in 1..$Times) {
        Followed "62-waits-counted-$n" $folder "the same profile started again as it ships, the page loaded once more with the signs counted and what the player held at each ($n of $Times)" 22
        $stands += $script:stood
        Close
    }
    Say ""
    Say "the video's wait as it ships, $Times starts: the player waited with nothing in store for $($stands -join ', ') s (measured in the page; 0: it did not wait, -1: it never had video in store)"
    $script:sayAgain = $true
    $stands = @()
    $twice = $Times * 2
    foreach ($n in 1..$twice) {
        Followed "64-waits-said-again-$n" $folder "the same profile started again, the page loaded once more; a sign that comes while nobody else listens or before the player waits is said once more ($n of $twice)" 22
        $stands += $script:stood
        Close
    }
    $script:sayAgain = $false
    $script:signs = $false
    $script:deep = $false
    Say ""
    Say "the video's wait with a sign said once more by this script, $twice starts: the player waited with nothing in store for $($stands -join ', ') s (measured in the page)"
    Say "... $(Departed $folder)"
}

if (Part "held") {
    # ===== the same wait, for a build that answers it itself =====
    # From D-061 on Shield listens for the sign of YouTube's order from the
    # start of the page and says it once more when uBlock's rule has come.
    # It knows that the rule has come by somebody else standing between
    # Map.prototype.has and its callers: so this script must not stand
    # there. It only reads the player, every 20 ms.
    Say ""
    Say "--- how long a video is held back at its start as the browser ships, with nothing of this script between the page's functions and their callers: $Video ---"
    $folder = Join-Path $kept "held"
    $script:deep = $true
    Followed "66-held-first" $folder "a new profile, the question left to the browser, to have an answer in it"
    Close
    Say "... $(Departed $folder)"
    $script:signs = $true
    $script:counting = $false
    $stands = @()
    foreach ($n in 1..$Times) {
        Followed "68-held-$n" $folder "the same profile started again as it ships, the page loaded once more with the player read every 20 ms and nothing else ($n of $Times)" 22
        $stands += $script:stood
        Close
    }
    $script:counting = $true
    $script:signs = $false
    $script:deep = $false
    Say ""
    Say "the video's wait as it ships, nothing of this script in between, $Times starts: the player waited with nothing in store for $($stands -join ', ') s (measured in the page; 0: it did not wait, -1: it never had video in store)"
    Say "... $(Departed $folder)"
}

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
