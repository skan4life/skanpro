# How much memory browsers take for the same pages, on the hosted Windows
# machine: SKANPro (WebView2, the engine of Edge), Microsoft Edge, Google
# Chrome and Servo (the engine written in Rust). The owner asked whether
# WebView2 is the right engine; this is the measurement behind the answer.
#
# What Task Manager shows as "Memory" is each process's private working
# set. A browser's figure here is the same, summed over every process it
# runs: the one started, everything below it, and anything else whose
# command line names the browser's profile folder.
#
# Each browser gets a profile of its own in a fresh folder, the same window
# size, and the same pages:
#   idle     its own start page (SKANPro's new tab page, Chrome's and Edge's,
#            about:blank in Servo)
#   five     five real pages as five tabs; measured as opened, then again
#            after each tab has been shown once (SKANPro loads a background
#            tab only when it is first shown)
#   youtube  one YouTube video
# Servo opens one page per start, so it gets idle, one article and YouTube.
#
# Never fails the job. Writes out\memory.log (what happened, a table at the
# end), out\memory.csv (a row per process per sample) and a picture of each
# window, so that "it loaded" is seen and not assumed.
param(
    [string]$Program = "program\skanpro.exe",
    [string]$Servo = "",
    [int]$Settle = 45,
    [int]$Rounds = 1
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force out | Out-Null
$log = Join-Path $PWD "out\memory.log"
$csv = Join-Path $PWD "out\memory.csv"
Set-Content -Path $log -Value "" -Encoding utf8
Set-Content -Path $csv -Value "browser,scenario,round,moment,sample,process,pid,kind,private_ws_mb,ws_mb" -Encoding utf8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path (Join-Path $PSScriptRoot "native.cs")
function Say($text) { Add-Content -Path $log -Value $text -Encoding utf8; Write-Host $text }

$Pages = @(
    "https://en.wikipedia.org/wiki/Web_browser",
    "https://github.com/servo/servo",
    "https://vnexpress.net/",
    "https://www.bbc.com/news",
    "https://developer.mozilla.org/en-US/docs/Web/JavaScript"
)
$Video = "https://www.youtube.com/watch?v=jNQXAC9IVRw"
$Article = $Pages[0]
$Width = 1280; $Height = 800

$chrome = @("$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$skanpro = (Resolve-Path $Program).Path

Say "machine: $((Get-CimInstance Win32_OperatingSystem).Caption) $((Get-CimInstance Win32_OperatingSystem).Version), $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)) GB, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
Say "skanpro: $skanpro"
if ($chrome) { Say "chrome: $((Get-Item $chrome).VersionInfo.ProductVersion)" } else { Say "chrome: not on this machine" }
if ($edge) { Say "edge: $((Get-Item $edge).VersionInfo.ProductVersion)" } else { Say "edge: not on this machine" }
foreach ($key in @("HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")) {
    $pv = (Get-ItemProperty -Path $key -ErrorAction Ignore).pv
    if ($pv) { Say "webview2 runtime: $pv"; break }
}
if ($Servo -and (Test-Path $Servo)) {
    $help = & $Servo --help 2>&1 | Out-String
    Set-Content -Path "out\servo-help.txt" -Value $help -Encoding utf8
    $version = & $Servo --version 2>&1 | Out-String
    Say "servo: $($version.Trim()) ($Servo)"
} else {
    Say "servo: not fetched"
    $Servo = ""
}

# ----- processes -----
# Every process of one browser: the one started, what runs below it, and
# whatever names its profile folder (Chrome and Edge hand work to processes
# that carry the folder on their command line).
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
    "main"
}
# Private working set and working set of every process, in bytes.
function Sizes {
    $sizes = @{}
    foreach ($row in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -ErrorAction Ignore)) {
        $sizes[[int]$row.IDProcess] = @([double]$row.WorkingSetPrivate, [double]$row.WorkingSet)
    }
    $sizes
}
$script:totals = @()
function Sample($browser, $scenario, $round, $moment, $rootId, $folder) {
    $values = @()
    for ($s = 1; $s -le 3; $s++) {
        $family = Family $rootId $folder
        $sizes = Sizes
        $sum = 0.0; $count = 0
        foreach ($p in $family) {
            $size = $sizes[[int]$p.ProcessId]
            if (-not $size) { continue }
            $mb = [math]::Round($size[0] / 1MB, 1); $ws = [math]::Round($size[1] / 1MB, 1)
            $sum += $size[0]; $count++
            Add-Content -Path $csv -Value ("{0},{1},{2},{3},{4},{5},{6},{7},{8},{9}" -f $browser, $scenario, $round, $moment, $s, $p.Name, $p.ProcessId, (Kind $p.CommandLine), $mb, $ws) -Encoding utf8
        }
        $values += [math]::Round($sum / 1MB, 1)
        Say ("  {0} {1} {2} sample {3}: {4} MB in {5} processes" -f $browser, $scenario, $moment, $s, [math]::Round($sum / 1MB, 1), $count)
        if ($s -lt 3) { Start-Sleep -Seconds 5 }
    }
    $median = ($values | Sort-Object)[1]
    $script:totals += [pscustomobject]@{ Browser = $browser; Scenario = "$scenario ($moment)"; Round = $round; MB = $median; Processes = @(Family $rootId $folder).Count }
}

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
# Show each tab once (Ctrl+Tab), then go back to the first (Ctrl+1).
function VisitTabs($h, $count) {
    [void][Native]::SetForegroundWindow($h)
    Start-Sleep -Milliseconds 500
    $front = [Native]::GetForegroundWindow() -eq $h
    Say "  showing each tab once (window in front: $front)"
    for ($i = 1; $i -lt $count; $i++) {
        [Native]::Press([byte[]]@(0x11), 0x09)
        Start-Sleep -Seconds 8
    }
    [Native]::Press([byte[]]@(0x11), 0x31)
}

