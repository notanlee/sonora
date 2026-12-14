import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ParsedLyrics, QueueTrack } from "../types/apple";

const eventListeners = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    isFullscreen: vi.fn().mockResolvedValue(false),
    setFullscreen: vi.fn().mockResolvedValue(undefined),
    close: vi.fn().mockResolvedValue(undefined),
    minimize: vi.fn().mockResolvedValue(undefined),
    toggleMaximize: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, handler: (event: { payload: unknown }) => void) => {
    eventListeners.set(eventName, handler);
    return () => {
      eventListeners.delete(eventName);
    };
  }),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

import { LyricsPanel } from "../components/LyricsPanel";
import { MiniPlayer } from "../components/MiniPlayer";
import { musicKit } from "../lib/musickit";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

const SHORT_LINE = "Short line";
const LONG_LINE =
  "This is an extraordinarily long lyric line packed with many words so it must be sized down upfront before playback ever activates it without causing any layout jump";
const THIRD_LINE = "Closing short line";

function makeMixedLengthLyrics(): ParsedLyrics {
  return {
    source: "apple_line",
    isSynced: true,
    isSyllableSynced: false,
    plainText: null,
    lines: [
      {
        startMs: 0,
        endMs: 4900,
        text: SHORT_LINE,
        words: [],
        isBackground: false,
        translation: null,
      },
      {
        startMs: 5000,
        endMs: 9900,
        text: LONG_LINE,
        words: [],
        isBackground: false,
        translation: null,
      },
      {
        startMs: 10000,
        endMs: 14900,
        text: THIRD_LINE,
        words: [],
        isBackground: false,
        translation: null,
      },
    ],
  };
}

const sampleTrack: QueueTrack = {
  id: "r2-track-1",
  catalogId: "r2-track-1",
  title: "Lyric Sizing Song",
  artist: "Sonora Artist",
  album: "Sonora Album",
  artworkUrl: "https://example.com/art.jpg",
  durationMs: 180000,
};

