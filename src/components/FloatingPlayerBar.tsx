import { useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { AnimatePresence, motion } from "framer-motion";
import {
  Play,
  Pause,
  SkipBack,
  SkipForward,
  Shuffle,
  Repeat,
  RepeatOnce,
  Infinity as InfinityIcon,
  Heart,
  SpeakerHigh,
  SpeakerSlash,
  Queue,
  Microphone,
  ArrowsOutSimple,
  Faders,
  PictureInPicture,
} from "@phosphor-icons/react";
import { usePlaybackStore } from "../stores/playbackStore";
import { useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";
import { api, resolveAlbumDestination, resolveArtistDestination } from "../lib/tauri";
import { ArtworkMedia } from "./ArtworkMedia";

function formatTime(secs: number): string {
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
  return "AAC";
}

export function FloatingPlayerBar() {
  const navigate = useNavigate();
  const {
    currentTrack,
    isPlaying,
    positionSecs,
    durationSecs,
    volume,
    isMuted,
    shuffle,
    repeat,
    autoplay,
    favorites,
    togglePlayPause,
    next,
    previous,
    seek,
    setVolume,
    toggleMute,
    toggleShuffle,
    cycleRepeat,
    toggleAutoplay,
    toggleFavorite,
  } = usePlaybackStore();

  const {
    isQueueOpen,
    isLyricsOpen,
    toggleQueue,
    toggleLyrics,
    setCinemaOpen,
    setEqOpen,
  } = useUiStore();
  const playerBarLayout = useSettingsStore((s) => s.settings.playerBarLayout);
  const isDocked = playerBarLayout === "docked";

  const scrubRef = useRef<HTMLDivElement | null>(null);
  const [hoverTime, setHoverTime] = useState<number | null>(null);
  const [hoverLeftPct, setHoverLeftPct] = useState<number>(0);

  const progressPct = useMemo(() => {
    if (!durationSecs || durationSecs <= 0) return 0;
    return Math.min(100, Math.max(0, (positionSecs / durationSecs) * 100));
  }, [positionSecs, durationSecs]);

  const badge = getQualityBadge(currentTrack?.audioTraits);
  const isFav = currentTrack ? !!favorites[currentTrack.id] : false;

  const handleScrubPointer = (e: React.MouseEvent<HTMLDivElement>, commit: boolean) => {
    const el = scrubRef.current;
    if (!el || !durationSecs) return;
    const rect = el.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const targetSecs = ratio * durationSecs;
    setHoverTime(targetSecs);
    setHoverLeftPct(ratio * 100);
    if (commit) {
      seek(targetSecs);
    }
  };

  const handleAlbumClick = async () => {
    if (!currentTrack || (!currentTrack.albumId && !currentTrack.album)) return;
    const dest = await resolveAlbumDestination(currentTrack);
    navigate(dest);
  };

  const handleArtistClick = async () => {
    if (!currentTrack || (!currentTrack.artistId && !currentTrack.artist)) return;
    const dest = await resolveArtistDestination(currentTrack);
    navigate(dest);
  };

  return (
    <div
      className={`pointer-events-none fixed left-[var(--sidebar-width)] right-0 z-30 flex justify-center ${
        isDocked ? "bottom-0 px-0" : "bottom-4 px-6"
      }`}
    >
      <div
        className={`pointer-events-auto flex w-full flex-col gap-1.5 border border-black/[0.08] dark:border-white/[0.09] bg-white/85 dark:bg-zinc-950/85 px-4 py-2.5 backdrop-blur-2xl shadow-2xl ${
          isDocked ? "rounded-none border-t border-x-0 border-b-0" : "max-w-5xl rounded-2xl"
        }`}
      >
          {/* Interactive Scrub Bar with Hover Timestamp + Thumb */}
          <div
            ref={scrubRef}
            role="slider"
            aria-label="Playback position"
            aria-valuemin={0}
            aria-valuemax={Math.round(durationSecs)}
            aria-valuenow={Math.round(positionSecs)}
            tabIndex={0}
            onMouseMove={(e) => handleScrubPointer(e, false)}
            onMouseLeave={() => setHoverTime(null)}
            onClick={(e) => handleScrubPointer(e, true)}
            className="group relative flex h-3 w-full cursor-pointer items-center"
          >
            {hoverTime !== null && (
              <div
                style={{ left: `${hoverLeftPct}%` }}
                className="pointer-events-none absolute -top-7 -translate-x-1/2 rounded-md bg-zinc-900/90 px-1.5 py-0.5 font-mono text-[10px] text-white shadow"
              >
                {formatTime(hoverTime)}
              </div>
            )}
            <div className="relative h-1 w-full overflow-hidden rounded-full bg-black/10 dark:bg-white/10 group-hover:h-1.5 transition-all">
              <div
                className="h-full rounded-full bg-accent transition-[width] duration-150"
                style={{ width: `${progressPct}%` }}
              />
            </div>
            <div
              style={{ left: `${progressPct}%` }}
              className="pointer-events-none absolute h-3 w-3 -translate-x-1/2 rounded-full bg-white shadow ring-2 ring-accent opacity-0 scale-75 transition-all duration-150 group-hover:opacity-100 group-hover:scale-100"
            />
          </div>

          <div className="flex items-center justify-between gap-4">
            {/* Track Info */}
            <div className="flex min-w-0 flex-1 items-center gap-3">
              <motion.button
                type="button"
                whileHover={{ scale: 1.04 }}
                whileTap={{ scale: 0.94 }}
                aria-label="Open Cinema Mode"
                onClick={() => currentTrack && setCinemaOpen(true)}
                className="group relative h-11 w-11 shrink-0 overflow-hidden rounded-xl ring-1 ring-black/10 dark:ring-white/10"
              >
                <AnimatePresence mode="wait">
                  <motion.div
                    key={currentTrack?.id || "empty"}
                    initial={{ opacity: 0.4, scale: 0.92 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0.4 }}
                    transition={{ duration: 0.25, ease: [0.32, 0.72, 0, 1] }}
                    className="h-full w-full"
                  >
                    <ArtworkMedia
                      src={currentTrack?.artworkUrl}
                      videoUrl={currentTrack?.animatedVideoUrl}
                      alt={currentTrack?.title || "No track playing"}
                      className="h-full w-full"
                      roundedClass="rounded-xl"
                    />
                  </motion.div>
                </AnimatePresence>
              </motion.button>

              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleAlbumClick()}
                    title={currentTrack?.album ? `Open album ${currentTrack.album}` : undefined}
                    className="truncate text-left text-xs font-semibold text-zinc-900 dark:text-zinc-100 hover:underline"
                  >
                    {currentTrack ? currentTrack.title : "Ready to Play"}
                  </button>
                  {badge && (
                    <span className="shrink-0 rounded border border-black/[0.08] dark:border-white/[0.1] bg-black/[0.03] dark:bg-white/[0.05] px-1.5 py-0.5 font-mono text-[9px] font-medium uppercase tracking-wider text-zinc-500 dark:text-zinc-400">
                      {badge}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-2 text-[11px] text-zinc-500 dark:text-zinc-400">
                  <button
                    type="button"
                    onClick={() => void handleArtistClick()}
                    title={currentTrack?.artist ? `Open artist ${currentTrack.artist}` : undefined}
                    className="truncate hover:underline"
                  >
                    {currentTrack ? currentTrack.artist : "Select a track from Apple Music"}
                  </button>
                  {currentTrack && (
                    <span className="font-mono text-[10px] opacity-70">
                      {formatTime(positionSecs)} / {formatTime(durationSecs)}
                    </span>
                  )}
                </div>
              </div>

              {currentTrack && (
                <button
                  type="button"
                  aria-label={isFav ? "Remove favorite" : "Favorite track"}
                  onClick={() => toggleFavorite(currentTrack)}
                  className={`rounded-lg p-1.5 transition-transform active:scale-90 ${
                    isFav ? "text-accent" : "text-zinc-500 hover:text-zinc-900 dark:hover:text-white"
                  }`}
                >
                  <Heart weight={isFav ? "fill" : "light"} className="h-4 w-4" />
                </button>
              )}
            </div>

            {/* Center Transport Controls */}
            <div className="flex items-center gap-1">
              <button
                type="button"
                aria-label="Toggle shuffle"
                onClick={toggleShuffle}
                className={`rounded-lg p-2 transition-colors ${
                  shuffle
                    ? "text-accent bg-accent/10"
                    : "text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                <Shuffle weight="light" className="h-4 w-4" />
              </button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                aria-label="Previous track"
                onClick={() => previous()}
                className="rounded-lg p-2 text-zinc-700 dark:text-zinc-200 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] transition-colors"
              >
                <SkipBack weight="fill" className="h-4 w-4" />
              </motion.button>

              <motion.button
                type="button"
                whileHover={{ scale: 1.04 }}
                whileTap={{ scale: 0.94 }}
                aria-label={isPlaying ? "Pause" : "Play"}
                onClick={() => togglePlayPause()}
                className="mx-0.5 flex h-9 w-9 items-center justify-center rounded-full bg-zinc-900 text-white dark:bg-white dark:text-zinc-950 shadow-sm transition-colors"
              >
                {isPlaying ? (
                  <Pause weight="fill" className="h-4 w-4" />
                ) : (
                  <Play weight="fill" className="h-4 w-4 translate-x-[1px]" />
                )}
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.92 }}
                aria-label="Next track"
                onClick={() => next()}
                className="rounded-lg p-2 text-zinc-700 dark:text-zinc-200 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] transition-colors"
              >
                <SkipForward weight="fill" className="h-4 w-4" />
              </motion.button>

              <button
                type="button"
                aria-label={`Repeat: ${repeat}`}
                onClick={cycleRepeat}
                className={`rounded-lg p-2 transition-colors ${
                  repeat !== "off"
                    ? "text-accent bg-accent/10"
                    : "text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                {repeat === "one" ? (
                  <RepeatOnce weight="light" className="h-4 w-4" />
                ) : (
                  <Repeat weight="light" className="h-4 w-4" />
                )}
              </button>

              <button
                type="button"
                aria-label="Toggle Autoplay Infinity Mode"
                title="Autoplay (Infinity Mode)"
                onClick={toggleAutoplay}
                className={`rounded-lg p-2 transition-colors ${
                  autoplay
                    ? "text-accent bg-accent/10"
                    : "text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                <InfinityIcon weight="light" className="h-4 w-4" />
              </button>
            </div>

            {/* Right Utility & Volume */}
            <div className="flex flex-1 items-center justify-end gap-1">
              <button
                type="button"
                aria-label="Equalizer and Audio Output"
                title="Equalizer & Audio Output"
                onClick={() => setEqOpen(true)}
                className="rounded-lg p-2 text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white transition-colors"
              >
                <Faders weight="light" className="h-4 w-4" />
              </button>

              <button
                type="button"
                aria-label="Toggle Lyrics"
                title="Synced Lyrics"
                onClick={toggleLyrics}
                className={`rounded-lg p-2 transition-colors ${
                  isLyricsOpen
                    ? "text-accent bg-accent/10"
                    : "text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                <Microphone weight="light" className="h-4 w-4" />
              </button>

              <button
                type="button"
                aria-label="Toggle Up Next Queue"
                title="Up Next Queue"
                onClick={toggleQueue}
                className={`rounded-lg p-2 transition-colors ${
                  isQueueOpen
                    ? "text-accent bg-accent/10"
                    : "text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                <Queue weight="light" className="h-4 w-4" />
              </button>

              <span aria-hidden="true" className="mx-1 h-4 w-px bg-black/[0.08] dark:bg-white/[0.1]" />

              <button
                type="button"
                aria-label="Cinema Mode"
                title="Fullscreen Cinema Mode"
                onClick={() => setCinemaOpen(true)}
                className="rounded-lg p-2 text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white transition-colors"
              >
                <ArrowsOutSimple weight="light" className="h-4 w-4" />
              </button>

              <button
                type="button"
                aria-label="Mini-Player"
                title="Mini-Player"
                onClick={() => api.toggleMiniPlayer().catch(() => {})}
                className="rounded-lg p-2 text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white transition-colors"
              >
                <PictureInPicture weight="light" className="h-4 w-4" />
              </button>

              <span aria-hidden="true" className="mx-1 h-4 w-px bg-black/[0.08] dark:bg-white/[0.1]" />

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  aria-label={isMuted ? "Unmute" : "Mute"}
                  onClick={toggleMute}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/[0.05] dark:hover:bg-white/[0.08] hover:text-zinc-900 dark:hover:text-white transition-colors"
                >
                  {isMuted || volume === 0 ? (
                    <SpeakerSlash weight="light" className="h-4 w-4" />
                  ) : (
                    <SpeakerHigh weight="light" className="h-4 w-4" />
                  )}
                </button>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={isMuted ? 0 : volume}
                  onChange={(e) => setVolume(parseFloat(e.target.value))}
                  aria-label="Volume"
                  className="h-1 w-20 cursor-pointer accent-accent"
                />
              </div>
            </div>
          </div>
      </div>
    </div>
  );
}
