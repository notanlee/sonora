import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion } from "framer-motion";
import {
  X,
  Play,
  Pause,
  SkipBack,
  SkipForward,
  Heart,
  Microphone,
  CornersOut,
  CornersIn,
} from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { ArtworkMedia } from "./ArtworkMedia";
import { LyricsPanel } from "./LyricsPanel";
import { MeshGradient } from "./MeshGradient";

function formatClock(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "0:00";
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

function getQualityBadge(traits?: string[]): string | null {
  if (!traits || traits.length === 0) return null;
  if (traits.includes("atmos") || traits.includes("spatial")) return "Dolby Atmos";
  if (traits.includes("hi-res-lossless")) return "Hi-Res Lossless";
  if (traits.includes("lossless")) return "Lossless";
  return null;
}

export function CinemaMode() {
  const { isCinemaOpen, setCinemaOpen } = useUiStore();
  const {
    currentTrack,
    isPlaying,
    positionSecs,
    durationSecs,
    favorites,
    togglePlayPause,
    next,
    previous,
    seek,
    toggleFavorite,
  } = usePlaybackStore();

  const [controlsVisible, setControlsVisible] = useState(true);
  const [showLyrics, setShowLyrics] = useState(true);
  const [isFullscreen, setIsFullscreen] = useState(false);

  const toggleFullscreen = async () => {
    try {
      const win = getCurrentWindow();
      const nextFs = !(await win.isFullscreen());
      await win.setFullscreen(nextFs);
      setIsFullscreen(nextFs);
    } catch {
      // ignore if window API unavailable
    }
  };

  const closeCinema = async () => {
    if (isFullscreen) {
      await getCurrentWindow().setFullscreen(false).catch(() => {});
      setIsFullscreen(false);
    }
    setCinemaOpen(false);
  };

  useEffect(() => {
    if (!isCinemaOpen) return;
    getCurrentWindow()
      .isFullscreen()
      .then(setIsFullscreen)
      .catch(() => {});

    let timer: number | undefined;
    const bump = () => {
      setControlsVisible(true);
      if (timer) window.clearTimeout(timer);
      timer = window.setTimeout(() => setControlsVisible(false), 3200);
    };
    bump();
    window.addEventListener("mousemove", bump);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void closeCinema();
      } else if (e.key === "F11") {
        e.preventDefault();
        void toggleFullscreen();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      if (timer) window.clearTimeout(timer);
      window.removeEventListener("mousemove", bump);
      window.removeEventListener("keydown", onKey);
    };
  }, [isCinemaOpen]);

  const progressPct =
    durationSecs > 0 ? Math.min(100, Math.max(0, (positionSecs / durationSecs) * 100)) : 0;
  const remainingSecs = Math.max(0, durationSecs - positionSecs);
  const isFav = currentTrack ? !!favorites[currentTrack.id] : false;
  const badge = getQualityBadge(currentTrack?.audioTraits);

  return (
    <AnimatePresence>
      {isCinemaOpen && currentTrack && (
        <motion.div
          initial={{ opacity: 0, scale: 0.985 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.985 }}
          transition={{ duration: 0.4, ease: [0.32, 0.72, 0, 1] }}
          className="fixed inset-0 z-50 flex flex-col bg-zinc-950/95 text-white overflow-hidden"
        >
          <MeshGradient intense />

          {/* Draggable Top Header */}
          <div
            data-tauri-drag-region
            onDoubleClick={() => void toggleFullscreen()}
            className={`relative z-10 flex items-center justify-between px-[clamp(1rem,3vw,2rem)] py-[clamp(0.75rem,2vh,1.25rem)] transition-opacity duration-500 ${
              controlsVisible ? "opacity-100" : "opacity-0"
            }`}
          >
            <span
              data-tauri-drag-region
              className="rounded-full border border-white/15 bg-white/10 px-3 py-1 text-[10px] font-semibold uppercase tracking-[0.2em]"
            >
              Cinema Now Playing
            </span>
            <div className="flex items-center gap-2">
              <motion.button
                type="button"
                whileTap={{ scale: 0.94 }}
                aria-label={showLyrics ? "Focus album artwork" : "Show synced lyrics"}
                title={showLyrics ? "Centered Album Focus" : "Split Lyrics View"}
                onClick={() => setShowLyrics((v) => !v)}
                className={`flex h-9 items-center gap-1.5 rounded-full px-3.5 text-xs font-medium transition-colors ${
                  showLyrics ? "bg-white text-zinc-950" : "bg-white/10 text-white hover:bg-white/20"
                }`}
              >
                <Microphone weight={showLyrics ? "fill" : "light"} className="h-4 w-4" />
                <span>Lyrics</span>
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.94 }}
                aria-label={isFullscreen ? "Exit fullscreen" : "Enter fullscreen"}
                title={isFullscreen ? "Exit Fullscreen (F11)" : "Fullscreen (F11)"}
                onClick={() => void toggleFullscreen()}
                className={`flex h-9 w-9 items-center justify-center rounded-full transition-colors ${
                  isFullscreen ? "bg-white text-zinc-950" : "bg-white/10 text-white hover:bg-white/20"
                }`}
              >
                {isFullscreen ? (
                  <CornersIn weight="light" className="h-4 w-4" />
                ) : (
                  <CornersOut weight="light" className="h-4 w-4" />
                )}
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.94 }}
                aria-label="Exit Cinema Mode"
                onClick={() => void closeCinema()}
                className="flex h-9 w-9 items-center justify-center rounded-full bg-white/10 hover:bg-white/20"
              >
                <X weight="light" className="h-4 w-4" />
              </motion.button>
            </div>
          </div>

          <div className="relative z-10 flex min-h-0 w-full flex-1 flex-col items-center justify-start overflow-y-auto px-[clamp(1.25rem,4vw,3.5rem)] pb-[clamp(1rem,3vh,2.5rem)]">
            <div
              className={`mx-auto my-auto flex w-full max-w-[1680px] ${
                showLyrics
                  ? "flex-col items-center justify-start gap-[clamp(1.25rem,3.5vw,4rem)] lg:flex-row lg:items-center lg:justify-between"
                  : "flex-col items-center justify-center"
              }`}
            >
            {/* Album Artwork + Controls */}
            <motion.div
              layout
              transition={{ type: "spring", stiffness: 280, damping: 30 }}
              className={`flex shrink-0 flex-col items-center gap-[clamp(0.875rem,2.2vh,2rem)] ${
                showLyrics
                  ? "w-full max-w-[clamp(260px,42vw,560px)] lg:w-[clamp(260px,42%,560px)]"
                  : "w-full max-w-[clamp(280px,48vw,620px)]"
              }`}
            >
              <motion.div
                animate={{ scale: isPlaying ? 1 : 0.94 }}
                transition={{ type: "spring", stiffness: 260, damping: 24 }}
                className={`bezel-shell shadow-[0_32px_80px_rgba(0,0,0,0.65)] ${
                  showLyrics
                    ? "w-[clamp(210px,min(38vw,46vh),560px)]"
                    : "w-[clamp(240px,min(46vw,54vh),620px)]"
                }`}
              >
                <div className="bezel-core aspect-square w-full overflow-hidden p-1.5 bg-white/5">
                  <AnimatePresence mode="wait">
                    <motion.div
                      key={currentTrack.id}
                      initial={{ opacity: 0.4, scale: 0.97 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0.4 }}
                      transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
                      className="h-full w-full"
                    >
                      <ArtworkMedia
                        src={currentTrack.artworkUrl}
                        videoUrl={currentTrack.animatedVideoUrl}
                        alt={currentTrack.title}
                        className="h-full w-full"
                        roundedClass="rounded-2xl"
                      />
                    </motion.div>
                  </AnimatePresence>
                </div>
              </motion.div>

              <div className="w-full max-w-[clamp(260px,42vw,560px)] space-y-[clamp(0.75rem,1.8vh,1.25rem)]">
                <div className="flex items-start justify-between gap-4">
                  <div className={`min-w-0 flex-1 ${!showLyrics ? "text-center" : ""}`}>
                    <h2 className="truncate font-display text-[clamp(1.35rem,2.4vw,2.35rem)] font-bold leading-tight">
                      {currentTrack.title}
                    </h2>
                    <p className="mt-0.5 truncate text-[clamp(0.85rem,1.2vw,1.125rem)] text-white/70">
                      {currentTrack.artist}
                      {currentTrack.album ? ` — ${currentTrack.album}` : ""}
                    </p>
                    {badge && (
                      <span className="mt-1.5 inline-block rounded-md border border-white/15 bg-white/10 px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-white/85">
                        {badge}
                      </span>
                    )}
                  </div>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.85 }}
                    aria-label="Favorite"
                    onClick={() => toggleFavorite(currentTrack)}
                    className={`rounded-full p-2 ${
                      isFav ? "text-accent" : "text-white/60 hover:text-white"
                    }`}
                  >
                    <Heart weight={isFav ? "fill" : "light"} className="h-5 w-5" />
                  </motion.button>
                </div>

                {/* Progress + Timestamps */}
                <div className="space-y-1.5">
                  <div
                    onClick={(e) => {
                      const rect = e.currentTarget.getBoundingClientRect();
                      const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
                      seek(ratio * durationSecs);
                    }}
                    className="h-[clamp(0.375rem,0.6vh,0.5rem)] w-full cursor-pointer overflow-hidden rounded-full bg-white/15"
                  >
                    <div
                      className="h-full bg-white rounded-full"
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>
                  <div className="flex items-center justify-between font-mono text-[clamp(0.6875rem,0.9vw,0.75rem)] text-white/55">
                    <span>{formatClock(positionSecs)}</span>
                    <span>-{formatClock(remainingSecs)}</span>
                  </div>
                </div>

                <div
                  className={`flex items-center justify-center gap-[clamp(1.25rem,2.5vw,2rem)] transition-opacity duration-500 ${
                    controlsVisible ? "opacity-100" : "opacity-25"
                  }`}
                >
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.88 }}
                    aria-label="Previous"
                    onClick={() => previous()}
                    className="rounded-full p-2 text-white/80 hover:text-white"
                  >
                    <SkipBack weight="fill" className="h-[clamp(1.35rem,2vw,1.75rem)] w-[clamp(1.35rem,2vw,1.75rem)]" />
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.06 }}
                    whileTap={{ scale: 0.92 }}
                    aria-label={isPlaying ? "Pause" : "Play"}
                    onClick={() => togglePlayPause()}
                    className="flex h-[clamp(3rem,4.5vw,4rem)] w-[clamp(3rem,4.5vw,4rem)] items-center justify-center rounded-full bg-white text-zinc-950 shadow-xl"
                  >
                    {isPlaying ? (
                      <Pause weight="fill" className="h-[clamp(1.35rem,2vw,1.75rem)] w-[clamp(1.35rem,2vw,1.75rem)]" />
                    ) : (
                      <Play
                        weight="fill"
                        className="h-[clamp(1.35rem,2vw,1.75rem)] w-[clamp(1.35rem,2vw,1.75rem)] translate-x-[1px]"
                      />
                    )}
                  </motion.button>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.88 }}
                    aria-label="Next"
                    onClick={() => next()}
                    className="rounded-full p-2 text-white/80 hover:text-white"
                  >
                    <SkipForward weight="fill" className="h-[clamp(1.35rem,2vw,1.75rem)] w-[clamp(1.35rem,2vw,1.75rem)]" />
                  </motion.button>
                </div>
              </div>
            </motion.div>

            {/* Right: Synchronized Lyrics */}
            <AnimatePresence mode="popLayout">
              {showLyrics && (
                <motion.div
                  key="cinema-lyrics"
                  initial={{ opacity: 0, x: 28 }}
                  animate={{ opacity: 1, x: 0 }}
                  exit={{ opacity: 0, x: 24 }}
                  transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
                  className="min-h-[260px] w-full flex-1 overflow-hidden rounded-3xl border border-white/10 bg-white/[0.03] lg:h-[clamp(280px,calc(100vh-8.5rem),820px)] lg:min-h-0"
                >
                  <LyricsPanel cinema />
                </motion.div>
              )}
            </AnimatePresence>
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
