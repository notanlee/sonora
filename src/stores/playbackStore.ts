import { create } from "zustand";
import { api, resourceToQueueTrack } from "../lib/tauri";
import type { MusicKitInstance } from "../lib/musickit";
import { musicKit } from "../lib/musickit";
import { extractPaletteFromImage } from "../lib/colorExtract";
import type { ParsedLyrics, QueueTrack } from "../types/apple";
import { useUiStore } from "./uiStore";
import { useSettingsStore } from "./settingsStore";

export type RepeatMode = "off" | "all" | "one";

interface PlaybackState {
  currentTrack: QueueTrack | null;
  queue: QueueTrack[];
  unshuffledQueue: QueueTrack[];
  history: QueueTrack[];
  isPlaying: boolean;
  isTransitioning: boolean;
  positionSecs: number;
  durationSecs: number;
  volume: number;
  isMuted: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  autoplay: boolean;
  lyrics: ParsedLyrics | null;
  lyricsLoading: boolean;
  scrobbledTrackId: string | null;
  trackStartUnix: number;
  favorites: Record<string, boolean>;
  activePlayReqId: number;
  observedFreshPositionForReqId: number | null;
  autoAdvanceTriggeredForReqId: number | null;

  playTracks: (
    tracks: QueueTrack[],
    startIndex?: number,
    skipReshuffle?: boolean,
    usePreloadedDirection?: "next" | "prev"
  ) => Promise<void>;
  playQueueIndex: (index: number) => Promise<void>;
  playShuffled: (tracks: QueueTrack[]) => Promise<void>;
  playSingle: (track: QueueTrack) => Promise<void>;
  reconcileNativeAdvance: (itemId: string, item?: MusicKitInstance["nowPlayingItem"]) => void;
  togglePlayPause: () => Promise<void>;
  pause: () => Promise<void>;
  stop: () => Promise<void>;
  next: () => Promise<void>;
  previous: () => Promise<void>;
  seek: (secs: number) => Promise<void>;
  setVolume: (vol: number) => void;
  toggleMute: () => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  toggleAutoplay: () => void;
  setAutoplay: (enabled: boolean) => void;
  playNextInQueue: (track: QueueTrack) => void;
  playLastInQueue: (track: QueueTrack) => void;
  reorderQueue: (fromIdx: number, toIdx: number) => void;
  removeFromQueue: (idx: number) => void;
  clearQueue: () => void;
  tickProgress: (posSecs: number, durSecs: number, playing: boolean) => void;
  toggleFavorite: (track: QueueTrack) => Promise<void>;
  syncExternalWindows: (includeDiscord?: boolean) => void;
}

function shuffleList<T>(items: T[]): T[] {
  const arr = [...items];
  for (let i = arr.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [arr[i], arr[j]] = [arr[j], arr[i]];
  }
  return arr;
}

let activePlayReqId = 0;
let activeVolumeFadeTimer: number | undefined;
let lastMismatchResyncKey = "";

function cancelVolumeFade() {
  if (activeVolumeFadeTimer !== undefined) {
    window.clearInterval(activeVolumeFadeTimer);
    activeVolumeFadeTimer = undefined;
  }
}

function getEffectiveVolume(volume: number, isMuted: boolean, soundCheck: boolean): number {
  if (isMuted) return 0;
  const clamped = Math.max(0, Math.min(1, volume));
  return soundCheck ? Math.min(clamped, 0.88) : clamped;
}

function safeSetMusicKitVolume(vol: number) {
  try {
    musicKit.setVolume(vol);
  } catch {
    // Never let volume control failures interrupt playback
  }
}

