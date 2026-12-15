import { invoke } from "@tauri-apps/api/core";
import type {
  AppleResource,
  AppSettings,
  ArtworkCacheStats,
  AuthStatus,
  CachedTrack,
  DeletePlaylistResult,
  IntegrationStatus,
  LibrarySyncStats,
  MusicKitCredentials,
  ParsedLyrics,
  PlaylistMutationResult,
  QueueTrack,
  UpdateCheckResult,
} from "../types/apple";

export function formatArtworkUrl(
  url: string | undefined | null,
  width = 500,
  height = width
): string {
  if (!url) return "";
  return url
    .replace(/\{w\}/g, String(width))
    .replace(/\{h\}/g, String(height))
    .replace(/\{f\}/g, "jpg");
}

export function formatLogoArtworkUrl(
  url: string | undefined | null,
  width = 900,
  height = 360
): string {
  if (!url) return "";
  return url
    .replace(/\{w\}/g, String(width))
    .replace(/\{h\}/g, String(height))
    .replace(/\{f\}/g, "png")
    .replace(/\.jpg(\?.*)?$/i, ".png$1");
}

function isDarkHexColor(hex?: string): boolean {
  if (!hex) return false;
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return false;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return false;
  return 0.299 * r + 0.587 * g + 0.114 * b < 110;
}

export interface ArtistHeroMedia {
  imageUrl: string;
  avatarUrl: string;
  videoUrl?: string;
  isWideBanner: boolean;
  logoUrl?: string;
  invertLogo?: boolean;
  isWhiteLogo?: boolean;
}

export function extractArtistHeroMedia(artist?: AppleResource | null): ArtistHeroMedia {
  const attrs = artist?.attributes;
  const ea = attrs?.editorialArtwork;
  const ev = attrs?.editorialVideo;

  const fallbackVideo = ev
    ? Object.values(ev).find((variant) => Boolean(variant?.video))?.video
    : undefined;

  const videoUrl =
    ev?.motionArtistWide16x9?.video ||
    ev?.motionArtistFullscreen16x9?.video ||
    ev?.motionArtistSquare1x1?.video ||
    ev?.motionDetailSquare?.video ||
    ev?.motionSquareVideo1x1?.video ||
    ev?.motionDetailTall?.video ||
    ev?.motionTallVideo3x4?.video ||
    fallbackVideo;

  const rawWideImg =
    ea?.subscriptionHero?.url ||
    ea?.bannerUber?.url ||
    ea?.storeFlowcase?.url ||
    ea?.centeredFullscreenBackground?.url ||
    ev?.motionArtistWide16x9?.previewFrame?.url ||
    ev?.motionArtistFullscreen16x9?.previewFrame?.url;

  const rawAvatar =
    attrs?.artwork?.url ||
    ev?.motionArtistSquare1x1?.previewFrame?.url ||
    ev?.motionDetailSquare?.previewFrame?.url ||
    ev?.motionDetailTall?.previewFrame?.url ||
    ev?.motionTallVideo3x4?.previewFrame?.url;

  const formattedAvatar = rawAvatar ? formatArtworkUrl(rawAvatar, 600, 600) : "";
  const imageUrl = rawWideImg
    ? formatArtworkUrl(rawWideImg, 1600, 900)
    : formattedAvatar;
  const avatarUrl = formattedAvatar || imageUrl;
  const isWideBanner = Boolean(
    rawWideImg || ev?.motionArtistWide16x9?.video || ev?.motionArtistFullscreen16x9?.video
  );

  const whiteLogo = ea?.musicContentWhiteLogoTrimmed;
  const colorLogo = ea?.musicContentColorLogoTrimmed;
  const centeredLogo = ea?.centeredFullscreenBackgroundLogo;
  const chosenLogo = whiteLogo || colorLogo || centeredLogo;

  const logoUrl = chosenLogo?.url ? formatLogoArtworkUrl(chosenLogo.url, 960, 420) : undefined;
  const isWhiteLogo = Boolean(whiteLogo);
  const invertLogo = !whiteLogo && isDarkHexColor(chosenLogo?.textColor1);

  return { imageUrl, avatarUrl, videoUrl, isWideBanner, logoUrl, invertLogo, isWhiteLogo };
}

