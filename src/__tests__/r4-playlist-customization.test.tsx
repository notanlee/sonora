import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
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

import { Sidebar } from "../components/Sidebar";
import { PlaylistModal } from "../components/PlaylistModal";
import { ContextMenu } from "../components/ContextMenu";
import { PlaylistPage } from "../pages/PlaylistPage";
import { api } from "../lib/tauri";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

function LocationDisplay() {
  const loc = useLocation();
  return <div data-testid="location-display">{loc.pathname + loc.search}</div>;
}

function makeSongResource(
  id: string,
  name: string,
  artist = "Test Artist",
  album = "Test Album"
): AppleResource {
  return {
    id,
    type: "songs",
    attributes: {
      name,
      artistName: artist,
      albumName: album,
      durationInMillis: 210000,
      artwork: { url: `https://example.com/${id}/{w}x{h}.{f}` },
      playParams: { id, kind: "song", catalogId: id },
    },
  };
}

function makePlaylistResource(
  id: string,
  name: string,
  tracks: AppleResource[] = [],
  opts?: {
    description?: string;
    artworkUrl?: string;
    isLocalOnly?: boolean;
    hasLocalChanges?: boolean;
  }
): AppleResource {
  return {
    id,
    type: "library-playlists",
    attributes: {
      name,
      description: opts?.description ? { standard: opts.description } : undefined,
      artwork: opts?.artworkUrl ? { url: opts.artworkUrl } : undefined,
    },
    relationships: {
      tracks: { data: tracks },
    },
    meta:
      opts?.isLocalOnly || opts?.hasLocalChanges
        ? {
            isLocalOnly: Boolean(opts?.isLocalOnly),
            hasLocalChanges: Boolean(opts?.hasLocalChanges),
          }
        : undefined,
  } as AppleResource;
}

const VALID_ARTWORK_DATA_URL = "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/";

