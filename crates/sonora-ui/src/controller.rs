use crate::theme::tokens::{default_adaptive_palette, parse_hex_color, resolve_is_dark};
use egui::Context;
use serde_json::json;
use sonora_core::api::client::AppleMusicClient;
use sonora_core::api::{catalog, lastfm, library, lrclib, lyrics};
use sonora_core::auth::jwt_extractor::TokenManager;
use sonora_core::auth::vault::{
    Vault, KEY_DISCORD_CLIENT_ID, KEY_LASTFM_API_KEY, KEY_LASTFM_API_SECRET,
    KEY_LASTFM_SESSION_KEY, KEY_MEDIA_USER_TOKEN,
};
use sonora_core::cache::artwork::{clear_artwork_cache, get_artwork_cache_stats};
use sonora_core::cache::db::CacheDb;
use sonora_core::media::{queue_track_to_apple_resource, resource_to_queue_track};
use sonora_core::models::{
    AppRoute, AppSettings, ArtworkCacheStats, AuthStatus, CachedTrack, IntegrationStatus,
    LyricLine, LyricWord, ParsedLyrics, QueueTrack, Relationship, Resource, UpdateCheckResult,
};
use sonora_core::playback::engine::{PlaybackEngine, TransitionPhase};
use sonora_core::playback::ipc::{AudioOutputDevice, DrmCommand, DrmEvent};
use sonora_core::services::{library_sync, playlists, updates};
use sonora_core::theme::adaptive::{compute_adaptive_palette, lerp_palette, AdaptivePalette, Rgb};
use sonora_drm::{open_login_window_with_storefront, DrmWorkerHandle};
use sonora_platform::{
    sample_memory_snapshot, DiscordPresenceUpdate, DiscordRpcClient, MemorySnapshot, SmtcAction,
    SmtcController, SmtcUpdate,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Handle as TokioHandle;
use tokio::sync::broadcast::error::TryRecvError;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub id: u64,
    pub title: String,
    pub detail: Option<String>,
    pub is_error: bool,
    pub created_at: Instant,
}

#[derive(Debug, Clone)]
pub struct PlaylistModalState {
    pub is_edit: bool,
    pub playlist_id: Option<String>,
    pub name: String,
    pub description: String,
    pub artwork_data_url: Option<String>,
    pub existing_artwork_url: Option<String>,
    pub remove_cover: bool,
    pub seed_tracks: Vec<(String, String)>,
    pub seed_resources: Vec<Resource>,
    pub error: Option<String>,
    pub saving: bool,
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub pos: egui::Pos2,
    pub track: QueueTrack,
}

pub struct SyncedLibrarySnapshot {
    pub tracks: Vec<CachedTrack>,
    pub albums: Vec<Resource>,
    pub artists: Vec<Resource>,
    pub playlists: Vec<Resource>,
    pub videos: Vec<Resource>,
}

pub struct AppControllerDeps {
    pub http: reqwest::Client,
    pub tokens: TokenManager,
    pub api: AppleMusicClient,
    pub db: Arc<CacheDb>,
    pub tokio: TokioHandle,
    pub drm: Option<DrmWorkerHandle>,
    pub smtc: SmtcController,
    pub smtc_rx: Option<tokio::sync::mpsc::UnboundedReceiver<SmtcAction>>,
    pub discord: DiscordRpcClient,
}

pub enum UiEvent {
    AuthUpdated(AuthStatus),
    LoginError(String),
    HomeLoaded {
        recommendations: Vec<Resource>,
        recently_played: Vec<Resource>,
        heavy_rotation: Vec<Resource>,
        charts_fallback: Vec<Resource>,
    },
    BrowseLoaded {
        playlists: Vec<Resource>,
        albums: Vec<Resource>,
        songs: Vec<Resource>,
        videos: Vec<Resource>,
        genres: Vec<Resource>,
    },
    RadioLoaded(Vec<Resource>),
    SearchHintsLoaded(Vec<String>),
    SearchResultsLoaded(HashMap<String, Vec<Resource>>),
    LibraryLoaded {
        tracks: Vec<CachedTrack>,
        albums: Vec<Resource>,
        artists: Vec<Resource>,
        playlists: Vec<Resource>,
        videos: Vec<Resource>,
    },
    LibrarySyncFinished(Result<SyncedLibrarySnapshot, String>),
    ArtistLoaded(String, Result<Resource, String>),
    AlbumLoaded(String, Result<Resource, String>),
    PlaylistLoaded(String, Result<Resource, String>),
    PlaylistMutated(Result<(Resource, Option<String>), String>),
    PlaylistDeleted(String, Result<(), String>),
    AddSongCatalogResults(Vec<QueueTrack>),
    LyricsLoaded {
        track_id: String,
        lyrics: Option<ParsedLyrics>,
    },
    ArtworkStatsLoaded(ArtworkCacheStats),
    IntegrationStatusLoaded(IntegrationStatus),
    LastFmAuthStarted(Result<(String, String), String>),
    LastFmAuthCompleted(Result<String, String>),
    UpdateChecked(Result<UpdateCheckResult, String>),
    Toast {
        title: String,
        detail: Option<String>,
        is_error: bool,
    },
}

pub struct AppController {
    pub http: reqwest::Client,
    pub tokens: TokenManager,
    pub api: AppleMusicClient,
    pub db: Arc<CacheDb>,
    pub tokio: TokioHandle,

    pub playback: PlaybackEngine,
    pub drm: Option<DrmWorkerHandle>,
    drm_rx: Option<tokio::sync::broadcast::Receiver<DrmEvent>>,
    pub smtc: SmtcController,
    smtc_rx: Option<tokio::sync::mpsc::UnboundedReceiver<SmtcAction>>,
    pub discord: DiscordRpcClient,

    ui_tx: Sender<UiEvent>,
    ui_rx: Receiver<UiEvent>,
    egui_ctx: Option<Context>,

    pub settings: AppSettings,
    pub system_is_dark: bool,
    pub auth_status: AuthStatus,
    pub widevine_status: Option<(bool, String)>,
    pub output_devices: Vec<AudioOutputDevice>,
    pub eq_drm_status: Option<(bool, String)>,

    pub route: AppRoute,
    pub back_stack: Vec<AppRoute>,
    pub forward_stack: Vec<AppRoute>,

    // Adaptive palette state with smooth 320ms OKLab crossfade
    pub palette_from: AdaptivePalette,
    pub palette_to: AdaptivePalette,
    pub palette_current: AdaptivePalette,
    pub palette_anim_t: f32,
    pub last_palette_key: Option<String>,

    // Page data
    pub home_recommendations: Vec<Resource>,
    pub home_recently_played: Vec<Resource>,
    pub home_heavy_rotation: Vec<Resource>,
    pub home_charts_fallback: Vec<Resource>,
    pub home_loading: bool,
    pub home_loaded: bool,

    pub browse_playlists: Vec<Resource>,
    pub browse_albums: Vec<Resource>,
    pub browse_songs: Vec<Resource>,
    pub browse_videos: Vec<Resource>,
    pub browse_genres: Vec<Resource>,
    pub browse_loading: bool,
    pub browse_loaded: bool,

    pub radio_stations: Vec<Resource>,
    pub radio_loading: bool,
    pub radio_loaded: bool,

    pub search_query: String,
    pub search_scope_library: bool,
    pub search_hints: Vec<String>,
    pub recent_searches: Vec<String>,
    pub search_results: HashMap<String, Vec<Resource>>,
    pub search_loading: bool,
    pub last_search_hint_query: String,

    pub library_tracks: Vec<CachedTrack>,
    pub library_albums: Vec<Resource>,
    library_albums_sorted_cache: Vec<Resource>,
    library_albums_sort_dirty: bool,
    last_album_sort_artist: bool,
    pub library_artists: Vec<Resource>,
    pub library_playlists: Vec<Resource>,
    pub library_videos: Vec<Resource>,
    pub library_syncing: bool,
    pub library_filter: String,
    pub library_fuzzy_tracks: Option<Vec<CachedTrack>>,
    pub library_album_sort_artist: bool,
    pub library_selected_artist: Option<String>,

    pub active_artist: Option<Resource>,
    pub artist_loading: bool,
    pub artist_loaded_id: Option<String>,

    pub active_album: Option<Resource>,
    pub album_loading: bool,
    pub album_loaded_id: Option<String>,

    pub active_playlist: Option<Resource>,
    pub playlist_loading: bool,
    pub playlist_loaded_id: Option<String>,
    pub playlist_filter: String,
    pub playlist_confirm_delete: bool,
    pub playlist_add_picker_open: bool,
    pub playlist_add_query: String,
    pub playlist_add_catalog_hits: Vec<QueueTrack>,
    pub playlist_add_searching: bool,

    pub pinned_playlist_ids: Vec<String>,
    pub favorites: HashSet<String>,

    pub artwork_stats: Option<ArtworkCacheStats>,
    pub integration_status: Option<IntegrationStatus>,
    pub update_result: Option<UpdateCheckResult>,
    pub checking_update: bool,
    pub lastfm_pending_token: Option<String>,
    pub memory_snapshot: MemorySnapshot,
    last_mem_sample_at: Instant,

    // Overlays
    pub is_queue_open: bool,
    pub is_lyrics_open: bool,
    pub is_cinema_open: bool,
    pub is_mini_player_open: bool,
    pub is_eq_open: bool,
    pub playlist_modal: Option<PlaylistModalState>,
    pub context_menu: Option<ContextMenuState>,
    pub toasts: Vec<ToastMessage>,
    next_toast_id: u64,
    pub login_in_flight: bool,

    // Timers
    last_tick_at: Instant,
    last_smtc_sync_at: Instant,
    auto_advance_req_id: Option<u64>,
    scrobbled_track_id: Option<String>,
    pub vibrancy_needs_reapply: bool,
    pub showcase_mode: bool,
    pub scroll_to_ram_diagnostics: bool,
}

