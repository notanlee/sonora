import { useNavigate } from "react-router-dom";
import { Play } from "@phosphor-icons/react";
import type { AppleResource } from "../types/apple";
import {
  extractAnimatedVideoUrl,
  formatArtworkUrl,
  resourceToQueueTrack,
} from "../lib/tauri";
import { usePlaybackStore } from "../stores/playbackStore";
import { ArtworkMedia } from "./ArtworkMedia";

export function ResourceCard({ item }: { item: AppleResource }) {
  const navigate = useNavigate();
  const playSingle = usePlaybackStore((s) => s.playSingle);

  const attrs = item.attributes || {};
  const title = attrs.name || attrs.title || "Untitled";
  const subtitle =
    attrs.artistName ||
    attrs.curatorName ||
    attrs.reason?.stringForDisplay ||
    attrs.editorialNotes?.short ||
    "";
  const artwork = formatArtworkUrl(attrs.artwork?.url, 480);
  const videoUrl = extractAnimatedVideoUrl(item);

  const isLibrary =
    item.type.startsWith("library-") ||
    item.id.startsWith("l.") ||
    item.id.startsWith("p.") ||
    item.id.startsWith("r.");

  const handleOpen = () => {
    const q = isLibrary ? "?lib=1" : "";
    if (item.type.includes("album")) {
      navigate(`/album/${encodeURIComponent(item.id)}${q}`);
    } else if (item.type.includes("artist")) {
      navigate(`/artist/${encodeURIComponent(item.id)}${q}`);
    } else if (item.type.includes("playlist")) {
      navigate(`/playlist/${encodeURIComponent(item.id)}${q}`);
    } else {
      playSingle(resourceToQueueTrack(item));
    }
  };

  return (
    <div
      onClick={handleOpen}
      className="group cursor-pointer rounded-2xl border border-black/[0.07] dark:border-white/[0.08] bg-white/70 dark:bg-white/[0.03] flex flex-col gap-2.5 p-2.5 transition-all duration-300 ease-spring hover:-translate-y-0.5 hover:bg-white/90 dark:hover:bg-white/[0.06]"
    >
      <div className="relative aspect-square w-full overflow-hidden rounded-xl">
        <div className="h-full w-full transition-transform duration-500 ease-spring group-hover:scale-[1.03]">
          <ArtworkMedia
            src={artwork}
            videoUrl={videoUrl}
            alt={title}
            className="h-full w-full"
            roundedClass={item.type.includes("artist") ? "rounded-full" : "rounded-xl"}
          />
        </div>
        <button
          type="button"
          aria-label={`Play ${title}`}
          onClick={(e) => {
            e.stopPropagation();
            playSingle(resourceToQueueTrack(item));
          }}
          className="absolute bottom-2.5 right-2.5 flex h-9 w-9 items-center justify-center rounded-full bg-accent text-white opacity-0 scale-90 shadow-lg transition-all duration-300 ease-spring translate-y-2 group-hover:opacity-100 group-hover:translate-y-0 group-hover:scale-100 hover:!scale-110 active:!scale-95"
        >
          <Play weight="fill" className="h-4 w-4 translate-x-[1px]" />
        </button>
      </div>

      <div className="min-w-0 px-0.5 pb-0.5">
        <p className="truncate text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          {title}
        </p>
        {subtitle && (
          <p className="mt-0.5 truncate text-[11px] text-zinc-500 dark:text-zinc-400">
            {subtitle}
          </p>
        )}
      </div>
    </div>
  );
}