describe("R4 — Playlist Customization & Sync", () => {
  const originalOffsetHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "offsetHeight"
  );
  const originalClientHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientHeight"
  );
  const originalImage = globalThis.Image;
  const originalGetContext = HTMLCanvasElement.prototype.getContext;
  const originalToDataURL = HTMLCanvasElement.prototype.toDataURL;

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

    // Enable jsdom image + canvas artwork resizing in readAndResizeArtworkFile
    class MockImage {
      width = 1200;
      height = 1200;
      naturalWidth = 1200;
      naturalHeight = 1200;
      onload: (() => void) | null = null;
      onerror: ((err: unknown) => void) | null = null;
      private _src = "";
      get src() {
        return this._src;
      }
      set src(val: string) {
        this._src = val;
        queueMicrotask(() => {
          this.onload?.();
        });
      }
    }
    globalThis.Image = MockImage as unknown as typeof Image;
    HTMLCanvasElement.prototype.getContext = vi.fn(() => ({
      drawImage: vi.fn(),
    })) as unknown as typeof HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.toDataURL = vi.fn(() => VALID_ARTWORK_DATA_URL);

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
      isPlaying: false,
      favorites: {},
      playTracks: vi.fn().mockResolvedValue(undefined),
      playShuffled: vi.fn().mockResolvedValue(undefined),
    });
  });

  afterEach(() => {
    if (originalOffsetHeight) {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
    }
    if (originalClientHeight) {
      Object.defineProperty(HTMLElement.prototype, "clientHeight", originalClientHeight);
    }
    globalThis.Image = originalImage;
    HTMLCanvasElement.prototype.getContext = originalGetContext;
    HTMLCanvasElement.prototype.toDataURL = originalToDataURL;
    delete (window as unknown as { __xss?: boolean }).__xss;
  });

  it("creates playlists with custom cover artwork on both Apple-sync and offline/405 local fallback paths", async () => {
    const createSpy = vi
      .spyOn(api, "createPlaylist")
      .mockResolvedValueOnce({
        playlist: makePlaylistResource("p.apple-1", "Focus Synced", [], {
          description: "Deep work",
          artworkUrl: VALID_ARTWORK_DATA_URL,
        }),
        syncedToApple: true,
        fallbackReason: null,
      })
      .mockResolvedValueOnce({
        playlist: makePlaylistResource("local-pl-999", "Offline Local Mix", [], {
          artworkUrl: VALID_ARTWORK_DATA_URL,
          isLocalOnly: true,
        }),
        syncedToApple: false,
        fallbackReason: "HTTP 405 Method Not Allowed",
      });

    const { container } = render(
      <MemoryRouter>
        <Sidebar />
        <PlaylistModal />
      </MemoryRouter>
    );

    // 1. Open modal from Sidebar & verify SVG is rejected
    fireEvent.click(screen.getByRole("button", { name: "New Playlist" }));
    const fileInput = container.querySelector('input[type="file"]') as HTMLInputElement;
    expect(fileInput).toBeTruthy();

    const svgFile = new File(["<svg/>"], "bad.svg", { type: "image/svg+xml" });
    await act(async () => {
      fireEvent.change(fileInput, { target: { files: [svgFile] } });
    });
    expect(useUiStore.getState().toasts.some((t) => t.type === "error")).toBe(true);

    // 2. Upload valid PNG cover artwork & create Apple-synced playlist
    const pngFile = new File(["pngbytes"], "cover.png", { type: "image/png" });
    await act(async () => {
      fireEvent.change(fileInput, { target: { files: [pngFile] } });
    });
    await waitFor(() => {
      expect(container.querySelector('img[src^="data:image/"]')).toBeTruthy();
    });

    const nameInput = (screen.queryByLabelText(/name/i) ||
      container.querySelector('input[type="text"]')) as HTMLInputElement;
    const descInput = (screen.queryByLabelText(/description/i) ||
      container.querySelector("textarea")) as HTMLTextAreaElement;

    fireEvent.change(nameInput, { target: { value: "Focus Synced" } });
    fireEvent.change(descInput, { target: { value: "Deep work" } });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /create playlist/i }));
    });

    expect(createSpy).toHaveBeenNthCalledWith(
      1,
      "Focus Synced",
      "Deep work",
      [],
      VALID_ARTWORK_DATA_URL,
      undefined
    );
    expect(await screen.findByText("Focus Synced")).toBeInTheDocument();
    expect(useLibraryStore.getState().playlists.some((p) => p.id === "p.apple-1")).toBe(true);

    // 3. Create second playlist taking offline/405 local fallback path
    fireEvent.click(screen.getByRole("button", { name: "New Playlist" }));
    const nameInput2 = (screen.queryByLabelText(/name/i) ||
      container.querySelector('input[type="text"]')) as HTMLInputElement;
    fireEvent.change(nameInput2, { target: { value: "Offline Local Mix" } });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /create playlist/i }));
    });

    expect(createSpy).toHaveBeenCalledTimes(2);
    expect(await screen.findByText("Offline Local Mix")).toBeInTheDocument();
    expect(useLibraryStore.getState().playlists.some((p) => p.id === "local-pl-999")).toBe(true);
  });

  it("edits title, plain-text description (XSS-safe), and custom cover artwork, persisting across reload", async () => {
    const t1 = makeSongResource("song-1", "First Song");
    const initialPl = makePlaylistResource("p.edit-1", "Original Mix", [t1], {
      description: "Old notes",
    });
    const xssDesc = '<img src="x" onerror="window.__xss=true">Safe plain text';
    const updatedPl = makePlaylistResource("p.edit-1", "Renamed Mix", [t1], {
      description: xssDesc,
      artworkUrl: VALID_ARTWORK_DATA_URL,
      hasLocalChanges: true,
    });

    useLibraryStore.setState({ playlists: [initialPl] });
    vi.spyOn(api, "getPlaylistDetails").mockResolvedValueOnce(initialPl).mockResolvedValue(updatedPl);
    const updateDetailsSpy = vi.spyOn(api, "updatePlaylistDetails").mockResolvedValue({
      playlist: makePlaylistResource("p.edit-1", "Renamed Mix", [], {
        description: xssDesc,
        hasLocalChanges: true,
      }),
      syncedToApple: false,
      fallbackReason: "405",
    });
    const setArtworkSpy = vi.spyOn(api, "setPlaylistArtwork").mockResolvedValue({
      playlist: updatedPl,
      syncedToApple: false,
      fallbackReason: null,
    });

    const view = render(
      <MemoryRouter initialEntries={["/playlist/p.edit-1?lib=1"]}>
        <Sidebar />
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
        <PlaylistModal />
      </MemoryRouter>
    );

    expect(await screen.findByRole("heading", { name: "Original Mix" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^edit(\s+playlist|\s+details)?$/i }));

    const nameInput = (screen.queryByLabelText(/name/i) ||
      view.container.querySelector('input[type="text"]')) as HTMLInputElement;
    const descInput = (screen.queryByLabelText(/description/i) ||
      view.container.querySelector("textarea")) as HTMLTextAreaElement;
    const fileInput = view.container.querySelector('input[type="file"]') as HTMLInputElement;

    expect(nameInput.value).toBe("Original Mix");
    fireEvent.change(nameInput, { target: { value: "Renamed Mix" } });
    fireEvent.change(descInput, { target: { value: xssDesc } });

    const pngFile = new File(["cover"], "art.png", { type: "image/png" });
    await act(async () => {
      fireEvent.change(fileInput, { target: { files: [pngFile] } });
    });
    await waitFor(() => {
      expect(view.container.querySelector('img[src^="data:image/"]')).toBeTruthy();
    });

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /save/i }));
    });

    expect(updateDetailsSpy).toHaveBeenCalledWith("p.edit-1", "Renamed Mix", xssDesc);
    expect(setArtworkSpy).toHaveBeenCalledWith("p.edit-1", VALID_ARTWORK_DATA_URL);

    // Sidebar + PlaylistPage reflect updated title, safe text description, and local badge
    expect(await screen.findByRole("heading", { name: "Renamed Mix" })).toBeInTheDocument();
    expect(screen.getAllByText("Renamed Mix").length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText(xssDesc).length).toBeGreaterThanOrEqual(1);
    expect(view.container.querySelector('img[src="x"]')).toBeNull();
    expect((window as unknown as { __xss?: boolean }).__xss).toBeUndefined();
    expect(screen.getByText(/Local (Edits|Sonora)/i)).toBeInTheDocument();

    // Simulate reload via loadCached + remount
    view.unmount();
    vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
    vi.spyOn(api, "getCachedLibraryResources").mockImplementation(async (kind: string) =>
      kind === "playlists" ? [updatedPl] : []
    );

    await act(async () => {
      await useLibraryStore.getState().loadCached();
    });

    render(
      <MemoryRouter initialEntries={["/playlist/p.edit-1?lib=1"]}>
        <Sidebar />
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    expect(await screen.findByRole("heading", { name: "Renamed Mix" })).toBeInTheDocument();
    expect(screen.getByText("First Song")).toBeInTheDocument();
    const coverImg = screen.getByAltText("Renamed Mix") as HTMLImageElement;
    expect(coverImg.getAttribute("src")).toBe(VALID_ARTWORK_DATA_URL);
  });

  it("adds a song via ContextMenu (no 6-item cutoff) and Sidebar (no 18-item cutoff) and via PlaylistPage Add Songs picker", async () => {
    const manyPlaylists = Array.from({ length: 20 }, (_, idx) =>
      makePlaylistResource(`p.list-${idx + 1}`, `Playlist ${idx + 1}`)
    );
    useLibraryStore.setState({ playlists: manyPlaylists });

    const menuTrack: QueueTrack = {
      id: "song-menu-1",
      catalogId: "song-menu-1",
      title: "Menu Added Track",
      artist: "Menu Artist",
      album: "Menu Album",
      artworkUrl: "",
      durationMs: 190000,
    };

    const addTracksSpy = vi.spyOn(api, "addTracksToPlaylist").mockImplementation(
      async (playlistId) => ({
        playlist: makePlaylistResource(playlistId, "Updated", [
          makeSongResource("song-menu-1", "Menu Added Track"),
        ]),
        syncedToApple: true,
        fallbackReason: null,
      })
    );

    useUiStore.setState({
      contextMenu: {
        x: 100,
        y: 100,
        resourceType: "songs",
        id: menuTrack.id,
        catalogId: menuTrack.catalogId,
        title: menuTrack.title,
        subtitle: menuTrack.artist,
        trackPayload: menuTrack,
      },
    });

    const menuView = render(
      <MemoryRouter>
        <Sidebar />
        <ContextMenu />
      </MemoryRouter>
    );

    // Sidebar must show all 20 playlists (no 18-item slice)
    const sidebar = screen.getByRole("complementary");
    expect(within(sidebar).getByText("Playlist 20")).toBeInTheDocument();

    // 20th playlist in ContextMenu must NOT be cut off at 6 items
    const twentiethPlaylistBtn = screen.getByRole("button", { name: "Playlist 20" });
    await act(async () => {
      fireEvent.click(twentiethPlaylistBtn);
    });

    expect(addTracksSpy).toHaveBeenCalledWith(
      "p.list-20",
      [["song-menu-1", "songs"]],
      expect.any(Array)
    );
    menuView.unmount();

    // Now test PlaylistPage Add Songs picker
    const targetPl = makePlaylistResource("local-pl-pick", "Picker Playlist", []);
    useLibraryStore.setState({ playlists: [targetPl] });
    vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(targetPl);
    vi.spyOn(api, "searchCatalog").mockResolvedValue({
      results: {
        songs: {
          data: [makeSongResource("cat-pick-99", "Picked Song", "Picked Artist", "Picked Album")],
        },
      },
    });
    addTracksSpy.mockResolvedValueOnce({
      playlist: makePlaylistResource(
        "local-pl-pick",
        "Picker Playlist",
        [makeSongResource("cat-pick-99", "Picked Song", "Picked Artist", "Picked Album")],
        { isLocalOnly: true }
      ),
      syncedToApple: false,
      fallbackReason: null,
    });

    render(
      <MemoryRouter initialEntries={["/playlist/local-pl-pick?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await screen.findByRole("heading", { name: "Picker Playlist" });
    fireEvent.click(screen.getByRole("button", { name: /add songs/i }));

    const searchInput = screen.getByPlaceholderText(/search/i);
    await act(async () => {
      fireEvent.change(searchInput, { target: { value: "Picked Song" } });
    });

    const addBtn = await screen.findByRole("button", { name: /add.*picked song|^add$/i });
    await act(async () => {
      fireEvent.click(addBtn);
    });

    expect(addTracksSpy).toHaveBeenLastCalledWith(
      "local-pl-pick",
      [["cat-pick-99", "songs"]],
      expect.any(Array)
    );
    await waitFor(() => {
      expect(screen.getAllByText("Picked Song").length).toBeGreaterThanOrEqual(2);
    });
    expect(screen.getByText(/Playlist •\s*1 tracks/i)).toBeInTheDocument();
  });

  it("reorders songs (buttons + drag-and-drop) and removes songs at exact index across Apple sync & 405 fallback", async () => {
    const s1 = makeSongResource("s1", "Alpha Track");
    const s2 = makeSongResource("s2", "Beta Track");
    const s3 = makeSongResource("s3", "Gamma Track");

    const pl = makePlaylistResource("p.reorder-1", "Ordered Mix", [s1, s2, s3]);
    useLibraryStore.setState({ playlists: [pl] });

    vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(pl);
    const updateTracksSpy = vi
      .spyOn(api, "updatePlaylistTracks")
      .mockResolvedValueOnce({
        playlist: makePlaylistResource("p.reorder-1", "Ordered Mix", [s2, s1, s3]),
        syncedToApple: true,
        fallbackReason: null,
      })
      .mockResolvedValueOnce({
        playlist: makePlaylistResource("p.reorder-1", "Ordered Mix", [s3, s2, s1]),
        syncedToApple: true,
        fallbackReason: null,
      })
      .mockResolvedValueOnce({
        playlist: makePlaylistResource("p.reorder-1", "Ordered Mix", [s3, s1], {
          hasLocalChanges: true,
        }),
        syncedToApple: false,
        fallbackReason: "HTTP 405",
      });

    render(
      <MemoryRouter initialEntries={["/playlist/p.reorder-1?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await screen.findByText("Alpha Track");

    // 1. Move Alpha Track down (index 0 -> 1) -> [s2, s1, s3]
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Move Alpha Track down" }));
    });
    expect(updateTracksSpy).toHaveBeenNthCalledWith(
      1,
      "p.reorder-1",
      [
        ["s2", "songs"],
        ["s1", "songs"],
        ["s3", "songs"],
      ],
      expect.any(Array)
    );

    // 2. Drag Gamma Track (now index 2) onto Beta Track (index 0) -> [s3, s2, s1]
    const gammaRow = screen.getByText("Gamma Track").closest("[draggable='true']") as HTMLElement;
    const betaRow = screen.getByText("Beta Track").closest("[draggable='true']") as HTMLElement;
    expect(gammaRow).toBeTruthy();
    expect(betaRow).toBeTruthy();

    const dataStore: Record<string, string> = {};
    const dataTransfer = {
      effectAllowed: "all",
      dropEffect: "none",
      setData: (type: string, val: string) => {
        dataStore[type] = val;
      },
      getData: (type: string) => dataStore[type] ?? "",
    };

    await act(async () => {
      fireEvent.dragStart(gammaRow, { dataTransfer });
      fireEvent.dragOver(betaRow, { dataTransfer });
      fireEvent.drop(betaRow, { dataTransfer });
    });

    expect(updateTracksSpy).toHaveBeenNthCalledWith(
      2,
      "p.reorder-1",
      [
        ["s3", "songs"],
        ["s2", "songs"],
        ["s1", "songs"],
      ],
      expect.any(Array)
    );

    // 3. Remove Beta Track (index 1) with 405 local fallback
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Remove Beta Track from playlist" }));
    });

    expect(updateTracksSpy).toHaveBeenNthCalledWith(
      3,
      "p.reorder-1",
      [
        ["s3", "songs"],
        ["s1", "songs"],
      ],
      expect.any(Array)
    );
    await waitFor(() => {
      expect(screen.queryByText("Beta Track")).toBeNull();
    });
    expect(screen.getByText("Gamma Track")).toBeInTheDocument();
    expect(screen.getByText("Alpha Track")).toBeInTheDocument();
  });

  it("deletes a playlist after confirmation and removes it from libraryStore, Sidebar, and pinnedPlaylistIds", async () => {
    const plToDelete = makePlaylistResource("p.del-1", "Disposable Mix", []);
    const plKeep = makePlaylistResource("p.keep-1", "Keeper Mix", []);
    useLibraryStore.setState({ playlists: [plToDelete, plKeep] });
    useUiStore.setState({ pinnedPlaylistIds: ["p.del-1", "p.keep-1"] });

    vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(plToDelete);
    const deleteSpy = vi.spyOn(api, "deletePlaylist").mockResolvedValue({
      deleted: true,
      syncedToApple: false,
      fallbackReason: "405",
    });

    render(
      <MemoryRouter initialEntries={["/playlist/p.del-1?lib=1"]}>
        <Sidebar />
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
          <Route path="/library/:section" element={<div>Playlists Library</div>} />
        </Routes>
        <LocationDisplay />
      </MemoryRouter>
    );

    await screen.findByRole("heading", { name: "Disposable Mix" });
    const sidebar = screen.getByRole("complementary");
    expect(within(sidebar).getAllByText("Disposable Mix").length).toBeGreaterThanOrEqual(1);

    // First click reveals confirmation without deleting yet
    fireEvent.click(screen.getByRole("button", { name: /^delete(\s+playlist)?$/i }));
    expect(deleteSpy).not.toHaveBeenCalled();

    const confirmBtn = screen.getByRole("button", { name: /confirm delete/i });
    await act(async () => {
      fireEvent.click(confirmBtn);
    });

    expect(deleteSpy).toHaveBeenCalledWith("p.del-1");
    await waitFor(() => {
      expect(screen.getByTestId("location-display")).toHaveTextContent("/library/playlists");
    });

    expect(useLibraryStore.getState().playlists.map((p) => p.id)).toEqual(["p.keep-1"]);
    expect(useUiStore.getState().pinnedPlaylistIds).toEqual(["p.keep-1"]);
    expect(within(sidebar).queryByText("Disposable Mix")).toBeNull();
  });

  it("syncs a playlist with local edits to Apple Music cloud, clears Local Edits, and displays 100+ tracks", async () => {
    const initialPl = makePlaylistResource(
      "p.cloud-105",
      "Big Cloud Mix",
      [makeSongResource("s1", "First Song")],
      { hasLocalChanges: true }
    );
    const fullCloudTracks = Array.from({ length: 105 }, (_, i) =>
      makeSongResource(`s-${i + 1}`, `Cloud Track ${i + 1}`)
    );
    const syncedPl = makePlaylistResource("p.cloud-105", "Big Cloud Mix", fullCloudTracks);

    useLibraryStore.setState({ playlists: [initialPl] });
    vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(initialPl);
    const syncSpy = vi.spyOn(api, "syncPlaylistWithCloud").mockResolvedValue({
      playlist: syncedPl,
      syncedToApple: true,
      fallbackReason: null,
    });

    render(
      <MemoryRouter initialEntries={["/playlist/p.cloud-105?lib=1"]}>
        <Routes>
          <Route path="/playlist/:id" element={<PlaylistPage />} />
        </Routes>
      </MemoryRouter>
    );

    await screen.findByText("Local Edits");
    const syncBtn = screen.getByRole("button", { name: /sync with cloud/i });

    await act(async () => {
      fireEvent.click(syncBtn);
    });

    expect(syncSpy).toHaveBeenCalledWith("p.cloud-105");
    await waitFor(() => {
      expect(screen.queryByText("Local Edits")).toBeNull();
    });
    expect(screen.getByText(/105 tracks/i)).toBeInTheDocument();
  });
});
