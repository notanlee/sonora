pub mod api;
pub mod auth;
pub mod cache;
pub mod commands;
pub mod error;
pub mod native;
pub mod state;

use api::client::AppleMusicClient;
use auth::jwt_extractor::TokenManager;
use cache::db::CacheDb;
use native::discord::DiscordRpcManager;
use native::hotkeys::register_hotkeys;
use native::proxy::start_local_proxy;
use native::smtc::SmtcController;
use native::tray::setup_tray;
use native::vibrancy::{apply_window_vibrancy, VibrancyKind};
use state::AppState;
use std::sync::RwLock;
use tauri::{Manager, WindowEvent};
use tracing::warn;
use tracing_subscriber::EnvFilter;

#[tauri::command]
fn ping() -> &'static str {
    "pong"
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let http = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .expect("failed to build reqwest client");

    let tokens = TokenManager::new(http.clone());
    let api = AppleMusicClient::new(http.clone(), tokens.clone());
    let db = CacheDb::open_default().expect("failed to open Sonora SQLite cache");
    let initial_settings = db.get_settings().unwrap_or_default();

    let app_state = AppState {
        http: http.clone(),
        tokens,
        api,
        db,
        smtc: RwLock::new(None),
        discord: DiscordRpcManager::default(),
        proxy_port: RwLock::new(None),
    };

    tauri::Builder::default()
        .manage(app_state)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();

            // 1. Setup System Tray
            if let Err(err) = setup_tray(&handle) {
                warn!("System tray setup failed: {err}");
            }

            // 2. Apply Windows 11 Mica/Acrylic & init SMTC on main window
            if let Some(window) = app.get_webview_window("main") {
                let vib = match initial_settings.vibrancy.as_str() {
                    "acrylic" => VibrancyKind::Acrylic,
                    "none" => VibrancyKind::None,
                    _ => VibrancyKind::Mica,
                };
                let is_dark = initial_settings.theme != "light";
                apply_window_vibrancy(&window, vib, is_dark);

                let smtc = SmtcController::init(&handle, &window);
                let state = handle.state::<AppState>();
                *state.smtc.write().expect("smtc rwlock poisoned") = Some(smtc);
            }

            // 3. Register global keyboard shortcuts
            let _ = register_hotkeys(&handle, &initial_settings.hotkeys);

            // 4. Start local axum origin/CORS proxy + pre-warm Developer JWT
            let bg_handle = handle.clone();
            let bg_http = http.clone();
            tauri::async_runtime::spawn(async move {
                let port = start_local_proxy(bg_http).await;
                let state = bg_handle.state::<AppState>();
                *state.proxy_port.write().expect("proxy_port rwlock poisoned") = port;
                let _ = state.tokens.get_developer_token(false).await;
                if state.api.has_user_token() {
                    let _ = state.api.refresh_storefront().await;
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let state = window.state::<AppState>();
                    let minimize = state
                        .db
                        .get_settings()
                        .map(|s| s.minimize_to_tray)
                        .unwrap_or(true);
                    if minimize {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            ping,
            // Auth
            commands::auth::get_auth_status,
            commands::auth::get_musickit_credentials,
            commands::auth::refresh_developer_token,
            commands::auth::open_login_window,
            commands::auth::set_manual_media_user_token,
            commands::auth::sign_out,
            commands::auth::clear_developer_token_cache,
            // API
            commands::api::get_home_feed,
            commands::api::get_browse_charts,
            commands::api::get_genres,
            commands::api::get_live_radio_stations,
            commands::api::create_song_station,
            commands::api::get_search_hints,
            commands::api::search_catalog,
            commands::api::search_library,
            commands::api::get_album_details,
            commands::api::get_artist_details,
            commands::api::get_playlist_details,
            commands::api::get_autoplay_recommendations,
            commands::api::add_to_library,
            commands::api::remove_from_library,
            commands::api::set_rating,
            commands::api::create_playlist,
            commands::api::update_playlist_details,
            commands::api::set_playlist_artwork,
            commands::api::delete_playlist,
            commands::api::add_tracks_to_playlist,
            commands::api::update_playlist_tracks,
            commands::api::sync_playlist_with_cloud,
            commands::api::fetch_track_lyrics,
            // Playback & Integrations
            commands::playback::update_smtc,
            commands::playback::broadcast_playback_state,
            commands::playback::send_playback_command,
            commands::playback::update_discord_presence,
            commands::playback::save_integration_credentials,
            commands::playback::get_integration_status,
            commands::playback::lastfm_start_auth,
            commands::playback::lastfm_complete_auth,
            commands::playback::lastfm_disconnect,
            commands::playback::lastfm_update_now_playing,
            commands::playback::lastfm_scrobble,
            // Cache
            commands::cache::sync_library,
            commands::cache::get_cached_library_tracks,
            commands::cache::fuzzy_search_library_tracks,
            commands::cache::get_cached_library_resources,
            commands::cache::get_recent_searches,
            commands::cache::clear_recent_searches,
            commands::cache::get_artwork_stats,
            commands::cache::clear_all_caches,
            // Settings & Windows
            commands::settings::get_app_version,
            commands::settings::check_for_updates,
            commands::settings::download_and_install_update,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::window::toggle_mini_player,
            commands::window::set_mini_player_expanded,
            commands::window::show_main_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sonora application");
}