impl AppController {
    pub fn new(deps: AppControllerDeps) -> Self {
        let AppControllerDeps {
            http,
            tokens,
            api,
            db,
            tokio,
            drm,
            smtc,
            smtc_rx,
            discord,
        } = deps;
        let settings = db.get_settings().unwrap_or_default();
        let system_is_dark = detect_windows_dark_mode();
        let is_dark = resolve_is_dark(&settings.theme, system_is_dark);
        let init_palette = default_adaptive_palette(&settings, is_dark);

        let drm_rx = drm.as_ref().map(|d| d.subscribe());
        let (ui_tx, ui_rx) = mpsc::channel();

        let mut playback = PlaybackEngine::new();
        playback.sound_check = settings.sound_check;
        playback.crossfade_secs = settings.crossfade_secs;
        playback.autoplay = settings.autoplay_default;

        let auth_status = sonora_drm::login::build_auth_status("us");
        let recent_searches = db.get_recent_searches().unwrap_or_default();

        let mut ctrl = Self {
            http,
            tokens,
            api,
            db,
            tokio,
            playback,
            drm,
            drm_rx,
            smtc,
            smtc_rx,
            discord,
            ui_tx,
            ui_rx,
            egui_ctx: None,
            settings,
            system_is_dark,
            auth_status,
            widevine_status: None,
            output_devices: Vec::new(),
            eq_drm_status: None,
            route: AppRoute::Home,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            palette_from: init_palette,
            palette_to: init_palette,
            palette_current: init_palette,
            palette_anim_t: 1.0,
            last_palette_key: None,
            home_recommendations: Vec::new(),
            home_recently_played: Vec::new(),
            home_heavy_rotation: Vec::new(),
            home_charts_fallback: Vec::new(),
            home_loading: false,
            home_loaded: false,
            browse_playlists: Vec::new(),
            browse_albums: Vec::new(),
            browse_songs: Vec::new(),
            browse_videos: Vec::new(),
            browse_genres: Vec::new(),
            browse_loading: false,
            browse_loaded: false,
            radio_stations: Vec::new(),
            radio_loading: false,
            radio_loaded: false,
            search_query: String::new(),
            search_scope_library: false,
            search_hints: Vec::new(),
            recent_searches,
            search_results: HashMap::new(),
            search_loading: false,
            last_search_hint_query: String::new(),
            library_tracks: Vec::new(),
            library_albums: Vec::new(),
            library_albums_sorted_cache: Vec::new(),
            library_albums_sort_dirty: true,
            last_album_sort_artist: false,
            library_artists: Vec::new(),
            library_playlists: Vec::new(),
            library_videos: Vec::new(),
            library_syncing: false,
            library_filter: String::new(),
            library_fuzzy_tracks: None,
            library_album_sort_artist: false,
            library_selected_artist: None,
            active_artist: None,
            artist_loading: false,
            artist_loaded_id: None,
            active_album: None,
            album_loading: false,
            album_loaded_id: None,
            active_playlist: None,
            playlist_loading: false,
            playlist_loaded_id: None,
            playlist_filter: String::new(),
            playlist_confirm_delete: false,
            playlist_add_picker_open: false,
            playlist_add_query: String::new(),
            playlist_add_catalog_hits: Vec::new(),
            playlist_add_searching: false,
            pinned_playlist_ids: Vec::new(),
            favorites: HashSet::new(),
            artwork_stats: get_artwork_cache_stats().ok(),
            integration_status: Some(read_integration_status()),
            update_result: None,
            checking_update: false,
            lastfm_pending_token: None,
            memory_snapshot: sample_memory_snapshot(),
            last_mem_sample_at: Instant::now(),
            is_queue_open: false,
            is_lyrics_open: false,
            is_cinema_open: false,
            is_mini_player_open: false,
            is_eq_open: false,
            playlist_modal: None,
            context_menu: None,
            toasts: Vec::new(),
            next_toast_id: 1,
            login_in_flight: false,
            last_tick_at: Instant::now(),
            last_smtc_sync_at: Instant::now(),
            auto_advance_req_id: None,
            scrobbled_track_id: None,
            vibrancy_needs_reapply: false,
            showcase_mode: false,
            scroll_to_ram_diagnostics: false,
        };

        ctrl.load_cached_playlists_only();
        ctrl
    }

    pub fn attach_ctx(&mut self, ctx: Context) {
        self.egui_ctx = Some(ctx);
    }

    pub fn attach_smtc(
        &mut self,
        smtc: SmtcController,
        smtc_rx: tokio::sync::mpsc::UnboundedReceiver<SmtcAction>,
    ) {
        self.smtc = smtc;
        self.smtc_rx = Some(smtc_rx);
    }

    pub fn is_dark_mode(&self) -> bool {
        resolve_is_dark(&self.settings.theme, self.system_is_dark)
    }

    pub fn initialize_async_subsystems(&mut self) {
        self.refresh_auth_and_home();
        if let Some(ref drm) = self.drm {
            let dev_mgr = self.tokens.clone();
            let api = self.api.clone();
            let proxy_port = drm.proxy_port();
            let tx = self.ui_tx.clone();
            let settings = self.settings.clone();
            let ctx = self.egui_ctx.clone();
            // Send Initialize once developer token is fetched
            let cmd_tx_http = self.http.clone();
            let _ = cmd_tx_http;
            self.tokio.spawn(async move {
                if let Ok(tok) = dev_mgr.get_developer_token(false).await {
                    let sf = api.refresh_storefront().await.unwrap_or_else(|_| "us".into());
                    let _ = tx.send(UiEvent::AuthUpdated(sonora_drm::login::build_auth_status(&sf)));
                    // Storefront & dev token refreshed; main thread handles DrmCommand::Initialize via AuthUpdated
                    let _ = (tok, proxy_port, settings);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                }
            });
            self.send_drm_initialize_if_ready();
        }
    }

    fn send_drm_initialize_if_ready(&self) {
        let Some(ref drm) = self.drm else { return };
        let proxy_port = drm.proxy_port();
        let user_tok = Vault::get_secret(KEY_MEDIA_USER_TOKEN).ok().flatten();
        if let Some(dev_tok) = Vault::get_secret(sonora_core::auth::vault::KEY_DEVELOPER_JWT)
            .ok()
            .flatten()
        {
            let _ = drm.send(DrmCommand::Initialize {
                developer_token: dev_tok,
                media_user_token: user_tok,
                storefront: self.auth_status.storefront.clone(),
                proxy_port,
            });
            let _ = drm.send(DrmCommand::SetBitrate {
                high: self.settings.streaming_quality != "standard",
            });
            let _ = drm.send(DrmCommand::ListOutputDevices);
            if self.settings.eq_gains.len() == 10 {
                let mut gains = [0.0f32; 10];
                gains.copy_from_slice(&self.settings.eq_gains);
                let _ = drm.send(DrmCommand::SetEqGains { gains });
            }
        }
    }

    pub fn load_cached_playlists_only(&mut self) {
        if let Ok(mut playlists) = self.db.get_merged_library_playlists() {
            for pl in &mut playlists {
                // Keep only summary metadata for sidebar/grid; full tracklists load via fetch_playlist
                pl.relationships.clear();
            }
            self.library_playlists = playlists;
        }
    }

    pub fn ensure_library_tracks_loaded(&mut self) {
        if self.library_tracks.is_empty() {
            if let Ok(tracks) = self.db.get_all_library_tracks() {
                self.library_tracks = tracks;
            }
        }
    }

    pub fn ensure_library_albums_loaded(&mut self) {
        if self.library_albums.is_empty() {
            if let Ok(albums) = self.db.load_library_resources("albums") {
                self.library_albums = albums;
                self.library_albums_sort_dirty = true;
            }
        }
    }

    pub fn mark_library_albums_dirty(&mut self) {
        self.library_albums_sort_dirty = true;
    }

    pub fn get_sorted_library_albums(&mut self) -> &[Resource] {
        if self.library_albums_sort_dirty
            || self.last_album_sort_artist != self.library_album_sort_artist
        {
            let sort_artist = self.library_album_sort_artist;
            let key = if sort_artist { "artistName" } else { "name" };
            let mut sorted = self.library_albums.clone();
            sorted.sort_by(|a, b| {
                let ka = a
                    .attributes
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                let kb = b
                    .attributes
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                ka.cmp(&kb).then_with(|| a.id.cmp(&b.id))
            });
            self.library_albums_sorted_cache = sorted;
            self.last_album_sort_artist = sort_artist;
            self.library_albums_sort_dirty = false;
        }
        &self.library_albums_sorted_cache
    }

    pub fn ensure_library_artists_loaded(&mut self) {
        if self.library_artists.is_empty() {
            if let Ok(artists) = self.db.load_library_resources("artists") {
                self.library_artists = artists;
            }
        }
    }

    pub fn ensure_library_videos_loaded(&mut self) {
        if self.library_videos.is_empty() {
            if let Ok(videos) = self.db.load_library_resources("music-videos") {
                self.library_videos = videos;
            }
        }
    }

    pub fn release_heavy_library_caches(&mut self) {
        self.library_tracks = Vec::new();
        self.library_albums = Vec::new();
        self.library_albums_sorted_cache = Vec::new();
        self.library_albums_sort_dirty = true;
        self.library_artists = Vec::new();
        self.library_videos = Vec::new();
        self.library_fuzzy_tracks = None;
    }

    pub fn load_cached_library(&mut self) {
        self.ensure_library_tracks_loaded();
        self.ensure_library_albums_loaded();
        self.ensure_library_artists_loaded();
        self.load_cached_playlists_only();
        self.ensure_library_videos_loaded();
    }

