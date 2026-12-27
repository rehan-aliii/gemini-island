<#
.SYNOPSIS
    Converts a raw screen recording into a crisp 60fps MP4 and optimized GIF.
.DESCRIPTION
    Uses ffmpeg (if installed) to generate:
      - `<name>-showcase.mp4` (H.264, yuv420p, 60fps, faststart for LinkedIn & GitHub)
      - `<name>-showcase.gif` (two-pass palettegen/paletteuse optimized GIF)
.EXAMPLE
    .\scripts\polish-demo.ps1 -InputFile .\raw-demo.mp4
    .\scripts\polish-demo.ps1 -InputFile .\raw-demo.mkv -Fps 24 -GifWidth 720
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$InputFile,
    [string]$OutputDir = "",
    [int]$Mp4Fps = 60,
    [int]$GifFps = 20,
    [int]$GifWidth = 800,
    [int]$Crf = 18
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $InputFile)) {
    throw "Input file not found: $InputFile"
}

$ffmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
if (-not $ffmpeg) {
    Write-Warning "ffmpeg is not installed or not on PATH."
    Write-Host "Install it on Windows with:"
    Write-Host "  winget install Gyan.FFmpeg"
    Write-Host "Then restart PowerShell and re-run this script."
    exit 1
}

$ResolvedInput = (Resolve-Path $InputFile).Path
$BaseName = [System.IO.Path]::GetFileNameWithoutExtension($ResolvedInput)
if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = [System.IO.Path]::GetDirectoryName($ResolvedInput)
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$Mp4Out = Join-Path $OutputDir "$BaseName-showcase.mp4"
$GifOut = Join-Path $OutputDir "$BaseName-showcase.gif"
$Palette = Join-Path ([System.IO.Path]::GetTempPath()) "gemini-island-palette-$PID.png"

try {
    Write-Host "[1/3] Encoding 60fps H.264 MP4 -> $Mp4Out"
    & $ffmpeg.Source -y -i $ResolvedInput `
        -vf "fps=$Mp4Fps,scale=trunc(iw/2)*2:trunc(ih/2)*2" `
        -c:v libx264 -preset slow -crf $Crf -pix_fmt yuv420p `
        -movflags +faststart -an `
        $Mp4Out
    if ($LASTEXITCODE -ne 0) { throw "MP4 encoding failed." }

    Write-Host "[2/3] Generating optimized GIF palette..."
    & $ffmpeg.Source -y -i $Mp4Out `
        -vf "fps=$GifFps,scale=${GifWidth}:-1:flags=lanczos,palettegen=stats_mode=diff" `
        $Palette
    if ($LASTEXITCODE -ne 0) { throw "Palette generation failed." }

    Write-Host "[3/3] Rendering optimized GIF -> $GifOut"
    & $ffmpeg.Source -y -i $Mp4Out -i $Palette `
        -lavfi "fps=$GifFps,scale=${GifWidth}:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle" `
        $GifOut
    if ($LASTEXITCODE -ne 0) { throw "GIF rendering failed." }

    $mp4Mb = [math]::Round((Get-Item $Mp4Out).Length / 1MB, 2)
    $gifMb = [math]::Round((Get-Item $GifOut).Length / 1MB, 2)
    Write-Host ""
    Write-Host "Done!"
    Write-Host "  MP4: $Mp4Out ($mp4Mb MB)"
    Write-Host "  GIF: $GifOut ($gifMb MB)"
}
finally {
    if (Test-Path $Palette) { Remove-Item $Palette -Force -ErrorAction SilentlyContinue }
}
