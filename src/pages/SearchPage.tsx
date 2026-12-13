import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { MagnifyingGlass, ClockCounterClockwise, Trash } from "@phosphor-icons/react";
import { api, resourceToQueueTrack } from "../lib/tauri";
import type { AppleResource } from "../types/apple";
import { ResourceCard } from "../components/ResourceCard";
import { TrackTable } from "../components/TrackTable";

const BROWSE_CATEGORIES = [
  { label: "Pop", gradient: "from-rose-500 to-pink-600" },
  { label: "Hip-Hop / Rap", gradient: "from-amber-500 to-orange-600" },
  { label: "V-Pop", gradient: "from-red-500 to-rose-700" },
  { label: "R&B / Soul", gradient: "from-violet-500 to-purple-700" },
  { label: "Indie", gradient: "from-emerald-500 to-teal-700" },
  { label: "Electronic", gradient: "from-sky-500 to-blue-700" },
  { label: "Chill", gradient: "from-cyan-500 to-indigo-600" },
  { label: "K-Pop", gradient: "from-fuchsia-500 to-pink-700" },
  { label: "Lo-Fi", gradient: "from-slate-600 to-zinc-800" },
  { label: "Rock", gradient: "from-red-600 to-zinc-900" },
];

export function SearchPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const initialQ = searchParams.get("q") || "";
  const [query, setQuery] = useState(initialQ);
  const [scope, setScope] = useState<"catalog" | "library">("catalog");
  const [hints, setHints] = useState<string[]>([]);
  const [recent, setRecent] = useState<string[]>([]);
  const [results, setResults] = useState<Record<string, AppleResource[]>>({});
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    api.getRecentSearches().then(setRecent).catch(() => {});
  }, []);

  useEffect(() => {
    const q = searchParams.get("q") || "";
    if (q !== query) setQuery(q);
  }, [searchParams]);

  // 200ms debounced instant search hints
  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed || scope !== "catalog") {
      setHints([]);
      return;
    }
    const timer = window.setTimeout(() => {
      api.getSearchHints(trimmed).then(setHints).catch(() => {});
    }, 200);
    return () => window.clearTimeout(timer);
  }, [query, scope]);

  const executeSearch = async (term: string, targetScope = scope) => {
    const clean = term.trim();
    if (!clean) return;
    setLoading(true);
    setHints([]);
    setSearchParams({ q: clean });
    try {
      const resp =
        targetScope === "catalog"
          ? await api.searchCatalog(clean)
          : await api.searchLibrary(clean);
      const mapped: Record<string, AppleResource[]> = {};
      for (const [k, v] of Object.entries(resp.results || {})) {
        mapped[k] = v.data || [];
      }
      setResults(mapped);
      api.getRecentSearches().then(setRecent).catch(() => {});
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialQ.trim()) {
      executeSearch(initialQ);
    }
  }, []);

  const songs = results.songs || results["library-songs"] || [];
  const albums = results.albums || results["library-albums"] || [];
  const artists = results.artists || results["library-artists"] || [];
  const playlists = results.playlists || results["library-playlists"] || [];
  const stations = results.stations || [];

  return (
    <div className="space-y-8 pb-28">
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4">
        <h1 className="font-display text-3xl font-bold tracking-tight">Search</h1>

        <div className="flex items-center gap-1 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] p-1 text-xs font-semibold">
          <button
            type="button"
            onClick={() => {
              setScope("catalog");
              if (query.trim()) executeSearch(query, "catalog");
            }}
            className={`rounded-full px-4 py-1.5 transition-colors ${
              scope === "catalog" ? "bg-accent text-white" : "text-zinc-500"
            }`}
          >
            Apple Music
          </button>
          <button
            type="button"
            onClick={() => {
              setScope("library");
              if (query.trim()) executeSearch(query, "library");
            }}
            className={`rounded-full px-4 py-1.5 transition-colors ${
              scope === "library" ? "bg-accent text-white" : "text-zinc-500"
            }`}
          >
            Your Library
          </button>
        </div>
      </div>

      {/* Search Bar + Hints */}
      <div className="relative">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            executeSearch(query);
          }}
          className="flex items-center gap-3 rounded-2xl border border-black/10 dark:border-white/10 bg-white/75 dark:bg-white/[0.06] px-4 py-3 shadow-sm focus-within:ring-2 focus-within:ring-accent/50"
        >
          <MagnifyingGlass weight="light" className="h-5 w-5 text-zinc-500" />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Artists, songs, albums, playlists…"
            aria-label="Search music"
            className="w-full bg-transparent text-sm focus:outline-none"
          />
        </form>

        {hints.length > 0 && (
          <div className="mt-2 flex flex-wrap gap-2">
            {hints.map((h) => (
              <button
                key={h}
                type="button"
                onClick={() => {
                  setQuery(h);
                  executeSearch(h);
                }}
                className="rounded-full border border-black/10 dark:border-white/10 bg-white/70 dark:bg-white/[0.06] px-3 py-1 text-xs hover:border-accent hover:text-accent"
              >
                {h}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Recent Searches */}
      {Object.keys(results).length === 0 && recent.length > 0 && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="flex items-center gap-2 text-xs font-semibold uppercase tracking-widest text-zinc-500">
              <ClockCounterClockwise weight="light" className="h-4 w-4" />
              Recent Searches
            </h2>
            <button
              type="button"
              onClick={() => api.clearRecentSearches().then(() => setRecent([]))}
              className="flex items-center gap-1 text-xs text-zinc-500 hover:text-rose-500"
            >
              <Trash weight="light" className="h-3.5 w-3.5" />
              Clear
            </button>
          </div>
          <div className="flex flex-wrap gap-2">
            {recent.map((term) => (
              <button
                key={term}
                type="button"
                onClick={() => {
                  setQuery(term);
                  executeSearch(term);
                }}
                className="rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.05] px-4 py-1.5 text-xs font-medium hover:border-accent"
              >
                {term}
              </button>
            ))}
          </div>
        </section>
      )}

      {/* Browse Category Grid when idle */}
      {Object.keys(results).length === 0 && !loading && (
        <section className="space-y-3">
          <h2 className="text-xs font-semibold uppercase tracking-widest text-zinc-500">
            Browse Categories
          </h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 gap-3">
            {BROWSE_CATEGORIES.map((cat) => (
              <button
                key={cat.label}
                type="button"
                onClick={() => {
                  setScope("catalog");
                  setQuery(cat.label);
                  executeSearch(cat.label, "catalog");
                }}
                className={`group relative h-24 overflow-hidden rounded-2xl bg-gradient-to-br ${cat.gradient} p-4 text-left text-white shadow-md transition-transform duration-300 ease-spring hover:-translate-y-0.5 active:scale-[0.98]`}
              >
                <span className="font-display text-sm font-bold tracking-tight">
                  {cat.label}
                </span>
              </button>
            ))}
          </div>
        </section>
      )}

      {loading && (
        <div className="py-12 text-center text-sm text-zinc-500">Searching Apple Music…</div>
      )}

      {!loading && songs.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Songs</h2>
          <TrackTable tracks={songs.map(resourceToQueueTrack)} heightClass="h-[360px]" />
        </section>
      )}

      {!loading && albums.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Albums</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {albums.slice(0, 12).map((a) => (
              <ResourceCard key={a.id} item={a} />
            ))}
          </div>
        </section>
      )}

      {!loading && artists.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Artists</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {artists.slice(0, 12).map((a) => (
              <ResourceCard key={a.id} item={a} />
            ))}
          </div>
        </section>
      )}

      {!loading && playlists.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Playlists</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {playlists.slice(0, 12).map((p) => (
              <ResourceCard key={p.id} item={p} />
            ))}
          </div>
        </section>
      )}

      {!loading && stations.length > 0 && (
        <section className="space-y-3">
          <h2 className="font-display text-xl font-bold">Stations</h2>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6 gap-4">
            {stations.slice(0, 6).map((s) => (
              <ResourceCard key={s.id} item={s} />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
