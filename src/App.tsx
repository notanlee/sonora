import { useEffect } from "react";
import { HashRouter, Route, Routes, useLocation } from "react-router-dom";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { X } from "@phosphor-icons/react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "./lib/tauri";
import { recordDiagnosticError } from "./lib/diagnostics";
import { musicKit } from "./lib/musickit";
import { useAuthStore } from "./stores/authStore";
import { useLibraryStore } from "./stores/libraryStore";
import { usePlaybackStore } from "./stores/playbackStore";
import { useSettingsStore, ZOOM_STOPS } from "./stores/settingsStore";
import { useUiStore } from "./stores/uiStore";
import { MeshGradient } from "./components/MeshGradient";
import { Titlebar } from "./components/Titlebar";
import { Sidebar } from "./components/Sidebar";
import { FloatingPlayerBar } from "./components/FloatingPlayerBar";
import { QueueDrawer } from "./components/QueueDrawer";
import { LyricsPanel } from "./components/LyricsPanel";
import { CinemaMode } from "./components/CinemaMode";
import { MiniPlayer } from "./components/MiniPlayer";
import { ContextMenu } from "./components/ContextMenu";
import { ToastContainer } from "./components/ToastContainer";
import { LoginModal } from "./components/LoginModal";
import { PlaylistModal } from "./components/PlaylistModal";
import { EqualizerModal } from "./components/EqualizerModal";
import { HomePage } from "./pages/HomePage";
import { BrowsePage } from "./pages/BrowsePage";
import { RadioPage } from "./pages/RadioPage";
import { SearchPage } from "./pages/SearchPage";
import { LibraryPage } from "./pages/LibraryPage";
import { AlbumPage } from "./pages/AlbumPage";
import { ArtistPage } from "./pages/ArtistPage";
import { PlaylistPage } from "./pages/PlaylistPage";
import { SettingsPage } from "./pages/SettingsPage";

