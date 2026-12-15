import { useEffect, useState } from "react";
import { Play } from "@phosphor-icons/react";
import { api, formatArtworkUrl, resourceToQueueTrack } from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { usePlaybackStore } from "../stores/playbackStore";
import { ArtworkMedia } from "../components/ArtworkMedia";

export function RadioPage() {
  const [stations, setStations] = useState<AppleResource[]>([]);
  const [loading, setLoading] = useState(true);
  const playSingle = usePlaybackStore((s) => s.playSingle);

  useEffect(() => {
    api
      .getLiveRadioStations()
      .then((res) => setStations(res.data || []))
      .catch(() => {})
      .finally(() => setLoading(false));
  }, []);

  return (
    <div className="space-y-8 pb-28">
      <h1 className="font-display text-3xl font-bold tracking-tight">Radio</h1>

      {loading ? (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
          {Array.from({ length: 6 }).map((_, i) => (
            <div
              key={i}
              className="h-44 rounded-3xl bg-black/5 dark:bg-white/[0.04] animate-pulse"
            />
          ))}
        </div>
      ) : stations.length === 0 ? (
        <div className="rounded-3xl border border-black/10 dark:border-white/10 p-10 text-center text-sm text-zinc-500">
          No live radio stations returned for this storefront.
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
          {stations.map((st) => {
            const art = formatArtworkUrl(st.attributes?.artwork?.url, 500);
            const notes = st.attributes?.editorialNotes?.short || "";
            return (
              <div
                key={st.id}
                onClick={() => playSingle(resourceToQueueTrack(st))}
                className="group cursor-pointer rounded-2xl border border-black/[0.07] dark:border-white/[0.08] bg-white/70 dark:bg-white/[0.03] flex items-center gap-4 p-4 transition-all duration-300 ease-spring hover:-translate-y-0.5 hover:bg-white/90 dark:hover:bg-white/[0.06]"
              >
                <div className="relative h-24 w-24 shrink-0 overflow-hidden rounded-xl">
                  <ArtworkMedia
                    src={art}
                    alt={st.attributes?.name || "Station"}
                    className="h-full w-full"
                  />
                  <div className="absolute inset-0 flex items-center justify-center bg-black/30 opacity-0 group-hover:opacity-100 transition-opacity">
                    <Play weight="fill" className="h-7 w-7 text-white" />
                  </div>
                </div>
                <div className="min-w-0 flex-1 space-y-1">
                  <span className="inline-block rounded-full bg-accent/15 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider text-accent">
                    Live
                  </span>
                  <h3 className="truncate font-display text-base font-bold">
                    {st.attributes?.name}
                  </h3>
                  {notes && (
                    <p className="line-clamp-2 text-xs text-zinc-500 dark:text-zinc-400">
                      {notes}
                    </p>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
