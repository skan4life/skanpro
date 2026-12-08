# Try the trial script for a person's own computer (tools\pc\try-on-pc.ps1)
# on this machine first, with the Windows PowerShell such a computer has
# (5.1: what "shell: powershell" is on a hosted machine). A slip in that
# script should show here, and not on somebody's own computer in the
# middle of a trial. Run by the workflow pc-script. Nothing is built: the
# program is the one the last build left on the branch dist-windows.
param(
    [string]$Program = "program\skanpro.exe",
    [string]$Parts = "again",
    [string]$Times = "1"
)
$ErrorActionPreference = "Continue"
$trial = (Resolve-Path (Join-Path $PSScriptRoot "..\pc\try-on-pc.ps1")).Path
$out = Join-Path (Get-Location).Path "out"
New-Item -ItemType Directory -Force $out | Out-Null
$notes = Join-Path $out "check.txt"
Remove-Item $notes -ErrorAction Ignore
function Note($text) { Add-Content -Path $notes -Value $text -Encoding UTF8; Write-Host $text }
Note "Windows PowerShell $($PSVersionTable.PSVersion), edition $($PSVersionTable.PSEdition)"

# ----- is the script sound? -----
$tokens = $null; $errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($trial, [ref]$tokens, [ref]$errors)
$problems = @($errors | ForEach-Object { "try-on-pc.ps1 line $($_.Extent.StartLineNumber): $($_.Message)" })
if ($ast) {
    # A function with the name of an alias is never called: the alias wins.
    foreach ($f in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
        $alias = Get-Alias -Name $f.Name -ErrorAction SilentlyContinue
        if ($alias) {
            $problems += "try-on-pc.ps1 line $($f.Extent.StartLineNumber): the function $($f.Name) is never called, because $($f.Name) is an alias of $($alias.Definition)"
        }
    }
    # A bare negative number reaches a function as text, and text times two
    # is the text twice.
    $bare = $ast.FindAll({ param($n)
        ($n -is [System.Management.Automation.Language.StringConstantExpressionAst] -and "$($n.StringConstantType)" -eq "BareWord" -and $n.Value -match "^-\d") -or
        ($n -is [System.Management.Automation.Language.CommandParameterAst] -and $n.ParameterName -match "^\d") }, $true)
    foreach ($one in $bare) {
        $problems += "try-on-pc.ps1 line $($one.Extent.StartLineNumber): $($one.Extent.Text) reaches the function as text, not as a number; write ($($one.Extent.Text))"
    }
}
# (Windows PowerShell reads a script that has no mark at its start in the
# computer's own code page: a letter outside ASCII would come out wrong
# there, and differently from one computer to the next.)
$odd = 0
foreach ($byte in [System.IO.File]::ReadAllBytes($trial)) { if ($byte -gt 127) { $odd++ } }
if ($odd) { $problems += "try-on-pc.ps1 has $odd bytes outside ASCII" }
if ($problems.Count) {
    foreach ($one in $problems) { Note $one }
    Note "the trial script is not sound: it was not run"
    exit 1
}
Note "the trial script is sound: Windows PowerShell reads it without complaint, none of its functions is hidden by an alias, and it is plain ASCII"

# ----- run it as it is run on such a computer -----
# A program started by an administrator, as everything is on this machine,
# gets an engine that takes its extra switches from the machine's policy
# alone, not from the environment, where the trial script puts them
# (smoke-windows.ps1 has the long story). So the switches that script asks
# for are written into the policy for the time of the run, for skanpro.exe
# alone. On a person's own computer nothing of the kind is needed or done.
$port = 9347
$policy = "HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
$made = $false; $told = $false
try {
    # (Made only if it is not there: making a key anew empties it.)
    if (-not (Test-Path $policy)) { New-Item -Path $policy -Force -ErrorAction Stop | Out-Null; $made = $true }
    New-ItemProperty -Path $policy -Name "skanpro.exe" -Value "--remote-debugging-port=$port --mute-audio" -PropertyType String -Force -ErrorAction Stop | Out-Null
    $told = $true
} catch {
    Note "the machine's policy for the engine could not be written: $($_.Exception.Message)"
}
$kept = Join-Path $out "pc"
$code = -1
$timer = [System.Diagnostics.Stopwatch]::StartNew()
try {
    & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $trial -Program $Program -Out $kept -Port $port -Parts $Parts -Times $Times
    $code = $LASTEXITCODE
} finally {
    if ($told) { Remove-ItemProperty -Path $policy -Name "skanpro.exe" -ErrorAction Ignore }
    if ($made) { Remove-Item -Path $policy -ErrorAction Ignore }
}
Note "the trial script (parts: $Parts) ran for $([math]::Round($timer.Elapsed.TotalSeconds)) s and left with $code; the engine was told through the machine's policy: $told"

# ----- how did it go? -----
$report = Join-Path $kept "report.txt"
if (-not (Test-Path $report)) {
    Note "the trial script left no report"
    exit 1
}
$lines = @(Get-Content $report -Encoding UTF8)
Note "its report has $($lines.Count) lines; the ones that say how it went:"
foreach ($one in $lines) {
    if ($one -match '^(check:|RESULT|as it ships|nothing of Shield|one rule pressing|started again|the list not counting|the video.s wait|the tools of this script|the profiles of this trial|\d+ errors in this script|script error)') { Note "    $one" }
}
$whole = @($lines | Where-Object { $_ -match '^0 errors in this script itself' }).Count
$lame = @($lines | Where-Object { $_ -match '^the tools of this script do not work' }).Count
if (-not $whole) { Note "the trial script did not come to its end without an error of its own"; exit 1 }
if ($lame) { Note "the trial script's own tools do not work here"; exit 1 }
Note "the trial script came to its end without an error of its own"
exit 0
