import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const setZoomMock = vi.fn().mockResolvedValue(undefined);

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: setZoomMock,
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    isMaximized: vi.fn().mockResolvedValue(false),
    onResized: vi.fn().mockResolvedValue(() => {}),
    isFullscreen: vi.fn().mockResolvedValue(false),
    setFullscreen: vi.fn().mockResolvedValue(undefined),
    minimize: vi.fn().mockResolvedValue(undefined),
    toggleMaximize: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: vi.fn().mockResolvedValue(undefined),
}));

import App from "../App";
import { SettingsPage } from "../pages/SettingsPage";
import { EqualizerModal } from "../components/EqualizerModal";
import { api } from "../lib/tauri";
import { musicKit } from "../lib/musickit";
import {
  DEFAULT_SETTINGS,
  ZOOM_STOPS,
  applyThemeToDocument,
  useSettingsStore,
} from "../stores/settingsStore";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

describe("R4 — Customization, Spacing, Zoom Shortcuts & Audio Options", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    setZoomMock.mockClear();
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    document.documentElement.className = "";
    document.documentElement.removeAttribute("data-density");
    document.documentElement.removeAttribute("data-track-display");
    document.documentElement.removeAttribute("data-zoom");
    document.documentElement.removeAttribute("data-hdr");
    document.documentElement.style.cssText = "";

    useSettingsStore.setState({
      settings: { ...DEFAULT_SETTINGS, hotkeys: { ...DEFAULT_SETTINGS.hotkeys } },
      loaded: false,
    });
    useUiStore.setState({ isEqOpen: false });
  });

  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  describe("settingsStore", () => {
    it("loadSettings merges legacy partial SQLite settings cleanly with DEFAULT_SETTINGS", async () => {
      const legacyPartial = {
        theme: "light",
        vibrancy: "acrylic",
        accentColor: "#6366F1",
        crossfadeSecs: 5,
        hotkeys: {
          play_pause: "Space",
        },
      };

      vi.spyOn(api, "getSettings").mockResolvedValue(legacyPartial as never);

      await useSettingsStore.getState().loadSettings();

      const { settings, loaded } = useSettingsStore.getState();
      expect(loaded).toBe(true);
      expect(settings.theme).toBe("light");
      expect(settings.vibrancy).toBe("acrylic");
      expect(settings.accentColor).toBe("#6366F1");
      expect(settings.crossfadeSecs).toBe(5);
      // Merged nested hotkeys preserve legacy override + keep defaults
      expect(settings.hotkeys.play_pause).toBe("Space");
      expect(settings.hotkeys.next).toBe(DEFAULT_SETTINGS.hotkeys.next);
      // Missing R4 fields fall back cleanly to DEFAULT_SETTINGS
      expect(settings.textSizePx).toBe(16);
      expect(settings.uiDensity).toBe("default");
      expect(settings.trackDisplay).toBe("default");
      expect(settings.zoomLevel).toBe(100);
      expect(settings.saturation).toBe(100);
      expect(settings.hdrMode).toBe("full");
      expect(settings.playerBarLayout).toBe("floating");
      expect(settings.streamingQuality).toBe("high");
      expect(settings.eqGains).toEqual([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    });

    it("applyThemeToDocument applies text size, density, native zoom without CSS zoom, non-filter saturation, contrast sync, and HDR", () => {
      (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};

      // Mock prefers-contrast: more
      vi.spyOn(window, "matchMedia").mockImplementation((query: string) => ({
        matches: query === "(prefers-contrast: more)",
        media: query,
        onchange: null,
        addListener: vi.fn(),
        removeListener: vi.fn(),
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        dispatchEvent: vi.fn(),
      }));

      applyThemeToDocument({
        ...DEFAULT_SETTINGS,
        accentColor: "#FA2D48",
        textSizePx: 20,
        uiDensity: "spacious",
        trackDisplay: "compact",
        zoomLevel: 125,
        saturation: 40,
        saturationCustomColors: false,
        highContrast: false,
        syncContrast: true,
        hdrMode: "standard",
      });

      const root = document.documentElement;
      expect(root.style.getPropertyValue("--sonora-text-size")).toBe("20px");
      expect(root.style.fontSize).toBe("20px");
      expect(root.dataset.density).toBe("spacious");
      expect(root.dataset.trackDisplay).toBe("compact");
      expect(root.dataset.zoom).toBe("125");
      expect(root.style.getPropertyValue("--sonora-zoom")).toBe("1.25");
      expect(root.style.zoom).toBe("");
      expect(setZoomMock).toHaveBeenCalledWith(1.25);

      // Token-based saturation: never uses CSS filter: saturate(...) on root/body
      expect(root.style.filter).toBe("");
      expect(document.body.style.filter).toBe("");
      expect(root.style.getPropertyValue("--ui-saturation")).toBe("40%");
      // Custom colors off -> --accent-rgb stays vibrant raw RGB
      expect(root.style.getPropertyValue("--accent-rgb")).toBe("250 45 72");
      expect(root.style.getPropertyValue("--chrome-accent-rgb")).not.toBe("250 45 72");

      // Synced OS prefers-contrast: more enables high-contrast
      expect(root.classList.contains("high-contrast")).toBe(true);
      expect(root.dataset.hdr).toBe("standard");

      // When saturationCustomColors is true, --accent-rgb also desaturates
      applyThemeToDocument({
        ...DEFAULT_SETTINGS,
        accentColor: "#FA2D48",
        saturation: 0,
        saturationCustomColors: true,
        highContrast: false,
        syncContrast: false,
        hdrMode: "full",
      });
      expect(root.style.getPropertyValue("--accent-rgb")).toBe("109 109 109");
      expect(root.classList.contains("high-contrast")).toBe(false);
      expect(root.dataset.hdr).toBe("full");
    });

    it("sanitizes corrupt SQLite settings cleanly during loadSettings", async () => {
      const corrupt = {
        textSizePx: 0,
        zoomLevel: 999,
        saturation: -5,
        accentColor: null,
        hotkeys: ["bad"],
        eqGains: [null, null, null, null, null, null, null, null, null, null],
        uiDensity: "invalid",
      };

      vi.spyOn(api, "getSettings").mockResolvedValue(corrupt as never);

      await useSettingsStore.getState().loadSettings();

      const { settings, loaded } = useSettingsStore.getState();
      expect(loaded).toBe(true);
      expect(settings.textSizePx).toBe(12);
      expect(settings.zoomLevel).toBe(200);
      expect(settings.saturation).toBe(0);
      expect(settings.accentColor).toBe(DEFAULT_SETTINGS.accentColor);
      expect(Array.isArray(settings.hotkeys)).toBe(false);
      expect(settings.hotkeys).toEqual(DEFAULT_SETTINGS.hotkeys);
      expect(settings.eqGains).toEqual([0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
      expect(settings.uiDensity).toBe("default");
    });
  });

  describe("App Ctrl + +/-/0 zoom keyboard shortcuts", () => {
    it("steps zoomLevel along ZOOM_STOPS on Ctrl+=, Ctrl+-, and resets to 100 on Ctrl+0", async () => {
      vi.spyOn(api, "getSettings").mockResolvedValue({ ...DEFAULT_SETTINGS });
      const saveSpy = vi.spyOn(api, "saveSettings").mockResolvedValue(undefined);
      vi.spyOn(api, "getAuthStatus").mockResolvedValue({
        hasDeveloperToken: false,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: false,
        storefront: "us",
      });
      vi.spyOn(api, "getMusicKitCredentials").mockRejectedValue(new Error("not signed in"));
      vi.spyOn(api, "getCachedLibraryTracks").mockResolvedValue([]);
      vi.spyOn(api, "getCachedLibraryResources").mockResolvedValue([]);
      vi.spyOn(api, "getHomeFeed").mockResolvedValue({
        recommendations: [],
        recentlyPlayed: [],
        heavyRotation: [],
      });

      render(<App />);

      await waitFor(() => {
        expect(useSettingsStore.getState().loaded).toBe(true);
      });

      expect(useSettingsStore.getState().settings.zoomLevel).toBe(100);
      const idx100 = ZOOM_STOPS.indexOf(100);

      // Ctrl + = -> 110
      await act(async () => {
        window.dispatchEvent(
          new KeyboardEvent("keydown", { key: "=", code: "Equal", ctrlKey: true })
        );
      });
      expect(useSettingsStore.getState().settings.zoomLevel).toBe(ZOOM_STOPS[idx100 + 1]);

      // Ctrl + + -> 125
      await act(async () => {
        window.dispatchEvent(
          new KeyboardEvent("keydown", { key: "+", code: "NumpadAdd", ctrlKey: true })
        );
      });
      expect(useSettingsStore.getState().settings.zoomLevel).toBe(ZOOM_STOPS[idx100 + 2]);

      // Ctrl + - -> 110
      await act(async () => {
        window.dispatchEvent(
          new KeyboardEvent("keydown", { key: "-", code: "Minus", ctrlKey: true })
        );
      });
      expect(useSettingsStore.getState().settings.zoomLevel).toBe(ZOOM_STOPS[idx100 + 1]);

      // Ctrl + 0 -> 100
      await act(async () => {
        window.dispatchEvent(
          new KeyboardEvent("keydown", { key: "0", code: "Digit0", ctrlKey: true })
        );
      });
      expect(useSettingsStore.getState().settings.zoomLevel).toBe(100);
      expect(saveSpy).toHaveBeenCalled();
    });
  });

  describe("SettingsPage UI controls & persistence", () => {
    it("renders and updates all Discord-style customization, layout, and audio controls", async () => {
      const saveSpy = vi.spyOn(api, "saveSettings").mockResolvedValue(undefined);
      vi.spyOn(api, "getArtworkStats").mockResolvedValue({
        fileCount: 3,
        totalBytes: 1024 * 1024,
        dirPath: "C:\\cache",
      });
      vi.spyOn(api, "getIntegrationStatus").mockResolvedValue({
        hasDiscordClientId: false,
        hasLastfmKeys: false,
        isLastfmConnected: false,
      });
      vi.spyOn(musicKit, "checkWidevineSupport").mockResolvedValue({
        supported: true,
        detail: "Widevine CDM active",
      });
      vi.spyOn(musicKit, "listOutputDevices").mockResolvedValue([
        {
          deviceId: "dev-usb-dac",
          groupId: "g1",
          kind: "audiooutput",
          label: "USB Hi-Fi DAC",
          toJSON: () => ({}),
        } as MediaDeviceInfo,
      ]);
      const setOutputDeviceSpy = vi
        .spyOn(musicKit, "setOutputDevice")
        .mockResolvedValue(true);
      const setQualitySpy = vi.spyOn(musicKit, "setStreamingQuality");

      render(<SettingsPage />);

      await waitFor(() => {
        expect(screen.getByRole("option", { name: "USB Hi-Fi DAC" })).toBeInTheDocument();
      });

      // 1. Text Readability (12-24px)
      fireEvent.click(screen.getByRole("button", { name: "20px" }));
      expect(useSettingsStore.getState().settings.textSizePx).toBe(20);
      expect(document.documentElement.style.fontSize).toBe("20px");

      // 2. Visual Density (Compact / Default / Spacious) + Track List Display (Default / Compact)
      const uiDensityGroup = screen.getByRole("radiogroup", { name: "UI Density" });
      fireEvent.click(uiDensityGroup.querySelectorAll('[role="radio"]')[2]); // Spacious
      expect(useSettingsStore.getState().settings.uiDensity).toBe("spacious");
      expect(document.documentElement.dataset.density).toBe("spacious");

      const trackDisplayGroup = screen.getByRole("radiogroup", { name: "Track List Display" });
      fireEvent.click(trackDisplayGroup.querySelectorAll('[role="radio"]')[1]); // Compact
      expect(useSettingsStore.getState().settings.trackDisplay).toBe("compact");
      expect(document.documentElement.dataset.trackDisplay).toBe("compact");

      // 3. Zoom Level (50%-200%)
      fireEvent.click(screen.getByRole("button", { name: "150%" }));
      expect(useSettingsStore.getState().settings.zoomLevel).toBe(150);
      expect(document.documentElement.dataset.zoom).toBe("150");

      // 4. Saturation (0%-100%) + Custom Colors toggle
      const satSlider = screen.getByRole("slider", { name: "Color saturation" });
      fireEvent.change(satSlider, { target: { value: "60" } });
      expect(useSettingsStore.getState().settings.saturation).toBe(60);
      expect(document.documentElement.style.filter).not.toContain("saturate");
      expect(document.body.style.filter).not.toContain("saturate");
      document.querySelectorAll(".bezel-shell").forEach((el) => {
        expect(getComputedStyle(el).filter).not.toContain("saturate");
      });

      fireEvent.click(
        screen.getByRole("switch", { name: "Apply saturation setting to custom colors" })
      );
      expect(useSettingsStore.getState().settings.saturationCustomColors).toBe(true);

      // 5. High Contrast & Sync Contrast
      fireEvent.click(screen.getByRole("switch", { name: "Enable High Contrast Mode" }));
      expect(useSettingsStore.getState().settings.highContrast).toBe(true);
      expect(document.documentElement.classList.contains("high-contrast")).toBe(true);

      fireEvent.click(screen.getByRole("switch", { name: "Sync contrast settings" }));
      expect(useSettingsStore.getState().settings.syncContrast).toBe(false);

      // 6. HDR (Full Dynamic Range / Standard Range)
      const hdrGroup = screen.getByRole("radiogroup", { name: "High Dynamic Range" });
      fireEvent.click(hdrGroup.querySelectorAll('[role="radio"]')[1]); // Standard Range
      expect(useSettingsStore.getState().settings.hdrMode).toBe("standard");
      expect(document.documentElement.dataset.hdr).toBe("standard");

      // 7. Ambient Background & Player Bar Layout
      fireEvent.click(screen.getByRole("switch", { name: "Ambient Mesh Background" }));
      expect(useSettingsStore.getState().settings.ambientBackground).toBe(false);

      const layoutGroup = screen.getByRole("radiogroup", { name: "Player Bar Layout" });
      fireEvent.click(layoutGroup.querySelectorAll('[role="radio"]')[1]); // Docked Bar
      expect(useSettingsStore.getState().settings.playerBarLayout).toBe("docked");

      // 8. Audio options: Output Device, Streaming Quality, Crossfade, Sound Check, Autoplay, EQ trigger
      await act(async () => {
        fireEvent.change(screen.getByLabelText("Audio Output Device"), {
          target: { value: "dev-usb-dac" },
        });
      });
      expect(useSettingsStore.getState().settings.audioOutputDeviceId).toBe("dev-usb-dac");
      expect(setOutputDeviceSpy).toHaveBeenCalledWith("dev-usb-dac");

      const qualityGroup = screen.getByRole("radiogroup", {
        name: "Streaming Bitrate Quality",
      });
      fireEvent.click(qualityGroup.querySelectorAll('[role="radio"]')[1]); // Standard
      expect(useSettingsStore.getState().settings.streamingQuality).toBe("standard");
      expect(setQualitySpy).toHaveBeenCalledWith("standard");

      fireEvent.change(screen.getByRole("slider", { name: "Track Transition Fade" }), {
        target: { value: "6" },
      });
      expect(useSettingsStore.getState().settings.crossfadeSecs).toBe(6);

      fireEvent.click(
        screen.getByRole("switch", {
          name: "Sound Check (Best-Effort Volume Normalization)",
        })
      );
      expect(useSettingsStore.getState().settings.soundCheck).toBe(false);

      fireEvent.click(
        screen.getByRole("switch", { name: "Autoplay Similar Music by Default" })
      );
      expect(useSettingsStore.getState().settings.autoplayDefault).toBe(false);

      fireEvent.click(screen.getByRole("button", { name: "Open Equalizer" }));
      expect(useUiStore.getState().isEqOpen).toBe(true);

      // Persisted via api.saveSettings
      expect(saveSpy).toHaveBeenCalled();
      const lastSaved = saveSpy.mock.calls[saveSpy.mock.calls.length - 1][0];
      expect(lastSaved).toMatchObject({
        textSizePx: 20,
        uiDensity: "spacious",
        trackDisplay: "compact",
        zoomLevel: 150,
        saturation: 60,
        saturationCustomColors: true,
        highContrast: true,
        syncContrast: false,
        hdrMode: "standard",
        ambientBackground: false,
        playerBarLayout: "docked",
        audioOutputDeviceId: "dev-usb-dac",
        streamingQuality: "standard",
        crossfadeSecs: 6,
        soundCheck: false,
        autoplayDefault: false,
      });
    });

    it("renders and selects 'Saved Device (Disconnected)' fallback option in SettingsPage and EqualizerModal when audioOutputDeviceId is missing", async () => {
      useSettingsStore.setState({
        settings: {
          ...DEFAULT_SETTINGS,
          audioOutputDeviceId: "missing-usb-dac",
        },
        loaded: true,
      });
      useUiStore.setState({ isEqOpen: true });

      vi.spyOn(api, "getArtworkStats").mockResolvedValue({
        fileCount: 0,
        totalBytes: 0,
        dirPath: "C:\\cache",
      });
      vi.spyOn(api, "getIntegrationStatus").mockResolvedValue({
        hasDiscordClientId: false,
        hasLastfmKeys: false,
        isLastfmConnected: false,
      });
      vi.spyOn(musicKit, "checkWidevineSupport").mockResolvedValue({
        supported: true,
        detail: "Widevine CDM active",
      });
      vi.spyOn(musicKit, "listOutputDevices").mockResolvedValue([
        {
          deviceId: "speakers-1",
          groupId: "g1",
          kind: "audiooutput",
          label: "Realtek Speakers",
          toJSON: () => ({}),
        } as MediaDeviceInfo,
      ]);

      render(
        <>
          <SettingsPage />
          <EqualizerModal />
        </>
      );

      await waitFor(() => {
        expect(screen.getAllByRole("option", { name: "Realtek Speakers" })).toHaveLength(2);
      });

      const settingsSelect = screen.getByLabelText("Audio Output Device") as HTMLSelectElement;
      const eqSelect = screen.getByLabelText("Audio output device") as HTMLSelectElement;

      for (const select of [settingsSelect, eqSelect]) {
        expect(select.value).toBe("missing-usb-dac");
        const fallbackOpt = Array.from(select.options).find(
          (o) => o.value === "missing-usb-dac"
        );
        expect(fallbackOpt).toBeTruthy();
        expect(fallbackOpt?.textContent).toBe("Saved Device (Disconnected)");
      }
    });
  });

  describe("crossfadeSecs superseded playTracks regression", () => {
    it("does not let a superseded failing playTracks call cancel or reset the newer call's fade ramp", async () => {
      vi.useFakeTimers();
      try {
        useSettingsStore.setState({
          settings: {
            ...DEFAULT_SETTINGS,
            crossfadeSecs: 4,
            soundCheck: false,
            autoplayDefault: false,
            lastfmEnabled: false,
          },
          loaded: true,
        });
        usePlaybackStore.setState({
          currentTrack: null,
          isPlaying: false,
          isMuted: false,
          volume: 0.8,
          autoplay: false,
        });

        vi.spyOn(api, "fetchTrackLyrics").mockResolvedValue({
          source: "none",
          isSynced: false,
          isSyllableSynced: false,
          lines: [],
          plainText: null,
        });
        vi.spyOn(api, "updateSmtc").mockResolvedValue(undefined);
        vi.spyOn(api, "updateDiscordPresence").mockResolvedValue(undefined);
        vi.spyOn(api, "broadcastPlaybackState").mockResolvedValue(undefined);

        let rejectFirst!: (err: Error) => void;
        const firstPlayPromise = new Promise<void>((_resolve, reject) => {
          rejectFirst = reject;
        });

        const playQueueSpy = vi
          .spyOn(musicKit, "playQueue")
          .mockImplementationOnce(() => firstPlayPromise)
          .mockImplementationOnce(() => Promise.resolve());
        vi.spyOn(musicKit, "setStreamingQuality").mockImplementation(() => {});
        vi.spyOn(musicKit, "setEqGains").mockImplementation(() => {});
        const setVolumeSpy = vi.spyOn(musicKit, "setVolume").mockImplementation(() => {});

        const trackA = {
          id: "track-a",
          catalogId: "track-a",
          title: "Track A",
          artist: "Artist A",
          album: "Album A",
          artworkUrl: "",
          durationMs: 180000,
        };
        const trackB = {
          id: "track-b",
          catalogId: "track-b",
          title: "Track B",
          artist: "Artist B",
          album: "Album B",
          artworkUrl: "",
          durationMs: 180000,
        };

        const p1 = usePlaybackStore.getState().playTracks([trackA], 0);
        const p2 = usePlaybackStore.getState().playTracks([trackB], 0);

        // Advance past fadeOutBeforeSwitch (<= 320ms) so p2 reaches playQueue and starts rampVolumeIn
        await act(async () => {
          await vi.advanceTimersByTimeAsync(350);
          await p2;
        });

        expect(playQueueSpy).toHaveBeenCalledTimes(2);
        expect(usePlaybackStore.getState().currentTrack?.id).toBe("track-b");
        expect(usePlaybackStore.getState().isPlaying).toBe(true);

        // Clear earlier volume calls so we only observe what happens during p1's rejection + p2's fade interval
        setVolumeSpy.mockClear();

        // Superseded call 1 rejects after call 2 started its fade ramp
        await act(async () => {
          rejectFirst(new Error("superseded playQueue failure"));
          await p1;
        });

        // p1's catch must NOT reset isPlaying to false or jump volume to 0.8
        expect(usePlaybackStore.getState().isPlaying).toBe(true);
        expect(usePlaybackStore.getState().currentTrack?.id).toBe("track-b");
        expect(setVolumeSpy).not.toHaveBeenCalled();

        // Advance timers so p2's active fade ramp runs smoothly to target volume 0.8
        await act(async () => {
          await vi.advanceTimersByTimeAsync(2000);
        });

        const volumes = setVolumeSpy.mock.calls.map((c) => c[0]);
        expect(volumes.length).toBeGreaterThan(2);
        expect(volumes[volumes.length - 1]).toBeCloseTo(0.8, 5);
      } finally {
        vi.useRealTimers();
      }
    });
  });
});
