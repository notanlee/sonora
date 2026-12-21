use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    System,
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn from_setting(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::Dark,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppRoute {
    #[default]
    Home,
    Browse,
    Radio,
    Search(String),
    LibraryRecent,
    LibraryArtists,
    LibraryAlbums,
    LibrarySongs,
    LibraryGenres,
    LibraryVideos,
    LibraryPlaylists,
    Album { id: String, is_library: bool },
    Artist { id: String, is_library: bool },
    Playlist { id: String, is_library: bool },
    Settings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artwork {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub bg_color: Option<String>,
    pub text_color1: Option<String>,
    pub text_color2: Option<String>,
    pub text_color3: Option<String>,
    pub text_color4: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorialVideoVariant {
    pub preview_frame: Option<Artwork>,
    pub video: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EditorialVideo {
    pub motion_detail_square: Option<EditorialVideoVariant>,
    pub motion_detail_tall: Option<EditorialVideoVariant>,
    pub motion_square_video_1x1: Option<EditorialVideoVariant>,
    pub motion_tall_video_3x4: Option<EditorialVideoVariant>,
    #[serde(rename = "motionArtistFullscreen16x9")]
    pub motion_artist_fullscreen_16x9: Option<EditorialVideoVariant>,
    #[serde(rename = "motionArtistWide16x9")]
    pub motion_artist_wide_16x9: Option<EditorialVideoVariant>,
    #[serde(rename = "motionArtistSquare1x1")]
    pub motion_artist_square_1x1: Option<EditorialVideoVariant>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlayParams {
    pub id: String,
    pub kind: String,
    pub catalog_id: Option<String>,
    pub is_library: Option<bool>,
    pub reporting: Option<bool>,
    pub format: Option<String>,
    pub station_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorialNotes {
    pub standard: Option<String>,
    pub short: Option<String>,
    pub tagline: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub id: String,
    #[serde(rename = "type")]
    pub resource_type: String,
    pub href: Option<String>,
    #[serde(default)]
    pub attributes: HashMap<String, Value>,
    #[serde(default)]
    pub relationships: HashMap<String, Relationship>,
    #[serde(default)]
    pub views: HashMap<String, Relationship>,
    #[serde(default)]
    pub meta: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relationship {
    pub href: Option<String>,
    pub next: Option<String>,
    #[serde(default)]
    pub data: Vec<Resource>,
    #[serde(default)]
    pub attributes: HashMap<String, Value>,
    #[serde(default)]
    pub meta: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiListResponse {
    #[serde(default)]
    pub data: Vec<Resource>,
    pub next: Option<String>,
    #[serde(default)]
    pub meta: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartsResponse {
    #[serde(default)]
    pub results: HashMap<String, Vec<ChartCollection>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartCollection {
    pub chart: String,
    pub name: Option<String>,
    pub href: Option<String>,
    pub next: Option<String>,
    #[serde(default)]
    pub data: Vec<Resource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    #[serde(default)]
    pub results: HashMap<String, SearchCategoryResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchCategoryResult {
    pub href: Option<String>,
    pub next: Option<String>,
    #[serde(default)]
    pub data: Vec<Resource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHintsResponse {
    pub results: SearchHintsResults,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHintsResults {
    #[serde(default)]
    pub terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub has_developer_token: bool,
    pub developer_token_exp: Option<i64>,
    pub developer_token_iss: Option<String>,
    pub is_signed_in: bool,
    pub storefront: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub words: Vec<LyricWord>,
    pub is_background: bool,
    pub translation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLyrics {
    pub source: String, // "apple_syllable" | "apple_line" | "lrclib_synced" | "lrclib_plain" | "none"
    pub is_synced: bool,
    pub is_syllable_synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedTrack {
    pub id: String,
    pub catalog_id: Option<String>,
    pub name: String,
    pub artist_name: String,
    pub album_name: String,
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub track_number: Option<u32>,
    pub artwork_url: Option<String>,
    pub is_explicit: bool,
    pub audio_variants: Vec<String>,
    pub play_params_json: Option<String>,
    pub date_added: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,        // "system" | "dark" | "light"
    pub vibrancy: String,     // "mica" | "acrylic" | "none"
    pub accent_color: String, // hex e.g. "#FA2D48"
    pub animated_artwork: bool,
    pub crossfade_secs: f32,
    pub sound_check: bool,
    pub minimize_to_tray: bool,
    pub discord_rpc_enabled: bool,
    pub lastfm_enabled: bool,
    pub artwork_cache_limit_mb: u64,
    pub hotkeys: HashMap<String, String>,
    pub text_size_px: u32,
    pub ui_density: String,
    pub track_display: String,
    pub zoom_level: u32,
    pub saturation: u32,
    pub saturation_custom_colors: bool,
    pub high_contrast: bool,
    pub sync_contrast: bool,
    pub hdr_mode: String,
    pub ambient_background: bool,
    pub player_bar_layout: String,
    pub streaming_quality: String,
    pub audio_output_device_id: String,
    pub autoplay_default: bool,
    pub eq_gains: Vec<f32>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut hotkeys = HashMap::new();
        hotkeys.insert("play_pause".into(), "MediaPlayPause".into());
        hotkeys.insert("next".into(), "MediaTrackNext".into());
        hotkeys.insert("previous".into(), "MediaTrackPrevious".into());
        hotkeys.insert("volume_up".into(), "CommandOrControl+Alt+Up".into());
        hotkeys.insert("volume_down".into(), "CommandOrControl+Alt+Down".into());
        hotkeys.insert("favorite".into(), "CommandOrControl+Alt+L".into());
        hotkeys.insert("mini_player".into(), "CommandOrControl+Alt+M".into());

        Self {
            theme: "dark".into(),
            vibrancy: "mica".into(),
            accent_color: "#FA2D48".into(),
            animated_artwork: true,
            crossfade_secs: 0.0,
            sound_check: true,
            minimize_to_tray: true,
            discord_rpc_enabled: false,
            lastfm_enabled: false,
            artwork_cache_limit_mb: 512,
            hotkeys,
            text_size_px: 16,
            ui_density: "default".into(),
            track_display: "default".into(),
            zoom_level: 100,
            saturation: 100,
            saturation_custom_colors: false,
            high_contrast: false,
            sync_contrast: true,
            hdr_mode: "full".into(),
            ambient_background: true,
            player_bar_layout: "floating".into(),
            streaming_quality: "high".into(),
            audio_output_device_id: String::new(),
            autoplay_default: true,
            eq_gains: vec![0.0; 10],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QueueTrack {
    pub id: String,
    pub catalog_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    pub artwork_url: String,
    pub animated_video_url: Option<String>,
    pub duration_ms: u64,
    pub is_explicit: bool,
    pub audio_traits: Vec<String>,
    pub play_params: Option<PlayParams>,
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCacheStats {
    pub file_count: usize,
    pub total_bytes: u64,
    pub dir_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySyncStats {
    pub tracks: usize,
    pub albums: usize,
    pub artists: usize,
    pub playlists: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationStatus {
    pub has_discord_client_id: bool,
    pub has_lastfm_keys: bool,
    pub is_lastfm_connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistMutationResult {
    pub playlist: Resource,
    pub synced_to_apple: bool,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePlaylistResult {
    pub deleted: bool,
    pub synced_to_apple: bool,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_notes: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub published_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_app_settings_deserialize_with_defaults() {
        let legacy_json = r##"{
            "theme": "light",
            "vibrancy": "acrylic",
            "accentColor": "#10B981",
            "animatedArtwork": false,
            "crossfadeSecs": 4.0,
            "soundCheck": false,
            "minimizeToTray": false,
            "discordRpcEnabled": true,
            "lastfmEnabled": true,
            "artworkCacheLimitMb": 1024,
            "hotkeys": {
                "play_pause": "Space"
            }
        }"##;

        let parsed: AppSettings = serde_json::from_str(legacy_json).expect("legacy json parses");
        assert_eq!(parsed.theme, "light");
        assert_eq!(parsed.vibrancy, "acrylic");
        assert_eq!(parsed.accent_color, "#10B981");
        assert!(!parsed.animated_artwork);
        assert_eq!(parsed.crossfade_secs, 4.0);
        assert!(!parsed.sound_check);
        assert!(!parsed.minimize_to_tray);
        assert!(parsed.discord_rpc_enabled);
        assert!(parsed.lastfm_enabled);
        assert_eq!(parsed.artwork_cache_limit_mb, 1024);
        assert_eq!(parsed.hotkeys.get("play_pause").map(String::as_str), Some("Space"));

        assert_eq!(parsed.text_size_px, 16);
        assert_eq!(parsed.ui_density, "default");
        assert_eq!(parsed.track_display, "default");
        assert_eq!(parsed.zoom_level, 100);
        assert_eq!(parsed.saturation, 100);
        assert!(!parsed.saturation_custom_colors);
        assert!(!parsed.high_contrast);
        assert!(parsed.sync_contrast);
        assert_eq!(parsed.hdr_mode, "full");
        assert!(parsed.ambient_background);
        assert_eq!(parsed.player_bar_layout, "floating");
        assert_eq!(parsed.streaming_quality, "high");
        assert_eq!(parsed.audio_output_device_id, "");
        assert!(parsed.autoplay_default);
        assert_eq!(parsed.eq_gains, vec![0.0; 10]);
    }

    #[test]
    fn editorial_video_deserializes_artist_motion_fields() {
        let json = r##"{
            "motionArtistWide16x9": {
                "previewFrame": { "url": "https://example.com/wide.jpg" },
                "video": "https://example.com/wide.m3u8"
            },
            "motionArtistFullscreen16x9": {
                "video": "https://example.com/full.mp4"
            },
            "motionArtistSquare1x1": {
                "video": "https://example.com/sq.m3u8"
            }
        }"##;

        let parsed: EditorialVideo = serde_json::from_str(json).expect("editorial video parses");
        assert_eq!(
            parsed
                .motion_artist_wide_16x9
                .as_ref()
                .and_then(|v| v.video.as_deref()),
            Some("https://example.com/wide.m3u8")
        );
        assert_eq!(
            parsed
                .motion_artist_fullscreen_16x9
                .as_ref()
                .and_then(|v| v.video.as_deref()),
            Some("https://example.com/full.mp4")
        );
        assert_eq!(
            parsed
                .motion_artist_square_1x1
                .as_ref()
                .and_then(|v| v.video.as_deref()),
            Some("https://example.com/sq.m3u8")
        );
        assert!(parsed.motion_detail_square.is_none());
    }
}
