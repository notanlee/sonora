import { useEffect, useState } from "react";
import { Fire } from "@phosphor-icons/react";
import { api, resourceToQueueTrack } from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { ResourceCard } from "../components/ResourceCard";
import { TrackTable } from "../components/TrackTable";

export function BrowsePage() {
  const [albums, setAlbums] = useState<AppleResource[]>([]);
  const [playlists, setPlaylists] = useState<AppleResource[]>([]);
  const [songs, setSongs] = useState<AppleResource[]>([]);
  const [videos, setVideos] = useState<AppleResource[]>([]);
  const [genres, setGenres] = useState<AppleResource[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    Promise.all([
      api.getBrowseCharts("songs,albums,playlists,music-videos", 20),
      api.getGenres().catch(() => ({ data: [] })),
    ])
      .then(([charts, genresResp]) => {
        if (!active) return;
        setSongs(charts.results?.songs?.[0]?.data || []);
        setAlbums(charts.results?.albums?.[0]?.data || []);
        setPlaylists(charts.results?.playlists?.[0]?.data || []);
        setVideos(charts.results?.["music-videos"]?.[0]?.data || []);
        setGenres(genresResp.data || []);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  return (
    <div className="space-y-10 pb-28">
      <div>
        <span className="inline-flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] px-3 py-1 text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-600 dark:text-zinc-300">
          <Fire weight="fill" className="h-3 w-3 text-accent" />
          Editorial & Charts
        </span>
        <h1 className="mt-2 font-display text-3xl font-bold tracking-tight">Browse</h1>
      </div>

      {loading ? (
        <div className="grid grid-cols-2 md:grid-cols-5 gap-4">
          {Array.from({ length: 10 }).map((_, i) => (
            <div
              key={i}
              className="aspect-square rounded-3xl bg-black/5 dark:bg-white/[0.04] animate-pulse"
            />
          ))}
        </div>
      ) : (
        <>
          {playlists.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Top Playlists</h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                {playlists.slice(0, 12).map((p) => (
                  <ResourceCard key={p.id} item={p} />
                ))}
              </div>
            </section>
          )}

          {albums.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Top Albums</h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
                {albums.slice(0, 12).map((a) => (
                  <ResourceCard key={a.id} item={a} />
                ))}
              </div>
            </section>
          )}

          {songs.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Top Songs</h2>
              <TrackTable tracks={songs.map(resourceToQueueTrack)} heightClass="h-[420px]" />
            </section>
          )}

          {videos.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Top Music Videos</h2>
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 gap-4">
                {videos.slice(0, 10).map((v) => (
                  <ResourceCard key={v.id} item={v} />
                ))}
              </div>
            </section>
          )}

          {genres.length > 0 && (
            <section className="space-y-4">
              <h2 className="font-display text-xl font-bold tracking-tight">Moods & Genres</h2>
              <div className="flex flex-wrap gap-2">
                {genres.slice(0, 28).map((g) => (
                  <span
                    key={g.id}
                    className="rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.05] px-4 py-1.5 text-xs font-medium"
                  >
                    {g.attributes?.name}
                  </span>
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
}
