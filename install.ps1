# Set up AI SDLC in a project, or bring an installed one up to date. No AI tool needed. Windows PowerShell 5.1 or 7.
#   .\install.ps1                     asks everything, in plain language
#   .\install.ps1 <project>           asks how much to install
#   .\install.ps1 <project> all       everything, no questions; add --tools build to build aisdlc with cargo
#   .\install.ps1 <project> default   the compact set, no questions
# Any option of "sdlc.py install --help" can follow, e.g. --dry-run, --git-init.
# When scripts are not allowed on this machine: python scripts\sdlc.py install <project> all
$ErrorActionPreference = 'Stop'
# Tab completion ends a folder with "\", and PowerShell 5.1 then passes the closing quote as part of the name.
$options = @($args | ForEach-Object { if ("$_" -match '\s.*[^:]\\$') { "$_".TrimEnd('\') } else { "$_" } })
foreach ($python in @('python', 'python3', 'py')) {
    if (-not (Get-Command $python -ErrorAction SilentlyContinue)) { continue }
    try { & $python -c 'import sys; sys.exit(sys.version_info < (3, 9))' 2>$null } catch { continue }
    if ($LASTEXITCODE -ne 0) { continue }
    & $python (Join-Path $PSScriptRoot 'scripts/sdlc.py') install @options
    exit $LASTEXITCODE
}
[Console]::Error.WriteLine('Python 3.9 or newer is required: https://www.python.org/downloads/')
exit 2
