# How fast pages come, in SKANPro beside the engine alone and Edge (the
# owner's ask of 2026-12-09: pinned shortcuts load slowly; everything
# should open as fast as it can, with nothing worse). Each of:
#   skanpro  SKANPro built from this commit, Shield on, as shipped
#   filter   the engine (WebView2) in a window of its own
#            (crates/skanpro/examples/bare.rs), asking the program about
#            every request as SKANPro does for Shield, the answer always
#            "go on": what the asking itself costs
#   pagefilter  the same, asking about the page's own requests alone,
#            not its workers' (bare --filter-pages)
#   bare     the same window, asking nothing
#   parts    the same window with what SKANPro gives the engine besides
#            Shield's answers: extensions on, the page script, every
#            request past the program
#   edge     Microsoft Edge, the same engine as a browser of its own
# A name may end in "+x": that one gets the engine switches in -Extra too
# (to try one of the engine's own features, say).
# For each, from a fresh profile, with the machine's name cache emptied:
#   1. Back: a page, a link to a second, Back. Does the first come back
#      whole from the engine's back/forward cache, how long did Back take,
#      and if not from the cache, why not (the engine's own reasons). Then
#      from another site (GitHub) back to it, and the same on Wikipedia,
#      with real pages.
#   2. Loads: every site of -Sites in turn, -Rounds times (the first time
#      the browser has seen any of them, then again with what it keeps,
#      then once more after its cache is emptied, its connections kept).
#      Of each load the page's own numbers (Navigation Timing): first
#      byte, first paint, largest paint, DOM ready, load, requests, how
#      many came from the cache, KB over the wire; and the time from the
#      call to the load event, by the clock of this script.
#   3. Again and again: YouTube's and GitHub's first pages, -Repeat times
#      each, every time from a page of another site (as a pin is pressed
#      on another site): the same numbers, to see how much they vary.
#   4. A pinned page of the site in front (D-200): the same page reached
#      by loading its address, as a pin did up to now, and by the page's
#      own link to it (assets/scripts/pin-link.js, what SKANPro runs now):
#      the time from the press until the page stands still (no element
#      added or taken away for half a second).
#   5. A video: YouTube's watch page (-Watch), -Watches times, from this
#      machine's page: the time to the video's first frame and to its
#      playing, by the page's own clock.
# Every navigation here is the engine's (the debugging port's
# Page.navigate), the same in all: SKANPro's own hold for Shield's script
# before a pinned page (6 to 53 ms in the smoke test's traces) is not in
# it. SKANPro keeps its trace (out\load-skanpro.trace).
#
# Runs in PowerShell 7 (build.yml). Never fails the job. Writes
# out\load.log (tables at the end) and out\load.csv (a row per load).
param(
    [string]$Program = "target\release\skanpro.exe",
    [string]$Bare = "target\release\examples\bare.exe",
    [string]$PageScript = "assets\scripts\page.js",
    [string]$PinLink = "assets\scripts\pin-link.js",
    [string]$Browsers = "skanpro,filter,pagefilter,bare,edge",
    [string]$Sites = "https://www.youtube.com/,https://vi.wikipedia.org/wiki/Vi%E1%BB%87t_Nam,https://vnexpress.net/,https://github.com/MicrosoftEdge/WebView2Feedback",
    [int]$Rounds = 4,
    [int]$Repeat = 6,
    [string]$Extra = "",
    [string]$Watch = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
    [int]$Watches = 3,
    # Which parts to measure: back, loads, again, memory, pinned, video, or
    # "all". "again" without "loads" visits each of its sites once first.
    [string]$Sections = "all"
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force out | Out-Null
$log = Join-Path $PWD "out\load.log"
$csv = Join-Path $PWD "out\load.csv"
Set-Content -Path $log -Value "" -Encoding utf8
Set-Content -Path $csv -Value "browser,round,site,type,ttfb,fcp,lcp,dcl,load,wall,requests,cached,kb,doc_kb,long_ms,longs,sw,blocking" -Encoding utf8
$sectionList = @($Sections -split "," | ForEach-Object { $_.Trim().ToLower() } | Where-Object { $_ })
function Part($section) { ($sectionList -contains "all") -or ($sectionList -contains $section) }
function Say($text) { Add-Content -Path $log -Value $text -Encoding utf8; Write-Host $text }
$utf8 = New-Object System.Text.UTF8Encoding $false
$culture = [Globalization.CultureInfo]::InvariantCulture

$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$skanpro = (Resolve-Path $Program).Path
$bareExe = (Resolve-Path $Bare).Path
$pageScriptPath = (Resolve-Path $PageScript).Path
$pinLinkJs = [System.IO.File]::ReadAllText((Resolve-Path $PinLink).Path)
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$EnginePolicy = "HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
$siteList = @($Sites -split "," | ForEach-Object { $_.Trim() } | Where-Object { $_ })

Say "machine: $((Get-CimInstance Win32_OperatingSystem).Caption), $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)) GB, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name), $([Environment]::ProcessorCount) logical cores"
if ($edge) { Say "edge: $((Get-Item $edge).VersionInfo.ProductVersion)" } else { Say "edge: not on this machine" }
foreach ($key in @("HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")) {
    $pv = (Get-ItemProperty -Path $key -ErrorAction Ignore).pv
    if ($pv) { Say "webview2 runtime: $pv"; break }
}
Say "browsers: $Browsers; parts: $Sections; rounds: $Rounds; sites: $($siteList -join ' ')$(if ($Extra) { "; +x adds: $Extra" })"

# The test pages (tools\ci\www), for the Back check.
$www = Start-Process python -ArgumentList "tools\ci\serve.py", "8017", "tools\ci\www", "out\load-served.txt" -PassThru -WindowStyle Hidden
$local = "http://127.0.0.1:8017"

# ----- processes -----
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
        Start-Sleep -Milliseconds 200
    }
    $false
}
function Epoch { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

# ----- the engine's debugging port -----
function Targets($port) {
    try { @(@(Invoke-RestMethod "http://127.0.0.1:$port/json/list" -TimeoutSec 3 -NoProxy) | ForEach-Object { $_ }) }
    catch { $Error.RemoveAt(0); @() }
}
# One connection to a page, kept open for the whole measurement (what is
# registered through it lasts as long as it does). Messages are read one
# at a time; what is not the answer waited for is kept in Heard.
function Open($url) {
    $socket = [System.Net.WebSockets.ClientWebSocket]::new()
    $limit = [System.Threading.CancellationTokenSource]::new(10000)
    [void]$socket.ConnectAsync([Uri]$url, $limit.Token).GetAwaiter().GetResult()
    @{ Socket = $socket; Buffer = [byte[]]::new(1048576); Part = [System.IO.MemoryStream]::new(); Task = $null; Id = 0; Heard = [System.Collections.Generic.List[string]]::new() }
}
function Close($s) { if ($s -and $s.Socket) { try { $s.Socket.Dispose() } catch { $Error.RemoveAt(0) } } }
# The next whole message within $ms, or $null. A read that is not done in
# time is kept for the next call (a cancelled read would end the socket).
function Next($s, $ms) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        if (-not $s.Task) { $s.Task = $s.Socket.ReceiveAsync([System.ArraySegment[byte]]::new($s.Buffer, 0, $s.Buffer.Length), [System.Threading.CancellationToken]::None) }
        $left = [int]([math]::Max(0, $ms - $clock.ElapsedMilliseconds))
        try { if (-not $s.Task.Wait($left)) { return $null } }
        catch { $Error.RemoveAt(0); $s.Task = $null; return $null }
        $got = $s.Task.Result
        $s.Task = $null
        $s.Part.Write($s.Buffer, 0, $got.Count)
        if ($got.EndOfMessage) {
            $text = [System.Text.Encoding]::UTF8.GetString($s.Part.ToArray())
            $s.Part.SetLength(0)
            return $text
        }
    }
}
# A call and its answer (parsed), within $ms.
function Call($s, $method, $params = @{}, $ms = 30000) {
    $s.Id++
    $id = $s.Id
    $out = [System.Text.Encoding]::UTF8.GetBytes((@{ id = $id; method = $method; params = $params } | ConvertTo-Json -Depth 8 -Compress))
    try { [void]$s.Socket.SendAsync([System.ArraySegment[byte]]::new($out, 0, $out.Length), [System.Net.WebSockets.WebSocketMessageType]::Text, $true, [System.Threading.CancellationToken]::None).GetAwaiter().GetResult() }
    catch { $Error.RemoveAt(0); return $null }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $answer = "{`"id`":$id,"
    while ($clock.ElapsedMilliseconds -lt $ms) {
        $text = Next $s ($ms - $clock.ElapsedMilliseconds)
        if ($null -eq $text) { break }
        if ($text.StartsWith($answer)) { return ($text | ConvertFrom-Json) }
        $s.Heard.Add($text)
    }
    $null
}
# Waits up to $ms for an event (by name) heard since Heard was emptied.
function Hear($s, $name, $ms) {
    $mark = "`"method`":`"$name`""
    foreach ($h in $s.Heard) { if ($h.Contains($mark)) { return $h } }
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $ms) {
        $text = Next $s ($ms - $clock.ElapsedMilliseconds)
        if ($null -eq $text) { break }
        $s.Heard.Add($text)
        if ($text.Contains($mark)) { return $text }
    }
    $null
}
# Everything heard for $ms more.
function Listen($s, $ms) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt $ms) {
        $text = Next $s ($ms - $clock.ElapsedMilliseconds)
        if ($null -eq $text) { break }
        $s.Heard.Add($text)
    }
}
# What a script says in the page (awaited if it is a promise), as text.
function Ask($s, $expression, $gesture = $false) {
    $answer = Call $s "Runtime.evaluate" @{ expression = $expression; returnByValue = $true; awaitPromise = $true; userGesture = [bool]$gesture } 20000
    if (-not $answer) { return "no answer" }
    if ($answer.error) { return "the engine refused: $($answer.error.message)" }
    if ($answer.result.exceptionDetails) { return "the page threw: $((("$($answer.result.exceptionDetails.exception.description)") -split "`n")[0])" }
    "$($answer.result.result.value)"
}

# At the start of every document: room for every request's timing (the
# engine keeps 250 by default), whether the page was shown from the
# back/forward cache, and when an element was last added or taken away.
$Early = @'
(function () {
  try { performance.setResourceTimingBufferSize(2000); } catch (e) {}
  window.__shows = [];
  addEventListener('pageshow', function (e) { window.__shows.push(e.persisted); });
  window.__change = 0;
  new MutationObserver(function () { window.__change = performance.now(); }).observe(document, { childList: true, subtree: true });
  window.__long = 0; window.__longs = 0;
  try { new PerformanceObserver(function (l) { l.getEntries().forEach(function (e) { window.__long += e.duration; window.__longs++; }); }).observe({ type: 'longtask' }); } catch (e) {}
  window.__frame = 0; window.__playing = 0;
  document.addEventListener('loadeddata', function () { if (!window.__frame) window.__frame = performance.now(); }, true);
  document.addEventListener('playing', function () { if (!window.__playing) window.__playing = performance.now(); }, true);
})();
'@
# The page's own numbers for its load, as one line of JSON.
$Timing = @'
new Promise(function (done) {
  var n = performance.getEntriesByType('navigation')[0] || {};
  var fcp = 0, lcp = 0;
  performance.getEntriesByType('paint').forEach(function (p) { if (p.name === 'first-contentful-paint') fcp = p.startTime; });
  try { new PerformanceObserver(function (l) { var e = l.getEntries(); if (e.length) lcp = e[e.length - 1].startTime; }).observe({ type: 'largest-contentful-paint', buffered: true }); } catch (e) {}
  setTimeout(function () {
    var res = performance.getEntriesByType('resource'), kb = 0, cached = 0;
    res.forEach(function (r) { kb += r.transferSize || 0; if (r.transferSize === 0 && r.decodedBodySize > 0) cached++; });
    var r = function (x) { return Math.round(x || 0); };
    // What held the first paint back: the requests the page waited for
    // before painting (render-blocking), the latest three by their end.
    var blocking = res.filter(function (x) { return x.renderBlockingStatus === 'blocking'; });
    blocking.sort(function (a, b) { return b.responseEnd - a.responseEnd; });
    var held = blocking.slice(0, 3).map(function (x) {
      var name = x.name.replace(/^https?:\/\/[^\/]+/, '').split('?')[0].slice(-40);
      return name + ' ' + r(x.startTime) + (x.workerStart ? ' w' + r(x.workerStart) : '') + ' ' + r(x.responseStart) + '-' + r(x.responseEnd) + (x.transferSize ? '' : ' c');
    }).join(', ');
    done(JSON.stringify({ type: n.type || '', ttfb: r(n.responseStart), fcp: r(fcp), lcp: r(lcp), dcl: r(n.domContentLoadedEventEnd), load: r(n.loadEventEnd),
      requests: res.length, cached: cached, kb: r(kb / 1024), doc: r((n.transferSize || 0) / 1024), at: location.href.slice(0, 70),
      long: r(window.__long), longs: window.__longs || 0, sw: !!(navigator.serviceWorker && navigator.serviceWorker.controller), docWorker: r(n.workerStart),
      blocking: blocking.length, held: held }));
  }, 300);
})
'@

# ----- 1. Back -----
function BackLocal($s, $name) {
    [void](Call $s "Page.navigate" @{ url = "$local/bf-a.html" })
    [void](Hear $s "Page.loadEventFired" 15000)
    Start-Sleep -Milliseconds 500
    $s.Heard.Clear()
    [void](Ask $s "document.querySelector('a').click(), 'clicked'" $true)
    [void](Hear $s "Page.loadEventFired" 15000)
    Start-Sleep -Milliseconds 500
    $s.Heard.Clear()
    [void](Ask $s "sessionStorage.setItem('back-asked', Date.now()), history.back(), 'back'" $true)
    [void](WaitFor 10 { (Ask $s "location.pathname") -eq "/bf-a.html" -and (Ask $s "String(window.__backMs !== undefined)") -eq "true" })
    Listen $s 1500
    $shows = Ask $s "JSON.stringify(window.__shown || null)"
    $ms = Ask $s "String(window.__backMs)"
    $why = Reasons $s
    $whole = $shows -like "*true]"
    Say "  Back to a page of this machine: from the back/forward cache: $whole; took $ms ms; shown: $shows$(if (-not $whole) { "; why not: $why" })"
    $script:backs += [pscustomobject]@{ Browser = $name; Where = "local"; Cache = $whole; Ms = $ms; Why = $(if ($whole) { "" } else { $why }) }
}
# Back from another site: this machine's page, GitHub, Back.
function BackCross($s, $name) {
    [void](Call $s "Page.navigate" @{ url = "$local/bf-a.html" })
    [void](Hear $s "Page.loadEventFired" 15000)
    Start-Sleep -Milliseconds 500
    [void](Call $s "Page.navigate" @{ url = "https://github.com/MicrosoftEdge/WebView2Feedback" })
    [void](Hear $s "Page.loadEventFired" 30000)
    Start-Sleep -Milliseconds 800
    $s.Heard.Clear()
    $asked = Epoch
    [void](Ask $s "history.back(), 'back'" $true)
    [void](WaitFor 15 { (Ask $s "location.pathname") -eq "/bf-a.html" -and (Ask $s "document.readyState") -eq "complete" })
    $done = Epoch
    Listen $s 1500
    $shows = Ask $s "JSON.stringify(window.__shows || null)"
    $whole = $shows -like "*true]"
    $why = Reasons $s
    Say "  Back from another site (this machine's page, GitHub, Back): from the back/forward cache: $whole; about $($done - $asked) ms by this script's clock; shown: $shows$(if (-not $whole) { "; why not: $why" })"
    $script:backs += [pscustomobject]@{ Browser = $name; Where = "cross-site"; Cache = $whole; Ms = $done - $asked; Why = $(if ($whole) { "" } else { $why }) }
}
# The engine's reasons for not keeping the page, from what was heard.
function Reasons($s) {
    $said = @()
    foreach ($h in $s.Heard) {
        if (-not $h.Contains('"method":"Page.backForwardCacheNotUsed"')) { continue }
        $note = $h | ConvertFrom-Json
        foreach ($r in @($note.params.notRestoredExplanations)) { $said += "$($r.reason) ($($r.type))" }
    }
    if ($said.Count -eq 0) { return "none said" }
    ($said | Select-Object -Unique) -join ", "
}
function BackWiki($s, $name) {
    $here = "/wiki/Vi%E1%BB%87t_Nam"
    [void](Call $s "Page.navigate" @{ url = "https://vi.wikipedia.org$here" })
    [void](Hear $s "Page.loadEventFired" 30000)
    Start-Sleep -Seconds 1
    $s.Heard.Clear()
    $went = Ask $s "(function () { var a = Array.prototype.find.call(document.querySelectorAll('#mw-content-text p a[href^=`"/wiki/`"]'), function (a) { return a.getAttribute('href').indexOf(':') < 0 && a.getClientRects().length; }); if (!a) return 'no link'; a.click(); return a.getAttribute('href'); })()" $true
    [void](Hear $s "Page.loadEventFired" 30000)
    Start-Sleep -Seconds 1
    $s.Heard.Clear()
    $asked = Epoch
    [void](Ask $s "history.back(), 'back'" $true)
    [void](WaitFor 20 { (Ask $s "location.pathname") -eq $here -and (Ask $s "document.readyState") -eq "complete" })
    $done = Epoch
    Listen $s 1500
    $shows = Ask $s "JSON.stringify(window.__shows || null)"
    $whole = $shows -like "*true]"
    $why = Reasons $s
    Say "  Back on Wikipedia (Viet Nam, $went, Back): from the back/forward cache: $whole; about $($done - $asked) ms by this script's clock (it asks every 200 ms); shown: $shows$(if (-not $whole) { "; why not: $why" })"
    $script:backs += [pscustomobject]@{ Browser = $name; Where = "wikipedia"; Cache = $whole; Ms = $done - $asked; Why = $(if ($whole) { "" } else { $why }) }
}

