<div align="center">

<img src="./site/logo.png" width="76" height="76" alt="Sonora logo" />

# Sonora

**An open-source, native-feeling Apple Music desktop client for Windows 11.**

[![License: MIT](https://img.shields.io/badge/License-MIT-FA2D48?style=flat-square)](./LICENSE)
[![Website](https://img.shields.io/badge/Website-notanlee.github.io%2Fsonora-121211?style=flat-square)](https://notanlee.github.io/sonora/)
[![Release](https://img.shields.io/badge/Release-v0.1.1-FA2D48?style=flat-square)](https://github.com/notanlee/sonora/releases/latest)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=111111)](https://www.rust-lang.org/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=111111)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.8-3178C6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Windows 11](https://img.shields.io/badge/Windows-11-0078D4?style=flat-square&logo=windows&logoColor=white)](https://www.microsoft.com/windows)

[**Showcase Website**](https://notanlee.github.io/sonora/) · [**Download Installer**](https://github.com/notanlee/sonora/releases/latest) · [**Privacy Policy**](https://notanlee.github.io/sonora/privacy/) · [**Report an Issue**](https://github.com/notanlee/sonora/issues)

</div>

---

## Overview

**Sonora** (`com.sonora.applemusic`) pairs a **Rust / Tauri v2** native backend with a **React 19 + TypeScript** frontend to deliver a fast, customizable Apple Music desktop client engineered for **Windows 11**.

Instead of bundling a bloated standalone Chromium shell or scraping unofficial web UIs, Sonora runs directly on Windows 11's built-in **Microsoft Edge WebView2** runtime with hardware **Widevine CDM (`com.widevine.alpha`)** DRM playback, a local **SQLite (`rusqlite`)** catalog/playlist cache, **Windows Credential Manager** secret storage (`keyring`), Mica/Acrylic window vibrancy, SMTC media keys, Discord Rich Presence, and Last.fm scrobbling.

---

## Key Architecture & Features

### 1. Playback Engine & Track-Switch Synchronization
- **WebView2 Widevine CDM Playback (`src/lib/musickit.ts`):** Streams Apple Music via MusicKit JS v3 inside WebView2 with an embedded `axum` localhost origin/CORS helper (`src-tauri/src/native/proxy.rs`) and native StoreKit token seeding.
- **Zero-Desync Track Switching (`src/stores/playbackStore.ts`):** All queue, skip, shuffle, repeat, and track-click mutations are serialized through an operation queue (`opChain`) and gated by monotonic request IDs (`latestBridgeReqId` / `activePlayReqId`) so rapid clicks or overlapping skips never play one track while displaying another.
- **Multi-Track Preloading & Caching:** MusicKit queues are precached ahead of transitions, while upcoming track lyrics and artwork palettes are prefetched in the background.
- **Audio Controls (`SettingsPage.tsx`, `EqualizerModal.tsx`):**
  - Output device selection via `HTMLMediaElement.setSinkId` with automatic fallback if a device disconnects.
  - Streaming bitrate selector (`High 256 kbps AAC` / `Standard`).
  - Configurable **Track Transition Fade** (`0–12s` smooth single-stream volume ramp).
  - **Sound Check** best-effort peak normalization ceiling and **Autoplay** default toggle.
  - **10-Band Graphic Equalizer** with presets and transparent Widevine EME DRM status reporting.

### 2. Synced Lyrics & Full-Window Cinema Mode
- **Apple Music TTML & LRCLIB Fallback (`src-tauri/src/api/lyrics.rs`, `lrclib.rs`):** Supports syllable-by-syllable karaoke timing (`apple_syllable`), line-synced TTML (`apple_line`), and LRCLIB synced/plain fallback, plus a live `±5000ms` timing offset tuner.
- **60fps Clock & Smooth / Normal Modes (`src/components/LyricsPanel.tsx`):** Syncs word sweeps to MusicKit's hardware playback clock via `requestAnimationFrame`, offering **Smooth** (gradient fill + progressive background blur + instrumental waiting dots) and **Normal** modes.
- **Upfront Line Sizing & Active Highlight (`src/lib/lyricsSizing.ts`):** Computes each line's fitted font size on initial render (and on container resize via `ResizeObserver`) so long lines never rewrap or jump mid-song, while scaling the active line smoothly (`transform: scale`) from `origin-left` whenever playback reaches it.
- **Instant Track-Switch Reset:** Switching tracks immediately resets lyric scroll position (`scrollTop = 0`) and position counters without waiting for the next lyric line or animation frame.
- **Fluid Cinema Mode (`src/components/CinemaMode.tsx`):** Continuous `clamp()` viewport scaling across both windowed resizes and `F11` fullscreen, with ambient extracted-color mesh gradients (`MeshGradient.tsx`), animated album cover video (`ArtworkMedia.tsx`), and interactive scrub/transport controls.

### 3. Artist Pages, Albums & Full Playlist Customization
- **Dynamic Artist Pages (`src/pages/ArtistPage.tsx`):**
  - Renders looping HLS (`.m3u8` via `hls.js`) or direct `.mp4` editorial banner videos with top-safe `object-position` framing (`50% 0%` / `50% 4%`) when an artist has a motion banner.
  - Automatically switches to a clean bannerless profile header with a circular artist avatar, editorial name artwork logo (or crisp display typography fallback), genre pill, and top-songs play button when an artist has no video banner.
- **Clickable Metadata Navigation (`src/components/TrackTable.tsx`, `src/lib/tauri.ts`):** Clicking artist or album names in playlists, albums, or the player bar navigates directly to the corresponding Artist or Album page (with multi-artist parsing and catalog search fallback).
- **Playlist Creation, Editing & Reordering (`src/components/PlaylistModal.tsx`, `src/pages/PlaylistPage.tsx`):**
  - Create playlists, rename titles, edit plain-text descriptions, and upload custom cover artwork (`data:` URLs validated up to 2 MB for PNG/JPEG/WebP/GIF).
  - Add tracks from context menus, sidebar targets, or the in-page song picker; remove specific track occurrences; and reorder tracks via drag-and-drop or accessible keyboard move buttons.
  - Syncs playlist mutations to the Apple Music API when supported and automatically falls back cleanly to local SQLite overlays (`playlist_customizations` in `src-tauri/src/cache/db.rs`) if the API returns offline or unsupported responses (`400`/`403`/`404`/`405`/`500`/`501`/`502`/`503`).

### 4. Discord-Style Customization & Accessibility
All appearance options are persisted locally in SQLite and applied live (`src/pages/SettingsPage.tsx`, `src/stores/settingsStore.ts`):
- **Text Readability:** Root font size slider (`12px–24px`).
- **Visual Density & Track Rows:** Switch between `Compact`, `Default`, and `Spacious` UI density, plus `Default` (56px) or `Compact` (42px) track list rows.
- **Zoom Level:** Native WebView2 zoom (`50%–200%`) with `Ctrl` + `+` / `-` / `0` keyboard shortcuts.
- **Color, Saturation & Contrast:** Non-destructive token-based UI saturation (`0%–100%`) with optional custom-color saturation, **High Contrast Mode** + Windows OS contrast sync, **HDR Mode** (`Full Dynamic Range` / `Standard Range`), custom accent color picker, **Ambient Mesh Background** toggle, and **Floating Pill / Docked Bar** player layout.

### 5. Windows 11 Native & Social Integrations
- **Windows 11 Shell:** Mica / Acrylic window vibrancy (`src-tauri/src/native/vibrancy.rs`), custom frameless titlebar, system tray minimize-to-tray (`tray.rs`), Windows SMTC hardware media keys (`smtc.rs`), and global hotkeys (`hotkeys.rs`) with 80ms duplicate-event suppression.
- **Mini-Player (`src/components/MiniPlayer.tsx`):** Always-on-top compact window with native DWM rounded corners, blurred album backdrop, interactive scrub bar, Up Next drawer, and synced lyrics drawer.
- **Discord Rich Presence & Last.fm (`discord.rs`, `lastfm.rs`):** Live playing track/artist/album/artwork/timer status in Discord plus automatic Last.fm scrobbling & Love sync.
- **Zero-Developer-Account Auth (`src-tauri/src/auth/`):** Extracts Apple Music's public ES256 `AMPWebPlay` Developer JWT automatically and stores your Apple `media-user-token` and Last.fm credentials in **Windows Credential Manager**.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl` + `=` / `+` | Zoom interface in |
| `Ctrl` + `-` | Zoom interface out |
| `Ctrl` + `0` | Reset zoom to `100%` |
| `F11` (in Cinema Mode) | Toggle fullscreen Cinema Mode |
| System Media Keys | Play / Pause, Next, Previous (via Windows SMTC & Global Hotkeys) |

---

## Repository Architecture

```text
sonora/
├── .github/workflows/pages.yml  # GitHub Pages deployment workflow for site/
├── site/                        # Showcase landing page + Privacy Policy (GitHub Pages)
├── src/                         # Frontend (React 19, TypeScript, Zustand, Tailwind CSS)
│   ├── __tests__/               # Vitest unit & regression suites
│   ├── components/              # CinemaMode, LyricsPanel, MiniPlayer, TrackTable, ArtworkMedia, PlaylistModal, EqualizerModal, FloatingPlayerBar
│   ├── pages/                   # HomePage, BrowsePage, RadioPage, LibraryPage, SearchPage, ArtistPage, AlbumPage, PlaylistPage, SettingsPage
│   ├── stores/                  # settingsStore, playbackStore, libraryStore, authStore, uiStore
│   └── lib/                     # MusicKitBridge (musickit.ts), Tauri IPC & navigation resolvers (tauri.ts), lyricsSizing.ts, colorExtract.ts
└── src-tauri/                   # Backend (Rust 2021, Tauri v2)
    └── src/
        ├── api/                 # AppleMusicClient, catalog/library endpoints, TTML & LRCLIB lyrics, Last.fm
        ├── auth/                # Public JWT extractor, Apple ID WebView login window, Windows Credential Manager vault
        ├── cache/               # Bundled SQLite store (rusqlite) & LRU artwork disk cache
        ├── commands/            # Typed Tauri IPC command handlers
        └── native/              # Mica/Acrylic vibrancy, SMTC, system tray, global hotkeys, Discord RPC, axum localhost proxy
```

### Tech Stack
- **Frontend:** React 19, TypeScript 5.8, Vite 7, Zustand 5, React Router 7, Tailwind CSS 3, Framer Motion, TanStack Virtual, Hls.js, Phosphor Icons, Vitest + Testing Library.
- **Backend:** Rust 2021, Tauri v2, Reqwest, Axum, Tokio, Rusqlite (bundled SQLite), Keyring (Windows Credential Manager), Window Vibrancy, Souvlaki, Discord Rich Presence, Quick-XML.

---

## Installation (Windows 11)

1. Go to [**Releases**](https://github.com/notanlee/sonora/releases/latest) and download **`Sonora_0.1.1_x64-setup.exe`**.
2. Run the NSIS installer on **Windows 11 (x64)** (Microsoft Edge WebView2 Runtime is built into Windows 11).
3. Launch **Sonora** and sign in with your Apple ID (or paste your `media-user-token` in **Settings**).

---

## Build from Source

### Prerequisites
- **Windows 11 (x64)**
- **Rust** (`rustup` / `cargo` on `stable-x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools / Community** (*Desktop development with C++* + Windows 10/11 SDK)
- **Node.js** (v20+) & **pnpm**
- **Microsoft Edge WebView2 Runtime**

### Commands (PowerShell)

```powershell
# Install workspace dependencies
pnpm install

# Run TypeScript typecheck and Vitest test suite
pnpm typecheck
pnpm test

# Run Rust tests and strict clippy lints
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Launch development build
pnpm tauri dev

# Build release binary & NSIS installer
# (Close any running sonora.exe first so Cargo can overwrite the target binary)
Stop-Process -Name sonora -Force -ErrorAction SilentlyContinue
pnpm tauri build
```

Built artifacts are placed in:
- `src-tauri/target/release/sonora.exe`
- `src-tauri/target/release/bundle/nsis/Sonora_0.1.1_x64-setup.exe`

---

## Widevine DRM & Privacy Notes

- **Widevine CDM & Equalizer:** Verify DRM readiness in **Settings → Account, JWT & Widevine DRM** (`com.widevine.alpha`). When WebView2 protects EME streams inside the Widevine CDM, browser security policy prevents Web Audio `BiquadFilterNode` tapping and dual-stream `<audio>` crossfading; Sonora keeps output device routing (`setSinkId`), Sound Check peak capping, and smooth single-stream transition fades working while saving your 10-band EQ preset for non-DRM streams.
- **Privacy:** Sonora contains zero ads, zero telemetry, and zero third-party analytics. Apple Music tokens and Last.fm keys remain in Windows Credential Manager and local SQLite cache. Read the full [**Privacy Policy**](https://notanlee.github.io/sonora/privacy/).
- **Trademark Notice:** Sonora is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Apple Inc. Apple Music is a trademark of Apple Inc.

---

## License

Released under the [**MIT License**](./LICENSE) — Copyright © 2026 An Le (`notanlee`).
