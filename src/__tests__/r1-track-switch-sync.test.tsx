import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { QueueTrack } from "../types/apple";

const eventListeners = new Map<string, (event: { payload: unknown }) => void>();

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
import { QueueDrawer } from "../components/QueueDrawer";
import { api } from "../lib/tauri";
import { musicKit, type MusicKitInstance } from "../lib/musickit";
import { usePlaybackStore } from "../stores/playbackStore";
import { DEFAULT_SETTINGS, useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";

function makeTrack(id: string, title = `Track ${id}`, durationMs = 180000): QueueTrack {
  return {
    id,
    catalogId: id,
    title,
    artist: `Artist ${id}`,
    album: `Album ${id}`,
    artworkUrl: "",
    durationMs,
  };
}

interface MockMusicKitController {
  instance: MusicKitInstance;
  emit: (event: string, payload?: unknown) => void;
  queuedIdsHistory: string[][];
  playedSongIds: string[];
}

function createMockMusicKit(): MockMusicKitController {
  const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
  const queuedIdsHistory: string[][] = [];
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
      activeIds = [...songs];
      activeIndex = typeof opts.startWith === "number" ? opts.startWith : 0;
      if (songs.length > 0) {
        queuedIdsHistory.push([...songs]);
        const currentId = activeIds[activeIndex];
        instance.nowPlayingItem = currentId ? { id: currentId } : undefined;
      }
      if (opts.startPlaying) {
        instance.isPlaying = true;
        if (activeIds[activeIndex]) {
          playedSongIds.push(activeIds[activeIndex]);
        }
      }
      return {};
    }),
    play: vi.fn(async () => {
      instance.isPlaying = true;
      const currentId = instance.nowPlayingItem?.id || activeIds[activeIndex];
      if (currentId) {
        playedSongIds.push(currentId);
      }
    }),
    pause: vi.fn(async () => {
      instance.isPlaying = false;
    }),
    stop: vi.fn(async () => {
      instance.isPlaying = false;
      instance.currentPlaybackTime = 0;
    }),
    skipToNextItem: vi.fn(async () => {
      if (activeIndex + 1 < activeIds.length) {
        activeIndex += 1;
        instance.nowPlayingItem = { id: activeIds[activeIndex] };
      }
    }),
    skipToPreviousItem: vi.fn(async () => {
      if (activeIndex > 0) {
        activeIndex -= 1;
        instance.nowPlayingItem = { id: activeIds[activeIndex] };
      }
    }),
    seekToTime: vi.fn(async (t: number) => {
      instance.currentPlaybackTime = t;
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
    queuedIdsHistory,
    playedSongIds,
    emit: (event: string, payload?: unknown) => {
      listeners.get(event)?.forEach((cb) => cb(payload));
    },
  };
}

