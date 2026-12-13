import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  CaretLeft,
  CaretRight,
  MagnifyingGlass,
  Minus,
  Square,
  Copy,
  X,
  PictureInPicture,
} from "@phosphor-icons/react";
import { api } from "../lib/tauri";

export function Titlebar() {
  const navigate = useNavigate();
  const [isMaximized, setIsMaximized] = useState(false);
  const [quickQuery, setQuickQuery] = useState("");

  useEffect(() => {
    const win = getCurrentWindow();
    win.isMaximized().then(setIsMaximized).catch(() => {});
    const unlisten = win.onResized(() => {
      win.isMaximized().then(setIsMaximized).catch(() => {});
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const handleMinimize = () => getCurrentWindow().minimize().catch(() => {});
  const handleToggleMaximize = () => getCurrentWindow().toggleMaximize().catch(() => {});
  const handleClose = () => getCurrentWindow().close().catch(() => {});

  const handleSearchSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const q = quickQuery.trim();
    navigate(q ? `/search?q=${encodeURIComponent(q)}` : "/search");
  };

  return (
    <header
      data-tauri-drag-region
      className="relative z-20 flex h-12 shrink-0 items-center justify-between border-b border-black/5 dark:border-white/[0.07] bg-white/85 dark:bg-zinc-950/85 backdrop-blur-2xl px-3"
    >
      {/* Left: Brand & Back/Forward */}
      <div className="flex items-center gap-2" data-tauri-drag-region>
        <div className="flex items-center gap-2 pl-2 pr-3" data-tauri-drag-region>
          <span className="inline-flex h-5 w-5 items-center justify-center rounded-md bg-accent text-[11px] font-bold text-white shadow-sm">
            S
          </span>
          <span className="font-display text-sm font-semibold tracking-tight text-zinc-900 dark:text-zinc-100">
            Sonora
          </span>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label="Go back"
            onClick={() => navigate(-1)}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white transition-colors"
          >
            <CaretLeft weight="light" className="h-4 w-4" />
          </button>
          <button
            type="button"
            aria-label="Go forward"
            onClick={() => navigate(1)}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white transition-colors"
          >
            <CaretRight weight="light" className="h-4 w-4" />
          </button>
        </div>
      </div>

      {/* Center: Quick Search Pill */}
      <form onSubmit={handleSearchSubmit} className="mx-4 w-full max-w-md">
        <div className="flex h-8 items-center gap-2 rounded-full border border-black/10 dark:border-white/10 bg-white/70 dark:bg-white/[0.06] px-3.5 focus-within:ring-2 focus-within:ring-accent/50 transition-shadow">
          <MagnifyingGlass weight="light" className="h-3.5 w-3.5 text-zinc-500" />
          <input
            type="search"
            value={quickQuery}
            onChange={(e) => setQuickQuery(e.target.value)}
            placeholder="Search Apple Music & Library…"
            aria-label="Quick search"
            className="w-full bg-transparent text-xs text-zinc-900 dark:text-zinc-100 placeholder:text-zinc-500 focus:outline-none"
          />
        </div>
      </form>

      {/* Right: Mini-player + Native Win11 Controls */}
      <div className="flex items-center gap-1">
        <button
          type="button"
          aria-label="Toggle Mini-Player"
          title="Toggle Mini-Player"
          onClick={() => api.toggleMiniPlayer().catch(() => {})}
          className="mr-1 flex h-8 w-8 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white transition-colors"
        >
          <PictureInPicture weight="light" className="h-4 w-4" />
        </button>

        <button
          type="button"
          aria-label="Minimize window"
          onClick={handleMinimize}
          className="flex h-8 w-10 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 transition-colors"
        >
          <Minus weight="light" className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          aria-label={isMaximized ? "Restore window" : "Maximize window"}
          onClick={handleToggleMaximize}
          className="flex h-8 w-10 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/10 transition-colors"
        >
          {isMaximized ? (
            <Copy weight="light" className="h-3.5 w-3.5" />
          ) : (
            <Square weight="light" className="h-3.5 w-3.5" />
          )}
        </button>
        <button
          type="button"
          aria-label="Close window"
          onClick={handleClose}
          className="flex h-8 w-10 items-center justify-center rounded-lg text-zinc-600 dark:text-zinc-400 hover:bg-red-500 hover:text-white transition-colors"
        >
          <X weight="light" className="h-3.5 w-3.5" />
        </button>
      </div>
    </header>
  );
}
