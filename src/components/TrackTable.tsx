import { useEffect, useRef, useState } from "react";
import type { DragEvent, MouseEvent } from "react";
import { useNavigate } from "react-router-dom";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Play,
  Heart,
  DotsThree,
  DotsSixVertical,
  ArrowUp,
  ArrowDown,
  Trash,
} from "@phosphor-icons/react";
import type { QueueTrack } from "../types/apple";
import { resolveAlbumDestination, resolveArtistDestination } from "../lib/tauri";
import { usePlaybackStore } from "../stores/playbackStore";
import { useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";
import { ArtworkMedia } from "./ArtworkMedia";

function formatDuration(ms: number): string {
  if (!ms) return "—";
  const totalSecs = Math.floor(ms / 1000);
  const m = Math.floor(totalSecs / 60);
  const s = totalSecs % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

interface TrackTableProps {
  tracks: QueueTrack[];
  showArtwork?: boolean;
  showAlbum?: boolean;
  heightClass?: string;
  canEdit?: boolean;
  canReorder?: boolean;
  onRemoveTrack?: (index: number, track: QueueTrack) => void;
  onReorderTracks?: (fromIndex: number, toIndex: number) => void;
}

export function TrackTable({
  tracks,
  showArtwork = true,
  showAlbum = true,
  heightClass = "h-[calc(100vh-290px)]",
  canEdit = false,
  canReorder = false,
  onRemoveTrack,
  onReorderTracks,
}: TrackTableProps) {
  const parentRef = useRef<HTMLDivElement | null>(null);
  const navReqIdRef = useRef(0);
  const navigate = useNavigate();
  const { currentTrack, isPlaying, playTracks, toggleFavorite, favorites } = usePlaybackStore();
  const trackDisplay = useSettingsStore((s) => s.settings.trackDisplay);
  const { setContextMenu } = useUiStore();
  const isCompact = trackDisplay === "compact";
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);
  const reorderEnabled = canEdit && canReorder;

  const rowVirtualizer = useVirtualizer({
    count: tracks.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => (isCompact ? 42 : 56),
    overscan: 12,
  });

  useEffect(() => {
    rowVirtualizer.measure();
  }, [trackDisplay, rowVirtualizer]);

  const handleOpenArtist = async (
    e: MouseEvent<HTMLButtonElement>,
    track: QueueTrack
  ) => {
    e.stopPropagation();
    const reqId = ++navReqIdRef.current;
    const dest = await resolveArtistDestination(track);
    if (navReqIdRef.current !== reqId) return;
    navigate(dest);
  };

  const handleOpenAlbum = async (
    e: MouseEvent<HTMLButtonElement>,
    track: QueueTrack
  ) => {
    e.stopPropagation();
    const reqId = ++navReqIdRef.current;
    const dest = await resolveAlbumDestination(track);
    if (navReqIdRef.current !== reqId) return;
    navigate(dest);
  };

  if (tracks.length === 0) {
    return (
      <div className="rounded-2xl border border-black/5 dark:border-white/10 p-10 text-center text-sm text-zinc-500">
        No tracks found.
      </div>
    );
  }

  return (
    <div
      ref={parentRef}
      data-track-display={trackDisplay}
      className={`w-full overflow-y-auto rounded-2xl border border-black/5 dark:border-white/[0.08] bg-white/75 dark:bg-zinc-950/70 ${heightClass}`}
    >
      {/* Sticky Header */}
      <div
        className={`sticky top-0 z-10 flex items-center border-b border-black/5 dark:border-white/[0.08] bg-white/90 dark:bg-zinc-950/90 backdrop-blur-md text-[10px] font-semibold uppercase tracking-[0.16em] text-zinc-500 ${
          isCompact ? "gap-2.5 px-3.5 py-1.5" : "gap-3 px-4 py-2"
        }`}
      >
        <span className="w-7 shrink-0 text-center">#</span>
        <span className="flex-1 min-w-0">Song</span>
        {showAlbum && <span className="hidden w-1/4 md:block">Album</span>}
        <span className="w-20 text-right">Time</span>
      </div>

      <div
        style={{
          height: `${rowVirtualizer.getTotalSize()}px`,
          width: "100%",
          position: "relative",
        }}
      >
        {rowVirtualizer.getVirtualItems().map((virtualRow) => {
          const track = tracks[virtualRow.index];
          const isCurrent = currentTrack?.id === track.id;
          const isFav = !!favorites[track.id];

          const isDropTarget = reorderEnabled && dragOverIndex === virtualRow.index && dragIndex !== virtualRow.index;

          return (
            <div
              key={`${track.id}-${virtualRow.index}`}
              draggable={reorderEnabled}
              onDragStart={(e: DragEvent<HTMLDivElement>) => {
                if (!reorderEnabled) return;
                setDragIndex(virtualRow.index);
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", String(virtualRow.index));
              }}
              onDragOver={(e: DragEvent<HTMLDivElement>) => {
                if (!reorderEnabled) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = "move";
                if (dragOverIndex !== virtualRow.index) {
                  setDragOverIndex(virtualRow.index);
                }
              }}
              onDrop={(e: DragEvent<HTMLDivElement>) => {
                if (!reorderEnabled) return;
                e.preventDefault();
                const fromRaw =
                  dragIndex !== null
                    ? dragIndex
                    : Number.parseInt(e.dataTransfer.getData("text/plain"), 10);
                setDragIndex(null);
                setDragOverIndex(null);
                if (!Number.isNaN(fromRaw) && fromRaw !== virtualRow.index) {
                  onReorderTracks?.(fromRaw, virtualRow.index);
                }
              }}
              onDragEnd={() => {
                setDragIndex(null);
                setDragOverIndex(null);
              }}
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                width: "100%",
                height: `${virtualRow.size}px`,
                transform: `translateY(${virtualRow.start}px)`,
              }}
              onDoubleClick={() => playTracks(tracks, virtualRow.index)}
              onContextMenu={(e) => {
                e.preventDefault();
                setContextMenu({
                  x: e.clientX,
                  y: e.clientY,
                  resourceType: "songs",
                  id: track.id,
                  catalogId: track.catalogId,
                  title: track.title,
                  subtitle: track.artist,
                  trackPayload: track,
                });
              }}
              className={`group flex items-center border-b border-black/[0.04] dark:border-white/[0.04] transition-colors hover:bg-black/[0.04] dark:hover:bg-white/[0.05] ${
                isCompact ? "gap-2.5 px-3.5" : "gap-3 px-4"
              } ${isCurrent ? "bg-accent/[0.09]" : ""} ${
                isDropTarget ? "ring-1 ring-inset ring-accent/70 bg-accent/[0.06]" : ""
              }`}
            >
              {reorderEnabled && (
                <span
                  aria-hidden="true"
                  title="Drag to reorder"
                  className="shrink-0 cursor-grab text-zinc-400 hover:text-zinc-700 dark:hover:text-zinc-200 active:cursor-grabbing"
                >
                  <DotsSixVertical weight="bold" className="h-3.5 w-3.5" />
                </span>
              )}

              {/* Index / Animated Equalizer / Play */}
              <div className="flex w-7 shrink-0 items-center justify-center">
                {isCurrent && isPlaying ? (
                  <div
                    className="flex h-3.5 items-end gap-[2px] group-hover:hidden"
                    aria-label="Currently playing"
                  >
                    <span className="eq-bar-1 h-full w-[2.5px] origin-bottom rounded-full bg-accent" />
                    <span className="eq-bar-2 h-full w-[2.5px] origin-bottom rounded-full bg-accent" />
                    <span className="eq-bar-3 h-full w-[2.5px] origin-bottom rounded-full bg-accent" />
                  </div>
                ) : (
                  <span
                    className={`font-mono text-xs group-hover:hidden ${
                      isCurrent ? "text-accent font-semibold" : "text-zinc-400"
                    }`}
                  >
                    {virtualRow.index + 1}
                  </span>
                )}
                <button
                  type="button"
                  aria-label={`Play ${track.title}`}
                  onClick={() => playTracks(tracks, virtualRow.index)}
                  className="hidden group-hover:flex items-center justify-center text-accent"
                >
                  <Play weight="fill" className="h-3.5 w-3.5" />
                </button>
              </div>

              {/* Artwork */}
              {showArtwork && (
                <div
                  className={`shrink-0 overflow-hidden ${
                    isCompact ? "h-7 w-7 rounded-md" : "h-9 w-9 rounded-lg"
                  }`}
                >
                  <ArtworkMedia
                    src={track.artworkUrl}
                    alt={track.title}
                    className="h-full w-full"
                    roundedClass={isCompact ? "rounded-md" : "rounded-lg"}
                  />
                </div>
              )}

              {/* Title + Artist */}
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <span
                    className={`truncate text-xs font-semibold ${
                      isCurrent ? "text-accent" : "text-zinc-900 dark:text-zinc-100"
                    }`}
                  >
                    {track.title}
                  </span>
                  {track.isExplicit && (
                    <span className="shrink-0 rounded bg-zinc-500/20 px-1 py-0.5 text-[9px] font-bold text-zinc-500 dark:text-zinc-300">
                      E
                    </span>
                  )}
                </div>
                {track.artist ? (
                  <button
                    type="button"
                    aria-label={`Open artist ${track.artist}`}
                    onClick={(e) => void handleOpenArtist(e, track)}
                    onDoubleClick={(e) => e.stopPropagation()}
                    className="block max-w-full truncate text-left text-[11px] text-zinc-500 dark:text-zinc-400 hover:underline hover:text-zinc-900 dark:hover:text-white cursor-pointer"
                  >
                    {track.artist}
                  </button>
                ) : null}
              </div>

              {/* Album */}
              {showAlbum && (
                <div className="hidden w-1/4 min-w-0 md:block">
                  {track.album ? (
                    <button
                      type="button"
                      aria-label={`Open album ${track.album}`}
                      onClick={(e) => void handleOpenAlbum(e, track)}
                      onDoubleClick={(e) => e.stopPropagation()}
                      className="block max-w-full truncate text-left text-xs text-zinc-500 dark:text-zinc-400 hover:underline hover:text-zinc-900 dark:hover:text-white cursor-pointer"
                    >
                      {track.album}
                    </button>
                  ) : null}
                </div>
              )}

              {/* Favorite */}
              <button
                type="button"
                aria-label={isFav ? "Remove favorite" : "Favorite"}
                onClick={() => toggleFavorite(track)}
                className={`rounded-lg p-1.5 transition-opacity ${
                  isFav
                    ? "opacity-100 text-accent"
                    : "opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-zinc-900 dark:hover:text-white"
                }`}
              >
                <Heart weight={isFav ? "fill" : "light"} className="h-3.5 w-3.5" />
              </button>

              {/* Duration */}
              <span className="w-12 shrink-0 text-right font-mono text-[11px] text-zinc-500">
                {formatDuration(track.durationMs)}
              </span>

              {reorderEnabled && (
                <div
                  className="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity"
                  onDoubleClick={(e) => e.stopPropagation()}
                >
                  <button
                    type="button"
                    aria-label={`Move ${track.title} up`}
                    disabled={virtualRow.index === 0}
                    onClick={(e) => {
                      e.stopPropagation();
                      onReorderTracks?.(virtualRow.index, virtualRow.index - 1);
                    }}
                    className="rounded-md p-1 text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white disabled:opacity-30 disabled:pointer-events-none"
                  >
                    <ArrowUp weight="bold" className="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    aria-label={`Move ${track.title} down`}
                    disabled={virtualRow.index === tracks.length - 1}
                    onClick={(e) => {
                      e.stopPropagation();
                      onReorderTracks?.(virtualRow.index, virtualRow.index + 1);
                    }}
                    className="rounded-md p-1 text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white disabled:opacity-30 disabled:pointer-events-none"
                  >
                    <ArrowDown weight="bold" className="h-3 w-3" />
                  </button>
                </div>
              )}

              {canEdit && (
                <button
                  type="button"
                  aria-label={`Remove ${track.title} from playlist`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onRemoveTrack?.(virtualRow.index, track);
                  }}
                  onDoubleClick={(e) => e.stopPropagation()}
                  className="rounded-lg p-1 text-zinc-400 opacity-0 group-hover:opacity-100 focus:opacity-100 hover:bg-rose-500/10 hover:text-rose-500 transition-opacity"
                >
                  <Trash weight="light" className="h-3.5 w-3.5" />
                </button>
              )}

              {/* More menu */}
              <button
                type="button"
                aria-label={`Track actions for ${track.title}`}
                onClick={(e) => {
                  const rect = e.currentTarget.getBoundingClientRect();
                  setContextMenu({
                    x: rect.left - 160,
                    y: rect.bottom + 4,
                    resourceType: "songs",
                    id: track.id,
                    catalogId: track.catalogId,
                    title: track.title,
                    subtitle: track.artist,
                    trackPayload: track,
                  });
                }}
                className="rounded-lg p-1 text-zinc-400 opacity-0 group-hover:opacity-100 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white"
              >
                <DotsThree weight="bold" className="h-4 w-4" />
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
