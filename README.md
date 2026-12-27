<div align="center">

<img src="docs/logo.png" alt="Gemini Island icon" width="84" height="84" />

# Gemini Island

**A lightweight, frosted-glass Dynamic Island for Windows 11.**

<p>
  <a href="../../releases/latest"><img src="https://img.shields.io/badge/Windows-11-0078D6?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11" /></a>
  <a href="../../releases/latest"><img src="https://img.shields.io/badge/Release-v1.0.0-6366F1?style=flat-square" alt="Latest Release v1.0.0" /></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Rust%20%2B%20Tauri-2.x-24C8D8?style=flat-square&logo=tauri&logoColor=white" alt="Rust + Tauri 2" /></a>
  <img src="https://img.shields.io/badge/RAM-%3C150%20MB-34D399?style=flat-square" alt="Low RAM Target" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-94A3B8?style=flat-square" alt="MIT License" /></a>
</p>

<p>
  <a href="../../releases/latest"><strong>Download Latest Release</strong></a> ·
  <a href="#features"><strong>Features</strong></a> ·
  <a href="#optional-extras"><strong>Setup &amp; Extras</strong></a> ·
  <a href="#build-from-source"><strong>Build from Source</strong></a>
</p>

<br />

<img src="docs/screenshots/hero-home.png" alt="Gemini Island Home — Frosted glass expanded pill with reactive eyes, clock, media status, and Bluetooth battery" width="760" />

</div>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/inline-volume.png" alt="Inline Media Pill and Vertical Hover Volume Slider" width="100%" />
      <br />
      <strong>Inline Media &amp; Vertical Volume</strong><br />
      Smoothly morphs in place when audio starts with native SMTC controls, live visualizer, and a vertical hover volume slider (0–100% native, or up to 150% with Equalizer APO).
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/music-bluetooth.png" alt="Music Tab with Synced Lyrics and Bluetooth Battery" width="100%" />
      <br />
      <strong>Music &amp; Native Bluetooth Battery</strong><br />
      Displays album art, playback controls, synced lyrics, and live Windows PnP battery percentage for connected headphones or earbuds—no vendor bloatware required.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/lockin-summary.png" alt="Lock-In Mode Sand Timer Summary" width="100%" />
      <br />
      <strong>Lock-In Timer &amp; Sand Summary</strong><br />
      Track focused study sessions with break/water nudges and a cumulative time-share breakdown grouped by class or extracurricular tag.
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/study-toolkit.png" alt="Class-Synced Study Toolkit" width="100%" />
      <br />
      <strong>Class-Synced Study Panel</strong><br />
      Keep course quick links, upcoming deadlines, an <em>Ask Later</em> scratchpad with one-click <strong>Send to Gemini</strong>, and a quick Spotify Study launcher in one view.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tray-ready.png" alt="Drag-and-Drop File Tray to Gmail" width="100%" />
      <br />
      <strong>Drag-and-Drop File Tray to Gmail</strong><br />
      Drop files directly onto the pill to swallow, stage, and open a ready-to-send Gmail draft with attachments in your preferred browser.
    </td>
    <td width="50%" valign="top">
      <br />
      <strong>Also Included</strong><br />
      • <strong>Clear Frosted Glass &amp; Obsidian</strong> finishes with real in-memory GDI backdrop capture.<br />
      • <strong>Expressive Companion Eyes</strong> that track your cursor, react to audio peaks, and celebrate completed tasks.<br />
      • <strong>Google Calendar &amp; Tasks</strong> weekly agenda with Windows DPAPI-encrypted local OAuth tokens.<br />
      • <strong>Universal Taskbar Alignment</strong> across stock Windows 11 taskbars, Windhawk docks, and 100%–200% DPI scales.<br />
      • <strong>Isolated Demo Mode</strong> (<code>--demo</code>) for clean, zero-personal-data showcases.
    </td>
  </tr>
</table>

---

## Built Lightweight

Designed as a native Windows utility first—staying out of the way while consuming minimal resources.

