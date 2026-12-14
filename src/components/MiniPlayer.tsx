import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Play,
  Pause,
  SkipBack,
  SkipForward,
  Queue,
  Microphone,
  X,
  ArrowsOut,
  MusicNote,
} from "@phosphor-icons/react";
import { computeLyricLineFontSizes } from "../lib/lyricsSizing";
import { api } from "../lib/tauri";
import type { ParsedLyrics, QueueTrack } from "../types/apple";

interface SyncedState {
  currentTrack: QueueTrack | null;
  isPlaying: boolean;
  positionSecs: number;
  durationSecs: number;
  queue: QueueTrack[];
  lyrics?: ParsedLyrics | null;
}

function formatClock(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "0:00";
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

function getQualityBadge(traits?: string[]): string | null {
  if (!traits || traits.length === 0) return null;
  if (traits.includes("atmos") || traits.includes("spatial")) return "Atmos";
  if (traits.includes("hi-res-lossless")) return "Hi-Res";
  if (traits.includes("lossless")) return "Lossless";
  return null;
}

export function MiniPlayer() {
  const [state, setState] = useState<SyncedState>({
    currentTrack: null,
    isPlaying: false,
    positionSecs: 0,
    durationSecs: 0,
    queue: [],
    lyrics: null,
  });
  const [drawerTab, setDrawerTab] = useState<"none" | "queue" | "lyrics">("none");
  const [lyricsContainerWidth, setLyricsContainerWidth] = useState<number>(0);
  const lyricsContainerRef = useRef<HTMLDivElement | null>(null);
  const lyricRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastScrolledRef = useRef<number>(-1);
  const prevTrackIdRef = useRef<string | undefined>(state.currentTrack?.id);
  const scrubRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const unlisten = listen<SyncedState>("playback://state-sync", (event) => {
      setState(event.payload);
    });
    api.sendPlaybackCommand("sync").catch(() => {});
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  // Local smooth timer between 2-second state sync ticks
  useEffect(() => {
    if (!state.isPlaying) return;
    const timer = window.setInterval(() => {
      setState((prev) => ({
        ...prev,
        positionSecs: Math.min(prev.durationSecs || 9999, prev.positionSecs + 0.2),
      }));
    }, 200);
    return () => window.clearInterval(timer);
  }, [state.isPlaying]);

  const toggleTab = (target: "queue" | "lyrics") => {
    const nextTab = drawerTab === target ? "none" : target;
    lastScrolledRef.current = -1;
    setDrawerTab(nextTab);
    api.setMiniPlayerExpanded(nextTab !== "none").catch(() => {});
  };

  const progressPct =
    state.durationSecs > 0
      ? Math.min(100, Math.max(0, (state.positionSecs / state.durationSecs) * 100))
      : 0;
  const remainingSecs = Math.max(0, state.durationSecs - state.positionSecs);
  const badge = getQualityBadge(state.currentTrack?.audioTraits);

  const trackChanged = prevTrackIdRef.current !== state.currentTrack?.id;
  const posMs = trackChanged ? 0 : state.positionSecs * 1000;
  const activeLyricIdx = useMemo(() => {
    if (trackChanged || !state.lyrics?.isSynced || state.lyrics.lines.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < state.lyrics.lines.length; i++) {
      if (posMs >= state.lyrics.lines[i].startMs) {
        idx = i;
      } else {
        break;
      }
    }
    return idx;
  }, [trackChanged, state.lyrics, posMs]);

  useLayoutEffect(() => {
    const changed = prevTrackIdRef.current !== state.currentTrack?.id;
    prevTrackIdRef.current = state.currentTrack?.id;
    if (changed || state.positionSecs < 1) {
      lastScrolledRef.current = -1;
      if (changed) {
        lyricRefs.current = [];
      }
      if (lyricsContainerRef.current) {
        lyricsContainerRef.current.scrollTop = 0;
        lyricsContainerRef.current.scrollTo?.({ top: 0, behavior: "auto" });
      }
    }
  }, [state.currentTrack?.id, state.lyrics, drawerTab]);

  useLayoutEffect(() => {
    if (drawerTab !== "lyrics") return;
    const el = lyricsContainerRef.current;
    if (!el) return;

    const measure = () => {
      const width = el.clientWidth;
      setLyricsContainerWidth((prev) => (prev === width ? prev : width));
    };

    measure();

    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(() => {
        measure();
      });
      observer.observe(el);
    }

    window.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [drawerTab, state.lyrics, state.currentTrack?.id]);

  const lineFontSizes = useMemo(() => {
    if (!state.lyrics?.lines?.length) return [];
    return computeLyricLineFontSizes(state.lyrics.lines, {
      containerWidthPx: lyricsContainerWidth,
      cinema: false,
      compactMini: true,
    });
  }, [state.lyrics?.lines, lyricsContainerWidth]);

  useEffect(() => {
    if (drawerTab !== "lyrics" || activeLyricIdx < 0 || activeLyricIdx === lastScrolledRef.current) {
      return;
    }
    lastScrolledRef.current = activeLyricIdx;
    const el = lyricRefs.current[activeLyricIdx];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [activeLyricIdx, drawerTab]);

  const handleScrub = (e: React.MouseEvent<HTMLDivElement>) => {
    const el = scrubRef.current;
    if (!el || !state.durationSecs) return;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const target = ratio * state.durationSecs;
    setState((prev) => ({ ...prev, positionSecs: target }));
    api.sendPlaybackCommand({ action: "seek", positionSecs: target }).catch(() => {});
  };

  return (
    <div className="relative flex h-screen w-screen flex-col overflow-hidden bg-zinc-950 text-white select-none">
      {/* Dynamic Blurred Album-Art Backdrop */}
      {state.currentTrack?.artworkUrl && (
        <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden">
          <img
            src={state.currentTrack.artworkUrl}
            alt=""
            className="h-full w-full scale-125 object-cover blur-3xl opacity-45 saturate-150 transition-opacity duration-700"
          />
          <div className="absolute inset-0 bg-gradient-to-b from-black/55 via-black/75 to-black/92" />
        </div>
      )}

      {/* Minimal Top Drag Handle & Window Actions */}
      <div
        data-tauri-drag-region
        className="relative z-10 flex h-7 shrink-0 items-center justify-between px-3 pt-1"
      >
        <div className="w-12" data-tauri-drag-region />
        <div
          data-tauri-drag-region
          className="h-1 w-9 rounded-full bg-white/20"
        />
        <div className="flex items-center gap-0.5">
          <button
            type="button"
            aria-label="Open main window"
            title="Expand to Sonora"
            onClick={() => api.showMainWindow().catch(() => {})}
            className="rounded-md p-1 text-white/60 hover:bg-white/10 hover:text-white transition-colors"
          >
            <ArrowsOut weight="light" className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            aria-label="Close mini-player"
            title="Close"
            onClick={() => getCurrentWindow().close().catch(() => {})}
            className="rounded-md p-1 text-white/60 hover:bg-rose-500/90 hover:text-white transition-colors"
          >
            <X weight="light" className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Main Compact Player */}
      <div className="relative z-10 flex flex-col gap-2.5 px-4 pb-3 pt-0.5">
        <div className="flex items-center gap-3">
          <div className="h-14 w-14 shrink-0 overflow-hidden rounded-xl bg-white/5 ring-1 ring-white/15 shadow-lg">
            {state.currentTrack?.artworkUrl ? (
              <img
                src={state.currentTrack.artworkUrl}
                alt={state.currentTrack.title}
                className="h-full w-full object-cover"
              />
            ) : (
              <div className="flex h-full w-full items-center justify-center text-white/30">
                <MusicNote weight="light" className="h-6 w-6" />
              </div>
            )}
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5">
              <p className="truncate text-[13px] font-semibold tracking-tight text-white">
                {state.currentTrack?.title || "Nothing Playing"}
              </p>
              {badge && (
                <span className="shrink-0 rounded bg-white/10 px-1.5 py-0.5 font-mono text-[9px] uppercase tracking-wider text-white/75">
                  {badge}
                </span>
              )}
            </div>
            <p className="truncate text-[11px] text-white/65">
              {state.currentTrack?.artist || "Play a track in Sonora"}
            </p>
          </div>
        </div>

        {/* Interactive Scrub Bar + Timestamps */}
        <div className="space-y-1">
          <div
            ref={scrubRef}
            onClick={handleScrub}
            className="group flex h-2.5 w-full cursor-pointer items-center"
          >
            <div className="h-1 w-full overflow-hidden rounded-full bg-white/15 group-hover:h-1.5 transition-all">
              <div
                className="h-full rounded-full bg-white transition-[width] duration-150"
                style={{ width: `${progressPct}%` }}
              />
            </div>
          </div>
          <div className="flex items-center justify-between font-mono text-[10px] text-white/50">
            <span>{formatClock(state.positionSecs)}</span>
            <span>-{formatClock(remainingSecs)}</span>
          </div>
        </div>

        {/* Balanced Transport & Drawer Controls */}
        <div className="flex items-center justify-between">
          <button
            type="button"
            aria-label="Toggle lyrics"
            title="Lyrics"
            onClick={() => toggleTab("lyrics")}
            className={`rounded-lg p-1.5 transition-colors ${
              drawerTab === "lyrics"
                ? "bg-white/20 text-white"
                : "text-white/55 hover:bg-white/10 hover:text-white"
            }`}
          >
            <Microphone weight={drawerTab === "lyrics" ? "fill" : "light"} className="h-4 w-4" />
          </button>

          <div className="flex items-center gap-3">
            <button
              type="button"
              aria-label="Previous"
              onClick={() => api.sendPlaybackCommand("previous")}
              className="rounded-full p-1.5 text-white/80 hover:bg-white/10 hover:text-white transition-transform active:scale-90"
            >
              <SkipBack weight="fill" className="h-4 w-4" />
            </button>
            <button
              type="button"
              aria-label={state.isPlaying ? "Pause" : "Play"}
              onClick={() => api.sendPlaybackCommand("toggle")}
              className="flex h-9 w-9 items-center justify-center rounded-full border border-white/20 bg-white/15 backdrop-blur-md text-white shadow-md transition-transform hover:scale-105 hover:bg-white/25 active:scale-95"
            >
              {state.isPlaying ? (
                <Pause weight="fill" className="h-4 w-4" />
              ) : (
                <Play weight="fill" className="h-4 w-4 translate-x-[1px]" />
              )}
            </button>
            <button
              type="button"
              aria-label="Next"
              onClick={() => api.sendPlaybackCommand("next")}
              className="rounded-full p-1.5 text-white/80 hover:bg-white/10 hover:text-white transition-transform active:scale-90"
            >
              <SkipForward weight="fill" className="h-4 w-4" />
            </button>
          </div>

          <button
            type="button"
            aria-label="Toggle queue"
            title="Up Next"
            onClick={() => toggleTab("queue")}
            className={`rounded-lg p-1.5 transition-colors ${
              drawerTab === "queue"
                ? "bg-white/20 text-white"
                : "text-white/55 hover:bg-white/10 hover:text-white"
            }`}
          >
            <Queue weight={drawerTab === "queue" ? "fill" : "light"} className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* Expandable Queue Drawer */}
      {drawerTab === "queue" && (
        <div className="relative z-10 flex-1 overflow-y-auto border-t border-white/10 px-3 py-2.5 space-y-1.5">
          <p className="px-1 text-[10px] font-semibold uppercase tracking-[0.18em] text-white/45">
            Up Next
          </p>
          {state.queue.length === 0 ? (
            <p className="py-10 text-center text-xs text-white/45">Queue is empty</p>
          ) : (
            state.queue.map((t, i) => (
              <div
                key={`${t.id}-${i}`}
                className="flex items-center gap-2.5 rounded-xl p-1.5 hover:bg-white/[0.06] transition-colors"
              >
                <div className="h-8 w-8 shrink-0 overflow-hidden rounded-lg bg-white/10">
                  {t.artworkUrl && (
                    <img
                      src={t.artworkUrl}
                      alt={t.title}
                      className="h-full w-full object-cover"
                    />
                  )}
                </div>
                <div className="min-w-0 flex-1">
                  <p className="truncate text-xs font-medium text-white">{t.title}</p>
                  <p className="truncate text-[10px] text-white/55">{t.artist}</p>
                </div>
              </div>
            ))
          )}
        </div>
      )}

      {/* Expandable Auto-Scrolling Synced Lyrics Drawer */}
      {drawerTab === "lyrics" && (
        <div
          ref={lyricsContainerRef}
          className="relative z-10 flex-1 overflow-y-auto border-t border-white/10 px-5 py-6 space-y-3.5 [mask-image:linear-gradient(to_bottom,transparent,black_12%,black_88%,transparent)]"
        >
          {!state.lyrics || state.lyrics.lines.length === 0 ? (
            <p className="py-12 text-center text-xs text-white/45">
              No lyrics available for this track.
            </p>
          ) : (
            state.lyrics.lines.map((line, i) => {
              const isActive = i === activeLyricIdx;
              const dist = activeLyricIdx >= 0 ? Math.abs(i - activeLyricIdx) : 0;
              const blurClass =
                state.lyrics?.isSynced && activeLyricIdx >= 0 && !isActive
                  ? dist <= 1
                    ? "blur-[0.5px]"
                    : "blur-[1.1px]"
                  : "";

              return (
                <button
                  key={`${line.startMs}-${i}`}
                  ref={(el) => {
                    lyricRefs.current[i] = el;
                  }}
                  type="button"
                  onClick={() => {
                    if (state.lyrics?.isSynced) {
                      const target = line.startMs / 1000;
                      setState((prev) => ({ ...prev, positionSecs: target }));
                      api
                        .sendPlaybackCommand({ action: "seek", positionSecs: target })
                        .catch(() => {});
                    }
                  }}
                  style={{ fontSize: `${lineFontSizes[i]}px` }}
                  className={`block w-[94%] origin-left whitespace-normal break-words text-left font-semibold leading-snug transition-[color,opacity,filter,transform] duration-200 hover:blur-0 ${blurClass} ${
                    isActive
                      ? "scale-[1.06] text-white"
                      : "scale-100 text-white/45 hover:text-white/85"
                  }`}
                >
                  {line.text}
                </button>
              );
            })
          )}
        </div>
      )}
    </div>
  );
}