export function extractAnimatedVideoUrl(resource?: AppleResource | null): string | undefined {
  const ev = resource?.attributes?.editorialVideo;
  if (!ev) return undefined;
  return (
    ev.motionDetailSquare?.video ||
    ev.motionSquareVideo1x1?.video ||
    ev.motionDetailTall?.video ||
    ev.motionTallVideo3x4?.video
  );
}

export function resourceToQueueTrack(res: AppleResource): QueueTrack {
  const attrs = res.attributes || {};
  const playParams = attrs.playParams;
  const catalogRel = res.relationships?.catalog?.data?.[0];
  const catalogRelId = catalogRel?.id;
  const catalogId =
    playParams?.catalogId || catalogRelId || (!res.id.startsWith("i.") ? res.id : undefined);
  const albumId =
    catalogRel?.relationships?.albums?.data?.[0]?.id ||
    res.relationships?.albums?.data?.[0]?.id;
  const artistId =
    catalogRel?.relationships?.artists?.data?.[0]?.id ||
    res.relationships?.artists?.data?.[0]?.id;
  const traits = (attrs.audioTraits || attrs.audioVariants || []) as string[];

  return {
    id: res.id,
    catalogId,
    title: attrs.name || attrs.title || "Unknown Track",
    artist: attrs.artistName || attrs.curatorName || "Apple Music",
    album: attrs.albumName || "",
    albumId,
    artistId,
    artworkUrl: formatArtworkUrl(attrs.artwork?.url, 600),
    animatedVideoUrl: extractAnimatedVideoUrl(res),
    durationMs: attrs.durationInMillis || 0,
    isExplicit: attrs.contentRating === "explicit",
    audioTraits: traits,
    playParams,
    kind: playParams?.kind || res.type,
  };
}

const MULTI_ARTIST_SPLIT_RE = /\s*(?:&|,|feat\.?|ft\.?|with|\bx\b)\s*/i;

function pickBestArtistHit(hits: AppleResource[], query: string): AppleResource | undefined {
  if (hits.length === 0) return undefined;
  const normalized = query.trim().toLowerCase();
  return (
    hits.find((item) => item.attributes?.name?.trim().toLowerCase() === normalized) || hits[0]
  );
}

export async function resolveArtistDestination(
  track: Pick<QueueTrack, "artist" | "artistId">
): Promise<string> {
  if (track.artistId) {
    return `/artist/${encodeURIComponent(track.artistId)}${
      track.artistId.startsWith("r.") ? "?lib=1" : ""
    }`;
  }

  const artistName = track.artist.trim();
  if (!artistName) {
    return "/search";
  }

  try {
    const res = await api.searchCatalog(artistName, "artists", 5);
    const hits = res.results?.artists?.data || [];
    const directHit = pickBestArtistHit(hits, artistName);
    if (directHit) {
      return `/artist/${encodeURIComponent(directHit.id)}${
        directHit.id.startsWith("r.") ? "?lib=1" : ""
      }`;
    }

    const tokens = artistName
      .split(MULTI_ARTIST_SPLIT_RE)
      .map((t) => t.trim())
      .filter(Boolean);
    const primary = tokens[0];
    if (primary && primary.toLowerCase() !== artistName.toLowerCase()) {
      const primaryRes = await api.searchCatalog(primary, "artists", 5);
      const primaryHits = primaryRes.results?.artists?.data || [];
      const primaryHit = pickBestArtistHit(primaryHits, primary);
      if (primaryHit) {
        return `/artist/${encodeURIComponent(primaryHit.id)}${
          primaryHit.id.startsWith("r.") ? "?lib=1" : ""
        }`;
      }
    }
  } catch {
    // Fallback to search route on catalog lookup failure
  }

  return `/search?q=${encodeURIComponent(artistName)}`;
}

function pickBestAlbumHit(
  hits: AppleResource[],
  albumName: string,
  artistName: string
): AppleResource | undefined {
  if (hits.length === 0) return undefined;
  const normAlbum = albumName.trim().toLowerCase();
  const normArtist = artistName.trim().toLowerCase();

  if (normArtist) {
    const exactBoth = hits.find((item) => {
      const itemAlbum = item.attributes?.name?.trim().toLowerCase() || "";
      const itemArtist = item.attributes?.artistName?.trim().toLowerCase() || "";
      return (
        itemAlbum === normAlbum &&
        (itemArtist === normArtist ||
          itemArtist.includes(normArtist) ||
          normArtist.includes(itemArtist))
      );
    });
    if (exactBoth) return exactBoth;
  }

  return (
    hits.find((item) => item.attributes?.name?.trim().toLowerCase() === normAlbum) || hits[0]
  );
}

