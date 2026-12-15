import { create } from "zustand";
import { api, queueTrackToAppleResource, trackToAppleRef } from "../lib/tauri";
import type {
  AppleResource,
  CachedTrack,
  DeletePlaylistResult,
  QueueTrack,
} from "../types/apple";
import { useUiStore } from "./uiStore";

export interface CreatePlaylistInput {
  name: string;
  description?: string | null;
  seedTracks?: Array<[string, string]>;
  seedTrackPayloads?: QueueTrack[];
  artworkDataUrl?: string | null;
}

function mergePlaylistPreservingTracks(
  incoming: AppleResource,
  existing?: AppleResource | null
): AppleResource {
  const incomingTracks = incoming.relationships?.tracks;
  const existingTracks = existing?.relationships?.tracks;
  if (!existingTracks) {
    return incoming;
  }
  const shouldPreserveExisting =
    !incomingTracks ||
    (Boolean(incomingTracks.next) &&
      !existingTracks.next &&
      (existingTracks.data?.length ?? 0) > (incomingTracks.data?.length ?? 0));
  if (!shouldPreserveExisting) {
    return incoming;
  }
  return {
    ...incoming,
    relationships: {
      ...(incoming.relationships || {}),
      tracks: existingTracks,
    },
  };
}

function upsertPlaylistInList(
  list: AppleResource[],
  incoming: AppleResource
): { nextList: AppleResource[]; merged: AppleResource } {
  const existing = list.find((p) => p.id === incoming.id);
  const merged = mergePlaylistPreservingTracks(incoming, existing);
  if (!existing) {
    return { nextList: [merged, ...list], merged };
  }
  return {
    nextList: list.map((p) => (p.id === incoming.id ? merged : p)),
    merged,
  };
}

interface LibraryState {
  tracks: CachedTrack[];
  albums: AppleResource[];
  artists: AppleResource[];
  playlists: AppleResource[];
  musicVideos: AppleResource[];
  activePlaylist: AppleResource | null;
  syncing: boolean;
  loaded: boolean;

  loadCached: () => Promise<void>;
  syncFromApple: () => Promise<void>;
  setActivePlaylist: (playlist: AppleResource | null) => void;
  upsertLoadedPlaylist: (playlist: AppleResource) => void;
  addPlaylistLocally: (playlist: AppleResource) => void;
  createPlaylist: (input: CreatePlaylistInput) => Promise<AppleResource>;
  updatePlaylistDetails: (
    playlistId: string,
    name: string,
    description: string | null
  ) => Promise<AppleResource>;
  setPlaylistArtwork: (
    playlistId: string,
    artworkDataUrl: string | null
  ) => Promise<AppleResource>;
  deletePlaylist: (playlistId: string) => Promise<DeletePlaylistResult>;
  addTracksToPlaylist: (
    playlistId: string,
    tracks: QueueTrack[]
  ) => Promise<AppleResource>;
  removeTrackFromPlaylist: (
    playlistId: string,
    trackIndex: number,
    currentTracks: QueueTrack[]
  ) => Promise<AppleResource>;
  reorderPlaylistTracks: (
    playlistId: string,
    fromIndex: number,
    toIndex: number,
    currentTracks: QueueTrack[]
  ) => Promise<AppleResource | null>;
  syncPlaylistWithCloud: (playlistId: string) => Promise<AppleResource>;
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  tracks: [],
  albums: [],
  artists: [],
  playlists: [],
  musicVideos: [],
  activePlaylist: null,
  syncing: false,
  loaded: false,

  loadCached: async () => {
    try {
      const [tracks, albums, artists, playlists, musicVideos] = await Promise.all([
        api.getCachedLibraryTracks(),
        api.getCachedLibraryResources("albums"),
        api.getCachedLibraryResources("artists"),
        api.getCachedLibraryResources("playlists"),
        api.getCachedLibraryResources("music-videos"),
      ]);
      set((s) => {
        const activeMatch = s.activePlaylist
          ? playlists.find((p) => p.id === s.activePlaylist?.id)
          : undefined;
        return {
          tracks,
          albums,
          artists,
          playlists,
          musicVideos,
          activePlaylist: activeMatch
            ? mergePlaylistPreservingTracks(activeMatch, s.activePlaylist)
            : s.activePlaylist,
          loaded: true,
        };
      });
    } catch {
      set({ loaded: true });
    }
  },

  syncFromApple: async () => {
    if (get().syncing) return;
    set({ syncing: true });
    try {
      const stats = await api.syncLibrary();
      await get().loadCached();
      useUiStore.getState().addToast({
        type: "success",
        title: "Library synced",
        detail: `${stats.tracks} tracks, ${stats.albums} albums, ${stats.playlists} playlists`,
      });
    } catch (err) {
      useUiStore.getState().addToast({
        type: "error",
        title: "Library sync failed",
        detail: String(err),
      });
    } finally {
      set({ syncing: false });
    }
  },

