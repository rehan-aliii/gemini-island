$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$TauriConfPath = Join-Path $RepoRoot "src-tauri\tauri.conf.json"
$ReleaseDir = Join-Path $RepoRoot "dist-release"
$TargetReleaseDir = Join-Path $RepoRoot "src-tauri\target\release"
$NsisOutDir = Join-Path $TargetReleaseDir "bundle\nsis"
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"

if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

$conf = Get-Content -Raw -Path $TauriConfPath | ConvertFrom-Json
$Version = [string]$conf.version
if ([string]::IsNullOrWhiteSpace($Version)) {
    throw "Could not read version from $TauriConfPath"
}

Write-Host "[1/4] Building Gemini Island v$Version (NSIS installer + standalone binary)..."
Push-Location $RepoRoot
try {
    npm run tauri build -- --bundles nsis
    if ($LASTEXITCODE -ne 0) {
        throw "Tauri NSIS build failed with exit code $LASTEXITCODE"
    }
}
finally {
    Pop-Location
}

$PortableSrc = Join-Path $TargetReleaseDir "gemini-island.exe"
if (-not (Test-Path $PortableSrc)) {
    throw "Expected portable release binary not found at: $PortableSrc"
}

$InstallerSrc = Get-ChildItem -Path $NsisOutDir -Filter "*_${Version}_*-setup.exe" -File |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $InstallerSrc) {
    throw "Expected NSIS installer (*_${Version}_*-setup.exe) not found in: $NsisOutDir"
}

Write-Host "[2/4] Staging release artifacts in dist-release/ (local-only, gitignored)..."
if (Test-Path $ReleaseDir) {
    Remove-Item -Path $ReleaseDir -Recurse -Force
}
New-Item -ItemType Directory -Path $ReleaseDir | Out-Null

$SetupDestName = "Gemini-Island_${Version}_x64-setup.exe"
$PortableDestName = "gemini-island-portable.exe"
$SetupDestPath = Join-Path $ReleaseDir $SetupDestName
$PortableDestPath = Join-Path $ReleaseDir $PortableDestName

Copy-Item -Path $InstallerSrc.FullName -Destination $SetupDestPath -Force
Copy-Item -Path $PortableSrc -Destination $PortableDestPath -Force

Write-Host "[3/4] Generating SHA256SUMS.txt..."
$SetupHash = (Get-FileHash -Path $SetupDestPath -Algorithm SHA256).Hash.ToLowerInvariant()
$PortableHash = (Get-FileHash -Path $PortableDestPath -Algorithm SHA256).Hash.ToLowerInvariant()
$ChecksumsPath = Join-Path $ReleaseDir "SHA256SUMS.txt"
$ChecksumsContent = "$SetupHash  $SetupDestName`n$PortableHash  $PortableDestName`n"
[System.IO.File]::WriteAllText($ChecksumsPath, $ChecksumsContent, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "[4/4] Done! Staged local artifacts for v${Version}:"
$setupMb = [math]::Round((Get-Item $SetupDestPath).Length / 1MB, 2)
$portableMb = [math]::Round((Get-Item $PortableDestPath).Length / 1MB, 2)
Write-Host "  - $SetupDestName (${setupMb} MB)  sha256: $SetupHash"
Write-Host "  - $PortableDestName (${portableMb} MB)  sha256: $PortableHash"
Write-Host "  - SHA256SUMS.txt"
Write-Host ""
Write-Host "Output directory: $ReleaseDir"
Write-Host "(Local-only: nothing was pushed or published.)"