function rampVolumeIn(targetVol: number, crossfadeSecs: number, reqId: number) {
  cancelVolumeFade();
  if (crossfadeSecs <= 0 || targetVol <= 0.01) {
    safeSetMusicKitVolume(targetVol);
    return;
  }
  const durationMs = Math.min(Math.max(crossfadeSecs, 0.5) * 350, 2600);
  const steps = Math.max(6, Math.round(durationMs / 50));
  let step = 0;
  safeSetMusicKitVolume(Math.max(0.04, targetVol * 0.12));
  activeVolumeFadeTimer = window.setInterval(() => {
    if (reqId !== usePlaybackStore.getState().activePlayReqId) {
      cancelVolumeFade();
      return;
    }
    step += 1;
    const progress = Math.min(1, step / steps);
    const eased = progress * (2 - progress);
    safeSetMusicKitVolume(targetVol * eased);
    if (progress >= 1) {
      cancelVolumeFade();
    }
  }, Math.round(durationMs / steps));
}

async function fadeOutBeforeSwitch(currentVol: number, crossfadeSecs: number, reqId: number) {
  if (crossfadeSecs <= 0 || currentVol <= 0.01) return;
  const fadeOutMs = Math.min(crossfadeSecs * 80, 320);
  const steps = 4;
  const stepMs = Math.max(20, Math.round(fadeOutMs / steps));
  for (let i = steps - 1; i >= 1; i--) {
    if (reqId !== usePlaybackStore.getState().activePlayReqId) return;
    safeSetMusicKitVolume(currentVol * (i / steps));
    await new Promise((r) => window.setTimeout(r, stepMs));
  }
}

function doesTrackMatchItem(
  track: QueueTrack,
  itemId: string,
  item?: MusicKitInstance["nowPlayingItem"]
): boolean {
  if (track.id === itemId || track.catalogId === itemId || track.playParams?.id === itemId) {
    return true;
  }
  if (
    musicKit.getResolvedCatalogId(track.id) === itemId ||
    (track.playParams?.id && musicKit.getResolvedCatalogId(track.playParams.id) === itemId)
  ) {
    return true;
  }
  if (item) {
    return musicKit.doesTrackMatchNowPlaying(track, item);
  }
  return false;
}

const MAX_PREFETCH_CACHE = 40;
const lyricsCache = new Map<string, ParsedLyrics>();
const paletteCache = new Map<string, { primary: string; secondary: string; tertiary: string }>();

function cacheSet<K, V>(map: Map<K, V>, key: K, val: V) {
  if (map.size >= MAX_PREFETCH_CACHE) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
  map.set(key, val);
}

let prefetchTimer: number | undefined;
function prefetchUpcoming(upcoming: QueueTrack[]) {
  if (prefetchTimer) window.clearTimeout(prefetchTimer);
  const targets = upcoming.slice(0, 2);
  if (targets.length === 0) return;

  prefetchTimer = window.setTimeout(() => {
    for (const track of targets) {
      if (track.artworkUrl && !paletteCache.has(track.artworkUrl)) {
        const img = new Image();
        img.crossOrigin = "anonymous";
        img.src = track.artworkUrl;
        extractPaletteFromImage(track.artworkUrl)
          .then((p) => cacheSet(paletteCache, track.artworkUrl, p))
          .catch(() => {});
      }
      if (!lyricsCache.has(track.id)) {
        api
          .fetchTrackLyrics({
            catalogSongId: track.catalogId || track.id,
            trackName: track.title,
            artistName: track.artist,
            albumName: track.album || null,
            durationSecs: track.durationMs ? Math.round(track.durationMs / 1000) : null,
          })
          .then((lyr) => cacheSet(lyricsCache, track.id, lyr))
          .catch(() => {});
      }
    }
  }, 350);
}

