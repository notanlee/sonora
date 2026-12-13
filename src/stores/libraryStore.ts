import { create } from "zustand";
import { api } from "../lib/tauri";
import type { AppleResource, CachedTrack } from "../types/apple";
import { useUiStore } from "./uiStore";

interface LibraryState {
  tracks: CachedTrack[];
  albums: AppleResource[];
  artists: AppleResource[];
  playlists: AppleResource[];
  musicVideos: AppleResource[];
  syncing: boolean;
  loaded: boolean;

  loadCached: () => Promise<void>;
  syncFromApple: () => Promise<void>;
  addPlaylistLocally: (playlist: AppleResource) => void;
}

export const useLibraryStore = create<LibraryState>((set, get) => ({
  tracks: [],
  albums: [],
  artists: [],
  playlists: [],
  musicVideos: [],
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
      set({ tracks, albums, artists, playlists, musicVideos, loaded: true });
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

  addPlaylistLocally: (playlist) =>
    set((s) => ({ playlists: [playlist, ...s.playlists] })),
}));
