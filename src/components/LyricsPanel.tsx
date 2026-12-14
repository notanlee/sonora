import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { computeLyricLineFontSizes } from "../lib/lyricsSizing";
import { musicKit } from "../lib/musickit";
import { usePlaybackStore } from "../stores/playbackStore";

const OFFSET_STORAGE_KEY = "sonora.lyricsOffsetMs";
const MODE_STORAGE_KEY = "sonora.lyricsMode";

export type LyricsMode = "smooth" | "normal";

function loadInitialOffset(): number {
  try {
    const raw = localStorage.getItem(OFFSET_STORAGE_KEY);
    const parsed = raw ? Number(raw) : 0;
    return Number.isFinite(parsed) ? parsed : 0;
  } catch {
    return 0;
  }
}

function loadInitialMode(): LyricsMode {
  try {
    return localStorage.getItem(MODE_STORAGE_KEY) === "normal" ? "normal" : "smooth";
  } catch {
    return "smooth";
  }
}

function InstrumentalDots({ progress }: { progress: number }) {
  const clamped = Math.max(0, Math.min(1, progress));
  return (
    <div className="flex items-center gap-2 py-1 pl-1" aria-label="Instrumental interlude">
      {[0, 1, 2].map((idx) => {
        const start = idx / 3;
        const end = (idx + 1) / 3;
        const local = Math.max(0, Math.min(1, (clamped - start) / (end - start)));
        const opacity = 0.25 + local * 0.75;
        const scale = 0.85 + local * 0.25;
        return (
          <span
            key={idx}
            style={{ opacity, transform: `scale(${scale})` }}
            className="inline-block h-2.5 w-2.5 rounded-full bg-current transition-transform duration-150"
          />
        );
      })}
    </div>
  );
}

