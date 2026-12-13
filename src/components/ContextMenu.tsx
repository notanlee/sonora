import { useEffect } from "react";
import { useNavigate } from "react-router-dom";
import {
  Queue,
  ListPlus,
  PlusCircle,
  Heart,
  ThumbsDown,
  Broadcast,
  Disc,
  MicrophoneStage,
  Trash,
} from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { useLibraryStore } from "../stores/libraryStore";
import { api, resourceToQueueTrack } from "../lib/tauri";

export function ContextMenu() {
  const navigate = useNavigate();
  const { contextMenu, setContextMenu, addToast, openPlaylistModal } = useUiStore();
  const { playNextInQueue, playLastInQueue, toggleFavorite, playSingle } = usePlaybackStore();
  const { playlists } = useLibraryStore();

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    window.addEventListener("click", close);
    window.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("scroll", close, true);
    };
  }, [contextMenu, setContextMenu]);

  if (!contextMenu) return null;

  const targetId = contextMenu.catalogId || contextMenu.id;
  const track = contextMenu.trackPayload;

  const left = Math.min(contextMenu.x, window.innerWidth - 240);
  const top = Math.min(contextMenu.y, window.innerHeight - 340);

  return (
    <div
      style={{ left, top }}
      onClick={(e) => e.stopPropagation()}
      className="fixed z-50 w-56 rounded-2xl border border-black/10 dark:border-white/10 bg-white/95 dark:bg-zinc-900/95 backdrop-blur-2xl p-1.5 shadow-2xl text-xs"
    >
      <div className="border-b border-black/5 dark:border-white/[0.07] px-2.5 py-2 mb-1">
        <p className="truncate font-semibold text-zinc-900 dark:text-zinc-100">
          {contextMenu.title}
        </p>
        {contextMenu.subtitle && (
          <p className="truncate text-[11px] text-zinc-500">{contextMenu.subtitle}</p>
        )}
      </div>

      {track && (
        <>
          <button
            type="button"
            onClick={() => {
              playNextInQueue(track);
              setContextMenu(null);
            }}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <Queue weight="light" className="h-4 w-4 text-zinc-500" />
            <span>Play Next</span>
          </button>

          <button
            type="button"
            onClick={() => {
              playLastInQueue(track);
              setContextMenu(null);
            }}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <ListPlus weight="light" className="h-4 w-4 text-zinc-500" />
            <span>Play Last</span>
          </button>

          <button
            type="button"
            onClick={() => {
              toggleFavorite(track);
              setContextMenu(null);
            }}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <Heart weight="light" className="h-4 w-4 text-accent" />
            <span>Favorite</span>
          </button>

          <button
            type="button"
            onClick={async () => {
              setContextMenu(null);
              try {
                await api.setRating("songs", targetId, -1);
                addToast({ type: "info", title: "Marked Suggest Less", detail: track.title });
              } catch (err) {
                addToast({ type: "error", title: "Rating failed", detail: String(err) });
              }
            }}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <ThumbsDown weight="light" className="h-4 w-4 text-zinc-500" />
            <span>Suggest Less</span>
          </button>

          <button
            type="button"
            onClick={async () => {
              setContextMenu(null);
              try {
                const station = await api.createSongStation(targetId);
                await playSingle(resourceToQueueTrack(station));
              } catch (err) {
                addToast({ type: "error", title: "Station failed", detail: String(err) });
              }
            }}
            className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
          >
            <Broadcast weight="light" className="h-4 w-4 text-zinc-500" />
            <span>Create Station</span>
          </button>
        </>
      )}

      <button
        type="button"
        onClick={async () => {
          setContextMenu(null);
          try {
            await api.addToLibrary(contextMenu.resourceType, targetId);
            addToast({ type: "success", title: "Added to Library", detail: contextMenu.title });
          } catch (err) {
            addToast({ type: "error", title: "Add to Library failed", detail: String(err) });
          }
        }}
        className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
      >
        <PlusCircle weight="light" className="h-4 w-4 text-zinc-500" />
        <span>Add to Library</span>
      </button>

      {track && (
        <button
          type="button"
          onClick={() => {
            setContextMenu(null);
            openPlaylistModal([[targetId, "songs"]]);
          }}
          className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
        >
          <ListPlus weight="light" className="h-4 w-4 text-zinc-500" />
          <span>New Playlist with Track</span>
        </button>
      )}

      {track && playlists.length > 0 && (
        <div className="mt-1 border-t border-black/5 dark:border-white/[0.07] pt-1 max-h-28 overflow-y-auto">
          <p className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
            Add to Playlist
          </p>
          {playlists.slice(0, 6).map((pl) => (
            <button
              key={pl.id}
              type="button"
              onClick={async () => {
                setContextMenu(null);
                try {
                  await api.addTracksToPlaylist(pl.id, [[targetId, "songs"]]);
                  addToast({
                    type: "success",
                    title: `Added to ${pl.attributes.name || "Playlist"}`,
                  });
                } catch (err) {
                  addToast({ type: "error", title: "Failed to add", detail: String(err) });
                }
              }}
              className="flex w-full items-center rounded-lg px-2.5 py-1.5 text-left hover:bg-black/5 dark:hover:bg-white/10"
            >
              <span className="truncate">{pl.attributes.name || "Playlist"}</span>
            </button>
          ))}
        </div>
      )}

      {track?.albumId && (
        <button
          type="button"
          onClick={() => {
            setContextMenu(null);
            navigate(`/album/${encodeURIComponent(track.albumId!)}`);
          }}
          className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
        >
          <Disc weight="light" className="h-4 w-4 text-zinc-500" />
          <span>Go to Album</span>
        </button>
      )}

      {track?.artistId && (
        <button
          type="button"
          onClick={() => {
            setContextMenu(null);
            navigate(`/artist/${encodeURIComponent(track.artistId!)}`);
          }}
          className="flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 hover:bg-black/5 dark:hover:bg-white/10"
        >
          <MicrophoneStage weight="light" className="h-4 w-4 text-zinc-500" />
          <span>Go to Artist</span>
        </button>
      )}

      <button
        type="button"
        onClick={async () => {
          setContextMenu(null);
          try {
            await api.removeFromLibrary(contextMenu.resourceType, contextMenu.id);
            addToast({ type: "info", title: "Removed from Library" });
          } catch (err) {
            addToast({ type: "error", title: "Remove failed", detail: String(err) });
          }
        }}
        className="mt-1 flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-rose-500 hover:bg-rose-500/10"
      >
        <Trash weight="light" className="h-4 w-4" />
        <span>Remove from Library</span>
      </button>
    </div>
  );
}
