# Install AI SDLC without any AI tool.
#   .\install.ps1                     asks everything, in plain language
#   .\install.ps1 <project>           asks how much to install
#   .\install.ps1 <project> all       installs everything, no questions
#   .\install.ps1 <project> default   installs the compact set, no questions
$ErrorActionPreference = 'Stop'
$options = @()
if ($args.Count -gt 0) {
    $options = @($args[0])
    $rest = @($args | Select-Object -Skip 1)
    if ($rest.Count -gt 0 -and @('default', 'all') -contains $rest[0]) {
        $options += @('--preset', $rest[0])
        $rest = @($rest | Select-Object -Skip 1)
    } elseif ([Console]::IsInputRedirected) {
        $options += @('--preset', 'default')
    }
    $options += $rest
}
foreach ($python in @('python3', 'python', 'py')) {
    if (-not (Get-Command $python -ErrorAction SilentlyContinue)) { continue }
    try { & $python -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>$null } catch { continue }
    if ($LASTEXITCODE -ne 0) { continue }
    & $python (Join-Path $PSScriptRoot 'scripts/sdlc.py') init @options
    exit $LASTEXITCODE
}
[Console]::Error.WriteLine('Python 3.9 or newer is required: https://www.python.org/downloads/')
exit 2
