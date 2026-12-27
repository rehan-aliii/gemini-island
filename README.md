<div align="center">

# Gemini Island

**Lightweight frosted-glass Dynamic Island for Windows 11 — built with Rust & Tauri 2.**

Reactive companion eyes, live frosted glass backdrop capture, inline media & volume controls, Bluetooth battery readout, Lock-In focus sand timer, Study toolkit, and drag-and-drop Gmail drafts — all in a sub-150 MB native desktop pill.

[![Windows 11](https://img.shields.io/badge/Windows-11-0078D6?style=flat-square&logo=windows11&logoColor=white)](https://github.com/rehan-aliii/gemini-island/releases/latest)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8D8?style=flat-square&logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=black)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=black)](https://react.dev/)
[![RAM](https://img.shields.io/badge/RAM-%3C150%20MB-34D399?style=flat-square)](#architecture)
[![License: MIT](https://img.shields.io/badge/License-MIT-white?style=flat-square)](LICENSE)

<!-- Drop demo.mp4 here on GitHub -->

</div>

---

## Highlights

- **Real Clear Frosted Glass** — Captures the pixels directly behind the pill via Win32 GDI (`BitBlt` + `WDA_EXCLUDEFROMCAPTURE`) in memory with zero disk writes, paired with an optional **Obsidian** dark finish.
- **Expressive Reactive Eyes** — Cursor-tracking companion eyes that blink, react to audio peaks, bounce on tab switches, scan smoothly during AI coding sessions, and celebrate completed tasks.
- **Sub-150 MB RAM Footprint** — Low-overhead WebView2 tuning + dynamic `COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW` throttling when idle.
- **Inline Media & Vertical Hover Volume** — Live Windows SMTC playback controls (`Prev` / `Play` / `Next`) and a vertical hover volume slider (0–100% native WASAPI, or up to **150% boost** with optional Equalizer APO).
- **Bluetooth Battery Readout** — Queries Windows PnP device properties to display connected headset/earbud battery percentage without vendor bloatware.
- **Universal Taskbar & Multi-DPI Alignment** — Auto-detects taskbar height and work area via `SystemParametersInfoW(SPI_GETWORKAREA)` across stock Windows 11 taskbars and custom Windhawk docks at 100%, 125%, 150%, or 200% DPI scaling, with `Bottom-Left` / `Bottom-Right` presets and fine pixel offset sliders.
- **Lock-In Mode & Cumulative Sand Timer** — Focus sessions with customizable break/water nudges and a visual sand vessel that accumulates focus time by class or extracurricular tag.
- **Study Toolkit** — Quick notes, links, deadlines, and a one-click `Send to Gemini` action (opens the installed Windows Gemini app, or falls back seamlessly to `gemini.google.com`).
- **Drag-and-Drop File Swallow to Gmail** — Drop files straight onto the pill to watch the smooth swallow → rolling progress mini-orb → Gmail draft flow, opening directly in your default (or chosen) browser.
- **Built-in Demo Mode (`--demo`)** — Record clean showcase videos with realistic sample data and zero personal information exposed.

---

## Installation (For Non-Technical Users)

1. Go to the **[Latest Release](https://github.com/rehan-aliii/gemini-island/releases/latest)**.
2. Download either:
   - **Installer** (`Gemini Island_1.0.0_x64-setup.exe` or `.msi`) — recommended for most users.
   - **Portable `.exe`** (`gemini-island.exe`) — run directly from any folder, no install needed.
3. Launch **Gemini Island**. It will anchor cleanly along your taskbar and appear in your system tray (bottom-right overflow menu).

> **Windows SmartScreen note:** Because this is an unsigned indie build, Windows may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway** to start the app.

> **WebView2 prerequisite:** Microsoft Edge WebView2 Runtime is pre-installed on all Windows 11 PCs. If a machine ever reports it missing, install the official Evergreen Bootstrapper from [Microsoft's WebView2 Download Page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).

### Right-Click System Tray Menu

- **Toggle Pill** — Show or hide Gemini Island instantly.
- **Switch Glass / Obsidian** — Toggle between clear frosted glass and dark obsidian finishes.
- **Adjust Position/Offset** — Open **Position & Preferences** (`Bottom-Left` / `Bottom-Right`, X/Y sliders, Gmail browser selector, and optional Antigravity tab toggle).
- **Quit** — Cleanly resets any active Equalizer APO boost and exits.

---

## Optional Extras Setup Guide

Gemini Island works completely out-of-the-box with zero extra installs. The integrations below are 100% optional.

### 1. 150% Volume Boost (Equalizer APO)

Without Equalizer APO, Gemini Island cleanly caps volume at `100%` using native Windows Core Audio (WASAPI). To unlock the amber `100%–150%` (+12 dB) boost zone:

1. Download and install **[Equalizer APO](https://sourceforge.net/projects/equalizerapo/)**.
2. During setup, select your primary speakers/headphones in **Configurator** and reboot Windows when prompted.
3. Relaunch Gemini Island — the `100%–150%` boost zone unlocks automatically.

*(If Gemini Island says the Equalizer APO config folder isn't writable, run this one-line fix in an **Administrator** PowerShell window:)*

```powershell
icacls "C:\Program Files\EqualizerAPO\config" /grant "${env:USERNAME}:(OI)(CI)M" /T
```

### 2. Google Calendar & Gmail Drag-and-Drop Drafts

Create a free personal OAuth Desktop Client so your calendar, tasks, and dragged file drafts sync straight to your own Google account — no server, no domain required, and no 7-day token expiry when configured in **Personal** mode:

1. Open the **[Google Cloud Console](https://console.cloud.google.com/)** and create a new project (e.g., `Gemini Island`).
2. Enable both **Google Calendar API** and **Gmail API** under **APIs & Services → Library**.
3. Go to **Google Auth Platform → Audience** and choose **External** (or **Personal/Testing** — add your own Gmail address as a Test User, and keep it for personal use).
4. Under **Google Auth Platform → Clients**, click **Create Client → Desktop app** and copy your **Client ID** and **Client Secret**.
5. Open the **Calendar** tab inside Gemini Island, paste your Client ID and Client Secret, and click **Connect Google**. Tokens are stored locally and encrypted with **Windows DPAPI**.

> **Privacy:** Your OAuth credentials and tokens never leave your PC. All data lives locally in `%APPDATA%\gemini-island\`.

---

## Demo Mode (Recording Showcase Videos)

Launch Gemini Island in an isolated, read-only **Demo Mode** that never reads or writes `%APPDATA%\gemini-island\`:

```powershell
.\scripts\launch-demo.ps1
```

Or run the binary directly with the flag:

```powershell
.\gemini-island.exe --demo
```

To turn a raw screen recording into a crisp 60fps MP4 (for LinkedIn & GitHub) and an optimized palette-generated GIF (requires `ffmpeg`):

```powershell
.\scripts\polish-demo.ps1 -InputFile .\raw-demo.mp4
```

*(Install `ffmpeg` anytime with `winget install Gyan.FFmpeg`.)*

---

## Architecture

| Layer | Tech Stack |
| --- | --- |
| **Desktop Shell** | [Tauri 2](https://tauri.app/) (native WebView2, low-memory runtime flags, system tray) |
| **Backend** | Rust 2021, Win32 APIs (`windows` / `windows-sys`): Core Audio (WASAPI), PnP Bluetooth battery, GDI `BitBlt` frosted backdrop, DPAPI encryption, `SPI_GETWORKAREA` multi-DPI taskbar alignment |
| **Frontend** | React 19, TypeScript, Tailwind CSS v4, Framer Motion, Lucide Icons |
| **Data & Weather** | Local `%APPDATA%\gemini-island\` JSON + DPAPI; keyless multi-provider weather (NOAA / NWS, MET Norway, Open-Meteo) |

## Build From Source

**Prerequisites:** [Node.js 20+](https://nodejs.org/), [Rust (MSVC toolchain)](https://rustup.rs/), and Visual Studio Build Tools with C++ Desktop Development.

```powershell
git clone https://github.com/rehan-aliii/gemini-island.git
cd gemini-island
npm install

# Standalone portable executable
npm run tauri build -- --no-bundle

# Full release bundle (NSIS / MSI installers + portable exe)
npm run tauri build
```

Output binaries appear in:
- `src-tauri/target/release/gemini-island.exe`
- `src-tauri/target/release/bundle/nsis/` and `msi/`

---

## License

Released under the [MIT License](LICENSE).
