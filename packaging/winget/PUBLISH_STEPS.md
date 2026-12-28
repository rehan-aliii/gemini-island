# Publishing Gemini Island to `microsoft/winget-pkgs`

> **Do NOT run these steps until `v2.0.0` is officially released on GitHub** with the matching `Gemini-Island_2.0.0_x64-setup.exe` and `SHA256SUMS.txt` assets uploaded to the GitHub Release.

## 1. Validate the generated manifests locally

```powershell
winget validate --manifest ".\packaging\winget\manifests\2.0.0"
```

Confirm it reports **Manifest validation succeeded** with zero errors.

## 2. Regenerate against the final tagged `v2.0.0` installer (if rebuilt)

```powershell
.\scripts\build-release.ps1
.\scripts\generate-winget.ps1 -Version "2.0.0"
```

This updates the exact `InstallerSha256` and `InstallerUrl` pointing to:
`https://github.com/rehan-aliii/gemini-island/releases/download/v2.0.0/Gemini-Island_2.0.0_x64-setup.exe`

## 3. Submit to `microsoft/winget-pkgs`

Using **wingetcreate** (recommended):

```powershell
wingetcreate submit --token <YOUR_GITHUB_PAT> ".\packaging\winget\manifests\2.0.0"
```

Or manually via fork + PR:
1. Fork `https://github.com/microsoft/winget-pkgs`.
2. Copy `packaging/winget/manifests/2.0.0/*.yaml` into:
   `manifests/r/rehan-aliii/GeminiIsland/2.0.0/`
3. Open a pull request titled `New package: rehan-aliii.GeminiIsland version 2.0.0` (or `Update: ...` for future releases).