export async function resolveAlbumDestination(
  track: Pick<QueueTrack, "album" | "albumId" | "artist">
): Promise<string> {
  if (track.albumId) {
    return `/album/${encodeURIComponent(track.albumId)}${
      track.albumId.startsWith("l.") ? "?lib=1" : ""
    }`;
  }

  const albumName = track.album.trim();
  if (!albumName) {
    return "/search";
  }

  const artistName = track.artist.trim();
  try {
    const combinedQuery = artistName ? `${albumName} ${artistName}` : albumName;
    const res = await api.searchCatalog(combinedQuery, "albums", 5);
    let hits = res.results?.albums?.data || [];

    if (hits.length === 0 && artistName) {
      const albumOnlyRes = await api.searchCatalog(albumName, "albums", 5);
      hits = albumOnlyRes.results?.albums?.data || [];
    }

    const hit = pickBestAlbumHit(hits, albumName, artistName);
    if (hit) {
      return `/album/${encodeURIComponent(hit.id)}${
        hit.id.startsWith("l.") ? "?lib=1" : ""
      }`;
    }
  } catch {
    // Fallback to search route on catalog lookup failure
  }

  return `/search?q=${encodeURIComponent(albumName)}`;
}

export function trackToAppleRef(track: QueueTrack): [string, string] {
  const isVideo =
    track.kind === "music-videos" ||
    track.kind === "library-music-videos" ||
    track.kind === "musicVideo";
  const catalogId = track.catalogId?.trim();
  if (catalogId) {
    return [catalogId, isVideo ? "music-videos" : "songs"];
  }
  if (track.id.startsWith("i.")) {
    return [track.id, isVideo ? "library-music-videos" : "library-songs"];
  }
  if (track.kind === "library-songs" || track.kind === "library-music-videos") {
    return [track.id, track.kind];
  }
  return [track.id, isVideo ? "music-videos" : "songs"];
}

export function queueTrackToAppleResource(track: QueueTrack): AppleResource {
  const [, refType] = trackToAppleRef(track);
  const isLibrary = track.id.startsWith("i.") || refType.startsWith("library-");
  const isVideo = refType.includes("video");
  const type =
    track.kind === "library-songs" ||
    track.kind === "songs" ||
    track.kind === "music-videos" ||
    track.kind === "library-music-videos"
      ? track.kind
      : isLibrary
        ? isVideo
          ? "library-music-videos"
          : "library-songs"
        : refType;

  return {
    id: track.id,
    type,
    attributes: {
      name: track.title,
      artistName: track.artist,
      albumName: track.album,
      durationInMillis: track.durationMs,
      artwork: track.artworkUrl ? { url: track.artworkUrl } : undefined,
      contentRating: track.isExplicit ? "explicit" : undefined,
      audioTraits: track.audioTraits,
      playParams: track.playParams ?? {
        id: track.id,
        kind: isVideo ? "musicVideo" : "song",
        ...(track.catalogId ? { catalogId: track.catalogId } : {}),
        ...(isLibrary ? { isLibrary: true } : {}),
      },
    },
    relationships: {
      ...(track.artistId
        ? {
            artists: {
              data: [
                {
                  id: track.artistId,
                  type: track.artistId.startsWith("r.") ? "library-artists" : "artists",
                  attributes: { name: track.artist },
                },
              ],
            },
          }
        : {}),
      ...(track.albumId
        ? {
            albums: {
              data: [
                {
                  id: track.albumId,
                  type: track.albumId.startsWith("l.") ? "library-albums" : "albums",
                  attributes: { name: track.album },
                },
              ],
            },
          }
        : {}),
      ...(track.catalogId && track.catalogId !== track.id
        ? {
            catalog: {
              data: [
                {
                  id: track.catalogId,
                  type: isVideo ? "music-videos" : "songs",
                  attributes: {
                    name: track.title,
                    artistName: track.artist,
                    albumName: track.album,
                    durationInMillis: track.durationMs,
                  },
                },
              ],
            },
          }
        : {}),
    },
  };
}

