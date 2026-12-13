use crate::api::catalog;
use crate::api::library;
use crate::api::lrclib;
use crate::api::lyrics;
use crate::api::models::{
    ApiListResponse, ChartsResponse, ParsedLyrics, Resource, SearchResponse,
};
use crate::error::AppResult;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn get_home_feed(state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    let (recs, recent, heavy) = tokio::join!(
        library::get_recommendations(&state.api),
        library::get_recently_played(&state.api),
        library::get_heavy_rotation(&state.api)
    );
    Ok(serde_json::json!({
        "recommendations": recs.map(|r| r.data).unwrap_or_default(),
        "recentlyPlayed": recent.map(|r| r.data).unwrap_or_default(),
        "heavyRotation": heavy.map(|r| r.data).unwrap_or_default()
    }))
}

#[tauri::command]
pub async fn get_browse_charts(
    state: State<'_, AppState>,
    types: Option<String>,
    limit: Option<u32>,
) -> AppResult<ChartsResponse> {
    catalog::get_charts(
        &state.api,
        types.as_deref().unwrap_or("songs,albums,playlists,music-videos"),
        limit.unwrap_or(24),
    )
    .await
}

#[tauri::command]
pub async fn get_genres(state: State<'_, AppState>) -> AppResult<ApiListResponse> {
    catalog::get_genres(&state.api).await
}

#[tauri::command]
pub async fn get_live_radio_stations(state: State<'_, AppState>) -> AppResult<ApiListResponse> {
    catalog::get_live_radio_stations(&state.api).await
}

#[tauri::command]
pub async fn create_song_station(
    state: State<'_, AppState>,
    song_id: String,
) -> AppResult<Resource> {
    catalog::get_song_station(&state.api, &song_id).await
}

#[tauri::command]
pub async fn get_search_hints(
    state: State<'_, AppState>,
    term: String,
) -> AppResult<Vec<String>> {
    if term.trim().is_empty() {
        return Ok(Vec::new());
    }
    catalog::get_search_hints(&state.api, &term, 8).await
}

#[tauri::command]
pub async fn search_catalog(
    state: State<'_, AppState>,
    term: String,
    types: Option<String>,
    limit: Option<u32>,
) -> AppResult<SearchResponse> {
    let _ = state.db.add_recent_search(&term);
    catalog::search_catalog(
        &state.api,
        &term,
        types
            .as_deref()
            .unwrap_or("songs,albums,artists,playlists,music-videos,stations"),
        limit.unwrap_or(20),
    )
    .await
}

#[tauri::command]
pub async fn search_library(
    state: State<'_, AppState>,
    term: String,
    types: Option<String>,
    limit: Option<u32>,
) -> AppResult<SearchResponse> {
    library::search_library(
        &state.api,
        &term,
        types
            .as_deref()
            .unwrap_or("library-songs,library-albums,library-artists,library-playlists"),
        limit.unwrap_or(25),
    )
    .await
}

#[tauri::command]
pub async fn get_album_details(
    state: State<'_, AppState>,
    id: String,
    is_library: bool,
) -> AppResult<Resource> {
    if is_library || id.starts_with("l.") {
        library::get_library_album_details(&state.api, &id).await
    } else {
        catalog::get_album_details(&state.api, &id).await
    }
}

#[tauri::command]
pub async fn get_artist_details(
    state: State<'_, AppState>,
    id: String,
    is_library: bool,
) -> AppResult<Resource> {
    if is_library || id.starts_with("r.") {
        let lib_artist = library::get_library_artist_details(&state.api, &id).await?;
        if let Some(catalog_id) = lib_artist
            .relationships
            .get("catalog")
            .and_then(|rel| rel.data.first())
            .map(|res| res.id.as_str())
            .filter(|cid| !cid.trim().is_empty())
        {
            if let Ok(catalog_artist) = catalog::get_artist_details(&state.api, catalog_id).await {
                return Ok(catalog_artist);
            }
        }

        if let Some(name) = lib_artist
            .attributes
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            if let Ok(search) = catalog::search_catalog(&state.api, name, "artists", 5).await {
                if let Some(artists) = search.results.get("artists") {
                    let matched = artists
                        .data
                        .iter()
                        .find(|a| {
                            a.attributes
                                .get("name")
                                .and_then(|v| v.as_str())
                                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                        })
                        .or_else(|| artists.data.first());
                    if let Some(hit) = matched {
                        if let Ok(catalog_artist) =
                            catalog::get_artist_details(&state.api, &hit.id).await
                        {
                            return Ok(catalog_artist);
                        }
                    }
                }
            }
        }

        Ok(lib_artist)
    } else {
        catalog::get_artist_details(&state.api, &id).await
    }
}

#[tauri::command]
pub async fn get_playlist_details(
    state: State<'_, AppState>,
    id: String,
    is_library: bool,
) -> AppResult<Resource> {
    if is_library || id.starts_with("p.") {
        library::get_library_playlist_details(&state.api, &id).await
    } else {
        catalog::get_playlist_details(&state.api, &id).await
    }
}

#[tauri::command]
pub async fn get_autoplay_recommendations(
    state: State<'_, AppState>,
    song_id: String,
) -> AppResult<Vec<Resource>> {
    catalog::get_related_songs_for_autoplay(&state.api, &song_id).await
}

#[tauri::command]
pub async fn add_to_library(
    state: State<'_, AppState>,
    resource_type: String,
    id: String,
) -> AppResult<()> {
    library::add_to_library(&state.api, &resource_type, &id).await
}

#[tauri::command]
pub async fn remove_from_library(
    state: State<'_, AppState>,
    resource_type: String,
    id: String,
) -> AppResult<()> {
    library::remove_from_library(&state.api, &resource_type, &id).await
}

#[tauri::command]
pub async fn set_rating(
    state: State<'_, AppState>,
    resource_type: String,
    id: String,
    value: Option<i8>,
) -> AppResult<()> {
    library::set_rating(&state.api, &resource_type, &id, value).await
}

#[tauri::command]
pub async fn create_playlist(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    tracks: Vec<(String, String)>,
) -> AppResult<Resource> {
    library::create_playlist(&state.api, &name, description.as_deref(), tracks).await
}

#[tauri::command]
pub async fn add_tracks_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    tracks: Vec<(String, String)>,
) -> AppResult<()> {
    library::add_tracks_to_playlist(&state.api, &playlist_id, tracks).await
}

#[tauri::command]
pub async fn update_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    tracks: Vec<(String, String)>,
) -> AppResult<()> {
    library::update_playlist_tracks(&state.api, &playlist_id, tracks).await
}

#[tauri::command]
pub async fn fetch_track_lyrics(
    state: State<'_, AppState>,
    catalog_song_id: Option<String>,
    track_name: String,
    artist_name: String,
    album_name: Option<String>,
    duration_secs: Option<u64>,
) -> AppResult<ParsedLyrics> {
    if let Some(id) = catalog_song_id.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(Some(apple_lyrics)) = lyrics::fetch_apple_lyrics(&state.api, id).await {
            return Ok(apple_lyrics);
        }
    }

    if let Ok(Some(lrc)) = lrclib::fetch_lrclib_lyrics(
        &state.http,
        &track_name,
        &artist_name,
        album_name.as_deref(),
        duration_secs,
    )
    .await
    {
        return Ok(lrc);
    }

    Ok(ParsedLyrics {
        source: "none".into(),
        is_synced: false,
        is_syllable_synced: false,
        lines: Vec::new(),
        plain_text: None,
    })
}