# ----- 2. loads -----
function Load($s, $name, $round, $url) {
    $s.Heard.Clear()
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $went = Call $s "Page.navigate" @{ url = $url } 30000
    $loaded = Hear $s "Page.loadEventFired" 30000
    $wall = $clock.ElapsedMilliseconds
    if ($went -and $went.result.errorText) { Say ("  round {0} {1}: the engine could not: {2}" -f $round, $url, $went.result.errorText); return }
    if (-not $loaded) { $wall = -1 }
    Start-Sleep -Milliseconds 1500
    $said = Ask $s $Timing
    if (-not $said.StartsWith("{")) { Say ("  round {0} {1}: {2}" -f $round, $url, $said); return }
    $t = $said | ConvertFrom-Json
    $site = ([Uri]$url).Host
    Say ("  round {0,-5} {1,-18} first byte {2,5} first paint {3,5} largest {4,5} DOM ready {5,5} load {6,5} | call to load {7,5} ms | {8} requests, {9} from the cache, {10} KB ({11})" -f $round, $site, $t.ttfb, $t.fcp, $t.lcp, $t.dcl, $t.load, $wall, $t.requests, $t.cached, $t.kb, $t.at)
    Say ("        long tasks {0} ms in {1}; under a service worker: {2}{3}; {4} requests held the first paint, the last: {5}" -f $t.long, $t.longs, $t.sw, $(if ($t.docWorker) { " (the document through it from $($t.docWorker) ms)" }), $t.blocking, $t.held)
    Add-Content -Path $csv -Value ("{0},{1},{2},{3},{4},{5},{6},{7},{8},{9},{10},{11},{12},{13},{14},{15},{16},{17}" -f $name, $round, $site, $t.type, $t.ttfb, $t.fcp, $t.lcp, $t.dcl, $t.load, $wall, $t.requests, $t.cached, $t.kb, $t.doc, $t.long, $t.longs, $t.sw, $t.blocking) -Encoding utf8
    $script:loads += [pscustomobject]@{ Browser = $name; Round = $round; Site = $site; Ttfb = $t.ttfb; Fcp = $t.fcp; Lcp = $t.lcp; Dcl = $t.dcl; Load = $t.load; Wall = $wall; Requests = $t.requests; Cached = $t.cached; Kb = $t.kb; Long = $t.long; Sw = $t.sw }
}