const ALLOWED_ARTWORK_MIME_TYPES = new Set([
  "image/png",
  "image/jpeg",
  "image/jpg",
  "image/webp",
  "image/gif",
]);
const ALLOWED_ARTWORK_DATA_URL_RE = /^data:image\/(png|jpeg|jpg|webp|gif);base64,/i;
const MAX_ARTWORK_DIM = 640;
const MAX_ARTWORK_DATA_URL_LEN = 2 * 1024 * 1024;

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        resolve(reader.result);
      } else {
        reject(new Error("Failed to read artwork file"));
      }
    };
    reader.onerror = () => reject(reader.error || new Error("Failed to read artwork file"));
    reader.readAsDataURL(file);
  });
}

export async function readAndResizeArtworkFile(file: File): Promise<string> {
  const mime = (file.type || "").toLowerCase();
  const lowerName = (file.name || "").toLowerCase();

  if (mime === "image/svg+xml" || lowerName.endsWith(".svg")) {
    throw new Error("SVG images are not supported for playlist artwork.");
  }

  if (mime) {
    if (!ALLOWED_ARTWORK_MIME_TYPES.has(mime)) {
      throw new Error("Unsupported artwork format. Please use PNG, JPEG, WebP, or GIF.");
    }
  } else if (!/\.(png|jpe?g|webp|gif)$/i.test(lowerName)) {
    throw new Error("Unsupported artwork format. Please use PNG, JPEG, WebP, or GIF.");
  }

  const rawDataUrl = await readFileAsDataUrl(file);
  if (!ALLOWED_ARTWORK_DATA_URL_RE.test(rawDataUrl)) {
    throw new Error("Invalid artwork image data.");
  }

  // Keep animated GIFs intact if already within the 2 MB limit
  if (mime === "image/gif" && rawDataUrl.length <= MAX_ARTWORK_DATA_URL_LEN) {
    return rawDataUrl;
  }

  if (typeof document === "undefined" || typeof Image === "undefined") {
    if (rawDataUrl.length > MAX_ARTWORK_DATA_URL_LEN) {
      throw new Error("Artwork file is too large (max 2 MB).");
    }
    return rawDataUrl;
  }

  const probeCanvas = document.createElement("canvas");
  const probeCtx = typeof probeCanvas.getContext === "function" ? probeCanvas.getContext("2d") : null;
  if (!probeCtx) {
    if (rawDataUrl.length > MAX_ARTWORK_DATA_URL_LEN) {
      throw new Error("Artwork file is too large (max 2 MB).");
    }
    return rawDataUrl;
  }

  const resizedDataUrl = await new Promise<string>((resolve, reject) => {
    const img = new Image();
    let settled = false;
    const timer = window.setTimeout(() => {
      if (settled) return;
      settled = true;
      resolve(rawDataUrl);
    }, 1500);

    img.onload = () => {
      if (settled) return;
      settled = true;
      window.clearTimeout(timer);
      const srcW = img.naturalWidth || img.width || MAX_ARTWORK_DIM;
      const srcH = img.naturalHeight || img.height || MAX_ARTWORK_DIM;
      if (srcW <= MAX_ARTWORK_DIM && srcH <= MAX_ARTWORK_DIM && rawDataUrl.length <= MAX_ARTWORK_DATA_URL_LEN) {
        resolve(rawDataUrl);
        return;
      }
      const scale = Math.min(1, MAX_ARTWORK_DIM / Math.max(srcW, srcH));
      const targetW = Math.max(1, Math.round(srcW * scale));
      const targetH = Math.max(1, Math.round(srcH * scale));
      const canvas = document.createElement("canvas");
      canvas.width = targetW;
      canvas.height = targetH;
      const ctx = canvas.getContext("2d");
      if (!ctx) {
        resolve(rawDataUrl);
        return;
      }
      ctx.drawImage(img, 0, 0, targetW, targetH);
      const outMime = mime === "image/png" ? "image/png" : "image/jpeg";
      let out = canvas.toDataURL(outMime, outMime === "image/jpeg" ? 0.86 : undefined);
      if (out.length > MAX_ARTWORK_DATA_URL_LEN) {
        out = canvas.toDataURL("image/jpeg", 0.8);
      }
      resolve(out);
    };

    img.onerror = () => {
      if (settled) return;
      settled = true;
      window.clearTimeout(timer);
      reject(new Error("Could not decode the selected image file."));
    };

    img.src = rawDataUrl;
  });

  if (resizedDataUrl.length > MAX_ARTWORK_DATA_URL_LEN) {
    throw new Error("Artwork file is too large even after resizing (max 2 MB).");
  }
  return resizedDataUrl;
}