| Engineering Choice | How It Works |
| --- | --- |
| **Compact Native Binary** | Standalone Rust + Tauri 2 release executable (`~5.4 MB`, zero bundled Node runtime) |
| **Low-RAM Discipline** | Targets `<150 MB` idle footprint via WebView2 `COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW`, on-demand tab polling, and a cached 6×–8× downscaled JPEG frosted pill strip |
| **Native Win32 Integration** | Direct `windows` / `windows-sys` calls for Core Audio (WASAPI), PnP Bluetooth battery properties, `WDA_EXCLUDEFROMCAPTURE` GDI `BitBlt`, `Shell_TrayWnd` Z-order hooks, and dynamic `WS_EX_TRANSPARENT` click-through hit-testing |
| **Keyless Weather Failover** | Multi-provider Rust weather client combining NOAA NWS, MET Norway, and Open-Meteo with zero API keys required |
| **Local-First Privacy** | All preferences, notes, sand totals, and DPAPI-encrypted tokens live strictly in `%APPDATA%\gemini-island\` |

---

## Installation

1. Download the latest build from **[Releases](../../releases/latest)** — choose either the **portable `gemini-island.exe`** or the **installer** (`_x64-setup.exe` / `.msi`).
2. Launch **Gemini Island** — it anchors cleanly along your taskbar and sits quietly in the system tray (no Alt+Tab clutter).
3. Right-click the tray icon anytime to toggle visibility, switch **Glass / Obsidian**, adjust **Position & Offset**, or quit cleanly.

---

<a id="optional-extras"></a>

## Setup & Optional Extras

Gemini Island works completely out of the box. Expand any section below if you want extra integrations or troubleshooting tips.

<details>
<summary><strong>Windows SmartScreen ("Windows protected your PC")</strong></summary>

<br />

Because this is an unsigned indie build, Windows may display a SmartScreen prompt on first launch. Click **More info → Run anyway** to start the app.

All Windows 11 machines ship with Microsoft Edge WebView2 Runtime pre-installed. If a machine ever reports it missing, install the official [Evergreen WebView2 Bootstrapper](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).

</details>

<details>
<summary><strong>Optional: 150% Volume Boost with Equalizer APO</strong></summary>

<br />

By default, Gemini Island caps volume at `100%` using native Windows Core Audio (WASAPI). To unlock the amber `100%–150%` (+12 dB) boost zone:

1. Install **[Equalizer APO](https://sourceforge.net/projects/equalizerapo/)**.
2. Select your primary speakers/headphones in the **Configurator** and reboot when prompted.
3. Relaunch Gemini Island—the boost zone unlocks automatically and resets cleanly on exit.

If Equalizer APO's config folder isn't writable, run this in an **Administrator** PowerShell window:

```powershell
icacls "C:\Program Files\EqualizerAPO\config" /grant "${env:USERNAME}:(OI)(CI)M" /T
```

</details>

<details>
<summary><strong>Optional: Connecting Google Calendar &amp; Gmail Drafts (Personal Mode)</strong></summary>

<br />

Create a free personal OAuth Desktop Client so calendar events, tasks, and dragged file drafts sync straight to your own Google account—zero domain, no server, and no 7-day token expiry in Personal use:

1. Open **[Google Cloud Console](https://console.cloud.google.com/)** and create a project (e.g., `Gemini Island`).
2. Enable **Google Calendar API** and **Gmail API** under **APIs &amp; Services → Library**.
3. Under **Google Auth Platform → Audience**, choose **External** (Personal/Testing) and add your Gmail address as a Test User.
4. Under **Google Auth Platform → Clients**, create a **Desktop app** client and copy the **Client ID** and **Client Secret**.
5. Open the **Calendar** tab inside Gemini Island, paste both values, and click **Connect Google**. Tokens are stored locally and encrypted with **Windows DPAPI**.

</details>

<details>
<summary><strong>Troubleshooting / Custom Taskbar Positioning</strong></summary>

<br />

- Gemini Island auto-detects taskbar height via `SPI_GETWORKAREA` across stock Windows 11 taskbars, custom Windhawk docks, and 100%–200% DPI scaling.
- Right-click the tray icon → **Adjust Position/Offset** to switch between **Bottom-Left** and **Bottom-Right** presets or fine-tune X/Y pixel offsets.
- Press `Esc` while the panel is open to collapse, or use the tray icon → **Toggle Pill** to hide/show instantly.
- To preview without touching personal data, run `gemini-island.exe --demo` (or `.\scripts\launch-demo.ps1`).

</details>

---

## Build from Source

**Prerequisites:** [Node.js 20+](https://nodejs.org/), [Rust (MSVC toolchain)](https://rustup.rs/), and Microsoft Edge WebView2 (pre-installed on Windows 11) with Visual Studio C++ Build Tools.

```powershell
npm install
npm run tauri build
```

> Pass `npm run tauri build -- --no-bundle` if you only want the standalone portable `src-tauri/target/release/gemini-island.exe`.

---

<div align="center">

Released under the [MIT License](LICENSE).

</div>
