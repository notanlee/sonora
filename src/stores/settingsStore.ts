import { create } from "zustand";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "../lib/tauri";
import type { AppSettings } from "../types/apple";

export const TEXT_SIZE_STOPS = [12, 14, 15, 16, 18, 20, 24] as const;
export const ZOOM_STOPS = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200] as const;

export const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  vibrancy: "mica",
  accentColor: "#FA2D48",
  animatedArtwork: true,
  crossfadeSecs: 0,
  soundCheck: true,
  minimizeToTray: true,
  discordRpcEnabled: false,
  lastfmEnabled: false,
  artworkCacheLimitMb: 512,
  hotkeys: {
    play_pause: "MediaPlayPause",
    next: "MediaTrackNext",
    previous: "MediaTrackPrevious",
    volume_up: "CommandOrControl+Alt+Up",
    volume_down: "CommandOrControl+Alt+Down",
    favorite: "CommandOrControl+Alt+L",
    mini_player: "CommandOrControl+Alt+M",
  },
  textSizePx: 16,
  uiDensity: "default",
  trackDisplay: "default",
  zoomLevel: 100,
  saturation: 100,
  saturationCustomColors: false,
  highContrast: false,
  syncContrast: true,
  hdrMode: "full",
  ambientBackground: true,
  playerBarLayout: "floating",
  streamingQuality: "high",
  audioOutputDeviceId: "",
  autoplayDefault: true,
  eqGains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
};

function parseHexRgb(hex: unknown): [number, number, number] {
  if (typeof hex !== "string") return [250, 45, 72];
  let clean = hex.replace("#", "").trim();
  if (clean.length === 3) {
    clean = clean
      .split("")
      .map((ch) => ch + ch)
      .join("");
  }
  if (clean.length !== 6) return [250, 45, 72];
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return [250, 45, 72];
  return [r, g, b];
}

function desaturateRgb(
  rgb: [number, number, number],
  saturationPct: number
): [number, number, number] {
  const t = Math.max(0, Math.min(100, saturationPct)) / 100;
  const [r, g, b] = rgb;
  const lum = 0.299 * r + 0.587 * g + 0.114 * b;
  return [
    Math.round(lum + (r - lum) * t),
    Math.round(lum + (g - lum) * t),
    Math.round(lum + (b - lum) * t),
  ];
}

const VALID_THEMES = new Set<AppSettings["theme"]>(["system", "dark", "light"]);
const VALID_VIBRANCY = new Set<AppSettings["vibrancy"]>(["mica", "acrylic", "none"]);
const VALID_UI_DENSITY = new Set<AppSettings["uiDensity"]>(["compact", "default", "spacious"]);
const VALID_TRACK_DISPLAY = new Set<AppSettings["trackDisplay"]>(["default", "compact"]);
const VALID_HDR_MODES = new Set<AppSettings["hdrMode"]>(["full", "standard"]);
const VALID_PLAYER_BAR_LAYOUTS = new Set<AppSettings["playerBarLayout"]>(["floating", "docked"]);
const VALID_STREAMING_QUALITIES = new Set<AppSettings["streamingQuality"]>(["high", "standard"]);

function pickEnum<T extends string>(value: unknown, allowed: Set<T>, fallback: T): T {
  return typeof value === "string" && allowed.has(value as T) ? (value as T) : fallback;
}

function mergeSettings(raw?: Partial<AppSettings> | null): AppSettings {
  const s: Partial<AppSettings> =
    raw && typeof raw === "object" && !Array.isArray(raw) ? raw : {};

  const safeHotkeys =
    s.hotkeys && typeof s.hotkeys === "object" && !Array.isArray(s.hotkeys)
      ? s.hotkeys
      : undefined;

  const textSizePx =
    typeof s.textSizePx === "number" && Number.isFinite(s.textSizePx)
      ? Math.max(12, Math.min(24, Math.round(s.textSizePx)))
      : DEFAULT_SETTINGS.textSizePx;

  const zoomLevel =
    typeof s.zoomLevel === "number" && Number.isFinite(s.zoomLevel)
      ? Math.max(50, Math.min(200, Math.round(s.zoomLevel)))
      : DEFAULT_SETTINGS.zoomLevel;

  const saturation =
    typeof s.saturation === "number" && Number.isFinite(s.saturation)
      ? Math.max(0, Math.min(100, Math.round(s.saturation)))
      : DEFAULT_SETTINGS.saturation;

  const accentColor =
    typeof s.accentColor === "string" && /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(s.accentColor.trim())
      ? s.accentColor.trim()
      : DEFAULT_SETTINGS.accentColor;

  const eqGains =
    Array.isArray(s.eqGains) && s.eqGains.length === 10
      ? s.eqGains.map((g) =>
          typeof g === "number" && Number.isFinite(g) ? Math.max(-12, Math.min(12, g)) : 0
        )
      : [...DEFAULT_SETTINGS.eqGains];

  return {
    ...DEFAULT_SETTINGS,
    ...s,
    theme: pickEnum(s.theme, VALID_THEMES, DEFAULT_SETTINGS.theme),
    vibrancy: pickEnum(s.vibrancy, VALID_VIBRANCY, DEFAULT_SETTINGS.vibrancy),
    accentColor,
    textSizePx,
    uiDensity: pickEnum(s.uiDensity, VALID_UI_DENSITY, DEFAULT_SETTINGS.uiDensity),
    trackDisplay: pickEnum(s.trackDisplay, VALID_TRACK_DISPLAY, DEFAULT_SETTINGS.trackDisplay),
    zoomLevel,
    saturation,
    hdrMode: pickEnum(s.hdrMode, VALID_HDR_MODES, DEFAULT_SETTINGS.hdrMode),
    playerBarLayout: pickEnum(
      s.playerBarLayout,
      VALID_PLAYER_BAR_LAYOUTS,
      DEFAULT_SETTINGS.playerBarLayout
    ),
    streamingQuality: pickEnum(
      s.streamingQuality,
      VALID_STREAMING_QUALITIES,
      DEFAULT_SETTINGS.streamingQuality
    ),
    audioOutputDeviceId:
      typeof s.audioOutputDeviceId === "string"
        ? s.audioOutputDeviceId
        : DEFAULT_SETTINGS.audioOutputDeviceId,
    hotkeys: {
      ...DEFAULT_SETTINGS.hotkeys,
      ...(safeHotkeys || {}),
    },
    eqGains,
  };
}