export function cachedTrackToQueueTrack(t: CachedTrack): QueueTrack {
  let playParams;
  try {
    playParams = t.playParamsJson ? JSON.parse(t.playParamsJson) : undefined;
  } catch {
    playParams = undefined;
  }
  return {
    id: t.id,
    catalogId: t.catalogId || undefined,
    title: t.name,
    artist: t.artistName,
    album: t.albumName,
    albumId: t.albumId || undefined,
    artistId: t.artistId || undefined,
    artworkUrl: formatArtworkUrl(t.artworkUrl, 600),
    durationMs: t.durationMs,
    isExplicit: t.isExplicit,
    audioTraits: t.audioVariants,
    playParams,
    kind: "song",
  };
}

export const api = {
  getAuthStatus: () => invoke<AuthStatus>("get_auth_status"),
  getMusicKitCredentials: () => invoke<MusicKitCredentials>("get_musickit_credentials"),
  refreshDeveloperToken: () => invoke<AuthStatus>("refresh_developer_token"),
  openLoginWindow: () => invoke<void>("open_login_window"),
  setManualMediaUserToken: (token: string) =>
    invoke<AuthStatus>("set_manual_media_user_token", { token }),
  signOut: () => invoke<void>("sign_out"),

  getHomeFeed: () =>
    invoke<{
      recommendations: AppleResource[];
      recentlyPlayed: AppleResource[];
      heavyRotation: AppleResource[];
    }>("get_home_feed"),
  getBrowseCharts: (types?: string, limit?: number) =>
    invoke<{
      results: Record<
        string,
        Array<{ chart: string; name?: string; data: AppleResource[] }>
      >;
    }>("get_browse_charts", { types, limit }),
  getGenres: () => invoke<{ data: AppleResource[] }>("get_genres"),
  getLiveRadioStations: () => invoke<{ data: AppleResource[] }>("get_live_radio_stations"),
  createSongStation: (songId: string) =>
    invoke<AppleResource>("create_song_station", { songId }),
  getSearchHints: (term: string) => invoke<string[]>("get_search_hints", { term }),
  searchCatalog: (term: string, types?: string, limit?: number) =>
    invoke<{ results: Record<string, { data: AppleResource[] }> }>("search_catalog", {
      term,
      types,
      limit,
    }),
  searchLibrary: (term: string, types?: string, limit?: number) =>
    invoke<{ results: Record<string, { data: AppleResource[] }> }>("search_library", {
      term,
      types,
      limit,
    }),
  getAlbumDetails: (id: string, isLibrary: boolean) =>
    invoke<AppleResource>("get_album_details", { id, isLibrary }),
  getArtistDetails: (id: string, isLibrary: boolean) =>
    invoke<AppleResource>("get_artist_details", { id, isLibrary }),
  getPlaylistDetails: (id: string, isLibrary: boolean) =>
    invoke<AppleResource>("get_playlist_details", { id, isLibrary }),
  getAutoplayRecommendations: (songId: string) =>
    invoke<AppleResource[]>("get_autoplay_recommendations", { songId }),

  addToLibrary: (resourceType: string, id: string) =>
    invoke<void>("add_to_library", { resourceType, id }),
  removeFromLibrary: (resourceType: string, id: string) =>
    invoke<void>("remove_from_library", { resourceType, id }),
  setRating: (resourceType: string, id: string, value: 1 | -1 | null) =>
    invoke<void>("set_rating", { resourceType, id, value }),
  createPlaylist: (
    name: string,
    description: string | null,
    tracks: Array<[string, string]>,
    artworkDataUrl?: string | null,
    trackResources?: AppleResource[]
  ) =>
    invoke<PlaylistMutationResult>("create_playlist", {
      name,
      description,
      tracks,
      artworkDataUrl: artworkDataUrl ?? null,
      trackResources,
    }),
  updatePlaylistDetails: (playlistId: string, name: string, description: string | null) =>
    invoke<PlaylistMutationResult>("update_playlist_details", {
      playlistId,
      name,
      description,
    }),
  setPlaylistArtwork: (playlistId: string, artworkDataUrl: string | null) =>
    invoke<PlaylistMutationResult>("set_playlist_artwork", {
      playlistId,
      artworkDataUrl,
    }),
  deletePlaylist: (playlistId: string) =>
    invoke<DeletePlaylistResult>("delete_playlist", { playlistId }),
  addTracksToPlaylist: (
    playlistId: string,
    tracks: Array<[string, string]>,
    trackResources?: AppleResource[]
  ) =>
    invoke<PlaylistMutationResult>("add_tracks_to_playlist", {
      playlistId,
      tracks,
      trackResources,
    }),
  updatePlaylistTracks: (
    playlistId: string,
    tracks: Array<[string, string]>,
    trackResources?: AppleResource[]
  ) =>
    invoke<PlaylistMutationResult>("update_playlist_tracks", {
      playlistId,
      tracks,
      trackResources,
    }),
  syncPlaylistWithCloud: (playlistId: string) =>
    invoke<PlaylistMutationResult>("sync_playlist_with_cloud", { playlistId }),

  fetchTrackLyrics: (params: {
    catalogSongId?: string | null;
    trackName: string;
    artistName: string;
    albumName?: string | null;
    durationSecs?: number | null;
  }) => invoke<ParsedLyrics>("fetch_track_lyrics", params),

  syncLibrary: () => invoke<LibrarySyncStats>("sync_library"),
  getCachedLibraryTracks: () => invoke<CachedTrack[]>("get_cached_library_tracks"),
  fuzzySearchLibraryTracks: (query: string, limit?: number) =>
    invoke<CachedTrack[]>("fuzzy_search_library_tracks", { query, limit }),
  getCachedLibraryResources: (kind: string) =>
    invoke<AppleResource[]>("get_cached_library_resources", { kind }),
  getRecentSearches: () => invoke<string[]>("get_recent_searches"),
  clearRecentSearches: () => invoke<void>("clear_recent_searches"),
  getArtworkStats: () => invoke<ArtworkCacheStats>("get_artwork_stats"),
  clearAllCaches: () => invoke<void>("clear_all_caches"),

  getAppVersion: () => invoke<string>("get_app_version"),
  checkForUpdates: () => invoke<UpdateCheckResult>("check_for_updates"),
  downloadAndInstallUpdate: (downloadUrl: string, assetName?: string | null) =>
    invoke<void>("download_and_install_update", {
      downloadUrl,
      assetName: assetName ?? null,
    }),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<void>("save_settings", { settings }),

  updateSmtc: (payload: {
    title: string;
    artist: string;
    album: string;
    coverUrl?: string | null;
    durationSecs?: number | null;
    positionSecs?: number | null;
    isPlaying: boolean;
  }) => invoke<void>("update_smtc", { payload }),
  broadcastPlaybackState: (payload: unknown) =>
    invoke<void>("broadcast_playback_state", { payload }),
  sendPlaybackCommand: (command: unknown) =>
    invoke<void>("send_playback_command", { command }),
  updateDiscordPresence: (
    payload: {
      title: string;
      artist: string;
      album: string;
      artworkUrl?: string | null;
      durationSecs?: number | null;
      positionSecs?: number | null;
      isPlaying: boolean;
    } | null
  ) => invoke<void>("update_discord_presence", { payload }),
  saveIntegrationCredentials: (payload: {
    discordClientId?: string;
    lastfmApiKey?: string;
    lastfmApiSecret?: string;
  }) => invoke<void>("save_integration_credentials", payload),
  getIntegrationStatus: () => invoke<IntegrationStatus>("get_integration_status"),
  lastfmStartAuth: () => invoke<[string, string]>("lastfm_start_auth"),
  lastfmCompleteAuth: (token: string) => invoke<string>("lastfm_complete_auth", { token }),
  lastfmDisconnect: () => invoke<void>("lastfm_disconnect"),
  lastfmUpdateNowPlaying: (params: {
    track: string;
    artist: string;
    album?: string | null;
    durationSecs?: number | null;
  }) => invoke<void>("lastfm_update_now_playing", params),
  lastfmScrobble: (params: {
    track: string;
    artist: string;
    album?: string | null;
    timestampUnix: number;
  }) => invoke<void>("lastfm_scrobble", params),

  toggleMiniPlayer: () => invoke<boolean>("toggle_mini_player"),
  setMiniPlayerExpanded: (expanded: boolean) =>
    invoke<void>("set_mini_player_expanded", { expanded }),
  showMainWindow: () => invoke<void>("show_main_window"),
};
