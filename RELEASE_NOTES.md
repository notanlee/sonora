# Sonora — Commit & Release Documentation (`v0.1.1` / Unreleased)

> **Status:** Ready for review. All changes are local in `d:\New folder (2)`.  
> **Version note:** `package.json`, `src-tauri/tauri.conf.json`, and `src-tauri/Cargo.toml` are currently at `0.1.0`; bump the version to `0.1.1` when cutting the tagged release.

---

## 1. Suggested Git Commit Message(s)

### Option A — Single Combined Commit (Matches Repository History Style)

```text
feat: fix >100-track playlist loading, update Sonora logo, and simplify UI

- Fix >100-track Apple Music library and catalog playlist pagination end-to-end:
  - Normalize relative/query-only `next` cursors and deduplicate percent-encoded query keys in `AppleMusicClient`
  - Add 400 `include` fallback, adaptive `<100` page-size handling, sequential `next` tail traversal (up to 50,000 tracks), and bounded chunk retries with strict error propagation
  - Advance library sync offsets by actual returned item count (`offset += count`)
  - Guard SQLite `load_or_fetch_playlist_base` and `get_playlist_details` against summary or legacy 100-track cache truncation
  - Sync `useLibraryStore.playlists` for library playlists via `upsertLoadedPlaylist` (keeping non-library catalog playlists isolated from `playlists` / `Sidebar`) and surface diagnostic toasts on `PlaylistPage` refresh failures
- Introduce the new crimson-coral squircle + acoustic S-wave Sonora logo across SVG (`public/sonora-logo.svg`, `SonoraLogo.tsx`), Windows/Tauri bundle icons (`src-tauri/icons/*`), web favicon, `site/`, and `README.md`
- Simplify the desktop UI by replacing double-bezel nesting on dense grids and settings cards with single-surface hairline cards, removing redundant header eyebrow pills and rainbow search category tiles, deduplicating the titlebar mini-player button, and tightening sidebar and player bar chrome
- Add Rust mock-HTTP/SQLite pagination tests and Vitest suites (`r1-playlist-pagination.test.tsx`, `r2-r3-logo-and-ui.test.tsx`, `challenger-r1-r3.test.tsx`)
```

### Option B — Scoped Per-Area Commits (If Splitting History)

1. **Playlist Pagination & Cache Integrity (R1)**
   ```text
   fix(playlist): load all >100 tracks across pagination, SQLite cache, and store sync

   - src-tauri/src/api/client.rs: normalize `next` URLs, deduplicate percent-encoded query keys, and add test token/base-URL overrides
   - src-tauri/src/api/library.rs & catalog.rs: handle `?`-prefixed `next` cursors, 400 `include` fallback, `<100` page sizes, bounded concurrent retries with error propagation, and 50k track cap
   - src-tauri/src/commands/api.rs & cache/db.rs: prevent mutation/fallback truncation on summary or stale 100-track caches
   - src/stores/libraryStore.ts & src/pages/PlaylistPage.tsx: add `upsertLoadedPlaylist` (isolating non-library catalog playlists from `playlists` / `Sidebar`), preserve complete track lists, and show error/warning toasts on refresh failure
   - src/__tests__/r1-playlist-pagination.test.tsx & challenger-r1-r3.test.tsx: verify 250/500-track loading, filtering, removal/reordering, playback queueing, catalog-playlist isolation, and toast diagnostics
   ```

2. **Sonora Logo & Icon Suite (R2)**
   ```text
   feat(brand): introduce new Sonora squircle acoustic-wave logo and icon assets

   - Add `public/sonora-logo.svg`, `public/favicon.png`, and `src/components/SonoraLogo.tsx` (scoped SVG `<defs>` via `useId()`)
   - Update `index.html`, `src-tauri/icons/{32x32,128x128,128x128@2x,icon}.png`, and multi-res `src-tauri/icons/icon.ico`
   - Refresh `site/logo.png`, `site/index.html`, `site/privacy/index.html` (`?v=4`), and `README.md` header mark
   ```

3. **UI Simplification (R3)**
   ```text
   refactor(ui): simplify cards, navigation chrome, headers, search, and settings

   - Replace double-nested `.bezel-shell > .bezel-core` wrappers with single-surface hairline borders in `ResourceCard`, `RadioPage`, `LibraryPage`, `AlbumPage`, and `SettingsPage`
   - Update `Titlebar` with `<SonoraLogo />` and remove duplicate mini-player button; remove playlist bullet dots and tighten spacing in `Sidebar`
   - Remove redundant eyebrow pill badges in `HomePage`, `BrowsePage`, and `RadioPage`; replace rainbow gradient tiles in `SearchPage` with hairline chips
   - Refine `FloatingPlayerBar` grouping and condense verbose helper copy in `SettingsPage` while keeping all accessibility roles and controls intact
   - Add `src/__tests__/r2-r3-logo-and-ui.test.tsx`
   ```

4. **Commit & Release Documentation (R4)**
   ```text
   docs(release): add v0.1.1 commit messages and release notes draft
   ```

---

## 2. Release Notes Draft — Sonora `v0.1.1` (Unreleased)

### Fixes (>100-Track Playlist Loading)
- **Resilient Apple Music API Pagination (`src-tauri/src/api/`)**:
  - Resolved `?`-prefixed query-only `next` cursors against playlist `/tracks` endpoints and normalized URL joining and percent-encoded query key deduplication in `AppleMusicClient`.
  - Added automatic `400 Bad Request` fallback retrying `/tracks` pages without `include` parameters for mixed-type playlists (e.g., `library-music-videos` or catalog/local mixes).
  - Replaced rigid `step_by(100)` / silent `JoinSet` error swallowing with bounded concurrent chunks (4 tasks), single sequential retry on failed chunks with strict error propagation, adaptive `<100` server page-size handling, and sequential `next` tail traversal up to 50,000 tracks.
  - Updated `fetch_all_library_songs` and `fetch_all_library_playlists` to advance `offset` by actual returned item count (`offset += count as u32`).
- **SQLite Cache & Overlay Completeness (`src-tauri/src/commands/api.rs`, `src-tauri/src/cache/db.rs`)**:
  - Updated `load_or_fetch_playlist_base` to treat cached playlists missing `relationships.tracks`, carrying `next.is_some()`, under-reporting `meta.total`, or matching stale 100-track legacy snapshots as incomplete and refetch full tracks before applying edits.
  - Ensured `get_playlist_details` clears `tracks.next`, persists full >100-track playlists, and cleans up stale `<= 100` track overrides.
- **Frontend Store & Playlist View Sync (`src/stores/libraryStore.ts`, `src/pages/PlaylistPage.tsx`)**:
  - Added `upsertLoadedPlaylist` to keep `useLibraryStore.playlists` and `activePlaylist` synchronized when full library playlists load, while keeping non-library catalog playlists isolated from `libraryStore.playlists` and the `Sidebar`.
  - Updated `mergePlaylistPreservingTracks` so incomplete paginated snapshots cannot overwrite complete loaded track lists while preserving intentional edits (including clearing tracks to 0).
  - Surfaced non-intrusive warning/error diagnostic toasts in `PlaylistPage` when a background playlist refresh fails instead of silently swallowing errors.

### Branding (New Sonora Logo)
- **New Visual Identity**: Introduced a crimson-coral squircle (`#FA2D48` -> `#D81B38` with subtle top-edge highlight) housing a crisp white sculpted acoustic S-wave mark (`public/sonora-logo.svg`).
- **App & Web Asset Updates**:
  - Added React component `src/components/SonoraLogo.tsx` using `useId()`-scoped `<defs>` IDs to avoid SVG gradient collisions across multiple DOM instances.
  - Regenerated Windows and Tauri bundle icons (`src-tauri/icons/32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, and multi-resolution `icon.ico`).
  - Updated web favicon (`public/favicon.png`, `index.html`), showcase site (`site/logo.png`, `site/index.html`, `site/privacy/index.html` with `?v=4`), titlebar brand mark (`src/components/Titlebar.tsx`), and `README.md`.

### UI Simplification
- **Flatter Card Surfaces**: Replaced heavy double-bezel `.bezel-shell > .bezel-core` nesting on dense grids, album art frames, and settings panels (`ResourceCard.tsx`, `RadioPage.tsx`, `LibraryPage.tsx`, `AlbumPage.tsx`, `SettingsPage.tsx`) with single-surface hairline borders while keeping `.bezel-shell`/`.bezel-core` utilities refined in `src/index.css`.
- **Streamlined Navigation & Headers**:
  - Replaced the placeholder `"S"` badge in `Titlebar.tsx` with `<SonoraLogo />` and removed the redundant titlebar Mini-Player toggle (Mini-Player remains accessible in `FloatingPlayerBar.tsx`, the system tray, and `Ctrl+Alt+M`).
  - Removed repetitive dot bullets beside playlist rows and tightened section spacing in `Sidebar.tsx`.
  - Removed redundant uppercase eyebrow pill badges above page titles in `HomePage.tsx`, `BrowsePage.tsx`, and `RadioPage.tsx`.
- **Calmer Search, Player & Settings Chrome**:
  - Replaced multi-color rainbow gradient category tiles in `SearchPage.tsx` with clean hairline category chips.
  - Refined grouping and quality badge presentation in `FloatingPlayerBar.tsx` and condensed verbose multi-line helper copy in `SettingsPage.tsx`, while preserving every core library, playlist, search, playback, accessibility (`role`/`aria-label`), updater, and diagnostics control.

### Verification Summary
All automated checks ran locally on the current workspace and passed:
- **TypeScript check (`pnpm typecheck` / `tsc --noEmit`)**: **PASS**
- **Frontend test suite (`pnpm test` / `vitest run`)**: **PASS** — **12 test files, 65 tests passed** (including `src/__tests__/r1-playlist-pagination.test.tsx`, `src/__tests__/r2-r3-logo-and-ui.test.tsx`, and `src/__tests__/challenger-r1-r3.test.tsx`)
- **Frontend production build (`pnpm build` / `tsc --noEmit && vite build`)**: **PASS** — 5,037 modules transformed, production bundle emitted to `dist/`
- **Rust unit & mock-HTTP/SQLite integration tests (`cargo test --manifest-path src-tauri/Cargo.toml`)**: **PASS** — **27 passed, 0 failed, 1 ignored** (`auth::jwt_extractor::tests::live_jwt_and_charts_smoke`)
- **Rust Clippy lints (`cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`)**: **PASS** — zero warnings
- **Icon & logo asset validation (Python Pillow)**: **PASS** — verified valid `PNG`/`ICO` `RGBA` format and exact dimensions for `src-tauri/icons/32x32.png` (`32x32`), `128x128.png` (`128x128`), `128x128@2x.png` (`256x256`), `icon.png` (`512x512`), `icon.ico` (`256x256`), `site/logo.png` (`256x256`), and `public/favicon.png` (`64x64`)

---

## 3. Git & Release Safety Confirmation

- **No commits were pushed**: `git push` was **NOT** executed.
- **No release was published**: `gh release` / GitHub Release creation was **NOT** executed.
- All code, asset, test, and documentation updates remain uncommitted in the local working tree (`d:\New folder (2)`) for maintainer review prior to committing, version-bumping (`0.1.0` -> `0.1.1`), tagging, or publishing.