# ----- 3. again and again -----
function Again($s, $name, $url) {
    for ($n = 1; $n -le $Repeat; $n++) {
        [void](Call $s "Page.navigate" @{ url = "$local/bf-b.html" })
        [void](Hear $s "Page.loadEventFired" 15000)
        Start-Sleep -Milliseconds 700
        Load $s $name "again" $url
    }
}

# What the browser takes after all that: every process's private working
# set (Task Manager's "memory"), added up.
function Memory($name, $rootId, $folder) {
    $sizes = @{}
    foreach ($row in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -ErrorAction Ignore)) { $sizes[[int]$row.IDProcess] = [double]$row.WorkingSetPrivate }
    $family = @(Family $rootId $folder)
    $sum = 0.0; $renderers = 0
    foreach ($p in $family) {
        if ($sizes.ContainsKey([int]$p.ProcessId)) { $sum += $sizes[[int]$p.ProcessId] }
        if ($p.CommandLine -match '--type=renderer') { $renderers++ }
    }
    $mb = [math]::Round($sum / 1MB, 1)
    Say "  memory after the loads: $mb MB in $($family.Count) processes ($renderers renderers)"
    $script:memory += [pscustomobject]@{ Browser = $name; MB = $mb; Processes = $family.Count; Renderers = $renderers }
}

