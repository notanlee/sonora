import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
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

import { PlaylistPage } from "../pages/PlaylistPage";
import { musicKit } from "../lib/musickit";
import { api } from "../lib/tauri";
import { useLibraryStore } from "../stores/libraryStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

function makeSongResource(index: number): AppleResource {
  return {
    id: `song-${index}`,
    type: "songs",
    attributes: {
      name: `Paginated Track ${index}`,
      artistName: `Artist ${index}`,
      albumName: `Album ${index}`,
      durationInMillis: 180000 + index * 1000,
      artwork: { url: `https://example.com/art/${index}/{w}x{h}.{f}` },
      playParams: { id: `song-${index}`, kind: "song", catalogId: `song-${index}` },
    },
  };
}

function makePlaylist(
  id: string,
  name: string,
  tracks?: AppleResource[],
  opts?: { next?: string; total?: number }
): AppleResource {
  return {
    id,
    type: "library-playlists",
    attributes: {
      name,
      curatorName: "Test Curator",
    },
    relationships: tracks
      ? {
          tracks: {
            data: tracks,
            ...(opts?.next ? { next: opts.next } : {}),
            ...(typeof opts?.total === "number" ? { meta: { total: opts.total } } : {}),
          },
        }
      : undefined,
  };
}

describe("R1 — >100-Track Playlist Pagination, Cache Preservation & Playback", () => {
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

  it("loads all 250 tracks from summary and stale 100-track caches and syncs playlists + activePlaylist", async () => {
    const all250Tracks = Array.from({ length: 250 }, (_, idx) => makeSongResource(idx + 1));
    const fullPlaylist = makePlaylist("p.big-250", "Mega 250 Mix", all250Tracks);

    // Case A: summary playlist in libraryStore (no relationships.tracks)
    const summaryPlaylist = makePlaylist("p.big-250", "Mega 250 Mix");
    useLibraryStore.setState({ playlists: [summaryPlaylist] });

    const getDetailsSpy = vi
      .spyOn(api, "getPlaylistDetails")
      .mockResolvedValueOnce(fullPlaylist);

    const viewA = render(
      <MemoryRouter initialEntries={["/playlist/p.big-250?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(getDetailsSpy).toHaveBeenCalledWith("p.big-250", true);
    });
    expect(await screen.findByText(/Playlist •\s*250 tracks/i)).toBeInTheDocument();

    expect(
      useLibraryStore.getState().playlists.find((p) => p.id === "p.big-250")?.relationships?.tracks
        ?.data
    ).toHaveLength(250);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );

    // Virtualized TrackTable exposes tracks beyond 100 when scrolled to bottom
    const scrollContainer = viewA.container.querySelector(
      "[data-track-display]"
    ) as HTMLElement | null;
    expect(scrollContainer).toBeTruthy();
    if (scrollContainer) {
      Object.defineProperty(scrollContainer, "scrollHeight", {
        configurable: true,
        value: 250 * 56,
      });
      fireEvent.scroll(scrollContainer, { target: { scrollTop: 245 * 56 } });
    }
    expect(await screen.findByText("Paginated Track 250")).toBeInTheDocument();

    viewA.unmount();

    // Case B: stale 100-track cached playlist (with tracks.next set) upgrades to 250 tracks
    const stale100 = makePlaylist("p.stale-250", "Stale 100 Mix", all250Tracks.slice(0, 100), {
      next: "/v1/me/library/playlists/p.stale-250/tracks?offset=100",
      total: 250,
    });
    const upgraded250 = makePlaylist("p.stale-250", "Stale 100 Mix", all250Tracks);

    useLibraryStore.setState({ playlists: [stale100], activePlaylist: null });

    let resolveFresh!: (pl: AppleResource) => void;
    getDetailsSpy.mockReturnValueOnce(
      new Promise<AppleResource>((resolve) => {
        resolveFresh = resolve;
      })
    );

    render(
      <MemoryRouter initialEntries={["/playlist/p.stale-250?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    expect(await screen.findByText(/Playlist •\s*100 tracks/i)).toBeInTheDocument();
    expect(screen.getByText("Refreshing…")).toBeInTheDocument();

    await act(async () => {
      resolveFresh(upgraded250);
    });

    expect(await screen.findByText(/Playlist •\s*250 tracks/i)).toBeInTheDocument();
    expect(screen.queryByText("Refreshing…")).toBeNull();
    expect(
      useLibraryStore.getState().playlists.find((p) => p.id === "p.stale-250")?.relationships
        ?.tracks?.data
    ).toHaveLength(250);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );
  });

  it("preserves full 250-track playlists against summary/incomplete reloads while allowing intentional removal down to 0", async () => {
    const all250Tracks = Array.from({ length: 250 }, (_, idx) => makeSongResource(idx + 1));
    const fullPlaylist = makePlaylist("p.preserve-250", "Preserved 250", all250Tracks);

    useLibraryStore.setState({
      playlists: [fullPlaylist],
      activePlaylist: fullPlaylist,
    });

    // 1. Summary reload (missing relationships.tracks) via upsertLoadedPlaylist & loadCached must NOT erase 250 tracks
    const summaryReload = makePlaylist("p.preserve-250", "Preserved 250 (Renamed)");
    useLibraryStore.getState().upsertLoadedPlaylist(summaryReload);

    expect(
      useLibraryStore.getState().playlists.find((p) => p.id === "p.preserve-250")?.relationships
        ?.tracks?.data
    ).toHaveLength(250);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );
    expect(useLibraryStore.getState().activePlaylist?.attributes?.name).toBe(
      "Preserved 250 (Renamed)"
    );

    // 2. Incomplete paginated reload (tracks.next set, 100 tracks) via upsertLoadedPlaylist & loadCached must NOT truncate 250 tracks
    const incomplete100 = makePlaylist(
      "p.preserve-250",
      "Preserved 250",
      all250Tracks.slice(0, 100),
      { next: "/v1/me/library/playlists/p.preserve-250/tracks?offset=100", total: 250 }
    );
    useLibraryStore.getState().upsertLoadedPlaylist(incomplete100);

    expect(
      useLibraryStore.getState().playlists.find((p) => p.id === "p.preserve-250")?.relationships
        ?.tracks?.data
    ).toHaveLength(250);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );

    // Simulate syncLibrary -> loadCached returning summary & incomplete cached playlists
    vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
    vi.spyOn(api, "getCachedLibraryResources").mockImplementation(async (kind) =>
      kind === "playlists" ? [incomplete100] : []
    );
    vi.spyOn(api, "syncLibrary").mockResolvedValue({
      tracks: 0,
      albums: 0,
      artists: 0,
      playlists: 1,
    });

    await act(async () => {
      await useLibraryStore.getState().syncFromApple();
    });
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );

    // Also test summary reload during loadCached
    vi.spyOn(api, "getCachedLibraryResources").mockImplementation(async (kind) =>
      kind === "playlists" ? [summaryReload] : []
    );
    await act(async () => {
      await useLibraryStore.getState().loadCached();
    });
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toHaveLength(
      250
    );

    // 3. Intentional removal of the last track down to 0 tracks must NOT resurrect the removed track
    const singleTrack = makeSongResource(1);
    const singlePlaylist = makePlaylist("p.one-track", "Single Track Mix", [singleTrack]);
    useLibraryStore.setState({
      playlists: [singlePlaylist],
      activePlaylist: singlePlaylist,
    });

    const updateTracksSpy = vi.spyOn(api, "updatePlaylistTracks").mockResolvedValue({
      playlist: makePlaylist("p.one-track", "Single Track Mix", []),
      syncedToApple: true,
      fallbackReason: null,
    });

    await act(async () => {
      await useLibraryStore.getState().removeTrackFromPlaylist("p.one-track", 0, [
        {
          id: singleTrack.id,
          catalogId: singleTrack.id,
          title: singleTrack.attributes.name || "",
          artist: singleTrack.attributes.artistName || "",
          album: singleTrack.attributes.albumName || "",
          artworkUrl: "",
          durationMs: 180000,
        },
      ]);
    });

    expect(updateTracksSpy).toHaveBeenCalledWith("p.one-track", [], []);
    expect(
      useLibraryStore.getState().playlists.find((p) => p.id === "p.one-track")?.relationships
        ?.tracks?.data
    ).toEqual([]);
    expect(useLibraryStore.getState().activePlaylist?.relationships?.tracks?.data).toEqual([]);
  });

  it("surfaces diagnostic toasts when playlist refresh fails with or without cached tracks", async () => {
    const cachedTracks = Array.from({ length: 100 }, (_, idx) => makeSongResource(idx + 1));
    const cachedPlaylist = makePlaylist("p.toast-cached", "Cached Mix", cachedTracks, {
      next: "/v1/me/library/playlists/p.toast-cached/tracks?offset=100",
    });

    useLibraryStore.setState({ playlists: [cachedPlaylist] });

    const getDetailsSpy = vi
      .spyOn(api, "getPlaylistDetails")
      .mockRejectedValueOnce(new Error("HTTP 503 upstream timeout"))
      .mockRejectedValueOnce(new Error("HTTP 404 playlist missing"));

    // 1. Cached tracks present -> info/warning toast + cached tracks preserved
    const viewCached = render(
      <MemoryRouter initialEntries={["/playlist/p.toast-cached?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(getDetailsSpy).toHaveBeenCalledWith("p.toast-cached", true);
    });

    await waitFor(() => {
      expect(useUiStore.getState().toasts).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            type: "info",
            title: "Could not refresh full playlist from Apple Music",
            detail: expect.stringContaining("503"),
          }),
        ])
      );
    });
    expect(screen.getByText(/Playlist •\s*100 tracks/i)).toBeInTheDocument();
    expect(screen.getByText("Paginated Track 1")).toBeInTheDocument();
    viewCached.unmount();

    // 2. No cached tracks -> error toast + empty/not-found fallback
    useUiStore.setState({ toasts: [] });
    useLibraryStore.setState({ playlists: [], activePlaylist: null });

    render(
      <MemoryRouter initialEntries={["/playlist/p.toast-uncached?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() => {
      expect(getDetailsSpy).toHaveBeenCalledWith("p.toast-uncached", true);
    });

    await waitFor(() => {
      expect(useUiStore.getState().toasts).toEqual(
        expect.arrayContaining([
          expect.objectContaining({
            type: "error",
            title: "Failed to load playlist",
            detail: expect.stringContaining("404"),
          }),
        ])
      );
    });
    expect(await screen.findByText("Playlist not found.")).toBeInTheDocument();
  });

  it("filters tracks beyond index 100 and queues all 250 tracks on Play and Shuffle", async () => {
    const all250Tracks = Array.from({ length: 250 }, (_, idx) => makeSongResource(idx + 1));
    const fullPlaylist = makePlaylist("p.play-250", "Full 250 Mix", all250Tracks);

    useLibraryStore.setState({ playlists: [fullPlaylist] });
    vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(fullPlaylist);

    const playQueueSpy = vi.spyOn(musicKit, "playQueue");

    render(
      <MemoryRouter initialEntries={["/playlist/p.play-250?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    expect(await screen.findByText(/Playlist •\s*250 tracks/i)).toBeInTheDocument();

    // 1. Play all 250 tracks (no 100-track truncation)
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /^Play$/i }));
    });

    await waitFor(() => {
      expect(playQueueSpy).toHaveBeenCalledTimes(1);
    });
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("song-1");
    expect(usePlaybackStore.getState().queue).toHaveLength(249);
    expect(playQueueSpy.mock.calls[0]?.[0]).toHaveLength(250);
    expect(playQueueSpy.mock.calls[0]?.[0]?.[249]?.id).toBe("song-250");

    // 2. Shuffle all 250 tracks
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /^Shuffle$/i }));
    });

    await waitFor(() => {
      expect(playQueueSpy).toHaveBeenCalledTimes(2);
    });
    const shuffledState = usePlaybackStore.getState();
    expect(shuffledState.shuffle).toBe(true);
    expect(shuffledState.currentTrack).not.toBeNull();
    expect(shuffledState.queue).toHaveLength(249);
    expect(playQueueSpy.mock.calls[1]?.[0]).toHaveLength(250);

    // 3. Filter for a track beyond index 100 (track #225)
    const filterInput = screen.getByLabelText("Filter playlist tracks");
    fireEvent.change(filterInput, { target: { value: "Paginated Track 225" } });

    expect(await screen.findByText(/Playlist •\s*1 of 250 tracks/i)).toBeInTheDocument();
    expect(screen.getByText("Paginated Track 225")).toBeInTheDocument();
    expect(screen.queryByText("Paginated Track 1")).toBeNull();
  });
});
