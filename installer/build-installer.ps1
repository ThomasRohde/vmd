param(
    [string]$Version,
    [switch]$SkipCargoBuild,
    [switch]$KeepBuildArtifacts
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot

try {
    if (-not $Version) {
        $cargoToml = Get-Content "Cargo.toml" -Raw
        if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
        } else {
            $Version = "0.1.0"
        }
    }

    if (-not $SkipCargoBuild) {
        Write-Host "Building VMD v$Version release binaries..." -ForegroundColor Cyan
        cargo build --release --bins
    }

    if (-not (Test-Path "target\release\vmd.exe") -or -not (Test-Path "target\release\vmd-cli.exe")) {
        throw "Release binaries not found in target\release. Run 'cargo build --release --bins' first."
    }

    New-Item -ItemType Directory -Force -Path "dist" | Out-Null

    $makensis = (Get-Command makensis -ErrorAction SilentlyContinue)?.Source
    if (-not $makensis) {
        throw "NSIS (makensis) not found on PATH. Install NSIS via 'scoop install nsis' or https://nsis.sourceforge.io/"
    }

    Write-Host "Compiling Windows installer (v$Version) with NSIS..." -ForegroundColor Cyan
    & $makensis "/DAPP_VERSION=$Version" "installer\vmd.nsi"
    if ($LASTEXITCODE -ne 0) {
        throw "makensis failed with exit code $LASTEXITCODE"
    }

    $out = Get-Item "dist\VMD-Setup-$Version-x64.exe"
    Write-Host "Built installer: $($out.FullName) ($([math]::Round($out.Length / 1MB, 2)) MB)" -ForegroundColor Green

    if (-not $KeepBuildArtifacts -and (Test-Path "target")) {
        Write-Host "Cleaning temporary Cargo build artifacts (target/)..." -ForegroundColor Cyan
        Remove-Item -Recurse -Force "target"
        Write-Host "Cleaned target/ successfully." -ForegroundColor Green
    }
} finally {
    Pop-Location
}