# ----- 4. a pinned page of the site in front (D-200) -----
# When the page in front ($s) is at $want and has stood still for half a
# second: the time of its last change since $from (ms since 1970), or a
# line saying why not, within $seconds.
function StillAt($s, $want, $from, $seconds) {
    $look = "(function () { var w = new URL('$want'), h = new URL(location.href); if (h.origin + h.pathname + h.search !== w.origin + w.pathname + w.search) return 'at ' + location.href.slice(0, 60); if (document.readyState !== 'complete') return 'loading'; var quiet = performance.now() - window.__change; if (!window.__change || quiet < 500) return 'changing'; return String(Math.round(performance.timeOrigin + window.__change - $from)); })()"
    $said = ""
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        $said = Ask $s $look
        if ($said -match '^-?[0-9]+$') { return [long]$said }
        Start-Sleep -Milliseconds 150
    }
    "not still within $seconds s ($said)"
}
# Which link of the page pin-link.js would press, and what kind of site it is.
$LinkLook = "(function (address) { var w = new URL(address); var site = [window.Turbo ? 'Turbo' : '', window.Turbolinks ? 'Turbolinks' : '', document.querySelector('turbo-frame') ? 'turbo-frame' : '', document.querySelector('[data-pjax]') ? 'pjax' : ''].filter(Boolean).join('+') || 'plain'; var a = Array.prototype.find.call(document.links, function (a) { try { var t = new URL(a.href); return t.origin === w.origin && !t.hash && t.search === w.search && t.pathname === w.pathname && a.getClientRects().length; } catch (e) { return false; } }); if (!a) return site + '; no link'; var marks = Array.prototype.filter.call(a.attributes, function (x) { return /^(data-turbo|data-pjax|data-hotkey|id|target)/.test(x.name); }).map(function (x) { return x.name + '=' + x.value.slice(0, 30); }).join(' '); return site + '; link: ' + (a.textContent || '').trim().slice(0, 20) + ' [' + marks + ']'; })"
function Pinned($s, $name, $label, $from, $pin) {
    [void](Call $s "Page.navigate" @{ url = $from })
    [void](Hear $s "Page.loadEventFired" 30000)
    [void](StillAt $s $from (Epoch) 10)
    Say "  ${label}: the page in front: $(Ask $s "($LinkLook)('$pin')")"
    foreach ($way in @("load", "link", "load", "link")) {
        [void](Call $s "Page.navigate" @{ url = $from })
        [void](Hear $s "Page.loadEventFired" 30000)
        [void](StillAt $s $from (Epoch) 10)
        $s.Heard.Clear()
        $began = Epoch
        if ($way -eq "load") {
            [void](Call $s "Page.navigate" @{ url = $pin })
            $how = "loaded"
        } else {
            $how = Ask $s "($pinLinkJs)('$pin')"
        }
        $took = StillAt $s $pin $began 20
        Say ("  {0}: {1,-4} -> {2}: still after {3} ms" -f $label, $way, $how, $took)
        $script:pins += [pscustomobject]@{ Browser = $name; Site = $label; Way = $way; How = $how; Ms = $(if ($took -is [long]) { $took } else { "" }) }
    }
}

