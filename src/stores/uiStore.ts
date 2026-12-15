import { create } from "zustand";
import { recordDiagnosticError } from "../lib/diagnostics";
import type { QueueTrack } from "../types/apple";

export interface ToastItem {
  id: string;
  type: "info" | "success" | "error";
  title: string;
  detail?: string;
  action?: {
    label: string;
    onClick: () => void;
  };
}

export interface ContextMenuState {
  x: number;
  y: number;
  resourceType: "songs" | "albums" | "playlists" | "artists";
  id: string;
  catalogId?: string;
  title: string;
  subtitle?: string;
  trackPayload?: import("../types/apple").QueueTrack;
}

interface UiState {
  toasts: ToastItem[];
  isQueueOpen: boolean;
  isLyricsOpen: boolean;
  isCinemaOpen: boolean;
  isEqOpen: boolean;
  isPlaylistModalOpen: boolean;
  playlistModalMode: "create" | "edit";
  playlistModalSeedTracks: Array<[string, string]>;
  playlistModalSeedTrackPayloads: QueueTrack[];
  editingPlaylist: {
    id: string;
    name: string;
    description: string;
    artworkUrl?: string;
  } | null;
  isLoginModalOpen: boolean;
  contextMenu: ContextMenuState | null;
  meshPalette: { primary: string; secondary: string; tertiary: string };
  pinnedPlaylistIds: string[];

  addToast: (toast: Omit<ToastItem, "id">) => void;
  dismissToast: (id: string) => void;
  setQueueOpen: (open: boolean) => void;
  toggleQueue: () => void;
  setLyricsOpen: (open: boolean) => void;
  toggleLyrics: () => void;
  setCinemaOpen: (open: boolean) => void;
  setEqOpen: (open: boolean) => void;
  openPlaylistModal: (
    seedTracks?: Array<[string, string]>,
    seedTrackPayloads?: QueueTrack[]
  ) => void;
  openEditPlaylistModal: (playlist: {
    id: string;
    name: string;
    description?: string;
    artworkUrl?: string;
  }) => void;
  closePlaylistModal: () => void;
  setLoginModalOpen: (open: boolean) => void;
  setContextMenu: (menu: ContextMenuState | null) => void;
  setMeshPalette: (palette: { primary: string; secondary: string; tertiary: string }) => void;
  togglePinPlaylist: (id: string) => void;
  removePinnedPlaylist: (id: string) => void;
}

const PINNED_KEY = "sonora.pinnedPlaylists";
function loadPinnedPlaylists(): string[] {
  try {
    const raw = localStorage.getItem(PINNED_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export const useUiStore = create<UiState>((set) => ({
  toasts: [],
  isQueueOpen: false,
  isLyricsOpen: false,
  isCinemaOpen: false,
  isEqOpen: false,
  isPlaylistModalOpen: false,
  playlistModalMode: "create",
  playlistModalSeedTracks: [],
  playlistModalSeedTrackPayloads: [],
  editingPlaylist: null,
  isLoginModalOpen: false,
  contextMenu: null,
  meshPalette: {
    primary: "rgb(250, 45, 72)",
    secondary: "rgb(99, 102, 241)",
    tertiary: "rgb(14, 165, 233)",
  },
  pinnedPlaylistIds: loadPinnedPlaylists(),

  addToast: (toast) => {
    if (toast.type === "error") {
      recordDiagnosticError("toast", toast.title, toast.detail);
    }
    let added = false;
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => {
      if (s.toasts.some((t) => t.title === toast.title && t.detail === toast.detail)) {
        return s;
      }
      added = true;
      return { toasts: [...s.toasts.slice(-3), { ...toast, id }] };
    });
    if (added) {
      const durationMs = toast.type === "error" || toast.action ? 9000 : 4500;
      setTimeout(() => {
        set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
      }, durationMs);
    }
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  setQueueOpen: (open) => set({ isQueueOpen: open }),
  toggleQueue: () => set((s) => ({ isQueueOpen: !s.isQueueOpen })),
  setLyricsOpen: (open) => set({ isLyricsOpen: open }),
  toggleLyrics: () => set((s) => ({ isLyricsOpen: !s.isLyricsOpen })),
  setCinemaOpen: (open) => set({ isCinemaOpen: open }),
  setEqOpen: (open) => set({ isEqOpen: open }),
  openPlaylistModal: (seedTracks = [], seedTrackPayloads = []) =>
    set({
      isPlaylistModalOpen: true,
      playlistModalMode: "create",
      playlistModalSeedTracks: seedTracks,
      playlistModalSeedTrackPayloads: seedTrackPayloads,
      editingPlaylist: null,
    }),
  openEditPlaylistModal: (playlist) =>
    set({
      isPlaylistModalOpen: true,
      playlistModalMode: "edit",
      playlistModalSeedTracks: [],
      playlistModalSeedTrackPayloads: [],
      editingPlaylist: {
        id: playlist.id,
        name: playlist.name,
        description: playlist.description || "",
        artworkUrl: playlist.artworkUrl,
      },
    }),
  closePlaylistModal: () =>
    set({
      isPlaylistModalOpen: false,
      playlistModalMode: "create",
      playlistModalSeedTracks: [],
      playlistModalSeedTrackPayloads: [],
      editingPlaylist: null,
    }),
  setLoginModalOpen: (open) => set({ isLoginModalOpen: open }),
  setContextMenu: (menu) => set({ contextMenu: menu }),
  setMeshPalette: (meshPalette) => set({ meshPalette }),
  togglePinPlaylist: (id) =>
    set((s) => {
      const exists = s.pinnedPlaylistIds.includes(id);
      const next = exists
        ? s.pinnedPlaylistIds.filter((p) => p !== id)
        : [id, ...s.pinnedPlaylistIds];
      try {
        localStorage.setItem(PINNED_KEY, JSON.stringify(next));
      } catch {
        // ignore storage errors
      }
      return { pinnedPlaylistIds: next };
    }),
  removePinnedPlaylist: (id) =>
    set((s) => {
      if (!s.pinnedPlaylistIds.includes(id)) return s;
      const next = s.pinnedPlaylistIds.filter((p) => p !== id);
      try {
        localStorage.setItem(PINNED_KEY, JSON.stringify(next));
      } catch {
        // ignore storage errors
      }
      return { pinnedPlaylistIds: next };
    }),
}));
