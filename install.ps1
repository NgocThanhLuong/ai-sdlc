# Install AI SDLC without any AI tool. Usage: .\install.ps1 <project> [default|all] [extra init options]
$ErrorActionPreference = 'Stop'
if ($args.Count -lt 1) { [Console]::Error.WriteLine('Usage: .\install.ps1 <project> [default|all] [init options]'); exit 2 }
$project = $args[0]
$rest = @($args | Select-Object -Skip 1)
$preset = 'default'
if ($rest.Count -gt 0 -and @('default', 'all') -contains $rest[0]) { $preset = $rest[0]; $rest = @($rest | Select-Object -Skip 1) }
foreach ($python in @('python3', 'python', 'py')) {
    if (-not (Get-Command $python -ErrorAction SilentlyContinue)) { continue }
    try { & $python -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>$null } catch { continue }
    if ($LASTEXITCODE -ne 0) { continue }
    & $python (Join-Path $PSScriptRoot 'scripts/sdlc.py') init $project --preset $preset @rest
    exit $LASTEXITCODE
}
[Console]::Error.WriteLine('Python 3.9 or newer is required.')
exit 2