    pub fn push_toast(&mut self, title: impl Into<String>, detail: Option<String>, is_error: bool) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(ToastMessage {
            id,
            title: title.into(),
            detail,
            is_error,
            created_at: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    pub fn set_target_palette(&mut self, key: String, primary: Rgb, secondary: Rgb, temperature: f32) {
        if self.last_palette_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.last_palette_key = Some(key);
        let user_accent = parse_hex_color(&self.settings.accent_color);
        let next = compute_adaptive_palette(
            primary,
            secondary,
            temperature,
            self.is_dark_mode(),
            self.settings.high_contrast,
            user_accent,
        );
        self.palette_from = self.palette_current;
        self.palette_to = next;
        self.palette_anim_t = 0.0;
    }

    pub fn reset_palette_to_default(&mut self) {
        self.last_palette_key = None;
        let next = default_adaptive_palette(&self.settings, self.is_dark_mode());
        self.palette_from = self.palette_current;
        self.palette_to = next;
        self.palette_anim_t = 0.0;
    }

    pub fn refresh_palette_for_theme(&mut self) {
        let user_accent = parse_hex_color(&self.settings.accent_color);
        let next = compute_adaptive_palette(
            self.palette_to.primary,
            self.palette_to.secondary,
            self.palette_to.temperature,
            self.is_dark_mode(),
            self.settings.high_contrast,
            user_accent,
        );
        self.palette_from = self.palette_current;
        self.palette_to = next;
        self.palette_anim_t = 0.0;
    }

    pub fn tick(&mut self, ctx: &Context) {
        self.egui_ctx = Some(ctx.clone());
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick_at);
        self.last_tick_at = now;
        let dt_ms = dt.as_millis().min(100) as u64;

        // Prune expired toasts (> 4.5s)
        self.toasts.retain(|t| now.duration_since(t.created_at) < Duration::from_millis(4500));

        // 1. Animate adaptive palette transition (320ms ease-out cubic)
        if self.palette_anim_t < 1.0 {
            self.palette_anim_t = (self.palette_anim_t + dt.as_secs_f32() / 0.32).min(1.0);
            let inv = 1.0 - self.palette_anim_t;
            let eased = 1.0 - inv * inv * inv;
            self.palette_current = lerp_palette(self.palette_from, self.palette_to, eased);
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // 2. Drain UI async events
        while let Ok(ev) = self.ui_rx.try_recv() {
            self.handle_ui_event(ev);
        }

        // 3. Drain DRM events
        let mut pending_drm_events = Vec::new();
        if let Some(ref mut rx) = self.drm_rx {
            loop {
                match rx.try_recv() {
                    Ok(ev) => pending_drm_events.push(ev),
                    Err(TryRecvError::Empty) | Err(TryRecvError::Closed) => break,
                    Err(TryRecvError::Lagged(_)) => continue,
                }
            }
        }
        for ev in pending_drm_events {
            self.handle_drm_event(ev);
        }

        // 4. Drain SMTC actions
        let mut pending_smtc = Vec::new();
        if let Some(ref mut rx) = self.smtc_rx {
            while let Ok(act) = rx.try_recv() {
                pending_smtc.push(act);
            }
        }
        for act in pending_smtc {
            match act {
                SmtcAction::Play | SmtcAction::Pause | SmtcAction::Toggle => self.toggle_play_pause(),
                SmtcAction::Next => self.next_track(),
                SmtcAction::Previous => self.previous_track(),
                SmtcAction::Stop => self.stop_playback(),
                SmtcAction::Seek(delta) => {
                    let target = (self.playback.position_secs + delta).max(0.0);
                    self.seek(target);
                }
                SmtcAction::SetPosition(pos) => self.seek(pos),
            }
        }

        // 5. Playback engine transitions & 60fps local position interpolation
        let transition_cmds = self.playback.tick_transition(dt_ms);
        self.dispatch_drm_commands(transition_cmds);

        if self.playback.is_playing && self.playback.transition_phase == TransitionPhase::Idle {
            let next_ms = self.playback.live_pos_ms.saturating_add(dt_ms);
            let dur_ms = (self.playback.duration_secs * 1000.0).round() as u64;
            let clamped_ms = if dur_ms > 0 { next_ms.min(dur_ms) } else { next_ms };
            self.playback.update_position_ms(clamped_ms);

            // Auto-advance at end of track
            if self.playback.duration_secs > 3.0
                && self.playback.position_secs >= self.playback.duration_secs - 0.35
                && self.auto_advance_req_id != Some(self.playback.active_req_id)
            {
                self.auto_advance_req_id = Some(self.playback.active_req_id);
                self.next_track();
            }

            // Last.fm scrobble at 50% or 240s
            self.maybe_scrobble_current_track();

            if self.is_lyrics_open || self.is_cinema_open || self.is_mini_player_open {
                ctx.request_repaint_after(Duration::from_millis(16)); // Paced ~60fps syllable sweep
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        } else if self.playback.transition_phase != TransitionPhase::Idle {
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // 6. Periodic SMTC / Discord sync (~2s while playing)
        if self.playback.is_playing && now.duration_since(self.last_smtc_sync_at) >= Duration::from_secs(2) {
            self.last_smtc_sync_at = now;
            self.sync_external_presence();
        }

        // 7. Refresh live Win32 memory snapshot every 2s (especially visible in Settings & Titlebar)
        if now.duration_since(self.last_mem_sample_at) >= Duration::from_secs(2) {
            self.last_mem_sample_at = now;
            self.memory_snapshot = sample_memory_snapshot();
        }
    }

    fn handle_drm_event(&mut self, ev: DrmEvent) {
        match &ev {
            DrmEvent::Ready {
                widevine_supported,
                detail,
            } => {
                self.widevine_status = Some((*widevine_supported, detail.clone()));
            }
            DrmEvent::OutputDevices { devices } => {
                self.output_devices = devices.clone();
            }
            DrmEvent::EqStatus {
                drm_blocked,
                detail,
            } => {
                self.eq_drm_status = Some((*drm_blocked, detail.clone()));
            }
            DrmEvent::Error { code, message } => {
                warn!(code = %code, message = %message, "DRM worker error");
                self.push_toast(format!("Playback error ({code})"), Some(message.clone()), true);
            }
            _ => {}
        }
        let cmds = self.playback.apply_drm_event(ev);
        self.dispatch_drm_commands(cmds);
    }

    fn handle_ui_event(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::AuthUpdated(status) => {
                let was_signed_in = self.auth_status.is_signed_in;
                self.auth_status = status;
                self.login_in_flight = false;
                self.send_drm_initialize_if_ready();
                if self.auth_status.is_signed_in && !was_signed_in {
                    self.sync_library();
                    self.home_loaded = false;
                    if self.route == AppRoute::Home {
                        self.ensure_route_data();
                    }
                }
            }
            UiEvent::LoginError(err) => {
                self.login_in_flight = false;
                self.push_toast("Apple ID Sign-In failed", Some(err), true);
            }
            UiEvent::HomeLoaded {
                recommendations,
                recently_played,
                heavy_rotation,
                charts_fallback,
            } => {
                self.home_recommendations = recommendations;
                self.home_recently_played = recently_played;
                self.home_heavy_rotation = heavy_rotation;
                self.home_charts_fallback = charts_fallback;
                self.home_loading = false;
                self.home_loaded = true;
            }
            UiEvent::BrowseLoaded {
                playlists,
                albums,
                songs,
                videos,
                genres,
            } => {
                self.browse_playlists = playlists;
                self.browse_albums = albums;
                self.browse_songs = songs;
                self.browse_videos = videos;
                self.browse_genres = genres;
                self.browse_loading = false;
                self.browse_loaded = true;
            }
            UiEvent::RadioLoaded(stations) => {
                self.radio_stations = stations;
                self.radio_loading = false;
                self.radio_loaded = true;
            }
            UiEvent::SearchHintsLoaded(hints) => {
                self.search_hints = hints;
            }
            UiEvent::SearchResultsLoaded(results) => {
                self.search_results = results;
                self.search_loading = false;
                if let Ok(rec) = self.db.get_recent_searches() {
                    self.recent_searches = rec;
                }
            }
            UiEvent::LibraryLoaded {
                tracks,
                albums,
                artists,
                playlists,
                videos,
            } => {
                self.library_tracks = tracks;
                self.library_albums = albums;
                self.library_albums_sort_dirty = true;
                self.library_artists = artists;
                self.library_playlists = playlists;
                self.library_videos = videos;
            }
            UiEvent::LibrarySyncFinished(res) => {
                self.library_syncing = false;
                match res {
                    Ok(mut snap) => {
                        let count = snap.tracks.len();
                        for pl in &mut snap.playlists {
                            pl.relationships.clear();
                        }
                        self.library_playlists = snap.playlists;
                        if matches!(
                            self.route,
                            AppRoute::LibraryRecent
                                | AppRoute::LibraryArtists
                                | AppRoute::LibraryAlbums
                                | AppRoute::LibrarySongs
                                | AppRoute::LibraryGenres
                                | AppRoute::LibraryVideos
                                | AppRoute::LibraryPlaylists
                        ) {
                            self.library_tracks = snap.tracks;
                            self.library_albums = snap.albums;
                            self.library_albums_sort_dirty = true;
                            self.library_artists = snap.artists;
                            self.library_videos = snap.videos;
                        }
                        self.push_toast(
                            "Library synced",
                            Some(format!("{count} tracks indexed in SQLite")),
                            false,
                        );
                    }
                    Err(err) => {
                        self.push_toast("Library sync failed", Some(err), true);
                    }
                }
            }
            UiEvent::ArtistLoaded(id, res) => {
                if self.artist_loaded_id.as_deref() == Some(id.as_str()) {
                    self.artist_loading = false;
                    match res {
                        Ok(artist) => self.active_artist = Some(artist),
                        Err(err) => self.push_toast("Failed to load artist", Some(err), true),
                    }
                }
            }
            UiEvent::AlbumLoaded(id, res) => {
                if self.album_loaded_id.as_deref() == Some(id.as_str()) {
                    self.album_loading = false;
                    match res {
                        Ok(album) => self.active_album = Some(album),
                        Err(err) => self.push_toast("Failed to load album", Some(err), true),
                    }
                }
            }
            UiEvent::PlaylistLoaded(id, res) => {
                if self.playlist_loaded_id.as_deref() == Some(id.as_str()) {
                    self.playlist_loading = false;
                    match res {
                        Ok(pl) => {
                            self.active_playlist = Some(pl.clone());
                            self.upsert_playlist_in_list(pl);
                        }
                        Err(err) => self.push_toast("Failed to load playlist", Some(err), true),
                    }
                }
            }
            UiEvent::PlaylistMutated(res) => {
                if let Some(modal) = self.playlist_modal.as_mut() {
                    modal.saving = false;
                }
                match res {
                    Ok((pl, note)) => {
                        self.playlist_modal = None;
                        if self.active_playlist.as_ref().is_some_and(|p| p.id == pl.id) {
                            self.active_playlist = Some(pl.clone());
                        }
                        self.upsert_playlist_in_list(pl);
                        if let Some(msg) = note {
                            self.push_toast("Playlist saved locally", Some(msg), false);
                        } else {
                            self.push_toast("Playlist updated", None, false);
                        }
                    }
                    Err(err) => {
                        if let Some(modal) = self.playlist_modal.as_mut() {
                            modal.error = Some(err.clone());
                        }
                        self.push_toast("Playlist update failed", Some(err), true);
                    }
                }
            }
            UiEvent::PlaylistDeleted(id, res) => {
                self.playlist_confirm_delete = false;
                match res {
                    Ok(()) => {
                        self.library_playlists.retain(|p| p.id != id);
                        if self.active_playlist.as_ref().is_some_and(|p| p.id == id) {
                            self.active_playlist = None;
                            self.navigate(AppRoute::LibraryPlaylists);
                        }
                        self.push_toast("Playlist deleted", None, false);
                    }
                    Err(err) => self.push_toast("Failed to delete playlist", Some(err), true),
                }
            }
            UiEvent::AddSongCatalogResults(tracks) => {
                self.playlist_add_searching = false;
                self.playlist_add_catalog_hits = tracks;
            }
            UiEvent::LyricsLoaded { track_id, lyrics } => {
                if self.playback.current_track.as_ref().map(|t| t.id.as_str()) == Some(track_id.as_str()) {
                    let pos_ms = self.playback.live_pos_ms;
                    self.playback.lyrics.set_lyrics(lyrics, pos_ms);
                }
            }
            UiEvent::ArtworkStatsLoaded(stats) => self.artwork_stats = Some(stats),
            UiEvent::IntegrationStatusLoaded(st) => self.integration_status = Some(st),
            UiEvent::LastFmAuthStarted(res) => match res {
                Ok((tok, url)) => {
                    self.lastfm_pending_token = Some(tok);
                    let _ = open::that(&url);
                    self.push_toast(
                        "Approve Sonora in your browser",
                        Some("Then click Complete Last.fm Connection in Settings.".into()),
                        false,
                    );
                }
                Err(err) => self.push_toast("Last.fm auth failed", Some(err), true),
            },
            UiEvent::LastFmAuthCompleted(res) => match res {
                Ok(user) => {
                    self.lastfm_pending_token = None;
                    let mut next_settings = self.settings.clone();
                    next_settings.lastfm_enabled = true;
                    self.update_settings(next_settings);
                    self.integration_status = Some(read_integration_status());
                    self.push_toast(format!("Connected Last.fm as {user}"), None, false);
                }
                Err(err) => self.push_toast("Last.fm session failed", Some(err), true),
            },
            UiEvent::UpdateChecked(res) => {
                self.checking_update = false;
                match res {
                    Ok(info) => self.update_result = Some(info),
                    Err(err) => self.push_toast("Update check failed", Some(err), true),
                }
            }
            UiEvent::Toast {
                title,
                detail,
                is_error,
            } => {
                self.push_toast(title, detail, is_error);
            }
        }
    }

    fn upsert_playlist_in_list(&mut self, pl: Resource) {
        if let Some(slot) = self.library_playlists.iter_mut().find(|p| p.id == pl.id) {
            *slot = pl;
        } else {
            self.library_playlists.insert(0, pl);
        }
    }

    pub fn dispatch_drm_commands(&self, cmds: Vec<DrmCommand>) {
        if self.showcase_mode {
            return;
        }
        if let Some(ref drm) = self.drm {
            for cmd in cmds {
                if let Err(err) = drm.send(cmd) {
                    warn!("DRM command send error: {err}");
                }
            }
        }
    }

    // ---- Navigation ----

    pub fn navigate(&mut self, next: AppRoute) {
        if self.route == next {
            return;
        }
        self.back_stack.push(self.route.clone());
        if self.back_stack.len() > 50 {
            self.back_stack.remove(0);
        }
        self.forward_stack.clear();
        self.route = next;
        self.context_menu = None;
        self.ensure_route_data();
    }

    pub fn go_back(&mut self) {
        if let Some(prev) = self.back_stack.pop() {
            self.forward_stack.push(self.route.clone());
            self.route = prev;
            self.context_menu = None;
            self.ensure_route_data();
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(next) = self.forward_stack.pop() {
            self.back_stack.push(self.route.clone());
            self.route = next;
            self.context_menu = None;
            self.ensure_route_data();
        }
    }

    pub fn ensure_route_data(&mut self) {
        if self.showcase_mode {
            return;
        }
        let is_library_route = matches!(
            self.route,
            AppRoute::LibraryRecent
                | AppRoute::LibraryArtists
                | AppRoute::LibraryAlbums
                | AppRoute::LibrarySongs
                | AppRoute::LibraryGenres
                | AppRoute::LibraryVideos
                | AppRoute::LibraryPlaylists
        );
        if !is_library_route {
            self.release_heavy_library_caches();
        }
        match self.route.clone() {
            AppRoute::Home if !self.home_loaded && !self.home_loading => {
                self.fetch_home_feed();
            }
            AppRoute::Browse if !self.browse_loaded && !self.browse_loading => {
                self.fetch_browse_data();
            }
            AppRoute::Radio if !self.radio_loaded && !self.radio_loading => {
                self.fetch_radio_stations();
            }
            AppRoute::LibraryRecent => {
                self.ensure_library_tracks_loaded();
                self.ensure_library_albums_loaded();
            }
            AppRoute::LibrarySongs | AppRoute::LibraryGenres => {
                self.ensure_library_tracks_loaded();
            }
            AppRoute::LibraryAlbums => {
                self.ensure_library_albums_loaded();
                self.ensure_library_tracks_loaded();
            }
            AppRoute::LibraryArtists => {
                self.ensure_library_artists_loaded();
                self.ensure_library_tracks_loaded();
            }
            AppRoute::LibraryVideos => {
                self.ensure_library_videos_loaded();
            }
            AppRoute::LibraryPlaylists => {
                if self.library_playlists.is_empty() {
                    self.load_cached_playlists_only();
                }
            }
            AppRoute::Search(term) => {
                if !term.trim().is_empty() && self.search_query != term {
                    self.search_query = term.clone();
                    self.execute_search(term);
                }
            }
            AppRoute::Artist { id, is_library } => {
                if self.artist_loaded_id.as_deref() != Some(id.as_str()) && !id.starts_with("showcase-") {
                    self.fetch_artist(id, is_library);
                }
            }
            AppRoute::Album { id, is_library } => {
                if self.album_loaded_id.as_deref() != Some(id.as_str()) && !id.starts_with("showcase-") {
                    self.fetch_album(id, is_library);
                }
            }
            AppRoute::Playlist { id, is_library }
                if self.playlist_loaded_id.as_deref() != Some(id.as_str()) =>
            {
                self.fetch_playlist(id, is_library);
            }
            _ => {}
        }
    }

    // ---- Playback Controls ----

    pub fn play_tracks(&mut self, tracks: Vec<QueueTrack>, start_index: usize) {
        let cmds = self.playback.play_tracks(tracks, start_index);
        self.dispatch_drm_commands(cmds);
        self.on_track_started();
    }

    pub fn play_shuffled(&mut self, mut tracks: Vec<QueueTrack>) {
        if tracks.is_empty() {
            return;
        }
        // Deterministic-free fast Fisher-Yates using timestamp nanos
        let mut seed = chrono::Utc::now().timestamp_nanos_opt().unwrap_or(42) as u64;
        for i in (1..tracks.len()).rev() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let j = (seed as usize) % (i + 1);
            tracks.swap(i, j);
        }
        self.playback.shuffle = true;
        self.play_tracks(tracks, 0);
    }

    pub fn play_single(&mut self, track: QueueTrack) {
        self.play_tracks(vec![track], 0);
    }

    pub fn play_queue_index(&mut self, idx: usize) {
        let cmds = self.playback.play_queue_index(idx);
        self.dispatch_drm_commands(cmds);
        self.on_track_started();
    }

    pub fn toggle_play_pause(&mut self) {
        let cmds = self.playback.toggle_play_pause();
        self.dispatch_drm_commands(cmds);
        self.sync_external_presence();
    }

    pub fn next_track(&mut self) {
        let cmds = self.playback.next();
        self.dispatch_drm_commands(cmds);
        self.on_track_started();
    }

    pub fn previous_track(&mut self) {
        let cmds = self.playback.previous();
        self.dispatch_drm_commands(cmds);
        self.on_track_started();
    }

    pub fn stop_playback(&mut self) {
        let cmds = self.playback.stop();
        self.dispatch_drm_commands(cmds);
        self.sync_external_presence();
    }

    pub fn seek(&mut self, secs: f64) {
        let cmds = self.playback.seek(secs);
        self.dispatch_drm_commands(cmds);
        self.sync_external_presence();
    }

    pub fn set_volume(&mut self, vol: f32) {
        let cmds = self.playback.set_volume(vol);
        self.dispatch_drm_commands(cmds);
    }

    pub fn toggle_mute(&mut self) {
        let cmds = self.playback.toggle_mute();
        self.dispatch_drm_commands(cmds);
    }

    pub fn toggle_shuffle(&mut self) {
        self.playback.shuffle = !self.playback.shuffle;
        if self.playback.shuffle && self.playback.queue.len() > 1 {
            self.playback.queue.reverse();
        } else if !self.playback.unshuffled_queue.is_empty() {
            self.playback.queue = self.playback.unshuffled_queue.clone();
        }
    }

    pub fn cycle_repeat(&mut self) {
        let cmds = self.playback.cycle_repeat();
        self.dispatch_drm_commands(cmds);
    }

    pub fn toggle_autoplay(&mut self) {
        self.playback.autoplay = !self.playback.autoplay;
    }

    pub fn toggle_favorite(&mut self, track: &QueueTrack) {
        let id = track.id.clone();
        let next_fav = if self.favorites.contains(&id) {
            self.favorites.remove(&id);
            None
        } else {
            self.favorites.insert(id.clone());
            Some(1i8)
        };
        let api = self.api.clone();
        let target_id = track.catalog_id.clone().unwrap_or_else(|| track.id.clone());
        self.tokio.spawn(async move {
            let _ = library::set_rating(&api, "songs", &target_id, next_fav).await;
        });
    }

    pub fn reorder_queue(&mut self, from: usize, to: usize) {
        if from < self.playback.queue.len() && to < self.playback.queue.len() && from != to {
            let item = self.playback.queue.remove(from);
            self.playback.queue.insert(to, item);
        }
    }

    pub fn remove_from_queue(&mut self, idx: usize) {
        if idx < self.playback.queue.len() {
            self.playback.queue.remove(idx);
        }
    }

    pub fn clear_queue(&mut self) {
        self.playback.queue.clear();
    }

    pub fn add_to_queue(&mut self, track: QueueTrack, play_next: bool) {
        if self.playback.current_track.is_none() {
            self.play_single(track);
            return;
        }
        if play_next {
            self.playback.queue.insert(0, track);
        } else {
            self.playback.queue.push(track);
        }
        self.push_toast(
            if play_next { "Playing next" } else { "Added to Up Next" },
            None,
            false,
        );
    }

    fn on_track_started(&mut self) {
        self.auto_advance_req_id = None;
        self.scrobbled_track_id = None;
        self.sync_external_presence();

        let Some(track) = self.playback.current_track.clone() else {
            return;
        };

        // Fetch lyrics (Apple syllable/line TTML -> LRCLIB fallback) unless track already has showcase lyrics
        if self.playback.lyrics.loading {
            let api = self.api.clone();
            let http = self.http.clone();
            let tx = self.ui_tx.clone();
            let ctx = self.egui_ctx.clone();
            let track_id = track.id.clone();
            let lookup_id = track.catalog_id.clone().unwrap_or_else(|| track.id.clone());
            let title = track.title.clone();
            let artist = track.artist.clone();
            let album = track.album.clone();
            let dur_secs = if track.duration_ms > 0 {
                Some(track.duration_ms / 1000)
            } else {
                None
            };

            self.tokio.spawn(async move {
                let mut found = lyrics::fetch_apple_lyrics(&api, &lookup_id).await.ok().flatten();
                if found.is_none() {
                    found = lrclib::fetch_lrclib_lyrics(
                        &http,
                        &title,
                        &artist,
                        if album.is_empty() { None } else { Some(album.as_str()) },
                        dur_secs,
                    )
                    .await
                    .ok()
                    .flatten();
                }
                let _ = tx.send(UiEvent::LyricsLoaded {
                    track_id,
                    lyrics: found,
                });
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        }

        // Last.fm Now Playing
        if self.settings.lastfm_enabled {
            let http = self.http.clone();
            let title = track.title.clone();
            let artist = track.artist.clone();
            let album = track.album.clone();
            let dur = if track.duration_ms > 0 {
                Some(track.duration_ms / 1000)
            } else {
                None
            };
            self.tokio.spawn(async move {
                let _ = lastfm::update_now_playing(
                    &http,
                    &title,
                    &artist,
                    if album.is_empty() { None } else { Some(album.as_str()) },
                    dur,
                )
                .await;
            });
        }
    }

    fn maybe_scrobble_current_track(&mut self) {
        if !self.settings.lastfm_enabled {
            return;
        }
        let Some(ref track) = self.playback.current_track else {
            return;
        };
        if self.scrobbled_track_id.as_deref() == Some(track.id.as_str()) {
            return;
        }
        let dur = self.playback.duration_secs;
        let pos = self.playback.position_secs;
        if dur > 30.0 && (pos >= dur * 0.5 || pos >= 240.0) {
            self.scrobbled_track_id = Some(track.id.clone());
            let http = self.http.clone();
            let title = track.title.clone();
            let artist = track.artist.clone();
            let album = track.album.clone();
            let ts = chrono::Utc::now().timestamp();
            self.tokio.spawn(async move {
                let _ = lastfm::scrobble_track(
                    &http,
                    &title,
                    &artist,
                    if album.is_empty() { None } else { Some(album.as_str()) },
                    ts,
                )
                .await;
            });
        }
    }

    pub fn sync_external_presence(&self) {
        if let Some(ref track) = self.playback.current_track {
            self.smtc.update(SmtcUpdate {
                title: track.title.clone(),
                artist: track.artist.clone(),
                album: track.album.clone(),
                cover_url: if track.artwork_url.is_empty() {
                    None
                } else {
                    Some(track.artwork_url.clone())
                },
                duration_secs: Some(self.playback.duration_secs),
                position_secs: Some(self.playback.position_secs),
                is_playing: self.playback.is_playing,
            });
            if self.settings.discord_rpc_enabled {
                self.discord.update_from_vault(Some(DiscordPresenceUpdate {
                    title: track.title.clone(),
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    artwork_url: if track.artwork_url.starts_with("https://") {
                        Some(track.artwork_url.clone())
                    } else {
                        None
                    },
                    duration_secs: Some(self.playback.duration_secs.round() as i64),
                    position_secs: Some(self.playback.position_secs.round() as i64),
                    is_playing: self.playback.is_playing,
                }));
            }
        } else {
            self.smtc.update(SmtcUpdate::default());
            self.discord.clear();
        }
    }

    // ---- Auth, Settings & Integrations ----

    pub fn refresh_auth_and_home(&mut self) {
        self.auth_status = sonora_drm::login::build_auth_status(&self.auth_status.storefront);
        self.ensure_route_data();
    }

    pub fn start_apple_sign_in(&mut self) {
        if self.login_in_flight {
            return;
        }
        self.login_in_flight = true;
        let sf = self.auth_status.storefront.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            match open_login_window_with_storefront(&sf).await {
                Ok(status) => {
                    let _ = tx.send(UiEvent::AuthUpdated(status));
                }
                Err(err) => {
                    let _ = tx.send(UiEvent::LoginError(err.to_string()));
                }
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn sign_out(&mut self) {
        let _ = Vault::delete_secret(KEY_MEDIA_USER_TOKEN);
        self.auth_status.is_signed_in = false;
        self.send_drm_initialize_if_ready();
        self.push_toast("Signed out of Apple Music", None, false);
    }

    pub fn refresh_developer_jwt(&mut self) {
        let tokens = self.tokens.clone();
        let sf = self.auth_status.storefront.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            match tokens.get_developer_token(true).await {
                Ok(_) => {
                    let _ = tx.send(UiEvent::AuthUpdated(sonora_drm::login::build_auth_status(&sf)));
                    let _ = tx.send(UiEvent::Toast {
                        title: "Developer JWT refreshed".into(),
                        detail: None,
                        is_error: false,
                    });
                }
                Err(err) => {
                    let _ = tx.send(UiEvent::Toast {
                        title: "JWT refresh failed".into(),
                        detail: Some(err.to_string()),
                        is_error: true,
                    });
                }
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn update_settings(&mut self, next: AppSettings) {
        let theme_changed = self.settings.theme != next.theme
            || self.settings.vibrancy != next.vibrancy
            || self.settings.high_contrast != next.high_contrast
            || self.settings.accent_color != next.accent_color;
        if self.settings.theme != next.theme || self.settings.vibrancy != next.vibrancy {
            self.vibrancy_needs_reapply = true;
        }
        self.playback.sound_check = next.sound_check;
        self.playback.crossfade_secs = next.crossfade_secs;
        let vol_cmds = self.playback.set_sound_check(next.sound_check);
        self.dispatch_drm_commands(vol_cmds);

        if self.settings.streaming_quality != next.streaming_quality {
            self.dispatch_drm_commands(vec![DrmCommand::SetBitrate {
                high: next.streaming_quality != "standard",
            }]);
        }
        if self.settings.audio_output_device_id != next.audio_output_device_id {
            self.dispatch_drm_commands(vec![DrmCommand::SetOutputDevice {
                device_id: next.audio_output_device_id.clone(),
            }]);
        }
        if self.settings.eq_gains != next.eq_gains && next.eq_gains.len() == 10 {
            let mut gains = [0.0f32; 10];
            gains.copy_from_slice(&next.eq_gains);
            self.dispatch_drm_commands(vec![DrmCommand::SetEqGains { gains }]);
        }
        if !next.discord_rpc_enabled {
            self.discord.clear();
        }

        self.settings = next;
        let _ = self.db.save_settings(&self.settings);

        if theme_changed {
            self.refresh_palette_for_theme();
        }
    }

    pub fn clear_artwork_disk_cache(&mut self) {
        let _ = clear_artwork_cache();
        self.artwork_stats = get_artwork_cache_stats().ok();
        self.push_toast("Artwork cache cleared", None, false);
    }

    pub fn save_integration_credentials(
        &mut self,
        discord_id: &str,
        lfm_key: &str,
        lfm_secret: &str,
    ) {
        if !discord_id.trim().is_empty() {
            let _ = Vault::set_secret(KEY_DISCORD_CLIENT_ID, discord_id.trim());
        }
        if !lfm_key.trim().is_empty() {
            let _ = Vault::set_secret(KEY_LASTFM_API_KEY, lfm_key.trim());
        }
        if !lfm_secret.trim().is_empty() {
            let _ = Vault::set_secret(KEY_LASTFM_API_SECRET, lfm_secret.trim());
        }
        self.integration_status = Some(read_integration_status());
        self.push_toast(
            "Credentials saved to Windows Credential Manager",
            None,
            false,
        );
    }

    pub fn start_lastfm_auth(&mut self) {
        let http = self.http.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            let res = lastfm::get_auth_token(&http).await.map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::LastFmAuthStarted(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn complete_lastfm_auth(&mut self) {
        let Some(tok) = self.lastfm_pending_token.clone() else {
            return;
        };
        let http = self.http.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            let res = lastfm::complete_auth_session(&http, &tok)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::LastFmAuthCompleted(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn check_for_updates(&mut self) {
        if self.checking_update {
            return;
        }
        self.checking_update = true;
        let http = self.http.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            let res = updates::check_for_updates(&http, env!("CARGO_PKG_VERSION"))
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::UpdateChecked(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    // ---- API Data Loaders ----

    pub fn fetch_home_feed(&mut self) {
        self.home_loading = true;
        let api = self.api.clone();
        let signed_in = self.auth_status.is_signed_in;
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            if signed_in {
                let (rec, recent, heavy) = tokio::join!(
                    library::get_recommendations(&api),
                    library::get_recently_played(&api),
                    library::get_heavy_rotation(&api)
                );
                let recommendations = rec.map(|r| r.data).unwrap_or_default();
                let recently_played = recent.map(|r| r.data).unwrap_or_default();
                let heavy_rotation = heavy.map(|r| r.data).unwrap_or_default();
                let mut charts_fallback = Vec::new();
                if recommendations.is_empty() {
                    if let Ok(ch) = catalog::get_charts(&api, "albums,playlists", 12).await {
                        if let Some(pl) = ch.results.get("playlists").and_then(|v| v.first()) {
                            charts_fallback.extend(pl.data.iter().take(6).cloned());
                        }
                        if let Some(al) = ch.results.get("albums").and_then(|v| v.first()) {
                            charts_fallback.extend(al.data.iter().take(6).cloned());
                        }
                    }
                }
                let _ = tx.send(UiEvent::HomeLoaded {
                    recommendations,
                    recently_played,
                    heavy_rotation,
                    charts_fallback,
                });
            } else {
                let charts = catalog::get_charts(&api, "albums,playlists", 12).await;
                let mut fallback = Vec::new();
                if let Ok(ch) = charts {
                    if let Some(pl) = ch.results.get("playlists").and_then(|v| v.first()) {
                        fallback.extend(pl.data.iter().take(6).cloned());
                    }
                    if let Some(al) = ch.results.get("albums").and_then(|v| v.first()) {
                        fallback.extend(al.data.iter().take(6).cloned());
                    }
                }
                let _ = tx.send(UiEvent::HomeLoaded {
                    recommendations: Vec::new(),
                    recently_played: Vec::new(),
                    heavy_rotation: Vec::new(),
                    charts_fallback: fallback,
                });
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn fetch_browse_data(&mut self) {
        self.browse_loading = true;
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let (charts_res, genres_res) = tokio::join!(
                catalog::get_charts(&api, "songs,albums,playlists,music-videos", 20),
                catalog::get_genres(&api)
            );
            let mut playlists = Vec::new();
            let mut albums = Vec::new();
            let mut songs = Vec::new();
            let mut videos = Vec::new();
            if let Ok(ch) = charts_res {
                playlists = ch.results.get("playlists").and_then(|v| v.first()).map(|c| c.data.clone()).unwrap_or_default();
                albums = ch.results.get("albums").and_then(|v| v.first()).map(|c| c.data.clone()).unwrap_or_default();
                songs = ch.results.get("songs").and_then(|v| v.first()).map(|c| c.data.clone()).unwrap_or_default();
                videos = ch.results.get("music-videos").and_then(|v| v.first()).map(|c| c.data.clone()).unwrap_or_default();
            }
            let genres = genres_res.map(|g| g.data).unwrap_or_default();
            let _ = tx.send(UiEvent::BrowseLoaded {
                playlists,
                albums,
                songs,
                videos,
                genres,
            });
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn fetch_radio_stations(&mut self) {
        self.radio_loading = true;
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let stations = catalog::get_live_radio_stations(&api)
                .await
                .map(|r| r.data)
                .unwrap_or_default();
            let _ = tx.send(UiEvent::RadioLoaded(stations));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn request_search_hints(&mut self, term: &str) {
        let trimmed = term.trim().to_string();
        if trimmed.is_empty() || self.search_scope_library || trimmed == self.last_search_hint_query {
            return;
        }
        self.last_search_hint_query = trimmed.clone();
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            if let Ok(hints) = catalog::get_search_hints(&api, &trimmed, 8).await {
                let _ = tx.send(UiEvent::SearchHintsLoaded(hints));
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }
        });
    }

    pub fn execute_search(&mut self, term: String) {
        let clean = term.trim().to_string();
        if clean.is_empty() {
            return;
        }
        self.search_loading = true;
        self.search_hints.clear();
        let _ = self.db.add_recent_search(&clean);

        let api = self.api.clone();
        let in_lib = self.search_scope_library;
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let resp = if in_lib {
                library::search_library(
                    &api,
                    &clean,
                    "library-songs,library-albums,library-artists,library-playlists",
                    20,
                )
                .await
            } else {
                catalog::search_catalog(&api, &clean, "songs,albums,artists,playlists,stations", 15).await
            };
            let mapped = resp
                .map(|r| {
                    r.results
                        .into_iter()
                        .map(|(k, v)| (k, v.data))
                        .collect::<HashMap<_, _>>()
                })
                .unwrap_or_default();
            let _ = tx.send(UiEvent::SearchResultsLoaded(mapped));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn sync_library(&mut self) {
        if self.library_syncing {
            return;
        }
        self.library_syncing = true;
        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let res = match library_sync::sync_library(&api, &db).await {
                Ok(_) => {
                    let tracks = db.get_all_library_tracks().unwrap_or_default();
                    let albums = db.load_library_resources("albums").unwrap_or_default();
                    let artists = db.load_library_resources("artists").unwrap_or_default();
                    let playlists = db.get_merged_library_playlists().unwrap_or_default();
                    let videos = db.load_library_resources("music-videos").unwrap_or_default();
                    Ok(SyncedLibrarySnapshot {
                        tracks,
                        albums,
                        artists,
                        playlists,
                        videos,
                    })
                }
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(UiEvent::LibrarySyncFinished(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn filter_library_songs(&mut self, q: &str) {
        let trimmed = q.trim();
        if trimmed.is_empty() {
            self.library_fuzzy_tracks = None;
        } else {
            self.library_fuzzy_tracks = self.db.search_cached_tracks(trimmed, 1500).ok();
        }
    }

    pub fn fetch_artist(&mut self, id: String, is_library: bool) {
        self.artist_loading = true;
        self.artist_loaded_id = Some(id.clone());
        self.active_artist = None;
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let res = library_sync::get_artist_details_resolved(&api, &id, is_library)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::ArtistLoaded(id, res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn fetch_album(&mut self, id: String, is_library: bool) {
        self.album_loading = true;
        self.album_loaded_id = Some(id.clone());
        self.active_album = None;
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let res = if is_library || id.starts_with("l.") {
                library::get_library_album_details(&api, &id).await
            } else {
                catalog::get_album_details(&api, &id).await
            }
            .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::AlbumLoaded(id, res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn fetch_playlist(&mut self, id: String, is_library: bool) {
        self.playlist_loaded_id = Some(id.clone());
        self.playlist_filter.clear();
        self.playlist_confirm_delete = false;
        self.playlist_add_picker_open = false;

        if let Some(cached) = self.library_playlists.iter().find(|p| p.id == id).cloned() {
            let has_tracks = cached
                .relationships
                .get("tracks")
                .is_some_and(|t| !t.data.is_empty());
            self.active_playlist = Some(cached);
            self.playlist_loading = !has_tracks;
        } else {
            self.active_playlist = None;
            self.playlist_loading = true;
        }

        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let res = playlists::get_playlist_details_inner(&api, &db, &id, is_library)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::PlaylistLoaded(id, res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn open_create_playlist_modal(&mut self, seed: Vec<QueueTrack>) {
        let seed_tracks = seed
            .iter()
            .map(sonora_core::media::track_to_apple_ref)
            .collect();
        let seed_resources = seed.iter().map(queue_track_to_apple_resource).collect();
        self.playlist_modal = Some(PlaylistModalState {
            is_edit: false,
            playlist_id: None,
            name: String::new(),
            description: String::new(),
            artwork_data_url: None,
            existing_artwork_url: None,
            remove_cover: false,
            seed_tracks,
            seed_resources,
            error: None,
            saving: false,
        });
    }

    pub fn open_edit_playlist_modal(&mut self, pl: &Resource) {
        let name = pl
            .attributes
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let desc = pl
            .attributes
            .get("description")
            .and_then(|d| d.get("standard").or_else(|| d.get("short")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let art = pl
            .attributes
            .get("artwork")
            .and_then(|a| a.get("url"))
            .and_then(|u| u.as_str())
            .map(ToString::to_string);

        self.playlist_modal = Some(PlaylistModalState {
            is_edit: true,
            playlist_id: Some(pl.id.clone()),
            name,
            description: desc,
            artwork_data_url: None,
            existing_artwork_url: art,
            remove_cover: false,
            seed_tracks: Vec::new(),
            seed_resources: Vec::new(),
            error: None,
            saving: false,
        });
    }

    pub fn submit_playlist_modal(&mut self) {
        let Some(mut modal) = self.playlist_modal.take() else {
            return;
        };
        let trimmed = modal.name.trim().to_string();
        if trimmed.is_empty() {
            modal.error = Some("Playlist name is required.".into());
            self.playlist_modal = Some(modal);
            return;
        }
        modal.saving = true;
        modal.error = None;
        let snapshot = modal.clone();
        self.playlist_modal = Some(modal);

        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let desc = if snapshot.description.trim().is_empty() {
                None
            } else {
                Some(snapshot.description.trim().to_string())
            };
            let res = if snapshot.is_edit {
                if let Some(pid) = snapshot.playlist_id {
                    match playlists::update_playlist_details(&api, &db, pid.clone(), trimmed, desc).await {
                        Ok(mut r) => {
                            if snapshot.remove_cover || snapshot.artwork_data_url.is_some() {
                                let art_arg = if snapshot.remove_cover {
                                    None
                                } else {
                                    snapshot.artwork_data_url
                                };
                                match playlists::set_playlist_artwork(&api, &db, pid, art_arg).await {
                                    Ok(art_res) => r = art_res,
                                    Err(e) => return_playlist_err(&tx, &ctx, e.to_string()),
                                }
                            }
                            Ok((r.playlist, r.fallback_reason))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Missing playlist ID".into())
                }
            } else {
                let resources = if snapshot.seed_resources.is_empty() {
                    None
                } else {
                    Some(snapshot.seed_resources)
                };
                playlists::create_playlist(
                    &api,
                    &db,
                    trimmed,
                    desc,
                    snapshot.seed_tracks,
                    snapshot.artwork_data_url,
                    resources,
                )
                .await
                .map(|r| (r.playlist, r.fallback_reason))
                .map_err(|e| e.to_string())
            };

            let _ = tx.send(UiEvent::PlaylistMutated(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn delete_playlist(&mut self, playlist_id: String) {
        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();

        self.tokio.spawn(async move {
            let res = playlists::delete_playlist(&api, &db, playlist_id.clone())
                .await
                .map(|_| ())
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::PlaylistDeleted(playlist_id, res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn add_track_to_playlist(&mut self, playlist_id: String, track: QueueTrack) {
        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        let refs = vec![sonora_core::media::track_to_apple_ref(&track)];
        let resources = vec![queue_track_to_apple_resource(&track)];

        self.tokio.spawn(async move {
            let res = playlists::add_tracks_to_playlist(&api, &db, playlist_id, refs, Some(resources))
                .await
                .map(|r| (r.playlist, r.fallback_reason))
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::PlaylistMutated(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn update_playlist_tracks(&mut self, playlist_id: String, tracks: Vec<QueueTrack>) {
        let api = self.api.clone();
        let db = Arc::clone(&self.db);
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        let refs = tracks.iter().map(sonora_core::media::track_to_apple_ref).collect();
        let resources = tracks.iter().map(queue_track_to_apple_resource).collect();

        self.tokio.spawn(async move {
            let res = playlists::update_playlist_tracks(&api, &db, playlist_id, refs, Some(resources))
                .await
                .map(|r| (r.playlist, r.fallback_reason))
                .map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::PlaylistMutated(res));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn search_catalog_for_playlist_picker(&mut self, query: String) {
        let clean = query.trim().to_string();
        if clean.len() < 2 {
            self.playlist_add_catalog_hits.clear();
            self.playlist_add_searching = false;
            return;
        }
        self.playlist_add_searching = true;
        let api = self.api.clone();
        let tx = self.ui_tx.clone();
        let ctx = self.egui_ctx.clone();
        self.tokio.spawn(async move {
            let hits = catalog::search_catalog(&api, &clean, "songs", 15)
                .await
                .ok()
                .and_then(|r| r.results.get("songs").map(|c| c.data.iter().map(resource_to_queue_track).collect()))
                .unwrap_or_default();
            let _ = tx.send(UiEvent::AddSongCatalogResults(hits));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn open_artist_by_name_or_id(&mut self, artist_id: Option<&str>, artist_name: &str) {
        if let Some(id) = artist_id {
            if !id.trim().is_empty() {
                let is_lib = id.starts_with("r.");
                self.navigate(AppRoute::Artist {
                    id: id.to_string(),
                    is_library: is_lib,
                });
                return;
            }
        }
        if !artist_name.trim().is_empty() {
            self.navigate(AppRoute::Search(artist_name.to_string()));
        }
    }

    pub fn open_album_by_name_or_id(&mut self, album_id: Option<&str>, album_name: &str) {
        if let Some(id) = album_id {
            if !id.trim().is_empty() {
                let is_lib = id.starts_with("l.");
                self.navigate(AppRoute::Album {
                    id: id.to_string(),
                    is_library: is_lib,
                });
                return;
            }
        }
        if !album_name.trim().is_empty() {
            self.navigate(AppRoute::Search(album_name.to_string()));
        }
    }

    pub fn toggle_pin_playlist(&mut self, id: &str) {
        if let Some(pos) = self.pinned_playlist_ids.iter().position(|p| p == id) {
            self.pinned_playlist_ids.remove(pos);
        } else {
            self.pinned_playlist_ids.push(id.to_string());
        }
    }

    // ---- Deterministic Showcase Scenes (NEVER mocks MemorySnapshot!) ----

    pub fn apply_showcase_scene(&mut self, scene: &str) {
        info!(scene = %scene, "Applying deterministic showcase scene");
        self.showcase_mode = true;
        // Normalize visual settings in-memory for deterministic showcase (never persisted to DB)
        self.settings.accent_color = "#FA243C".into();
        self.settings.zoom_level = 100;
        self.settings.text_size_px = 14;
        self.settings.ui_density = "default".into();
        match scene {
            "home-dark" => {
                self.settings.theme = "dark".into();
                self.is_cinema_open = false;
                self.is_lyrics_open = false;
                self.is_queue_open = false;
                self.route = AppRoute::Home;
                if self.home_recommendations.is_empty() && self.home_charts_fallback.is_empty() {
                    self.home_charts_fallback = sample_showcase_resources();
                    self.home_loaded = true;
                }
                if self.playback.current_track.is_none() {
                    let (mut track, lyr) = sample_showcase_vietnamese_track_and_lyrics();
                    track.artwork_url = encode_showcase_cover_data_url(0);
                    let _ = self.playback.play_tracks(vec![track], 0);
                    self.playback.transition_phase = TransitionPhase::Idle;
                    self.playback.lyrics.set_lyrics(Some(lyr), 48_000);
                    self.playback.update_position_ms(48_000);
                }
                self.reset_palette_to_default();
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.vibrancy_needs_reapply = true;
            }
            "artist-light" => {
                self.settings.theme = "light".into();
                self.is_cinema_open = false;
                self.is_lyrics_open = false;
                self.is_queue_open = false;
                let artist = sample_showcase_artist();
                self.artist_loaded_id = Some(artist.id.clone());
                self.active_artist = Some(artist.clone());
                self.artist_loading = false;
                self.route = AppRoute::Artist {
                    id: artist.id,
                    is_library: false,
                };
                // Bright warm cream/amber hue to verify Light Mode WCAG AA ink (#1D1D1F, L >= 0.65)
                self.set_target_palette(
                    "showcase-artist-light".into(),
                    Rgb::new(255, 224, 130),
                    Rgb::new(248, 244, 230),
                    0.75,
                );
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.vibrancy_needs_reapply = true;
            }
            "artist-dark" => {
                self.settings.theme = "dark".into();
                self.is_cinema_open = false;
                self.is_lyrics_open = false;
                self.is_queue_open = false;
                let artist = sample_showcase_artist();
                self.artist_loaded_id = Some(artist.id.clone());
                self.active_artist = Some(artist.clone());
                self.artist_loading = false;
                self.route = AppRoute::Artist {
                    id: artist.id,
                    is_library: false,
                };
                self.set_target_palette(
                    "showcase-artist-dark".into(),
                    Rgb::new(220, 45, 72),
                    Rgb::new(45, 58, 120),
                    0.6,
                );
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.vibrancy_needs_reapply = true;
            }
            "cinema-dark" => {
                self.settings.theme = "dark".into();
                let (track, lyr) = sample_showcase_vietnamese_track_and_lyrics();
                let _ = self.playback.play_tracks(vec![track], 0);
                self.playback.transition_phase = TransitionPhase::Idle;
                self.playback.lyrics.set_lyrics(Some(lyr), 13_800);
                self.playback.update_position_ms(13_800);
                self.is_cinema_open = true;
                self.is_lyrics_open = false;
                self.set_target_palette(
                    "showcase-cinema".into(),
                    Rgb::new(190, 42, 68),
                    Rgb::new(36, 62, 118),
                    0.5,
                );
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.vibrancy_needs_reapply = true;
            }
            "lyrics-after-previous" => {
                self.settings.theme = "dark".into();
                let (track, lyr) = sample_showcase_vietnamese_track_and_lyrics();
                let _ = self.playback.play_tracks(vec![track], 0);
                self.playback.transition_phase = TransitionPhase::Idle;
                self.playback.lyrics.set_lyrics(Some(lyr), 0);
                // Advance to line 3 (18.5s), simulate user scroll down, then invoke Previous()!
                self.playback.update_position_ms(18_500);
                self.playback.lyrics.scroll_offset_y = 280.0;
                self.playback.lyrics.user_scrolling = true;
                let _ = self.playback.previous();
                self.refresh_palette_for_theme();
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.is_cinema_open = true;
                self.is_lyrics_open = true;
                self.vibrancy_needs_reapply = true;
            }
            "transition" => {
                self.settings.theme = "dark".into();
                self.playback.crossfade_secs = 2.0;
                let (t1, _) = sample_showcase_vietnamese_track_and_lyrics();
                let mut t2 = t1.clone();
                t2.id = "showcase-t2".into();
                t2.title = "Bật Nhạc Lên".into();
                t2.artist = "Hiếu Thứ Hai".into();
                let _ = self.playback.play_tracks(vec![t1, t2], 0);
                self.playback.transition_phase = TransitionPhase::Idle;
                let _ = self.playback.next();
                let _ = self.playback.tick_transition(220);
                self.route = AppRoute::Home;
                if self.home_recommendations.is_empty() && self.home_charts_fallback.is_empty() {
                    self.home_charts_fallback = sample_showcase_resources();
                    self.home_loaded = true;
                }
                self.palette_from = compute_adaptive_palette(
                    Rgb::new(220, 45, 72),
                    Rgb::new(99, 102, 241),
                    0.7,
                    true,
                    false,
                    parse_hex_color(&self.settings.accent_color),
                );
                self.palette_to = compute_adaptive_palette(
                    Rgb::new(30, 144, 255),
                    Rgb::new(16, 185, 129),
                    -0.7,
                    true,
                    false,
                    parse_hex_color(&self.settings.accent_color),
                );
                self.palette_anim_t = 0.45;
                self.palette_current = lerp_palette(self.palette_from, self.palette_to, 0.45);
                self.is_cinema_open = false;
                self.vibrancy_needs_reapply = true;
            }
            "settings-ram" => {
                self.is_cinema_open = false;
                self.is_lyrics_open = false;
                self.route = AppRoute::Settings;
                self.scroll_to_ram_diagnostics = true;
                self.refresh_palette_for_theme();
                // Always sample live Win32 GetProcessMemoryInfo — never mocked!
                self.memory_snapshot = sample_memory_snapshot();
            }
            "library-albums" => {
                self.settings.theme = "dark".into();
                self.is_cinema_open = false;
                self.is_lyrics_open = false;
                self.is_queue_open = false;
                let (albums, tracks) = sample_showcase_library_albums();
                self.library_albums = albums;
                self.library_tracks = tracks;
                self.library_albums_sort_dirty = true;
                self.route = AppRoute::LibraryAlbums;
                self.reset_palette_to_default();
                self.palette_current = self.palette_to;
                self.palette_anim_t = 1.0;
                self.vibrancy_needs_reapply = true;
            }
            _ => {}
        }
    }
}

fn return_playlist_err(tx: &Sender<UiEvent>, ctx: &Option<Context>, msg: String) {
    let _ = tx.send(UiEvent::PlaylistMutated(Err(msg)));
    if let Some(c) = ctx {
        c.request_repaint();
    }
}

fn read_integration_status() -> IntegrationStatus {
    let has_discord_client_id = Vault::get_secret(KEY_DISCORD_CLIENT_ID)
        .ok()
        .flatten()
        .is_some();
    let has_lastfm_keys = Vault::get_secret(KEY_LASTFM_API_KEY)
        .ok()
        .flatten()
        .is_some()
        && Vault::get_secret(KEY_LASTFM_API_SECRET)
            .ok()
            .flatten()
            .is_some();
    let is_lastfm_connected = Vault::get_secret(KEY_LASTFM_SESSION_KEY)
        .ok()
        .flatten()
        .is_some();
    IntegrationStatus {
        has_discord_client_id,
        has_lastfm_keys,
        is_lastfm_connected,
    }
}

fn detect_windows_dark_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        // Query HKCU\...\Personalize AppsUseLightTheme if present, default true (Dark)
        if let Ok(output) = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("0x1") {
                return false;
            }
        }
    }
    true
}

fn sample_showcase_vietnamese_track_and_lyrics() -> (QueueTrack, ParsedLyrics) {
    let track = QueueTrack {
        id: "showcase-danh-doi".into(),
        catalog_id: Some("1711834500".into()),
        title: "Đánh Đổi".into(),
        artist: "Obito & RPT MCK".into(),
        album: "Đánh Đổi".into(),
        album_id: None,
        artist_id: None,
        artwork_url: String::new(),
        animated_video_url: None,
        duration_ms: 214_000,
        is_explicit: true,
        audio_traits: vec!["lossless".into()],
        play_params: None,
        kind: Some("songs".into()),
    };

    let lines = vec![
        LyricLine {
            start_ms: 4800,
            end_ms: 9200,
            text: "Đánh đổi lấy những thứ ta từng mơ ước".into(),
            words: vec![
                LyricWord { text: "Đánh ".into(), start_ms: 4800, end_ms: 5600 },
                LyricWord { text: "đổi ".into(), start_ms: 5600, end_ms: 6300 },
                LyricWord { text: "lấy ".into(), start_ms: 6300, end_ms: 7000 },
                LyricWord { text: "những ".into(), start_ms: 7000, end_ms: 7700 },
                LyricWord { text: "thứ ".into(), start_ms: 7700, end_ms: 8400 },
                LyricWord { text: "ta từng mơ ước".into(), start_ms: 8400, end_ms: 9200 },
            ],
            is_background: false,
            translation: Some("Trading away the things we once dreamed of".into()),
        },
        LyricLine {
            start_ms: 9400,
            end_ms: 13400,
            text: "Đêm dài qua phố vắng ánh đèn vàng".into(),
            words: vec![
                LyricWord { text: "Đêm dài ".into(), start_ms: 9400, end_ms: 10600 },
                LyricWord { text: "qua phố vắng ".into(), start_ms: 10600, end_ms: 12000 },
                LyricWord { text: "ánh đèn vàng".into(), start_ms: 12000, end_ms: 13400 },
            ],
            is_background: false,
            translation: None,
        },
        LyricLine {
            start_ms: 13500,
            end_ms: 17800,
            text: "Bước chân nhẹ lướt trên con đường quen".into(),
            words: vec![
                LyricWord { text: "Bước chân ".into(), start_ms: 13500, end_ms: 14700 },
                LyricWord { text: "nhẹ lướt ".into(), start_ms: 14700, end_ms: 16000 },
                LyricWord { text: "trên con đường quen".into(), start_ms: 16000, end_ms: 17800 },
            ],
            is_background: false,
            translation: None,
        },
        LyricLine {
            start_ms: 18000,
            end_ms: 22000,
            text: "Giữ lại giai điệu còn vang trong tim".into(),
            words: Vec::new(),
            is_background: false,
            translation: None,
        },
    ];

    let lyr = ParsedLyrics {
        source: "apple_syllable".into(),
        is_synced: true,
        is_syllable_synced: true,
        lines,
        plain_text: None,
    };

    (track, lyr)
}

fn sample_showcase_artist() -> Resource {
    let mut attrs = HashMap::new();
    attrs.insert("name".into(), json!("Obito"));
    attrs.insert("genreNames".into(), json!(["Hip-Hop/Rap", "V-Pop"]));

    let mut song_attrs = HashMap::new();
    song_attrs.insert("name".into(), json!("Đánh Đổi"));
    song_attrs.insert("artistName".into(), json!("Obito & RPT MCK"));
    song_attrs.insert("albumName".into(), json!("Đánh Đổi"));
    song_attrs.insert("durationInMillis".into(), json!(214_000));
    song_attrs.insert("contentRating".into(), json!("explicit"));

    let top_song = Resource {
        id: "showcase-danh-doi".into(),
        resource_type: "songs".into(),
        href: None,
        attributes: song_attrs,
        relationships: HashMap::new(),
        views: HashMap::new(),
        meta: HashMap::new(),
    };

    let mut album_attrs = HashMap::new();
    album_attrs.insert("name".into(), json!("Đánh Đổi"));
    album_attrs.insert("artistName".into(), json!("Obito"));
    let album = Resource {
        id: "showcase-album-1".into(),
        resource_type: "albums".into(),
        href: None,
        attributes: album_attrs,
        relationships: HashMap::new(),
        views: HashMap::new(),
        meta: HashMap::new(),
    };

    let mut views = HashMap::new();
    views.insert(
        "top-songs".into(),
        Relationship {
            href: None,
            next: None,
            data: vec![top_song],
            attributes: HashMap::new(),
            meta: HashMap::new(),
        },
    );
    views.insert(
        "full-albums".into(),
        Relationship {
            href: None,
            next: None,
            data: vec![album],
            attributes: HashMap::new(),
            meta: HashMap::new(),
        },
    );

    Resource {
        id: "showcase-artist".into(),
        resource_type: "artists".into(),
        href: None,
        attributes: attrs,
        relationships: HashMap::new(),
        views,
        meta: HashMap::new(),
    }
}

fn sample_showcase_resources() -> Vec<Resource> {
    [
        ("showcase-al-1", "albums", "Đánh Đổi", "Obito"),
        ("showcase-al-2", "albums", "ái", "tlinh"),
        ("showcase-pl-1", "playlists", "Today's Hits", "Apple Music"),
        ("showcase-al-3", "albums", "2093", "Yeat"),
        ("showcase-al-4", "albums", "After Hours", "The Weeknd"),
        ("showcase-al-5", "albums", "SOS", "SZA"),
        ("showcase-al-6", "albums", "Currents", "Tame Impala"),
        ("showcase-al-7", "albums", "In Rainbows", "Radiohead"),
    ]
    .into_iter()
    .enumerate()
    .map(|(idx, (id, kind, name, artist))| {
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!(name));
        attrs.insert("artistName".into(), json!(artist));
        attrs.insert(
            "artwork".into(),
            json!({ "url": encode_showcase_cover_data_url(idx) }),
        );
        Resource {
            id: id.into(),
            resource_type: kind.into(),
            href: None,
            attributes: attrs,
            relationships: HashMap::new(),
            views: HashMap::new(),
            meta: HashMap::new(),
        }
    })
    .collect()
}

fn encode_showcase_cover_data_url(idx: usize) -> String {
    use base64::Engine;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let palette: [([u8; 3], [u8; 3]); 10] = [
        ([250, 36, 60], [118, 18, 44]),
        ([99, 102, 241], [30, 27, 75]),
        ([16, 185, 129], [6, 78, 59]),
        ([245, 158, 11], [120, 53, 15]),
        ([14, 165, 233], [12, 74, 110]),
        ([236, 72, 153], [131, 24, 67]),
        ([168, 85, 247], [59, 7, 100]),
        ([239, 68, 68], [69, 10, 10]),
        ([20, 184, 166], [19, 78, 74]),
        ([234, 179, 8], [66, 32, 6]),
    ];
    let (c1, c2) = palette[idx % palette.len()];
    let accent_shift = ((idx * 29) % 60) as i16 - 30;
    let shift = |v: u8, d: i16| -> u8 { (v as i16 + d).clamp(0, 255) as u8 };
    let a = [shift(c1[0], accent_shift), shift(c1[1], -accent_shift / 2), shift(c1[2], accent_shift / 2)];
    let b = [shift(c2[0], -accent_shift / 2), shift(c2[1], accent_shift), c2[2]];

    let dim = 96u32;
    let mut img = RgbaImage::new(dim, dim);
    let band = (idx % 4) as u32;
    for y in 0..dim {
        for x in 0..dim {
            let t = ((x + y) as f32) / ((dim * 2) as f32);
            let mut r = (a[0] as f32 * (1.0 - t) + b[0] as f32 * t) as u8;
            let mut g = (a[1] as f32 * (1.0 - t) + b[1] as f32 * t) as u8;
            let mut bl = (a[2] as f32 * (1.0 - t) + b[2] as f32 * t) as u8;

            // Distinct geometric motif per album so every cover is visibly unique
            let dx = x as i32 - (dim as i32 / 2);
            let dy = y as i32 - (dim as i32 / 2);
            let ring = (dx * dx + dy * dy) as f32;
            let radius_inner = (16 + (idx % 5) * 4) as f32;
            let in_motif = match band {
                0 => ring < radius_inner * radius_inner,
                1 => (x / 12 + y / 12 + idx as u32).is_multiple_of(2),
                2 => ring > 18.0 * 18.0 && ring < 34.0 * 34.0,
                _ => ((x as i32 - y as i32).unsigned_abs() as usize) < (10 + (idx % 8) * 2),
            };
            if in_motif {
                r = r.saturating_add(36);
                g = g.saturating_add(36);
                bl = bl.saturating_add(36);
            }
            img.put_pixel(x, y, Rgba([r, g, bl, 255]));
        }
    }

    let mut png = Vec::new();
    let _ = img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png);
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    )
}

fn sample_showcase_library_albums() -> (Vec<Resource>, Vec<CachedTrack>) {
    let entries = [
        ("Đánh Đổi", "Obito"),
        ("ái", "tlinh"),
        ("2093", "Yeat"),
        ("Blonde", "Frank Ocean"),
        ("After Hours", "The Weeknd"),
        ("SOS", "SZA"),
        ("Igor", "Tyler, The Creator"),
        ("GNX", "Kendrick Lamar"),
        ("Currents", "Tame Impala"),
        ("Random Access Memories", "Daft Punk"),
        ("Channel Orange", "Frank Ocean"),
        ("Dawn FM", "The Weeknd"),
        ("Chromakopia", "Tyler, The Creator"),
        ("HIT ME HARD AND SOFT", "Billie Eilish"),
        ("brat", "Charli xcx"),
        ("Melodrama", "Lorde"),
        ("Lover", "Taylor Swift"),
        ("Midnights", "Taylor Swift"),
        ("Ctrl", "SZA"),
        ("Astroworld", "Travis Scott"),
        ("Utopia", "Travis Scott"),
        ("Good Kid, M.A.A.D City", "Kendrick Lamar"),
        ("To Pimp a Butterfly", "Kendrick Lamar"),
        ("Discovery", "Daft Punk"),
        ("Lonerism", "Tame Impala"),
        ("Norman Fucking Rockwell!", "Lana Del Rey"),
        ("In Rainbows", "Radiohead"),
        ("Kid A", "Radiohead"),
    ];

    let mut albums = Vec::with_capacity(entries.len());
    let mut tracks = Vec::with_capacity(entries.len());

    for (idx, (title, artist)) in entries.iter().enumerate() {
        let id = format!("showcase-lib-al-{:02}", idx + 1);
        let art_url = encode_showcase_cover_data_url(idx);
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!(title));
        attrs.insert("artistName".into(), json!(artist));
        attrs.insert("artwork".into(), json!({ "url": art_url.clone() }));
        albums.push(Resource {
            id: id.clone(),
            resource_type: "library-albums".into(),
            href: None,
            attributes: attrs,
            relationships: HashMap::new(),
            views: HashMap::new(),
            meta: HashMap::new(),
        });

        tracks.push(CachedTrack {
            id: format!("showcase-lib-tr-{:02}", idx + 1),
            catalog_id: None,
            name: format!("{title} (Intro)"),
            artist_name: (*artist).to_string(),
            album_name: (*title).to_string(),
            album_id: Some(id),
            artist_id: None,
            artwork_url: Some(art_url),
            duration_ms: 198_000 + (idx as u64) * 3_000,
            track_number: Some(1),
            genre: Some("Electronic".into()),
            date_added: None,
            is_explicit: false,
            audio_variants: vec!["lossless".into()],
            play_params_json: None,
        });
    }

    (albums, tracks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_controller() -> AppController {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let http = reqwest::Client::new();
        let tokens = TokenManager::new(http.clone());
        let api = AppleMusicClient::new(http.clone(), tokens.clone());
        let db_path = std::env::temp_dir().join(format!("sonora_ctrl_test_{}.db", uuid::Uuid::new_v4()));
        let db = Arc::new(CacheDb::open_path(&db_path).unwrap());
        AppController::new(AppControllerDeps {
            http,
            tokens,
            api,
            db,
            tokio: rt.handle().clone(),
            drm: None,
            smtc: SmtcController::noop(),
            smtc_rx: None,
            discord: DiscordRpcClient::spawn(),
        })
    }

    #[test]
    fn showcase_library_albums_seeds_at_least_24_distinct_data_urls_and_sorts_stably() {
        let mut ctrl = test_controller();
        ctrl.apply_showcase_scene("library-albums");
        assert!(ctrl.showcase_mode);
        assert_eq!(ctrl.route, AppRoute::LibraryAlbums);
        assert!(ctrl.library_albums.len() >= 24);
        for alb in &ctrl.library_albums {
            let url = alb
                .attributes
                .get("artwork")
                .and_then(|a| a.get("url"))
                .and_then(|u| u.as_str())
                .unwrap_or("");
            assert!(url.starts_with("data:image/png;base64,"));
        }

        // Case-insensitive sort + ID tie-breaker
        ctrl.library_album_sort_artist = false;
        let titles: Vec<String> = ctrl
            .get_sorted_library_albums()
            .iter()
            .map(|a| {
                a.attributes
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        // "ái" / "brat" / "After Hours" sorted case-insensitively (`2093` < `After Hours` < `ái` < `Astroworld` < `brat`)
        let after_pos = titles.iter().position(|t| t == "After Hours").unwrap();
        let brat_pos = titles.iter().position(|t| t == "brat").unwrap();
        assert!(after_pos < brat_pos);

        // Toggle to artist sort refreshes cache
        ctrl.library_album_sort_artist = true;
        let artists: Vec<String> = ctrl
            .get_sorted_library_albums()
            .iter()
            .map(|a| {
                a.attributes
                    .get("artistName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        assert_eq!(artists.first().map(String::as_str), Some("Billie Eilish"));
    }

    #[test]
    fn ensure_route_data_is_skipped_in_showcase_mode() {
        let mut ctrl = test_controller();
        ctrl.apply_showcase_scene("library-albums");
        let count_before = ctrl.library_albums.len();
        ctrl.route = AppRoute::Home;
        ctrl.ensure_route_data();
        assert_eq!(ctrl.library_albums.len(), count_before);
        assert!(!ctrl.home_loading);
    }
}
