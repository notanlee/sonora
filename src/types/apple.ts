export interface Artwork {
  url: string;
  width?: number;
  height?: number;
  bgColor?: string;
  textColor1?: string;
  textColor2?: string;
  textColor3?: string;
  textColor4?: string;
}

export interface EditorialVideoVariant {
  previewFrame?: Artwork;
  video?: string;
}

export interface EditorialVideo {
  motionDetailSquare?: EditorialVideoVariant;
  motionDetailTall?: EditorialVideoVariant;
  motionSquareVideo1x1?: EditorialVideoVariant;
  motionTallVideo3x4?: EditorialVideoVariant;
  motionArtistFullscreen16x9?: EditorialVideoVariant;
  motionArtistWide16x9?: EditorialVideoVariant;
  motionArtistSquare1x1?: EditorialVideoVariant;
  [key: string]: EditorialVideoVariant | undefined;
}

export interface PlayParams {
  id: string;
  kind: string;
  catalogId?: string;
  isLibrary?: boolean;
  reporting?: boolean;
  format?: string;
  stationHash?: string;
}

export interface AppleResource {
  id: string;
  type: string;
  href?: string;
  attributes: {
    name?: string;
    title?: string;
    artistName?: string;
    albumName?: string;
    curatorName?: string;
    genreNames?: string[];
    durationInMillis?: number;
    trackNumber?: number;
    discNumber?: number;
    releaseDate?: string;
    copyright?: string;
    contentRating?: string;
    audioTraits?: string[];
    audioVariants?: string[];
    artwork?: Artwork;
    editorialArtwork?: Record<string, Artwork | undefined>;
    editorialVideo?: EditorialVideo;
    editorialNotes?: {
      standard?: string;
      short?: string;
      tagline?: string;
    };
    description?: {
      standard?: string;
      short?: string;
    };
    playParams?: PlayParams;
    url?: string;
    isLive?: boolean;
    mediaKind?: string;
    reason?: {
      stringForDisplay?: string;
    };
    [key: string]: unknown;
  };
  relationships?: Record<
    string,
    {
      href?: string;
      next?: string;
      data: AppleResource[];
      attributes?: Record<string, unknown>;
      meta?: Record<string, unknown>;
    }
  >;
  views?: Record<
    string,
    {
      href?: string;
      next?: string;
      data: AppleResource[];
      attributes?: { title?: string; [key: string]: unknown };
    }
  >;
  meta?: {
    isLocalOnly?: boolean;
    hasLocalChanges?: boolean;
    [key: string]: unknown;
  };
}

export interface PlaylistMutationResult {
  playlist: AppleResource;
  syncedToApple: boolean;
  fallbackReason?: string | null;
}

export interface DeletePlaylistResult {
  deleted: boolean;
  syncedToApple: boolean;
  fallbackReason?: string | null;
}

export interface AuthStatus {
  hasDeveloperToken: boolean;
  developerTokenExp: number | null;
  developerTokenIss: string | null;
  isSignedIn: boolean;
  storefront: string;
}

export interface MusicKitCredentials {
  developerToken: string;
  mediaUserToken: string | null;
  storefront: string;
  proxyPort: number | null;
}

export interface LyricWord {
  text: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  startMs: number;
  endMs: number;
  text: string;
  words: LyricWord[];
  isBackground: boolean;
  translation: string | null;
}

export interface ParsedLyrics {
  source: "apple_syllable" | "apple_line" | "lrclib_synced" | "lrclib_plain" | "none";
  isSynced: boolean;
  isSyllableSynced: boolean;
  lines: LyricLine[];
  plainText: string | null;
}

export interface CachedTrack {
  id: string;
  catalogId: string | null;
  name: string;
  artistName: string;
  albumName: string;
  albumId: string | null;
  artistId: string | null;
  genre: string | null;
  durationMs: number;
  trackNumber: number | null;
  artworkUrl: string | null;
  isExplicit: boolean;
  audioVariants: string[];
  playParamsJson: string | null;
  dateAdded: string | null;
}

export type UiDensity = "compact" | "default" | "spacious";
export type TrackDisplay = "default" | "compact";
export type HdrMode = "full" | "standard";
export type PlayerBarLayout = "floating" | "docked";
export type StreamingQuality = "high" | "standard";

export interface AppSettings {
  theme: "system" | "dark" | "light";
  vibrancy: "mica" | "acrylic" | "none";
  accentColor: string;
  animatedArtwork: boolean;
  crossfadeSecs: number;
  soundCheck: boolean;
  minimizeToTray: boolean;
  discordRpcEnabled: boolean;
  lastfmEnabled: boolean;
  artworkCacheLimitMb: number;
  hotkeys: Record<string, string>;

  // R4 Visual & Accessibility Customization
  textSizePx: number;
  uiDensity: UiDensity;
  trackDisplay: TrackDisplay;
  zoomLevel: number;
  saturation: number;
  saturationCustomColors: boolean;
  highContrast: boolean;
  syncContrast: boolean;
  hdrMode: HdrMode;

  // R4 Matching Theme & Layout Options
  ambientBackground: boolean;
  playerBarLayout: PlayerBarLayout;

  // R4 Playback-Engine-Supported Audio Options
  streamingQuality: StreamingQuality;
  audioOutputDeviceId: string;
  autoplayDefault: boolean;
  eqGains: number[];
}

export interface QueueTrack {
  id: string;
  catalogId?: string;
  title: string;
  artist: string;
  album: string;
  albumId?: string;
  artistId?: string;
  artworkUrl: string;
  animatedVideoUrl?: string;
  durationMs: number;
  isExplicit?: boolean;
  audioTraits?: string[];
  playParams?: PlayParams;
  kind?: string;
}

export interface ArtworkCacheStats {
  fileCount: number;
  totalBytes: number;
  dirPath: string;
}

export interface LibrarySyncStats {
  tracks: number;
  albums: number;
  artists: number;
  playlists: number;
}

export interface IntegrationStatus {
  hasDiscordClientId: boolean;
  hasLastfmKeys: boolean;
  isLastfmConnected: boolean;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string;
  releaseUrl: string;
  downloadUrl?: string | null;
  assetName?: string | null;
  publishedAt?: string | null;
}