describe("R1 — Track-Switch Audio & UI Synchronization", () => {
  let mkMock: MockMusicKitController;

  beforeEach(async () => {
    vi.restoreAllMocks();
    eventListeners.clear();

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

    mkMock = createMockMusicKit();
    window.MusicKit = {
      configure: vi.fn(async () => mkMock.instance),
      getInstance: () => mkMock.instance,
    };
    musicKit.invalidatePreloadedQueue();
    await musicKit.initialize("dev-token", "user-token", "us");
  });

  afterEach(() => {
    vi.useRealTimers();
    delete window.MusicKit;
  });

  it("cancels superseded playTracks calls so late Track A setQueue never calls play() and final track is Track C", async () => {
    const trackA = makeTrack("cat-A", "Track A");
    const trackB = makeTrack("cat-B", "Track B");
    const trackC = makeTrack("cat-C", "Track C");

    let resolveSetQueueA!: () => void;
    const deferredA = new Promise<void>((resolve) => {
      resolveSetQueueA = resolve;
    });

    const originalSetQueueImpl = vi.mocked(mkMock.instance.setQueue).getMockImplementation()!;
    vi.mocked(mkMock.instance.setQueue).mockImplementation(async (opts) => {
      const songs = (opts.songs as string[] | undefined) || [];
      if (songs[0] === "cat-A") {
        await deferredA;
      }
      return originalSetQueueImpl(opts);
    });

    const pA = usePlaybackStore.getState().playTracks([trackA], 0);
    const pB = usePlaybackStore.getState().playTracks([trackB], 0);
    const pC = usePlaybackStore.getState().playTracks([trackC], 0);

    // Let B and C settle/serialize while A's initial setQueue is still pending, then resolve A
    await Promise.resolve();
    resolveSetQueueA();

    await act(async () => {
      await Promise.all([pA, pB, pC]);
    });

    const state = usePlaybackStore.getState();
    expect(state.currentTrack?.id).toBe("cat-C");
    expect(state.isTransitioning).toBe(false);
    // Neither Track A nor Track B was ever played; only Track C ends up queued & played
    expect(mkMock.playedSongIds).not.toContain("cat-A");
    expect(mkMock.playedSongIds).not.toContain("cat-B");
    expect(mkMock.playedSongIds[mkMock.playedSongIds.length - 1]).toBe("cat-C");
    expect(mkMock.queuedIdsHistory[mkMock.queuedIdsHistory.length - 1]).toEqual(["cat-C"]);
    // Intermediate unplayed tracks A and B must not pollute history
    expect(state.history).toEqual([]);
  });

  it("converges rapid next() and previous() calls onto the exact N-th track without double-skipping or clobbering history", async () => {
    const t1 = makeTrack("s1", "One");
    const t2 = makeTrack("s2", "Two");
    const t3 = makeTrack("s3", "Three");
    const t4 = makeTrack("s4", "Four");

    await act(async () => {
      await usePlaybackStore.getState().playTracks([t1, t2, t3, t4], 0);
    });

    expect(usePlaybackStore.getState().currentTrack?.id).toBe("s1");

    // Rapid double next() while transitioning -> must land cleanly on s3 (not drop 2nd click, not jump to s4)
    await act(async () => {
      const n1 = usePlaybackStore.getState().next();
      const n2 = usePlaybackStore.getState().next();
      await Promise.all([n1, n2]);
    });

    let state = usePlaybackStore.getState();
    expect(state.currentTrack?.id).toBe("s3");
    expect(state.queue.map((t) => t.id)).toEqual(["s4"]);
    expect(mkMock.instance.nowPlayingItem?.id).toBe("s3");

    // Rapid previous() when pos <= 3s -> goes back cleanly without history clobber
    usePlaybackStore.setState({ positionSecs: 0.5 });
    await act(async () => {
      await usePlaybackStore.getState().previous();
    });

    state = usePlaybackStore.getState();
    expect(state.currentTrack?.id).toBe("s2");
    expect(state.queue.map((t) => t.id)).toEqual(["s3", "s4"]);
    expect(mkMock.instance.nowPlayingItem?.id).toBe("s2");
  });

  it("invalidates preloaded MusicKit queue on toggleShuffle and playShuffled so audio matches shuffled currentTrack", async () => {
    const t1 = makeTrack("sh1", "Shuffle 1");
    const t2 = makeTrack("sh2", "Shuffle 2");
    const t3 = makeTrack("sh3", "Shuffle 3");
    const t4 = makeTrack("sh4", "Shuffle 4");

    const invalidateSpy = vi.spyOn(musicKit, "invalidatePreloadedQueue");
    const playQueueSpy = vi.spyOn(musicKit, "playQueue");

    await act(async () => {
      await usePlaybackStore.getState().playTracks([t1, t2, t3, t4], 0);
    });

    invalidateSpy.mockClear();
    playQueueSpy.mockClear();

    act(() => {
      usePlaybackStore.getState().toggleShuffle();
    });
    expect(invalidateSpy).toHaveBeenCalled();
    expect(usePlaybackStore.getState().shuffle).toBe(true);

    const expectedNext = usePlaybackStore.getState().queue[0];
    await act(async () => {
      await usePlaybackStore.getState().next();
    });

    expect(playQueueSpy).toHaveBeenCalledTimes(1);
    expect(playQueueSpy.mock.calls[0][0][0].id).toBe(expectedNext.id);
    expect(usePlaybackStore.getState().currentTrack?.id).toBe(expectedNext.id);
    expect(mkMock.instance.nowPlayingItem?.id).toBe(expectedNext.id);

    playQueueSpy.mockClear();
    await act(async () => {
      await usePlaybackStore.getState().playShuffled([t1, t2, t3, t4]);
    });
    const currentAfterPlayShuffled = usePlaybackStore.getState().currentTrack;
    expect(currentAfterPlayShuffled).toBeTruthy();
    expect(playQueueSpy).toHaveBeenCalled();
    expect(playQueueSpy.mock.calls[0][0][0].id).toBe(currentAfterPlayShuffled?.id);
  });

  it("plays selected QueueDrawer Up Next item via playQueueIndex without wiping remaining queue", async () => {
    const t1 = makeTrack("q1", "Queue Track 1");
    const t2 = makeTrack("q2", "Queue Track 2");
    const t3 = makeTrack("q3", "Queue Track 3");
    const t4 = makeTrack("q4", "Queue Track 4");
    const t5 = makeTrack("q5", "Queue Track 5");

    await act(async () => {
      await usePlaybackStore.getState().playTracks([t1, t2, t3, t4, t5], 0);
    });
    useUiStore.setState({ isQueueOpen: true });

    render(<QueueDrawer />);

    // Click index 2 in Up Next ("Queue Track 4")
    const targetBtn = screen.getByRole("button", { name: /^Queue Track 4\b/i });
    await act(async () => {
      fireEvent.click(targetBtn);
    });

    const state = usePlaybackStore.getState();
    expect(state.currentTrack?.id).toBe("q4");
    expect(state.queue.map((t) => t.id)).toEqual(["q5"]);
    expect(state.history.map((t) => t.id)).toContain("q1");
    expect(mkMock.instance.nowPlayingItem?.id).toBe("q4");
  });

  it("ignores stale post-switch currentPlaybackTime and fires end-of-track auto-advance at most once per track", async () => {
    vi.useFakeTimers();

    vi.spyOn(api, "getSettings").mockResolvedValue({
      ...DEFAULT_SETTINGS,
      crossfadeSecs: 0,
      soundCheck: false,
      autoplayDefault: false,
      lastfmEnabled: false,
      discordRpcEnabled: false,
    });
    vi.spyOn(api, "getAuthStatus").mockResolvedValue({
      hasDeveloperToken: false,
      developerTokenExp: null,
      developerTokenIss: null,
      isSignedIn: false,
      storefront: "us",
    });
    vi.spyOn(api, "getMusicKitCredentials").mockRejectedValue(new Error("not signed in"));
    vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
    vi.spyOn(api, "getCachedLibraryResources").mockResolvedValue([]);
    vi.spyOn(api, "getHomeFeed").mockResolvedValue({
      recommendations: [],
      recentlyPlayed: [],
      heavyRotation: [],
    });

    const t1 = makeTrack("e1", "Ending Track 1", 180000);
    const t2 = makeTrack("e2", "Next Track 2", 180000);
    const t3 = makeTrack("e3", "Third Track 3", 180000);

    render(<App />);

    await act(async () => {
      await usePlaybackStore.getState().playTracks([t1, t2, t3], 0);
    });

    // Simulate stale MusicKit position from previous track right after switching to t2
    await act(async () => {
      await usePlaybackStore.getState().next();
    });
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("e2");

    // Stale high playback time (>= dur - 0.35) before fresh position is observed
    mkMock.instance.isPlaying = true;
    mkMock.instance.currentPlaybackDuration = 180;
    mkMock.instance.currentPlaybackTime = 179.9;

    const nextSpy = vi.spyOn(usePlaybackStore.getState(), "next");

    await act(async () => {
      await vi.advanceTimersByTimeAsync(750);
    });

    // Must NOT double-switch on stale time
    expect(nextSpy).not.toHaveBeenCalled();
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("e2");

    // Now simulate fresh playback position on Track 2
    mkMock.instance.currentPlaybackTime = 1.0;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300);
    });
    expect(nextSpy).not.toHaveBeenCalled();

    // Now Track 2 reaches the end: should auto-advance ONCE to Track 3
    mkMock.instance.currentPlaybackTime = 179.8;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(750);
    });

    expect(nextSpy).toHaveBeenCalledTimes(1);
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("e3");
  });

  it("deduplicates simultaneous SMTC and global hotkey next events within 80ms", async () => {
    vi.spyOn(api, "getSettings").mockResolvedValue({ ...DEFAULT_SETTINGS, crossfadeSecs: 0 });
    vi.spyOn(api, "getAuthStatus").mockResolvedValue({
      hasDeveloperToken: false,
      developerTokenExp: null,
      developerTokenIss: null,
      isSignedIn: false,
      storefront: "us",
    });
    vi.spyOn(api, "getMusicKitCredentials").mockRejectedValue(new Error("not signed in"));
    vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
    vi.spyOn(api, "getCachedLibraryResources").mockResolvedValue([]);
    vi.spyOn(api, "getHomeFeed").mockResolvedValue({
      recommendations: [],
      recentlyPlayed: [],
      heavyRotation: [],
    });

    const t1 = makeTrack("d1", "Dedupe 1");
    const t2 = makeTrack("d2", "Dedupe 2");
    const t3 = makeTrack("d3", "Dedupe 3");

    render(<App />);

    await act(async () => {
      await usePlaybackStore.getState().playTracks([t1, t2, t3], 0);
    });

    const smtcHandler = eventListeners.get("smtc://command");
    const hotkeyHandler = eventListeners.get("hotkey://triggered");
    expect(smtcHandler).toBeDefined();
    expect(hotkeyHandler).toBeDefined();

    await act(async () => {
      smtcHandler?.({ payload: { action: "next" } });
      hotkeyHandler?.({ payload: "next" });
    });

    // Only one skip should occur -> lands on d2, not d3
    expect(usePlaybackStore.getState().currentTrack?.id).toBe("d2");
  });
});
