import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppleResource } from "../types/apple";

const hlsInstances: Array<{
  loadSource: ReturnType<typeof vi.fn>;
  attachMedia: ReturnType<typeof vi.fn>;
  on: ReturnType<typeof vi.fn>;
  destroy: ReturnType<typeof vi.fn>;
}> = [];

const hlsState = { supported: true };

vi.mock("hls.js", () => {
  class MockHls {
    static isSupported = vi.fn(() => hlsState.supported);
    static Events = {
      MANIFEST_PARSED: "hlsManifestParsed",
      ERROR: "hlsError",
    };

    loadSource = vi.fn();
    attachMedia = vi.fn();
    on = vi.fn();
    destroy = vi.fn();

    constructor(_config?: unknown) {
      hlsInstances.push(this);
    }
  }

  return { default: MockHls };
});

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { ArtworkMedia } from "../components/ArtworkMedia";
import { ArtistPage } from "../pages/ArtistPage";
import { api, extractArtistHeroMedia } from "../lib/tauri";
import { usePlaybackStore } from "../stores/playbackStore";

function makeArtistResource(overrides: Partial<AppleResource["attributes"]> = {}): AppleResource {
  return {
    id: "artist-1",
    type: "artists",
    attributes: {
      name: "Laufey",
      genreNames: ["Jazz", "Pop"],
      artwork: {
        url: "https://example.com/art/{w}x{h}.{f}",
      },
      ...overrides,
    },
    views: {
      "top-songs": {
        data: [
          {
            id: "song-1",
            type: "songs",
            attributes: {
              name: "From The Start",
              artistName: "Laufey",
              albumName: "Bewitched",
              durationInMillis: 169000,
              artwork: { url: "https://example.com/song/{w}x{h}.{f}" },
            },
          },
        ],
      },
    },
  };
}

