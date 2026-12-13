import { NavLink } from "react-router-dom";
import {
  House,
  SquaresFour,
  Broadcast,
  MagnifyingGlass,
  ClockCounterClockwise,
  MicrophoneStage,
  Disc,
  MusicNotesSimple,
  Tag,
  FilmSlate,
  Playlist,
  Plus,
  GearSix,
  SignIn,
  ArrowsClockwise,
  PushPin,
} from "@phosphor-icons/react";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { useUiStore } from "../stores/uiStore";

const navLinkClass = ({ isActive }: { isActive: boolean }) =>
  `group flex items-center gap-3 rounded-xl px-3 py-2 text-[13px] font-medium transition-all duration-300 ease-spring ${
    isActive
      ? "bg-accent/15 text-accent shadow-[inset_0_1px_1px_rgba(255,255,255,0.12)]"
      : "text-zinc-600 dark:text-zinc-400 hover:bg-black/5 dark:hover:bg-white/[0.06] hover:text-zinc-900 dark:hover:text-zinc-100"
  }`;

export function Sidebar() {
  const { status } = useAuthStore();
  const { playlists, syncing, syncFromApple } = useLibraryStore();
  const { setLoginModalOpen, openPlaylistModal, pinnedPlaylistIds, togglePinPlaylist } =
    useUiStore();

  const pinnedPlaylists = playlists.filter((pl) => pinnedPlaylistIds.includes(pl.id));

  return (
    <aside className="relative z-10 flex w-[var(--sidebar-width)] shrink-0 flex-col border-r border-black/5 dark:border-white/[0.07] bg-white/85 dark:bg-zinc-950/85 backdrop-blur-2xl transition-[width] duration-200">
      <div className="flex-1 overflow-y-auto px-3 py-4 space-y-6">
        {/* Discover */}
        <section>
          <p className="px-3 pb-1.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
            Apple Music
          </p>
          <nav className="space-y-0.5" aria-label="Primary Navigation">
            <NavLink to="/" end className={navLinkClass}>
              <House weight="light" className="h-4 w-4" />
              <span>Listen Now</span>
            </NavLink>
            <NavLink to="/browse" className={navLinkClass}>
              <SquaresFour weight="light" className="h-4 w-4" />
              <span>Browse</span>
            </NavLink>
            <NavLink to="/radio" className={navLinkClass}>
              <Broadcast weight="light" className="h-4 w-4" />
              <span>Radio</span>
            </NavLink>
            <NavLink to="/search" className={navLinkClass}>
              <MagnifyingGlass weight="light" className="h-4 w-4" />
              <span>Search</span>
            </NavLink>
          </nav>
        </section>

        {/* Pins */}
        {pinnedPlaylists.length > 0 && (
          <section>
            <p className="px-3 pb-1.5 text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
              Pins
            </p>
            <div className="space-y-0.5">
              {pinnedPlaylists.map((pl) => (
                <div key={`pin-${pl.id}`} className="group flex items-center gap-1">
                  <NavLink
                    to={`/playlist/${encodeURIComponent(pl.id)}?lib=1`}
                    className={(args) => `${navLinkClass(args)} flex-1 min-w-0`}
                  >
                    <PushPin weight="fill" className="h-3.5 w-3.5 shrink-0 text-accent" />
                    <span className="truncate">{pl.attributes.name || "Untitled"}</span>
                  </NavLink>
                  <button
                    type="button"
                    aria-label={`Unpin ${pl.attributes.name || "playlist"}`}
                    onClick={() => togglePinPlaylist(pl.id)}
                    className="rounded p-1 text-zinc-400 opacity-0 group-hover:opacity-100 hover:text-zinc-900 dark:hover:text-white"
                  >
                    <PushPin weight="light" className="h-3 w-3" />
                  </button>
                </div>
              ))}
            </div>
          </section>
        )}

        {/* Library */}
        <section>
          <div className="flex items-center justify-between px-3 pb-1.5">
            <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
              Library
            </p>
            {status.isSignedIn && (
              <button
                type="button"
                aria-label="Sync Library"
                title="Sync Library"
                onClick={() => syncFromApple()}
                className="rounded-md p-1 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white"
              >
                <ArrowsClockwise
                  weight="light"
                  className={`h-3.5 w-3.5 ${syncing ? "animate-spin text-accent" : ""}`}
                />
              </button>
            )}
          </div>
          <nav className="space-y-0.5" aria-label="Library Navigation">
            <NavLink to="/library/recent" className={navLinkClass}>
              <ClockCounterClockwise weight="light" className="h-4 w-4" />
              <span>Recently Added</span>
            </NavLink>
            <NavLink to="/library/artists" className={navLinkClass}>
              <MicrophoneStage weight="light" className="h-4 w-4" />
              <span>Artists</span>
            </NavLink>
            <NavLink to="/library/albums" className={navLinkClass}>
              <Disc weight="light" className="h-4 w-4" />
              <span>Albums</span>
            </NavLink>
            <NavLink to="/library/songs" className={navLinkClass}>
              <MusicNotesSimple weight="light" className="h-4 w-4" />
              <span>Songs</span>
            </NavLink>
            <NavLink to="/library/genres" className={navLinkClass}>
              <Tag weight="light" className="h-4 w-4" />
              <span>Genres</span>
            </NavLink>
            <NavLink to="/library/videos" className={navLinkClass}>
              <FilmSlate weight="light" className="h-4 w-4" />
              <span>Music Videos</span>
            </NavLink>
          </nav>
        </section>

        {/* Playlists */}
        <section>
          <div className="flex items-center justify-between px-3 pb-1.5">
            <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
              Playlists
            </p>
            <button
              type="button"
              aria-label="New Playlist"
              title="New Playlist"
              onClick={() => openPlaylistModal([])}
              className="rounded-md p-1 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10 hover:text-zinc-900 dark:hover:text-white"
            >
              <Plus weight="light" className="h-3.5 w-3.5" />
            </button>
          </div>
          <div className="space-y-0.5">
            <NavLink to="/library/playlists" className={navLinkClass}>
              <Playlist weight="light" className="h-4 w-4" />
              <span>All Playlists</span>
            </NavLink>
            {playlists.slice(0, 18).map((pl) => {
              const isPinned = pinnedPlaylistIds.includes(pl.id);
              return (
                <div key={pl.id} className="group flex items-center gap-1">
                  <NavLink
                    to={`/playlist/${encodeURIComponent(pl.id)}?lib=1`}
                    className={(args) => `${navLinkClass(args)} flex-1 min-w-0`}
                  >
                    <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-400 dark:bg-zinc-600" />
                    <span className="truncate">{pl.attributes.name || "Untitled"}</span>
                  </NavLink>
                  <button
                    type="button"
                    aria-label={isPinned ? "Unpin playlist" : "Pin playlist"}
                    title={isPinned ? "Unpin" : "Pin to top"}
                    onClick={() => togglePinPlaylist(pl.id)}
                    className={`rounded p-1 transition-opacity ${
                      isPinned
                        ? "opacity-100 text-accent"
                        : "opacity-0 group-hover:opacity-100 text-zinc-400 hover:text-zinc-900 dark:hover:text-white"
                    }`}
                  >
                    <PushPin weight={isPinned ? "fill" : "light"} className="h-3 w-3" />
                  </button>
                </div>
              );
            })}
          </div>
        </section>
      </div>

      {/* Bottom Account + Settings */}
      <div className="border-t border-black/5 dark:border-white/[0.07] p-3 space-y-1.5">
        {!status.isSignedIn ? (
          <button
            type="button"
            onClick={() => setLoginModalOpen(true)}
            className="flex w-full items-center justify-between rounded-xl bg-accent/90 hover:bg-accent px-3.5 py-2 text-xs font-semibold text-white transition-transform active:scale-[0.98]"
          >
            <span>Sign in to Apple Music</span>
            <SignIn weight="light" className="h-4 w-4" />
          </button>
        ) : (
          <div className="flex items-center justify-between rounded-xl bg-black/[0.04] dark:bg-white/[0.05] px-3 py-2 text-xs">
            <div className="flex items-center gap-2 min-w-0">
              <span className="h-2 w-2 rounded-full bg-emerald-500 shrink-0" />
              <span className="truncate font-medium text-zinc-800 dark:text-zinc-200">
                Apple Music ({status.storefront.toUpperCase()})
              </span>
            </div>
          </div>
        )}

        <NavLink to="/settings" className={navLinkClass}>
          <GearSix weight="light" className="h-4 w-4" />
          <span>Settings</span>
        </NavLink>
      </div>
    </aside>
  );
}
