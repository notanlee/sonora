import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ParsedLyrics, QueueTrack } from "../types/apple";

const tauriWindowMock = {
  isFullscreen: vi.fn().mockResolvedValue(false),
  setFullscreen: vi.fn().mockResolvedValue(undefined),
  close: vi.fn().mockResolvedValue(undefined),
  minimize: vi.fn().mockResolvedValue(undefined),
  toggleMaximize: vi.fn().mockResolvedValue(undefined),
};

const eventListeners = new Map<string, (event: { payload: unknown }) => void>();

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => tauriWindowMock,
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
import { CinemaMode } from "../components/CinemaMode";
import { MeshGradient } from "../components/MeshGradient";
import { musicKit } from "../lib/musickit";
import { usePlaybackStore } from "../stores/playbackStore";
import { useUiStore } from "../stores/uiStore";

function makeLyrics(prefix: string, count = 20): ParsedLyrics {
  return {
    source: "apple_line",
    isSynced: true,
    isSyllableSynced: false,
    plainText: null,
    lines: Array.from({ length: count }, (_, i) => ({
      startMs: i * 5000,
      endMs: (i + 1) * 5000 - 100,
      text: `${prefix} Lyric line ${i + 1}`,
      words: [],
      isBackground: false,
      translation: null,
    })),
  };
}

const track1: QueueTrack = {
  id: "track-1",
  catalogId: "track-1",
  title: "First Song",
  artist: "Artist One",
  album: "Album One",
  artworkUrl: "https://example.com/1.jpg",
  durationMs: 180000,
};

const track2: QueueTrack = {
  id: "track-2",
  catalogId: "track-2",
  title: "Second Song",
  artist: "Artist Two",
  album: "Album Two",
  artworkUrl: "https://example.com/2.jpg",
  durationMs: 200000,
};

