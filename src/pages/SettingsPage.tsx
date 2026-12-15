import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ShieldCheck,
  Palette,
  SpeakerHigh,
  Plug,
  Database,
  ArrowsClockwise,
  SignOut,
  Trash,
  TextAa,
  Rows,
  MagnifyingGlassPlus,
  CircleHalf,
  SlidersHorizontal,
  Keyboard,
  ArrowCounterClockwise,
  Bug,
  Copy,
  DownloadSimple,
  Check,
  ArrowSquareOut,
} from "@phosphor-icons/react";
import { api } from "../lib/tauri";
import { buildBugReportUrl, formatDiagnosticReport } from "../lib/diagnostics";
import { musicKit, type WidevineStatus } from "../lib/musickit";
import { useAuthStore } from "../stores/authStore";
import {
  DEFAULT_SETTINGS,
  TEXT_SIZE_STOPS,
  ZOOM_STOPS,
  useSettingsStore,
} from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";
import { useLibraryStore } from "../stores/libraryStore";
import { EQ_PRESETS } from "../components/EqualizerModal";
import type {
  ArtworkCacheStats,
  HdrMode,
  IntegrationStatus,
  PlayerBarLayout,
  StreamingQuality,
  TrackDisplay,
  UiDensity,
  UpdateCheckResult,
} from "../types/apple";

const ACCENT_PRESETS = ["#FA2D48", "#6366F1", "#10B981", "#F59E0B", "#0EA5E9", "#EC4899"];

const HOTKEY_LABELS: Record<string, string> = {
  play_pause: "Play / Pause",
  next: "Next Track",
  previous: "Previous Track",
  volume_up: "Volume Up",
  volume_down: "Volume Down",
  favorite: "Favorite Current Track",
  mini_player: "Toggle Mini-Player",
};

function ToggleSwitch({
  checked,
  onChange,
  label,
  description,
  ariaLabel,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  ariaLabel?: string;
}) {
  return (
    <div className="flex items-center justify-between gap-4 py-1">
      <div className="min-w-0">
        <p className="text-sm font-medium text-zinc-900 dark:text-zinc-100">{label}</p>
        {description && (
          <p className="text-xs text-zinc-500 dark:text-zinc-400 mt-0.5">{description}</p>
        )}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={ariaLabel || label}
        onClick={() => onChange(!checked)}
        className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full border transition-colors ${
          checked
            ? "bg-accent border-accent"
            : "bg-black/10 dark:bg-white/10 border-black/15 dark:border-white/15"
        }`}
      >
        <span
          className={`inline-block h-4 w-4 transform rounded-full bg-white shadow-sm transition-transform ${
            checked ? "translate-x-6" : "translate-x-1"
          }`}
        />
      </button>
    </div>
  );
}

function RadioOptionCard({
  selected,
  onClick,
  title,
  description,
  name,
}: {
  selected: boolean;
  onClick: () => void;
  title: string;
  description?: string;
  name: string;
}) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      name={name}
      onClick={onClick}
      className={`flex w-full items-start gap-3 rounded-2xl border p-3.5 text-left transition-colors ${
        selected
          ? "border-accent bg-accent/10 dark:bg-accent/15"
          : "border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.03] hover:bg-black/[0.05] dark:hover:bg-white/[0.06]"
      }`}
    >
      <span
        className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border transition-colors ${
          selected
            ? "border-accent bg-accent"
            : "border-zinc-400 dark:border-zinc-500 bg-transparent"
        }`}
      >
        {selected && <span className="h-1.5 w-1.5 rounded-full bg-white" />}
      </span>
      <span className="min-w-0">
        <span className="block text-sm font-semibold text-zinc-900 dark:text-zinc-100">
          {title}
        </span>
        {description && (
          <span className="mt-0.5 block text-xs text-zinc-500 dark:text-zinc-400">
            {description}
          </span>
        )}
      </span>
    </button>
  );
}

function nearestStopIndex(stops: readonly number[], value: number): number {
  let bestIdx = 0;
  let bestDiff = Infinity;
  stops.forEach((s, idx) => {
    const diff = Math.abs(s - value);
    if (diff < bestDiff) {
      bestDiff = diff;
      bestIdx = idx;
    }
  });
  return bestIdx;
}