describe("R2 — Artist Page Banner Video, Profile Fallback & Top-Safe Framing", () => {
  beforeEach(() => {
    hlsInstances.length = 0;
    hlsState.supported = true;
    vi.restoreAllMocks();
  });

  describe("extractArtistHeroMedia", () => {
    it("respects priority across editorialVideo variants and sets avatarUrl and isWideBanner", () => {
      const full = makeArtistResource({
        editorialArtwork: {
          subscriptionHero: { url: "https://example.com/hero/{w}x{h}.{f}" },
        },
        editorialVideo: {
          motionArtistWide16x9: { video: "https://example.com/wide.m3u8" },
          motionArtistFullscreen16x9: { video: "https://example.com/full.m3u8" },
          motionArtistSquare1x1: { video: "https://example.com/sq.m3u8" },
        },
      });
      const heroFull = extractArtistHeroMedia(full);
      expect(heroFull.videoUrl).toBe("https://example.com/wide.m3u8");
      expect(heroFull.isWideBanner).toBe(true);
      expect(heroFull.imageUrl).toBe("https://example.com/hero/1600x900.jpg");
      expect(heroFull.avatarUrl).toBe("https://example.com/art/600x600.jpg");

      const fullscreenOnly = makeArtistResource({
        editorialVideo: {
          motionArtistFullscreen16x9: { video: "https://example.com/full.m3u8" },
          motionArtistSquare1x1: { video: "https://example.com/sq.m3u8" },
        },
      });
      const heroFs = extractArtistHeroMedia(fullscreenOnly);
      expect(heroFs.videoUrl).toBe("https://example.com/full.m3u8");
      expect(heroFs.isWideBanner).toBe(true);

      const squareOnly = makeArtistResource({
        editorialVideo: {
          motionArtistSquare1x1: { video: "https://example.com/sq.m3u8" },
          motionDetailSquare: { video: "https://example.com/dsq.m3u8" },
        },
      });
      expect(extractArtistHeroMedia(squareOnly).videoUrl).toBe("https://example.com/sq.m3u8");
      expect(extractArtistHeroMedia(squareOnly).isWideBanner).toBe(false);

      const detailSquare = makeArtistResource({
        editorialVideo: {
          motionDetailSquare: { video: "https://example.com/dsq.m3u8" },
          motionSquareVideo1x1: { video: "https://example.com/msq.m3u8" },
        },
      });
      expect(extractArtistHeroMedia(detailSquare).videoUrl).toBe("https://example.com/dsq.m3u8");

      const squareVideo = makeArtistResource({
        editorialVideo: {
          motionSquareVideo1x1: { video: "https://example.com/msq.m3u8" },
          motionDetailTall: { video: "https://example.com/dtall.m3u8" },
        },
      });
      expect(extractArtistHeroMedia(squareVideo).videoUrl).toBe("https://example.com/msq.m3u8");

      const detailTall = makeArtistResource({
        editorialVideo: {
          motionDetailTall: { video: "https://example.com/dtall.m3u8" },
          motionTallVideo3x4: { video: "https://example.com/tall.m3u8" },
        },
      });
      expect(extractArtistHeroMedia(detailTall).videoUrl).toBe("https://example.com/dtall.m3u8");

      const tall3x4 = makeArtistResource({
        editorialVideo: {
          motionTallVideo3x4: { video: "https://example.com/tall.m3u8" },
        },
      });
      expect(extractArtistHeroMedia(tall3x4).videoUrl).toBe("https://example.com/tall.m3u8");

      const noVideo = makeArtistResource();
      const heroNone = extractArtistHeroMedia(noVideo);
      expect(heroNone.videoUrl).toBeUndefined();
      expect(heroNone.isWideBanner).toBe(false);
      expect(heroNone.avatarUrl).toBe("https://example.com/art/600x600.jpg");
      expect(heroNone.imageUrl).toBe("https://example.com/art/600x600.jpg");
    });
  });

  describe("ArtworkMedia", () => {
    it("handles HLS (.m3u8) videoUrl via Hls.js and applies objectPosition", () => {
      const { container } = render(
        <ArtworkMedia
          src="https://example.com/cover.jpg"
          videoUrl="https://example.com/motion.m3u8"
          alt="Artist Art"
          objectPosition="50% 0%"
        />
      );

      const img = container.querySelector("img") as HTMLImageElement;
      const video = container.querySelector("video") as HTMLVideoElement;
      expect(img).toBeTruthy();
      expect(video).toBeTruthy();
      expect(img.style.objectPosition).toBe("50% 0%");
      expect(video.style.objectPosition).toBe("50% 0%");

      expect(hlsInstances.length).toBe(1);
      expect(hlsInstances[0].loadSource).toHaveBeenCalledWith("https://example.com/motion.m3u8");
      expect(hlsInstances[0].attachMedia).toHaveBeenCalledWith(video);
    });

    it("handles direct .mp4 videoUrl without Hls.js and applies objectPosition", () => {
      const { container } = render(
        <ArtworkMedia
          src="https://example.com/cover.jpg"
          videoUrl="https://example.com/banner.mp4"
          alt="Artist Art"
          objectPosition="50% 4%"
        />
      );

      const video = container.querySelector("video") as HTMLVideoElement;
      expect(video).toBeTruthy();
      expect(hlsInstances.length).toBe(0);
      expect(video.src).toContain("https://example.com/banner.mp4");
      expect(video.style.objectPosition).toBe("50% 4%");
      expect(video.play).toHaveBeenCalled();
    });
  });

  describe("ArtistPage", () => {
    it("renders looping banner video with top-safe framing, title/logo, and play button when editorialVideo is available", async () => {
      const artistWithVideo = makeArtistResource({
        editorialArtwork: {
          subscriptionHero: { url: "https://example.com/hero/{w}x{h}.{f}" },
        },
        editorialVideo: {
          motionArtistWide16x9: { video: "https://example.com/banner.mp4" },
        },
      });
      vi.spyOn(api, "getArtistDetails").mockResolvedValue(artistWithVideo);
      const playTracksSpy = vi.fn().mockResolvedValue(undefined);
      usePlaybackStore.setState({ playTracks: playTracksSpy });

      const { container } = render(
        <MemoryRouter initialEntries={["/artist/artist-1"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );

      await waitFor(() => {
        expect(screen.getByRole("heading", { name: "Laufey" })).toBeInTheDocument();
      });

      expect(screen.queryByTestId("artist-profile-header")).not.toBeInTheDocument();

      const video = container.querySelector("video") as HTMLVideoElement;
      expect(video).toBeTruthy();
      expect(video.loop).toBe(true);
      expect(video.muted).toBe(true);
      expect(video.style.objectPosition).toBe("50% 0%");

      const playBtn = screen.getByRole("button", { name: /Play Laufey top songs/i });
      fireEvent.click(playBtn);
      expect(playTracksSpy).toHaveBeenCalledTimes(1);
    });

    it("renders compact bannerless header with circular avatar, name, genre tag, and play button on normal page background when no banner video is available", async () => {
      const artistWithoutVideo = makeArtistResource({
        name: "Low G",
        artwork: { url: "https://example.com/lowg/{w}x{h}.{f}" },
        editorialArtwork: {
          subscriptionHero: { url: "https://example.com/lowg-hero/{w}x{h}.{f}" },
          storeFlowcase: { url: "https://example.com/lowg-logo/{w}x{h}.{f}" },
        },
      });
      vi.spyOn(api, "getArtistDetails").mockResolvedValue(artistWithoutVideo);
      const playTracksSpy = vi.fn().mockResolvedValue(undefined);
      usePlaybackStore.setState({ playTracks: playTracksSpy });

      const { container } = render(
        <MemoryRouter initialEntries={["/artist/artist-2"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );

      const profileHeader = await screen.findByTestId("artist-profile-header");
      expect(profileHeader).toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "Low G" })).toBeInTheDocument();
      expect(screen.getByText("Jazz • Pop")).toBeInTheDocument();

      // No static background banner image or bezel/dark banner container
      expect(screen.queryByAltText("Low G")).toBeNull();
      expect(container.querySelector("video")).toBeNull();
      expect(profileHeader.closest(".bezel-shell")).toBeNull();
      expect(container.querySelector(".bezel-shell")).toBeNull();
      expect(profileHeader.closest(".bg-zinc-900")).toBeNull();
      expect(container.querySelector(".bg-zinc-900")).toBeNull();

      const avatarImg = screen.getByAltText("Low G avatar") as HTMLImageElement;
      expect(avatarImg.src).toBe("https://example.com/lowg/600x600.jpg");
      expect(avatarImg.style.objectPosition).toBe("50% 4%");
      expect(avatarImg.closest(".rounded-full")).toBeTruthy();

      const playBtn = screen.getByRole("button", { name: /Play Low G top songs/i });
      fireEvent.click(playBtn);
      expect(playTracksSpy).toHaveBeenCalledTimes(1);
    });

    it("renders artist name artwork logo in bannerless profile header when available and falls back to text on error", async () => {
      const artistWithLogoOnly = makeArtistResource({
        name: "Đen",
        artwork: { url: "https://example.com/den/{w}x{h}.{f}" },
        editorialArtwork: {
          musicContentWhiteLogoTrimmed: {
            url: "https://example.com/den-logo/{w}x{h}.{f}",
          },
        },
      });
      vi.spyOn(api, "getArtistDetails").mockResolvedValue(artistWithLogoOnly);

      const { container } = render(
        <MemoryRouter initialEntries={["/artist/artist-3"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );

      const profileHeader = await screen.findByTestId("artist-profile-header");
      expect(profileHeader).toBeInTheDocument();
      expect(container.querySelector(".bezel-shell")).toBeNull();
      expect(container.querySelector("video")).toBeNull();

      expect(screen.getByAltText("Đen avatar")).toBeInTheDocument();
      const logoImg = screen.getByAltText("Đen logo") as HTMLImageElement;
      expect(logoImg.src).toContain("https://example.com/den-logo/960x420");
      expect(screen.getByRole("heading", { name: "Đen" })).toBeInTheDocument();

      fireEvent.error(logoImg);

      expect(screen.queryByAltText("Đen logo")).toBeNull();
      const fallbackHeading = screen.getByRole("heading", { name: "Đen" });
      expect(fallbackHeading).toHaveTextContent("Đen");
    });
  });
});
