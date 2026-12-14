import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Trash, X, DotsSixVertical } from "@phosphor-icons/react";
import { usePlaybackStore } from "../stores/playbackStore";
import { useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";
import { ArtworkMedia } from "./ArtworkMedia";

export function QueueDrawer() {
  const { isQueueOpen, setQueueOpen } = useUiStore();
  const playerBarLayout = useSettingsStore((s) => s.settings.playerBarLayout);
  const {
    currentTrack,
    queue,
    history,
    playSingle,
    playQueueIndex,
    reorderQueue,
    removeFromQueue,
    clearQueue,
  } = usePlaybackStore();
  const [tab, setTab] = useState<"upnext" | "history">("upnext");
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const bottomClass = playerBarLayout === "docked" ? "bottom-20" : "bottom-24";

  return (
    <AnimatePresence>
      {isQueueOpen && (
        <motion.aside
          initial={{ x: 360, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 360, opacity: 0 }}
          transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
          className={`fixed ${bottomClass} right-4 top-16 z-30 flex w-[min(24rem,calc(100vw-2rem))] flex-col rounded-3xl border border-black/10 dark:border-white/10 bg-white/85 dark:bg-zinc-950/85 backdrop-blur-2xl shadow-2xl overflow-hidden`}
        >
          <div className="flex items-center justify-between border-b border-black/5 dark:border-white/[0.07] px-4 py-3">
            <div className="flex items-center gap-1 rounded-xl bg-black/5 dark:bg-white/[0.06] p-1 text-xs font-medium">
              <button
                type="button"
                onClick={() => setTab("upnext")}
                className={`rounded-lg px-2.5 py-1 transition-colors ${
                  tab === "upnext"
                    ? "bg-white dark:bg-zinc-800 text-zinc-900 dark:text-white shadow-sm"
                    : "text-zinc-500"
                }`}
              >
                Up Next ({queue.length})
              </button>
              <button
                type="button"
                onClick={() => setTab("history")}
                className={`rounded-lg px-2.5 py-1 transition-colors ${
                  tab === "history"
                    ? "bg-white dark:bg-zinc-800 text-zinc-900 dark:text-white shadow-sm"
                    : "text-zinc-500"
                }`}
              >
                History ({history.length})
              </button>
            </div>
            <div className="flex items-center gap-1">
              {tab === "upnext" && queue.length > 0 && (
                <button
                  type="button"
                  aria-label="Clear queue"
                  title="Clear queue"
                  onClick={clearQueue}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10 hover:text-rose-500"
                >
                  <Trash weight="light" className="h-4 w-4" />
                </button>
              )}
              <button
                type="button"
                aria-label="Close queue"
                onClick={() => setQueueOpen(false)}
                className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
              >
                <X weight="light" className="h-4 w-4" />
              </button>
            </div>
          </div>

          <div className="flex-1 overflow-y-auto p-3 space-y-2">
            {currentTrack && tab === "upnext" && (
              <div className="mb-3">
                <p className="px-1 pb-1.5 text-[10px] font-semibold uppercase tracking-widest text-zinc-500">
                  Now Playing
                </p>
                <div className="flex items-center gap-2.5 rounded-2xl bg-accent/10 p-2">
                  <ArtworkMedia
                    src={currentTrack.artworkUrl}
                    alt={currentTrack.title}
                    className="h-10 w-10 shrink-0"
                    roundedClass="rounded-lg"
                  />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-xs font-semibold text-accent">
                      {currentTrack.title}
                    </p>
                    <p className="truncate text-[11px] text-zinc-500 dark:text-zinc-400">
                      {currentTrack.artist}
                    </p>
                  </div>
                </div>
              </div>
            )}

            {tab === "upnext" ? (
              queue.length === 0 ? (
                <p className="py-12 text-center text-xs text-zinc-500">
                  Your Up Next queue is empty.
                </p>
              ) : (
                queue.map((track, idx) => (
                  <div
                    key={`${track.id}-${idx}`}
                    draggable
                    onDragStart={() => setDragIdx(idx)}
                    onDragOver={(e) => e.preventDefault()}
                    onDrop={() => {
                      if (dragIdx !== null && dragIdx !== idx) {
                        reorderQueue(dragIdx, idx);
                      }
                      setDragIdx(null);
                    }}
                    className="group flex items-center gap-2 rounded-xl p-1.5 hover:bg-black/5 dark:hover:bg-white/[0.06]"
                  >
                    <DotsSixVertical
                      weight="light"
                      className="h-4 w-4 shrink-0 cursor-grab text-zinc-400"
                    />
                    <button
                      type="button"
                      onClick={() => playQueueIndex(idx)}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                    >
                      <ArtworkMedia
                        src={track.artworkUrl}
                        alt={track.title}
                        className="h-9 w-9 shrink-0"
                        roundedClass="rounded-lg"
                      />
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-xs font-medium text-zinc-900 dark:text-zinc-100">
                          {track.title}
                        </p>
                        <p className="truncate text-[11px] text-zinc-500">{track.artist}</p>
                      </div>
                    </button>
                    <button
                      type="button"
                      aria-label={`Remove ${track.title} from queue`}
                      onClick={() => removeFromQueue(idx)}
                      className="rounded-md p-1 text-zinc-400 opacity-0 group-hover:opacity-100 hover:text-rose-500"
                    >
                      <X weight="light" className="h-3.5 w-3.5" />
                    </button>
                  </div>
                ))
              )
            ) : history.length === 0 ? (
              <p className="py-12 text-center text-xs text-zinc-500">No playback history yet.</p>
            ) : (
              history.map((track, idx) => (
                <button
                  key={`${track.id}-hist-${idx}`}
                  type="button"
                  onClick={() => playSingle(track)}
                  className="flex w-full items-center gap-2.5 rounded-xl p-1.5 text-left hover:bg-black/5 dark:hover:bg-white/[0.06]"
                >
                  <ArtworkMedia
                    src={track.artworkUrl}
                    alt={track.title}
                    className="h-9 w-9 shrink-0"
                    roundedClass="rounded-lg"
                  />
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-xs font-medium text-zinc-900 dark:text-zinc-100">
                      {track.title}
                    </p>
                    <p className="truncate text-[11px] text-zinc-500">{track.artist}</p>
                  </div>
                </button>
              ))
            )}
          </div>
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