function Stop-Family($rootId, $folder) {
    $family = Family $rootId $folder
    Stop-Process -Id $rootId -Force -ErrorAction Ignore
    Start-Sleep -Seconds 3
    foreach ($p in $family) { Stop-Process -Id $p.ProcessId -Force -ErrorAction Ignore }
    Start-Sleep -Seconds 2
}

# One start of one browser on one scenario.
function Run($browser, $scenario, $round, $urls, $visit) {
    $folder = Join-Path $env:RUNNER_TEMP ("m-" + $browser + "-" + $scenario + "-" + $round + "-" + [guid]::NewGuid().ToString("N").Substring(0, 6))
    New-Item -ItemType Directory -Force $folder | Out-Null
    switch -Wildcard ($browser) {
        "skanpro*" {
            if ($browser -eq "skanpro-shield-off") {
                Set-Content -Path (Join-Path $folder "settings.json") -Value '{"shield":{"enabled":false}}' -Encoding ascii
            }
            $exe = $skanpro
            $arguments = @("--data-dir", "`"$folder`"", "--window-size", "${Width}x${Height}", "--no-updates") + $urls
        }
        "chrome" {
            $exe = $chrome
            $arguments = @("--user-data-dir=`"$folder`"", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--mute-audio", "--window-position=0,0", "--window-size=$Width,$Height") + $urls
        }
        "edge" {
            $exe = $edge
            $arguments = @("--user-data-dir=`"$folder`"", "--no-first-run", "--no-default-browser-check", "--disable-sync", "--mute-audio", "--window-position=0,0", "--window-size=$Width,$Height") + $urls
        }
        "servo" {
            $exe = $Servo
            $arguments = @("--window-size", "${Width}x${Height}") + $urls
        }
    }
    if (-not $exe) { Say "$browser $scenario skipped: not on this machine"; return }
    Say "$browser $scenario round $round"
    $started = Get-Date
    $p = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -RedirectStandardError "out\$browser-$scenario-$round.stderr.txt" -RedirectStandardOutput "out\$browser-$scenario-$round.stdout.txt"
    $h = MainWindow $p.Id $folder
    Say ("  window after {0:n1} s" -f ((Get-Date) - $started).TotalSeconds)
    Start-Sleep -Seconds $Settle
    if ($p.HasExited -and @(Family $p.Id $folder).Count -eq 0) {
        Say "  $browser is gone (exit code $($p.ExitCode))"
        $script:totals += [pscustomobject]@{ Browser = $browser; Scenario = $scenario; Round = $round; MB = "gone"; Processes = 0 }
        return
    }
    Shot $h "$browser-$scenario-$round"
    if ($visit) {
        Sample $browser $scenario $round "as opened" $p.Id $folder
        VisitTabs $h $urls.Count
        Start-Sleep -Seconds 20
        Shot $h "$browser-$scenario-$round-visited"
        Sample $browser $scenario $round "each tab shown" $p.Id $folder
    } else {
        Sample $browser $scenario $round "settled" $p.Id $folder
    }
    Stop-Family $p.Id $folder
    Remove-Item -Recurse -Force $folder -ErrorAction Ignore
}

for ($round = 1; $round -le $Rounds; $round++) {
    foreach ($browser in @("skanpro", "edge", "chrome")) {
        Run $browser "idle" $round @() $false
        Run $browser "five" $round $Pages $true
        Run $browser "youtube" $round @($Video) $false
    }
    Run "skanpro-shield-off" "five" $round $Pages $true
    if ($Servo) {
        Run "servo" "idle" $round @("about:blank") $false
        Run "servo" "article" $round @($Article) $false
        Run "servo" "youtube" $round @($Video) $false
    }
}

Say ""
Say "Private working set (what Task Manager shows), median of three samples:"
Say (($script:totals | Format-Table -AutoSize | Out-String).TrimEnd())
