import { useEffect, useState } from "react";
import { useParams, useSearchParams } from "react-router-dom";
import { Play } from "@phosphor-icons/react";
import { api, extractArtistHeroMedia, resourceToQueueTrack } from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { usePlaybackStore } from "../stores/playbackStore";
import { ArtworkMedia } from "../components/ArtworkMedia";
import { TrackTable } from "../components/TrackTable";
import { ResourceCard } from "../components/ResourceCard";

export function ArtistPage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  const isLib = params.get("lib") === "1";

  const [artist, setArtist] = useState<AppleResource | null>(null);
  const [loading, setLoading] = useState(true);
  const [logoFailed, setLogoFailed] = useState(false);
  const playTracks = usePlaybackStore((s) => s.playTracks);

  useEffect(() => {
    if (!id) return;
    setLoading(true);
    setLogoFailed(false);
    api
      .getArtistDetails(id, isLib)
      .then(setArtist)
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [id, isLib]);

  if (loading) {
    return <div className="py-16 text-center text-sm text-zinc-500">Loading artist…</div>;
  }

  if (!artist) {
    return <div className="py-16 text-center text-sm text-zinc-500">Artist not found.</div>;
  }

  const attrs = artist.attributes || {};
  const hero = extractArtistHeroMedia(artist);
  const heroObjectPosition = hero.isWideBanner ? "50% 0%" : "50% 4%";
  const hasBannerVideo = Boolean(hero.videoUrl);
  const genresText = attrs.genreNames?.slice(0, 2).join(" • ");
  const topSongs = (artist.views?.["top-songs"]?.data || []).map(resourceToQueueTrack);
  const albums =
    artist.views?.["full-albums"]?.data || artist.relationships?.albums?.data || [];
  const singles = artist.views?.["singles"]?.data || [];
  const playlists = artist.views?.["playlists"]?.data || [];
  const similar = artist.views?.["similar-artists"]?.data || [];

  const artistTitleNode =
    hero.logoUrl && !logoFailed ? (
      <img
        src={hero.logoUrl}
        alt={attrs.name || "Artist"}
        onError={() => setLogoFailed(true)}
        className={`max-h-24 sm:max-h-28 max-w-[360px] sm:max-w-[440px] w-auto object-contain drop-shadow-[0_6px_24px_rgba(0,0,0,0.75)] ${
          hero.invertLogo ? "brightness-0 invert" : ""
        }`}
      />
    ) : (
      <h1 className="font-display text-3xl sm:text-5xl md:text-6xl font-extrabold tracking-tight drop-shadow-lg">
        {attrs.name}
      </h1>
    );

  const playButtonNode =
    topSongs.length > 0 ? (
      <button
        type="button"
        aria-label={`Play ${attrs.name || "Artist"} top songs`}
        onClick={() => playTracks(topSongs, 0)}
        className={
          hasBannerVideo
            ? "flex h-12 w-12 shrink-0 items-center justify-center rounded-full bg-white/20 backdrop-blur-md border border-white/25 text-white shadow-xl transition-transform hover:scale-105 hover:bg-accent active:scale-95"
            : "flex h-12 w-12 shrink-0 items-center justify-center rounded-full bg-accent text-white shadow-lg transition-transform hover:scale-105 active:scale-95"
        }
      >
        <Play weight="fill" className="h-5 w-5 translate-x-[1px]" />
      </button>
    ) : null;

  return (
    <div className="space-y-10 pb-28">
      {hasBannerVideo ? (
        <div className="bezel-shell overflow-hidden shadow-2xl">
          <div className="relative flex min-h-[380px] sm:min-h-[430px] lg:min-h-[480px] flex-col justify-end overflow-hidden rounded-[calc(1.5rem-0.375rem)] bg-zinc-900 px-6 py-7 sm:px-8 sm:py-8 text-white">
            <div className="pointer-events-none absolute inset-0">
              <ArtworkMedia
                src={hero.imageUrl}
                videoUrl={hero.videoUrl}
                alt={attrs.name || "Artist"}
                className="h-full w-full"
                objectPosition={heroObjectPosition}
                roundedClass="rounded-none"
              />
              <div className="absolute inset-0 bg-gradient-to-t from-black/85 via-black/25 to-transparent" />
            </div>

            <div className="relative z-10 flex flex-col sm:flex-row items-center sm:items-end justify-between gap-4 text-center sm:text-left">
              <div className="flex flex-col items-center sm:items-start gap-2 min-w-0">
                {artistTitleNode}
                {genresText && (
                  <p className="text-xs font-medium uppercase tracking-[0.16em] text-white/75">
                    {genresText}
                  </p>
                )}
              </div>
              {playButtonNode}
            </div>
          </div>
        </div>
      ) : (
        <div
          data-testid="artist-profile-header"
          className="flex flex-col sm:flex-row items-center sm:items-end gap-5 sm:gap-6 pt-2 text-center sm:text-left"
        >
          <ArtworkMedia
            src={hero.avatarUrl || hero.imageUrl}
            alt={`${attrs.name || "Artist"} avatar`}
            className="h-24 w-24 sm:h-32 sm:w-32 shrink-0 ring-1 ring-black/10 dark:ring-white/15 shadow-lg"
            objectPosition="50% 4%"
            roundedClass="rounded-full"
          />
          <div className="flex flex-1 flex-col sm:flex-row items-center sm:items-end justify-between gap-4 min-w-0">
            <div className="flex flex-col items-center sm:items-start gap-2 min-w-0">
              {hero.logoUrl && !logoFailed ? (
                <h1 className="flex items-center">
                  <span className="sr-only">{attrs.name}</span>
                  <img
                    src={hero.logoUrl}
                    alt={`${attrs.name || "Artist"} logo`}
                    aria-hidden="true"
                    onError={() => setLogoFailed(true)}
                    className={`max-h-16 sm:max-h-20 max-w-[300px] sm:max-w-[380px] w-auto object-contain ${
                      hero.isWhiteLogo
                        ? "brightness-0 dark:brightness-100 dark:drop-shadow-[0_4px_16px_rgba(0,0,0,0.45)]"
                        : hero.invertLogo
                          ? "dark:brightness-0 dark:invert"
                          : "drop-shadow-[0_2px_10px_rgba(0,0,0,0.2)]"
                    }`}
                  />
                </h1>
              ) : (
                <h1 className="font-display text-3xl sm:text-4xl font-extrabold tracking-tight text-zinc-900 dark:text-white">
                  {attrs.name}
                </h1>
              )}
              {genresText && (
                <span className="inline-flex items-center rounded-full border border-black/10 dark:border-white/15 bg-black/[0.04] dark:bg-white/[0.06] px-3 py-0.5 text-[11px] font-medium tracking-wide text-zinc-600 dark:text-zinc-300">
                  {genresText}
                </span>
              )}
            </div>
            {playButtonNode}
          </div>
        </div>
      )}

      {topSongs.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Top Songs</h2>
          <TrackTable tracks={topSongs.slice(0, 15)} heightClass="h-[340px]" />
        </section>
      )}

      {albums.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Albums</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {albums.slice(0, 12).map((a) => (
              <ResourceCard key={a.id} item={a} />
            ))}
          </div>
        </section>
      )}

      {singles.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Singles & EPs</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {singles.slice(0, 12).map((s) => (
              <ResourceCard key={s.id} item={s} />
            ))}
          </div>
        </section>
      )}

      {playlists.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Playlists</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {playlists.slice(0, 6).map((p) => (
              <ResourceCard key={p.id} item={p} />
            ))}
          </div>
        </section>
      )}

      {similar.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Similar Artists</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {similar.slice(0, 6).map((s) => (
              <ResourceCard key={s.id} item={s} />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
