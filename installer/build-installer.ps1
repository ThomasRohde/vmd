param(
    [switch]$SkipCargoBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot

try {
    if (-not $SkipCargoBuild) {
        Write-Host "Building VMD release binary..." -ForegroundColor Cyan
        cargo build --release
    }

    if (-not (Test-Path "target\release\vmd.exe")) {
        throw "target\release\vmd.exe not found. Run 'cargo build --release' first."
    }

    New-Item -ItemType Directory -Force -Path "dist" | Out-Null

    $makensis = Get-Command makensis -ErrorAction SilentlyContinue
    if (-not $makensis) {
        throw "NSIS (makensis) not found on PATH. Install NSIS via 'scoop install nsis' or https://nsis.sourceforge.io/"
    }

    Write-Host "Compiling Windows installer with NSIS..." -ForegroundColor Cyan
    & $makensis.Source "installer\vmd.nsi"
    if ($LASTEXITCODE -ne 0) {
        throw "makensis failed with exit code $LASTEXITCODE"
    }

    $out = Get-Item "dist\VMD-Setup-*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    Write-Host "Built installer: $($out.FullName) ($([math]::Round($out.Length / 1MB, 2)) MB)" -ForegroundColor Green
} finally {
    Pop-Location
}
