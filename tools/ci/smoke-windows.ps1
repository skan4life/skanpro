# Launch the freshly built app on the CI Windows machine, take screenshots,
# record memory use, collect logs. Never fails the job: the outcome is read
# from out\run.log and the screenshots.
New-Item -ItemType Directory -Force out | Out-Null
$exe = "target\release\skanpro.exe"
Copy-Item $exe out\
Get-ChildItem target\release -Filter *.dll | Copy-Item -Destination out\
$data = Join-Path $PWD "ci-data"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

function Shot($name) {
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try { $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); $bmp.Save("out\$name.png") }
    catch { "screenshot $name failed: $_" | Out-File out\run.log -Append }
}

function Memory($label) {
    $label | Out-File out\run.log -Append
    Get-Process | Where-Object { $_.ProcessName -match "skanpro|msedgewebview2" } |
        Select-Object ProcessName, Id, @{n="WS_MB";e={[math]::Round($_.WorkingSet64/1MB,1)}}, @{n="Private_MB";e={[math]::Round($_.PrivateMemorySize64/1MB,1)}} |
        Format-Table | Out-File out\run.log -Append
}

# 1. A fresh profile: the new tab page.
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $exe -ArgumentList "--data-dir", $data, "--window-size", "1000x680" -PassThru -RedirectStandardError out\stderr.log -RedirectStandardOutput out\stdout.log
$null = $p.WaitForInputIdle(15000)
"window ready after $($sw.ElapsedMilliseconds) ms" | Out-File out\run.log -Append
Start-Sleep -Seconds 8
Shot "1-newtab"
if ($p.HasExited) { "EXITED EARLY code $($p.ExitCode)" | Out-File out\run.log -Append } else { "alive after start" | Out-File out\run.log -Append }
Memory "memory, new tab page only:"
if (-not $p.HasExited) { $null = $p.CloseMainWindow(); Start-Sleep -Seconds 2 }
if (-not $p.HasExited) { "did not close on request" | Out-File out\run.log -Append; Stop-Process -Id $p.Id -Force }

# 2. Second start with an address: the session comes back, plus one tab.
$p = Start-Process -FilePath $exe -ArgumentList "--data-dir", $data, "--window-size", "1000x680", "https://example.com" -PassThru -RedirectStandardError out\stderr2.log -RedirectStandardOutput out\stdout2.log
Start-Sleep -Seconds 12
Shot "2-page"
if ($p.HasExited) { "EXITED EARLY (2) code $($p.ExitCode)" | Out-File out\run.log -Append } else { "alive after second start" | Out-File out\run.log -Append }
Memory "memory, new tab page + example.com:"
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue | Select-Object pv | Out-File out\run.log -Append
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
Get-ChildItem $data -ErrorAction SilentlyContinue | Select-Object Name, Length | Format-Table | Out-File out\run.log -Append
exit 0
