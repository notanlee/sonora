import { useEffect, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import { Play, PlusCircle, Shuffle } from "@phosphor-icons/react";
import {
  api,
  extractAnimatedVideoUrl,
  formatArtworkUrl,
  resolveArtistDestination,
  resourceToQueueTrack,
} from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";
import { ArtworkMedia } from "../components/ArtworkMedia";
import { TrackTable } from "../components/TrackTable";
import { ResourceCard } from "../components/ResourceCard";

export function AlbumPage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const isLib = params.get("lib") === "1";

  const [album, setAlbum] = useState<AppleResource | null>(null);
  const [loading, setLoading] = useState(true);
  const { playTracks, playShuffled } = usePlaybackStore();
  const addToast = useUiStore((s) => s.addToast);

  useEffect(() => {
    if (!id) return;
    setLoading(true);
    api
      .getAlbumDetails(id, isLib)
      .then(setAlbum)
      .catch((err) => {
        addToast({ type: "error", title: "Failed to load album", detail: String(err) });
      })
      .finally(() => setLoading(false));
  }, [id, isLib]);

  if (loading) {
    return <div className="py-16 text-center text-sm text-zinc-500">Loading album…</div>;
  }

  if (!album) {
    return <div className="py-16 text-center text-sm text-zinc-500">Album not found.</div>;
  }

  const attrs = album.attributes || {};
  const art = formatArtworkUrl(attrs.artwork?.url, 700);
  const videoUrl = extractAnimatedVideoUrl(album);
  const tracks = (album.relationships?.tracks?.data || []).map(resourceToQueueTrack);
  const albumArtistId = album.relationships?.artists?.data?.[0]?.id;
  const otherVersions = album.views?.["other-versions"]?.data || [];
  const relatedAlbums = album.views?.["related-albums"]?.data || [];
  const notes = attrs.editorialNotes?.standard || attrs.editorialNotes?.short || "";

  const handleOpenAlbumArtist = async () => {
    if (!attrs.artistName) return;
    const dest = await resolveArtistDestination({
      artist: attrs.artistName,
      artistId: albumArtistId,
    });
    navigate(dest);
  };

  return (
    <div className="space-y-8 pb-28">
      <div className="flex flex-col md:flex-row gap-8 items-start md:items-end">
        <div className="w-56 shrink-0 aspect-square overflow-hidden rounded-2xl border border-black/[0.08] dark:border-white/[0.1] bg-white/50 dark:bg-white/[0.03] shadow-xl">
          <ArtworkMedia
            src={art}
            videoUrl={videoUrl}
            alt={attrs.name || "Album"}
            className="h-full w-full"
          />
        </div>

        <div className="flex-1 space-y-3 min-w-0">
          <div className="flex flex-wrap items-center gap-2 text-[11px] text-zinc-500">
            {attrs.genreNames?.slice(0, 2).map((g) => (
              <span
                key={g}
                className="rounded-full border border-black/10 dark:border-white/10 px-2.5 py-0.5"
              >
                {g}
              </span>
            ))}
            {attrs.releaseDate && <span>{attrs.releaseDate}</span>}
          </div>

          <h1 className="font-display text-3xl md:text-4xl font-bold tracking-tight">
            {attrs.name}
          </h1>
          {attrs.artistName && (
            <button
              type="button"
              aria-label={`Open artist ${attrs.artistName}`}
              onClick={() => void handleOpenAlbumArtist()}
              className="text-left text-base font-semibold text-accent hover:underline cursor-pointer"
            >
              {attrs.artistName}
            </button>
          )}

          {notes && (
            <p
              className="line-clamp-3 text-xs text-zinc-600 dark:text-zinc-400 max-w-2xl"
              dangerouslySetInnerHTML={{ __html: notes }}
            />
          )}

          <div className="flex flex-wrap items-center gap-2.5 pt-2">
            <button
              type="button"
              onClick={() => playTracks(tracks, 0)}
              className="flex items-center gap-2 rounded-full bg-accent px-6 py-2.5 text-xs font-semibold text-white shadow-lg transition-transform active:scale-95"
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
            <button
              type="button"
              onClick={async () => {
                try {
                  await api.addToLibrary("albums", album.id);
                  addToast({ type: "success", title: "Album added to Library" });
                } catch (err) {
                  addToast({ type: "error", title: "Could not add album", detail: String(err) });
                }
              }}
              className="flex items-center gap-2 rounded-full border border-black/10 dark:border-white/10 px-4 py-2.5 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10"
            >
              <PlusCircle weight="light" className="h-4 w-4" />
              <span>Add</span>
            </button>
          </div>
        </div>
      </div>

      <TrackTable tracks={tracks} showArtwork={false} showAlbum={false} heightClass="h-auto max-h-[520px]" />

      {attrs.copyright && (
        <p className="text-[11px] text-zinc-500">{attrs.copyright}</p>
      )}

      {otherVersions.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-lg font-bold">Other Versions</h2>
          <div className="grid grid-cols-2 sm:grid-cols-4 md:grid-cols-6 gap-4">
            {otherVersions.map((v) => (
              <ResourceCard key={v.id} item={v} />
            ))}
          </div>
        </section>
      )}

      {relatedAlbums.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-lg font-bold">More Like This</h2>
          <div className="grid grid-cols-2 sm:grid-cols-4 md:grid-cols-6 gap-4">
            {relatedAlbums.slice(0, 6).map((v) => (
              <ResourceCard key={v.id} item={v} />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
