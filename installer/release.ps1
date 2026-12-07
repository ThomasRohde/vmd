param(
    [string]$Version = "",

    [string]$Message = "",

    [string[]]$Files = @(),

    [string]$Branch = "master",

    [string]$RequestFile = ".release-request.json",

    [switch]$StageAll,
    [switch]$SkipTests,
    [switch]$SkipBuild,
    [switch]$SkipPush,
    [switch]$SkipInstall,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
Push-Location $RepoRoot

function Assert-FileMatches {
    param(
        [string]$Path,
        [string]$Pattern,
        [string]$Label
    )
    if (-not (Test-Path $Path)) {
        throw "Required file missing: $Path"
    }
    $raw = Get-Content $Path -Raw
    if ($raw -notmatch $Pattern) {
        throw "Version check failed for $Label ($Path): expected pattern '$Pattern'."
    }
}

try {
    $usedRequestFile = $false
    $reqPath = Join-Path $RepoRoot $RequestFile
    if ((-not $Version -or -not $Message) -and (Test-Path $reqPath)) {
        $req = Get-Content $reqPath -Raw | ConvertFrom-Json
        if (-not $Version -and $req.version) { $Version = [string]$req.version }
        if (-not $Message -and $req.message) { $Message = [string]$req.message }
        if ($Files.Count -eq 0 -and $req.files) { $Files = @($req.files | ForEach-Object { [string]$_ }) }
        if ($req.branch) { $Branch = [string]$req.branch }
        if ($req.stage_all) { $StageAll = $true }
        if ($req.skip_tests) { $SkipTests = $true }
        if ($req.skip_build) { $SkipBuild = $true }
        if ($req.skip_push) { $SkipPush = $true }
        if ($req.skip_install) { $SkipInstall = $true }
        if ($req.dry_run) { $DryRun = $true }
        $usedRequestFile = $true
    }
    if (-not $Version -or -not $Message) {
        throw "Missing release metadata. Pass -Version and -Message, or write $RequestFile with { `"version`", `"message`", `"files`" }."
    }

    $Version = $Version.TrimStart("v")
    if ($Version -notmatch '^(?<base>\d+\.\d+\.\d+)(?:-[0-9A-Za-z.-]+)?$') {
        throw "Invalid SemVer '$Version'. Expected X.Y.Z or X.Y.Z-prerelease."
    }
    $BaseVersion = $Matches['base']
    $Tag = "v$Version"
    $EscVersion = [regex]::Escape($Version)
    $EscBase = [regex]::Escape($BaseVersion)

    Write-Host "=== VMD Release Pipeline: $Tag ===" -ForegroundColor Cyan

    # 1. Verify current git branch
    $currentBranch = (git rev-parse --abbrev-ref HEAD).Trim()
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to determine current git branch."
    }
    if ($currentBranch -ne $Branch) {
        throw "Expected git branch '$Branch', but currently on '$currentBranch'."
    }

    # 2. Verify all versioned files agree on $Version before doing heavy work
    Assert-FileMatches "Cargo.toml" "(?m)^version\s*=\s*`"$EscVersion`"" "Cargo.toml"
    Assert-FileMatches "CHANGELOG.md" "(?m)^## \[$EscVersion\]" "CHANGELOG.md"
    Assert-FileMatches "README.md" "VMD-Setup-$EscVersion-x64\.exe" "README.md"
    Assert-FileMatches "installer\vmd.nsi" "!define\s+APP_VERSION\s+`"$EscVersion`"" "installer\vmd.nsi"
    Assert-FileMatches "installer\AppxManifest.xml" "Version=`"$EscBase\.0`"" "installer\AppxManifest.xml"
    Assert-FileMatches "site\src\data\manual.ts" "RELEASE_VERSION\s*=\s*'$EscVersion'" "site\src\data\manual.ts"
    Assert-FileMatches "site\src\data\manual.ts" "download/v$EscVersion/VMD-Setup-$EscVersion-x64\.exe" "site\src\data\manual.ts (INSTALLER_URL)"
    Write-Host "[OK] All 6 versioned files match $Version." -ForegroundColor Green

    # 3. Verify tag does not already exist locally
    $existingLocalTag = ((git tag -l $Tag) -join "").Trim()
    if ($existingLocalTag -eq $Tag) {
        throw "Git tag '$Tag' already exists locally."
    }

    if ($DryRun) {
        Write-Host "[DRY RUN] Would run:" -ForegroundColor Yellow
        if (-not $SkipTests) { Write-Host "  1. cargo test" }
        Write-Host "  2. .\installer\build-installer.ps1 -Version $Version"
        Write-Host "  3. git commit -m `"$Message`" && git tag -a $Tag -m `"Release $Tag`""
        if (-not $SkipPush) { Write-Host "  4. git push origin $Branch $Tag" }
        if (-not $SkipInstall) { Write-Host "  5. dist\VMD-Setup-$Version-x64.exe /S + verify vmd version --json" }
        return
    }

    # 4. Run tests
    if (-not $SkipTests) {
        Write-Host "`n[1/5] Running cargo test..." -ForegroundColor Cyan
        cargo test
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Host "`n[1/5] Skipping cargo test (-SkipTests)." -ForegroundColor Yellow
    }

    # 5. Build release binaries, NSIS installer, and SHA256SUMS.txt (keeping target/ intact)
    if (-not $SkipBuild) {
        Write-Host "`n[2/5] Building release binaries and Windows installer..." -ForegroundColor Cyan
        & (Join-Path $PSScriptRoot "build-installer.ps1") -Version $Version
        if ($LASTEXITCODE -ne 0) {
            throw "build-installer.ps1 failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Host "`n[2/5] Skipping release build (-SkipBuild)." -ForegroundColor Yellow
    }

    $installerPath = Join-Path $RepoRoot "dist\VMD-Setup-$Version-x64.exe"
    if (-not (Test-Path $installerPath)) {
        throw "Expected installer not found at $installerPath"
    }

    # 6. Stage, commit, and tag
    Write-Host "`n[3/5] Committing and tagging $Tag..." -ForegroundColor Cyan
    $expandedFiles = @($Files | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    if ($expandedFiles.Count -gt 0) {
        git add -- @expandedFiles
        if ($LASTEXITCODE -ne 0) {
            throw "git add failed with exit code $LASTEXITCODE"
        }
    } elseif ($StageAll) {
        git add -u
        if ($LASTEXITCODE -ne 0) {
            throw "git add -u failed with exit code $LASTEXITCODE"
        }
    }

    git diff --cached --quiet
    if ($LASTEXITCODE -eq 0) {
        throw "No staged changes to commit. Pass -Files <paths...> or stage files before running release.ps1."
    }

    git commit -m $Message
    if ($LASTEXITCODE -ne 0) {
        throw "git commit failed with exit code $LASTEXITCODE"
    }

    git tag -a $Tag -m "Release $Tag"
    if ($LASTEXITCODE -ne 0) {
        throw "git tag failed with exit code $LASTEXITCODE"
    }

    $commitSha = (git rev-parse --short HEAD).Trim()
    Write-Host "[OK] Created commit $commitSha and tag $Tag." -ForegroundColor Green

    # 7. Push branch and tag
    if (-not $SkipPush) {
        Write-Host "`n[4/5] Pushing $Branch and $Tag to origin..." -ForegroundColor Cyan
        git push origin $Branch $Tag
        if ($LASTEXITCODE -ne 0) {
            throw "git push failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Host "`n[4/5] Skipping git push (-SkipPush)." -ForegroundColor Yellow
    }

    # 8. Install locally and verify installed binary version
    if (-not $SkipInstall) {
        Write-Host "`n[5/5] Installing VMD $Version silently..." -ForegroundColor Cyan
        $proc = Start-Process -FilePath $installerPath -ArgumentList "/S" -Wait -PassThru
        if ($proc.ExitCode -ne 0) {
            throw "Silent installer exited with code $($proc.ExitCode)"
        }

        $installedCli = Join-Path $env:LOCALAPPDATA "Programs\VMD\bin\vmd.exe"
        if (-not (Test-Path $installedCli)) {
            throw "Installed CLI not found at $installedCli"
        }
        $verJson = & $installedCli version --json
        if ($LASTEXITCODE -ne 0) {
            throw "Installed vmd version --json failed with exit code $LASTEXITCODE"
        }
        Write-Host "Installed CLI response: $verJson" -ForegroundColor Green
        if ($verJson -notmatch "`"version`"\s*:\s*`"$EscVersion`"") {
            throw "Installed CLI reported unexpected version: $verJson"
        }
    } else {
        Write-Host "`n[5/5] Skipping local install (-SkipInstall)." -ForegroundColor Yellow
    }

    if ($usedRequestFile -and -not $DryRun -and (Test-Path $reqPath)) {
        Remove-Item -Force $reqPath -ErrorAction SilentlyContinue
    }

    $sums = (Get-Content (Join-Path $RepoRoot "dist\SHA256SUMS.txt") -Raw).Trim()
    Write-Host "`n=== Release $Tag Complete ===" -ForegroundColor Green
    Write-Host "Commit:    $commitSha"
    Write-Host "Installer: $installerPath"
    Write-Host "SHA256:    $sums"
} finally {
    Pop-Location
}