export const usePlaybackStore = create<PlaybackState>((set, get) => {
  const triggerTrackMetadataAndSync = (
    selected: QueueTrack,
    remaining: QueueTrack[],
    reqId: number
  ) => {
    const cachedLyrics = lyricsCache.get(selected.id) || null;
    const cachedPalette = selected.artworkUrl ? paletteCache.get(selected.artworkUrl) : undefined;

    if (cachedPalette) {
      useUiStore.getState().setMeshPalette(cachedPalette);
    } else if (selected.artworkUrl) {
      extractPaletteFromImage(selected.artworkUrl)
        .then((palette) => {
          cacheSet(paletteCache, selected.artworkUrl, palette);
          if (reqId === get().activePlayReqId) {
            useUiStore.getState().setMeshPalette(palette);
          }
        })
        .catch(() => {});
    }

    if (!cachedLyrics) {
      api
        .fetchTrackLyrics({
          catalogSongId: selected.catalogId || selected.id,
          trackName: selected.title,
          artistName: selected.artist,
          albumName: selected.album || null,
          durationSecs: selected.durationMs ? Math.round(selected.durationMs / 1000) : null,
        })
        .then((lyrics) => {
          cacheSet(lyricsCache, selected.id, lyrics);
          if (reqId === get().activePlayReqId && get().currentTrack?.id === selected.id) {
            set({ lyrics, lyricsLoading: false });
            get().syncExternalWindows(false);
          }
        })
        .catch(() => {
          if (reqId === get().activePlayReqId && get().currentTrack?.id === selected.id) {
            set({ lyricsLoading: false });
          }
        });
    }

    if (get().autoplay && remaining.length <= 2 && (selected.catalogId || selected.id)) {
      api
        .getAutoplayRecommendations(selected.catalogId || selected.id)
        .then((recs) => {
          if (reqId !== get().activePlayReqId) return;
          if (recs.length > 0) {
            const extra = recs.map(resourceToQueueTrack);
            set((s) => ({ queue: [...s.queue, ...extra] }));
          }
        })
        .catch(() => {});
    }
  };

  const executePlayTracks = async (
    tracks: QueueTrack[],
    startIndex = 0,
    skipReshuffle = false,
    usePreloadedDirection?: "next" | "prev",
    historyOverride?: QueueTrack[]
  ) => {
    if (tracks.length === 0) return;
    const reqId = ++activePlayReqId;
    const selected = tracks[startIndex] || tracks[0];
    const originalRemaining = tracks.slice(startIndex + 1);
    let remaining = originalRemaining;
    if (!skipReshuffle && get().shuffle && remaining.length > 1) {
      remaining = shuffleList(remaining);
    }

    const cachedLyrics = lyricsCache.get(selected.id) || null;
    const prevState = get();
    const prev = prevState.currentTrack;
    const wasPlaying = prevState.isPlaying;
    const settings = useSettingsStore.getState().settings;
    const targetVol = getEffectiveVolume(prevState.volume, prevState.isMuted, settings.soundCheck);

    cancelVolumeFade();
    set((s) => ({
      activePlayReqId: reqId,
      observedFreshPositionForReqId: null,
      autoAdvanceTriggeredForReqId: null,
      currentTrack: selected,
      queue: remaining,
      unshuffledQueue: skipReshuffle ? s.unshuffledQueue : originalRemaining,
      history:
        historyOverride !== undefined
          ? historyOverride
          : prev && !s.isTransitioning
            ? [prev, ...s.history.slice(0, 49)]
            : s.history,
      positionSecs: 0,
      durationSecs: selected.durationMs ? selected.durationMs / 1000 : 0,
      isPlaying: true,
      isTransitioning: true,
      scrobbledTrackId: null,
      trackStartUnix: Math.floor(Date.now() / 1000),
      lyrics: cachedLyrics,
      lyricsLoading: !cachedLyrics,
    }));

    // Sync external windows immediately when currentTrack changes
    get().syncExternalWindows(false);

    // Fetch palette, lyrics, and autoplay recommendations guarded by reqId
    triggerTrackMetadataAndSync(selected, remaining, reqId);

    // Trigger MusicKit JS v3 playback (serialized & reqId-guarded)
    try {
      if (prev && wasPlaying && settings.crossfadeSecs > 0 && !get().isMuted) {
        await fadeOutBeforeSwitch(targetVol, settings.crossfadeSecs, reqId);
        if (reqId !== get().activePlayReqId) return;
      }

      musicKit.setStreamingQuality(settings.streamingQuality);
      musicKit.setEqGains(settings.eqGains);
      const currentRepeat = get().repeat;
      musicKit.syncRepeatMode(currentRepeat);

      if (settings.crossfadeSecs > 0 && !get().isMuted) {
        safeSetMusicKitVolume(Math.max(0.04, targetVol * 0.12));
      } else {
        safeSetMusicKitVolume(targetVol);
      }

      if (reqId !== get().activePlayReqId) return;

      let usedPreloaded = false;
      if (currentRepeat !== "one") {
        if (usePreloadedDirection === "next") {
          usedPreloaded = await musicKit.skipToPreloadedNext(selected, reqId);
        } else if (usePreloadedDirection === "prev") {
          usedPreloaded = await musicKit.skipToPreloadedPrevious(selected, reqId);
        }
      }
      if (reqId !== get().activePlayReqId) return;

      if (!usedPreloaded) {
        const queueForBridge = currentRepeat === "one" ? [selected] : [selected, ...remaining];
        await musicKit.playQueue(queueForBridge, reqId);
      }
      if (reqId !== get().activePlayReqId) return;

      if (settings.audioOutputDeviceId) {
        void musicKit.applySavedOutputDevice(settings.audioOutputDeviceId);
      }
      if (settings.crossfadeSecs > 0 && !get().isMuted) {
        rampVolumeIn(targetVol, settings.crossfadeSecs, reqId);
      } else {
        safeSetMusicKitVolume(targetVol);
      }

      prefetchUpcoming(remaining);
    } catch (err) {
      if (reqId !== get().activePlayReqId) return;
      cancelVolumeFade();
      safeSetMusicKitVolume(targetVol);
      set({ isPlaying: false });
      useUiStore.getState().addToast({
        type: "error",
        title: "Playback failed",
        detail: String(err),
      });
    } finally {
      if (reqId === get().activePlayReqId) {
        set({ isTransitioning: false });
      }
    }

    if (reqId !== get().activePlayReqId) return;

    // Notify Last.fm Now Playing
    if (useSettingsStore.getState().settings.lastfmEnabled) {
      api
        .lastfmUpdateNowPlaying({
          track: selected.title,
          artist: selected.artist,
          album: selected.album || null,
          durationSecs: selected.durationMs ? Math.round(selected.durationMs / 1000) : null,
        })
        .catch(() => {});
    }

    get().syncExternalWindows();
  };

  return {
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
    autoplay: useSettingsStore.getState().settings.autoplayDefault,
    lyrics: null,
    lyricsLoading: false,
    scrobbledTrackId: null,
    trackStartUnix: 0,
    favorites: {},
    activePlayReqId: 0,
    observedFreshPositionForReqId: null,
    autoAdvanceTriggeredForReqId: null,

    playTracks: async (tracks, startIndex = 0, skipReshuffle = false, usePreloadedDirection) => {
      await executePlayTracks(tracks, startIndex, skipReshuffle, usePreloadedDirection);
    },

    playQueueIndex: async (index) => {
      const { queue } = get();
      if (index < 0 || index >= queue.length) return;
      await executePlayTracks(queue, index, true);
    },

    playShuffled: async (tracks) => {
      if (tracks.length === 0) return;
      const shuffled = shuffleList(tracks);
      if (tracks.length >= 2 && shuffled[0]?.id === tracks[0]?.id) {
        const swapIdx = 1 + Math.floor(Math.random() * (shuffled.length - 1));
        [shuffled[0], shuffled[swapIdx]] = [shuffled[swapIdx], shuffled[0]];
      }
      const first = shuffled[0];
      const unshuffled = tracks.filter((t) => t.id !== first.id);
      set({ shuffle: true, unshuffledQueue: unshuffled });
      await executePlayTracks(shuffled, 0, true);
    },

    playSingle: async (track) => {
      await executePlayTracks([track], 0);
    },

    togglePlayPause: async () => {
      const { isPlaying, currentTrack } = get();
      if (!currentTrack) return;
      try {
        if (isPlaying) {
          await musicKit.pause();
          set({ isPlaying: false });
        } else {
          await musicKit.play();
          set({ isPlaying: true });
        }
        get().syncExternalWindows();
      } catch (err) {
        useUiStore.getState().addToast({
          type: "error",
          title: "Playback control failed",
          detail: String(err),
        });
      }
    },

    pause: async () => {
      await musicKit.pause().catch(() => {});
      set({ isPlaying: false });
      get().syncExternalWindows();
    },

    stop: async () => {
      const reqId = ++activePlayReqId;
      cancelVolumeFade();
      set({
        activePlayReqId: reqId,
        observedFreshPositionForReqId: null,
        autoAdvanceTriggeredForReqId: null,
        isPlaying: false,
        isTransitioning: false,
        positionSecs: 0,
      });
      await musicKit.stop(reqId).catch(() => {});
      if (reqId === get().activePlayReqId) {
        get().syncExternalWindows();
      }
    },

    next: async () => {
      const { queue, repeat, currentTrack, history } = get();
      if (repeat === "one" && currentTrack) {
        const reqId = ++activePlayReqId;
        set({
          activePlayReqId: reqId,
          observedFreshPositionForReqId: null,
          autoAdvanceTriggeredForReqId: null,
          positionSecs: 0,
          isPlaying: true,
          isTransitioning: true,
        });
        musicKit.syncRepeatMode("one");
        try {
          await musicKit.restartCurrentTrack(reqId, currentTrack, true);
        } finally {
          if (reqId === get().activePlayReqId) {
            set({ isTransitioning: false });
          }
        }
        if (reqId !== get().activePlayReqId) return;
        get().syncExternalWindows(false);
        return;
      }

      if (queue.length > 0) {
        const [nextTrack, ...rest] = queue;
        const nextHistory = currentTrack ? [currentTrack, ...history.slice(0, 49)] : history;
        await executePlayTracks([nextTrack, ...rest], 0, true, "next", nextHistory);
        return;
      }

      if (repeat === "all" && history.length > 0) {
        const full = [...history].reverse();
        await executePlayTracks(full, 0, false);
        return;
      }

      const reqId = ++activePlayReqId;
      set({
        activePlayReqId: reqId,
        observedFreshPositionForReqId: null,
        autoAdvanceTriggeredForReqId: null,
        isPlaying: false,
        isTransitioning: false,
      });
      await musicKit.stop(reqId).catch(() => {});
      if (reqId === get().activePlayReqId) {
        get().syncExternalWindows();
      }
    },

    previous: async () => {
      const { positionSecs, history, currentTrack, queue, isPlaying } = get();
      // Restart current track if > 3s elapsed
      if (positionSecs > 3 && currentTrack) {
        const reqId = ++activePlayReqId;
        set({
          activePlayReqId: reqId,
          observedFreshPositionForReqId: null,
          autoAdvanceTriggeredForReqId: null,
          positionSecs: 0,
          isTransitioning: true,
        });
        try {
          await musicKit.restartCurrentTrack(reqId, currentTrack, isPlaying);
        } finally {
          if (reqId === get().activePlayReqId) {
            set({ isTransitioning: false });
          }
        }
        if (reqId === get().activePlayReqId) {
          get().syncExternalWindows(false);
        }
        return;
      }
      if (history.length > 0) {
        const [prevTrack, ...restHistory] = history;
        const nextQueue = currentTrack ? [currentTrack, ...queue] : queue;
        await executePlayTracks([prevTrack, ...nextQueue], 0, true, "prev", restHistory);
      } else if (currentTrack) {
        const reqId = ++activePlayReqId;
        set({
          activePlayReqId: reqId,
          observedFreshPositionForReqId: null,
          autoAdvanceTriggeredForReqId: null,
          positionSecs: 0,
          isTransitioning: true,
        });
        try {
          await musicKit.restartCurrentTrack(reqId, currentTrack, isPlaying);
        } finally {
          if (reqId === get().activePlayReqId) {
            set({ isTransitioning: false });
          }
        }
        if (reqId === get().activePlayReqId) {
          get().syncExternalWindows(false);
        }
      }
    },

    seek: async (secs) => {
      set({ positionSecs: Math.max(0, secs) });
      await musicKit.seek(secs).catch(() => {});
      get().syncExternalWindows();
    },

    setVolume: (vol) => {
      cancelVolumeFade();
      const clamped = Math.max(0, Math.min(1, vol));
      const { soundCheck } = useSettingsStore.getState().settings;
      safeSetMusicKitVolume(getEffectiveVolume(clamped, clamped === 0, soundCheck));
      set({ volume: clamped, isMuted: clamped === 0 });
    },

    toggleMute: () => {
      cancelVolumeFade();
      const nextMuted = !get().isMuted;
      const { soundCheck } = useSettingsStore.getState().settings;
      safeSetMusicKitVolume(getEffectiveVolume(get().volume, nextMuted, soundCheck));
      set({ isMuted: nextMuted });
    },

    toggleShuffle: () => {
      musicKit.invalidatePreloadedQueue();
      const next = !get().shuffle;
      set((s) => {
        if (next) {
          const original = [...s.queue];
          const shuffled = shuffleList(original);
          if (shuffled.length >= 2 && shuffled[0]?.id === original[0]?.id) {
            [shuffled[0], shuffled[1]] = [shuffled[1], shuffled[0]];
          }
          return { shuffle: true, unshuffledQueue: original, queue: shuffled };
        }
        const restored =
          s.unshuffledQueue.length > 0
            ? s.unshuffledQueue.filter((u) => s.queue.some((q) => q.id === u.id))
            : s.queue;
        return { shuffle: false, queue: restored, unshuffledQueue: [] };
      });
      get().syncExternalWindows(false);
    },

    cycleRepeat: () => {
      const order: RepeatMode[] = ["off", "all", "one"];
      const idx = order.indexOf(get().repeat);
      const nextRepeat = order[(idx + 1) % order.length];
      set({ repeat: nextRepeat });
      musicKit.syncRepeatMode(nextRepeat);
      musicKit.invalidatePreloadedQueue();
    },

    toggleAutoplay: () => set((s) => ({ autoplay: !s.autoplay })),
    setAutoplay: (enabled) => set({ autoplay: enabled }),

    playNextInQueue: (track) => {
      musicKit.invalidatePreloadedQueue();
      set((s) => ({ queue: [track, ...s.queue] }));
      useUiStore.getState().addToast({ type: "info", title: `Playing next: ${track.title}` });
      get().syncExternalWindows();
    },

    playLastInQueue: (track) => {
      musicKit.invalidatePreloadedQueue();
      set((s) => ({ queue: [...s.queue, track] }));
      useUiStore.getState().addToast({ type: "info", title: `Added to queue: ${track.title}` });
      get().syncExternalWindows();
    },

    reorderQueue: (fromIdx, toIdx) => {
      musicKit.invalidatePreloadedQueue();
      set((s) => {
        const next = [...s.queue];
        const [moved] = next.splice(fromIdx, 1);
        if (moved) next.splice(toIdx, 0, moved);
        return { queue: next };
      });
      get().syncExternalWindows();
    },

    removeFromQueue: (idx) => {
      musicKit.invalidatePreloadedQueue();
      set((s) => ({ queue: s.queue.filter((_, i) => i !== idx) }));
      get().syncExternalWindows();
    },

    clearQueue: () => {
      musicKit.invalidatePreloadedQueue();
      set({ queue: [] });
      get().syncExternalWindows();
    },

    reconcileNativeAdvance: (itemId, item) => {
      const state = get();
      if (state.isTransitioning || state.repeat === "one" || !itemId) return;

      if (state.currentTrack && doesTrackMatchItem(state.currentTrack, itemId, item)) {
        musicKit.syncLoadedQueueIndexByItemId(itemId);
        return;
      }

      if (state.queue.length > 0 && doesTrackMatchItem(state.queue[0], itemId, item)) {
        const [nextTrack, ...rest] = state.queue;
        const prev = state.currentTrack;
        const reqId = ++activePlayReqId;
        const cachedLyrics = lyricsCache.get(nextTrack.id) || null;

        musicKit.syncLoadedQueueIndexByItemId(itemId);
        set((s) => ({
          activePlayReqId: reqId,
          observedFreshPositionForReqId: null,
          autoAdvanceTriggeredForReqId: null,
          currentTrack: nextTrack,
          queue: rest,
          history: prev ? [prev, ...s.history.slice(0, 49)] : s.history,
          positionSecs: 0,
          durationSecs: nextTrack.durationMs ? nextTrack.durationMs / 1000 : 0,
          isPlaying: true,
          scrobbledTrackId: null,
          trackStartUnix: Math.floor(Date.now() / 1000),
          lyrics: cachedLyrics,
          lyricsLoading: !cachedLyrics,
        }));

        get().syncExternalWindows(false);
        triggerTrackMetadataAndSync(nextTrack, rest, reqId);
        prefetchUpcoming(rest);

        if (useSettingsStore.getState().settings.lastfmEnabled) {
          api
            .lastfmUpdateNowPlaying({
              track: nextTrack.title,
              artist: nextTrack.artist,
              album: nextTrack.album || null,
              durationSecs: nextTrack.durationMs ? Math.round(nextTrack.durationMs / 1000) : null,
            })
            .catch(() => {});
        }

        get().syncExternalWindows();
        return;
      }

      // Mismatched item outside transition: resync MusicKit to currentTrack if playing
      if (state.currentTrack && state.isPlaying) {
        const resyncKey = `${state.activePlayReqId}:${itemId}`;
        if (lastMismatchResyncKey === resyncKey) return;
        lastMismatchResyncKey = resyncKey;
        void musicKit
          .playQueue([state.currentTrack, ...state.queue], state.activePlayReqId)
          .catch(() => {});
      }
    },

    tickProgress: (posSecs, durSecs, playing) => {
      const state = get();
      const track = state.currentTrack;
      if (!track || state.isTransitioning) return;

      const reqId = state.activePlayReqId;
      const effectiveDur = durSecs > 0 ? durSecs : state.durationSecs;
      const mk = musicKit.getInstance();
      const nowPlaying = mk?.nowPlayingItem;
      const matchesNowPlaying = nowPlaying
        ? musicKit.doesTrackMatchNowPlaying(track, nowPlaying)
        : false;
      const isMismatchedItem = Boolean(nowPlaying && !matchesNowPlaying);

      let freshReqId = state.observedFreshPositionForReqId;
      if (freshReqId !== reqId) {
        if (isMismatchedItem) {
          return;
        }
        const freshThreshold =
          effectiveDur > 0 ? Math.max(2, effectiveDur - 2) : Number.POSITIVE_INFINITY;
        const isFreshPos =
          posSecs < freshThreshold ||
          (matchesNowPlaying && (effectiveDur <= 0 || posSecs < effectiveDur - 1.5));

        if (!isFreshPos) {
          return;
        }
        freshReqId = reqId;
      }

      // Never flip isPlaying to false during initial post-switch buffering before playback starts
      const wasFreshAlready = state.observedFreshPositionForReqId === reqId;
      const nextIsPlaying = wasFreshAlready
        ? playing || (state.isPlaying && posSecs === 0)
        : playing || state.isPlaying;

      set({
        observedFreshPositionForReqId: freshReqId,
        positionSecs: posSecs,
        durationSecs: effectiveDur,
        isPlaying: nextIsPlaying,
      });

      if (track && nextIsPlaying && useSettingsStore.getState().settings.lastfmEnabled) {
        const target = Math.min(effectiveDur * 0.5, 240);
        if (effectiveDur > 30 && posSecs >= target && state.scrobbledTrackId !== track.id) {
          set({ scrobbledTrackId: track.id });
          api
            .lastfmScrobble({
              track: track.title,
              artist: track.artist,
              album: track.album || null,
              timestampUnix: state.trackStartUnix || Math.floor(Date.now() / 1000),
            })
            .catch(() => {});
        }
      }
    },

    toggleFavorite: async (track) => {
      const id = track.catalogId || track.id;
      const isFav = !!get().favorites[track.id];
      const nextVal = isFav ? null : 1;
      set((s) => ({
        favorites: { ...s.favorites, [track.id]: !isFav },
      }));
      try {
        await api.setRating("songs", id, nextVal);
        useUiStore.getState().addToast({
          type: "success",
          title: isFav ? "Removed Favorite" : "Favorited Track",
          detail: track.title,
        });
      } catch (err) {
        set((s) => ({
          favorites: { ...s.favorites, [track.id]: isFav },
        }));
        useUiStore.getState().addToast({
          type: "error",
          title: "Could not update rating",
          detail: String(err),
        });
      }
    },

    syncExternalWindows: (includeDiscord = true) => {
      const { currentTrack, isPlaying, positionSecs, durationSecs, queue, lyrics } = get();
      if (currentTrack) {
        api
          .updateSmtc({
            title: currentTrack.title,
            artist: currentTrack.artist,
            album: currentTrack.album,
            coverUrl: currentTrack.artworkUrl || null,
            durationSecs: durationSecs > 0 ? durationSecs : null,
            positionSecs,
            isPlaying,
          })
          .catch(() => {});

        if (includeDiscord) {
          api
            .updateDiscordPresence({
              title: currentTrack.title,
              artist: currentTrack.artist,
              album: currentTrack.album,
              artworkUrl: currentTrack.artworkUrl || null,
              durationSecs: durationSecs > 0 ? Math.round(durationSecs) : null,
              positionSecs: Math.round(positionSecs),
              isPlaying,
            })
            .catch(() => {});
        }
      } else if (includeDiscord) {
        api.updateDiscordPresence(null).catch(() => {});
      }

      api
        .broadcastPlaybackState({
          currentTrack,
          isPlaying,
          positionSecs,
          durationSecs,
          queue: queue.slice(0, 12),
          lyrics: lyrics
            ? {
                ...lyrics,
                lines: lyrics.lines.slice(0, 200),
              }
            : null,
        })
        .catch(() => {});
    },
  };
});

// Sync persisted settings (autoplayDefault, soundCheck, streamingQuality, eqGains, outputDevice)
useSettingsStore.subscribe((state, prevState) => {
  const s = state.settings;
  const p = prevState.settings;

  if ((state.loaded && !prevState.loaded) || s.autoplayDefault !== p.autoplayDefault) {
    usePlaybackStore.setState({ autoplay: s.autoplayDefault });
  }

  if ((state.loaded && !prevState.loaded) || s.streamingQuality !== p.streamingQuality) {
    musicKit.setStreamingQuality(s.streamingQuality);
  }

  if ((state.loaded && !prevState.loaded) || s.eqGains !== p.eqGains) {
    musicKit.setEqGains(s.eqGains);
  }

  if ((state.loaded && !prevState.loaded) || s.soundCheck !== p.soundCheck) {
    cancelVolumeFade();
    const pb = usePlaybackStore.getState();
    safeSetMusicKitVolume(getEffectiveVolume(pb.volume, pb.isMuted, s.soundCheck));
  }

  if (s.audioOutputDeviceId !== p.audioOutputDeviceId && s.audioOutputDeviceId) {
    void musicKit.applySavedOutputDevice(s.audioOutputDeviceId);
  }
});
