<#
.SYNOPSIS
    SemVer release helper for VMD. Updates Cargo.toml, installer/vmd.nsi, and CHANGELOG.md,
    runs tests, builds the Windows NSIS installer + SHA256SUMS.txt, cleans target/, and
    optionally tags/pushes to trigger the GitHub Release workflow.
.EXAMPLE
    .\scripts\release.ps1 -Bump patch
    .\scripts\release.ps1 -Version 0.2.0 -Tag
    .\scripts\release.ps1 -Version 0.2.0 -Tag -Push
#>
param(
    [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$')]
    [string]$Version,

    [ValidateSet('major', 'minor', 'patch')]
    [string]$Bump,

    [switch]$SkipBuild,
    [switch]$Tag,
    [switch]$Push,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot

try {
    $cargoToml = Get-Content "Cargo.toml" -Raw
    if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
        throw "Could not read version from Cargo.toml"
    }
    $currentVersion = $Matches[1]

    if (-not $Version -and -not $Bump) {
        $Version = $currentVersion
        Write-Host "Using current Cargo.toml version: $Version" -ForegroundColor Cyan
    } elseif ($Bump) {
        $parts = ($currentVersion -split '-')[0] -split '\.'
        $maj = [int]$parts[0]; $min = [int]$parts[1]; $pat = [int]$parts[2]
        switch ($Bump) {
            'major' { $maj++; $min = 0; $pat = 0 }
            'minor' { $min++; $pat = 0 }
            'patch' { $pat++ }
        }
        $Version = "$maj.$min.$pat"
    }

    Write-Host "Preparing VMD release v$Version (from v$currentVersion)" -ForegroundColor Cyan
    $today = Get-Date -Format "yyyy-MM-dd"

    if (-not $DryRun -and $Version -ne $currentVersion) {
        # 1. Update Cargo.toml
        $updatedCargo = $cargoToml -replace '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`""
        Set-Content -Path "Cargo.toml" -Value $updatedCargo -NoNewline

        # 2. Update default APP_VERSION in installer/vmd.nsi
        $nsi = Get-Content "installer\vmd.nsi" -Raw
        $updatedNsi = $nsi -replace '(?m)^(\s*!define APP_VERSION\s+)"[^"]+"', "`$1`"$Version`""
        Set-Content -Path "installer\vmd.nsi" -Value $updatedNsi -NoNewline

        # 3. Promote [Unreleased] in CHANGELOG.md if not already present
        $changelog = Get-Content "CHANGELOG.md" -Raw
        if ($changelog -notmatch "## \[$([regex]::Escape($Version))\]") {
            $updatedLog = $changelog -replace "## \[Unreleased\]", "## [Unreleased]`r`n`r`n---`r`n`r`n## [$Version] - $today"
            Set-Content -Path "CHANGELOG.md" -Value $updatedLog -NoNewline
        }
        Write-Host "Updated Cargo.toml, installer/vmd.nsi, and CHANGELOG.md -> $Version" -ForegroundColor Green
    }

    if (-not $SkipBuild -and -not $DryRun) {
        Write-Host "Running unit tests..." -ForegroundColor Cyan
        cargo test --bin vmd
        if ($LASTEXITCODE -ne 0) { throw "Tests failed" }

        Write-Host "Building installer for v$Version..." -ForegroundColor Cyan
        & pwsh -NoProfile -ExecutionPolicy Bypass -File "installer\build-installer.ps1" -Version $Version
        if ($LASTEXITCODE -ne 0) { throw "Installer build failed" }

        $installer = "dist\VMD-Setup-$Version-x64.exe"
        if (Test-Path $installer) {
            $hash = (Get-FileHash $installer -Algorithm SHA256).Hash.ToLowerInvariant()
            "$hash  VMD-Setup-$Version-x64.exe" | Set-Content -Path "dist\SHA256SUMS.txt"
            Write-Host "SHA256: $hash" -ForegroundColor Green
        }
    }

    if ($Tag -and -not $DryRun) {
        git add Cargo.toml installer/vmd.nsi CHANGELOG.md
        $staged = git diff --cached --name-only
        if ($staged) {
            git commit -m "chore(release): v$Version"
        }
        git tag -a "v$Version" -m "VMD v$Version"
        Write-Host "Created git tag v$Version" -ForegroundColor Green

        if ($Push) {
            git push origin HEAD
            git push origin "v$Version"
            Write-Host "Pushed v$Version — GitHub Actions Release workflow will publish the installer." -ForegroundColor Green
        }
    }
} finally {
    Pop-Location
}