describe("R2 — Upfront Sizing for Long Lyrics", () => {
  const originalClientWidth = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientWidth"
  );

  beforeEach(() => {
    vi.restoreAllMocks();
    eventListeners.clear();
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(0);

    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      value: 440,
    });

    usePlaybackStore.setState({
      currentTrack: sampleTrack,
      lyrics: makeMixedLengthLyrics(),
      lyricsLoading: false,
      positionSecs: 0,
      durationSecs: 180,
      isPlaying: true,
      isTransitioning: false,
      favorites: {},
    });
    useUiStore.setState({
      isCinemaOpen: false,
      isLyricsOpen: true,
      isQueueOpen: false,
    });
  });

  afterEach(() => {
    if (originalClientWidth) {
      Object.defineProperty(HTMLElement.prototype, "clientWidth", originalClientWidth);
    } else {
      delete (HTMLElement.prototype as unknown as Record<string, unknown>).clientWidth;
    }
  });

  it("sizes long lines down upfront in default LyricsPanel and keeps fontSize & weight/scale classes invariant across activation", () => {
    render(<LyricsPanel />);

    const shortBtn = screen.getByRole("button", { name: SHORT_LINE });
    const longBtn = screen.getByRole("button", { name: LONG_LINE });

    const initialShortStyleSize = shortBtn.style.fontSize;
    const initialLongStyleSize = longBtn.style.fontSize;
    const initialLongComputedSize = getComputedStyle(longBtn).fontSize;

    expect(initialShortStyleSize).toMatch(/px$/);
    expect(initialLongStyleSize).toMatch(/px$/);
    expect(parseFloat(initialLongStyleSize)).toBeLessThan(parseFloat(initialShortStyleSize));
    expect(parseFloat(initialLongComputedSize)).toBeCloseTo(parseFloat(initialLongStyleSize), 2);
    expect(longBtn.className).toContain("origin-left");
    expect(longBtn.className).toContain("scale-100");
    expect(longBtn.className).not.toContain("scale-[1.06]");
    expect(longBtn.className).not.toContain("font-bold");
    expect(longBtn.className).not.toContain("font-medium");

    // Activate long line (startMs = 5000 -> 5.5s)
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(5.5);
    act(() => {
      usePlaybackStore.setState({ positionSecs: 5.5 });
    });

    const activeLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(activeLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(activeLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(activeLongBtn.className).toContain("origin-left");
    expect(activeLongBtn.className).toContain("scale-[1.06]");
    expect(activeLongBtn.className).not.toContain("font-bold");
    expect(activeLongBtn.className).not.toContain("text-xl");

    // Advance past long line (startMs = 10000 -> 11s, long line is now past/inactive)
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(11);
    act(() => {
      usePlaybackStore.setState({ positionSecs: 11 });
    });

    const pastLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(pastLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(pastLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(pastLongBtn.className).toContain("scale-100");
    expect(pastLongBtn.className).not.toContain("scale-[1.06]");
  });

  it("sizes long lines down upfront in cinema LyricsPanel and scales active line cleanly without font-size/weight jumps", () => {
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      value: 820,
    });

    render(<LyricsPanel cinema />);

    const shortBtn = screen.getByRole("button", { name: SHORT_LINE });
    const longBtn = screen.getByRole("button", { name: LONG_LINE });

    const initialShortStyleSize = shortBtn.style.fontSize;
    const initialLongStyleSize = longBtn.style.fontSize;
    const initialLongComputedSize = getComputedStyle(longBtn).fontSize;

    expect(initialShortStyleSize).toMatch(/px$/);
    expect(initialLongStyleSize).toMatch(/px$/);
    expect(parseFloat(initialLongStyleSize)).toBeLessThan(parseFloat(initialShortStyleSize));
    expect(longBtn.className).toContain("origin-left");
    expect(longBtn.className).toContain("scale-100");
    expect(longBtn.className).not.toContain("scale-[1.08]");
    expect(longBtn.className).not.toContain("font-extrabold");

    // Activate long line
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(6.0);
    act(() => {
      usePlaybackStore.setState({ positionSecs: 6.0 });
    });

    const activeLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(activeLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(activeLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(activeLongBtn.className).toContain("origin-left");
    expect(activeLongBtn.className).toContain("scale-[1.08]");
    expect(activeLongBtn.className).not.toContain("font-extrabold");
    expect(activeLongBtn.className).not.toContain("leading-tight");

    // Deactivate (past)
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(12.0);
    act(() => {
      usePlaybackStore.setState({ positionSecs: 12.0 });
    });

    const pastLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(pastLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(pastLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(pastLongBtn.className).toContain("scale-100");
    expect(pastLongBtn.className).not.toContain("scale-[1.08]");
  });

  it("sizes long lines down upfront in MiniPlayer lyrics drawer and stays invariant across active/inactive transitions", () => {
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      value: 340,
    });

    const lyrics = makeMixedLengthLyrics();
    render(<MiniPlayer />);
    fireEvent.click(screen.getByRole("button", { name: "Toggle lyrics" }));

    const syncHandler = eventListeners.get("playback://state-sync");
    expect(syncHandler).toBeDefined();

    act(() => {
      syncHandler?.({
        payload: {
          currentTrack: sampleTrack,
          isPlaying: false,
          positionSecs: 0,
          durationSecs: 180,
          queue: [],
          lyrics,
        },
      });
    });

    const shortBtn = screen.getByRole("button", { name: SHORT_LINE });
    const longBtn = screen.getByRole("button", { name: LONG_LINE });

    const initialShortStyleSize = shortBtn.style.fontSize;
    const initialLongStyleSize = longBtn.style.fontSize;
    const initialLongComputedSize = getComputedStyle(longBtn).fontSize;

    expect(initialShortStyleSize).toMatch(/px$/);
    expect(initialLongStyleSize).toMatch(/px$/);
    expect(parseFloat(initialLongStyleSize)).toBeLessThan(parseFloat(initialShortStyleSize));
    expect(longBtn.className).toContain("origin-left");
    expect(longBtn.className).toContain("scale-100");
    expect(longBtn.className).not.toContain("text-[15px]");
    expect(longBtn.className).not.toContain("text-[13px]");

    // Activate long line in MiniPlayer
    act(() => {
      syncHandler?.({
        payload: {
          currentTrack: sampleTrack,
          isPlaying: false,
          positionSecs: 6.0,
          durationSecs: 180,
          queue: [],
          lyrics,
        },
      });
    });

    const activeLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(activeLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(activeLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(activeLongBtn.className).toContain("origin-left");
    expect(activeLongBtn.className).toContain("scale-[1.06]");
    expect(activeLongBtn.className).not.toContain("font-bold");
    expect(activeLongBtn.className).not.toContain("text-[15px]");

    // Advance past long line
    act(() => {
      syncHandler?.({
        payload: {
          currentTrack: sampleTrack,
          isPlaying: false,
          positionSecs: 12.0,
          durationSecs: 180,
          queue: [],
          lyrics,
        },
      });
    });

    const pastLongBtn = screen.getByRole("button", { name: LONG_LINE });
    expect(pastLongBtn.style.fontSize).toBe(initialLongStyleSize);
    expect(getComputedStyle(pastLongBtn).fontSize).toBe(initialLongComputedSize);
    expect(pastLongBtn.className).toContain("scale-100");
    expect(pastLongBtn.className).not.toContain("scale-[1.06]");
  });
});
