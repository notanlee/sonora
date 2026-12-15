import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppleResource } from "../types/apple";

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

import { Sidebar } from "../components/Sidebar";
import { PlaylistPage } from "../pages/PlaylistPage";
import { musicKit } from "../lib/musickit";
import { api } from "../lib/tauri";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

function makeSongResource(idx: number): AppleResource {
  return {
    id: `i.song-${idx}`,
    type: "library-songs",
    attributes: {
      name: `Mega Track ${idx}`,
      artistName: `Artist ${idx}`,
      albumName: `Album ${idx}`,
      durationInMillis: 180000,
      playParams: { id: `i.song-${idx}`, kind: "song", isLibrary: true },
    },
  };
}

describe("Challenger Empirical Probes (R1-R3)", () => {
  const originalOffsetHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "offsetHeight"
  );
  const originalClientHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientHeight"
  );

  beforeEach(() => {
    vi.restoreAllMocks();
    localStorage.clear();

    Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
      configurable: true,
      value: 600,
    });
    Object.defineProperty(HTMLElement.prototype, "clientHeight", {
      configurable: true,
      value: 600,
    });

    useAuthStore.setState({
      status: {
        hasDeveloperToken: true,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: true,
        storefront: "us",
      },
    });

    useLibraryStore.setState({
      tracks: [],
      albums: [],
      artists: [],
      playlists: [],
      musicVideos: [],
      activePlaylist: null,
      syncing: false,
      loaded: true,
    });

    useUiStore.setState({
      toasts: [],
      isPlaylistModalOpen: false,
      playlistModalSeedTracks: [],
      contextMenu: null,
      pinnedPlaylistIds: [],
    });

    usePlaybackStore.setState({
      currentTrack: null,
      queue: [],
      unshuffledQueue: [],
      history: [],
      isPlaying: false,
      isTransitioning: false,
      shuffle: false,
      repeat: "off",
      autoplay: false,
      favorites: {},
    });

    vi.spyOn(musicKit, "setStreamingQuality").mockImplementation(() => {});
    vi.spyOn(musicKit, "setEqGains").mockImplementation(() => {});
    vi.spyOn(musicKit, "syncRepeatMode").mockImplementation(() => {});
    vi.spyOn(musicKit, "setVolume").mockImplementation(() => {});
    vi.spyOn(musicKit, "playQueue").mockResolvedValue(undefined);
    vi.spyOn(api, "fetchTrackLyrics").mockRejectedValue(new Error("skip lyrics"));
  });

  afterEach(() => {
    if (originalOffsetHeight) {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
    }
    if (originalClientHeight) {
      Object.defineProperty(HTMLElement.prototype, "clientHeight", originalClientHeight);
    }
  });

  it("handles 500-track playlist filtering, queueing, track removal, reordering, and offline refresh failure", async () => {
    const tracks500 = Array.from({ length: 500 }, (_, i) => makeSongResource(i + 1));
    const pl500: AppleResource = {
      id: "p.500",
      type: "library-playlists",
      attributes: { name: "500 Song Mix" },
      relationships: { tracks: { data: tracks500 } },
    };

    useLibraryStore.setState({ playlists: [pl500] });
    vi.spyOn(api, "getPlaylistDetails").mockRejectedValueOnce(new Error("HTTP 503 offline"));

    render(
      <MemoryRouter initialEntries={["/playlist/p.500?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    expect(await screen.findByText(/Playlist •\s*500 tracks/i)).toBeInTheDocument();
    await waitFor(() => {
      expect(
        useUiStore
          .getState()
          .toasts.some((t) => t.title === "Could not refresh full playlist from Apple Music")
      ).toBe(true);
    });

    // Play all 500 tracks without truncation
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /^Play$/i }));
    });
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("i.song-1");
    expect(usePlaybackStore.getState().queue).toHaveLength(499);

    // Filter to track 499 (which only matches 499) and remove it at raw index 498
    const filterInput = screen.getByLabelText("Filter playlist tracks");
    fireEvent.change(filterInput, { target: { value: "Mega Track 499" } });
    expect(await screen.findByText("Mega Track 499")).toBeInTheDocument();

    const updateSpy = vi
      .spyOn(api, "updatePlaylistTracks")
      .mockResolvedValueOnce({
        playlist: {
          ...pl500,
          relationships: { tracks: { data: tracks500.filter((_, idx) => idx !== 498) } },
        },
        syncedToApple: true,
        fallbackReason: null,
      })
      .mockResolvedValueOnce({
        playlist: {
          ...pl500,
          relationships: {
            tracks: {
              data: [tracks500[1], tracks500[0], ...tracks500.slice(2, 498), tracks500[499]],
            },
          },
        },
        syncedToApple: true,
        fallbackReason: null,
      });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove Mega Track 499 from playlist" }));
    });
    expect(updateSpy).toHaveBeenCalledTimes(1);
    expect(updateSpy.mock.calls[0]?.[1]).toHaveLength(499);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      499
    );

    // Clear filter and reorder track 1 down
    fireEvent.change(filterInput, { target: { value: "" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Move Mega Track 1 down" }));
    });
    expect(updateSpy).toHaveBeenCalledTimes(2);
    expect(updateSpy.mock.calls[1]?.[1]?.slice(0, 2)).toEqual([
      ["i.song-2", "library-songs"],
      ["i.song-1", "library-songs"],
    ]);
  });

  it("does not add non-library catalog playlists into libraryStore.playlists or Sidebar when opened", async () => {
    const libraryPlaylist: AppleResource = {
      id: "p.user-lib-1",
      type: "library-playlists",
      attributes: { name: "My Library Mix" },
    };
    const catalogPlaylist: AppleResource = {
      id: "pl.editorial-hits",
      type: "playlists",
      attributes: { name: "Today's Hits", curatorName: "Apple Music" },
      relationships: {
        tracks: {
          data: [makeSongResource(1)],
        },
      },
    };

    useLibraryStore.setState({ playlists: [libraryPlaylist] });
    vi.spyOn(api, "getPlaylistDetails").mockResolvedValueOnce(catalogPlaylist);

    render(
      <MemoryRouter initialEntries={["/playlist/pl.editorial-hits"]}>
        <Sidebar />
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    expect(await screen.findByRole("heading", { name: "Today's Hits" })).toBeInTheDocument();

    const sidebar = screen.getByRole("complementary");
    expect(within(sidebar).queryByText("Today's Hits")).toBeNull();
    expect(useLibraryStore.getState().playlists.map((p) => p.id)).toEqual(["p.user-lib-1"]);
  });
});