export function LyricsPanel({
  cinema = false,
  fullscreen: _fullscreen = false,
}: {
  cinema?: boolean;
  fullscreen?: boolean;
}) {
  const { lyrics, lyricsLoading, positionSecs, isPlaying, isTransitioning, seek, currentTrack } =
    usePlaybackStore();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const lineRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastScrolledIdx = useRef<number>(-1);
  const prevTrackIdRef = useRef<string | undefined>(currentTrack?.id);
  const [userScrolling, setUserScrolling] = useState(false);
  const [livePosMs, setLivePosMs] = useState<number>(() => positionSecs * 1000);
  const [offsetMs, setOffsetMs] = useState<number>(loadInitialOffset);
  const [mode, setMode] = useState<LyricsMode>(loadInitialMode);
  const [containerWidth, setContainerWidth] = useState<number>(0);

  const trackChanged = prevTrackIdRef.current !== currentTrack?.id;

  useLayoutEffect(() => {
    prevTrackIdRef.current = currentTrack?.id;
    lastScrolledIdx.current = -1;
    lineRefs.current = [];
    setUserScrolling(false);
    setLivePosMs(0);
    if (containerRef.current) {
      containerRef.current.scrollTop = 0;
      containerRef.current.scrollTo?.({ top: 0, behavior: "auto" });
    }
  }, [currentTrack?.id]);

  useLayoutEffect(() => {
    if (containerRef.current && positionSecs < 0.5 && livePosMs < 500) {
      lastScrolledIdx.current = -1;
      containerRef.current.scrollTop = 0;
      containerRef.current.scrollTo?.({ top: 0, behavior: "auto" });
    }
  }, [lyrics]);

  useLayoutEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    const measure = () => {
      const width = el.clientWidth;
      setContainerWidth((prev) => (prev === width ? prev : width));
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
  }, [lyrics, lyricsLoading, cinema, currentTrack?.id]);

  const lineFontSizes = useMemo(() => {
    if (!lyrics?.lines?.length) return [];
    return computeLyricLineFontSizes(lyrics.lines, {
      containerWidthPx: containerWidth,
      cinema,
      compactMini: false,
    });
  }, [lyrics?.lines, cinema, containerWidth]);

  useEffect(() => {
    if (isTransitioning) return;
    const storeMs = positionSecs * 1000;
    setLivePosMs((prev) => {
      if (!isPlaying || Math.abs(storeMs - prev) > 900) {
        return storeMs;
      }
      return prev;
    });
  }, [positionSecs, isPlaying, isTransitioning, currentTrack?.id]);

  useEffect(() => {
    if (!isPlaying || !lyrics?.isSynced || isTransitioning) return;
    let rafId = 0;
    const tick = () => {
      if (usePlaybackStore.getState().isTransitioning) return;
      const precise = musicKit.getPrecisePlaybackTime();
      if (Number.isFinite(precise) && precise >= 0) {
        setLivePosMs(precise * 1000);
      }
      rafId = window.requestAnimationFrame(tick);
    };
    rafId = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(rafId);
  }, [isPlaying, lyrics?.isSynced, isTransitioning, currentTrack?.id]);

  const updateOffset = (delta: number) => {
    setOffsetMs((prev) => {
      const next = delta === 0 ? 0 : Math.max(-5000, Math.min(5000, prev + delta));
      try {
        localStorage.setItem(OFFSET_STORAGE_KEY, String(next));
      } catch {
        // ignore storage errors
      }
      return next;
    });
  };

  const toggleMode = (nextMode: LyricsMode) => {
    setMode(nextMode);
    try {
      localStorage.setItem(MODE_STORAGE_KEY, nextMode);
    } catch {
      // ignore storage errors
    }
  };

  const effectiveLivePosMs = trackChanged ? 0 : livePosMs;
  const posMs = trackChanged ? 0 : Math.max(0, effectiveLivePosMs + offsetMs);

  const activeIndex = useMemo(() => {
    if (trackChanged || !lyrics || !lyrics.isSynced || lyrics.lines.length === 0) return -1;
    let idx = -1;
    for (let i = 0; i < lyrics.lines.length; i++) {
      if (posMs >= lyrics.lines[i].startMs) {
        idx = i;
      } else {
        break;
      }
    }
    return idx;
  }, [trackChanged, lyrics, posMs]);

  useEffect(() => {
    if (
      isTransitioning ||
      userScrolling ||
      activeIndex < 0 ||
      activeIndex === lastScrolledIdx.current
    ) {
      return;
    }
    lastScrolledIdx.current = activeIndex;
    const el = lineRefs.current[activeIndex];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }, [activeIndex, userScrolling, isTransitioning]);

  if (!currentTrack) {
    return (
      <div className="flex h-full items-center justify-center p-8 text-sm text-zinc-500">
        Start playing a track to view synchronized lyrics.
      </div>
    );
  }

  if (lyricsLoading) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-sm text-zinc-400">
        <div className="h-6 w-6 animate-spin rounded-full border-2 border-accent border-t-transparent" />
        <span>Loading lyrics…</span>
      </div>
    );
  }

  if (!lyrics || (lyrics.lines.length === 0 && !lyrics.plainText)) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 p-8 text-center">
        <p className="text-sm font-semibold text-zinc-700 dark:text-zinc-300">
          No lyrics available
        </p>
        <p className="text-xs text-zinc-500">
          Neither Apple Music TTML nor LRCLIB returned lyrics for this track.
        </p>
      </div>
    );
  }

  const firstLine = lyrics.lines[0];
  const showIntroDots =
    lyrics.isSynced && firstLine && firstLine.startMs > 3500 && posMs < firstLine.startMs;

  return (
    <div className="flex h-full flex-col">
      <div className="flex flex-wrap items-center justify-between gap-2 px-5 py-2.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
        <span className="truncate">
          {lyrics.source === "apple_syllable"
            ? "Apple Music • Syllable Synced"
            : lyrics.source === "apple_line"
              ? "Apple Music • Synced"
              : lyrics.source === "lrclib_synced"
                ? "LRCLIB • Synced"
                : "LRCLIB • Plain Lyrics"}
        </span>

        <div className="flex items-center gap-1.5 shrink-0">
          {lyrics.isSynced && (
            <>
              <div
                className="flex items-center rounded-full border border-black/10 dark:border-white/10 p-0.5 text-[9px] font-semibold"
                role="group"
                aria-label="Lyrics animation mode"
              >
                <button
                  type="button"
                  onClick={() => toggleMode("smooth")}
                  className={`rounded-full px-2 py-0.5 transition-colors ${
                    mode === "smooth"
                      ? "bg-accent text-white"
                      : "text-zinc-500 hover:text-zinc-900 dark:hover:text-white"
                  }`}
                >
                  Smooth
                </button>
                <button
                  type="button"
                  onClick={() => toggleMode("normal")}
                  className={`rounded-full px-2 py-0.5 transition-colors ${
                    mode === "normal"
                      ? "bg-accent text-white"
                      : "text-zinc-500 hover:text-zinc-900 dark:hover:text-white"
                  }`}
                >
                  Normal
                </button>
              </div>

              <div className="flex items-center gap-1 rounded-full border border-black/10 dark:border-white/10 px-2 py-0.5 font-mono text-[10px] normal-case tracking-normal">
                <button
                  type="button"
                  aria-label="Delay lyrics by 100ms"
                  onClick={() => updateOffset(-100)}
                  className="px-1 hover:text-zinc-900 dark:hover:text-white"
                >
                  −
                </button>
                <button
                  type="button"
                  title="Reset lyrics sync offset"
                  onClick={() => updateOffset(0)}
                  className="min-w-[44px] text-center"
                >
                  {offsetMs >= 0 ? `+${offsetMs}ms` : `${offsetMs}ms`}
                </button>
                <button
                  type="button"
                  aria-label="Advance lyrics by 100ms"
                  onClick={() => updateOffset(100)}
                  className="px-1 hover:text-zinc-900 dark:hover:text-white"
                >
                  +
                </button>
              </div>
            </>
          )}
          {userScrolling && lyrics.isSynced && (
            <button
              type="button"
              onClick={() => {
                lastScrolledIdx.current = -1;
                setUserScrolling(false);
              }}
              className="rounded-full bg-accent/15 px-2.5 py-0.5 text-accent"
            >
              Resume Sync
            </button>
          )}
        </div>
      </div>

      <div
        ref={containerRef}
        onWheel={() => setUserScrolling(true)}
        onTouchMove={() => setUserScrolling(true)}
        className={`flex-1 overflow-y-auto overflow-x-hidden text-left ${
          cinema
            ? "px-[clamp(1.25rem,3vw,2.5rem)] py-[clamp(1.5rem,4vh,3.5rem)] space-y-[clamp(1rem,2.2vh,1.75rem)] [mask-image:linear-gradient(to_bottom,transparent,black_10%,black_90%,transparent)]"
            : "px-6 py-8 space-y-5"
        }`}
      >
        {showIntroDots && (
          <div className={cinema ? "text-white" : "text-zinc-800 dark:text-white"}>
            <InstrumentalDots progress={posMs / firstLine.startMs} />
          </div>
        )}

        {lyrics.lines.map((line, i) => {
          const isActive = i === activeIndex;
          const isPast = activeIndex >= 0 && i < activeIndex;
          const distance = activeIndex >= 0 ? Math.abs(i - activeIndex) : 0;

          const blurClass =
            mode === "smooth" && lyrics.isSynced && activeIndex >= 0 && !isActive
              ? distance === 1
                ? "blur-[0.6px]"
                : distance === 2
                  ? "blur-[1.3px]"
                  : "blur-[2px]"
              : "";

          const nextLine = lyrics.lines[i + 1];
          const gapDuration = nextLine ? nextLine.startMs - line.endMs : 0;
          const showGapDots =
            lyrics.isSynced &&
            nextLine &&
            gapDuration > 4000 &&
            posMs > line.endMs &&
            posMs < nextLine.startMs;

          return (
            <div key={`${line.startMs}-${i}`} className="space-y-4">
              <button
                ref={(el) => {
                  lineRefs.current[i] = el;
                }}
                type="button"
                onClick={() => {
                  if (lyrics.isSynced) {
                    lastScrolledIdx.current = -1;
                    setUserScrolling(false);
                    const targetSecs = Math.max(0, (line.startMs - offsetMs) / 1000);
                    setLivePosMs(targetSecs * 1000);
                    seek(targetSecs);
                  }
                }}
                style={{ fontSize: `${lineFontSizes[i]}px` }}
                className={`block origin-left whitespace-normal break-words text-left font-semibold leading-snug transition-[color,opacity,filter,transform] duration-300 ease-spring hover:blur-0 ${
                  cinema ? "w-[92%]" : "w-[94%]"
                } ${
                  isActive ? (cinema ? "scale-[1.08]" : "scale-[1.06]") : "scale-100"
                } ${blurClass} ${
                  line.isBackground
                    ? cinema
                      ? "pl-[clamp(1rem,2vw,1.75rem)] text-[clamp(0.95rem,1.4vw,1.5rem)] opacity-75"
                      : "pl-5 opacity-75"
                    : cinema
                      ? "text-[clamp(1.2rem,2vw,2.25rem)]"
                      : ""
                } ${
                  cinema
                    ? isActive
                      ? "text-white"
                      : isPast
                        ? "text-white/35 hover:text-white/80"
                        : "text-white/50 hover:text-white/85"
                    : isActive
                      ? "text-zinc-950 dark:text-white"
                      : "text-zinc-500/75 dark:text-zinc-400/65 hover:text-zinc-900 dark:hover:text-zinc-100"
                }`}
              >
                {lyrics.isSyllableSynced && line.words.length > 0 ? (
                  <span className="leading-snug whitespace-normal break-words">
                    {line.words.map((word, wi) => {
                      if (mode === "smooth") {
                        const dur = Math.max(1, word.endMs - word.startMs);
                        const pct = !isActive
                          ? isPast
                            ? 100
                            : 0
                          : posMs <= word.startMs
                            ? 0
                            : posMs >= word.endMs
                              ? 100
                              : Math.round(((posMs - word.startMs) / dur) * 100);
                        const wordActiveNow = isActive && posMs >= word.startMs && posMs <= word.endMs;
                        const fill = cinema ? "#ffffff" : "var(--lyric-fill)";
                        const dim = cinema ? "rgba(255, 255, 255, 0.34)" : "var(--lyric-dim)";

                        const wordStyle: React.CSSProperties | undefined = !isActive
                          ? undefined
                          : pct <= 0
                            ? { color: dim }
                            : pct >= 100
                              ? { color: fill }
                              : {
                                  backgroundImage: `linear-gradient(90deg, ${fill} ${Math.max(0, pct - 3)}%, ${dim} ${Math.min(100, pct + 5)}%)`,
                                  WebkitBackgroundClip: "text",
                                  backgroundClip: "text",
                                  WebkitTextFillColor: "transparent",
                                };

                        return (
                          <span
                            key={`${word.startMs}-${wi}`}
                            style={wordStyle}
                            className={`inline transition-transform duration-150 ${
                              wordActiveNow
                                ? "-translate-y-[1px] drop-shadow-[0_0_10px_rgba(255,255,255,0.35)]"
                                : ""
                            }`}
                          >
                            {word.text}
                          </span>
                        );
                      }

                      const wordActive = isActive && posMs >= word.startMs && posMs <= word.endMs;
                      const wordDone = isActive && posMs > word.endMs;
                      return (
                        <span
                          key={`${word.startMs}-${wi}`}
                          className={
                            wordActive
                              ? "opacity-100"
                              : wordDone
                                ? "opacity-95"
                                : isActive
                                  ? "opacity-45"
                                  : ""
                          }
                        >
                          {word.text}
                        </span>
                      );
                    })}
                  </span>
                ) : (
                  <span className="leading-snug whitespace-normal break-words">{line.text}</span>
                )}

                {line.translation && (
                  <span className="mt-1 block text-xs font-normal opacity-65">
                    {line.translation}
                  </span>
                )}
              </button>

              {showGapDots && (
                <div className={cinema ? "text-white" : "text-zinc-800 dark:text-white"}>
                  <InstrumentalDots progress={(posMs - line.endMs) / gapDuration} />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
