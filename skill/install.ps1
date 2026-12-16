# Installs the /vibe-review skill for agents running on Windows.
#
#   irm https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/install.ps1 | iex
#
# Copies it to %USERPROFILE%\.claude\skills (Claude Code, also read by Cursor)
# and %USERPROFILE%\.codex\skills when Codex is installed. The skill's script
# runs with Git Bash (installed with Git for Windows). For WSL, run install.sh
# inside WSL. For a repo (cloud sessions), use install.sh --repo from Git Bash.

$ErrorActionPreference = 'Stop'
$raw = 'https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/vibe-review'
$files = @('SKILL.md', 'scripts/fetch.sh')

$targets = @(Join-Path $HOME '.claude\skills')
if (Test-Path (Join-Path $HOME '.codex')) { $targets += Join-Path $HOME '.codex\skills' }

foreach ($target in $targets) {
    foreach ($file in $files) {
        $dest = Join-Path (Join-Path $target 'vibe-review') $file
        New-Item -ItemType Directory -Force -Path (Split-Path $dest) | Out-Null
        Invoke-WebRequest -UseBasicParsing -Uri "$raw/$file" -OutFile $dest
    }
    Write-Host "Installed: $(Join-Path $target 'vibe-review')"
}
Write-Host 'Use it: paste the /vibe-review command copied by the Vibe Review app.'
