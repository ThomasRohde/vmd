param(
    [string]$Version,
    [switch]$SkipCargoBuild,
    [switch]$CleanTarget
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
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build failed with exit code $LASTEXITCODE"
        }

        Write-Host "Building Windows 11 Explorer shell extension DLL..." -ForegroundColor Cyan
        cargo build --manifest-path "shell-ext\Cargo.toml" --release
        if ($LASTEXITCODE -ne 0) {
            throw "shell-ext cargo build failed with exit code $LASTEXITCODE"
        }
    }

    if (-not (Test-Path "target\release\vmd.exe") -or -not (Test-Path "target\release\vmd-cli.exe")) {
        throw "Release binaries not found in target\release. Run 'cargo build --release --bins' first."
    }
    if (-not (Test-Path "shell-ext\target\release\vmd_explorer_command.dll")) {
        throw "Shell extension DLL not found in shell-ext\target\release. Run 'cargo build --manifest-path shell-ext\Cargo.toml --release' first."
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

    # Remove superseded installers in dist/ while keeping the freshly built version
    Get-ChildItem "dist" -Filter "VMD-Setup-*.exe" |
        Where-Object { $_.Name -ne $out.Name } |
        Remove-Item -Force -ErrorAction SilentlyContinue

    # Write UTF-8 (no BOM) SHA256SUMS.txt matching VMD's built-in auto-updater format
    $hash = (Get-FileHash -Path $out.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $sumsPath = Join-Path $RepoRoot "dist\SHA256SUMS.txt"
    [System.IO.File]::WriteAllText(
        $sumsPath,
        "$hash  $($out.Name)`n",
        (New-Object System.Text.UTF8Encoding($false))
    )

    Write-Host "Built installer: $($out.FullName) ($([math]::Round($out.Length / 1MB, 2)) MB)" -ForegroundColor Green
    Write-Host "SHA-256:         $hash" -ForegroundColor Green

    if ($CleanTarget -and (Test-Path "target")) {
        Write-Host "Cleaning Cargo build artifacts (target/)..." -ForegroundColor Cyan
        Remove-Item -Recurse -Force "target"
        Write-Host "Cleaned target/ successfully." -ForegroundColor Green
    }
} finally {
    Pop-Location
}