export function SettingsPage() {
  const { status, refreshStatus, signOut } = useAuthStore();
  const { settings, updateSettings } = useSettingsStore();
  const { addToast, setLoginModalOpen, setEqOpen } = useUiStore();
  const { syncFromApple, syncing } = useLibraryStore();

  const [widevine, setWidevine] = useState<WidevineStatus | null>(null);
  const [cacheStats, setCacheStats] = useState<ArtworkCacheStats | null>(null);
  const [intStatus, setIntStatus] = useState<IntegrationStatus | null>(null);
  const [outputDevices, setOutputDevices] = useState<MediaDeviceInfo[]>([]);
  const [discordId, setDiscordId] = useState("");
  const [lfmKey, setLfmKey] = useState("");
  const [lfmSecret, setLfmSecret] = useState("");
  const [lfmPendingToken, setLfmPendingToken] = useState<string | null>(null);
  const [customHex, setCustomHex] = useState(settings.accentColor);
  const [appVersion, setAppVersion] = useState("0.1.0");
  const [autoCheckUpdates, setAutoCheckUpdates] = useState<boolean>(() => {
    try {
      return localStorage.getItem("sonora.autoCheckUpdates") !== "false";
    } catch {
      return true;
    }
  });
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [copiedLog, setCopiedLog] = useState(false);

  useEffect(() => {
    setCustomHex(settings.accentColor);
  }, [settings.accentColor]);

  const refreshDevices = () => {
    musicKit.listOutputDevices().then(setOutputDevices).catch(() => {});
  };

  useEffect(() => {
    musicKit.checkWidevineSupport().then(setWidevine).catch(() => {});
    api.getArtworkStats().then(setCacheStats).catch(() => {});
    api.getIntegrationStatus().then(setIntStatus).catch(() => {});
    api
      .getAppVersion()
      .then((v) => {
        if (v) setAppVersion(v);
      })
      .catch(() => {});
    refreshDevices();
  }, []);

  const handleRefreshJwt = async () => {
    try {
      await api.refreshDeveloperToken();
      await refreshStatus();
      addToast({ type: "success", title: "Developer JWT refreshed" });
    } catch (err) {
      addToast({ type: "error", title: "JWT refresh failed", detail: String(err) });
    }
  };

  const handleSaveCredentials = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await api.saveIntegrationCredentials({
        discordClientId: discordId || undefined,
        lastfmApiKey: lfmKey || undefined,
        lastfmApiSecret: lfmSecret || undefined,
      });
      setDiscordId("");
      setLfmKey("");
      setLfmSecret("");
      const updated = await api.getIntegrationStatus();
      setIntStatus(updated);
      addToast({
        type: "success",
        title: "Credentials saved to Windows Credential Manager",
      });
    } catch (err) {
      addToast({ type: "error", title: "Failed saving credentials", detail: String(err) });
    }
  };

  const handleStartLastFm = async () => {
    try {
      const [token, url] = await api.lastfmStartAuth();
      setLfmPendingToken(token);
      await openUrl(url);
      addToast({
        type: "info",
        title: "Approve Sonora in your browser",
        detail: "Then click Complete Last.fm Connection below.",
      });
    } catch (err) {
      addToast({ type: "error", title: "Last.fm auth failed", detail: String(err) });
    }
  };

  const handleCompleteLastFm = async () => {
    if (!lfmPendingToken) return;
    try {
      const user = await api.lastfmCompleteAuth(lfmPendingToken);
      setLfmPendingToken(null);
      await updateSettings({ lastfmEnabled: true });
      const updated = await api.getIntegrationStatus();
      setIntStatus(updated);
      addToast({ type: "success", title: `Connected Last.fm as ${user}` });
    } catch (err) {
      addToast({ type: "error", title: "Last.fm session failed", detail: String(err) });
    }
  };

  const textSizeIdx = nearestStopIndex(TEXT_SIZE_STOPS, settings.textSizePx);
  const zoomIdx = nearestStopIndex(ZOOM_STOPS, settings.zoomLevel);

  const eqGains =
    Array.isArray(settings.eqGains) && settings.eqGains.length === 10
      ? settings.eqGains
      : DEFAULT_SETTINGS.eqGains;
  const activeEqPreset =
    EQ_PRESETS.find((p) => p.gains.every((g, i) => g === eqGains[i]))?.label ?? "Custom Curve";
  const eqDrmBlocked = musicKit.isEqDrmBlocked();

  const sectionSpacingStyle = {
    gap: "var(--section-gap, 2rem)",
  };

  return (
    <div className="max-w-4xl flex flex-col pb-28" style={sectionSpacingStyle}>
      <div>
        <p className="text-[10px] font-semibold uppercase tracking-[0.18em] text-zinc-500">
          Preferences, Appearance & Diagnostics
        </p>
        <h1 className="font-display text-3xl font-bold tracking-tight">Settings</h1>
      </div>

      {/* Account & Diagnostics */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-4">
          <div className="flex items-center gap-2.5">
            <ShieldCheck weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Account, JWT & Widevine DRM</h2>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
            <div className="rounded-2xl bg-black/[0.03] dark:bg-white/[0.04] p-3.5 space-y-1">
              <p className="text-zinc-500">Apple Music Subscription</p>
              <p className="font-semibold">
                {status.isSignedIn
                  ? `Signed In (${status.storefront.toUpperCase()})`
                  : "Not Signed In"}
              </p>
            </div>
            <div className="rounded-2xl bg-black/[0.03] dark:bg-white/[0.04] p-3.5 space-y-1">
              <p className="text-zinc-500">Public Developer JWT</p>
              <p className="font-semibold font-mono">
                {status.hasDeveloperToken
                  ? `Active (${status.developerTokenIss || "ES256"})`
                  : "Not loaded"}
              </p>
            </div>
          </div>

          {widevine && (
            <div
              className={`rounded-2xl p-3 text-xs ${
                widevine.supported
                  ? "bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                  : "bg-amber-500/10 text-amber-700 dark:text-amber-300"
              }`}
            >
              {widevine.detail}
            </div>
          )}

          <div className="flex flex-wrap gap-2.5">
            <button
              type="button"
              onClick={() => setLoginModalOpen(true)}
              className="rounded-full bg-accent px-4 py-2 text-xs font-semibold text-white"
            >
              {status.isSignedIn ? "Switch Account / Update Token" : "Sign In with Apple ID"}
            </button>
            <button
              type="button"
              onClick={handleRefreshJwt}
              className="flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 px-4 py-2 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10"
            >
              <ArrowsClockwise weight="light" className="h-3.5 w-3.5" />
              <span>Re-extract Developer JWT</span>
            </button>
            {status.isSignedIn && (
              <button
                type="button"
                onClick={() => signOut()}
                className="flex items-center gap-1.5 rounded-full border border-rose-500/30 px-4 py-2 text-xs font-semibold text-rose-500 hover:bg-rose-500/10"
              >
                <SignOut weight="light" className="h-3.5 w-3.5" />
                <span>Sign Out</span>
              </button>
            )}
          </div>
        </div>
      </section>

      {/* Theme, Accent & Layout Customization */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <Palette weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Theme, Windows Vibrancy & Layout</h2>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 text-xs">
            <div className="space-y-1.5">
              <label htmlFor="theme-mode-select" className="font-medium text-zinc-500">
                Theme Mode
              </label>
              <select
                id="theme-mode-select"
                value={settings.theme}
                onChange={(e) =>
                  void updateSettings({
                    theme: e.target.value as "system" | "dark" | "light",
                  })
                }
                className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-zinc-900 px-3 py-2"
              >
                <option value="dark">Dark</option>
                <option value="light">Light</option>
                <option value="system">System Adaptive</option>
              </select>
            </div>

            <div className="space-y-1.5">
              <label htmlFor="vibrancy-select" className="font-medium text-zinc-500">
                Windows 11 Material
              </label>
              <select
                id="vibrancy-select"
                value={settings.vibrancy}
                onChange={(e) =>
                  void updateSettings({
                    vibrancy: e.target.value as "mica" | "acrylic" | "none",
                  })
                }
                className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-zinc-900 px-3 py-2"
              >
                <option value="mica">Mica (Recommended)</option>
                <option value="acrylic">Acrylic</option>
                <option value="none">Solid Glass</option>
              </select>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-4 border-t border-black/5 dark:border-white/10 pt-4">
            <div className="space-y-2">
              <p className="text-xs font-medium text-zinc-500">Accent Color</p>
              <div className="flex flex-wrap items-center gap-2.5">
                {ACCENT_PRESETS.map((hex) => (
                  <button
                    key={hex}
                    type="button"
                    aria-label={`Accent ${hex}`}
                    onClick={() => void updateSettings({ accentColor: hex })}
                    style={{ backgroundColor: hex }}
                    className={`h-6 w-6 rounded-full transition-transform ${
                      settings.accentColor.toLowerCase() === hex.toLowerCase()
                        ? "scale-110 ring-2 ring-white ring-offset-2 ring-offset-zinc-900"
                        : ""
                    }`}
                  />
                ))}
                <label className="flex items-center gap-2 rounded-full border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] px-2.5 py-1 text-xs cursor-pointer">
                  <input
                    type="color"
                    aria-label="Custom accent color picker"
                    value={/^#[0-9a-fA-F]{6}$/.test(customHex) ? customHex : "#FA2D48"}
                    onChange={(e) => {
                      const val = e.target.value.toUpperCase();
                      setCustomHex(val);
                      void updateSettings({ accentColor: val });
                    }}
                    className="h-4 w-4 cursor-pointer rounded border-0 bg-transparent p-0"
                  />
                  <span className="font-mono text-[11px] uppercase">{settings.accentColor}</span>
                </label>
              </div>
            </div>
          </div>

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <ToggleSwitch
              label="Animated Album Artwork (HLS)"
              description="Play looping Apple Music editorial motion artwork on albums and artists."
              checked={settings.animatedArtwork}
              onChange={(checked) => void updateSettings({ animatedArtwork: checked })}
            />
            <ToggleSwitch
              label="Ambient Mesh Background"
              description="Render adaptive album-palette mesh gradients behind the interface."
              checked={settings.ambientBackground}
              onChange={(checked) => void updateSettings({ ambientBackground: checked })}
            />
          </div>

          <div className="space-y-2 border-t border-black/5 dark:border-white/10 pt-4">
            <div>
              <p className="text-sm font-medium">Player Bar Layout</p>
              <p className="text-xs text-zinc-500">
                Choose between Sonora&apos;s floating glass pill or a full-width docked bar.
              </p>
            </div>
            <div
              role="radiogroup"
              aria-label="Player Bar Layout"
              className="grid grid-cols-1 sm:grid-cols-2 gap-3"
            >
              {(
                [
                  {
                    value: "floating",
                    title: "Floating Pill",
                    description: "Elevated double-bezel dock centered at the bottom.",
                  },
                  {
                    value: "docked",
                    title: "Docked Bar",
                    description: "Flush edge-to-edge transport bar anchored to the bottom.",
                  },
                ] as const
              ).map((opt) => (
                <RadioOptionCard
                  key={opt.value}
                  name="playerBarLayout"
                  selected={settings.playerBarLayout === opt.value}
                  onClick={() =>
                    void updateSettings({ playerBarLayout: opt.value as PlayerBarLayout })
                  }
                  title={opt.title}
                  description={opt.description}
                />
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* Text Readability (Discord Screenshot 1) */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <TextAa weight="light" className="h-5 w-5 text-accent" />
              <div>
                <h2 className="font-display text-lg font-bold">Text Readability</h2>
                <p className="text-xs text-zinc-500">
                  Adjust the base font size across Sonora&apos;s interface.
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => void updateSettings({ textSizePx: DEFAULT_SETTINGS.textSizePx })}
              disabled={settings.textSizePx === DEFAULT_SETTINGS.textSizePx}
              className="flex items-center gap-1 rounded-full border border-black/10 dark:border-white/10 px-3 py-1 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/10 disabled:opacity-40"
            >
              <ArrowCounterClockwise weight="light" className="h-3.5 w-3.5" />
              <span>Reset ({DEFAULT_SETTINGS.textSizePx}px)</span>
            </button>
          </div>

          <div className="space-y-3">
            <div className="flex items-center justify-between text-xs">
              <span className="font-medium text-zinc-700 dark:text-zinc-300">
                Interface &amp; Lyrics Text Size
              </span>
              <span className="font-mono font-semibold text-accent">{settings.textSizePx}px</span>
            </div>

            <div className="space-y-2">
              <div className="grid grid-cols-7 text-center">
                {TEXT_SIZE_STOPS.map((px) => {
                  const active = settings.textSizePx === px;
                  return (
                    <button
                      key={px}
                      type="button"
                      onClick={() => void updateSettings({ textSizePx: px })}
                      className={`text-xs font-mono transition-colors ${
                        active
                          ? "font-bold text-zinc-900 dark:text-white"
                          : "text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
                      }`}
                    >
                      {px}px
                    </button>
                  );
                })}
              </div>
              <input
                type="range"
                aria-label="Text size"
                aria-valuetext={`${settings.textSizePx}px`}
                min={0}
                max={TEXT_SIZE_STOPS.length - 1}
                step={1}
                value={textSizeIdx}
                onChange={(e) => {
                  const idx = Number(e.target.value);
                  const nextPx = TEXT_SIZE_STOPS[idx] ?? 16;
                  void updateSettings({ textSizePx: nextPx });
                }}
                className="w-full accent-accent cursor-pointer"
              />
            </div>

            <div className="rounded-2xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] p-4 space-y-1">
              <p className="text-[10px] font-semibold uppercase tracking-[0.16em] text-zinc-500">
                Live Preview ({settings.textSizePx}px)
              </p>
              <p
                className="font-semibold text-zinc-900 dark:text-white"
                style={{ fontSize: `${settings.textSizePx}px` }}
              >
                Midnight City — M83 (Hurry Up, We&apos;re Dreaming)
              </p>
              <p
                className="text-zinc-500 dark:text-zinc-400"
                style={{ fontSize: `${Math.max(11, settings.textSizePx - 2)}px` }}
              >
                Waiting in a car, waiting for a ride in the dark...
              </p>
            </div>
          </div>
        </div>
      </section>

      {/* Visual Density (Discord Screenshot 2) */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <Rows weight="light" className="h-5 w-5 text-accent" />
            <div>
              <h2 className="font-display text-lg font-bold">Visual Density</h2>
              <p className="text-xs text-zinc-500">
                Control UI padding, sidebar width, and track list spacing.
              </p>
            </div>
          </div>

          <div className="space-y-2.5">
            <div>
              <p className="text-sm font-medium">UI Density</p>
              <p className="text-xs text-zinc-500">
                Adjust the space between sidebar items, cards, and page sections.
              </p>
            </div>
            <div
              role="radiogroup"
              aria-label="UI Density"
              className="grid grid-cols-1 sm:grid-cols-3 gap-3"
            >
              {(
                [
                  { value: "compact", title: "Compact", description: "Tighter spacing & sidebar." },
                  { value: "default", title: "Default", description: "Balanced Sonora spacing." },
                  { value: "spacious", title: "Spacious", description: "Generous breathing room." },
                ] as const
              ).map((opt) => (
                <RadioOptionCard
                  key={opt.value}
                  name="uiDensity"
                  selected={settings.uiDensity === opt.value}
                  onClick={() => void updateSettings({ uiDensity: opt.value as UiDensity })}
                  title={opt.title}
                  description={opt.description}
                />
              ))}
            </div>
          </div>

          <div className="space-y-2.5 border-t border-black/5 dark:border-white/10 pt-4">
            <div>
              <p className="text-sm font-medium">Track List Display</p>
              <p className="text-xs text-zinc-500">
                Change the appearance and row height of songs in playlists and albums.
              </p>
            </div>
            <div
              role="radiogroup"
              aria-label="Track List Display"
              className="grid grid-cols-1 sm:grid-cols-2 gap-3"
            >
              {(
                [
                  {
                    value: "default",
                    title: "Default",
                    description: "Standard 56px rows with full artwork & spacing.",
                  },
                  {
                    value: "compact",
                    title: "Compact",
                    description: "Dense 42px rows to fit more tracks on screen.",
                  },
                ] as const
              ).map((opt) => (
                <RadioOptionCard
                  key={opt.value}
                  name="trackDisplay"
                  selected={settings.trackDisplay === opt.value}
                  onClick={() => void updateSettings({ trackDisplay: opt.value as TrackDisplay })}
                  title={opt.title}
                  description={opt.description}
                />
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* Zoom Level (Discord Screenshot 3 Top) */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-4">
          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <MagnifyingGlassPlus weight="light" className="h-5 w-5 text-accent" />
              <div>
                <h2 className="font-display text-lg font-bold">Zoom Level</h2>
                <p className="text-xs text-zinc-500">
                  Adjust the size of the interface. You can also change this with{" "}
                  <kbd className="rounded bg-black/10 dark:bg-white/10 px-1.5 py-0.5 font-mono text-[11px]">
                    Ctrl
                  </kbd>{" "}
                  +{" "}
                  <kbd className="rounded bg-black/10 dark:bg-white/10 px-1.5 py-0.5 font-mono text-[11px]">
                    +/-
                  </kbd>{" "}
                  or{" "}
                  <kbd className="rounded bg-black/10 dark:bg-white/10 px-1.5 py-0.5 font-mono text-[11px]">
                    Ctrl+0
                  </kbd>
                  .
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => void updateSettings({ zoomLevel: DEFAULT_SETTINGS.zoomLevel })}
              disabled={settings.zoomLevel === DEFAULT_SETTINGS.zoomLevel}
              className="flex items-center gap-1 rounded-full border border-black/10 dark:border-white/10 px-3 py-1 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/10 disabled:opacity-40"
            >
              <ArrowCounterClockwise weight="light" className="h-3.5 w-3.5" />
              <span>Reset (100%)</span>
            </button>
          </div>

          <div className="space-y-2">
            <div className="grid grid-cols-11 text-center gap-0.5">
              {ZOOM_STOPS.map((pct) => {
                const active = settings.zoomLevel === pct;
                return (
                  <button
                    key={pct}
                    type="button"
                    onClick={() => void updateSettings({ zoomLevel: pct })}
                    className={`text-[11px] font-mono transition-colors ${
                      active
                        ? "font-bold text-accent"
                        : "text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
                    }`}
                  >
                    {pct}%
                  </button>
                );
              })}
            </div>
            <input
              type="range"
              aria-label="Zoom level"
              aria-valuetext={`${settings.zoomLevel}%`}
              min={0}
              max={ZOOM_STOPS.length - 1}
              step={1}
              value={zoomIdx}
              onChange={(e) => {
                const idx = Number(e.target.value);
                const nextZoom = ZOOM_STOPS[idx] ?? 100;
                void updateSettings({ zoomLevel: nextZoom });
              }}
              className="w-full accent-accent cursor-pointer"
            />
          </div>
        </div>
      </section>

      {/* Color & Contrast + HDR (Discord Screenshots 3 Bottom & 4) */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <CircleHalf weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Color &amp; Contrast</h2>
          </div>

          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <div>
                <p className="text-sm font-medium">Saturation</p>
                <p className="text-xs text-zinc-500">
                  Reduce the saturation of UI chrome colors for color sensitivities. Album artwork
                  and videos stay vibrant unless custom color saturation is enabled below.
                </p>
              </div>
              <span className="font-mono text-xs font-semibold text-accent shrink-0 ml-3">
                {settings.saturation}%
              </span>
            </div>

            <div className="grid grid-cols-11 text-center text-[11px] font-mono text-zinc-500">
              {[0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100].map((pct) => (
                <button
                  key={pct}
                  type="button"
                  onClick={() => void updateSettings({ saturation: pct })}
                  className={
                    settings.saturation === pct
                      ? "font-bold text-zinc-900 dark:text-white"
                      : "hover:text-zinc-800 dark:hover:text-zinc-200"
                  }
                >
                  {pct}%
                </button>
              ))}
            </div>
            <input
              type="range"
              aria-label="Color saturation"
              aria-valuetext={`${settings.saturation}%`}
              min={0}
              max={100}
              step={10}
              value={settings.saturation}
              onChange={(e) => void updateSettings({ saturation: Number(e.target.value) })}
              className="w-full accent-accent cursor-pointer"
            />
          </div>

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <ToggleSwitch
              label="Apply saturation setting to custom colors"
              description="Apply the saturation setting above to your custom accent color. Media artwork stays vibrant when off."
              checked={settings.saturationCustomColors}
              onChange={(checked) => void updateSettings({ saturationCustomColors: checked })}
            />
            <ToggleSwitch
              label="Enable High Contrast Mode"
              description="Enhance visibility with bolder borders, crisp focus rings, and sharper contrast."
              checked={settings.highContrast}
              onChange={(checked) => void updateSettings({ highContrast: checked })}
            />
            <ToggleSwitch
              label="Sync contrast settings"
              description="Automatically follow your Windows high contrast / prefers-contrast accessibility theme."
              checked={settings.syncContrast}
              onChange={(checked) => void updateSettings({ syncContrast: checked })}
            />
          </div>

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <div className="flex items-center gap-2">
              <p className="text-sm font-medium">High Dynamic Range</p>
              <span className="rounded-full bg-accent/15 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider text-accent">
                BETA
              </span>
            </div>
            <p className="text-xs text-zinc-500">
              Control how HDR artwork and motion videos are displayed on HDR-capable monitors.
            </p>
            <div
              role="radiogroup"
              aria-label="High Dynamic Range"
              className="grid grid-cols-1 sm:grid-cols-2 gap-3"
            >
              {(
                [
                  {
                    value: "full",
                    title: "Full Dynamic Range",
                    description: "Display HDR artwork and video at full brightness and color range.",
                  },
                  {
                    value: "standard",
                    title: "Standard Range",
                    description:
                      "Tone-map HDR artwork and video to standard range, reducing peak brightness.",
                  },
                ] as const
              ).map((opt) => (
                <RadioOptionCard
                  key={opt.value}
                  name="hdrMode"
                  selected={settings.hdrMode === opt.value}
                  onClick={() => void updateSettings({ hdrMode: opt.value as HdrMode })}
                  title={opt.title}
                  description={opt.description}
                />
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* Playback, Audio Engine & System Tray */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <SpeakerHigh weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Playback, Audio &amp; System Tray</h2>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 text-xs">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between">
                <label htmlFor="output-device-select" className="font-medium text-zinc-500">
                  Audio Output Device
                </label>
                <button
                  type="button"
                  onClick={refreshDevices}
                  className="text-[11px] font-medium text-accent hover:underline"
                >
                  Refresh
                </button>
              </div>
              <select
                id="output-device-select"
                aria-label="Audio Output Device"
                value={settings.audioOutputDeviceId}
                onChange={async (e) => {
                  const id = e.target.value;
                  await updateSettings({ audioOutputDeviceId: id });
                  const ok = await musicKit.setOutputDevice(id).catch(() => false);
                  addToast({
                    type: ok ? "success" : "info",
                    title: ok
                      ? "Audio output device updated"
                      : "Output device saved (applies when playback starts)",
                  });
                }}
                className="w-full rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-zinc-900 px-3 py-2"
              >
                <option value="">System Default Output</option>
                {settings.audioOutputDeviceId &&
                  !outputDevices.some((d) => d.deviceId === settings.audioOutputDeviceId) && (
                    <option value={settings.audioOutputDeviceId}>
                      Saved Device (Disconnected)
                    </option>
                  )}
                {outputDevices.map((d) => (
                  <option key={d.deviceId} value={d.deviceId}>
                    {d.label || `Audio Device (${d.deviceId.slice(0, 8)})`}
                  </option>
                ))}
              </select>
            </div>

            <div className="space-y-1.5">
              <p className="font-medium text-zinc-500">Streaming Bitrate Quality</p>
              <div
                role="radiogroup"
                aria-label="Streaming Bitrate Quality"
                className="grid grid-cols-2 gap-2"
              >
                {(
                  [
                    { value: "high", label: "High (256 kbps AAC)" },
                    { value: "standard", label: "Standard" },
                  ] as const
                ).map((opt) => {
                  const active = settings.streamingQuality === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      role="radio"
                      aria-checked={active}
                      onClick={() => {
                        musicKit.setStreamingQuality(opt.value);
                        void updateSettings({ streamingQuality: opt.value as StreamingQuality });
                      }}
                      className={`rounded-xl border px-3 py-2 text-xs font-semibold transition-colors ${
                        active
                          ? "border-accent bg-accent/15 text-accent"
                          : "border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.03] text-zinc-600 dark:text-zinc-300"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>

          <div className="space-y-1.5 border-t border-black/5 dark:border-white/10 pt-4">
            <div className="flex items-center justify-between text-xs">
              <label htmlFor="crossfade-slider" className="font-medium text-zinc-700 dark:text-zinc-300">
                Track Transition Fade ({settings.crossfadeSecs}s)
              </label>
              <span className="font-mono text-zinc-500">
                {settings.crossfadeSecs === 0 ? "Off" : `${settings.crossfadeSecs}s ramp`}
              </span>
            </div>
            <input
              id="crossfade-slider"
              type="range"
              aria-label="Track Transition Fade"
              min={0}
              max={12}
              step={1}
              value={settings.crossfadeSecs}
              onChange={(e) =>
                void updateSettings({ crossfadeSecs: parseFloat(e.target.value) })
              }
              className="w-full accent-accent cursor-pointer"
            />
            <p className="text-[11px] text-zinc-500">
              Single-stream volume fade ramp on track switch. Widevine EME plays through one
              protected audio element, so dual-track overlap is not supported by the CDM.
            </p>
          </div>

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <ToggleSwitch
              label="Sound Check (Best-Effort Volume Normalization)"
              description="Caps peak playback gain at an 88% ceiling to tame loud tracks. True ReplayGain/LUFS inspection is bypassed under Widevine EME."
              checked={settings.soundCheck}
              onChange={(checked) => void updateSettings({ soundCheck: checked })}
            />
            <ToggleSwitch
              label="Autoplay Similar Music by Default"
              description="Automatically queue recommended Apple Music tracks when your queue runs low."
              checked={settings.autoplayDefault}
              onChange={(checked) => void updateSettings({ autoplayDefault: checked })}
            />
            <ToggleSwitch
              label="Minimize to System Tray on Close"
              description="Keep Sonora running in the Windows notification tray when the window is closed."
              checked={settings.minimizeToTray}
              onChange={(checked) => void updateSettings({ minimizeToTray: checked })}
            />
          </div>

          {/* 10-Band Graphic Equalizer Summary & Trigger */}
          <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] p-4">
            <div className="space-y-1 min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <SlidersHorizontal weight="light" className="h-4 w-4 text-accent" />
                <p className="text-sm font-semibold">10-Band Graphic Equalizer</p>
                <span className="rounded-full bg-black/5 dark:bg-white/10 px-2 py-0.5 text-[11px] font-medium">
                  {activeEqPreset}
                </span>
              </div>
              <p className="text-xs text-zinc-500">
                {eqDrmBlocked
                  ? "Widevine DRM active: WebView2 CDM bypasses Web Audio DSP filters; output device routing & saved EQ profile remain persisted."
                  : "EQ curve is persisted across restarts and applies to non-DRM streams (Widevine CDM streams bypass Web Audio DSP)."}
              </p>
            </div>
            <button
              type="button"
              onClick={() => setEqOpen(true)}
              className="rounded-full bg-accent px-4 py-2 text-xs font-semibold text-white shrink-0"
            >
              Open Equalizer
            </button>
          </div>
        </div>
      </section>

      {/* Integrations: Discord RPC & Last.fm */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <Plug weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Discord Rich Presence &amp; Last.fm</h2>
          </div>

          <div className="flex flex-wrap gap-6 text-xs">
            <label className="flex items-center gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={settings.discordRpcEnabled}
                onChange={(e) => void updateSettings({ discordRpcEnabled: e.target.checked })}
                className="h-4 w-4 accent-accent"
              />
              <span>
                Enable Discord Rich Presence{" "}
                {intStatus?.hasDiscordClientId ? "(ID Configured)" : "(Needs Client ID)"}
              </span>
            </label>

            <label className="flex items-center gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={settings.lastfmEnabled}
                onChange={(e) => void updateSettings({ lastfmEnabled: e.target.checked })}
                className="h-4 w-4 accent-accent"
              />
              <span>
                Enable Last.fm Scrobbling{" "}
                {intStatus?.isLastfmConnected ? "(Connected)" : "(Not Connected)"}
              </span>
            </label>
          </div>

          <form onSubmit={handleSaveCredentials} className="grid grid-cols-1 md:grid-cols-3 gap-3 text-xs">
            <input
              type="text"
              value={discordId}
              onChange={(e) => setDiscordId(e.target.value)}
              placeholder="Discord App Client ID"
              className="rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] px-3 py-2 font-mono"
            />
            <input
              type="text"
              value={lfmKey}
              onChange={(e) => setLfmKey(e.target.value)}
              placeholder="Last.fm API Key"
              className="rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] px-3 py-2 font-mono"
            />
            <input
              type="password"
              value={lfmSecret}
              onChange={(e) => setLfmSecret(e.target.value)}
              placeholder="Last.fm API Secret"
              className="rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.03] dark:bg-white/[0.04] px-3 py-2 font-mono"
            />
            <div className="md:col-span-3 flex flex-wrap gap-2">
              <button
                type="submit"
                className="rounded-full border border-black/10 dark:border-white/10 px-4 py-1.5 font-semibold hover:bg-black/5 dark:hover:bg-white/10"
              >
                Save API Credentials
              </button>
              <button
                type="button"
                onClick={handleStartLastFm}
                className="rounded-full bg-accent/15 text-accent px-4 py-1.5 font-semibold"
              >
                Authorize Last.fm
              </button>
              {lfmPendingToken && (
                <button
                  type="button"
                  onClick={handleCompleteLastFm}
                  className="rounded-full bg-emerald-600 px-4 py-1.5 font-semibold text-white"
                >
                  Complete Last.fm Connection
                </button>
              )}
              {intStatus?.isLastfmConnected && (
                <button
                  type="button"
                  onClick={async () => {
                    await api.lastfmDisconnect();
                    setIntStatus(await api.getIntegrationStatus());
                  }}
                  className="rounded-full px-4 py-1.5 text-rose-500 hover:bg-rose-500/10"
                >
                  Disconnect Last.fm
                </button>
              )}
            </div>
          </form>
        </div>
      </section>

      {/* Cache Management & Hotkeys */}
      <section className="bezel-shell">
        <div className="bezel-core p-6 space-y-5">
          <div className="flex items-center gap-2.5">
            <Database weight="light" className="h-5 w-5 text-accent" />
            <h2 className="font-display text-lg font-bold">Local SQLite &amp; Artwork Cache</h2>
          </div>

          <div className="space-y-2 text-xs">
            <div className="flex items-center justify-between">
              <p className="text-zinc-500">
                Artwork disk cache: {cacheStats?.fileCount ?? 0} files (
                {((cacheStats?.totalBytes ?? 0) / (1024 * 1024)).toFixed(1)} MB /{" "}
                {settings.artworkCacheLimitMb} MB limit)
              </p>
              <span className="font-mono text-zinc-500">{settings.artworkCacheLimitMb} MB</span>
            </div>
            <input
              type="range"
              aria-label="Artwork cache limit MB"
              min={128}
              max={2048}
              step={128}
              value={settings.artworkCacheLimitMb}
              onChange={(e) =>
                void updateSettings({ artworkCacheLimitMb: Number(e.target.value) })
              }
              className="w-full accent-accent cursor-pointer"
            />
          </div>

          <div className="flex flex-wrap gap-2.5">
            <button
              type="button"
              onClick={() => syncFromApple()}
              disabled={syncing || !status.isSignedIn}
              className="flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 px-4 py-2 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10 disabled:opacity-40"
            >
              <ArrowsClockwise weight="light" className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
              <span>Resync Library SQLite</span>
            </button>

            <button
              type="button"
              onClick={async () => {
                await api.clearAllCaches();
                setCacheStats(await api.getArtworkStats());
                addToast({ type: "info", title: "Caches cleared" });
              }}
              className="flex items-center gap-1.5 rounded-full border border-rose-500/30 px-4 py-2 text-xs font-semibold text-rose-500 hover:bg-rose-500/10"
            >
              <Trash weight="light" className="h-3.5 w-3.5" />
              <span>Clear Local Cache</span>
            </button>
          </div>

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <div className="flex items-center gap-2">
              <Keyboard weight="light" className="h-4 w-4 text-accent" />
              <h3 className="text-sm font-semibold">Global Hotkeys</h3>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 text-xs">
              {Object.entries(settings.hotkeys).map(([action, shortcut]) => (
                <div
                  key={action}
                  className="flex items-center justify-between gap-2 rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.03] px-3 py-2"
                >
                  <span className="text-zinc-600 dark:text-zinc-300">
                    {HOTKEY_LABELS[action] || action}
                  </span>
                  <kbd className="rounded bg-black/10 dark:bg-white/10 px-2 py-0.5 font-mono text-[11px]">
                    {shortcut}
                  </kbd>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* About, Updates & Bug Reports */}
      <section className="space-y-4">
        <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-[0.18em] text-zinc-500">
          <DownloadSimple weight="light" className="h-4 w-4 text-accent" />
          <span>About, Updates &amp; Bug Reports</span>
        </div>

        <div className="bezel-shell p-5 space-y-5 bg-white/60 dark:bg-white/[0.04]">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div>
              <p className="font-display text-lg font-bold text-zinc-900 dark:text-white">
                Sonora v{appVersion}
              </p>
              <p className="text-xs text-zinc-500 dark:text-zinc-400">
                Open-source Apple Music desktop client for Windows 11 (MIT License)
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={checkingUpdate}
                onClick={async () => {
                  setCheckingUpdate(true);
                  try {
                    const res = await api.checkForUpdates();
                    setUpdateResult(res);
                    if (res.updateAvailable) {
                      addToast({
                        type: "info",
                        title: `Update available: v${res.latestVersion}`,
                        detail: "Ready to download and install.",
                      });
                    } else {
                      addToast({
                        type: "success",
                        title: "Sonora is up to date",
                        detail: `Current version v${res.currentVersion}`,
                      });
                    }
                  } catch (err) {
                    addToast({
                      type: "error",
                      title: "Update check failed",
                      detail: String(err),
                    });
                  } finally {
                    setCheckingUpdate(false);
                  }
                }}
                className="flex items-center gap-1.5 rounded-full bg-accent px-4 py-2 text-xs font-semibold text-white shadow-md hover:brightness-110 disabled:opacity-50"
              >
                <ArrowsClockwise
                  weight="bold"
                  className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`}
                />
                <span>{checkingUpdate ? "Checking…" : "Check for Updates"}</span>
              </button>

              {updateResult?.updateAvailable && updateResult.downloadUrl && (
                <button
                  type="button"
                  disabled={installingUpdate}
                  onClick={async () => {
                    if (!updateResult.downloadUrl) return;
                    setInstallingUpdate(true);
                    try {
                      await api.downloadAndInstallUpdate(
                        updateResult.downloadUrl,
                        updateResult.assetName
                      );
                    } catch (err) {
                      addToast({
                        type: "error",
                        title: "Failed to install update",
                        detail: String(err),
                      });
                      setInstallingUpdate(false);
                    }
                  }}
                  className="flex items-center gap-1.5 rounded-full border border-emerald-500/40 bg-emerald-500/15 px-4 py-2 text-xs font-semibold text-emerald-600 dark:text-emerald-300 hover:bg-emerald-500/25 disabled:opacity-50"
                >
                  <DownloadSimple weight="bold" className="h-3.5 w-3.5" />
                  <span>
                    {installingUpdate
                      ? "Downloading…"
                      : `Install v${updateResult.latestVersion}`}
                  </span>
                </button>
              )}

              {updateResult?.releaseUrl && (
                <button
                  type="button"
                  onClick={() =>
                    void openUrl(updateResult.releaseUrl).catch(() => {
                      window.open(updateResult.releaseUrl, "_blank", "noopener,noreferrer");
                    })
                  }
                  className="flex items-center gap-1 rounded-full border border-black/10 dark:border-white/10 px-3 py-2 text-xs font-medium hover:bg-black/5 dark:hover:bg-white/10"
                >
                  <ArrowSquareOut weight="light" className="h-3.5 w-3.5" />
                  <span>Release Notes</span>
                </button>
              )}
            </div>
          </div>

          {updateResult && (
            <div className="rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.03] px-3.5 py-2.5 text-xs">
              <p className="font-semibold text-zinc-900 dark:text-zinc-100">
                {updateResult.updateAvailable
                  ? `New release v${updateResult.latestVersion} is ready (installed: v${updateResult.currentVersion})`
                  : `Up to date on v${updateResult.currentVersion} (latest: v${updateResult.latestVersion})`}
              </p>
              {updateResult.releaseNotes && (
                <p className="mt-1 line-clamp-3 text-[11px] text-zinc-500 dark:text-zinc-400 whitespace-pre-line">
                  {updateResult.releaseNotes}
                </p>
              )}
            </div>
          )}

          <ToggleSwitch
            checked={autoCheckUpdates}
            label="Auto-check for updates on startup"
            description="Checks GitHub Releases silently on launch and offers one-click installation when a new version is published."
            onChange={(next) => {
              setAutoCheckUpdates(next);
              try {
                localStorage.setItem("sonora.autoCheckUpdates", String(next));
              } catch {
                // ignore storage errors
              }
            }}
          />

          <div className="space-y-3 border-t border-black/5 dark:border-white/10 pt-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Bug weight="light" className="h-4 w-4 text-accent" />
                <h3 className="text-sm font-semibold">Diagnostics &amp; Bug Reporting</h3>
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    const report = formatDiagnosticReport(undefined, appVersion);
                    try {
                      await navigator.clipboard?.writeText(report);
                    } catch {
                      // ignore
                    }
                    setCopiedLog(true);
                    addToast({
                      type: "success",
                      title: "Diagnostic log copied",
                      detail: "All Apple tokens and JWTs were redacted.",
                    });
                    window.setTimeout(() => setCopiedLog(false), 2000);
                  }}
                  className="flex items-center gap-1.5 rounded-full border border-black/10 dark:border-white/10 px-3.5 py-1.5 text-xs font-semibold hover:bg-black/5 dark:hover:bg-white/10"
                >
                  {copiedLog ? (
                    <Check weight="bold" className="h-3.5 w-3.5 text-emerald-500" />
                  ) : (
                    <Copy weight="light" className="h-3.5 w-3.5" />
                  )}
                  <span>{copiedLog ? "Log Copied" : "Copy Diagnostic Log"}</span>
                </button>

                <button
                  type="button"
                  onClick={() => {
                    const url = buildBugReportUrl("Bug report from Settings", undefined, appVersion);
                    void openUrl(url).catch(() => {
                      window.open(url, "_blank", "noopener,noreferrer");
                    });
                  }}
                  className="flex items-center gap-1.5 rounded-full border border-rose-500/35 bg-rose-500/10 px-3.5 py-1.5 text-xs font-semibold text-rose-600 dark:text-rose-300 hover:bg-rose-500/20"
                >
                  <Bug weight="bold" className="h-3.5 w-3.5" />
                  <span>Report a Bug</span>
                </button>
              </div>
            </div>

            <div className="rounded-xl border border-black/10 dark:border-white/10 bg-black/[0.02] dark:bg-white/[0.03] p-3 text-xs text-zinc-600 dark:text-zinc-400 space-y-1">
              <p className="font-semibold text-zinc-800 dark:text-zinc-200">
                When to report a bug:
              </p>
              <ul className="list-disc pl-4 space-y-0.5 text-[11px]">
                <li>
                  An error toast (playback, cloud sync, lyrics, or UI crash) repeats after retrying or blocks a core feature.
                </li>
                <li>
                  Audio keeps playing a different track than shown, lyrics freeze, or a page fails to load while online.
                </li>
                <li>
                  Click <strong>Copy Log</strong> or <strong>Report Bug</strong> directly on the error notification (or above) to include redacted diagnostics on GitHub Issues.
                </li>
              </ul>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
