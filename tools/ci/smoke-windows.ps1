# Launch the freshly built app on the CI Windows machine, take a screenshot,
# record memory use, collect logs.
New-Item -ItemType Directory -Force out | Out-Null
$exe = "target\release\skanpro.exe"
Copy-Item $exe out\
Get-ChildItem target\release -Filter *.dll | Copy-Item -Destination out\
$data = Join-Path $PWD "ci-data"
$p = Start-Process -FilePath $exe -ArgumentList "--data-dir", $data, "https://example.com" -PassThru -RedirectStandardError out\stderr.log -RedirectStandardOutput out\stdout.log
Start-Sleep -Seconds 15
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
try { $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); $bmp.Save("out\screenshot.png") } catch { "screenshot failed: $_" | Out-File out\run.log -Append }
if ($p.HasExited) { "EXITED EARLY code $($p.ExitCode)" | Out-File out\run.log -Append } else { "alive after 15s" | Out-File out\run.log -Append }
Get-Process | Where-Object { $_.ProcessName -match "skanpro|msedgewebview2" } | Select-Object ProcessName, Id, @{n="WS_MB";e={[math]::Round($_.WorkingSet64/1MB,1)}}, @{n="Private_MB";e={[math]::Round($_.PrivateMemorySize64/1MB,1)}} | Format-Table | Out-File out\run.log -Append
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue | Select-Object pv | Out-File out\run.log -Append
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
exit 0
