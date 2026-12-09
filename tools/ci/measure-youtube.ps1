# What SKANPro itself adds to a YouTube video, beside the engine alone and
# beside Edge: the owner's asks 4 and 5 (SKANPro's own share of the
# memory, to be cut only where the quality stays as it is). The same video,
# in a page of the same size, playing, in each of:
#   skanpro  SKANPro built from this commit, Shield on, as shipped
#   bare     the same engine (WebView2) in a window with nothing of
#            SKANPro's (crates/skanpro/examples/bare.rs)
#   parts    the same window with what SKANPro gives the engine besides
#            Shield: extensions on, the page script, every request past
#            the program
#   edge     Microsoft Edge, the same engine as a browser of its own
# The video plays at the quality given (-Quality, YouTube's name for it:
# hd1080 by default, as on a full-HD screen; "auto" leaves it to YouTube).
# For each, once the video has played a while, three samples ten seconds
# apart of:
#   - every process's private working set (what Task Manager shows), by kind;
#   - the processor time each kind of process took in the ten seconds before
#     (percent of one core);
#   - the page's own numbers, from the engine (Performance.getMetrics: the
#     page's JavaScript heap, its nodes, documents and frames);
#   - the video: where it is, its size, YouTube's quality, the codec it is
#     sent in (AV1, VP9 or H.264: D-084), the frames shown and dropped, the
#     seconds buffered ahead;
# then the engine's own account of where each process's memory goes: a
# memory-infra dump (out\<browser>-<round>-dump.jsonl, read with
# tools/dev/memory-dump.py), first as it is, then after a collection.
#
# Also where the program's own memory is, and the video renderer's, by
# kind (tools/ci/regions.cs).
#
# With -Long MINUTES (the owner's ask 16: YouTube lags more the longer it
# is open), SKANPro, the engine alone (bare) and Edge, each for that long:
# a sample every minute, the video kept playing all along (wound back to
# its start when it ends). With -NextEvery N, every N minutes the next
# video instead, picked from the page's own list as a person would
# (YouTube stays one page all along); on GitHub's machines YouTube asks
# for a sign-in to prove the visitor is no robot from the second video on
# (run 48358448329), so that is for a person's own connection. Each sample
# adds how soon the page answers (a message to itself, 50 times: what a
# click waits for) and the page's long tasks (50 ms or more) in that
# minute; SKANPro keeps its trace (out\skanpro-long.trace). -Browsers
# picks who takes part (skanpro, bare, parts, edge). At the end of each,
# where the page's processor time went (the engine's sampling profiler,
# -ProfileSeconds, out\<browser>-<round>-profile.json.gz, read with
# tools/dev/profile-top.py) and the engine's other workers (service
# workers running or not, and whether anything is attached to them).
#
# Runs in PowerShell 7 (build.yml). Never fails the job. Writes
# out\youtube.log (a table at the end), out\youtube.csv (a row per process
# per sample) and a picture per window.
param(
    [string]$Program = "target\release\skanpro.exe",
    [string]$Bare = "target\release\examples\bare.exe",
    [string]$PageScript = "assets\scripts\page.js",
    [string]$Video = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    [int]$Rounds = 2,
    [int]$Warm = 25,
    [string]$Quality = "hd1080",
    [int]$Long = 0,
    [int]$NextEvery = 0,
    [string]$Browsers = "skanpro,bare,edge",
    [int]$ProfileSeconds = 30
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force out | Out-Null
$log = Join-Path $PWD "out\youtube.log"
$csv = Join-Path $PWD "out\youtube.csv"
Set-Content -Path $log -Value "" -Encoding utf8
Set-Content -Path $csv -Value "browser,round,sample,process,pid,kind,private_ws_mb,ws_mb" -Encoding utf8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path (Join-Path $PSScriptRoot "native.cs")
Add-Type -Path (Join-Path $PSScriptRoot "regions.cs")
function Say($text) { Add-Content -Path $log -Value $text -Encoding utf8; Write-Host $text }
$utf8 = New-Object System.Text.UTF8Encoding $false

$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$skanpro = (Resolve-Path $Program).Path
$bareExe = (Resolve-Path $Bare).Path
$pageScriptPath = (Resolve-Path $PageScript).Path
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$EnginePolicy = "HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"

Say "machine: $((Get-CimInstance Win32_OperatingSystem).Caption) $((Get-CimInstance Win32_OperatingSystem).Version), $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)) GB, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
Say "screen: $([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width) x $([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height); video card: $((Get-CimInstance Win32_VideoController | Select-Object -First 1).Name)"
Say "skanpro: $skanpro; bare: $bareExe; run as an administrator: $admin"
if ($edge) { Say "edge: $((Get-Item $edge).VersionInfo.ProductVersion)" } else { Say "edge: not on this machine" }
foreach ($key in @("HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")) {
    $pv = (Get-ItemProperty -Path $key -ErrorAction Ignore).pv
    if ($pv) { Say "webview2 runtime: $pv"; break }
}
Say "video: $Video, at the quality $Quality; processor: $([Environment]::ProcessorCount) logical cores"

# ----- processes -----
# Every process of one browser: the one started, what runs below it, and
# whatever names its profile folder (Edge hands work to processes that
# carry the folder on their command line).
function Family($rootId, $folder) {
    $all = @(Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine)
    $ids = New-Object 'System.Collections.Generic.HashSet[int]'
    [void]$ids.Add([int]$rootId)
    foreach ($p in $all) {
        if ($folder -and $p.CommandLine -and $p.CommandLine.Contains($folder)) { [void]$ids.Add([int]$p.ProcessId) }
    }
    $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($p in $all) {
            if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) {
                [void]$ids.Add([int]$p.ProcessId); $grew = $true
            }
        }
    }
    @($all | Where-Object { $ids.Contains([int]$_.ProcessId) })
}
function Kind($line) {
    if ($line -match '--type=([a-z-]+)') {
        $kind = $Matches[1]
        if ($kind -eq "utility" -and $line -match '--utility-sub-type=([A-Za-z0-9_.]+)') { $kind = "utility " + $Matches[1].Split('.')[-1] }
        return $kind
    }
    if ($line -match '(msedge|msedgewebview2)\.exe') { return "main" }
    "program"
}
# The processor time every process has taken so far, in seconds.
function CpuTimes {
    $times = @{}
    foreach ($one in @(Get-Process -ErrorAction Ignore)) {
        try { $times[[int]$one.Id] = $one.TotalProcessorTime.TotalSeconds } catch { $Error.RemoveAt(0) }
    }
    $times
}
# Private working set and working set of every process, in bytes.
function Sizes {
    $sizes = @{}
    foreach ($row in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -ErrorAction Ignore)) {
        $sizes[[int]$row.IDProcess] = @([double]$row.WorkingSetPrivate, [double]$row.WorkingSet)
    }
    $sizes
}

