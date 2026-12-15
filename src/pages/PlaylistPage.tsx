import { useEffect, useMemo, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import {
  Play,
  MagnifyingGlass,
  Shuffle,
  PencilSimple,
  Plus,
  Trash,
  Camera,
  X,
  ArrowsClockwise,
} from "@phosphor-icons/react";
import {
  api,
  cachedTrackToQueueTrack,
  extractAnimatedVideoUrl,
  formatArtworkUrl,
  resourceToQueueTrack,
} from "../lib/tauri";
import type { AppleResource, QueueTrack } from "../types/apple";
import { usePlaybackStore } from "../stores/playbackStore";
import { useLibraryStore } from "../stores/libraryStore";
import { useUiStore } from "../stores/uiStore";
import { ArtworkMedia } from "../components/ArtworkMedia";
import { TrackTable } from "../components/TrackTable";

function mergePlaylistState(
  prev: AppleResource | null,
  next: AppleResource
): AppleResource {
  if (!prev || prev.id !== next.id || !prev.relationships?.tracks) {
    return next;
  }
  const nextTracks = next.relationships?.tracks;
  const prevTracks = prev.relationships.tracks;
  const shouldPreservePrev =
    !nextTracks ||
    (Boolean(nextTracks.next) &&
      !prevTracks.next &&
      (prevTracks.data?.length ?? 0) > (nextTracks.data?.length ?? 0));
  if (!shouldPreservePrev) {
    return next;
  }
  return {
    ...next,
    relationships: {
      ...(next.relationships || {}),
      tracks: prevTracks,
    },
  };
}

export function PlaylistPage() {
  const { id = "" } = useParams();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const isLib = params.get("lib") === "1";

  const [playlist, setPlaylist] = useState<AppleResource | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [filter, setFilter] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [syncingCloud, setSyncingCloud] = useState(false);

  // Add Songs picker state
  const [isAddSongsOpen, setIsAddSongsOpen] = useState(false);
  const [songQuery, setSongQuery] = useState("");
  const [catalogHits, setCatalogHits] = useState<QueueTrack[]>([]);
  const [searchingCatalog, setSearchingCatalog] = useState(false);
  const [addingTrackId, setAddingTrackId] = useState<string | null>(null);

  const { playTracks, playShuffled } = usePlaybackStore();
  const {
    tracks: libraryTracks,
    playlists: storePlaylists,
    activePlaylist,
    setActivePlaylist,
    upsertLoadedPlaylist,
    deletePlaylist,
    addTracksToPlaylist,
    removeTrackFromPlaylist,
    reorderPlaylistTracks,
    syncPlaylistWithCloud,
  } = useLibraryStore();
  const { openEditPlaylistModal, addToast } = useUiStore();

  useEffect(() => {
    if (!id) return;
    let cancelled = false;
    const cached = useLibraryStore.getState().playlists.find((p) => p.id === id);
    const hasCachedTracks = (cached?.relationships?.tracks?.data?.length ?? 0) > 0;

    if (cached && hasCachedTracks) {
      setPlaylist(cached);
      setActivePlaylist(cached);
      setLoading(false);
      setRefreshing(true);
    } else {
      setPlaylist(null);
      setActivePlaylist(null);
      setLoading(true);
      setRefreshing(false);
    }

    setFilter("");
    setConfirmDelete(false);
    setIsAddSongsOpen(false);
    setSongQuery("");
    setCatalogHits([]);

    api
      .getPlaylistDetails(id, isLib)
      .then((res) => {
        if (cancelled) return;
        if (
          isLib ||
          res.type === "library-playlists" ||
          res.id.startsWith("p.") ||
          res.id.startsWith("local-pl-")
        ) {
          upsertLoadedPlaylist(res);
        }
        setPlaylist(res);
        setActivePlaylist(res);
      })
      .catch((err) => {
        if (cancelled) return;
        if (hasCachedTracks) {
          addToast({
            type: "info",
            title: "Could not refresh full playlist from Apple Music",
            detail: String(err),
          });
        } else {
          addToast({
            type: "error",
            title: "Failed to load playlist",
            detail: String(err),
          });
          setPlaylist(null);
          setActivePlaylist(null);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
          setRefreshing(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [id, isLib, setActivePlaylist, upsertLoadedPlaylist, addToast]);

  // Keep PlaylistPage in sync with store updates (e.g. edits from PlaylistModal or ContextMenu)
  const storeMatch = useMemo(
    () => storePlaylists.find((p) => p.id === id) || null,
    [storePlaylists, id]
  );

  useEffect(() => {
    const candidate =
      activePlaylist?.id === id ? activePlaylist : storeMatch;
    if (!candidate) return;
    setPlaylist((prev) => {
      if (!prev || prev.id !== id) return candidate;
      const merged = mergePlaylistState(prev, candidate);
      return merged === prev ? prev : merged;
    });
  }, [id, storeMatch, activePlaylist]);

  // Debounced catalog search for Add Songs picker
  useEffect(() => {
    if (!isAddSongsOpen) return;
    const q = songQuery.trim();
    if (q.length < 2) {
      setCatalogHits([]);
      setSearchingCatalog(false);
      return;
    }

    let cancelled = false;
    setSearchingCatalog(true);
    const timer = window.setTimeout(() => {
      api
        .searchCatalog(q, "songs", 15)
        .then((res) => {
          if (cancelled) return;
          const items = (res.results?.songs?.data || []).map(resourceToQueueTrack);
          setCatalogHits(items);
        })
        .catch(() => {
          if (!cancelled) setCatalogHits([]);
        })
        .finally(() => {
          if (!cancelled) setSearchingCatalog(false);
        });
    }, 220);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [isAddSongsOpen, songQuery]);

  const pickerResults = useMemo(() => {
    const q = songQuery.trim().toLowerCase();
    const localMatches = (
      q
        ? libraryTracks.filter(
            (t) =>
              t.name.toLowerCase().includes(q) ||
              t.artistName.toLowerCase().includes(q) ||
              t.albumName.toLowerCase().includes(q)
          )
        : libraryTracks.slice(0, 12)
    )
      .slice(0, 15)
      .map(cachedTrackToQueueTrack);

    const seen = new Set<string>();
    const combined: QueueTrack[] = [];
    for (const item of [...localMatches, ...catalogHits]) {
      const key = item.catalogId || item.id;
      if (seen.has(key)) continue;
      seen.add(key);
      combined.push(item);
    }
    return combined;
  }, [libraryTracks, catalogHits, songQuery]);

  const allTracks = useMemo(
    () => (playlist?.relationships?.tracks?.data || []).map(resourceToQueueTrack),
    [playlist]
  );

  const filteredEntries = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const entries = allTracks.map((track, rawIndex) => ({ track, rawIndex }));
    if (!q) return entries;
    return entries.filter(
      ({ track }) =>
        track.title.toLowerCase().includes(q) ||
        track.artist.toLowerCase().includes(q) ||
        track.album.toLowerCase().includes(q)
    );
  }, [allTracks, filter]);

  const tracks = useMemo(
    () => filteredEntries.map((entry) => entry.track),
    [filteredEntries]
  );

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
  const isEditablePlaylist = Boolean(
    playlist &&
      (isLib ||
        playlist.id.startsWith("p.") ||
        playlist.id.startsWith("local-pl-") ||
        playlist.type === "library-playlists")
  );
  const isLocalOnly = Boolean(playlist.meta?.isLocalOnly || playlist.id.startsWith("local-pl-"));
  const hasLocalChanges = Boolean(playlist.meta?.hasLocalChanges);

  const handleOpenEdit = () => {
    openEditPlaylistModal({
      id: playlist.id,
      name: attrs.name || "",
      description: desc,
      artworkUrl: attrs.artwork?.url,
    });
  };

  const handleDeleteConfirm = async () => {
    setDeleting(true);
    try {
      await deletePlaylist(playlist.id);
      navigate("/library/playlists");
    } catch (err) {
      addToast({ type: "error", title: "Failed to delete playlist", detail: String(err) });
      setDeleting(false);
    }
  };

  const handleAddSong = async (track: QueueTrack) => {
    setAddingTrackId(track.id);
    try {
      await addTracksToPlaylist(playlist.id, [track]);
    } catch (err) {
      addToast({ type: "error", title: "Failed to add song", detail: String(err) });
    } finally {
      setAddingTrackId(null);
    }
  };

  const handleSyncCloud = async () => {
    if (syncingCloud) return;
    setSyncingCloud(true);
    try {
      const updated = await syncPlaylistWithCloud(playlist.id);
      setPlaylist(updated);
    } catch (err) {
      addToast({
        type: "error",
        title: "Cloud sync failed",
        detail: String(err),
      });
    } finally {
      setSyncingCloud(false);
    }
  };

  return (
    <div className="space-y-8 pb-28">
      <div className="flex flex-col md:flex-row gap-8 items-start md:items-end">
        <div className="bezel-shell group relative w-52 shrink-0 shadow-2xl">
          <div className="bezel-core relative aspect-square w-full overflow-hidden p-1.5">
            <ArtworkMedia
              src={art}
              videoUrl={videoUrl}
              alt={attrs.name || "Playlist"}
              className="h-full w-full"
            />
            {isEditablePlaylist && (
              <button
                type="button"
                aria-label="Edit playlist cover"
                onClick={handleOpenEdit}
                className="absolute inset-1.5 flex flex-col items-center justify-center gap-1.5 rounded-xl bg-black/55 text-white opacity-0 transition-opacity group-hover:opacity-100 focus:opacity-100"
              >
                <Camera weight="bold" className="h-5 w-5" />
                <span className="text-[11px] font-semibold">Edit Cover</span>
              </button>
            )}
          </div>
        </div>

        <div className="flex-1 space-y-3 min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
              Playlist •{" "}
              {filter.trim()
                ? `${tracks.length} of ${allTracks.length} tracks`
                : `${allTracks.length} tracks`}
            </p>
            {refreshing && (
              <span className="inline-flex items-center gap-1 rounded-full border border-black/10 dark:border-white/15 bg-black/[0.04] dark:bg-white/[0.06] px-2.5 py-0.5 text-[10px] font-medium text-zinc-500 dark:text-zinc-400">
                <ArrowsClockwise weight="bold" className="h-2.5 w-2.5 animate-spin" />
                Refreshing…
              </span>
            )}
            {isLocalOnly ? (
              <span className="inline-flex items-center rounded-full border border-black/10 dark:border-white/15 bg-black/[0.04] dark:bg-white/[0.06] px-2.5 py-0.5 text-[10px] font-semibold text-zinc-600 dark:text-zinc-300">
                Local Sonora
              </span>
            ) : hasLocalChanges ? (
              <>
                <span className="inline-flex items-center rounded-full border border-amber-500/30 bg-amber-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-amber-600 dark:text-amber-300">
                  Local Edits
                </span>
                <button
                  type="button"
                  disabled={syncingCloud}
                  onClick={handleSyncCloud}
                  className="inline-flex items-center gap-1 rounded-full border border-accent/35 bg-accent/10 px-2.5 py-0.5 text-[10px] font-semibold text-accent hover:bg-accent/20 disabled:opacity-50 transition-colors"
                >
                  <ArrowsClockwise
                    weight="bold"
                    className={`h-3 w-3 ${syncingCloud ? "animate-spin" : ""}`}
                  />
                  <span>{syncingCloud ? "Syncing…" : "Sync with Cloud"}</span>
                </button>
              </>
            ) : null}
          </div>

          <h1 className="font-display text-3xl md:text-4xl font-bold tracking-tight">
            {attrs.name}
          </h1>
          {attrs.curatorName && (
            <p className="text-sm font-semibold text-accent">{attrs.curatorName}</p>
          )}
          {desc && (
            <p className="line-clamp-3 text-xs text-zinc-500 dark:text-zinc-400 max-w-2xl whitespace-pre-line">
              {desc}
            </p>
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

            {isEditablePlaylist && (
              <>
                <button
                  type="button"
                  onClick={handleOpenEdit}
                  className="flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] px-4 py-2.5 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <PencilSimple weight="light" className="h-3.5 w-3.5" />
                  <span>Edit</span>
                </button>

                <button
                  type="button"
                  onClick={() => setIsAddSongsOpen((prev) => !prev)}
                  className={`flex items-center gap-1.5 rounded-full border px-4 py-2.5 text-xs font-semibold transition-colors ${
                    isAddSongsOpen
                      ? "border-accent/40 bg-accent/15 text-accent"
                      : "border-black/10 dark:border-white/10 bg-white/60 dark:bg-white/[0.06] hover:bg-black/5 dark:hover:bg-white/10"
                  }`}
                >
                  <Plus weight="bold" className="h-3.5 w-3.5" />
                  <span>Add Songs</span>
                </button>

                {!confirmDelete ? (
                  <button
                    type="button"
                    onClick={() => setConfirmDelete(true)}
                    className="flex items-center gap-1.5 rounded-full border border-rose-500/20 bg-rose-500/10 px-4 py-2.5 text-xs font-semibold text-rose-500 hover:bg-rose-500/15"
                  >
                    <Trash weight="light" className="h-3.5 w-3.5" />
                    <span>Delete</span>
                  </button>
                ) : (
                  <div className="flex items-center gap-2 rounded-full border border-rose-500/30 bg-rose-500/10 px-2 py-1">
                    <button
                      type="button"
                      disabled={deleting}
                      onClick={() => void handleDeleteConfirm()}
                      className="rounded-full bg-rose-500 px-3 py-1.5 text-xs font-semibold text-white hover:bg-rose-600 disabled:opacity-50"
                    >
                      {deleting ? "Deleting…" : "Confirm Delete"}
                    </button>
                    <button
                      type="button"
                      disabled={deleting}
                      onClick={() => setConfirmDelete(false)}
                      className="rounded-full px-3 py-1.5 text-xs font-semibold text-zinc-600 dark:text-zinc-300 hover:bg-black/5 dark:hover:bg-white/10"
                    >
                      Cancel
                    </button>
                  </div>
                )}
              </>
            )}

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

      {isEditablePlaylist && isAddSongsOpen && (
        <section
          aria-label="Add songs to playlist"
          className="rounded-2xl border border-black/10 dark:border-white/10 bg-white/80 dark:bg-zinc-950/80 p-4 space-y-3"
        >
          <div className="flex items-center justify-between gap-3">
            <div className="flex flex-1 items-center gap-2 rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.05] px-3 py-2">
              <MagnifyingGlass weight="light" className="h-4 w-4 text-zinc-500" />
              <input
                type="search"
                value={songQuery}
                onChange={(e) => setSongQuery(e.target.value)}
                placeholder="Search library or Apple Music songs…"
                aria-label="Search songs to add"
                className="w-full bg-transparent text-xs focus:outline-none"
              />
            </div>
            <button
              type="button"
              aria-label="Close song picker"
              onClick={() => setIsAddSongsOpen(false)}
              className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
            >
              <X weight="light" className="h-4 w-4" />
            </button>
          </div>

          {searchingCatalog && (
            <p className="text-[11px] text-zinc-500">Searching Apple Music…</p>
          )}

          {pickerResults.length === 0 ? (
            <p className="py-4 text-center text-xs text-zinc-500">
              {songQuery.trim()
                ? "No matching songs found."
                : "Type to search Apple Music or your library."}
            </p>
          ) : (
            <div className="max-h-60 overflow-y-auto divide-y divide-black/[0.05] dark:divide-white/[0.05]">
              {pickerResults.map((candidate) => (
                <div
                  key={`${candidate.id}-${candidate.catalogId || ""}`}
                  className="flex items-center justify-between gap-3 py-2 px-1"
                >
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                      {candidate.title}
                    </p>
                    <p className="truncate text-[11px] text-zinc-500">
                      {candidate.artist}
                      {candidate.album ? ` • ${candidate.album}` : ""}
                    </p>
                  </div>
                  <button
                    type="button"
                    disabled={addingTrackId === candidate.id}
                    aria-label={`Add ${candidate.title} to playlist`}
                    onClick={() => void handleAddSong(candidate)}
                    className="inline-flex shrink-0 items-center gap-1 rounded-full bg-accent px-3 py-1 text-[11px] font-semibold text-white hover:opacity-90 disabled:opacity-50"
                  >
                    <Plus weight="bold" className="h-3 w-3" />
                    <span>{addingTrackId === candidate.id ? "Adding…" : "Add"}</span>
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      <TrackTable
        tracks={tracks}
        showAlbum
        heightClass="h-[calc(100vh-410px)]"
        canEdit={isEditablePlaylist}
        canReorder={isEditablePlaylist && !filter.trim()}
        onRemoveTrack={
          isEditablePlaylist
            ? (filteredIndex) => {
                const entry = filteredEntries[filteredIndex];
                if (!entry) return;
                void removeTrackFromPlaylist(playlist.id, entry.rawIndex, allTracks);
              }
            : undefined
        }
        onReorderTracks={
          isEditablePlaylist && !filter.trim()
            ? (fromIndex, toIndex) => {
                void reorderPlaylistTracks(playlist.id, fromIndex, toIndex, allTracks);
              }
            : undefined
        }
      />
    </div>
  );
}
