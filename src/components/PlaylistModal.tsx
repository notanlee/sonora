import { useEffect, useRef, useState } from "react";
import type { ChangeEvent, FormEvent } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { X, Plus, Check, ImageSquare, Trash } from "@phosphor-icons/react";
import { useUiStore } from "../stores/uiStore";
import { useLibraryStore } from "../stores/libraryStore";
import { formatArtworkUrl, readAndResizeArtworkFile } from "../lib/tauri";

export function PlaylistModal() {
  const {
    isPlaylistModalOpen,
    playlistModalMode,
    playlistModalSeedTracks,
    playlistModalSeedTrackPayloads,
    editingPlaylist,
    closePlaylistModal,
    addToast,
  } = useUiStore();
  const createPlaylist = useLibraryStore((s) => s.createPlaylist);
  const updatePlaylistDetails = useLibraryStore((s) => s.updatePlaylistDetails);
  const setPlaylistArtwork = useLibraryStore((s) => s.setPlaylistArtwork);

  const isEditMode = playlistModalMode === "edit" && Boolean(editingPlaylist);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [artworkDataUrl, setArtworkDataUrl] = useState<string | null>(null);
  const [removeCover, setRemoveCover] = useState(false);
  const [artworkError, setArtworkError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isPlaylistModalOpen) return;
    setArtworkError(null);
    setArtworkDataUrl(null);
    setRemoveCover(false);
    if (playlistModalMode === "edit" && editingPlaylist) {
      setName(editingPlaylist.name || "");
      setDescription(editingPlaylist.description || "");
    } else {
      setName("");
      setDescription("");
    }
    if (fileInputRef.current) {
      fileInputRef.current.value = "";
    }
  }, [isPlaylistModalOpen, playlistModalMode, editingPlaylist]);

  const existingArtworkPreview =
    isEditMode && !removeCover && editingPlaylist?.artworkUrl
      ? formatArtworkUrl(editingPlaylist.artworkUrl, 400)
      : "";
  const previewSrc = artworkDataUrl || existingArtworkPreview;

  const handleFileChange = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setArtworkError(null);
    try {
      const dataUrl = await readAndResizeArtworkFile(file);
      setArtworkDataUrl(dataUrl);
      setRemoveCover(false);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setArtworkError(msg);
      addToast({ type: "error", title: "Invalid cover image", detail: msg });
    }
  };

  const handleClearCover = () => {
    setArtworkDataUrl(null);
    setArtworkError(null);
    if (isEditMode && editingPlaylist?.artworkUrl) {
      setRemoveCover(true);
    } else {
      setRemoveCover(false);
    }
    if (fileInputRef.current) {
      fileInputRef.current.value = "";
    }
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmedName = name.trim();
    if (!trimmedName) return;
    setSaving(true);
    try {
      if (isEditMode && editingPlaylist) {
        const trimmedDesc = description.trim();
        const detailsChanged =
          trimmedName !== editingPlaylist.name.trim() ||
          trimmedDesc !== (editingPlaylist.description || "").trim();
        const artworkChanged = artworkDataUrl !== null || removeCover;

        if (detailsChanged || !artworkChanged) {
          await updatePlaylistDetails(
            editingPlaylist.id,
            trimmedName,
            trimmedDesc || null
          );
        }
        if (artworkChanged) {
          await setPlaylistArtwork(
            editingPlaylist.id,
            removeCover ? null : artworkDataUrl
          );
        }
      } else {
        await createPlaylist({
          name: trimmedName,
          description: description.trim() || null,
          seedTracks: playlistModalSeedTracks,
          seedTrackPayloads: playlistModalSeedTrackPayloads,
          artworkDataUrl,
        });
      }
      setName("");
      setDescription("");
      setArtworkDataUrl(null);
      setRemoveCover(false);
      closePlaylistModal();
    } catch (err) {
      addToast({
        type: "error",
        title: isEditMode ? "Failed to update playlist" : "Failed to create playlist",
        detail: String(err),
      });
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
                <h2 className="font-display text-lg font-bold">
                  {isEditMode ? "Edit Playlist" : "New Playlist"}
                </h2>
                <button
                  type="button"
                  aria-label="Close"
                  onClick={closePlaylistModal}
                  className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <X weight="light" className="h-4 w-4" />
                </button>
              </div>

              {/* Cover Artwork Picker + Preview */}
              <div className="flex items-center gap-4">
                <div className="relative h-20 w-20 shrink-0 overflow-hidden rounded-2xl border border-black/10 dark:border-white/10 bg-black/[0.04] dark:bg-white/[0.05] flex items-center justify-center">
                  {previewSrc ? (
                    <img
                      src={previewSrc}
                      alt="Playlist cover preview"
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <ImageSquare weight="light" className="h-7 w-7 text-zinc-400" />
                  )}
                </div>

                <div className="min-w-0 flex-1 space-y-2">
                  <p className="text-xs font-medium text-zinc-500">Cover Artwork</p>
                  <div className="flex flex-wrap items-center gap-2">
                    <label className="cursor-pointer rounded-full border border-black/10 dark:border-white/10 bg-black/[0.04] dark:bg-white/[0.06] px-3 py-1.5 text-xs font-semibold hover:bg-black/10 dark:hover:bg-white/10">
                      <span>{previewSrc ? "Change Cover" : "Upload Cover"}</span>
                      <input
                        ref={fileInputRef}
                        type="file"
                        accept="image/png,image/jpeg,image/webp,image/gif"
                        aria-label="Playlist cover artwork"
                        onChange={(e) => void handleFileChange(e)}
                        className="sr-only"
                      />
                    </label>
                    {previewSrc && (
                      <button
                        type="button"
                        onClick={handleClearCover}
                        className="inline-flex items-center gap-1 rounded-full border border-rose-500/20 bg-rose-500/10 px-3 py-1.5 text-xs font-semibold text-rose-500 hover:bg-rose-500/15"
                      >
                        <Trash weight="light" className="h-3.5 w-3.5" />
                        <span>{isEditMode ? "Remove Cover" : "Clear Cover"}</span>
                      </button>
                    )}
                  </div>
                  {artworkError && (
                    <p className="text-[11px] text-rose-500">{artworkError}</p>
                  )}
                </div>
              </div>

              <div className="space-y-2">
                <label
                  htmlFor="playlist-modal-name"
                  className="block text-xs font-medium text-zinc-500"
                >
                  Name
                </label>
                <input
                  id="playlist-modal-name"
                  type="text"
                  required
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="Late Night Focus…"
                  className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.05] px-3.5 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-accent/50"
                />
              </div>

              <div className="space-y-2">
                <label
                  htmlFor="playlist-modal-description"
                  className="block text-xs font-medium text-zinc-500"
                >
                  Description
                </label>
                <textarea
                  id="playlist-modal-description"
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
                {isEditMode ? (
                  <>
                    <Check weight="bold" className="h-4 w-4" />
                    <span>{saving ? "Saving…" : "Save Changes"}</span>
                  </>
                ) : (
                  <>
                    <Plus weight="bold" className="h-4 w-4" />
                    <span>{saving ? "Creating…" : "Create Playlist"}</span>
                  </>
                )}
              </button>
            </form>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
