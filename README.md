<div align="center">

# Sonora

**A native-feeling Apple Music desktop client for Windows 11**

[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-2021-DEA584?style=flat-square&logo=rust&logoColor=111111)](https://www.rust-lang.org/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?style=flat-square&logo=react&logoColor=111111)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.8-3178C6?style=flat-square&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Windows 11](https://img.shields.io/badge/Windows-11-0078D4?style=flat-square&logo=windows&logoColor=white)](https://www.microsoft.com/windows)
[![Release](https://img.shields.io/badge/Release-v0.1.0-FA2D48?style=flat-square)](../../releases/tag/v0.1.0)

*Catalog & library browsing, WebView2 Widevine CDM playback, Windows 11 Mica/Acrylic vibrancy, SQLite local persistence, Discord Rich Presence, and Last.fm scrobbling (`com.sonora.applemusic`).*

</div>

---

## Overview

**Sonora** pairs a Rust/Tauri v2 backend with a React 19 + TypeScript frontend to deliver a fast, responsive Apple Music experience tailored for Windows 11:

- **WebView2 Widevine CDM Playback:** Streams Apple Music through MusicKit JS v3 inside Windows WebView2's native Widevine CDM (`com.widevine.alpha`), supported by an embedded `axum` localhost origin/CORS helper (`src-tauri/src/native/proxy.rs`).
- **Zero-Developer-Account Auth & Vault:** Automatically extracts and validates the public ES256 Developer JWT (`AMPWebPlay` / `WebPlayKid`) from `music.apple.com` and stores `media-user-token` plus integration secrets in **Windows Credential Manager** via `keyring`.
- **SQLite Library & LRU Artwork Cache:** Persists synced library tracks, playlists, favorites, and user settings locally in bundled SQLite (`rusqlite`), supporting virtualized 10,000+ track tables and disk-cached artwork.
- **Native Windows 11 & Social Integrations:** Features Mica/Acrylic window vibrancy, Windows SMTC media controls (`souvlaki`), minimize-to-tray, global hotkeys, **Discord Rich Presence**, and **Last.fm** scrobbling.

---

## Feature Highlights

| Area | Implemented Capabilities |
| :--- | :--- |
| **Cinema Mode & Synced Lyrics** | Full-window Cinema Mode with fluid `clamp()` viewport scaling across any non-fullscreen or fullscreen window size; immediate `scrollTop = 0` reset on track switch before lyric sync or animation frames advance; native TTML syllable/line-level lyrics with LRCLIB fallback, timing offset adjustment, and smooth/normal display modes. |
| **Rich Artist & Album Pages** | Looping HLS & direct MP4 editorial banner videos when available; profile-style header fallback with a circular artist avatar and preserved artwork when no banner video exists; top-safe hero framing (`50% 0%` / `50% 4%`) to prevent head cropping; clickable artist and album names in playlist, album, and player bar views with catalog search fallback. |
| **Customization & Accessibility** | Discord-inspired settings persisted in SQLite: **Text Readability** (`12px–24px`), **UI Density** (`Compact` / `Default` / `Spacious`), **Track List Display** (`Default` 56px / `Compact` 42px), native **WebView2 Zoom** (`50%–200%` with `Ctrl` + `+`/`-`/`0`), non-destructive token-based **UI Saturation** (`0%–100%` keeping artwork/video vibrant unless custom color saturation is toggled), **High Contrast Mode** + Windows contrast sync, **HDR** (`Full Dynamic Range` / `Standard Range`), custom accent color, **Ambient Mesh Background** toggle, and **Floating Pill / Docked Bar** player layouts. |
| **Audio & Playback Engine** | Output device routing via `HTMLMediaElement.setSinkId`, **Streaming Bitrate Quality** (`High 256 kbps AAC` / `Standard`), configurable **Track Transition Fade** (`0–12s` single-stream volume ramp), **Sound Check** best-effort volume ceiling normalization, **Autoplay** default toggle, and a **10-Band Graphic Equalizer** with presets and transparent Widevine CDM capability reporting. |

---

## Architecture & Tech Stack

```text
sonora/
├── src/                        # Frontend (React 19, TypeScript, Zustand, Tailwind CSS)
│   ├── components/             # CinemaMode, LyricsPanel, TrackTable, ArtworkMedia, EqualizerModal, FloatingPlayerBar, MiniPlayer
│   ├── pages/                  # Home, Browse, Radio, Library, Search, ArtistPage, AlbumPage, PlaylistPage, SettingsPage
│   ├── stores/                 # settingsStore, playbackStore, libraryStore, authStore, uiStore
│   └── lib/                    # MusicKitBridge (musickit.ts), Tauri IPC & navigation resolvers (tauri.ts), color extraction
└── src-tauri/                  # Backend (Rust 2021, Tauri v2)
    └── src/
        ├── api/                # AppleMusicClient (reqwest), catalog/library endpoints, TTML & LRCLIB lyrics, Last.fm
        ├── auth/               # Public JWT scraper/validator, Apple ID WebView login, Windows Credential Manager vault
        ├── cache/              # Bundled SQLite (rusqlite) store & LRU artwork disk cache
        ├── commands/           # Typed Tauri IPC command handlers
        └── native/             # Mica/Acrylic vibrancy, SMTC (souvlaki), tray, global hotkeys, Discord RPC, axum CORS proxy
```

- **Frontend:** React 19, TypeScript 5.8, Zustand 5, React Router 7, Tailwind CSS 3, Framer Motion, TanStack Virtual, Hls.js, Phosphor Icons.
- **Backend:** Rust, Tauri v2, Reqwest, Axum, Tokio, Rusqlite (bundled), Keyring (Windows Credential Manager), Window Vibrancy, Souvlaki, Discord Rich Presence, Quick-XML.

---

## Installation

1. Open the [**Releases**](../../releases) page and download **`Sonora_0.1.0_x64-setup.exe`** from the **`v0.1.0`** release.
2. Run the NSIS installer on **Windows 11 (x64)** (Microsoft Edge WebView2 Runtime is pre-installed on Windows 11).
3. Launch **Sonora** and sign in with your Apple ID (or supply your `media-user-token` via Settings).

---

## Build from Source

### Prerequisites (Windows 11)

- **Rust** (`rustup` / `cargo` targeting `x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools / Community** (*Desktop development with C++* & Windows 10/11 SDK)
- **Node.js** (v20+) & **pnpm**
- **Microsoft Edge WebView2 Runtime**

### Commands

```powershell
# Install dependencies
pnpm install

# Run frontend unit/component tests
pnpm test

# Typecheck & build frontend bundle
pnpm build

# Run Rust tests & clippy lints
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Run in development mode (Vite + Tauri)
pnpm tauri dev

# Build Windows NSIS installer (src-tauri/target/release/bundle/nsis/Sonora_0.1.0_x64-setup.exe)
pnpm tauri build
```

---

## Widevine DRM & Audio Engine Notes

- **Widevine CDM Status:** Check **Settings → Account, JWT & Widevine DRM** to verify `Widevine CDM (com.widevine.alpha)` is active in WebView2.
- **Equalizer & Transitions:** When Widevine EME encrypts playback at the WebView2 CDM layer, browser policy isolates the protected `<audio>` element from Web Audio DSP nodes (`BiquadFilterNode`) and dual-stream crossfading. Sonora surfaces this transparently, persists your 10-band EQ profile for non-DRM streams, keeps output device routing (`setSinkId`) active, and implements single-stream transition fades and Sound Check peak capping cleanly.
