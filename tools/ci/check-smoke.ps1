# Is the smoke test itself sound? Run before the build: a slip in the test
# script would otherwise show only after minutes of building, and some
# slips do not show at all. They make checks fail that have nothing wrong
# with them, which has happened twice (docs/TESTING.md, "Traps").
$path = Join-Path $PSScriptRoot "smoke-windows.ps1"
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$null, [ref]$errors)
$problems = @($errors | ForEach-Object { "smoke-windows.ps1 line $($_.Extent.StartLineNumber): $($_.Message)" })
if ($ast) {
    # A function with the name of an alias is never called: the alias wins.
    foreach ($f in $ast.FindAll({ param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true)) {
        $alias = Get-Alias -Name $f.Name -ErrorAction SilentlyContinue
        if ($alias) {
            $problems += "smoke-windows.ps1 line $($f.Extent.StartLineNumber): the function $($f.Name) is never called, because $($f.Name) is an alias of $($alias.Definition)"
        }
    }
    # A bare negative number reaches a function as text, and text times two
    # is the text twice.
    $bare = $ast.FindAll({ param($n)
        ($n -is [System.Management.Automation.Language.StringConstantExpressionAst] -and "$($n.StringConstantType)" -eq "BareWord" -and $n.Value -match "^-\d") -or
        ($n -is [System.Management.Automation.Language.CommandParameterAst] -and $n.ParameterName -match "^\d") }, $true)
    foreach ($b in $bare) {
        $problems += "smoke-windows.ps1 line $($b.Extent.StartLineNumber): $($b.Extent.Text) reaches the function as text, not as a number; write ($($b.Extent.Text))"
    }
}
try { Add-Type -Path (Join-Path $PSScriptRoot "native.cs") } catch { $problems += "native.cs: $_" }
if ($problems) {
    New-Item -ItemType Directory -Force out | Out-Null
    $problems | Set-Content out/run.log -Encoding utf8
    $problems | Write-Host
    exit 1
}
Write-Host "the smoke test is sound"
