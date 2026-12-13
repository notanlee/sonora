import { useEffect, useMemo, useState } from "react";
import { useParams, useSearchParams } from "react-router-dom";
import { Play, MagnifyingGlass, Shuffle } from "@phosphor-icons/react";
import {
  api,
  extractAnimatedVideoUrl,
  formatArtworkUrl,
  resourceToQueueTrack,
} from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { usePlaybackStore } from "../stores/playbackStore";
import { ArtworkMedia } from "../components/ArtworkMedia";
import { TrackTable } from "../components/TrackTable";

export function PlaylistPage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  const isLib = params.get("lib") === "1";

  const [playlist, setPlaylist] = useState<AppleResource | null>(null);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState("");
  const { playTracks, playShuffled } = usePlaybackStore();

  useEffect(() => {
    if (!id) return;
    setLoading(true);
    api
      .getPlaylistDetails(id, isLib)
      .then(setPlaylist)
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [id, isLib]);

  const tracks = useMemo(() => {
    const raw = (playlist?.relationships?.tracks?.data || []).map(resourceToQueueTrack);
    const q = filter.trim().toLowerCase();
    if (!q) return raw;
    return raw.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q)
    );
  }, [playlist, filter]);

  if (loading) {
    return <div className="py-16 text-center text-sm text-zinc-500">Loading playlist…</div>;
  }

  if (!playlist) {
    return <div className="py-16 text-center text-sm text-zinc-500">Playlist not found.</div>;
  }

  const attrs = playlist.attributes || {};
  const art = formatArtworkUrl(attrs.artwork?.url, 700);
  const videoUrl = extractAnimatedVideoUrl(playlist);
  const desc = attrs.description?.standard || attrs.description?.short || "";

  return (
    <div className="space-y-8 pb-28">
      <div className="flex flex-col md:flex-row gap-8 items-start md:items-end">
        <div className="bezel-shell w-52 shrink-0 shadow-2xl">
          <div className="bezel-core aspect-square w-full overflow-hidden p-1.5">
            <ArtworkMedia
              src={art}
              videoUrl={videoUrl}
              alt={attrs.name || "Playlist"}
              className="h-full w-full"
            />
          </div>
        </div>

        <div className="flex-1 space-y-3 min-w-0">
          <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
            Playlist • {tracks.length} tracks
          </p>
          <h1 className="font-display text-3xl md:text-4xl font-bold tracking-tight">
            {attrs.name}
          </h1>
          {attrs.curatorName && (
            <p className="text-sm font-semibold text-accent">{attrs.curatorName}</p>
          )}
          {desc && (
            <p
              className="line-clamp-3 text-xs text-zinc-500 dark:text-zinc-400 max-w-2xl"
              dangerouslySetInnerHTML={{ __html: desc }}
            />
          )}

          <div className="flex flex-wrap items-center gap-3 pt-2">
            <button
              type="button"
              onClick={() => playTracks(tracks, 0)}
              className="flex items-center gap-2 rounded-full bg-accent px-6 py-2.5 text-xs font-semibold text-white shadow-lg"
            >
              <Play weight="fill" className="h-3.5 w-3.5" />
              <span>Play</span>
            </button>
            <button
              type="button"
              onClick={() => playShuffled(tracks)}
              className="flex items-center gap-2 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] px-5 py-2.5 text-xs font-semibold"
            >
              <Shuffle weight="light" className="h-4 w-4" />
              <span>Shuffle</span>
            </button>

            <div className="flex items-center gap-2 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.05] px-3.5 py-1.5">
              <MagnifyingGlass weight="light" className="h-3.5 w-3.5 text-zinc-500" />
              <input
                type="search"
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
                placeholder="Filter playlist…"
                aria-label="Filter playlist tracks"
                className="bg-transparent text-xs focus:outline-none w-40"
              />
            </div>
          </div>
        </div>
      </div>

      <TrackTable tracks={tracks} showAlbum heightClass="h-[calc(100vh-410px)]" />
    </div>
  );
}
