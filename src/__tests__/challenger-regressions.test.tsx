import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useNavigate } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppleResource, ParsedLyrics, QueueTrack } from "../types/apple";

const eventListeners = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("hls.js", () => {
  class MockHls {
    static isSupported = vi.fn(() => true);
    static Events = {
      MANIFEST_PARSED: "hlsManifestParsed",
      ERROR: "hlsError",
    };
    loadSource = vi.fn();
    attachMedia = vi.fn();
    on = vi.fn();
    destroy = vi.fn();
  }
  return { default: MockHls };
});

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
  listen: vi.fn(async (eventName: string, handler: (event: { payload: unknown }) => void) => {
    eventListeners.set(eventName, handler);
    return () => {
      eventListeners.delete(eventName);
    };
  }),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

import App from "../App";
import { LyricsPanel } from "../components/LyricsPanel";
import { MiniPlayer } from "../components/MiniPlayer";
import { ArtistPage } from "../pages/ArtistPage";
import { PlaylistPage } from "../pages/PlaylistPage";
import { api } from "../lib/tauri";
import { musicKit, type MusicKitInstance } from "../lib/musickit";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { DEFAULT_SETTINGS, useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";

function makeTrack(id: string, title = `Track ${id}`, durationMs = 180000): QueueTrack {
  return {
    id,
    catalogId: id.startsWith("i.") ? undefined : id,
    title,
    artist: `Artist ${id}`,
    album: `Album ${id}`,
    artworkUrl: "",
    durationMs,
  };
}

function makeSongResource(
  id: string,
  name: string,
  artist = "Artist",
  album = "Album"
): AppleResource {
  return {
    id,
    type: "songs",
    attributes: {
      name,
      artistName: artist,
      albumName: album,
      durationInMillis: 195000,
      artwork: { url: `https://example.com/${id}/{w}x{h}.{f}` },
      playParams: { id, kind: "song", catalogId: id },
    },
  };
}

function makePlaylistResource(
  id: string,
  name: string,
  tracks?: AppleResource[],
  opts?: { isLocalOnly?: boolean }
): AppleResource {
  return {
    id,
    type: "library-playlists",
    attributes: {
      name,
    },
    relationships: tracks ? { tracks: { data: tracks } } : undefined,
    meta: opts?.isLocalOnly ? { isLocalOnly: true } : undefined,
  };
}

interface MockMusicKitController {
  instance: MusicKitInstance;
  emit: (event: string, payload?: unknown) => void;
  opLog: string[];
  playedSongIds: string[];
}

function createMockMusicKit(): MockMusicKitController {
  const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
  const opLog: string[] = [];
  const playedSongIds: string[] = [];
  let activeIds: string[] = [];
  let activeIndex = -1;

  const instance: MusicKitInstance = {
    isAuthorized: true,
    volume: 0.85,
    repeatMode: 0,
    shuffleMode: 0,
    currentPlaybackTime: 0,
    currentPlaybackDuration: 180,
    isPlaying: false,
    nowPlayingItem: undefined,
    setQueue: vi.fn(async (opts: Record<string, unknown>) => {
      const songs = Array.isArray(opts.songs)
        ? (opts.songs as string[])
        : typeof opts.song === "string"
          ? [opts.song]
          : [];
      opLog.push(`setQueue:${songs.join(",")}`);
      activeIds = [...songs];
      activeIndex = typeof opts.startWith === "number" ? opts.startWith : 0;
      const currentId = activeIds[activeIndex];
      instance.nowPlayingItem = currentId ? { id: currentId } : undefined;
      return {};
    }),
    play: vi.fn(async () => {
      instance.isPlaying = true;
      const currentId = instance.nowPlayingItem?.id || activeIds[activeIndex] || "unknown";
      opLog.push(`play:${currentId}`);
      playedSongIds.push(currentId);
    }),
    pause: vi.fn(async () => {
      instance.isPlaying = false;
      opLog.push("pause");
    }),
    stop: vi.fn(async () => {
      instance.isPlaying = false;
      instance.currentPlaybackTime = 0;
      opLog.push("stop");
    }),
    skipToNextItem: vi.fn(async () => {
      if (activeIndex + 1 < activeIds.length) {
        activeIndex += 1;
        instance.nowPlayingItem = { id: activeIds[activeIndex] };
      }
      opLog.push(`skipNext:${instance.nowPlayingItem?.id || ""}`);
    }),
    skipToPreviousItem: vi.fn(async () => {
      if (activeIndex > 0) {
        activeIndex -= 1;
        instance.nowPlayingItem = { id: activeIds[activeIndex] };
      }
      opLog.push(`skipPrev:${instance.nowPlayingItem?.id || ""}`);
    }),
    seekToTime: vi.fn(async (t: number) => {
      instance.currentPlaybackTime = t;
      opLog.push(`seek:${t}`);
    }),
    authorize: vi.fn(async () => "user-token"),
    unauthorize: vi.fn(async () => {}),
    addEventListener: vi.fn((event: string, cb: (...args: unknown[]) => void) => {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event)!.add(cb);
    }),
    removeEventListener: vi.fn((event: string, cb: (...args: unknown[]) => void) => {
      listeners.get(event)?.delete(cb);
    }),
  };

  return {
    instance,
    opLog,
    playedSongIds,
    emit: (event: string, payload?: unknown) => {
      listeners.get(event)?.forEach((cb) => cb(payload));
    },
  };
}