# ----- the engine's debugging port -----
# One call after another on one connection; the answers, as text.
function Cdp($socketUrl, $calls, $seconds = 15) {
    $socket = $null
    $answers = @()
    try {
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new($seconds * 1000)
        [void]$socket.ConnectAsync([Uri]$socketUrl, $limit.Token).GetAwaiter().GetResult()
        $id = 0
        foreach ($call in $calls) {
            $id++
            $call.id = $id
            $out = [System.Text.Encoding]::UTF8.GetBytes(($call | ConvertTo-Json -Depth 8 -Compress))
            [void]$socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
            $answers += Receive $socket $limit $id
        }
    } catch {
        $answers += "could not ask: $($_.Exception.Message)"
        $Error.RemoveAt(0)
    } finally {
        if ($socket) { $socket.Dispose() }
    }
    # (As one list, even of one answer: PowerShell would hand a list of one
    # on as the answer itself.)
    return ,$answers
}
# Messages until the answer to the call $id, or until the event $until;
# events named $keep are written to the file $keepIn on the way. The last
# message, as text.
function Receive($socket, $limit, $id, $until = "", $keepIn = "", $keep = "") {
    $part = [byte[]]::new(1048576)
    $answer = "{`"id`":$id,"
    while ($true) {
        $all = [System.IO.MemoryStream]::new()
        do {
            $got = $socket.ReceiveAsync([System.ArraySegment[byte]]::new($part, 0, $part.Length), $limit.Token).GetAwaiter().GetResult()
            $all.Write($part, 0, $got.Count)
        } until ($got.EndOfMessage)
        $text = [System.Text.Encoding]::UTF8.GetString($all.ToArray())
        if ($keepIn -and $keep -and $text.Contains("`"method`":`"$keep`"")) { [System.IO.File]::AppendAllText($keepIn, $text + "`n", $utf8) }
        if ($id -gt 0 -and $text.StartsWith($answer)) { return $text }
        if ($until -and $text.Contains("`"method`":`"$until`"")) { return $text }
    }
}
function Targets($port) {
    try { @(@(Invoke-RestMethod "http://127.0.0.1:$port/json/list" -TimeoutSec 3 -NoProxy) | ForEach-Object { $_ }) }
    catch { $Error.RemoveAt(0); @() }
}
function PageSocket($port) {
    $page = Targets $port | Where-Object { $_.type -eq "page" -and $_.url -like "*youtube.com/watch*" } | Select-Object -First 1
    if ($page) { $page.webSocketDebuggerUrl } else { "" }
}
# What a script says in the video's page; with $gesture, as if a click in
# the page had run it.
function Ask($port, $expression, $gesture = $false) {
    $url = PageSocket $port
    if (-not $url) { return "no video page (the engine lists: $(@(Targets $port | ForEach-Object { $_.url }) -join ', '))" }
    $answer = Cdp $url @(@{ method = "Runtime.evaluate"; params = @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture } })
    $text = "$($answer[-1])"
    if (-not $text.StartsWith("{")) { return $text }
    $parsed = $text | ConvertFrom-Json
    if ($parsed.error) { return "the engine refused: $($parsed.error.message)" }
    if ($parsed.result.exceptionDetails) { return "the page threw: $((("$($parsed.result.exceptionDetails.exception.description)") -split "`n")[0])" }
    "$($parsed.result.result.value)"
}
# The page's own numbers, as name=value text.
function Metrics($port) {
    $url = PageSocket $port
    if (-not $url) { return "no video page" }
    $answers = Cdp $url @(@{ method = "Performance.enable"; params = @{} }, @{ method = "Performance.getMetrics"; params = @{} })
    $text = "$($answers[-1])"
    if (-not $text.StartsWith("{")) { return $text }
    $parsed = $text | ConvertFrom-Json
    $wanted = @("JSHeapUsedSize", "JSHeapTotalSize", "Nodes", "Documents", "Frames", "LayoutObjects", "JSEventListeners", "ArrayBufferContents")
    $said = foreach ($m in @($parsed.result.metrics)) {
        if ($wanted -contains $m.name) {
            if ($m.name -like "JSHeap*" -or $m.name -eq "ArrayBufferContents") { "{0}={1}MB" -f $m.name, [math]::Round($m.value / 1MB, 1).ToString([Globalization.CultureInfo]::InvariantCulture) } else { "{0}={1}" -f $m.name, $m.value }
        }
    }
    $said -join " "
}
# A file made smaller (gzip) in its place, as <file>.gz.
function Squeeze($file) {
    $in = [System.IO.File]::OpenRead($file)
    $out = [System.IO.File]::Create("$file.gz")
    $zip = New-Object System.IO.Compression.GZipStream($out, [System.IO.Compression.CompressionMode]::Compress)
    try { $in.CopyTo($zip) } finally { $zip.Dispose(); $out.Dispose(); $in.Dispose() }
    Remove-Item $file
}
# The engine's own account of its memory, process by process: a trace of
# the memory-infra kind holding two dumps, as it is and after a collection.
function Dump($port, $file) {
    $socket = $null
    try {
        $browser = (Invoke-RestMethod "http://127.0.0.1:$port/json/version" -TimeoutSec 3 -NoProxy).webSocketDebuggerUrl
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new(90000)
        [void]$socket.ConnectAsync([Uri]$browser, $limit.Token).GetAwaiter().GetResult()
        $calls = @(
            @{ id = 1; method = "Tracing.start"; params = @{ traceConfig = @{ recordMode = "recordAsMuchAsPossible"; includedCategories = @("disabled-by-default-memory-infra"); memoryDumpConfig = @{ triggers = @() } }; transferMode = "ReportEvents" } },
            @{ id = 2; method = "Tracing.requestMemoryDump"; params = @{ deterministic = $false; levelOfDetail = "detailed" } },
            @{ id = 3; method = "Tracing.requestMemoryDump"; params = @{ deterministic = $true; levelOfDetail = "detailed" } },
            @{ id = 4; method = "Tracing.end"; params = @{} }
        )
        $said = @()
        foreach ($call in $calls) {
            $out = [System.Text.Encoding]::UTF8.GetBytes(($call | ConvertTo-Json -Depth 8 -Compress))
            [void]$socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
            $answer = Receive $socket $limit $call.id "" $file "Tracing.dataCollected"
            if ($answer.Contains('"error"')) { $said += "$($call.method): $answer" }
            elseif ($call.id -eq 2 -or $call.id -eq 3) { $said += "dump $($call.id - 1): $(if ($answer.Contains('"success":true')) { 'made' } else { $answer })" }
        }
        [void](Receive $socket $limit 0 "Tracing.tracingComplete" $file "Tracing.dataCollected")
        $size = 0
        if (Test-Path $file) { $size = [math]::Round((Get-Item $file).Length / 1KB); Squeeze $file }
        "$($said -join '; '); $size KB, kept as $(Split-Path $file -Leaf).gz"
    } catch {
        $why = "could not: $($_.Exception.Message)"
        $Error.RemoveAt(0)
        $why
    } finally {
        if ($socket) { $socket.Dispose() }
    }
}

# One call on an open socket, and its answer.
function Send($socket, $limit, $id, $method, $params = @{}) {
    $out = [System.Text.Encoding]::UTF8.GetBytes((@{ id = $id; method = $method; params = $params } | ConvertTo-Json -Depth 8 -Compress))
    [void]$socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
    Receive $socket $limit $id
}
# Where the video page's processor time goes: the engine's own sampling
# profiler (a look every millisecond) for $seconds, the profile kept in
# $file (squeezed). Only the page's main thread: what its workers do is
# not in it.
function Profile($port, $seconds, $file) {
    $url = PageSocket $port
    if (-not $url) { return "no video page" }
    $socket = $null
    try {
        $socket = [System.Net.WebSockets.ClientWebSocket]::new()
        $limit = [System.Threading.CancellationTokenSource]::new(($seconds + 60) * 1000)
        [void]$socket.ConnectAsync([Uri]$url, $limit.Token).GetAwaiter().GetResult()
        [void](Send $socket $limit 1 "Profiler.enable")
        [void](Send $socket $limit 2 "Profiler.setSamplingInterval" @{ interval = 1000 })
        [void](Send $socket $limit 3 "Profiler.start")
        Start-Sleep -Seconds $seconds
        $answer = Send $socket $limit 4 "Profiler.stop"
        [System.IO.File]::WriteAllText($file, $answer, $utf8)
        $size = [math]::Round((Get-Item $file).Length / 1KB)
        Squeeze $file
        "$seconds s, $size KB, kept as $(Split-Path $file -Leaf).gz"
    } catch {
        $why = "could not: $($_.Exception.Message)"
        $Error.RemoveAt(0)
        $why
    } finally {
        if ($socket) { $socket.Dispose() }
    }
}
# The engine's targets other than pages (workers, frames), with whether a
# client is attached to each, and how each service worker stands (running
# or stopped) as the engine tells its page.
function Workers($port) {
    $said = @()
    try {
        $browser = (Invoke-RestMethod "http://127.0.0.1:$port/json/version" -TimeoutSec 3 -NoProxy).webSocketDebuggerUrl
        $answer = (Cdp $browser @(@{ method = "Target.getTargets"; params = @{} }))[-1]
        if ("$answer".StartsWith("{")) {
            foreach ($t in @(($answer | ConvertFrom-Json).result.targetInfos)) {
                if ($t.type -ne "page") { $said += "$($t.type) attached=$($t.attached) $($t.url)" }
            }
        } else { $said += "targets: $answer" }
    } catch { $said += "targets: $($_.Exception.Message)"; $Error.RemoveAt(0) }
    $url = (Targets $port | Where-Object { $_.type -eq "page" } | Select-Object -First 1).webSocketDebuggerUrl
    if ($url) {
        $socket = $null
        try {
            $socket = [System.Net.WebSockets.ClientWebSocket]::new()
            $limit = [System.Threading.CancellationTokenSource]::new(4000)
            [void]$socket.ConnectAsync([Uri]$url, $limit.Token).GetAwaiter().GetResult()
            $out = [System.Text.Encoding]::UTF8.GetBytes('{"id":1,"method":"ServiceWorker.enable","params":{}}')
            [void]$socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, $limit.Token).GetAwaiter().GetResult()
            for ($n = 0; $n -lt 4; $n++) {
                $note = Receive $socket $limit 0 "ServiceWorker.workerVersionUpdated"
                foreach ($v in @(($note | ConvertFrom-Json).params.versions)) { $said += "service worker $($v.scriptURL): $($v.runningStatus), $($v.status)" }
            }
        } catch {
            # The engine says no more within the time: all it had is above.
            $Error.RemoveAt(0)
        } finally {
            if ($socket) { $socket.Dispose() }
        }
    }
    if ($said.Count -eq 0) { return "none" }
    $said -join "; "
}

# What YouTube's player is doing, as one line of JSON.
$VideoState = @'
(function () {
  var p = document.querySelector('#movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  var q = v && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
  var ahead = 0;
  if (v && v.buffered.length) ahead = v.buffered.end(v.buffered.length - 1) - v.currentTime;
  var quality = '';
  try { quality = p && p.getPlaybackQuality ? p.getPlaybackQuality() : ''; } catch (e) {}
  var error = document.querySelector('#movie_player .ytp-error');
  var has = function (name) { return !!(p && p.classList.contains(name)); };
  var codec = '';
  try { codec = (p && p.getStatsForNerds && p.getStatsForNerds().codecs) || ''; } catch (e) {}
  return JSON.stringify({
    time: v ? Math.round(v.currentTime * 10) / 10 : -1,
    paused: v ? v.paused : true,
    muted: v ? v.muted : true,
    size: v ? v.videoWidth + 'x' + v.videoHeight : '',
    quality: quality,
    codec: codec,
    ahead: Math.round(ahead * 10) / 10,
    frames: q ? q.totalVideoFrames : -1,
    dropped: q ? q.droppedVideoFrames : -1,
    ad: has('ad-showing') || has('ad-interrupting'),
    error: error ? error.textContent.replace(/\s+/g, ' ').trim().slice(0, 80) : '',
    view: innerWidth + 'x' + innerHeight
  });
})()
'@
# Sound on and playing, as a click on the video would have it.
$VideoPlay = @'
(function () {
  var p = document.querySelector('#movie_player');
  var v = (p && p.querySelector('video')) || document.querySelector('video');
  if (!v) return 'no video in the page';
  try { if (p && p.unMute) p.unMute(); } catch (e) {}
  v.muted = false;
  if (!v.paused) return 'it was playing';
  return v.play().then(function () { return 'it waited, and plays now'; }, function (e) { return 'it would not start: ' + e.name; });
})()
'@
# An advertisement that may be skipped is skipped, as a person would.
$SkipAd = @'
(function () {
  var b = document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button');
  if (!b) return 'no button';
  b.click();
  return 'skipped';
})()
'@
$Viewport = "innerWidth + 'x' + innerHeight"
# The quality asked for, as YouTube's own menu would set it.
$ForceQuality = @'
(function (q) {
  var p = document.querySelector('#movie_player');
  if (!p || !p.setPlaybackQualityRange) return 'no player to ask';
  var offered = (p.getAvailableQualityLevels && p.getAvailableQualityLevels()) || [];
  if (offered.indexOf(q) < 0) return 'not offered (offered: ' + offered.join(' ') + ')';
  p.setPlaybackQualityRange(q, q);
  return 'asked for ' + q + ' (offered: ' + offered.join(' ') + ')';
})
'@

# How soon the page answers: a message to itself, 50 times, as a click
# waits for the page's thread (ms, the mean and the worst).
$Lag = @'
new Promise(function (done) {
  var ch = new MessageChannel(), n = 0, worst = 0, sum = 0, t = 0;
  ch.port1.onmessage = function () {
    var d = performance.now() - t;
    sum += d; if (d > worst) worst = d;
    if (++n < 50) { t = performance.now(); ch.port2.postMessage(0); return; }
    done((Math.round(sum / n * 10) / 10) + ' ' + (Math.round(worst * 10) / 10));
  };
  t = performance.now(); ch.port2.postMessage(0);
})
'@
# The page's long tasks (50 ms or more) since it was last asked: how many,
# and their time in all (ms). Watched from the first time it is asked.
$LongTasks = @'
(function () {
  var w = window.__skanproMeasureLong;
  if (!w) {
    w = window.__skanproMeasureLong = { n: 0, ms: 0 };
    try { new PerformanceObserver(function (l) { l.getEntries().forEach(function (e) { w.n++; w.ms += e.duration; }); }).observe({ entryTypes: ['longtask'] }); } catch (e) { return 'cannot watch'; }
  }
  var said = w.n + ' ' + Math.round(w.ms);
  w.n = 0; w.ms = 0;
  return said;
})()
'@
# The same video kept playing: wound back to its start near its end, and
# played again if it stands.
$KeepPlaying = @'
(function () {
  var v = document.querySelector('#movie_player video') || document.querySelector('video');
  if (!v) return 'no video';
  v.loop = true;
  if (v.ended || (isFinite(v.duration) && v.duration > 0 && v.currentTime > v.duration - 3)) v.currentTime = 0;
  if (v.paused) { var p = v.play(); if (p && p.catch) p.catch(function () {}); return 'played again at ' + Math.round(v.currentTime); }
  return 'playing at ' + Math.round(v.currentTime) + ' of ' + Math.round(v.duration);
})()
'@
# The next video, from the page's own list of what to watch next, as a
# person would click it (not a playlist, not a short).
$NextVideo = @'
(function () {
  var here = new URL(location.href).searchParams.get('v');
  var links = Array.prototype.slice.call(document.querySelectorAll('#secondary a[href*="/watch?v="], #related a[href*="/watch?v="], ytd-watch-next-secondary-results-renderer a[href*="/watch?v="]'));
  var next = links.find(function (a) {
    var u = new URL(a.href, location.href);
    return u.searchParams.get('v') && u.searchParams.get('v') !== here && !u.searchParams.get('list');
  });
  if (!next) return 'no next video in the page (' + links.length + ' links)';
  next.click();
  return new URL(next.href, location.href).searchParams.get('v');
})()
'@

# ----- windows -----
function MainWindow($rootId, $folder) {
    for ($i = 0; $i -lt 40; $i++) {
        foreach ($p in (Family $rootId $folder)) {
            $proc = Get-Process -Id $p.ProcessId -ErrorAction Ignore
            if ($proc -and $proc.MainWindowHandle -ne [IntPtr]::Zero -and $proc.MainWindowTitle) { return $proc.MainWindowHandle }
        }
        Start-Sleep -Milliseconds 500
    }
    [IntPtr]::Zero
}
function Shot($h, $name) {
    if ($h -eq [IntPtr]::Zero) { Say "  no window to take a picture of ($name)"; return }
    $r = [Native]::WindowRect($h)
    if ($r[2] -le 0 -or $r[3] -le 0) { return }
    $bmp = New-Object System.Drawing.Bitmap $r[2], $r[3]
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($r[0], $r[1], 0, 0, $bmp.Size); $bmp.Save((Join-Path $PWD "out\$name.png")) }
    catch { Say "  picture $name failed: $_" }
    finally { $g.Dispose(); $bmp.Dispose() }
}
function Stop-Family($rootId, $folder) {
    $family = Family $rootId $folder
    Stop-Process -Id $rootId -Force -ErrorAction Ignore
    Start-Sleep -Seconds 3
    foreach ($p in $family) { Stop-Process -Id $p.ProcessId -Force -ErrorAction Ignore }
    Start-Sleep -Seconds 2
}
function WaitFor($seconds, $test) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        if (& $test) { return $true }
        Start-Sleep -Milliseconds 500
    }
    $false
}

# One sample of one browser: memory by kind of process, processor time
# since the sample before, the video and the page's own numbers.
function Sample($browser, $round, $s, $rootId, $folder, $port) {
    $family = Family $rootId $folder
    $sizes = Sizes
    $cpuNow = CpuTimes; $cpuSpan = ((Get-Date) - $script:cpuAt).TotalSeconds
    $cpu = @{ all = 0.0; renderer = 0.0; "gpu-process" = 0.0; main = 0.0; program = 0.0; other = 0.0 }
    $sum = 0.0; $count = 0; $renderers = @(); $own = 0.0; $main = 0.0; $gpu = 0.0
    foreach ($one in $family) {
        $kind = Kind $one.CommandLine
        $id = [int]$one.ProcessId
        if ($cpuNow.ContainsKey($id) -and $cpuSpan -gt 0) {
            $was = 0.0
            if ($script:cpuBefore.ContainsKey($id)) { $was = $script:cpuBefore[$id] }
            $share = 100.0 * ($cpuNow[$id] - $was) / $cpuSpan
            $cpu.all += $share
            if ($cpu.ContainsKey($kind)) { $cpu[$kind] += $share } else { $cpu.other += $share }
        }
        $size = $sizes[$id]
        if (-not $size) { continue }
        $mb = [math]::Round($size[0] / 1MB, 1); $ws = [math]::Round($size[1] / 1MB, 1)
        $sum += $size[0]; $count++
        switch ($kind) {
            "renderer" { $renderers += $mb }
            "program" { $own += $mb }
            "main" { $main += $mb }
            "gpu-process" { $gpu += $mb }
        }
        Add-Content -Path $csv -Value ("{0},{1},{2},{3},{4},{5},{6},{7}" -f $browser, $round, $s, $one.Name, $one.ProcessId, $kind, $mb, $ws) -Encoding utf8
    }
    $script:cpuBefore = $cpuNow; $script:cpuAt = Get-Date
    $page = ($renderers | Measure-Object -Maximum).Maximum
    $state = Ask $port $VideoState
    $metrics = Metrics $port
    Say ("  sample {0}: {1:n1} MB in {2} processes; the video's renderer {3} MB (renderers: {4}); engine main {5} MB; gpu {6} MB; the program itself {7} MB" -f $s, ($sum / 1MB), $count, $page, ($renderers -join ", "), $main, $gpu, $own)
    Say ("    processor, percent of one core over the last {0:n1} s: all {1:n0}; renderers {2:n0}; gpu {3:n0}; engine main {4:n0}; the program itself {5:n0}; the rest {6:n0}" -f $cpuSpan, $cpu.all, $cpu.renderer, $cpu["gpu-process"], $cpu.main, $cpu.program, $cpu.other)
    Say "    video: $state"
    Say "    page: $metrics"
    # (Not $lag or $long: PowerShell's names know no case, and those are
    # the script and the parameter.)
    $answered = ""; $slow = ""
    if ($Long -gt 0) {
        $answered = Ask $port $Lag
        $slow = Ask $port $LongTasks
        Say "    the page answers within (ms, mean and worst of 50): $answered; its long tasks this minute (count, ms): $slow"
    }
    $parsed = $null
    if ($state.StartsWith("{")) { $parsed = $state | ConvertFrom-Json }
    $script:rows += [pscustomobject]@{
        Browser = $browser; Round = $round; Sample = $s; Total = [math]::Round($sum / 1MB, 1); Renderer = $page; Main = $main; Gpu = $gpu; Program = $own
        Cpu = [math]::Round($cpu.all); CpuRenderer = [math]::Round($cpu.renderer); CpuGpu = [math]::Round($cpu["gpu-process"])
        Processes = $count; Quality = $(if ($parsed) { $parsed.quality } else { "" }); Size = $(if ($parsed) { $parsed.size } else { "" })
        Codec = $(if ($parsed -and $parsed.codec) { ("$($parsed.codec)" -split '[ .]')[0] } else { "" })
        Frames = $(if ($parsed) { $parsed.frames } else { -1 }); Dropped = $(if ($parsed) { $parsed.dropped } else { -1 }); Error = $(if ($parsed) { $parsed.error } else { "no answer" })
        Heap = $(if ($metrics -match 'JSHeapTotalSize=([0-9.,]+)MB') { $Matches[1] } else { "" })
        Nodes = $(if ($metrics -match 'Nodes=([0-9]+)') { $Matches[1] } else { "" })
        Listeners = $(if ($metrics -match 'JSEventListeners=([0-9]+)') { $Matches[1] } else { "" })
        Lag = $(if ($answered -match '^([0-9.]+) ([0-9.]+)$') { $Matches[1] } else { "" })
        LagWorst = $(if ($answered -match '^([0-9.]+) ([0-9.]+)$') { $Matches[2] } else { "" })
        LongMs = $(if ($slow -match '^[0-9]+ ([0-9]+)$') { $Matches[1] } else { "" })
    }
}

# -Long: a sample a minute, the next video every -NextEvery minutes.
function LongRun($browser, $round, $rootId, $folder, $port) {
    [void](Ask $port $LongTasks)
    $began = Get-Date
    $nextAt = $began.AddMinutes([math]::Max($NextEvery, 1))
    $minute = 0
    $videos = 1
    while ($minute -lt $Long) {
        $minute++
        $due = $began.AddMinutes($minute)
        $wait = ($due - (Get-Date)).TotalSeconds
        if ($wait -gt 0) { Start-Sleep -Seconds $wait }
        Say "  minute $minute (video $videos)"
        Sample $browser $round $minute $rootId $folder $port
        if ($NextEvery -le 0) {
            Say "    the video: $(Ask $port $KeepPlaying $true)"
            continue
        }
        if ((Get-Date) -ge $nextAt -and $minute -lt $Long) {
            $to = Ask $port $NextVideo $true
            Say "  the next video, picked from the page: $to"
            [void](WaitFor 20 { (Ask $port "new URL(location.href).searchParams.get('v')") -eq $to })
            Start-Sleep -Seconds 3
            Say "  asked to play: $(Ask $port $VideoPlay $true)"
            [void](WaitFor 45 {
                $state = Ask $port $VideoState
                if ($state.StartsWith("{") -and ($state | ConvertFrom-Json).ad) {
                    $script:adsSeen++
                    [void](Ask $port $SkipAd $true)
                    return $false
                }
                $true
            })
            if ($Quality -ne "auto") { [void](Ask $port "$ForceQuality('$Quality')" $true) }
            $nextAt = (Get-Date).AddMinutes($NextEvery)
            $videos++
        }
    }
}

# ----- one start of one browser -----
$script:rows = @()
$script:view = ""
function Run($browser, $round, $port) {
    $folder = Join-Path $env:RUNNER_TEMP ("y-" + $browser + "-" + $round + "-" + [guid]::NewGuid().ToString("N").Substring(0, 6))
    New-Item -ItemType Directory -Force $folder | Out-Null
    $told = $false
    switch ($browser) {
        "skanpro" {
            $exe = $skanpro
            $arguments = @("--data-dir", "`"$folder`"", "--window-size", "1000x660", "--no-updates")
            if ($Long -gt 0) { $arguments += @("--trace", "`"$(Join-Path $PWD 'out\skanpro-long.trace')`"") }
            $arguments += $Video
            # The engine hears of its port through the environment, and
            # through the machine's policy when this runs as an
            # administrator (RESEARCH.md 9.6).
            $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$port"
            if ($admin) {
                if (-not (Test-Path $EnginePolicy)) { New-Item -Path $EnginePolicy -Force | Out-Null }
                New-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -Value "--remote-debugging-port=$port" -PropertyType String -Force | Out-Null
                $told = $true
            }
        }
        { $_ -eq "bare" -or $_ -eq "parts" } {
            $exe = $bareExe
            $arguments = @("--data-dir", "`"$folder`"", "--size", $script:view, "--port", "$port")
            if ($browser -eq "parts") { $arguments += @("--extensions", "--script", "`"$pageScriptPath`"", "--filter") }
            $arguments += $Video
        }
        "edge" {
            $exe = $edge
            # Started on an empty page, sized so that its page is as large as
            # SKANPro's, then sent to the video.
            $arguments = @("--remote-debugging-port=$port", "--user-data-dir=`"$folder`"", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-position=0,0", "--window-size=1016,740", "about:blank")
        }
    }
    if (-not $exe) { Say "$browser skipped: not on this machine"; return }
    Say ""
    Say "$browser, round $round (port $port)"
    $began = Get-Date
    $launched = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -RedirectStandardError "out\$browser-$round.stderr.txt" -RedirectStandardOutput "out\$browser-$round.stdout.txt"
    $h = MainWindow $launched.Id $folder
    $up = WaitFor 30 { @(Targets $port | Where-Object { $_.type -eq "page" }).Count -gt 0 }
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    if ($told) { Remove-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -ErrorAction Ignore }
    Say ("  window after {0:n1} s; the port answers: {1}" -f ((Get-Date) - $began).TotalSeconds, $up)
    if (-not $up) {
        Say "  no page to measure through the port; the engine lists: $(@(Targets $port | ForEach-Object { $_.url }) -join ', ')"
        Stop-Family $launched.Id $folder
        return
    }
    if ($browser -eq "edge") {
        $pages = @(Targets $port | Where-Object { $_.type -eq "page" })
        $blank = @($pages | Where-Object { $_.url -eq "about:blank" }) + $pages | Select-Object -First 1
        $want = $script:view -split "x"
        $was = (Cdp $blank.webSocketDebuggerUrl @(@{ method = "Runtime.evaluate"; params = @{ expression = $Viewport; returnByValue = $true } }))[-1] | ConvertFrom-Json
        $have = "$($was.result.result.value)" -split "x"
        $browserSocket = (Invoke-RestMethod "http://127.0.0.1:$port/json/version" -TimeoutSec 3 -NoProxy).webSocketDebuggerUrl
        $window = (Cdp $browserSocket @(@{ method = "Browser.getWindowForTarget"; params = @{ targetId = $blank.id } }))[-1] | ConvertFrom-Json
        $bounds = $window.result.bounds
        $w = [int]$bounds.width + [int]$want[0] - [int]$have[0]
        $hh = [int]$bounds.height + [int]$want[1] - [int]$have[1]
        [void](Cdp $browserSocket @(@{ method = "Browser.setWindowBounds"; params = @{ windowId = $window.result.windowId; bounds = @{ left = 0; top = 0; width = $w; height = $hh } } }))
        Start-Sleep -Milliseconds 800
        [void](Cdp $blank.webSocketDebuggerUrl @(@{ method = "Page.navigate"; params = @{ url = $Video } }))
    }
    $loaded = WaitFor 40 { (PageSocket $port) -ne "" -and (Ask $port "document.readyState") -eq "complete" }
    Say "  the video's page loaded: $loaded; its page measures $(Ask $port $Viewport)"
    if ($browser -eq "skanpro") {
        $measured = Ask $port $Viewport
        if ($measured -match '^[0-9]+x[0-9]+$') { $script:view = $measured }
    }
    Start-Sleep -Seconds 3
    Say "  asked to play, as a click would: $(Ask $port $VideoPlay $true)"
    # An advertisement (the engine alone and Edge have no Shield) is let
    # run or skipped before anything is measured.
    $clear = WaitFor 75 {
        $state = Ask $port $VideoState
        if ($state.StartsWith("{") -and ($state | ConvertFrom-Json).ad) {
            $script:adsSeen++
            [void](Ask $port $SkipAd $true)
            return $false
        }
        $true
    }
    Say "  no advertisement in the way: $clear"
    if ($Quality -ne "auto") {
        Say "  quality: $(Ask $port "$ForceQuality('$Quality')" $true)"
    }
    Start-Sleep -Seconds ([math]::Max(0, $Warm - 10))
    if ($Quality -ne "auto") {
        # YouTube may go back to its own choice after an advertisement.
        [void](Ask $port "$ForceQuality('$Quality')" $true)
    }
    $script:cpuBefore = CpuTimes; $script:cpuAt = Get-Date
    Start-Sleep -Seconds 10
    if ($Long -gt 0) {
        LongRun $browser $round $launched.Id $folder $port
    } else {
        for ($s = 1; $s -le 3; $s++) {
            Sample $browser $round $s $launched.Id $folder $port
            if ($s -lt 3) { Start-Sleep -Seconds 10 }
        }
    }
    # Where the program's own memory is, and the video renderer's, by kind.
    $family = Family $launched.Id $folder
    $sizes = Sizes
    $renderer = $family | Where-Object { (Kind $_.CommandLine) -eq "renderer" } | Sort-Object { $sizes[[int]$_.ProcessId][0] } -Descending | Select-Object -First 1
    if ($browser -ne "edge") { Say "  the program, by kind: $([Regions]::Of([int]$launched.Id))" }
    if ($renderer) { Say "  the video's renderer, by kind: $([Regions]::Of([int]$renderer.ProcessId))" }
    Say "  the engine's own account: $(Dump $port (Join-Path $PWD "out\$browser-$round-dump.jsonl"))"
    if ($Long -gt 0 -and $ProfileSeconds -gt 0) {
        Say "  where the page's processor time went: $(Profile $port $ProfileSeconds (Join-Path $PWD "out\$browser-$round-profile.json"))"
        Say "  the engine's workers: $(Workers $port)"
        # Leaving the site: does its service worker stop, as the engine
        # stops one that has had nothing to do for 30 s, and its memory go?
        $page = Targets $port | Where-Object { $_.type -eq "page" -and $_.url -like "*youtube.com*" } | Select-Object -First 1
        if ($page) { [void](Cdp $page.webSocketDebuggerUrl @(@{ method = "Page.navigate"; params = @{ url = "about:blank" } })) }
        Start-Sleep -Seconds 60
        $sizes = Sizes
        $left = @(Family $launched.Id $folder | ForEach-Object { "$(Kind $_.CommandLine) $([math]::Round($sizes[[int]$_.ProcessId][0] / 1MB, 1))" })
        Say "  60 s after leaving YouTube for a blank page: $($left.Count) processes ($($left -join ', ') MB); the engine's workers: $(Workers $port)"
    }
    Say "  after it: $(Ask $port $VideoState)"
    Say "  the engine's pages: $(@(Targets $port | ForEach-Object { "$($_.type) $($_.url)" }) -join '; ')"
    Shot $h "$browser-$round"
    Stop-Family $launched.Id $folder
    Remove-Item -Recurse -Force $folder -ErrorAction Ignore
}

$script:adsSeen = 0
$port = 9400
if ($Long -gt 0) {
    Say "Long: $Long minutes each, $(if ($NextEvery -gt 0) { "the next video every $NextEvery minutes" } else { 'the same video kept playing' })"
    $Rounds = 0
    foreach ($browser in @($Browsers -split "," | ForEach-Object { $_.Trim() } | Where-Object { $_ })) {
        $port++
        Run $browser 1 $port
        if ($browser -eq "skanpro" -and -not $script:view) { $script:view = "984x600" }
    }
}
for ($round = 1; $round -le $Rounds; $round++) {
    # SKANPro first, whose page size the others take; the others in turn
    # one way, then the other.
    $order = @("bare", "parts", "edge")
    if ($round % 2 -eq 0) { [array]::Reverse($order) }
    foreach ($browser in @("skanpro") + $order) {
        $port++
        Run $browser $round $port
        if ($browser -eq "skanpro" -and -not $script:view) {
            $script:view = "984x600"
            Say "  (SKANPro's page could not be measured: the others get $($script:view))"
        }
    }
}

Say ""
Say "Advertisements met on the way (the engine alone and Edge have no Shield): $($script:adsSeen) answers"
Say "Every sample (MB, private working set):"
Say (($script:rows | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "Medians over every sample (MB):"
$summary = foreach ($group in ($script:rows | Group-Object Browser)) {
    $median = {
        param($values)
        $sorted = @($values | Where-Object { $_ -ne $null -and "$_" -ne "" } | ForEach-Object { [double]$_ } | Sort-Object)
        if ($sorted.Count -eq 0) { return "" }
        if ($sorted.Count % 2) { return $sorted[[int][math]::Floor($sorted.Count / 2)] }
        [math]::Round(($sorted[$sorted.Count / 2 - 1] + $sorted[$sorted.Count / 2]) / 2, 1)
    }
    $last = $group.Group | Sort-Object Round, Sample | Select-Object -Last 1
    [pscustomobject]@{
        Browser = $group.Name; Samples = $group.Count
        Total = & $median ($group.Group | ForEach-Object { $_.Total }); Renderer = & $median ($group.Group | ForEach-Object { $_.Renderer })
        Main = & $median ($group.Group | ForEach-Object { $_.Main }); Gpu = & $median ($group.Group | ForEach-Object { $_.Gpu }); Program = & $median ($group.Group | ForEach-Object { $_.Program })
        Heap = & $median ($group.Group | ForEach-Object { $_.Heap })
        Cpu = & $median ($group.Group | ForEach-Object { $_.Cpu }); CpuRenderer = & $median ($group.Group | ForEach-Object { $_.CpuRenderer }); CpuGpu = & $median ($group.Group | ForEach-Object { $_.CpuGpu })
        Qualities = (@($group.Group | ForEach-Object { $_.Quality } | Select-Object -Unique) -join "/")
        Codecs = (@($group.Group | ForEach-Object { $_.Codec } | Where-Object { $_ } | Select-Object -Unique) -join "/")
        Dropped = "$($last.Dropped) of $($last.Frames)"
    }
}
Say (($summary | Format-Table -AutoSize | Out-String).TrimEnd())
if ($Long -gt 0) {
    Say ""
    Say "Long: the first minute beside the last, for each (MB; page answers in ms; long tasks ms in that minute):"
    foreach ($group in ($script:rows | Group-Object Browser)) {
        $sorted = @($group.Group | Sort-Object Sample)
        $first = $sorted[0]; $last = $sorted[-1]
        foreach ($name in @("Total", "Renderer", "Main", "Gpu", "Program", "Heap", "Nodes", "Listeners", "Cpu", "Lag", "LagWorst", "LongMs")) {
            Say ("  {0,-8} {1,-10} minute {2}: {3,-8} minute {4}: {5}" -f $group.Name, $name, $first.Sample, $first.$name, $last.Sample, $last.$name)
        }
        Say ("  {0,-8} dropped frames, last video: {1} of {2}" -f $group.Name, $last.Dropped, $last.Frames)
    }
    $trace = Join-Path $PWD "out\skanpro-long.trace"
    if (Test-Path $trace) {
        $lines = @(Get-Content $trace)
        $shown = @($lines | Where-Object { ($_ -split "`t")[1] -eq "dislikes-shown" }).Count
        $handed = @($lines | Where-Object { ($_ -split "`t")[1] -eq "save-handed" } | ForEach-Object { [double](($_ -split "`t")[2]) } | Sort-Object)
        Say "  SKANPro's trace: dislike counts shown $shown times; saves $($handed.Count), the window's part (ms) median $(if ($handed.Count) { $handed[[int]($handed.Count / 2)] }) most $(if ($handed.Count) { $handed[-1] })"
    }
}
