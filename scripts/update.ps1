$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ExePath = Join-Path $RepoRoot "src-tauri\target\release\gemini-island.exe"
$CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

Write-Host "[1/3] Stopping running gemini-island.exe (if any)..."
Get-Process -Name "gemini-island" -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

Write-Host "[2/3] Building standalone release executable..."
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

if (-not (Test-Path $ExePath)) {
    throw "Expected release binary not found at: $ExePath"
}

Write-Host "[3/3] Relaunching gemini-island.exe detached..."
$WorkDir = Split-Path -Parent $ExePath
$launch = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{
    CommandLine      = "`"$ExePath`""
    CurrentDirectory = $WorkDir
}
if ($launch.ReturnValue -ne 0) {
    throw "Failed to launch gemini-island.exe (WMI ReturnValue: $($launch.ReturnValue))"
}

Start-Sleep -Seconds 2
$proc = Get-Process -Name "gemini-island" -ErrorAction SilentlyContinue
if ($proc) {
    $privateMb = [math]::Round(($proc | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 1)
    Write-Host "Updated and running (PID: $($proc.Id -join ', '), Private RAM: ${privateMb} MB)."
} else {
    Write-Warning "gemini-island.exe was launched but is not currently listed in Get-Process."
}