describe("Gate 2 Challenger Regression Probes (R1-R4)", () => {
  const originalClientWidth = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientWidth"
  );
  const originalOffsetHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "offsetHeight"
  );
  const originalClientHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientHeight"
  );
  const originalResizeObserver = globalThis.ResizeObserver;

  beforeEach(() => {
    vi.restoreAllMocks();
    eventListeners.clear();
    localStorage.clear();

    useSettingsStore.setState({
      settings: {
        ...DEFAULT_SETTINGS,
        crossfadeSecs: 0,
        soundCheck: false,
        autoplayDefault: false,
        lastfmEnabled: false,
        discordRpcEnabled: false,
      },
      loaded: true,
    });

    usePlaybackStore.setState({
      currentTrack: null,
      queue: [],
      unshuffledQueue: [],
      history: [],
      isPlaying: false,
      isTransitioning: false,
      positionSecs: 0,
      durationSecs: 0,
      volume: 0.85,
      isMuted: false,
      shuffle: false,
      repeat: "off",
      autoplay: false,
      lyrics: null,
      lyricsLoading: false,
      scrobbledTrackId: null,
      favorites: {},
    });

    useUiStore.setState({
      isQueueOpen: false,
      isLyricsOpen: false,
      isCinemaOpen: false,
      isEqOpen: false,
      toasts: [],
      pinnedPlaylistIds: [],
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

    useAuthStore.setState({
      status: {
        hasDeveloperToken: true,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: true,
        storefront: "us",
      },
    });

    vi.spyOn(api, "fetchTrackLyrics").mockResolvedValue({
      source: "none",
      isSynced: false,
      isSyllableSynced: false,
      lines: [],
      plainText: null,
    });
    vi.spyOn(api, "updateSmtc").mockResolvedValue(undefined);
    vi.spyOn(api, "updateDiscordPresence").mockResolvedValue(undefined);
    vi.spyOn(api, "broadcastPlaybackState").mockResolvedValue(undefined);
    vi.spyOn(api, "getAutoplayRecommendations").mockResolvedValue([]);
    vi.spyOn(api, "lastfmUpdateNowPlaying").mockResolvedValue(undefined);
  });

  afterEach(() => {
    vi.useRealTimers();
    delete window.MusicKit;
    musicKit.invalidatePreloadedQueue();
    globalThis.ResizeObserver = originalResizeObserver;
    if (originalClientWidth) {
      Object.defineProperty(HTMLElement.prototype, "clientWidth", originalClientWidth);
    } else {
      delete (HTMLElement.prototype as unknown as Record<string, unknown>).clientWidth;
    }
    if (originalOffsetHeight) {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
    }
    if (originalClientHeight) {
      Object.defineProperty(HTMLElement.prototype, "clientHeight", originalClientHeight);
    }
  });

  describe("R1 — Concurrency & Fallback Edge Cases", () => {
    it("serializes repeat='one' next() behind an in-flight playTracks setQueue and clears isTransitioning with zero lockup", async () => {
      const mkMock = createMockMusicKit();
      window.MusicKit = {
        configure: vi.fn(async () => mkMock.instance),
        getInstance: () => mkMock.instance,
      };
      await musicKit.initialize("dev-token", "user-token", "us");

      const t1 = makeTrack("rep-1", "Repeat One Track");
      const t2 = makeTrack("rep-2", "Second Track");

      let releaseSetQueue!: () => void;
      const setQueueGate = new Promise<void>((resolve) => {
        releaseSetQueue = resolve;
      });

      const baseSetQueue = vi.mocked(mkMock.instance.setQueue).getMockImplementation()!;
      vi.mocked(mkMock.instance.setQueue).mockImplementation(async (opts) => {
        await setQueueGate;
        return baseSetQueue(opts);
      });

      usePlaybackStore.setState({ repeat: "one" });
      mkMock.instance.currentPlaybackTime = 42;

      // Variant A: playTracks already entered MusicKit.setQueue (in-flight) when repeat-one next() arrives
      const pPlayA = usePlaybackStore.getState().playTracks([t1, t2], 0);
      await Promise.resolve();
      expect(usePlaybackStore.getState().isTransitioning).toBe(true);

      const pNextA = usePlaybackStore.getState().next();
      expect(usePlaybackStore.getState().isTransitioning).toBe(true);

      releaseSetQueue();
      await act(async () => {
        await Promise.all([pPlayA, pNextA]);
      });

      let state = usePlaybackStore.getState();
      expect(state.isTransitioning).toBe(false);
      expect(state.isPlaying).toBe(true);
      expect(state.currentTrack?.id).toBe("rep-1");
      expect((mkMock.instance.nowPlayingItem as MusicKitInstance["nowPlayingItem"])?.id).toBe(
        "rep-1"
      );
      // Superseded playTracks setQueue completed first, did NOT call play(), then restartCurrentTrack ran seek(0) + play()
      expect(mkMock.opLog).toEqual(["setQueue:rep-1", "seek:0", "play:rep-1"]);

      // Variant B: repeat-one next() arrives BEFORE playTracks' opChain microtask enters setQueue (nowPlayingItem is undefined)
      mkMock.opLog.length = 0;
      mkMock.instance.nowPlayingItem = undefined;
      mkMock.instance.isPlaying = false;
      vi.mocked(mkMock.instance.setQueue).mockImplementation(baseSetQueue);

      const pPlayB = usePlaybackStore.getState().playTracks([t1, t2], 0);
      const pNextB = usePlaybackStore.getState().next();

      await act(async () => {
        await Promise.all([pPlayB, pNextB]);
      });

      state = usePlaybackStore.getState();
      expect(state.isTransitioning).toBe(false);
      expect(state.isPlaying).toBe(true);
      expect(state.currentTrack?.id).toBe("rep-1");
      expect((mkMock.instance.nowPlayingItem as MusicKitInstance["nowPlayingItem"])?.id).toBe(
        "rep-1"
      );
    });

    it("resolves library i.* track without catalogId via searchCatalog fallback and keeps App.tsx progress polling & auto-advance working", async () => {
      vi.useFakeTimers();

      const mkMock = createMockMusicKit();
      window.MusicKit = {
        configure: vi.fn(async () => mkMock.instance),
        getInstance: () => mkMock.instance,
      };
      await musicKit.initialize("dev-token", "user-token", "us");

      vi.spyOn(api, "getSettings").mockResolvedValue({
        ...DEFAULT_SETTINGS,
        crossfadeSecs: 0,
        soundCheck: false,
        autoplayDefault: false,
        lastfmEnabled: false,
        discordRpcEnabled: false,
      });
      vi.spyOn(api, "getAuthStatus").mockResolvedValue({
        hasDeveloperToken: true,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: false,
        storefront: "us",
      });
      vi.spyOn(api, "getMusicKitCredentials").mockRejectedValue(new Error("already initialized"));
      vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
      vi.spyOn(api, "getCachedLibraryResources").mockResolvedValue([]);
      vi.spyOn(api, "getHomeFeed").mockResolvedValue({
        recommendations: [],
        recentlyPlayed: [],
        heavyRotation: [],
      });

      const libTrack: QueueTrack = {
        id: "i.lib-song-42",
        title: "Library Only Name",
        artist: "Library Artist",
        album: "Library Album",
        artworkUrl: "",
        durationMs: 180000,
        playParams: { id: "i.lib-song-42", kind: "song", isLibrary: true },
      };
      const nextTrack = makeTrack("cat-next-88", "Following Track", 180000);

      const baseSetQueue = vi.mocked(mkMock.instance.setQueue).getMockImplementation()!;
      vi.mocked(mkMock.instance.setQueue).mockImplementation(async (opts) => {
        if (Array.isArray(opts.items)) {
          throw new Error("CONTENT_EQUIVALENT: library item requires catalog fallback");
        }
        return baseSetQueue(opts);
      });

      vi.spyOn(api, "searchCatalog").mockResolvedValue({
        results: {
          songs: {
            data: [
              {
                id: "cat-resolved-777",
                type: "songs",
                attributes: {
                  name: "Library Only Name",
                  artistName: "Library Artist",
                  albumName: "Library Album",
                },
              },
            ],
          },
        },
      });

      await act(async () => {
        render(<App />);
      });

      await act(async () => {
        await usePlaybackStore.getState().playTracks([libTrack, nextTrack], 0);
      });

      // MusicKit nowPlayingItem holds the resolved catalog ID, not "i.lib-song-42"
      expect(mkMock.instance.nowPlayingItem?.id).toBe("cat-resolved-777");
      expect(musicKit.doesTrackMatchNowPlaying(libTrack, mkMock.instance.nowPlayingItem)).toBe(
        true
      );

      // App.tsx progress poll must NOT stall on ID mismatch
      mkMock.instance.isPlaying = true;
      mkMock.instance.currentPlaybackDuration = 180;
      mkMock.instance.currentPlaybackTime = 12.5;
      await act(async () => {
        await vi.advanceTimersByTimeAsync(300);
      });
      expect(usePlaybackStore.getState().positionSecs).toBe(12.5);

      // End-of-track auto-advance must fire and move to nextTrack
      mkMock.instance.currentPlaybackTime = 179.8;
      await act(async () => {
        await vi.advanceTimersByTimeAsync(300);
      });
      expect(usePlaybackStore.getState().currentTrack?.id).toBe("cat-next-88");
      expect(mkMock.instance.nowPlayingItem?.id).toBe("cat-next-88");
    });

    it("converges rapid next() -> previous() -> playQueueIndex() burst with slow superseded setQueue and dedupes simultaneous SMTC/hotkey actions", async () => {
      const mkMock = createMockMusicKit();
      window.MusicKit = {
        configure: vi.fn(async () => mkMock.instance),
        getInstance: () => mkMock.instance,
      };
      await musicKit.initialize("dev-token", "user-token", "us");

      const t1 = makeTrack("b1", "Burst 1");
      const t2 = makeTrack("b2", "Burst 2");
      const t3 = makeTrack("b3", "Burst 3");
      const t4 = makeTrack("b4", "Burst 4");
      const t5 = makeTrack("b5", "Burst 5");

      await act(async () => {
        await usePlaybackStore.getState().playTracks([t1, t2, t3, t4, t5], 0);
      });

      mkMock.playedSongIds.length = 0;

      // Make setQueue defer for b2 so next() -> previous() -> playQueueIndex() all overlap
      let releaseB2!: () => void;
      const b2Gate = new Promise<void>((resolve) => {
        releaseB2 = resolve;
      });
      const baseSetQueue = vi.mocked(mkMock.instance.setQueue).getMockImplementation()!;
      vi.mocked(mkMock.instance.setQueue).mockImplementation(async (opts) => {
        const songs = Array.isArray(opts.songs) ? (opts.songs as string[]) : [];
        if (songs[0] === "b2") {
          await b2Gate;
        }
        return baseSetQueue(opts);
      });

      // Invalidating preloaded queue forces setQueue path for the burst
      musicKit.invalidatePreloadedQueue();

      const p1 = usePlaybackStore.getState().next(); // -> b2, queue [b3,b4,b5], hist [b1]
      const p2 = usePlaybackStore.getState().previous(); // -> b1, queue [b2,b3,b4,b5], hist []
      const p3 = usePlaybackStore.getState().playQueueIndex(2); // queue[2] is b4 -> queue [b5], hist []

      releaseB2();
      await act(async () => {
        await Promise.all([p1, p2, p3]);
      });

      const burstState = usePlaybackStore.getState();
      expect(burstState.isTransitioning).toBe(false);
      expect(burstState.currentTrack?.id).toBe("b4");
      expect(burstState.queue.map((t) => t.id)).toEqual(["b5"]);
      expect(burstState.history).toEqual([]);
      expect(mkMock.instance.nowPlayingItem?.id).toBe("b4");
      expect(mkMock.playedSongIds).toEqual(["b4"]);

      // Now verify simultaneous SMTC + hotkey dedupe across play/toggle & previous inside App
      vi.spyOn(api, "getSettings").mockResolvedValue({ ...DEFAULT_SETTINGS, crossfadeSecs: 0 });
      vi.spyOn(api, "getAuthStatus").mockResolvedValue({
        hasDeveloperToken: false,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: false,
        storefront: "us",
      });
      vi.spyOn(api, "getMusicKitCredentials").mockRejectedValue(new Error("skip"));
      vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
      vi.spyOn(api, "getCachedLibraryResources").mockResolvedValue([]);
      vi.spyOn(api, "getHomeFeed").mockResolvedValue({
        recommendations: [],
        recentlyPlayed: [],
        heavyRotation: [],
      });

      await act(async () => {
        render(<App />);
      });

      await act(async () => {
        await usePlaybackStore.getState().playTracks([t1, t2, t3], 2); // current=t3
      });
      usePlaybackStore.setState({ history: [t2, t1], positionSecs: 0 });

      const smtcHandler = eventListeners.get("smtc://command");
      const hotkeyHandler = eventListeners.get("hotkey://triggered");

      const toggleSpy = vi.spyOn(usePlaybackStore.getState(), "togglePlayPause");
      await act(async () => {
        smtcHandler?.({ payload: { action: "play" } });
        hotkeyHandler?.({ payload: "play_pause" });
      });
      expect(toggleSpy).toHaveBeenCalledTimes(1);

      // Simultaneous previous from SMTC and hotkey must only go back once (t3 -> t2, not t1)
      await act(async () => {
        smtcHandler?.({ payload: { action: "previous" } });
        hotkeyHandler?.({ payload: "previous" });
      });
      expect(usePlaybackStore.getState().currentTrack?.id).toBe("b2");
    });
  });

  describe("R2 — Upfront Sizing Edge Cases (CJK / Emoji / Non-breaking / ResizeObserver)", () => {
    const SHORT_LINE = "Hi";
    const CJK_220 = "東京の夜の街を歩いて光るネオンを見上げながら君の声を思い出している".repeat(7);
    const EMOJI_210 = "🔥🎶✨🌙💫🎧🎤🎹".repeat(28);
    const NBSP_220 = ("Supercalifragilisticexpialidocious\u00a0").repeat(7).trim();
    const LATIN_220 =
      "Walking down the endless boulevard under electric rain with every single memory echoing through the neon night while the rhythm carries us forward without ever slowing down tonight "
        .repeat(2)
        .trim();

    function makeMultilingualLyrics(): ParsedLyrics {
      return {
        source: "apple_line",
        isSynced: true,
        isSyllableSynced: false,
        plainText: null,
        lines: [
          { startMs: 0, endMs: 2900, text: SHORT_LINE, words: [], isBackground: false, translation: null },
          { startMs: 3000, endMs: 5900, text: CJK_220, words: [], isBackground: false, translation: null },
          { startMs: 6000, endMs: 8900, text: EMOJI_210, words: [], isBackground: false, translation: null },
          { startMs: 9000, endMs: 11900, text: NBSP_220, words: [], isBackground: false, translation: null },
          { startMs: 12000, endMs: 14900, text: LATIN_220, words: [], isBackground: false, translation: null },
        ],
      };
    }

    it("sizes 200+ char CJK, emoji, non-breaking, and Latin lines upfront in LyricsPanel (drawer & cinema) with ResizeObserver consistency", () => {
      let widthVal = 420;
      Object.defineProperty(HTMLElement.prototype, "clientWidth", {
        configurable: true,
        get: () => widthVal,
      });

      const roCallbacks: Array<() => void> = [];
      globalThis.ResizeObserver = class MockResizeObserver {
        private cb: () => void;
        constructor(cb: ResizeObserverCallback) {
          this.cb = () => cb([], this as unknown as ResizeObserver);
          roCallbacks.push(this.cb);
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      };

      vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(0);
      usePlaybackStore.setState({
        currentTrack: makeTrack("r2-edge", "Edge Lyrics"),
        lyrics: makeMultilingualLyrics(),
        lyricsLoading: false,
        positionSecs: 0,
        durationSecs: 180,
        isPlaying: true,
        isTransitioning: false,
      });

      for (const isCinema of [false, true]) {
        widthVal = isCinema ? 780 : 420;
        roCallbacks.length = 0;

        const { unmount } = render(<LyricsPanel cinema={isCinema} />);

        const shortSize = parseFloat(screen.getByRole("button", { name: SHORT_LINE }).style.fontSize);
        const testLines = [
          { text: CJK_220, startSecs: 3.5 },
          { text: EMOJI_210, startSecs: 6.5 },
          { text: NBSP_220, startSecs: 9.5 },
          { text: LATIN_220, startSecs: 12.5 },
        ];

        const initialSizes = testLines.map(({ text }) => {
          const btn = screen.getByRole("button", { name: text });
          const px = parseFloat(btn.style.fontSize);
          expect(px).toBeLessThan(shortSize);
          expect(px).toBeGreaterThanOrEqual(isCinema ? 16 : 13);
          return { style: btn.style.fontSize, computed: getComputedStyle(btn).fontSize };
        });

        // Activate and then pass each long line; fontSize must stay strictly identical
        testLines.forEach(({ text, startSecs }, idx) => {
          vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(startSecs);
          act(() => {
            usePlaybackStore.setState({ positionSecs: startSecs });
          });
          const activeBtn = screen.getByRole("button", { name: text });
          expect(activeBtn.style.fontSize).toBe(initialSizes[idx].style);
          expect(getComputedStyle(activeBtn).fontSize).toBe(initialSizes[idx].computed);
        });

        vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(16);
        act(() => {
          usePlaybackStore.setState({ positionSecs: 16 });
        });
        testLines.forEach(({ text }, idx) => {
          const pastBtn = screen.getByRole("button", { name: text });
          expect(pastBtn.style.fontSize).toBe(initialSizes[idx].style);
          expect(getComputedStyle(pastBtn).fontSize).toBe(initialSizes[idx].computed);
        });

        // Trigger ResizeObserver update -> sizes update for new width and stay invariant on activation
        widthVal = isCinema ? 1100 : 280;
        act(() => {
          roCallbacks.forEach((cb) => cb());
        });

        const resizedCjkBefore = screen.getByRole("button", { name: CJK_220 }).style.fontSize;
        vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(3.5);
        act(() => {
          usePlaybackStore.setState({ positionSecs: 3.5 });
        });
        expect(screen.getByRole("button", { name: CJK_220 }).style.fontSize).toBe(resizedCjkBefore);

        unmount();
      }
    });

    it("sizes 200+ char CJK/emoji/non-breaking/Latin lines upfront in MiniPlayer drawer with ResizeObserver updates", () => {
      let widthVal = 310;
      Object.defineProperty(HTMLElement.prototype, "clientWidth", {
        configurable: true,
        get: () => widthVal,
      });

      const roCallbacks: Array<() => void> = [];
      globalThis.ResizeObserver = class MockResizeObserver {
        private cb: () => void;
        constructor(cb: ResizeObserverCallback) {
          this.cb = () => cb([], this as unknown as ResizeObserver);
          roCallbacks.push(this.cb);
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      };

      const lyrics = makeMultilingualLyrics();
      const track = makeTrack("r2-mini-edge", "Mini Edge");

      render(<MiniPlayer />);
      fireEvent.click(screen.getByRole("button", { name: "Toggle lyrics" }));

      const syncHandler = eventListeners.get("playback://state-sync");
      expect(syncHandler).toBeDefined();

      act(() => {
        syncHandler?.({
          payload: {
            currentTrack: track,
            isPlaying: false,
            positionSecs: 0,
            durationSecs: 180,
            queue: [],
            lyrics,
          },
        });
      });

      const shortSize = parseFloat(screen.getByRole("button", { name: SHORT_LINE }).style.fontSize);
      const initialCjkSize = screen.getByRole("button", { name: CJK_220 }).style.fontSize;
      const initialEmojiSize = screen.getByRole("button", { name: EMOJI_210 }).style.fontSize;
      const initialNbspSize = screen.getByRole("button", { name: NBSP_220 }).style.fontSize;
      const initialLatinSize = screen.getByRole("button", { name: LATIN_220 }).style.fontSize;

      for (const s of [initialCjkSize, initialEmojiSize, initialNbspSize, initialLatinSize]) {
        expect(parseFloat(s)).toBeLessThan(shortSize);
        expect(parseFloat(s)).toBeGreaterThanOrEqual(11.5);
      }

      // Activate CJK line
      act(() => {
        syncHandler?.({
          payload: {
            currentTrack: track,
            isPlaying: false,
            positionSecs: 3.5,
            durationSecs: 180,
            queue: [],
            lyrics,
          },
        });
      });
      expect(screen.getByRole("button", { name: CJK_220 }).style.fontSize).toBe(initialCjkSize);

      // Resize MiniPlayer drawer via ResizeObserver and re-check activation invariance
      widthVal = 420;
      act(() => {
        roCallbacks.forEach((cb) => cb());
      });
      const updatedEmojiSize = screen.getByRole("button", { name: EMOJI_210 }).style.fontSize;
      act(() => {
        syncHandler?.({
          payload: {
            currentTrack: track,
            isPlaying: false,
            positionSecs: 6.5,
            durationSecs: 180,
            queue: [],
            lyrics,
          },
        });
      });
      expect(screen.getByRole("button", { name: EMOJI_210 }).style.fontSize).toBe(updatedEmojiSize);
    });
  });

  describe("R3 — Bannerless ArtistPage Edge Cases", () => {
    it("renders compact avatar header with zero .bezel-shell, zero bg-zinc-900, and zero static/logo image when editorialArtwork exists without editorialVideo", async () => {
      const artistWithEditorialArtNoVideo: AppleResource = {
        id: "art-den",
        type: "artists",
        attributes: {
          name: "Đen",
          genreNames: ["Hip-Hop/Rap", "V-Pop"],
          artwork: { url: "https://example.com/den-avatar/{w}x{h}.{f}" },
          editorialArtwork: {
            subscriptionHero: { url: "https://example.com/den-hero/{w}x{h}.{f}" },
            bannerUber: { url: "https://example.com/den-uber/{w}x{h}.{f}" },
            storeFlowcase: { url: "https://example.com/den-flow/{w}x{h}.{f}" },
            musicContentWhiteLogoTrimmed: { url: "https://example.com/den-logo/{w}x{h}.{f}" },
          },
          // Also verify empty editorialVideo object without .video URL stays bannerless
          editorialVideo: {
            motionArtistWide16x9: {},
          },
        },
        views: {
          "top-songs": {
            data: [makeSongResource("den-s1", "Lối Nhỏ", "Đen")],
          },
        },
      };

      vi.spyOn(api, "getArtistDetails").mockResolvedValue(artistWithEditorialArtNoVideo);

      const { container } = render(
        <MemoryRouter initialEntries={["/artist/art-den"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );

      const header = await screen.findByTestId("artist-profile-header");
      expect(header).toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "Đen" })).toBeInTheDocument();
      expect(screen.getByText("Hip-Hop/Rap • V-Pop")).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /Play Đen top songs/i })).toBeInTheDocument();

      // Zero banner shell / dark banner box / static background image / white logo img
      expect(container.querySelector(".bezel-shell")).toBeNull();
      expect(container.querySelector(".bg-zinc-900")).toBeNull();
      expect(container.querySelector("video")).toBeNull();
      expect(screen.queryByAltText("Đen")).toBeNull();

      const avatarImg = screen.getByAltText("Đen avatar") as HTMLImageElement;
      expect(avatarImg.src).toBe("https://example.com/den-avatar/600x600.jpg");
      expect(avatarImg.closest(".rounded-full")).toBeTruthy();
    });

    it("keeps video banner intact when editorialVideo has a valid video URL", async () => {
      const artistWithVideo: AppleResource = {
        id: "art-vid",
        type: "artists",
        attributes: {
          name: "Video Artist",
          genreNames: ["Pop"],
          artwork: { url: "https://example.com/vid-avatar/{w}x{h}.{f}" },
          editorialArtwork: {
            subscriptionHero: { url: "https://example.com/vid-hero/{w}x{h}.{f}" },
          },
          editorialVideo: {
            motionArtistWide16x9: { video: "https://example.com/banner.mp4" },
          },
        },
        views: {
          "top-songs": {
            data: [makeSongResource("vs1", "Hit Song", "Video Artist")],
          },
        },
      };

      vi.spyOn(api, "getArtistDetails").mockResolvedValue(artistWithVideo);

      const { container } = render(
        <MemoryRouter initialEntries={["/artist/art-vid"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );

      await waitFor(() => {
        expect(screen.getByRole("heading", { name: "Video Artist" })).toBeInTheDocument();
      });

      expect(screen.queryByTestId("artist-profile-header")).toBeNull();
      expect(container.querySelector(".bezel-shell")).toBeTruthy();
      expect(container.querySelector(".bg-zinc-900")).toBeTruthy();
      const video = container.querySelector("video") as HTMLVideoElement;
      expect(video).toBeTruthy();
      expect(video.src).toContain("https://example.com/banner.mp4");
    });
  });

  describe("R4 — Cross-Playlist Isolation & Filtered Duplicate Track Removal", () => {
    it("never leaks p.A tracks onto p.B when navigating to a summary-only or 404/deleted playlist, and cancels stale p.A fetches", async () => {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
        configurable: true,
        value: 600,
      });
      Object.defineProperty(HTMLElement.prototype, "clientHeight", {
        configurable: true,
        value: 600,
      });

      const trackA1 = makeSongResource("sA1", "Playlist A Secret Track 1", "Artist A");
      const trackA2 = makeSongResource("sA2", "Playlist A Secret Track 2", "Artist A");
      const plASummary = makePlaylistResource("p.A", "Playlist A");
      const plADetailed = makePlaylistResource("p.A", "Playlist A", [trackA1, trackA2]);
      const plBSummaryNoTracks = makePlaylistResource("p.B", "Playlist B");

      useLibraryStore.setState({
        playlists: [plASummary, plBSummaryNoTracks],
      });

      let resolveSlowA!: (res: AppleResource) => void;
      const slowAPromise = new Promise<AppleResource>((resolve) => {
        resolveSlowA = resolve;
      });

      const detailsSpy = vi
        .spyOn(api, "getPlaylistDetails")
        .mockResolvedValueOnce(plADetailed)
        .mockRejectedValueOnce(new Error("404: Playlist 'p.B' has been deleted"))
        .mockImplementationOnce(() => slowAPromise)
        .mockResolvedValueOnce(makePlaylistResource("p.B", "Playlist B", []));

      function NavHelper() {
        const nav = useNavigate();
        return (
          <div>
            <button type="button" onClick={() => nav("/playlist/p.B?lib=1")}>
              Go to B
            </button>
            <button type="button" onClick={() => nav("/playlist/p.A?lib=1")}>
              Go to A
            </button>
          </div>
        );
      }

      render(
        <MemoryRouter initialEntries={["/playlist/p.A?lib=1"]}>
          <NavHelper />
          <Routes>
            <Route path="/playlist/:id" element={<PlaylistPage />} />
          </Routes>
        </MemoryRouter>
      );

      // 1. On p.A, p.A's tracks render
      expect(await screen.findByText("Playlist A Secret Track 1")).toBeInTheDocument();

      // 2. Navigate to p.B (summary without tracks in libraryStore, API returns 404/deleted)
      fireEvent.click(screen.getByRole("button", { name: "Go to B" }));

      expect(await screen.findByText("Playlist not found.")).toBeInTheDocument();
      expect(screen.queryByText("Playlist A Secret Track 1")).toBeNull();
      expect(screen.queryByText("Playlist A Secret Track 2")).toBeNull();

      // 3. Navigate to p.A (slow fetch) and immediately back to p.B (empty playlist) -> late p.A must not leak
      fireEvent.click(screen.getByRole("button", { name: "Go to A" }));
      fireEvent.click(screen.getByRole("button", { name: "Go to B" }));

      expect(await screen.findByRole("heading", { name: "Playlist B" })).toBeInTheDocument();
      await act(async () => {
        resolveSlowA(plADetailed);
      });

      expect(screen.getByRole("heading", { name: "Playlist B" })).toBeInTheDocument();
      expect(screen.queryByText("Playlist A Secret Track 1")).toBeNull();
      expect(detailsSpy).toHaveBeenCalledTimes(4);
    });

    it("removes the exact rawIndex when filtering matches duplicate track IDs in PlaylistPage", async () => {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
        configurable: true,
        value: 600,
      });
      Object.defineProperty(HTMLElement.prototype, "clientHeight", {
        configurable: true,
        value: 600,
      });

      const dup0 = makeSongResource("dup-id", "Duplicate Anthem", "Artist Dup");
      const mid1 = makeSongResource("other-id", "Middle Song", "Artist Mid");
      const dup2 = makeSongResource("dup-id", "Duplicate Anthem", "Artist Dup");
      const tail3 = makeSongResource("tail-id", "Closing Song", "Artist Tail");

      const pl = makePlaylistResource("p.dups", "Dup Playlist", [dup0, mid1, dup2, tail3]);
      useLibraryStore.setState({ playlists: [pl] });
      vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(pl);

      const updateTracksSpy = vi.spyOn(api, "updatePlaylistTracks").mockResolvedValue({
        playlist: makePlaylistResource("p.dups", "Dup Playlist", [dup0, mid1, tail3]),
        syncedToApple: true,
        fallbackReason: null,
      });

      render(
        <MemoryRouter initialEntries={["/playlist/p.dups?lib=1"]}>
          <Routes>
            <Route path="/playlist/:id" element={<PlaylistPage />} />
          </Routes>
        </MemoryRouter>
      );

      expect(await screen.findByText("Middle Song")).toBeInTheDocument();

      const filterInput = screen.getByLabelText("Filter playlist tracks");
      fireEvent.change(filterInput, { target: { value: "Duplicate" } });

      // While filtered, reorder controls must be disabled and only the 2 matching rows shown
      expect(screen.queryByText("Middle Song")).toBeNull();
      expect(screen.queryByRole("button", { name: /Move .* up/i })).toBeNull();

      const removeBtns = screen.getAllByRole("button", {
        name: "Remove Duplicate Anthem from playlist",
      });
      expect(removeBtns).toHaveLength(2);

      // Click Remove on the SECOND filtered match (filteredIndex=1 -> rawIndex=2)
      await act(async () => {
        fireEvent.click(removeBtns[1]);
      });

      expect(updateTracksSpy).toHaveBeenCalledTimes(1);
      expect(updateTracksSpy).toHaveBeenCalledWith(
        "p.dups",
        [
          ["dup-id", "songs"],
          ["other-id", "songs"],
          ["tail-id", "songs"],
        ],
        expect.any(Array)
      );
      const sentResources = updateTracksSpy.mock.calls[0][2]!;
      expect(sentResources.map((r) => r.id)).toEqual(["dup-id", "other-id", "tail-id"]);
    });
  });
});
