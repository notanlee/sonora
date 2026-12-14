use crate::api::library;
use crate::api::models::{CachedTrack, Resource};
use crate::cache::artwork::{clear_artwork_cache, get_artwork_cache_stats, ArtworkCacheStats};
use crate::error::AppResult;
use crate::state::AppState;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySyncStats {
    pub tracks: usize,
    pub albums: usize,
    pub artists: usize,
    pub playlists: usize,
}

#[tauri::command]
pub async fn sync_library(state: State<'_, AppState>) -> AppResult<LibrarySyncStats> {
    let (tracks_res, albums_res, artists_res, playlists_res, videos_res) = tokio::join!(
        library::fetch_all_library_songs(&state.api),
        library::fetch_library_page(&state.api, "albums", 0, 100),
        library::fetch_library_page(&state.api, "artists", 0, 100),
        library::fetch_library_page(&state.api, "playlists", 0, 100),
        library::fetch_library_page(&state.api, "music-videos", 0, 100)
    );

    let tracks = tracks_res?;
    let track_count = state.db.upsert_library_tracks(&tracks)?;

    let albums = albums_res.map(|r| r.data).unwrap_or_default();
    let artists = artists_res.map(|r| r.data).unwrap_or_default();
    let videos = videos_res.map(|r| r.data).unwrap_or_default();

    state.db.save_library_resources("albums", &albums)?;
    state.db.save_library_resources("artists", &artists)?;
    if let Ok(playlists_page) = playlists_res {
        state.db.replace_synced_playlists(&playlists_page.data)?;
    }
    state.db.save_library_resources("music-videos", &videos)?;

    let merged_playlists = state.db.get_merged_library_playlists()?;

    Ok(LibrarySyncStats {
        tracks: track_count,
        albums: albums.len(),
        artists: artists.len(),
        playlists: merged_playlists.len(),
    })
}

#[tauri::command]
pub async fn get_cached_library_tracks(state: State<'_, AppState>) -> AppResult<Vec<CachedTrack>> {
    state.db.get_all_library_tracks()
}

#[tauri::command]
pub async fn fuzzy_search_library_tracks(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> AppResult<Vec<CachedTrack>> {
    state
        .db
        .search_cached_tracks(&query, limit.unwrap_or(200))
}

#[tauri::command]
pub async fn get_cached_library_resources(
    state: State<'_, AppState>,
    kind: String,
) -> AppResult<Vec<Resource>> {
    if kind == "playlists" {
        state.db.get_merged_library_playlists()
    } else {
        state.db.load_library_resources(&kind)
    }
}

#[tauri::command]
pub async fn get_recent_searches(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.db.get_recent_searches()
}

#[tauri::command]
pub async fn clear_recent_searches(state: State<'_, AppState>) -> AppResult<()> {
    state.db.clear_recent_searches()
}

#[tauri::command]
pub async fn get_artwork_stats() -> AppResult<ArtworkCacheStats> {
    get_artwork_cache_stats()
}

#[tauri::command]
pub async fn clear_all_caches(state: State<'_, AppState>) -> AppResult<()> {
    state.db.clear_library_cache()?;
    clear_artwork_cache()?;
    Ok(())
}
