import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { X, Plus } from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { useLibraryStore } from "../stores/libraryStore";
import { api } from "../lib/tauri";

export function PlaylistModal() {
  const { isPlaylistModalOpen, playlistModalSeedTracks, closePlaylistModal, addToast } =
    useUiStore();
  const addPlaylistLocally = useLibraryStore((s) => s.addPlaylistLocally);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [saving, setSaving] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    setSaving(true);
    try {
      const pl = await api.createPlaylist(
        name.trim(),
        description.trim() || null,
        playlistModalSeedTracks
      );
      addPlaylistLocally(pl);
      addToast({ type: "success", title: "Playlist created", detail: name.trim() });
      setName("");
      setDescription("");
      closePlaylistModal();
    } catch (err) {
      addToast({ type: "error", title: "Failed to create playlist", detail: String(err) });
    } finally {
      setSaving(false);
    }
  };

  return (
    <AnimatePresence>
      {isPlaylistModalOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-md p-4"
        >
          <motion.div
            initial={{ scale: 0.95, y: 12, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.96, y: 8, opacity: 0 }}
            transition={{ duration: 0.3, ease: [0.32, 0.72, 0, 1] }}
            className="bezel-shell w-full max-w-md shadow-2xl"
          >
            <form onSubmit={handleSubmit} className="bezel-core p-6 space-y-4">
              <div className="flex items-center justify-between">
                <h2 className="font-display text-lg font-bold">New Playlist</h2>
                <button
                  type="button"
                  aria-label="Close"
                  onClick={closePlaylistModal}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <X weight="light" className="h-4 w-4" />
                </button>
              </div>

              <div className="space-y-2">
                <label className="block text-xs font-medium text-zinc-500">Name</label>
                <input
                  type="text"
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="Late Night Focus…"
                  className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.05] px-3.5 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-accent/50"
                />
              </div>

              <div className="space-y-2">
                <label className="block text-xs font-medium text-zinc-500">Description</label>
                <textarea
                  rows={3}
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="Optional playlist notes…"
                  className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.05] px-3.5 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-accent/50"
                />
              </div>

              <button
                type="submit"
                disabled={saving || !name.trim()}
                className="flex w-full items-center justify-center gap-2 rounded-full bg-accent py-2.5 text-sm font-semibold text-white shadow-md transition-transform active:scale-[0.98] disabled:opacity-50"
              >
                <Plus weight="bold" className="h-4 w-4" />
                <span>{saving ? "Creating…" : "Create Playlist"}</span>
              </button>
            </form>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