# ----- 5. a video (the owner: videos should start at once) -----
# YouTube's watch page, -Watches times, each from this machine's page: the
# times from the start of the navigation (the document's own clock) to the
# video's first frame ("loadeddata") and to its playing. A video the
# browser does not start by itself (its autoplay rule) is started as a
# click would, once it is in the page; the table says so.
$VideoNow = @'
(function () {
  var v = document.querySelector('#movie_player video') || document.querySelector('video');
  var p = document.querySelector('#movie_player');
  var ad = !!(p && (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting')));
  return JSON.stringify({ video: !!v, paused: v ? v.paused : true, frame: Math.round(window.__frame || 0), playing: Math.round(window.__playing || 0), ad: ad,
    robot: !!document.querySelector('#movie_player .ytp-error, yt-playability-error-supported-renderers'), at: location.pathname });
})()
'@
$VideoStart = "(function () { var v = document.querySelector('#movie_player video') || document.querySelector('video'); if (!v) return 'none'; v.muted = true; var p = v.play(); return p && p.then ? p.then(function () { return 'started'; }, function (e) { return e.name; }) : 'started'; })()"
function Video($s, $name) {
    for ($n = 1; $n -le $Watches; $n++) {
        [void](Call $s "Page.navigate" @{ url = "$local/bf-b.html" })
        [void](Hear $s "Page.loadEventFired" 15000)
        Start-Sleep -Milliseconds 700
        $s.Heard.Clear()
        [void](Call $s "Page.navigate" @{ url = $Watch })
        $pressed = ""
        $state = $null
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 25000) {
            Start-Sleep -Milliseconds 150
            $said = Ask $s $VideoNow
            if (-not $said.StartsWith("{")) { continue }
            $state = $said | ConvertFrom-Json
            if ($state.playing -gt 0 -or $state.robot) { break }
            if ($state.video -and $state.paused -and -not $pressed -and $clock.ElapsedMilliseconds -gt 5000) { $pressed = Ask $s $VideoStart $true }
        }
        if (-not $state) { Say "  video ${n}: no answer from the page"; continue }
        Say ("  video {0}: first frame {1} ms, playing {2} ms{3}{4}{5} ({6})" -f $n, $state.frame, $state.playing, $(if ($state.ad) { ", an advertisement" }), $(if ($pressed) { ", started by a click: $pressed" }), $(if ($state.robot) { ", YouTube refused (robot check or error)" }), $state.at)
        $script:videos += [pscustomobject]@{ Browser = $name; Frame = $(if ($state.frame -gt 0) { $state.frame } else { "" }); Playing = $(if ($state.playing -gt 0) { $state.playing } else { "" }); Ad = $state.ad; Clicked = [bool]$pressed; Refused = $state.robot }
    }
}

# ----- one browser -----
$script:loads = @(); $script:backs = @(); $script:pins = @(); $script:memory = @(); $script:videos = @(); $script:page = $null
function Run($name, $port, $at) {
    $kind = ($name -split "\+")[0]
    $withExtra = $name.EndsWith("+x")
    $folder = Join-Path $env:RUNNER_TEMP ("l-" + $kind + "-" + [guid]::NewGuid().ToString("N").Substring(0, 6))
    New-Item -ItemType Directory -Force $folder | Out-Null
    $told = $false
    $start = "$local/bf-b.html"
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    switch ($kind) {
        "skanpro" {
            $exe = $skanpro
            $switches = "--remote-debugging-port=$port$(if ($withExtra) { " $Extra" })"
            $arguments = @("--data-dir", "`"$folder`"", "--window-size", "1000x660", "--no-updates", "--trace", "`"$(Join-Path $PWD "out\load-$at-$($name -replace '\+', '-').trace")`"", $start)
            $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $switches
            if ($admin) {
                if (-not (Test-Path $EnginePolicy)) { New-Item -Path $EnginePolicy -Force | Out-Null }
                New-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -Value $switches -PropertyType String -Force | Out-Null
                $told = $true
            }
        }
        { $_ -in @("bare", "filter", "pagefilter", "parts") } {
            $exe = $bareExe
            $arguments = @("--data-dir", "`"$folder`"", "--size", "984x600", "--port", "$port")
            if ($kind -eq "filter") { $arguments += "--filter" }
            if ($kind -eq "pagefilter") { $arguments += "--filter-pages" }
            if ($kind -eq "parts") { $arguments += @("--extensions", "--script", "`"$pageScriptPath`"", "--filter") }
            $arguments += $start
            if ($withExtra) { $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $Extra }
        }
        "edge" {
            $exe = $edge
            $arguments = @("--remote-debugging-port=$port", "--user-data-dir=`"$folder`"", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--window-position=0,0", "--window-size=1016,740")
            if ($withExtra) { $arguments += $Extra }
            $arguments += $start
        }
        default { Say "${name}: not a browser this knows"; return }
    }
    if (-not $exe) { Say "$name skipped: not on this machine"; return }
    Say ""
    Say "$name (port $port)"
    Clear-DnsClientCache -ErrorAction Ignore
    $launched = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -RedirectStandardError "out\load-$at-$($kind).stderr.txt" -RedirectStandardOutput "out\load-$at-$($kind).stdout.txt"
    $up = WaitFor 30 { @(Targets $port | Where-Object { $_.type -eq "page" -and $_.url -like "$local/*" }).Count -gt 0 }
    Remove-Item Env:\WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction Ignore
    if ($told) { Remove-ItemProperty -Path $EnginePolicy -Name "skanpro.exe" -ErrorAction Ignore }
    $engine = Family $launched.Id $folder | Where-Object { $_.CommandLine -and $_.CommandLine -notmatch '--type=' -and $_.Name -like "msedge*" } | Select-Object -First 1
    if ($engine) { Say "  the engine's switches: $(@([regex]::Matches($engine.CommandLine, '--(enable|disable)-features=[^ ]+') | ForEach-Object { $_.Value }) -join ' ')" }
    if (-not $up) {
        Say "  no page through the port; the engine lists: $(@(Targets $port | ForEach-Object { $_.url }) -join ', ')"
        Stop-Family $launched.Id $folder
        return
    }
    $page = $null
    [void](WaitFor 10 {
        $script:page = Targets $port | Where-Object { $_.type -eq "page" -and $_.url -like "$local/*" -and $_.webSocketDebuggerUrl } | Select-Object -First 1
        $null -ne $script:page
    })
    $page = $script:page
    if (-not $page) {
        Say "  no page to connect to (still running: $(-not $launched.HasExited)); the engine lists: $(@(Targets $port | ForEach-Object { "$($_.type) $($_.url) socket=$([bool]$_.webSocketDebuggerUrl)" }) -join '; ')"
        Stop-Family $launched.Id $folder
        return
    }
    $s = $null
    try {
        $s = Open $page.webSocketDebuggerUrl
        [void](Call $s "Page.enable")
        [void](Call $s "Page.addScriptToEvaluateOnNewDocument" @{ source = $Early })
        $againSites = @("https://www.youtube.com/", "https://github.com/MicrosoftEdge/WebView2Feedback")
        if (Part "back") {
            BackLocal $s $name
            BackLocal $s $name
            BackCross $s $name
        }
        if (Part "loads") {
            for ($round = 1; $round -le $Rounds; $round++) {
                if ($round -eq $Rounds -and $Rounds -ge 3) {
                    [void](Call $s "Network.clearBrowserCache")
                    Say "  (round ${round}: the cache emptied, connections kept)"
                }
                foreach ($url in $siteList) { Load $s $name $round $url }
            }
        } elseif (Part "again") {
            # Seen once before, as the rounds would have it.
            foreach ($url in $againSites) { Load $s $name "warm" $url }
        }
        if (Part "again") { foreach ($url in $againSites) { Again $s $name $url } }
        if (Part "memory") {
            Start-Sleep -Seconds 3
            Memory $name $launched.Id $folder
        }
        if (Part "pinned") {
            Pinned $s $name "youtube" "https://www.youtube.com/@YouTube" "https://www.youtube.com/"
            Pinned $s $name "github" "https://github.com/MicrosoftEdge/WebView2Feedback/issues" "https://github.com/MicrosoftEdge/WebView2Feedback"
            Pinned $s $name "wikipedia" "https://vi.wikipedia.org/wiki/H%C3%A0_N%E1%BB%99i" "https://vi.wikipedia.org/wiki/Trang_Ch%C3%ADnh"
        }
        if ((Part "video") -and $Watches -gt 0) { Video $s $name }
    } catch {
        Say "  stopped: $($_.Exception.Message)"
        $Error.RemoveAt(0)
    } finally {
        Close $s
    }
    Stop-Family $launched.Id $folder
    Remove-Item -Recurse -Force $folder -ErrorAction Ignore
}

$port = 9500
foreach ($name in @($Browsers -split "," | ForEach-Object { $_.Trim() } | Where-Object { $_ })) {
    $port++
    Run $name $port ($port - 9500)
}
Stop-Process -Id $www.Id -Force -ErrorAction Ignore

# ----- what it comes to -----
function Median($values) {
    $sorted = @($values | Where-Object { $null -ne $_ -and "$_" -ne "" -and [double]$_ -ge 0 } | ForEach-Object { [double]$_ } | Sort-Object)
    if ($sorted.Count -eq 0) { return "" }
    if ($sorted.Count % 2) { return $sorted[[int][math]::Floor($sorted.Count / 2)] }
    [math]::Round(($sorted[$sorted.Count / 2 - 1] + $sorted[$sorted.Count / 2]) / 2)
}
Say ""
Say "Back:"
Say (($script:backs | Format-Table -AutoSize -Wrap | Out-String).TrimEnd())
Say ""
Say "Loads, medians over the sites (ms; round 1 is the first visit, the last round after the cache was emptied):"
$table = foreach ($group in ($script:loads | Where-Object { $_.Round -ne "again" } | Group-Object Browser, Round)) {
    $first = $group.Group[0]
    [pscustomobject]@{
        Browser = $first.Browser; Round = $first.Round; Sites = $group.Count
        FirstByte = Median ($group.Group | ForEach-Object { $_.Ttfb }); FirstPaint = Median ($group.Group | ForEach-Object { $_.Fcp })
        Largest = Median ($group.Group | ForEach-Object { $_.Lcp }); Load = Median ($group.Group | ForEach-Object { $_.Load })
        CallToLoad = Median ($group.Group | ForEach-Object { $_.Wall }); Requests = Median ($group.Group | ForEach-Object { $_.Requests }); KB = Median ($group.Group | ForEach-Object { $_.Kb })
    }
}
Say (($table | Sort-Object Round, Browser | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "Loads by site, the warm rounds (2 to $([math]::Max(2, $Rounds - 1))), medians (ms):"
$bySite = foreach ($group in ($script:loads | Where-Object { $_.Round -ne "again" -and [int]$_.Round -ge 2 -and ([int]$_.Round -lt $Rounds -or $Rounds -lt 3) } | Group-Object Site, Browser)) {
    $first = $group.Group[0]
    [pscustomobject]@{
        Site = $first.Site; Browser = $first.Browser
        FirstByte = Median ($group.Group | ForEach-Object { $_.Ttfb }); FirstPaint = Median ($group.Group | ForEach-Object { $_.Fcp }); Largest = Median ($group.Group | ForEach-Object { $_.Lcp })
        Load = Median ($group.Group | ForEach-Object { $_.Load }); Requests = Median ($group.Group | ForEach-Object { $_.Requests }); Cached = Median ($group.Group | ForEach-Object { $_.Cached })
    }
}
Say (($bySite | Sort-Object Site, Browser | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "Again and again ($Repeat times each, from a page of another site): medians, and every value (ms):"
$againTable = foreach ($group in ($script:loads | Where-Object { $_.Round -eq "again" } | Group-Object Site, Browser)) {
    $first = $group.Group[0]
    [pscustomobject]@{
        Site = $first.Site; Browser = $first.Browser; Loads = $group.Count
        FirstPaint = Median ($group.Group | ForEach-Object { $_.Fcp }); Largest = Median ($group.Group | ForEach-Object { $_.Lcp })
        DomReady = Median ($group.Group | ForEach-Object { $_.Dcl }); Load = Median ($group.Group | ForEach-Object { $_.Load })
        LongTasks = Median ($group.Group | ForEach-Object { $_.Long }); UnderSW = @($group.Group | Where-Object { $_.Sw }).Count
        Paints = (@($group.Group | ForEach-Object { $_.Fcp }) -join " ")
    }
}
Say (($againTable | Sort-Object Site, Browser | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "Memory after the loads (MB, private working set of every process):"
Say (($script:memory | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "A pinned page of the site in front: loading its address beside the page's own link (ms until the page stands still, medians):"
$pinTable = foreach ($group in ($script:pins | Group-Object Site, Browser)) {
    $first = $group.Group[0]
    [pscustomobject]@{
        Site = $first.Site; Browser = $first.Browser
        Load = Median ($group.Group | Where-Object { $_.Way -eq "load" } | ForEach-Object { $_.Ms })
        Link = Median ($group.Group | Where-Object { $_.Way -eq "link" } | ForEach-Object { $_.Ms })
        LinkSaid = (@($group.Group | Where-Object { $_.Way -eq "link" } | ForEach-Object { $_.How } | Select-Object -Unique) -join "/")
    }
}
Say (($pinTable | Sort-Object Site, Browser | Format-Table -AutoSize | Out-String).TrimEnd())
Say ""
Say "A video ($Watch, $Watches times each from this machine's page): ms from the start of the navigation, medians, and every value:"
$videoTable = foreach ($group in ($script:videos | Group-Object Browser)) {
    [pscustomobject]@{
        Browser = $group.Name; Watched = $group.Count
        FirstFrame = Median ($group.Group | ForEach-Object { $_.Frame }); Playing = Median ($group.Group | ForEach-Object { $_.Playing })
        Frames = (@($group.Group | ForEach-Object { $_.Frame }) -join " "); Plays = (@($group.Group | ForEach-Object { $_.Playing }) -join " ")
        Ads = @($group.Group | Where-Object { $_.Ad }).Count; Clicked = @($group.Group | Where-Object { $_.Clicked }).Count; Refused = @($group.Group | Where-Object { $_.Refused }).Count
    }
}
Say (($videoTable | Sort-Object Browser | Format-Table -AutoSize | Out-String).TrimEnd())
