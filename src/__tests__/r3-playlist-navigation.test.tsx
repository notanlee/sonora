import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppleResource } from "../types/apple";

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    setZoom: vi.fn().mockResolvedValue(undefined),
  }),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { PlaylistPage } from "../pages/PlaylistPage";
import { ArtistPage } from "../pages/ArtistPage";
import { AlbumPage } from "../pages/AlbumPage";
import { TrackTable } from "../components/TrackTable";
import {
  api,
  resolveAlbumDestination,
  resolveArtistDestination,
  resourceToQueueTrack,
} from "../lib/tauri";
import { usePlaybackStore } from "../stores/playbackStore";

function LocationDisplay() {
  const loc = useLocation();
  return <div data-testid="location-display">{loc.pathname + loc.search}</div>;
}

describe("R3 — Playlist Artist & Album Navigation", () => {
  const originalOffsetHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "offsetHeight"
  );
  const originalClientHeight = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    "clientHeight"
  );

  beforeEach(() => {
    vi.restoreAllMocks();
  });

  afterEach(() => {
    if (originalOffsetHeight) {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", originalOffsetHeight);
    }
    if (originalClientHeight) {
      Object.defineProperty(HTMLElement.prototype, "clientHeight", originalClientHeight);
    }
  });

  describe("resourceToQueueTrack", () => {
    it("prefers catalog relationship IDs over library IDs", () => {
      const librarySong: AppleResource = {
        id: "i.libSong123",
        type: "library-songs",
        attributes: {
          name: "Midnight City",
          artistName: "M83",
          albumName: "Hurry Up, We're Dreaming",
          durationInMillis: 243000,
          artwork: { url: "https://example.com/art/{w}x{h}.{f}" },
        },
        relationships: {
          artists: { data: [{ id: "r.libArtist", type: "library-artists", attributes: {} }] },
          albums: { data: [{ id: "l.libAlbum", type: "library-albums", attributes: {} }] },
          catalog: {
            data: [
              {
                id: "471474636",
                type: "songs",
                attributes: {},
                relationships: {
                  artists: { data: [{ id: "212553201", type: "artists", attributes: {} }] },
                  albums: { data: [{ id: "471474627", type: "albums", attributes: {} }] },
                },
              },
            ],
          },
        },
      };

      const track = resourceToQueueTrack(librarySong);
      expect(track.catalogId).toBe("471474636");
      expect(track.artistId).toBe("212553201");
      expect(track.albumId).toBe("471474627");
    });

    it("falls back to direct relationships when catalog relationship is missing", () => {
      const libOnly: AppleResource = {
        id: "i.libSong456",
        type: "library-songs",
        attributes: {
          name: "Track X",
          artistName: "Artist X",
          albumName: "Album X",
        },
        relationships: {
          artists: { data: [{ id: "r.libArtist99", type: "library-artists", attributes: {} }] },
          albums: { data: [{ id: "l.libAlbum88", type: "library-albums", attributes: {} }] },
        },
      };

      const track = resourceToQueueTrack(libOnly);
      expect(track.artistId).toBe("r.libArtist99");
      expect(track.albumId).toBe("l.libAlbum88");
    });
  });

  describe("resolveArtistDestination & resolveAlbumDestination", () => {
    it("routes direct catalog and library IDs with ?lib=1 suffix for r./l. IDs", async () => {
      expect(
        await resolveArtistDestination({ artist: "Daft Punk", artistId: "5468295" })
      ).toBe("/artist/5468295");
      expect(
        await resolveArtistDestination({ artist: "Daft Punk", artistId: "r.abc123" })
      ).toBe("/artist/r.abc123?lib=1");

      expect(
        await resolveAlbumDestination({
          album: "Discovery",
          albumId: "697194953",
          artist: "Daft Punk",
        })
      ).toBe("/album/697194953");
      expect(
        await resolveAlbumDestination({
          album: "Discovery",
          albumId: "l.xyz789",
          artist: "Daft Punk",
        })
      ).toBe("/album/l.xyz789?lib=1");
    });

    it("uses catalog search fallback when IDs are missing and splits multi-artist strings", async () => {
      const searchSpy = vi
        .spyOn(api, "searchCatalog")
        .mockImplementation(
          async (
            term,
            types
          ): Promise<{ results: Record<string, { data: AppleResource[] }> }> => {
            if (types === "artists") {
              if (term === "Artist A & Artist B" || term === "Artist A feat. Artist B") {
                return { results: { artists: { data: [] } } };
              }
              if (term === "Artist A") {
                return {
                  results: {
                    artists: {
                      data: [{ id: "9001", type: "artists", attributes: { name: "Artist A" } }],
                    },
                  },
                };
              }
              if (term === "Exact Artist") {
                return {
                  results: {
                    artists: {
                      data: [
                        { id: "100", type: "artists", attributes: { name: "Exact Artist Tribute" } },
                        { id: "200", type: "artists", attributes: { name: "Exact Artist" } },
                      ],
                    },
                  },
                };
              }
            }
            if (types === "albums" && term.includes("Random Access Memories")) {
              return {
                results: {
                  albums: {
                    data: [
                      {
                        id: "617154241",
                        type: "albums",
                        attributes: { name: "Random Access Memories", artistName: "Daft Punk" },
                      },
                    ],
                  },
                },
              };
            }
            return { results: {} };
          }
        );

      expect(await resolveArtistDestination({ artist: "Exact Artist" })).toBe("/artist/200");
      expect(await resolveArtistDestination({ artist: "Artist A & Artist B" })).toBe("/artist/9001");
      expect(await resolveArtistDestination({ artist: "Artist A feat. Artist B" })).toBe(
        "/artist/9001"
      );

      expect(
        await resolveAlbumDestination({
          album: "Random Access Memories",
          artist: "Daft Punk",
        })
      ).toBe("/album/617154241");
      expect(searchSpy).toHaveBeenCalled();
    });

    it("falls back to /search?q=... when catalog search finds nothing", async () => {
      vi.spyOn(api, "searchCatalog").mockResolvedValue({ results: {} });

      expect(await resolveArtistDestination({ artist: "Unknown Indie Band" })).toBe(
        "/search?q=Unknown%20Indie%20Band"
      );
      expect(
        await resolveAlbumDestination({ album: "Obscure Bootleg", artist: "Nobody" })
      ).toBe("/search?q=Obscure%20Bootleg");
    });
  });

  describe("PlaylistPage & TrackTable click navigation", () => {
    beforeEach(() => {
      Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
        configurable: true,
        value: 600,
      });
      Object.defineProperty(HTMLElement.prototype, "clientHeight", {
        configurable: true,
        value: 600,
      });
    });

    it("navigates to /artist/:id and /album/:id on PlaylistPage track clicks without triggering playback", async () => {
      const playlist: AppleResource = {
        id: "pl.123",
        type: "playlists",
        attributes: {
          name: "Chill Mix",
          curatorName: "Apple Music",
          artwork: { url: "https://example.com/pl/{w}x{h}.{f}" },
        },
        relationships: {
          tracks: {
            data: [
              {
                id: "song-1",
                type: "songs",
                attributes: {
                  name: "Instant Crush",
                  artistName: "Daft Punk",
                  albumName: "Random Access Memories",
                  durationInMillis: 337000,
                  artwork: { url: "https://example.com/s1/{w}x{h}.{f}" },
                },
                relationships: {
                  artists: { data: [{ id: "5468295", type: "artists", attributes: {} }] },
                  albums: { data: [{ id: "617154241", type: "albums", attributes: {} }] },
                },
              },
            ],
          },
        },
      };

      vi.spyOn(api, "getPlaylistDetails").mockResolvedValue(playlist);
      const playTracksSpy = vi.fn().mockResolvedValue(undefined);
      usePlaybackStore.setState({ playTracks: playTracksSpy });

      render(
        <MemoryRouter initialEntries={["/playlist/pl.123"]}>
          <Routes>
            <Route path="/playlist/:id" element={<PlaylistPage />} />
            <Route path="/artist/:id" element={<div>Artist Destination</div>} />
            <Route path="/album/:id" element={<div>Album Destination</div>} />
          </Routes>
          <LocationDisplay />
        </MemoryRouter>
      );

      const artistBtn = await screen.findByRole("button", { name: "Open artist Daft Punk" });
      fireEvent.click(artistBtn);

      await waitFor(() => {
        expect(screen.getByTestId("location-display")).toHaveTextContent("/artist/5468295");
      });
      expect(playTracksSpy).not.toHaveBeenCalled();
    });

    it("navigates to album page and stops double-click propagation from triggering row playback in TrackTable", async () => {
      const playTracksSpy = vi.fn().mockResolvedValue(undefined);
      usePlaybackStore.setState({ playTracks: playTracksSpy });

      const tracks = [
        {
          id: "t1",
          title: "Starlight",
          artist: "Muse",
          artistId: "1093360",
          album: "Black Holes and Revelations",
          albumId: "992221995",
          artworkUrl: "https://example.com/muse.jpg",
          durationMs: 240000,
        },
      ];

      render(
        <MemoryRouter initialEntries={["/playlist/pl.1"]}>
          <Routes>
            <Route path="/playlist/:id" element={<TrackTable tracks={tracks} />} />
            <Route path="/album/:id" element={<div>Album Route</div>} />
          </Routes>
          <LocationDisplay />
        </MemoryRouter>
      );

      const albumBtn = await screen.findByRole("button", {
        name: "Open album Black Holes and Revelations",
      });
      fireEvent.doubleClick(albumBtn);
      expect(playTracksSpy).not.toHaveBeenCalled();

      fireEvent.click(albumBtn);
      await waitFor(() => {
        expect(screen.getByTestId("location-display")).toHaveTextContent("/album/992221995");
      });
      expect(playTracksSpy).not.toHaveBeenCalled();
    });

    it("handles route IDs containing literal '%' in ArtistPage, AlbumPage, and PlaylistPage without throwing URIError", async () => {
      const getArtistSpy = vi.spyOn(api, "getArtistDetails").mockResolvedValue({
        id: "foo%bar",
        type: "artists",
        attributes: { name: "Literal Percent Artist" },
      });
      const getAlbumSpy = vi.spyOn(api, "getAlbumDetails").mockResolvedValue({
        id: "foo%bar",
        type: "albums",
        attributes: { name: "Literal Percent Album", artistName: "Test Artist" },
      });
      const getPlaylistSpy = vi.spyOn(api, "getPlaylistDetails").mockResolvedValue({
        id: "foo%bar",
        type: "playlists",
        attributes: { name: "Literal Percent Playlist" },
      });

      render(
        <MemoryRouter initialEntries={["/artist/foo%25bar"]}>
          <Routes>
            <Route path="/artist/:id" element={<ArtistPage />} />
          </Routes>
        </MemoryRouter>
      );
      await waitFor(() => {
        expect(getArtistSpy).toHaveBeenCalledWith("foo%bar", false);
      });
      expect(screen.getByRole("heading", { name: "Literal Percent Artist" })).toBeInTheDocument();

      render(
        <MemoryRouter initialEntries={["/album/foo%25bar"]}>
          <Routes>
            <Route path="/album/:id" element={<AlbumPage />} />
          </Routes>
        </MemoryRouter>
      );
      await waitFor(() => {
        expect(getAlbumSpy).toHaveBeenCalledWith("foo%bar", false);
      });
      expect(screen.getByRole("heading", { name: "Literal Percent Album" })).toBeInTheDocument();

      render(
        <MemoryRouter initialEntries={["/playlist/foo%25bar"]}>
          <Routes>
            <Route path="/playlist/:id" element={<PlaylistPage />} />
          </Routes>
        </MemoryRouter>
      );
      await waitFor(() => {
        expect(getPlaylistSpy).toHaveBeenCalledWith("foo%bar", false);
      });
      expect(screen.getByRole("heading", { name: "Literal Percent Playlist" })).toBeInTheDocument();
    });
  });
});
