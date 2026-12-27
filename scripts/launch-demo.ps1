<#
.SYNOPSIS
    Launches Gemini Island in isolated, read-only Demo Mode (--demo).
.DESCRIPTION
    Starts the release executable with `--demo`, populating clean sample data
    across every tab without reading or modifying %APPDATA%\gemini-island\.
#>
param(
    [switch]$BuildIfMissing
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $RepoRoot "src-tauri\target\release\gemini-island.exe"

if (-not (Test-Path $ExePath)) {
    if ($BuildIfMissing) {
        Write-Host "Release binary not found. Building standalone release executable..."
        Push-Location $RepoRoot
        try {
            npm run tauri build -- --no-bundle
            if ($LASTEXITCODE -ne 0) {
                throw "Build failed with exit code $LASTEXITCODE"
            }
        }
        finally {
            Pop-Location
        }
    } else {
        throw "Release binary not found at: $ExePath`nRun 'npm run tauri build -- --no-bundle' or pass -BuildIfMissing."
    }
}

Write-Host "Launching Gemini Island in isolated Demo Mode (zero personal data touched)..."
Start-Process -FilePath $ExePath -ArgumentList "--demo" -WorkingDirectory (Split-Path -Parent $ExePath)
Write-Host "Demo Mode launched! Press Escape or use the tray icon to quit when finished recording."
