# Try SKANPro on a person's own Windows computer: what a test machine in a
# data centre cannot show. How fast it starts on real hardware, how it
# looks on a real screen, and what real YouTube does with Shield on, on the
# network of someone's home.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File try-on-pc.ps1 -Program <path to skanpro.exe>
#
# What it does and does not do:
# - It starts the browser a few times with profiles of its own (in the
#   folder -Out, taken away again at the end). The person's own profile is
#   never used, and no account is signed in to anything.
# - It sends no key and no click. Pages are opened by handing their address
#   to the program, the way a link from another program arrives.
# - The pictures it keeps are of the browser's own window, drawn by Windows
#   for this script: nothing else that is on the screen is in them.
# - For the questions to the YouTube page the engine's debugging port is
#   open on this computer only (127.0.0.1) while those two starts run: the
#   environment variable WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, set for the
#   starts of this script alone. The same variable mutes the engine, so
#   that nothing plays aloud.
# Everything is written to <Out>\report.txt. The file is plain ASCII and
# uses nothing newer than Windows PowerShell 5.1, which every Windows has.
param(
    [Parameter(Mandatory = $true)][string]$Program,
    [string]$Out = (Join-Path $PSScriptRoot "out"),
    [string]$Video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    [int]$Port = 9347
)
$ErrorActionPreference = "Continue"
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
        using (Bitmap b = new Bitmap(w, hgt)) {
            bool ok;
            using (Graphics g = Graphics.FromImage(b)) {
                IntPtr dc = g.GetHdc();
                ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
            }
            if (!ok) return "Windows would not draw it";
            b.Save(file, System.Drawing.Imaging.ImageFormat.Png);
        }
        return w + " x " + hgt + " pixels";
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
function Memory($label) {
    $rows = @(Get-Process -Id (Family) -ErrorAction Ignore)
    $sum = ($rows | Measure-Object PrivateMemorySize64 -Sum).Sum
    $own = $rows | Where-Object { $_.Id -eq $script:p.Id } | Select-Object -First 1
    Say ("{0}: {1:0} MB of private memory in {2} processes; skanpro.exe itself {3:0} MB (working set {4:0} MB)" -f $label, ($sum / 1MB), $rows.Count, ($own.PrivateMemorySize64 / 1MB), ($own.WorkingSet64 / 1MB))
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

# ===== how fast it starts =====
# Five starts on one fresh profile. The first also makes the profile and
# may be the engine's first start since the computer was turned on.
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

# ----- asking a page what it sees (as tools\ci\smoke-windows.ps1 does) -----
function AskPage($like, $expression, $gesture = $false) {
    $socket = $null
    $mark = $Error.Count
    try {
        $web = New-Object System.Net.WebClient
        $web.Proxy = $null
        $pages = @(($web.DownloadString("http://127.0.0.1:$Port/json/list") | ConvertFrom-Json) | ForEach-Object { $_ })
        $page = $pages | Where-Object { $_.type -eq "page" -and $_.url -like $like } | Select-Object -First 1
        if (-not $page) { return "no such page (the engine lists: $(@($pages | ForEach-Object { $_.url }) -join ', '))" }
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new(8000)
        [void]$socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $limit.Token).GetAwaiter().GetResult()
        $ask = @{ id = 1; method = "Runtime.evaluate"; params = @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture } } | ConvertTo-Json -Depth 4 -Compress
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
        if ($answer.result.exceptionDetails) {
            $threw = "$($answer.result.exceptionDetails.exception.description)"
            return "the page threw: $(($threw -split "`n")[0])"
        }
        return "$($answer.result.result.value)"
    } catch {
        $why = "could not ask: $($_.Exception.Message)"
        while ($Error.Count -gt $mark) { $Error.RemoveAt(0) }
        return $why
    } finally {
        if ($socket) { $socket.Dispose() }
    }
}
$Watch = "*youtube.com/watch*"
# What YouTube's player is doing, as one line of JSON.
$VideoState = @'
(function () {
  var p = document.querySelector('#movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  var q = v && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
  var has = function (name) { return !!(p && p.classList.contains(name)); };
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
    hidden: document.hidden
  });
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
        $script:samples += AskPage $Watch $VideoState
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
    $end = $rows | Select-Object -Last 1
    Say "${what}: the video itself began to play $began; of $($rows.Count) answers, an advertisement was showing in $(& $times 'ad'), the player was waiting for data in $(& $times 'waiting'), YouTube's notice against ad blockers stood in $(& $times 'wall'), the player showed an error in $(& $times 'error'); frames shown by the end $($end.frames), dropped $($end.dropped)"
    $series = @($rows | ForEach-Object { "{0:0.0}:{1}{2}{3}{4}" -f ($_.now / 1000), $_.time, $(if ($_.ad) { "A" } else { "" }), $(if ($_.waiting) { "w" } else { "" }), $(if ($_.paused) { "p" } else { "" }) }) -join " "
    Say "... answer by answer (seconds since the page began:seconds into the video; A an advertisement, w waiting for data, p halted): $series"
    if ($trouble.Count) { Say "... the page could not be asked $($trouble.Count) times; the first time: $($trouble[0])" }
}
# The engine's windows that stand on the screen by themselves (the mini
# video is one; a tab's view is not).
function EngineWindows {
    @(Get-Process -Id (Family) -ErrorAction Ignore | Where-Object { $_.ProcessName -eq "msedgewebview2" -and $_.MainWindowHandle -ne [IntPtr]::Zero } | ForEach-Object { "'$($_.MainWindowTitle)' at $([Pc]::Place($_.MainWindowHandle))" }) -join "; "
}
# Start the program on a video page with the engine's port open and its
# sound off, and watch the player for half a minute.
function Watched($name, $folder, $what) {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port --mute-audio"
    Launch $name $folder @("--window-size", "1100x720", $Video)
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    [void](WaitFor 30 { Traced "window-shown" })
    $script:samples = @()
    Sampled 10
    Picture "$name-after-10-s"
    Sampled 20
    Picture "$name-after-30-s"
    VideoNote $what
    Say "... title '$(Title)'; kept out of the page (tab, count): '$(Last 'blocked')'; scripts given $(@(Lines 'shield-script').Count); advertisements the guard saw play: $(@(Lines 'shield-slip').Count); the engine's word on sound: $((Lines 'audible') -join '; ')"
}

# ===== real YouTube, Shield as it ships =====
Say ""
Say "--- YouTube with Shield on: $Video ---"
$folder = Join-Path $kept "youtube"
Watched "02-youtube" $folder "with Shield on"
Say "the video, asked to play as a click on it would: $(AskPage $Watch $VideoPlay $true)"
Start-Sleep -Seconds 3
Memory "memory, a YouTube video page"

# ----- the mini video -----
# Does the engine's own picture-in-picture come up, and does the video go
# on in it while another tab is in front?
Say "the mini video, asked for as a click in the page would: $(AskPage $Watch $MiniOn $true)"
Start-Sleep -Seconds 2
Say "... the engine's windows on the screen now: $(EngineWindows)"
# Another tab, in front: a second start hands its address to the browser
# that runs and leaves.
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
Close

# ===== the same video with Shield paused on YouTube =====
# What the site does on this network when nothing is kept out: only with
# that beside it does "no advertisement" above mean anything.
Say ""
Say "--- the same video with Shield paused on YouTube ---"
$folder = Join-Path $kept "youtube-plain"
New-Item -ItemType Directory -Force $folder | Out-Null
[System.IO.File]::WriteAllText((Join-Path $folder "settings.json"), '{"shield":{"allowlist":["youtube.com"]}}')
Watched "04-youtube-shield-paused" $folder "with Shield paused on YouTube"
Close

# ===== tidying up =====
# The profiles were this script's own; nothing of the person's was in them.
if ($kept.StartsWith($Out) -and (Test-Path $kept)) {
    # (The engine's processes may hold a file for a moment after they were
    # told to leave.)
    foreach ($try in 1..6) {
        Remove-Item $kept -Recurse -Force -ErrorAction Ignore
        if (-not (Test-Path $kept)) { break }
        Start-Sleep -Seconds 2
    }
    Say ""
    Say "the profiles of this trial were taken away again: $(-not (Test-Path $kept))"
}
Say "$($Error.Count) errors in this script itself"
foreach ($e in $Error) { Say "script error, line $($e.InvocationInfo.ScriptLineNumber): $e" }
