import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { openUrlMock } = vi.hoisted(() => ({
  openUrlMock: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: openUrlMock,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("../lib/musickit", () => ({
  musicKit: {
    checkWidevineSupport: vi.fn().mockResolvedValue({ supported: true, keySystem: "com.widevine.alpha" }),
    listOutputDevices: vi.fn().mockResolvedValue([]),
    setAudioOutputDevice: vi.fn().mockResolvedValue(undefined),
    setStreamingQuality: vi.fn(),
    setEqGains: vi.fn(),
    isEqDrmBlocked: vi.fn().mockReturnValue(true),
    getEqState: vi.fn().mockReturnValue({ active: false, reason: "Widevine EME isolated" }),
  },
}));

import { ToastContainer } from "../components/ToastContainer";
import { SettingsPage } from "../pages/SettingsPage";
import {
  clearDiagnosticEntries,
  formatDiagnosticReport,
  getDiagnosticEntries,
  recordDiagnosticError,
  sanitizeSensitiveText,
} from "../lib/diagnostics";
import { api } from "../lib/tauri";
import { useAuthStore } from "../stores/authStore";
import { useLibraryStore } from "../stores/libraryStore";
import { DEFAULT_SETTINGS, useSettingsStore } from "../stores/settingsStore";
import { useUiStore } from "../stores/uiStore";

describe("Updater, Version Display & Error Diagnostics", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    openUrlMock.mockClear();
    clearDiagnosticEntries();
    useUiStore.setState({ toasts: [] });
    useSettingsStore.setState({ settings: { ...DEFAULT_SETTINGS }, loaded: true });
    useAuthStore.setState({
      status: {
        hasDeveloperToken: true,
        developerTokenExp: null,
        developerTokenIss: null,
        isSignedIn: true,
        storefront: "us",
      },
    });
    useLibraryStore.setState({ syncing: false });

    Object.assign(navigator, {
      clipboard: {
        writeText: vi.fn().mockResolvedValue(undefined),
      },
    });
  });

  it("redacts Bearer tokens, JWTs, and media-user-token headers from diagnostic logs", () => {
    const raw =
      "Request failed Bearer secret-bearer-123 eyJhbGciOiJFUzI1NiJ9.eyJpc3MiOiJ0ZXN0In0.sig12345 media-user-token=mySecretToken99";
    const sanitized = sanitizeSensitiveText(raw);
    expect(sanitized).not.toContain("secret-bearer-123");
    expect(sanitized).not.toContain("eyJhbGciOiJFUzI1NiJ9");
    expect(sanitized).not.toContain("mySecretToken99");
    expect(sanitized).toContain("[REDACTED]");
    expect(sanitized).toContain("[JWT_REDACTED]");

    recordDiagnosticError("toast", "Sync error", raw);
    const entries = getDiagnosticEntries();
    expect(entries).toHaveLength(1);
    const report = formatDiagnosticReport({ title: "Sync error", detail: raw }, "0.1.0");
    expect(report).toContain("Version: v0.1.0");
    expect(report).toContain("When & How to Report a Bug");
    expect(report).not.toContain("mySecretToken99");
  });

  it("renders Copy Log and Report Bug controls on error toasts", async () => {
    vi.spyOn(api, "getAppVersion").mockResolvedValue("0.1.0");

    render(<ToastContainer />);

    act(() => {
      useUiStore.getState().addToast({
        type: "error",
        title: "Playback error",
        detail: "Failed with token eyJhbGciOiJFUzI1NiJ9.eyJhIjoxfQ.sig12345",
      });
    });

    await screen.findByText("Playback error");
    const copyBtn = screen.getByRole("button", { name: /copy log/i });
    const reportBtn = screen.getByRole("button", { name: /report bug/i });

    await act(async () => {
      fireEvent.click(copyBtn);
    });

    expect(navigator.clipboard.writeText).toHaveBeenCalledTimes(1);
    const copiedText = vi.mocked(navigator.clipboard.writeText).mock.calls[0][0];
    expect(copiedText).toContain("Playback error");
    expect(copiedText).toContain("[JWT_REDACTED]");

    await act(async () => {
      fireEvent.click(reportBtn);
    });

    await waitFor(() => {
      expect(openUrlMock).toHaveBeenCalledTimes(1);
    });
    expect(openUrlMock.mock.calls[0][0]).toContain("https://github.com/notanlee/sonora/issues/new");
  });

  it("displays version in SettingsPage and triggers GitHub update check & install", async () => {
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
    vi.spyOn(api, "getAppVersion").mockResolvedValue("0.1.0");
    const checkSpy = vi.spyOn(api, "checkForUpdates").mockResolvedValue({
      currentVersion: "0.1.0",
      latestVersion: "0.2.0",
      updateAvailable: true,
      releaseNotes: "Faster playlist loading and cloud sync.",
      releaseUrl: "https://github.com/notanlee/sonora/releases/tag/v0.2.0",
      downloadUrl: "https://github.com/notanlee/sonora/releases/download/v0.2.0/Sonora_0.2.0_x64-setup.exe",
      assetName: "Sonora_0.2.0_x64-setup.exe",
      publishedAt: "2026-12-15T10:00:00Z",
    });
    const installSpy = vi.spyOn(api, "downloadAndInstallUpdate").mockResolvedValue(undefined);

    render(<SettingsPage />);

    await screen.findByText("Sonora v0.1.0");

    const checkBtn = screen.getByRole("button", { name: /check for updates/i });
    await act(async () => {
      fireEvent.click(checkBtn);
    });

    expect(checkSpy).toHaveBeenCalledTimes(1);
    const installBtn = await screen.findByRole("button", { name: /install v0\.2\.0/i });

    await act(async () => {
      fireEvent.click(installBtn);
    });

    expect(installSpy).toHaveBeenCalledWith(
      "https://github.com/notanlee/sonora/releases/download/v0.2.0/Sonora_0.2.0_x64-setup.exe",
      "Sonora_0.2.0_x64-setup.exe"
    );
  });
});