let mediaListenersRegistered = false;

function ensureMediaListeners() {
  if (mediaListenersRegistered) return;
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
  mediaListenersRegistered = true;

  const handleMediaChange = () => {
    applyThemeToDocument(useSettingsStore.getState().settings);
  };

  for (const query of ["(prefers-color-scheme: dark)", "(prefers-contrast: more)"]) {
    try {
      const mql = window.matchMedia(query);
      if (mql && typeof mql.addEventListener === "function") {
        mql.addEventListener("change", handleMediaChange);
      }
    } catch {
      // Ignore environments with partial matchMedia mocks
    }
  }
}

export function applyThemeToDocument(settings: AppSettings) {
  if (typeof document === "undefined") return;
  ensureMediaListeners();

  const root = document.documentElement;
  const hasMatchMedia =
    typeof window !== "undefined" && typeof window.matchMedia === "function";

  const prefersDark = hasMatchMedia
    ? Boolean(window.matchMedia("(prefers-color-scheme: dark)")?.matches)
    : false;
  const isDark =
    settings.theme === "dark" || (settings.theme === "system" && prefersDark);
  root.classList.toggle("dark", isDark);

  // Text readability (12px..24px)
  const rawTextSize = Number.isFinite(settings.textSizePx) ? settings.textSizePx : 16;
  const textSizePx = Math.max(12, Math.min(24, Math.round(rawTextSize)));
  root.style.setProperty("--sonora-text-size", `${textSizePx}px`);
  root.style.fontSize = `${textSizePx}px`;

  // Visual density & track display
  const density =
    settings.uiDensity === "compact" || settings.uiDensity === "spacious"
      ? settings.uiDensity
      : "default";
  const trackDisplay = settings.trackDisplay === "compact" ? "compact" : "default";
  root.dataset.density = density;
  root.dataset.trackDisplay = trackDisplay;

  // Native WebView2 Zoom (50..200) - never apply CSS zoom on html
  const rawZoom = Number.isFinite(settings.zoomLevel) ? settings.zoomLevel : 100;
  const clampedZoom = Math.max(50, Math.min(200, Math.round(rawZoom)));
  root.dataset.zoom = String(clampedZoom);
  root.style.setProperty("--sonora-zoom", String(clampedZoom / 100));
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    try {
      void getCurrentWebview()
        .setZoom(clampedZoom / 100)
        .catch(() => {});
    } catch {
      // Ignore non-Tauri or test environment errors
    }
  }

  // Non-filter token-based saturation (preserves media/artwork 100% vibrant)
  const rawSat = Number.isFinite(settings.saturation) ? settings.saturation : 100;
  const clampedSat = Math.max(0, Math.min(100, Math.round(rawSat)));
  const rawRgb = parseHexRgb(settings.accentColor);
  const satRgb = desaturateRgb(rawRgb, clampedSat);
  const accentRgb = settings.saturationCustomColors ? satRgb : rawRgb;

  root.style.setProperty("--ui-saturation", `${clampedSat}%`);
  root.style.setProperty("--chrome-sat-pct", `${clampedSat}%`);
  root.style.setProperty("--accent-rgb-raw", `${rawRgb[0]} ${rawRgb[1]} ${rawRgb[2]}`);
  root.style.setProperty("--chrome-accent-rgb", `${satRgb[0]} ${satRgb[1]} ${satRgb[2]}`);
  root.style.setProperty("--accent-rgb", `${accentRgb[0]} ${accentRgb[1]} ${accentRgb[2]}`);

  // High contrast & OS sync contrast
  const osMoreContrast =
    Boolean(settings.syncContrast) &&
    hasMatchMedia &&
    Boolean(window.matchMedia("(prefers-contrast: more)")?.matches);
  root.classList.toggle("high-contrast", Boolean(settings.highContrast || osMoreContrast));

  // HDR range
  const hdrMode = settings.hdrMode === "standard" ? "standard" : "full";
  root.dataset.hdr = hdrMode;
}

interface SettingsState {
  settings: AppSettings;
  loaded: boolean;
  loadSettings: () => Promise<void>;
  updateSettings: (patch: Partial<AppSettings>) => Promise<void>;
}

export const useSettingsStore = create<SettingsState>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,

  loadSettings: async () => {
    try {
      const s = await api.getSettings();
      const merged = mergeSettings(s);
      applyThemeToDocument(merged);
      set({ settings: merged, loaded: true });
    } catch {
      applyThemeToDocument(DEFAULT_SETTINGS);
      set({ settings: DEFAULT_SETTINGS, loaded: true });
    }
  },

  updateSettings: async (patch) => {
    const current = get().settings;
    const next = mergeSettings({
      ...current,
      ...patch,
      hotkeys: patch.hotkeys
        ? { ...current.hotkeys, ...patch.hotkeys }
        : current.hotkeys,
    });
    applyThemeToDocument(next);
    set({ settings: next });
    await api.saveSettings(next);
  },
}));
