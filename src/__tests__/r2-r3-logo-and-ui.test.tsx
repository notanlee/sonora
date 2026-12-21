import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppleResource, QueueTrack } from "../types/apple";

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    isMaximized: vi.fn().mockResolvedValue(false),
    onResized: vi.fn().mockResolvedValue(() => {}),
    isFullscreen: vi.fn().mockResolvedValue(false),
    setFullscreen: vi.fn().mockResolvedValue(undefined),
    minimize: vi.fn().mockResolvedValue(undefined),
    toggleMaximize: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

import { SonoraLogo } from "../components/SonoraLogo";
import { Titlebar } from "../components/Titlebar";
import { Sidebar } from "../components/Sidebar";
import { FloatingPlayerBar } from "../components/FloatingPlayerBar";
import { ResourceCard } from "../components/ResourceCard";
import { HomePage } from "../pages/HomePage";
import { BrowsePage } from "../pages/BrowsePage";
import { RadioPage } from "../pages/RadioPage";
import { SearchPage } from "../pages/SearchPage";
import { SettingsPage } from "../pages/SettingsPage";
import { musicKit } from "../lib/musickit";
import { api } from "../lib/tauri";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { DEFAULT_SETTINGS, useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";

type NodeFs = {
  existsSync: (p: string) => boolean;
  readFileSync: (p: string, enc?: string) => string | Uint8Array;
  statSync: (p: string) => { size: number };
};
type NodePath = {
  resolve: (...parts: string[]) => string;
};

const nodeProcess = (
  globalThis as unknown as {
    process: { cwd: () => string; getBuiltinModule: (id: string) => unknown };
  }
).process;
const fs = nodeProcess.getBuiltinModule("node:fs") as NodeFs;
const path = nodeProcess.getBuiltinModule("node:path") as NodePath;

function LocationDisplay() {
  const loc = useLocation();
  return <div data-testid="location-display">{loc.pathname + loc.search}</div>;
}

function makeSampleTrack(id = "track-1"): QueueTrack {
  return {
    id,
    catalogId: id,
    title: "Resonance",
    artist: "HOME",
    album: "Odyssey",
    artworkUrl: "https://example.com/odyssey/{w}x{h}.{f}",
    durationMs: 212000,
    audioTraits: ["lossless"],
  };
}

function makeSampleAlbum(id: string, name: string, artistName = "Test Artist"): AppleResource {
  return {
    id,
    type: "albums",
    attributes: {
      name,
      artistName,
      artwork: { url: `https://example.com/${id}/{w}x{h}.{f}` },
    },
  };
}

describe("R2 & R3 — Sonora Logo, Branding Assets & UI Simplification", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    localStorage.clear();

    useAuthStore.setState({
      status: {
        hasDeveloperToken: true,
        developerTokenExp: null,
        developerTokenIss: "TEAM123",
        isSignedIn: true,
        storefront: "us",
      },
    });

    useLibraryStore.setState({
      tracks: [],
      albums: [],
      artists: [],
      playlists: [
        {
          id: "p.mix-1",
          type: "library-playlists",
          attributes: { name: "Focus Waves" },
        },
      ],
      musicVideos: [],
      activePlaylist: null,
      syncing: false,
      loaded: true,
    });

    useSettingsStore.setState({
      settings: { ...DEFAULT_SETTINGS },
      loaded: true,
    });

    useUiStore.setState({
      toasts: [],
      isQueueOpen: false,
      isLyricsOpen: false,
      isCinemaOpen: false,
      isEqOpen: false,
      isPlaylistModalOpen: false,
      playlistModalSeedTracks: [],
      contextMenu: null,
      pinnedPlaylistIds: [],
    });

    usePlaybackStore.setState({
      currentTrack: makeSampleTrack(),
      queue: [],
      unshuffledQueue: [],
      history: [],
      isPlaying: false,
      isTransitioning: false,
      positionSecs: 30,
      durationSecs: 212,
      volume: 0.75,
      isMuted: false,
      shuffle: false,
      repeat: "off",
      autoplay: false,
      favorites: {},
    });

    vi.spyOn(musicKit, "checkWidevineSupport").mockResolvedValue({
      supported: true,
      detail: "Widevine EME ready",
    });
    vi.spyOn(musicKit, "listOutputDevices").mockResolvedValue([]);
    vi.spyOn(musicKit, "isEqDrmBlocked").mockReturnValue(false);
    vi.spyOn(musicKit, "setStreamingQuality").mockImplementation(() => {});
    vi.spyOn(musicKit, "setEqGains").mockImplementation(() => {});
    vi.spyOn(musicKit, "syncRepeatMode").mockImplementation(() => {});
    vi.spyOn(musicKit, "setVolume").mockImplementation(() => {});
    vi.spyOn(musicKit, "invalidatePreloadedQueue").mockImplementation(() => {});
    vi.spyOn(musicKit, "play").mockResolvedValue(undefined);
    vi.spyOn(musicKit, "pause").mockResolvedValue(undefined);
    vi.spyOn(musicKit, "playQueue").mockResolvedValue(undefined);
  });

  describe("R2 — Sonora Logo Component, Titlebar & Branding Asset Manifest", () => {
    it("renders SonoraLogo with aria-hidden, 512x512 viewBox, and globally unique <defs> IDs across multiple instances", () => {
      const { container } = render(
        <div>
          <SonoraLogo className="h-5 w-5" />
          <SonoraLogo size={64} className="custom-logo" />
        </div>
      );

      const svgs = container.querySelectorAll("svg");
      expect(svgs).toHaveLength(2);
      for (const svg of svgs) {
        expect(svg).toHaveAttribute("aria-hidden", "true");
        expect(svg).toHaveAttribute("viewBox", "0 0 512 512");
      }
      expect(svgs[1]).toHaveAttribute("width", "64");
      expect(svgs[1]).toHaveAttribute("height", "64");
      expect(svgs[1]).toHaveClass("custom-logo");

      const defsElements = Array.from(container.querySelectorAll("defs [id]"));
      const ids = defsElements.map((el) => el.getAttribute("id") || "");
      expect(ids.length).toBeGreaterThanOrEqual(8);
      expect(new Set(ids).size).toBe(ids.length);
    });

    it("renders SonoraLogo in Titlebar without old 'S' placeholder or duplicate Mini-Player toggle", () => {
      const { container } = render(
        <MemoryRouter initialEntries={["/"]}>
          <Routes>
            <Route
              path="*"
              element={
                <>
                  <Titlebar />
                  <LocationDisplay />
                </>
              }
            />
          </Routes>
        </MemoryRouter>
      );

      const header = container.querySelector("header");
      expect(header).toBeTruthy();
      expect(within(header!).getByText("Sonora")).toBeInTheDocument();

      const logoSvg = header!.querySelector('svg[viewBox="0 0 512 512"]');
      expect(logoSvg).toBeInTheDocument();
      expect(within(header!).queryByText("S")).toBeNull();
      expect(screen.queryByRole("button", { name: /mini-player/i })).toBeNull();

      expect(screen.getByRole("button", { name: "Go back" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Go forward" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Minimize window" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Maximize window" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Close window" })).toBeInTheDocument();

      const searchInput = screen.getByLabelText("Quick search");
      fireEvent.change(searchInput, { target: { value: "Daft Punk" } });
      fireEvent.submit(searchInput.closest("form")!);
      expect(screen.getByTestId("location-display")).toHaveTextContent("/search?q=Daft%20Punk");
    });

    it("verifies all branding, favicon, site, README, and Tauri icon files exist with valid non-empty contents", () => {
      const root = nodeProcess.cwd();

      const logoSvgPath = path.resolve(root, "public", "sonora-logo.svg");
      expect(fs.existsSync(logoSvgPath)).toBe(true);
      const logoSvgContent = fs.readFileSync(logoSvgPath, "utf8") as string;
      expect(logoSvgContent).toContain("<svg");
      expect(logoSvgContent).toContain('viewBox="0 0 512 512"');

      const faviconPath = path.resolve(root, "public", "favicon.png");
      expect(fs.existsSync(faviconPath)).toBe(true);
      const faviconBytes = fs.readFileSync(faviconPath) as Uint8Array;
      expect(faviconBytes.length).toBeGreaterThan(100);
      expect(Array.from(faviconBytes.slice(0, 4))).toEqual([0x89, 0x50, 0x4e, 0x47]);

      const indexHtml = fs.readFileSync(path.resolve(root, "index.html"), "utf8") as string;
      expect(indexHtml).toContain('href="/sonora-logo.svg"');
      expect(indexHtml).toContain('href="/favicon.png"');

      const siteLogoPath = path.resolve(root, "site", "logo.png");
      expect(fs.existsSync(siteLogoPath)).toBe(true);
      const siteLogoBytes = fs.readFileSync(siteLogoPath) as Uint8Array;
      expect(Array.from(siteLogoBytes.slice(0, 4))).toEqual([0x89, 0x50, 0x4e, 0x47]);

      const siteHtml = fs.readFileSync(path.resolve(root, "site", "index.html"), "utf8") as string;
      const privacyHtml = fs.readFileSync(
        path.resolve(root, "site", "privacy", "index.html"),
        "utf8"
      ) as string;
      expect(siteHtml).toContain("logo.png?v=5");
      expect(privacyHtml).toContain("logo.png?v=5");

      const readme = fs.readFileSync(path.resolve(root, "README.md"), "utf8") as string;
      expect(readme).toContain("./site/logo.png");

      const tauriConf = JSON.parse(
        fs.readFileSync(path.resolve(root, "src-tauri", "tauri.conf.json"), "utf8") as string
      ) as { bundle: { icon: string[] } };
      expect(tauriConf.bundle.icon.length).toBeGreaterThanOrEqual(4);

      for (const relIcon of tauriConf.bundle.icon) {
        const iconPath = path.resolve(root, "src-tauri", relIcon);
        expect(fs.existsSync(iconPath)).toBe(true);
        expect(fs.statSync(iconPath).size).toBeGreaterThan(100);
        const bytes = fs.readFileSync(iconPath) as Uint8Array;
        if (relIcon.endsWith(".png")) {
          expect(Array.from(bytes.slice(0, 4))).toEqual([0x89, 0x50, 0x4e, 0x47]);
        } else if (relIcon.endsWith(".ico")) {
          expect(Array.from(bytes.slice(0, 4))).toEqual([0x00, 0x00, 0x01, 0x00]);
        }
      }
    });
  });

  describe("R3 — UI Simplification & Core Controls Intact", () => {
    it("keeps Sidebar navigation, playlists, New Playlist, Sync Library, and Settings functional without decorative bullet dots", () => {
      const syncSpy = vi.fn().mockResolvedValue(undefined);
      useLibraryStore.setState({ syncFromApple: syncSpy });

      render(
        <MemoryRouter>
          <Sidebar />
        </MemoryRouter>
      );

      const sidebar = screen.getByRole("complementary");
      for (const label of [
        "Listen Now",
        "Browse",
        "Radio",
        "Search",
        "Recently Added",
        "Artists",
        "Albums",
        "Songs",
        "Genres",
        "Music Videos",
        "All Playlists",
        "Focus Waves",
        "Settings",
      ]) {
        expect(within(sidebar).getByText(label)).toBeInTheDocument();
      }

      // No tiny decorative bullet dots inside playlist rows
      const playlistLink = within(sidebar).getByText("Focus Waves").closest("a");
      expect(playlistLink).toBeTruthy();
      expect(playlistLink!.querySelector("span.rounded-full")).toBeNull();

      fireEvent.click(screen.getByRole("button", { name: "New Playlist" }));
      expect(useUiStore.getState().isPlaylistModalOpen).toBe(true);

      fireEvent.click(screen.getByRole("button", { name: "Sync Library" }));
      expect(syncSpy).toHaveBeenCalledTimes(1);
    });

    it("keeps all FloatingPlayerBar playback & utility controls accessible and interactive", async () => {
      const miniPlayerSpy = vi.spyOn(api, "toggleMiniPlayer").mockResolvedValue(false);

      render(
        <MemoryRouter>
          <FloatingPlayerBar />
        </MemoryRouter>
      );

      expect(screen.getByText("Resonance")).toBeInTheDocument();
      expect(screen.getByText("Lossless")).toBeInTheDocument();

      const expectedLabels = [
        "Playback position",
        "Toggle shuffle",
        "Previous track",
        "Play",
        "Next track",
        "Repeat: off",
        "Toggle Autoplay Infinity Mode",
        "Favorite track",
        "Equalizer and Audio Output",
        "Toggle Lyrics",
        "Toggle Up Next Queue",
        "Cinema Mode",
        "Mini-Player",
        "Mute",
        "Volume",
      ];
      for (const label of expectedLabels) {
        expect(screen.getByLabelText(label)).toBeInTheDocument();
      }

      fireEvent.click(screen.getByLabelText("Toggle shuffle"));
      expect(usePlaybackStore.getState().shuffle).toBe(true);

      fireEvent.click(screen.getByLabelText("Repeat: off"));
      expect(screen.getByLabelText("Repeat: all")).toBeInTheDocument();

      fireEvent.click(screen.getByLabelText("Toggle Autoplay Infinity Mode"));
      expect(usePlaybackStore.getState().autoplay).toBe(true);

      fireEvent.click(screen.getByLabelText("Toggle Lyrics"));
      expect(useUiStore.getState().isLyricsOpen).toBe(true);

      fireEvent.click(screen.getByLabelText("Toggle Up Next Queue"));
      expect(useUiStore.getState().isQueueOpen).toBe(true);

      fireEvent.click(screen.getByLabelText("Equalizer and Audio Output"));
      expect(useUiStore.getState().isEqOpen).toBe(true);

      fireEvent.click(screen.getByLabelText("Cinema Mode"));
      expect(useUiStore.getState().isCinemaOpen).toBe(true);

      fireEvent.click(screen.getByLabelText("Mini-Player"));
      expect(miniPlayerSpy).toHaveBeenCalledTimes(1);

      fireEvent.click(screen.getByLabelText("Mute"));
      expect(screen.getByLabelText("Unmute")).toBeInTheDocument();

      fireEvent.change(screen.getByLabelText("Volume"), { target: { value: "0.4" } });
      expect(usePlaybackStore.getState().volume).toBeCloseTo(0.4, 2);

      await act(async () => {
        fireEvent.click(screen.getByLabelText("Play"));
      });
      expect(usePlaybackStore.getState().isPlaying).toBe(true);
    });

    it("renders simplified HomePage, BrowsePage, RadioPage, idle SearchPage, ResourceCard, and flat SettingsPage without clutter", async () => {
      vi.spyOn(api, "getHomeFeed").mockResolvedValue({
        recommendations: [
          {
            id: "rec-1",
            type: "personal-recommendation",
            attributes: { title: "Made For You" },
            relationships: {
              contents: {
                data: [makeSampleAlbum("alb-1", "Discovery", "Daft Punk")],
              },
            },
          },
        ],
        recentlyPlayed: [],
        heavyRotation: [],
      });

      vi.spyOn(api, "getBrowseCharts").mockResolvedValue({
        results: {
          albums: [
            {
              chart: "most-played",
              data: [makeSampleAlbum("alb-2", "Random Access Memories", "Daft Punk")],
            },
          ],
          playlists: [],
          songs: [],
          "music-videos": [],
        },
      });
      vi.spyOn(api, "getGenres").mockResolvedValue({ data: [] });

      vi.spyOn(api, "getLiveRadioStations").mockResolvedValue({
        data: [
          {
            id: "ra.1",
            type: "stations",
            attributes: {
              name: "Apple Music 1",
              editorialNotes: { short: "Worldwide hits" },
            },
          },
        ],
      });

      vi.spyOn(api, "getRecentSearches").mockResolvedValue([]);
      const searchCatalogSpy = vi.spyOn(api, "searchCatalog").mockResolvedValue({ results: {} });
      vi.spyOn(api, "getArtworkStats").mockResolvedValue({
        fileCount: 0,
        totalBytes: 0,
        dirPath: "",
      });
      vi.spyOn(api, "getIntegrationStatus").mockResolvedValue({
        hasDiscordClientId: false,
        hasLastfmKeys: false,
        isLastfmConnected: false,
      });
      vi.spyOn(api, "getAppVersion").mockResolvedValue("0.1.0");
      vi.spyOn(api, "checkForUpdates").mockResolvedValue({
        currentVersion: "0.1.0",
        latestVersion: "0.1.0",
        updateAvailable: false,
        releaseNotes: "",
        releaseUrl: "https://github.com/notanlee/sonora/releases",
      });

      // 1. HomePage & single-surface ResourceCard
      const homeView = render(
        <MemoryRouter>
          <HomePage />
        </MemoryRouter>
      );
      expect(await screen.findByText("Discovery")).toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "Home" })).toBeInTheDocument();
      expect(screen.queryByText(/Listen Now/i)).toBeNull();
      expect(homeView.container.querySelector(".bezel-shell")).toBeNull();
      expect(homeView.container.querySelector(".bezel-core")).toBeNull();
      homeView.unmount();

      // 2. BrowsePage
      const browseView = render(
        <MemoryRouter>
          <BrowsePage />
        </MemoryRouter>
      );
      expect(await screen.findByText("Random Access Memories")).toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "Browse" })).toBeInTheDocument();
      expect(screen.queryByText(/Editorial & Charts/i)).toBeNull();
      browseView.unmount();

      // 3. RadioPage
      const playSingleSpy = vi.fn().mockResolvedValue(undefined);
      usePlaybackStore.setState({ playSingle: playSingleSpy });
      const radioView = render(
        <MemoryRouter>
          <RadioPage />
        </MemoryRouter>
      );
      expect(await screen.findByText("Apple Music 1")).toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "Radio" })).toBeInTheDocument();
      expect(screen.queryByText(/Live Apple Music Radio/i)).toBeNull();
      expect(radioView.container.querySelector(".bezel-shell")).toBeNull();
      fireEvent.click(screen.getByText("Apple Music 1"));
      expect(playSingleSpy).toHaveBeenCalledTimes(1);
      radioView.unmount();

      // 4. SearchPage idle category chips (no rainbow gradients)
      const searchView = render(
        <MemoryRouter>
          <SearchPage />
        </MemoryRouter>
      );
      const popChip = await screen.findByRole("button", { name: "Pop" });
      expect(popChip.className).not.toMatch(/bg-gradient-to-/);
      await act(async () => {
        fireEvent.click(popChip);
      });
      await waitFor(() => {
        expect(searchCatalogSpy).toHaveBeenCalledWith("Pop");
      });
      searchView.unmount();

      // 5. ResourceCard direct check
      const cardView = render(
        <MemoryRouter>
          <ResourceCard item={makeSampleAlbum("alb-3", "Homework", "Daft Punk")} />
        </MemoryRouter>
      );
      expect(cardView.container.querySelector(".bezel-shell")).toBeNull();
      expect(screen.getByRole("button", { name: "Play Homework" })).toBeInTheDocument();
      cardView.unmount();

      // 6. SettingsPage flat hairline sections & no verbose "When to report a bug:" box
      const settingsView = render(
        <MemoryRouter>
          <SettingsPage />
        </MemoryRouter>
      );
      expect(await screen.findByText("Sonora v0.1.0")).toBeInTheDocument();
      expect(settingsView.container.querySelector(".bezel-shell")).toBeNull();
      expect(settingsView.container.querySelector(".bezel-core")).toBeNull();
      expect(screen.queryByText(/When to report a bug/i)).toBeNull();
      expect(screen.getByRole("button", { name: /Check for Updates/i })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Copy Diagnostic Log/i })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Report a Bug/i })).toBeInTheDocument();
    });
  });
});