function MainShell() {
  const location = useLocation();
  const { initAuth, refreshStatus, status } = useAuthStore();
  const { loadCached, syncFromApple } = useLibraryStore();
  const { loadSettings, settings } = useSettingsStore();
  const { isLyricsOpen, setLyricsOpen } = useUiStore();
  const playback = usePlaybackStore();

  useEffect(() => {
    loadSettings();
    loadCached();
    initAuth();
  }, []);

  // Capture uncaught runtime errors into rolling diagnostics buffer
  useEffect(() => {
    const onWindowError = (event: ErrorEvent) => {
      recordDiagnosticError(
        "runtime",
        event.message || "Unhandled runtime error",
        event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : undefined
      );
    };
    const onUnhandledRejection = (event: PromiseRejectionEvent) => {
      const reason =
        event.reason instanceof Error
          ? `${event.reason.message}${event.reason.stack ? `\n${event.reason.stack}` : ""}`
          : String(event.reason);
      recordDiagnosticError("promise", "Unhandled promise rejection", reason);
    };

    window.addEventListener("error", onWindowError);
    window.addEventListener("unhandledrejection", onUnhandledRejection);
    return () => {
      window.removeEventListener("error", onWindowError);
      window.removeEventListener("unhandledrejection", onUnhandledRejection);
    };
  }, []);

  // Auto-check GitHub Releases on startup when enabled
  useEffect(() => {
    let disabled = false;
    try {
      disabled = localStorage.getItem("sonora.autoCheckUpdates") === "false";
    } catch {
      disabled = false;
    }
    if (disabled) return;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      api
        .checkForUpdates()
        .then((res) => {
          if (cancelled || !res.updateAvailable) return;
          useUiStore.getState().addToast({
            type: "info",
            title: `Sonora v${res.latestVersion} is available`,
            detail: `You are on v${res.currentVersion}. Install the latest release.`,
            action: {
              label: res.downloadUrl ? "Install Update" : "View Release",
              onClick: () => {
                if (res.downloadUrl) {
                  void api
                    .downloadAndInstallUpdate(res.downloadUrl, res.assetName)
                    .catch((err) => {
                      useUiStore.getState().addToast({
                        type: "error",
                        title: "Update install failed",
                        detail: String(err),
                      });
                    });
                } else {
                  void openUrl(res.releaseUrl).catch(() => {
                    window.open(res.releaseUrl, "_blank", "noopener,noreferrer");
                  });
                }
              },
            },
          });
        })
        .catch(() => {
          // silent background check
        });
    }, 3000);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  // Global Ctrl + +/-/0 zoom shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const isZoomIn =
        e.key === "=" || e.key === "+" || e.code === "Equal" || e.code === "NumpadAdd";
      const isZoomOut =
        e.key === "-" || e.key === "_" || e.code === "Minus" || e.code === "NumpadSubtract";
      const isZoomReset = e.key === "0" || e.code === "Digit0" || e.code === "Numpad0";

      if (!isZoomIn && !isZoomOut && !isZoomReset) return;
      e.preventDefault();

      const store = useSettingsStore.getState();
      const current = store.settings.zoomLevel;
      if (isZoomReset) {
        if (current !== 100) {
          void store.updateSettings({ zoomLevel: 100 });
        }
        return;
      }

      const stops = ZOOM_STOPS as readonly number[];
      const nextZoom = isZoomIn
        ? (stops.find((s) => s > current) ?? stops[stops.length - 1])
        : ([...stops].reverse().find((s) => s < current) ?? stops[0]);
      if (nextZoom !== current) {
        void store.updateSettings({ zoomLevel: nextZoom });
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    if (status.isSignedIn) {
      syncFromApple();
    }
  }, [status.isSignedIn]);

  // Listen to Tauri events (auth, SMTC media keys, tray commands, global hotkeys)
  useEffect(() => {
    const unlisteners: Array<Promise<() => void>> = [];
    const lastTransportTrigger = new Map<string, number>();

    const shouldProcessTransportAction = (rawAction: string): boolean => {
      const canonical =
        rawAction === "play" ||
        rawAction === "pause" ||
        rawAction === "toggle" ||
        rawAction === "play_pause"
          ? "toggle"
          : rawAction;
      const now = Date.now();
      const prevAt = lastTransportTrigger.get(canonical) ?? 0;
      if (now - prevAt < 80) {
        return false;
      }
      lastTransportTrigger.set(canonical, now);
      return true;
    };

    unlisteners.push(
      listen("auth://signed-in", () => {
        refreshStatus();
      })
    );

    unlisteners.push(
      listen<{ action: string; positionSecs?: number }>("smtc://command", (e) => {
        const pb = usePlaybackStore.getState();
        const action = e.payload.action;
        if (
          (action === "play" ||
            action === "pause" ||
            action === "toggle" ||
            action === "next" ||
            action === "previous") &&
          !shouldProcessTransportAction(action)
        ) {
          return;
        }
        switch (action) {
          case "play":
          case "pause":
          case "toggle":
            pb.togglePlayPause();
            break;
          case "next":
            pb.next();
            break;
          case "previous":
            pb.previous();
            break;
          case "stop":
            pb.stop();
            break;
          case "seek":
            if (typeof e.payload.positionSecs === "number") {
              pb.seek(e.payload.positionSecs);
            }
            break;
        }
      })
    );

    unlisteners.push(
      listen<string | { action: string; positionSecs?: number }>("playback://command", (e) => {
        const pb = usePlaybackStore.getState();
        const payload = e.payload;
        if (typeof payload === "string") {
          if (payload === "toggle") pb.togglePlayPause();
          else if (payload === "next") pb.next();
          else if (payload === "previous") pb.previous();
          else if (payload === "sync") pb.syncExternalWindows(false);
        } else if (payload && typeof payload === "object") {
          if (payload.action === "seek" && typeof payload.positionSecs === "number") {
            pb.seek(payload.positionSecs);
          } else if (payload.action === "toggle") {
            pb.togglePlayPause();
          } else if (payload.action === "next") {
            pb.next();
          } else if (payload.action === "previous") {
            pb.previous();
          }
        }
      })
    );

    unlisteners.push(
      listen<string>("hotkey://triggered", (e) => {
        const pb = usePlaybackStore.getState();
        const action = e.payload;
        if (
          (action === "play_pause" || action === "next" || action === "previous") &&
          !shouldProcessTransportAction(action)
        ) {
          return;
        }
        switch (action) {
          case "play_pause":
            pb.togglePlayPause();
            break;
          case "next":
            pb.next();
            break;
          case "previous":
            pb.previous();
            break;
          case "volume_up":
            pb.setVolume(pb.volume + 0.08);
            break;
          case "volume_down":
            pb.setVolume(pb.volume - 0.08);
            break;
          case "favorite":
            if (pb.currentTrack) pb.toggleFavorite(pb.currentTrack);
            break;
          case "mini_player":
            api.toggleMiniPlayer().catch(() => {});
            break;
        }
      })
    );

    unlisteners.push(
      listen("ui://toggle-mini-player", () => {
        api.toggleMiniPlayer().catch(() => {});
      })
    );

    return () => {
      unlisteners.forEach((p) => p.then((fn) => fn()));
    };
  }, []);

  // Subscribe to MusicKit playback events for native advance reconciliation & error recovery
  useEffect(() => {
    return musicKit.subscribePlaybackEvents({
      onNowPlayingItemDidChange: (item) => {
        const pb = usePlaybackStore.getState();
        if (!pb.currentTrack || pb.isTransitioning) return;
        const playParams = (
          item?.attributes as { playParams?: { id?: string; catalogId?: string } } | undefined
        )?.playParams;
        const itemId = playParams?.catalogId || playParams?.id || item?.id;
        if (itemId) {
          pb.reconcileNativeAdvance(String(itemId), item);
        }
      },
      onPlaybackStateDidChange: (playing) => {
        const pb = usePlaybackStore.getState();
        if (!pb.currentTrack || pb.isTransitioning) return;
        if (pb.observedFreshPositionForReqId !== pb.activePlayReqId && !playing) {
          return;
        }
        if (pb.isPlaying !== playing) {
          usePlaybackStore.setState({ isPlaying: playing });
          pb.syncExternalWindows(false);
        }
      },
      onMediaPlaybackError: () => {
        const pb = usePlaybackStore.getState();
        if (pb.isTransitioning) return;
        if (pb.isPlaying) {
          usePlaybackStore.setState({ isPlaying: false });
          pb.syncExternalWindows(false);
        }
      },
    });
  }, []);

  // Poll MusicKit playback progress smoothly & handle track completion
  useEffect(() => {
    const interval = window.setInterval(() => {
      const mk = musicKit.getInstance();
      if (!mk) return;
      const pb = usePlaybackStore.getState();
      if (!pb.currentTrack || pb.isTransitioning) return;

      if (
        mk.nowPlayingItem &&
        !musicKit.doesTrackMatchNowPlaying(pb.currentTrack, mk.nowPlayingItem)
      ) {
        return;
      }

      const pos = mk.currentPlaybackTime || 0;
      const dur = mk.currentPlaybackDuration || pb.durationSecs || 0;
      if (mk.isPlaying || pb.isPlaying) {
        pb.tickProgress(pos, dur, mk.isPlaying);
        const latestPb = usePlaybackStore.getState();
        if (
          !latestPb.isTransitioning &&
          latestPb.observedFreshPositionForReqId === latestPb.activePlayReqId &&
          latestPb.autoAdvanceTriggeredForReqId !== latestPb.activePlayReqId &&
          pos > 2 &&
          dur > 3 &&
          pos >= dur - 0.35 &&
          mk.isPlaying
        ) {
          usePlaybackStore.setState({
            autoAdvanceTriggeredForReqId: latestPb.activePlayReqId,
          });
          void latestPb.next();
        }
      }
    }, 250);
    return () => window.clearInterval(interval);
  }, []);

  // Sync SMTC / Mini-player every 2 seconds while playing (avoid spamming Discord IPC)
  useEffect(() => {
    const id = window.setInterval(() => {
      if (playback.isPlaying) {
        playback.syncExternalWindows(false);
      }
    }, 2000);
    return () => window.clearInterval(id);
  }, [playback.isPlaying]);

  const isDocked = settings.playerBarLayout === "docked";

  return (
    <div className="relative flex h-screen w-screen flex-col overflow-hidden bg-surface-primary text-zinc-900 dark:text-zinc-100">
      {settings.ambientBackground && <MeshGradient />}
      <Titlebar />

      <div className="relative z-10 flex min-h-0 flex-1">
        <Sidebar />

        <main
          className={`min-w-0 flex-1 overflow-y-auto px-[var(--page-pad-x)] pt-6 ${
            isDocked ? "pb-24" : "pb-28"
          }`}
        >
          <AnimatePresence mode="wait">
            <motion.div
              key={location.pathname + location.search}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.22, ease: [0.32, 0.72, 0, 1] }}
            >
              <Routes location={location}>
                <Route path="/" element={<HomePage />} />
                <Route path="/browse" element={<BrowsePage />} />
                <Route path="/radio" element={<RadioPage />} />
                <Route path="/search" element={<SearchPage />} />
                <Route path="/library/:section" element={<LibraryPage />} />
                <Route path="/album/:id" element={<AlbumPage />} />
                <Route path="/artist/:id" element={<ArtistPage />} />
                <Route path="/playlist/:id" element={<PlaylistPage />} />
                <Route path="/settings" element={<SettingsPage />} />
              </Routes>
            </motion.div>
          </AnimatePresence>
        </main>
      </div>

      {/* Lyrics Side Drawer */}
      <AnimatePresence>
        {isLyricsOpen && (
          <motion.aside
            initial={{ x: 380, opacity: 0 }}
            animate={{ x: 0, opacity: 1 }}
            exit={{ x: 380, opacity: 0 }}
            transition={{ duration: 0.35, ease: [0.32, 0.72, 0, 1] }}
            className={`fixed ${
              isDocked ? "bottom-20" : "bottom-24"
            } right-4 top-16 z-30 flex w-[min(24rem,calc(100vw-2rem))] flex-col rounded-3xl border border-black/10 dark:border-white/10 bg-white/85 dark:bg-zinc-950/85 backdrop-blur-2xl shadow-2xl overflow-hidden`}
          >
            <div className="flex items-center justify-between border-b border-black/5 dark:border-white/[0.07] px-5 py-3">
              <h2 className="font-display text-sm font-bold">Synced Lyrics</h2>
              <button
                type="button"
                aria-label="Close lyrics"
                onClick={() => setLyricsOpen(false)}
                className="rounded-lg p-1.5 text-zinc-500 hover:bg-black/5 dark:hover:bg-white/10"
              >
                <X weight="light" className="h-4 w-4" />
              </button>
            </div>
            <div className="min-h-0 flex-1">
              <LyricsPanel />
            </div>
          </motion.aside>
        )}
      </AnimatePresence>

      <QueueDrawer />
      <FloatingPlayerBar />
      <CinemaMode />
      <ContextMenu />
      <ToastContainer />
      <LoginModal />
      <PlaylistModal />
      <EqualizerModal />
    </div>
  );
}

export default function App() {
  return (
    <HashRouter>
      <Routes>
        <Route path="/mini-player" element={<MiniPlayer />} />
        <Route path="/*" element={<MainShell />} />
      </Routes>
    </HashRouter>
  );
}
