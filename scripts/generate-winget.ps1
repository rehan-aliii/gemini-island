param(
    [string]$Version = "",
    [string]$InstallerPath = "",
    [string]$Publisher = "",
    [string]$RepoSlug = ""
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$TauriConfPath = Join-Path $RepoRoot "src-tauri\tauri.conf.json"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $conf = Get-Content -Raw -Path $TauriConfPath | ConvertFrom-Json
    $Version = [string]$conf.version
}
$Version = $Version.Trim().TrimStart('v', 'V')
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
    throw "Invalid semantic version: '$Version' (expected e.g. 2.0.0)"
}

if ([string]::IsNullOrWhiteSpace($RepoSlug)) {
    Push-Location $RepoRoot
    try {
        $origin = (git remote get-url origin 2>$null)
        if ($origin -match 'github\.com[:/]([^/]+)/([^/]+?)(\.git)?$') {
            $RepoSlug = "$($Matches[1])/$($Matches[2])"
        }
    }
    finally {
        Pop-Location
    }
}
if ([string]::IsNullOrWhiteSpace($RepoSlug)) {
    $RepoSlug = "rehan-aliii/gemini-island"
}

$Owner = ($RepoSlug -split '/')[0]
if ([string]::IsNullOrWhiteSpace($Publisher)) {
    $Publisher = $Owner
}

if ([string]::IsNullOrWhiteSpace($InstallerPath)) {
    $candidate = Join-Path $RepoRoot "dist-release\Gemini-Island_${Version}_x64-setup.exe"
    if (Test-Path $candidate) {
        $InstallerPath = $candidate
    } else {
        $fallback = Get-ChildItem -Path (Join-Path $RepoRoot "dist-release") -Filter "*_${Version}_*-setup.exe" -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending |
            Select-Object -First 1
        if ($fallback) {
            $InstallerPath = $fallback.FullName
        } else {
            throw "NSIS installer for v$Version not found in dist-release/. Run .\scripts\build-release.ps1 first or pass -InstallerPath."
        }
    }
}

if (-not (Test-Path $InstallerPath)) {
    throw "Installer file does not exist: $InstallerPath"
}

$InstallerFile = Get-Item $InstallerPath
$Sha256Upper = (Get-FileHash -Path $InstallerFile.FullName -Algorithm SHA256).Hash.ToUpperInvariant()
$ReleaseDate = (Get-Date).ToString("yyyy-MM-dd")
$PackageIdentifier = "${Publisher}.GeminiIsland"
$InstallerAssetName = "Gemini-Island_${Version}_x64-setup.exe"
$InstallerUrl = "https://github.com/${RepoSlug}/releases/download/v${Version}/${InstallerAssetName}"
$RepoUrl = "https://github.com/${RepoSlug}"
$OutDir = Join-Path $RepoRoot "packaging\winget\manifests\${Version}"

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# 1. Version manifest
$VersionManifest = @"
# Created using scripts/generate-winget.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $Version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
"@
$VersionFile = Join-Path $OutDir "${PackageIdentifier}.yaml"
[System.IO.File]::WriteAllText($VersionFile, ($VersionManifest -replace "`r`n", "`n") + "`n", $Utf8NoBom)

# 2. Installer manifest
$InstallerManifest = @"
# Created using scripts/generate-winget.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $Version
InstallerType: nullsoft
Scope: user
InstallerSwitches:
  Silent: /S
  SilentWithProgress: /S
UpgradeBehavior: install
ReleaseDate: $ReleaseDate
Installers:
  - Architecture: x64
    InstallerUrl: $InstallerUrl
    InstallerSha256: $Sha256Upper
ManifestType: installer
ManifestVersion: 1.6.0
"@
$InstallerFileOut = Join-Path $OutDir "${PackageIdentifier}.installer.yaml"
[System.IO.File]::WriteAllText($InstallerFileOut, ($InstallerManifest -replace "`r`n", "`n") + "`n", $Utf8NoBom)

# 3. Default locale manifest
$LocaleManifest = @"
# Created using scripts/generate-winget.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json

PackageIdentifier: $PackageIdentifier
PackageVersion: $Version
PackageLocale: en-US
Publisher: $Publisher
PublisherUrl: $RepoUrl
PublisherSupportUrl: $RepoUrl/issues
Author: $Publisher
PackageName: Gemini Island
PackageUrl: $RepoUrl
License: MIT
LicenseUrl: $RepoUrl/blob/main/LICENSE
Copyright: Copyright (c) 2026 $Publisher
ShortDescription: Ultra-lightweight Dynamic Island-style desktop pill for Windows 11
Description: Gemini Island is a lightweight Dynamic Island-style desktop pill built for Windows 11 with live media controls, frosted glass presets, Lock-In focus timer, weather, file tray, native screen snip, instant phone transfer, and an in-app one-click GitHub updater.
Moniker: gemini-island
Tags:
  - dynamic-island
  - windows-11
  - productivity
  - overlay
  - desktop-widget
  - tauri
ReleaseNotesUrl: $RepoUrl/releases/tag/v$Version
ManifestType: defaultLocale
ManifestVersion: 1.6.0
"@
$LocaleFileOut = Join-Path $OutDir "${PackageIdentifier}.locale.en-US.yaml"
[System.IO.File]::WriteAllText($LocaleFileOut, ($LocaleManifest -replace "`r`n", "`n") + "`n", $Utf8NoBom)

Write-Host "Generated WinGet Manifest Schema 1.6.0 files in: $OutDir"
Write-Host "  - $(Split-Path -Leaf $VersionFile)"
Write-Host "  - $(Split-Path -Leaf $InstallerFileOut)"
Write-Host "  - $(Split-Path -Leaf $LocaleFileOut)"
Write-Host "  Installer source : $($InstallerFile.Name)"
Write-Host "  InstallerUrl     : $InstallerUrl"
Write-Host "  InstallerSha256  : $Sha256Upper"
Write-Host ""
Write-Host "Validate locally with:"
Write-Host "  winget validate --manifest `"$OutDir`""