describe("R1 — Immediate Lyrics Scroll Reset & Continuous Responsive Scaling", () => {
  beforeEach(() => {
    eventListeners.clear();
    vi.restoreAllMocks();
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(0);
    usePlaybackStore.setState({
      currentTrack: null,
      lyrics: null,
      lyricsLoading: false,
      positionSecs: 0,
      durationSecs: 0,
      isPlaying: false,
      isTransitioning: false,
      favorites: {},
    });
    useUiStore.setState({
      isCinemaOpen: false,
      isLyricsOpen: false,
      isQueueOpen: false,
    });
  });

  it("resets LyricsPanel scrollTop to 0 immediately on track switch with isTransitioning: false and cached lyrics", () => {
    const lyrics1 = makeLyrics("TrackOne");
    const lyrics2 = makeLyrics("TrackTwo");

    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(45);
    usePlaybackStore.setState({
      currentTrack: track1,
      lyrics: lyrics1,
      lyricsLoading: false,
      positionSecs: 45,
      durationSecs: 180,
      isPlaying: true,
      isTransitioning: false,
    });

    const { container } = render(<LyricsPanel />);
    const scrollContainer = container.querySelector(".overflow-y-auto") as HTMLDivElement;
    expect(scrollContainer).toBeTruthy();

    // Simulate user/playback scrolled down deep in Track 1
    scrollContainer.scrollTop = 450;
    expect(scrollContainer.scrollTop).toBe(450);

    const scrollIntoViewSpy = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
    scrollIntoViewSpy.mockClear();

    // Switch synchronously to Track 2 with cached lyrics and isTransitioning: false
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(0);
    act(() => {
      usePlaybackStore.setState({
        currentTrack: track2,
        lyrics: lyrics2,
        lyricsLoading: false,
        positionSecs: 0,
        durationSecs: 200,
        isPlaying: true,
        isTransitioning: false,
      });
    });

    expect(scrollContainer.scrollTop).toBe(0);
    expect(screen.getByText("TrackTwo Lyric line 1")).toBeInTheDocument();
  });

  it("resets LyricsPanel scrollTop to 0 immediately during isTransitioning: true even when musicKit reports stale playback time", () => {
    const lyrics1 = makeLyrics("OldTrack");
    const lyrics2 = makeLyrics("NewTrack");

    // Stale audio element still reporting 62s from previous track
    vi.spyOn(musicKit, "getPrecisePlaybackTime").mockReturnValue(62);

    usePlaybackStore.setState({
      currentTrack: track1,
      lyrics: lyrics1,
      lyricsLoading: false,
      positionSecs: 62,
      durationSecs: 180,
      isPlaying: true,
      isTransitioning: false,
    });

    const { container } = render(<LyricsPanel />);
    const scrollContainer = container.querySelector(".overflow-y-auto") as HTMLDivElement;
    scrollContainer.scrollTop = 450;

    const scrollIntoViewSpy = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
    scrollIntoViewSpy.mockClear();

    act(() => {
      usePlaybackStore.setState({
        currentTrack: track2,
        lyrics: lyrics2,
        lyricsLoading: false,
        positionSecs: 0,
        durationSecs: 200,
        isPlaying: true,
        isTransitioning: true,
      });
    });

    expect(scrollContainer.scrollTop).toBe(0);
    expect(scrollIntoViewSpy).not.toHaveBeenCalled();
  });

  it("resets MiniPlayer lyrics drawer scrollTop to 0 on track switch when positionSecs < 1", () => {
    const lyrics1 = makeLyrics("MiniOld");
    const lyrics2 = makeLyrics("MiniNew");

    const { container } = render(<MiniPlayer />);
    fireEvent.click(screen.getByRole("button", { name: "Toggle lyrics" }));

    const syncHandler = eventListeners.get("playback://state-sync");
    expect(syncHandler).toBeDefined();

    act(() => {
      syncHandler?.({
        payload: {
          currentTrack: track1,
          isPlaying: true,
          positionSecs: 52,
          durationSecs: 180,
          queue: [],
          lyrics: lyrics1,
        },
      });
    });

    const scrollContainer = container.querySelector(".overflow-y-auto") as HTMLDivElement;
    expect(scrollContainer).toBeTruthy();
    scrollContainer.scrollTop = 360;
    expect(scrollContainer.scrollTop).toBe(360);

    act(() => {
      syncHandler?.({
        payload: {
          currentTrack: track2,
          isPlaying: true,
          positionSecs: 0.25,
          durationSecs: 200,
          queue: [],
          lyrics: lyrics2,
        },
      });
    });

    expect(scrollContainer.scrollTop).toBe(0);
    expect(screen.getByText("MiniNew Lyric line 1")).toBeInTheDocument();
  });

  it("applies continuous responsive clamp() scaling to CinemaMode, LyricsPanel, and MeshGradient even when not fullscreen", () => {
    const lyrics1 = makeLyrics("Cinema");
    usePlaybackStore.setState({
      currentTrack: track1,
      lyrics: lyrics1,
      lyricsLoading: false,
      positionSecs: 10,
      durationSecs: 180,
      isPlaying: true,
    });
    useUiStore.setState({ isCinemaOpen: true });

    const { container: cinemaContainer } = render(<CinemaMode />);

    // Verify CinemaMode renders fluid clamp() artwork, title, and controls without fullscreen=true
    const titleEl = screen.getByRole("heading", { name: "First Song" });
    expect(titleEl.className).toContain("clamp(");

    const clampEls = cinemaContainer.querySelectorAll('[class*="clamp("]');
    expect(clampEls.length).toBeGreaterThan(5);

    // LyricsPanel in cinema mode applies fluid clamp typography and fade mask without fullscreen prop
    const { container: lyricsContainer } = render(<LyricsPanel cinema fullscreen={false} />);
    const lyricsScroller = lyricsContainer.querySelector(".overflow-y-auto") as HTMLDivElement;
    expect(lyricsScroller.className).toContain("clamp(");
    expect(lyricsScroller.className).toContain("mask-image");
    const firstLyricBtn = screen.getAllByRole("button", { name: /Cinema Lyric line 1/i })[0];
    expect(firstLyricBtn.className).toContain("clamp(");

    // MeshGradient uses viewport-relative clamp() orbs in default (non-intense) and intense modes
    const { container: meshContainer } = render(<MeshGradient intense={false} />);
    const orbA = meshContainer.querySelector(".mesh-orb-a") as HTMLElement;
    expect(orbA.className).toContain("clamp(");
    expect(orbA.className).not.toContain("h-[520px]");

    // Simulate non-fullscreen window resizing across multiple viewport dimensions without clipping errors
    for (const [width, height] of [
      [1024, 680],
      [1440, 900],
      [820, 620],
    ]) {
      act(() => {
        Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
        Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
        window.dispatchEvent(new Event("resize"));
      });
      expect(screen.getByRole("heading", { name: "First Song" })).toBeInTheDocument();
    }
  });

  it("uses overflow-y-auto and justify-start on the CinemaMode body scroll container so artwork never clips unscrollably on short viewports", () => {
    usePlaybackStore.setState({
      currentTrack: track1,
      lyrics: makeLyrics("ScrollCheck"),
      lyricsLoading: false,
      positionSecs: 0,
      durationSecs: 180,
      isPlaying: true,
    });
    useUiStore.setState({ isCinemaOpen: true });

    const { container } = render(<CinemaMode />);
    const scrollContainers = Array.from(
      container.querySelectorAll("div.overflow-y-auto")
    ) as HTMLDivElement[];
    const cinemaBody = scrollContainers.find((el) => el.className.includes("flex-1"));

    expect(cinemaBody).toBeTruthy();
    expect(cinemaBody?.className).toContain("overflow-y-auto");
    expect(cinemaBody?.className).toContain("justify-start");
    expect(cinemaBody?.className).not.toContain("justify-center");
    expect(cinemaBody?.className).not.toContain("lg:overflow-hidden");
  });
});