  setActivePlaylist: (playlist) => set({ activePlaylist: playlist }),

  upsertLoadedPlaylist: (playlist) =>
    set((s) => {
      const existsInList = s.playlists.some((p) => p.id === playlist.id);
      const isLibraryPlaylist =
        playlist.type === "library-playlists" ||
        playlist.id.startsWith("p.") ||
        playlist.id.startsWith("local-pl-");

      if (!existsInList && !isLibraryPlaylist) {
        return {
          activePlaylist:
            s.activePlaylist?.id === playlist.id
              ? mergePlaylistPreservingTracks(playlist, s.activePlaylist)
              : s.activePlaylist,
        };
      }

      const { nextList, merged } = upsertPlaylistInList(s.playlists, playlist);
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlist.id ? merged : s.activePlaylist,
      };
    }),

  addPlaylistLocally: (playlist) =>
    set((s) => ({
      playlists: [playlist, ...s.playlists.filter((p) => p.id !== playlist.id)],
    })),

  createPlaylist: async (input) => {
    const cleanName = input.name.trim();
    const cleanDesc = input.description?.trim() || null;
    const refs: Array<[string, string]> =
      input.seedTracks && input.seedTracks.length > 0
        ? input.seedTracks
        : (input.seedTrackPayloads || []).map(trackToAppleRef);
    const trackResources =
      input.seedTrackPayloads && input.seedTrackPayloads.length > 0
        ? input.seedTrackPayloads.map(queueTrackToAppleResource)
        : undefined;

    const result = await api.createPlaylist(
      cleanName,
      cleanDesc,
      refs,
      input.artworkDataUrl ?? null,
      trackResources
    );

    const hydratedPlaylist =
      !result.playlist.relationships?.tracks && trackResources
        ? {
            ...result.playlist,
            relationships: {
              ...(result.playlist.relationships || {}),
              tracks: { data: trackResources },
            },
          }
        : result.playlist;

    set((s) => {
      const { nextList } = upsertPlaylistInList(s.playlists, hydratedPlaylist);
      return { playlists: nextList };
    });

    const displayName = hydratedPlaylist.attributes?.name || cleanName;
    useUiStore.getState().addToast(
      result.syncedToApple
        ? { type: "success", title: "Playlist created", detail: displayName }
        : {
            type: "info",
            title: "Playlist created locally",
            detail: `${displayName} (saved in Sonora)`,
          }
    );

    return hydratedPlaylist;
  },

  updatePlaylistDetails: async (playlistId, name, description) => {
    const cleanName = name.trim();
    const cleanDesc = description?.trim() || null;
    const result = await api.updatePlaylistDetails(playlistId, cleanName, cleanDesc);

    let finalPlaylist = result.playlist;
    set((s) => {
      const activeExisting =
        s.activePlaylist?.id === playlistId ? s.activePlaylist : undefined;
      const withActiveTracks = mergePlaylistPreservingTracks(
        result.playlist,
        activeExisting
      );
      const { nextList, merged } = upsertPlaylistInList(s.playlists, withActiveTracks);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    useUiStore.getState().addToast(
      result.syncedToApple
        ? { type: "success", title: "Playlist updated", detail: cleanName }
        : {
            type: "info",
            title: "Playlist updated locally",
            detail: `${cleanName} (saved in Sonora)`,
          }
    );

    return finalPlaylist;
  },

  setPlaylistArtwork: async (playlistId, artworkDataUrl) => {
    const result = await api.setPlaylistArtwork(playlistId, artworkDataUrl);

    let finalPlaylist = result.playlist;
    set((s) => {
      const activeExisting =
        s.activePlaylist?.id === playlistId ? s.activePlaylist : undefined;
      const withActiveTracks = mergePlaylistPreservingTracks(
        result.playlist,
        activeExisting
      );
      const { nextList, merged } = upsertPlaylistInList(s.playlists, withActiveTracks);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    useUiStore.getState().addToast({
      type: "success",
      title: artworkDataUrl ? "Playlist cover updated" : "Playlist cover removed",
    });

    return finalPlaylist;
  },

  deletePlaylist: async (playlistId) => {
    const result = await api.deletePlaylist(playlistId);
    set((s) => ({
      playlists: s.playlists.filter((p) => p.id !== playlistId),
      activePlaylist: s.activePlaylist?.id === playlistId ? null : s.activePlaylist,
    }));
    useUiStore.getState().removePinnedPlaylist(playlistId);

    useUiStore.getState().addToast(
      result.syncedToApple
        ? { type: "success", title: "Playlist deleted" }
        : {
            type: "info",
            title: "Playlist deleted locally",
            detail: "Removed from Sonora library",
          }
    );

    return result;
  },

  addTracksToPlaylist: async (playlistId, tracks) => {
    const refs = tracks.map(trackToAppleRef);
    const trackResources = tracks.map(queueTrackToAppleResource);
    const result = await api.addTracksToPlaylist(playlistId, refs, trackResources);

    let finalPlaylist = result.playlist;
    set((s) => {
      const existing =
        (s.activePlaylist?.id === playlistId ? s.activePlaylist : undefined) ||
        s.playlists.find((p) => p.id === playlistId);

      const incomingWithTracks = result.playlist.relationships?.tracks
        ? result.playlist
        : {
            ...result.playlist,
            relationships: {
              ...(result.playlist.relationships || {}),
              tracks: {
                data: [
                  ...(existing?.relationships?.tracks?.data || []),
                  ...trackResources,
                ],
              },
            },
          };

      const { nextList, merged } = upsertPlaylistInList(s.playlists, incomingWithTracks);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    const targetName =
      finalPlaylist.attributes?.name ||
      get().playlists.find((p) => p.id === playlistId)?.attributes?.name ||
      "Playlist";

    useUiStore.getState().addToast(
      result.syncedToApple
        ? {
            type: "success",
            title: `Added to ${targetName}`,
            detail:
              tracks.length === 1
                ? tracks[0].title
                : `${tracks.length} tracks added`,
          }
        : {
            type: "info",
            title: `Added locally to ${targetName}`,
            detail: "Saved in Sonora",
          }
    );

    return finalPlaylist;
  },

  removeTrackFromPlaylist: async (playlistId, trackIndex, currentTracks) => {
    const nextTracks = currentTracks.filter((_, idx) => idx !== trackIndex);
    const refs = nextTracks.map(trackToAppleRef);
    const trackResources = nextTracks.map(queueTrackToAppleResource);
    const result = await api.updatePlaylistTracks(playlistId, refs, trackResources);

    let finalPlaylist = result.playlist;
    const incomingWithTracks = result.playlist.relationships?.tracks
      ? result.playlist
      : {
          ...result.playlist,
          relationships: {
            ...(result.playlist.relationships || {}),
            tracks: { data: trackResources },
          },
        };

    set((s) => {
      const { nextList, merged } = upsertPlaylistInList(s.playlists, incomingWithTracks);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    useUiStore.getState().addToast(
      result.syncedToApple
        ? { type: "success", title: "Track removed from playlist" }
        : {
            type: "info",
            title: "Track removed locally",
            detail: "Saved in Sonora",
          }
    );

    return finalPlaylist;
  },

  reorderPlaylistTracks: async (playlistId, fromIndex, toIndex, currentTracks) => {
    if (
      fromIndex === toIndex ||
      fromIndex < 0 ||
      toIndex < 0 ||
      fromIndex >= currentTracks.length ||
      toIndex >= currentTracks.length
    ) {
      return null;
    }

    const nextTracks = [...currentTracks];
    const [moved] = nextTracks.splice(fromIndex, 1);
    nextTracks.splice(toIndex, 0, moved);

    const refs = nextTracks.map(trackToAppleRef);
    const trackResources = nextTracks.map(queueTrackToAppleResource);
    const result = await api.updatePlaylistTracks(playlistId, refs, trackResources);

    let finalPlaylist = result.playlist;
    const incomingWithTracks = result.playlist.relationships?.tracks
      ? result.playlist
      : {
          ...result.playlist,
          relationships: {
            ...(result.playlist.relationships || {}),
            tracks: { data: trackResources },
          },
        };

    set((s) => {
      const { nextList, merged } = upsertPlaylistInList(s.playlists, incomingWithTracks);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    useUiStore.getState().addToast(
      result.syncedToApple
        ? { type: "success", title: "Playlist order updated" }
        : {
            type: "info",
            title: "Playlist order saved locally",
            detail: "Saved in Sonora",
          }
    );

    return finalPlaylist;
  },

  syncPlaylistWithCloud: async (playlistId) => {
    const result = await api.syncPlaylistWithCloud(playlistId);
    let finalPlaylist = result.playlist;

    set((s) => {
      const { nextList, merged } = upsertPlaylistInList(s.playlists, result.playlist);
      finalPlaylist = merged;
      return {
        playlists: nextList,
        activePlaylist:
          s.activePlaylist?.id === playlistId ? merged : s.activePlaylist,
      };
    });

    const name = finalPlaylist.attributes?.name || "Playlist";
    useUiStore.getState().addToast({
      type: result.fallbackReason ? "info" : "success",
      title: result.fallbackReason
        ? "Synced from Apple Music cloud"
        : "Synced with Apple Music",
      detail: result.fallbackReason ? `${name} — ${result.fallbackReason}` : name,
    });

    return finalPlaylist;
  },
}));
