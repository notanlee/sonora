import { useEffect, useMemo, useState } from "react";
import { useNavigate, useParams } from "react-router-dom";
import { ArrowsClockwise, MagnifyingGlass, Plus, SignIn } from "@phosphor-icons/react";
import { api, cachedTrackToQueueTrack } from "../lib/tauri";
import type { CachedTrack } from "../types/apple";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { useUiStore } from "../stores/uiStore";
import { ResourceCard } from "../components/ResourceCard";
import { TrackTable } from "../components/TrackTable";

export function LibraryPage() {
  const { section = "recent" } = useParams();
  const navigate = useNavigate();
  const { status } = useAuthStore();
  const { tracks, albums, artists, playlists, musicVideos, syncing, syncFromApple } =
    useLibraryStore();
  const { setLoginModalOpen, openPlaylistModal } = useUiStore();

  const [filterText, setFilterText] = useState("");
  const [fuzzyResults, setFuzzyResults] = useState<CachedTrack[] | null>(null);
  const [albumSort, setAlbumSort] = useState<"name" | "artist">("name");
  const [selectedArtistName, setSelectedArtistName] = useState<string | null>(null);

  useEffect(() => {
    if (section !== "songs") return;
    const q = filterText.trim();
    if (!q) {
      setFuzzyResults(null);
      return;
    }
    const timer = window.setTimeout(() => {
      api
        .fuzzySearchLibraryTracks(q, 500)
        .then(setFuzzyResults)
        .catch(() => {});
    }, 150);
    return () => window.clearTimeout(timer);
  }, [filterText, section]);

  const songList = useMemo(() => {
    const source = fuzzyResults ?? tracks;
    return source.map(cachedTrackToQueueTrack);
  }, [fuzzyResults, tracks]);

  const sortedAlbums = useMemo(() => {
    const list = [...albums];
    list.sort((a, b) => {
      const ka =
        albumSort === "artist" ? a.attributes?.artistName || "" : a.attributes?.name || "";
      const kb =
        albumSort === "artist" ? b.attributes?.artistName || "" : b.attributes?.name || "";
      return ka.localeCompare(kb);
    });
    return list;
  }, [albums, albumSort]);

  const genresMap = useMemo(() => {
    const map = new Map<string, number>();
    for (const t of tracks) {
      const g = t.genre || "Other";
      map.set(g, (map.get(g) || 0) + 1);
    }
    return Array.from(map.entries()).sort((a, b) => b[1] - a[1]);
  }, [tracks]);

  const artistNames = useMemo(() => {
    if (artists.length > 0) {
      return artists.map((a) => ({
        id: a.id,
        name: a.attributes?.name || "Unknown Artist",
      }));
    }
    const set = new Set<string>();
    tracks.forEach((t) => set.add(t.artistName));
    return Array.from(set)
      .sort()
      .map((name) => ({ id: name, name }));
  }, [artists, tracks]);

  const artistTracks = useMemo(() => {
    const active = selectedArtistName || artistNames[0]?.name;
    if (!active) return [];
    return tracks
      .filter((t) => t.artistName.toLowerCase() === active.toLowerCase())
      .map(cachedTrackToQueueTrack);
  }, [selectedArtistName, artistNames, tracks]);

  if (!status.isSignedIn && tracks.length === 0) {
    return (
      <div className="max-w-xl mx-auto mt-16 rounded-2xl border border-black/[0.07] dark:border-white/[0.08] bg-white/70 dark:bg-white/[0.03] p-8 text-center space-y-4">
        <h1 className="font-display text-2xl font-bold">Your Library</h1>
        <p className="text-xs text-zinc-500 dark:text-zinc-400">
          Sign in with your Apple ID to sync your songs, albums, artists, and playlists into
          Sonora’s high-speed local SQLite cache.
        </p>
        <button
          type="button"
          onClick={() => setLoginModalOpen(true)}
          className="inline-flex items-center gap-2 rounded-full bg-accent px-6 py-2.5 text-xs font-semibold text-white"
        >
          <SignIn weight="light" className="h-4 w-4" />
          <span>Sign In with Apple ID</span>
        </button>
      </div>
    );
  }

  return (
    <div className="space-y-6 pb-28">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
            Library Cache ({tracks.length.toLocaleString()} songs)
          </p>
          <h1 className="font-display text-3xl font-bold tracking-tight capitalize">
            {section === "recent" ? "Recently Added" : section}
          </h1>
        </div>

        <div className="flex items-center gap-2">
          {section === "playlists" && (
            <button
              type="button"
              onClick={() => openPlaylistModal([])}
              className="flex items-center gap-1.5 rounded-full bg-accent px-4 py-2 text-xs font-semibold text-white"
            >
              <Plus weight="bold" className="h-3.5 w-3.5" />
              <span>New Playlist</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => syncFromApple()}
            disabled={syncing}
            className="flex items-center gap-2 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] px-4 py-2 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10"
          >
            <ArrowsClockwise weight="light" className={`h-4 w-4 ${syncing ? "animate-spin" : ""}`} />
            <span>{syncing ? "Syncing…" : "Sync Library"}</span>
          </button>
        </div>
      </div>

      {section === "recent" && (
        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
          {albums.slice(0, 24).map((a) => (
            <ResourceCard key={a.id} item={a} />
          ))}
        </div>
      )}

      {section === "albums" && (
        <div className="space-y-4">
          <div className="flex items-center gap-2 text-xs">
            <span className="text-zinc-500">Sort by:</span>
            <button
              type="button"
              onClick={() => setAlbumSort("name")}
              className={`rounded-full px-3 py-1 ${
                albumSort === "name" ? "bg-accent text-white" : "bg-black/5 dark:bg-white/10"
              }`}
            >
              Title
            </button>
            <button
              type="button"
              onClick={() => setAlbumSort("artist")}
              className={`rounded-full px-3 py-1 ${
                albumSort === "artist" ? "bg-accent text-white" : "bg-black/5 dark:bg-white/10"
              }`}
            >
              Artist
            </button>
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
            {sortedAlbums.map((a) => (
              <ResourceCard key={a.id} item={a} />
            ))}
          </div>
        </div>
      )}

      {section === "songs" && (
        <div className="space-y-4">
          <div className="flex items-center gap-2.5 rounded-2xl border border-black/10 dark:border-white/10 bg-white/70 dark:bg-white/[0.05] px-4 py-2.5 max-w-md">
            <MagnifyingGlass weight="light" className="h-4 w-4 text-zinc-500" />
            <input
              type="search"
              value={filterText}
              onChange={(e) => setFilterText(e.target.value)}
              placeholder="Instant Rust fuzzy filter across songs…"
              aria-label="Filter library songs"
              className="w-full bg-transparent text-xs focus:outline-none"
            />
          </div>
          <TrackTable tracks={songList} />
        </div>
      )}

      {section === "artists" && (
        <div className="grid grid-cols-1 md:grid-cols-12 gap-5 h-[calc(100vh-260px)]">
          <div className="md:col-span-4 overflow-y-auto rounded-2xl border border-black/5 dark:border-white/10 bg-white/40 dark:bg-white/[0.02] p-2 space-y-1">
            {artistNames.map((a) => {
              const active = (selectedArtistName || artistNames[0]?.name) === a.name;
              return (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => setSelectedArtistName(a.name)}
                  className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-xs font-medium ${
                    active
                      ? "bg-accent text-white"
                      : "hover:bg-black/5 dark:hover:bg-white/[0.06]"
                  }`}
                >
                  <span className="truncate">{a.name}</span>
                </button>
              );
            })}
          </div>
          <div className="md:col-span-8">
            <TrackTable tracks={artistTracks} heightClass="h-[calc(100vh-260px)]" />
          </div>
        </div>
      )}

      {section === "playlists" && (
        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4">
          {playlists.map((p) => (
            <ResourceCard key={p.id} item={p} />
          ))}
        </div>
      )}

      {section === "genres" && (
        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-3">
          {genresMap.map(([genre, count]) => (
            <button
              key={genre}
              type="button"
              onClick={() => {
                setFilterText(genre);
                navigate("/library/songs");
              }}
              className="rounded-2xl border border-black/[0.07] dark:border-white/[0.08] bg-white/70 dark:bg-white/[0.03] p-4 text-left transition-colors hover:bg-white/90 dark:hover:bg-white/[0.06] hover:border-black/15 dark:hover:border-white/15"
            >
              <p className="font-display text-sm font-bold">{genre}</p>
              <p className="text-xs text-zinc-500">{count} tracks</p>
            </button>
          ))}
        </div>
      )}

      {section === "videos" && (
        <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-4">
          {musicVideos.length === 0 ? (
            <p className="col-span-full text-sm text-zinc-500">
              No music videos in your library yet.
            </p>
          ) : (
            musicVideos.map((v) => <ResourceCard key={v.id} item={v} />)
          )}
        </div>
      )}
    </div>
  );
}
