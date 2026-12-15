use crate::api::catalog;
use crate::api::library;
use crate::api::lrclib;
use crate::api::lyrics;
use crate::api::models::{
    ApiListResponse, ChartsResponse, ParsedLyrics, Relationship, Resource, SearchResponse,
};
use crate::cache::db::{validate_artwork_data_url, PlaylistCustomization};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistMutationResult {
    pub playlist: Resource,
    pub synced_to_apple: bool,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePlaylistResult {
    pub deleted: bool,
    pub synced_to_apple: bool,
    pub fallback_reason: Option<String>,
}

fn stub_track_resource(id: &str, kind: &str) -> Resource {
    let mut attrs = HashMap::new();
    attrs.insert("name".into(), json!("Track"));
    attrs.insert(
        "playParams".into(),
        json!({
            "id": id,
            "kind": if kind.contains("video") { "musicVideo" } else { "song" },
            "isLibrary": kind.starts_with("library-")
        }),
    );
    Resource {
        id: id.to_string(),
        resource_type: kind.to_string(),
        href: None,
        attributes: attrs,
        relationships: HashMap::new(),
        views: HashMap::new(),
        meta: HashMap::new(),
    }
}

fn resolve_track_resources(
    tracks: &[(String, String)],
    track_resources: Option<Vec<Resource>>,
    existing: &[Resource],
) -> Vec<Resource> {
    if let Some(provided) = track_resources {
        if !provided.is_empty() || tracks.is_empty() {
            return provided;
        }
    }
    tracks
        .iter()
        .map(|(id, kind)| {
            existing
                .iter()
                .find(|r| {
                    r.id == *id
                        || r.attributes
                            .get("playParams")
                            .and_then(|p| p.get("catalogId"))
                            .and_then(|v| v.as_str())
                            == Some(id.as_str())
                })
                .cloned()
                .unwrap_or_else(|| stub_track_resource(id, kind))
        })
        .collect()
}

fn build_local_playlist_resource(
    id: &str,
    name: &str,
    description: Option<&str>,
    artwork_data_url: Option<&str>,
    tracks: Vec<Resource>,
) -> Resource {
    let mut attrs = HashMap::new();
    attrs.insert("name".into(), json!(name));
    attrs.insert("canEdit".into(), json!(true));
    attrs.insert("dateAdded".into(), json!(chrono::Utc::now().to_rfc3339()));
    attrs.insert(
        "playParams".into(),
        json!({
            "id": id,
            "kind": "playlist",
            "isLibrary": true
        }),
    );
    if let Some(desc) = description.map(str::trim).filter(|s| !s.is_empty()) {
        attrs.insert(
            "description".into(),
            json!({
                "standard": desc,
                "short": desc
            }),
        );
    }
    if let Some(art_url) = artwork_data_url {
        attrs.insert("artwork".into(), json!({ "url": art_url }));
    }

    let mut relationships = HashMap::new();
    if !tracks.is_empty() {
        relationships.insert(
            "tracks".into(),
            Relationship {
                href: None,
                next: None,
                data: tracks,
                attributes: HashMap::new(),
                meta: HashMap::new(),
            },
        );
    }

    Resource {
        id: id.to_string(),
        resource_type: "library-playlists".into(),
        href: None,
        attributes: attrs,
        relationships,
        views: HashMap::new(),
        meta: HashMap::new(),
    }
}

fn is_cached_playlist_complete(
    cached: &Resource,
    playlist_id: &str,
    has_user_token: bool,
) -> bool {
    if playlist_id.starts_with("local-pl-") {
        return true;
    }
    let Some(tracks) = cached.relationships.get("tracks") else {
        return false;
    };
    if tracks
        .next
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        return false;
    }
    let total_exceeds = tracks
        .meta
        .get("total")
        .and_then(|v| v.as_u64())
        .is_some_and(|t| (t as usize) > tracks.data.len());
    if total_exceeds {
        return false;
    }
    if has_user_token && tracks.data.len() == 100 {
        return false;
    }
    true
}

async fn load_or_fetch_playlist_base(
    state: &AppState,
    playlist_id: &str,
) -> AppResult<Resource> {
    let cached = state.db.get_library_resource("playlists", playlist_id)?;
    let has_user_token = state.api.has_user_token();
    if let Some(ref pl) = cached {
        if is_cached_playlist_complete(pl, playlist_id, has_user_token) {
            return Ok(pl.clone());
        }
    }
    if !playlist_id.starts_with("local-pl-") && has_user_token {
        if let Ok(mut fetched) = library::get_library_playlist_details(&state.api, playlist_id).await {
            if let Some(tracks_rel) = fetched.relationships.get_mut("tracks") {
                tracks_rel.next = None;
            }
            let _ = state.db.upsert_library_resource("playlists", &fetched);
            return Ok(fetched);
        }
    }
    if let Some(pl) = cached {
        return Ok(pl);
    }
    Ok(build_local_playlist_resource(
        playlist_id,
        "Playlist",
        None,
        None,
        Vec::new(),
    ))
}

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

pub(crate) async fn get_playlist_details_inner(
    state: &AppState,
    id: &str,
    is_library: bool,
) -> AppResult<Resource> {
    if let Some(cust) = state.db.get_playlist_customization(id)? {
        if cust.is_deleted {
            return Err(AppError::Api {
                status: 404,
                message: format!("Playlist '{id}' has been deleted"),
            });
        }
        if cust.is_local_only || id.starts_with("local-pl-") {
            let local_pl = state
                .db
                .get_library_resource("playlists", id)?
                .ok_or_else(|| AppError::Api {
                    status: 404,
                    message: format!("Local playlist '{id}' not found"),
                })?;
            return state
                .db
                .apply_playlist_overlays(local_pl)?
                .ok_or_else(|| AppError::Api {
                    status: 404,
                    message: format!("Playlist '{id}' has been deleted"),
                });
        }
    } else if id.starts_with("local-pl-") {
        let local_pl = state
            .db
            .get_library_resource("playlists", id)?
            .ok_or_else(|| AppError::Api {
                status: 404,
                message: format!("Local playlist '{id}' not found"),
            })?;
        return state
            .db
            .apply_playlist_overlays(local_pl)?
            .ok_or_else(|| AppError::Api {
                status: 404,
                message: format!("Playlist '{id}' has been deleted"),
            });
    }

    if is_library || id.starts_with("p.") {
        match library::get_library_playlist_details(&state.api, id).await {
            Ok(mut pl) => {
                if let Some(tracks_rel) = pl.relationships.get_mut("tracks") {
                    tracks_rel.next = None;
                }
                let cloud_track_count = pl
                    .relationships
                    .get("tracks")
                    .map(|r| r.data.len())
                    .unwrap_or(0);
                if cloud_track_count > 100 {
                    if let Some(cust) = state.db.get_playlist_customization(id)? {
                        if let Some(ref tracks_json) = cust.tracks_override_json {
                            if let Ok(local_tracks) =
                                serde_json::from_str::<Vec<Resource>>(tracks_json)
                            {
                                if local_tracks.len() <= 100 {
                                    let _ = state.db.clear_playlist_tracks_override(id);
                                }
                            }
                        }
                    }
                }
                let _ = state.db.upsert_library_resource("playlists", &pl);
                state
                    .db
                    .apply_playlist_overlays(pl)?
                    .ok_or_else(|| AppError::Api {
                        status: 404,
                        message: format!("Playlist '{id}' has been deleted"),
                    })
            }
            Err(err) if library::is_api_unsupported_or_offline(&err) => {
                if let Some(cached) = state.db.get_library_resource("playlists", id)? {
                    state
                        .db
                        .apply_playlist_overlays(cached)?
                        .ok_or_else(|| AppError::Api {
                            status: 404,
                            message: format!("Playlist '{id}' has been deleted"),
                        })
                } else {
                    Err(err)
                }
            }
            Err(err) => Err(err),
        }
    } else {
        catalog::get_playlist_details(&state.api, id).await
    }
}

#[tauri::command]
pub async fn get_playlist_details(
    state: State<'_, AppState>,
    id: String,
    is_library: bool,
) -> AppResult<Resource> {
    get_playlist_details_inner(&state, &id, is_library).await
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
    artwork_data_url: Option<String>,
    track_resources: Option<Vec<Resource>>,
) -> AppResult<PlaylistMutationResult> {
    let trimmed_name = name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err(AppError::Internal("Playlist name cannot be empty".into()));
    }
    let validated_artwork = validate_artwork_data_url(artwork_data_url.as_deref())?;
    let resolved_tracks = resolve_track_resources(&tracks, track_resources, &[]);
    let now = chrono::Utc::now().timestamp();

    let fallback_reason: Option<String>;

    if state.api.has_user_token() {
        let apple_track_refs: Vec<(String, String)> = tracks
            .iter()
            .filter(|(id, _)| !id.trim().is_empty() && !id.starts_with("local-"))
            .cloned()
            .collect();

        match library::create_playlist(
            &state.api,
            &trimmed_name,
            description.as_deref(),
            apple_track_refs,
        )
        .await
        {
            Ok(mut created_pl) => {
                if !resolved_tracks.is_empty()
                    && created_pl
                        .relationships
                        .get("tracks")
                        .map(|r| r.data.is_empty())
                        .unwrap_or(true)
                {
                    created_pl.relationships.insert(
                        "tracks".into(),
                        Relationship {
                            href: None,
                            next: None,
                            data: resolved_tracks.clone(),
                            attributes: HashMap::new(),
                            meta: HashMap::new(),
                        },
                    );
                }
                state
                    .db
                    .upsert_library_resource("playlists", &created_pl)?;

                if let Some(art_url) = validated_artwork {
                    state.db.upsert_playlist_customization(&PlaylistCustomization {
                        playlist_id: created_pl.id.clone(),
                        is_local_only: false,
                        is_deleted: false,
                        custom_name: None,
                        custom_description: None,
                        custom_artwork_data_url: Some(art_url),
                        tracks_override_json: None,
                        updated_at: now,
                    })?;
                }

                let merged = state
                    .db
                    .apply_playlist_overlays(created_pl)?
                    .ok_or_else(|| AppError::Internal("Created playlist was unexpectedly hidden".into()))?;
                return Ok(PlaylistMutationResult {
                    playlist: merged,
                    synced_to_apple: true,
                    fallback_reason: None,
                });
            }
            Err(err) if library::is_api_unsupported_or_offline(&err) => {
                fallback_reason = Some(err.to_string());
            }
            Err(err) => return Err(err),
        }
    } else {
        fallback_reason = Some("Not signed in to Apple Music".into());
    }

    let local_id = format!("local-pl-{}", uuid::Uuid::new_v4());
    let local_pl = build_local_playlist_resource(
        &local_id,
        &trimmed_name,
        description.as_deref(),
        validated_artwork.as_deref(),
        resolved_tracks.clone(),
    );
    state.db.upsert_library_resource("playlists", &local_pl)?;

    let tracks_override_json = if !resolved_tracks.is_empty() {
        Some(serde_json::to_string(&resolved_tracks)?)
    } else {
        None
    };

    state.db.upsert_playlist_customization(&PlaylistCustomization {
        playlist_id: local_id,
        is_local_only: true,
        is_deleted: false,
        custom_name: None,
        custom_description: description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        custom_artwork_data_url: validated_artwork,
        tracks_override_json,
        updated_at: now,
    })?;

    let merged = state
        .db
        .apply_playlist_overlays(local_pl)?
        .ok_or_else(|| AppError::Internal("Created local playlist missing".into()))?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple: false,
        fallback_reason,
    })
}

#[tauri::command]
pub async fn update_playlist_details(
    state: State<'_, AppState>,
    playlist_id: String,
    name: String,
    description: Option<String>,
) -> AppResult<PlaylistMutationResult> {
    let trimmed_name = name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err(AppError::Internal("Playlist name cannot be empty".into()));
    }
    let clean_desc = description
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let mut base_pl = load_or_fetch_playlist_base(&state, &playlist_id).await?;
    base_pl
        .attributes
        .insert("name".into(), json!(trimmed_name));
    base_pl.attributes.insert(
        "description".into(),
        json!({
            "standard": clean_desc,
            "short": clean_desc
        }),
    );
    state.db.upsert_library_resource("playlists", &base_pl)?;

    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);
    let now = chrono::Utc::now().timestamp();

    let (synced_to_apple, fallback_reason) = if !is_local_only && state.api.has_user_token() {
        match library::update_playlist_metadata(
            &state.api,
            &playlist_id,
            &trimmed_name,
            Some(&clean_desc),
        )
        .await
        {
            Ok(()) => {
                state.db.clear_playlist_metadata_override(&playlist_id)?;
                (true, None)
            }
            Err(err) if library::is_api_unsupported_or_offline(&err) => {
                let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
                    playlist_id: playlist_id.clone(),
                    ..Default::default()
                });
                cust.custom_name = Some(trimmed_name.clone());
                cust.custom_description = Some(clean_desc.clone());
                cust.updated_at = now;
                state.db.upsert_playlist_customization(&cust)?;
                (false, Some(err.to_string()))
            }
            Err(err) => return Err(err),
        }
    } else {
        let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
            playlist_id: playlist_id.clone(),
            is_local_only,
            ..Default::default()
        });
        cust.is_local_only = is_local_only;
        cust.custom_name = Some(trimmed_name.clone());
        cust.custom_description = Some(clean_desc.clone());
        cust.updated_at = now;
        state.db.upsert_playlist_customization(&cust)?;
        let reason = if is_local_only {
            Some("Local Sonora playlist".into())
        } else {
            Some("Not signed in to Apple Music".into())
        };
        (false, reason)
    };

    let merged = state
        .db
        .apply_playlist_overlays(base_pl)?
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Playlist '{playlist_id}' has been deleted"),
        })?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple,
        fallback_reason,
    })
}

#[tauri::command]
pub async fn set_playlist_artwork(
    state: State<'_, AppState>,
    playlist_id: String,
    artwork_data_url: Option<String>,
) -> AppResult<PlaylistMutationResult> {
    let validated_artwork = validate_artwork_data_url(artwork_data_url.as_deref())?;
    let mut base_pl = load_or_fetch_playlist_base(&state, &playlist_id).await?;
    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);
    let now = chrono::Utc::now().timestamp();

    if validated_artwork.is_none() && is_local_only {
        base_pl.attributes.remove("artwork");
        state.db.upsert_library_resource("playlists", &base_pl)?;
    }

    let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
        playlist_id: playlist_id.clone(),
        is_local_only,
        ..Default::default()
    });
    cust.is_local_only = is_local_only;
    cust.custom_artwork_data_url = validated_artwork.clone();
    cust.updated_at = now;
    state.db.upsert_playlist_customization(&cust)?;

    let merged = state
        .db
        .apply_playlist_overlays(base_pl)?
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Playlist '{playlist_id}' has been deleted"),
        })?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple: false,
        fallback_reason: Some(
            "Custom playlist artwork is saved locally in Sonora (Apple Music API does not support cover uploads).".into(),
        ),
    })
}

#[tauri::command]
pub async fn delete_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> AppResult<DeletePlaylistResult> {
    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);

    let (synced_to_apple, fallback_reason) = if !is_local_only && state.api.has_user_token() {
        match library::delete_library_playlist(&state.api, &playlist_id).await {
            Ok(()) => (true, None),
            Err(err) if library::is_api_unsupported_or_offline(&err) => {
                (false, Some(err.to_string()))
            }
            Err(err) => return Err(err),
        }
    } else if is_local_only {
        (false, Some("Local Sonora playlist".into()))
    } else {
        (false, Some("Not signed in to Apple Music".into()))
    };

    state
        .db
        .delete_library_resource("playlists", &playlist_id)?;

    let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
        playlist_id: playlist_id.clone(),
        is_local_only,
        ..Default::default()
    });
    cust.is_local_only = is_local_only;
    cust.is_deleted = true;
    cust.updated_at = chrono::Utc::now().timestamp();
    state.db.upsert_playlist_customization(&cust)?;

    Ok(DeletePlaylistResult {
        deleted: true,
        synced_to_apple,
        fallback_reason,
    })
}

#[tauri::command]
pub async fn add_tracks_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    tracks: Vec<(String, String)>,
    track_resources: Option<Vec<Resource>>,
) -> AppResult<PlaylistMutationResult> {
    let mut base_pl = load_or_fetch_playlist_base(&state, &playlist_id).await?;
    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);
    let has_tracks_override = existing_cust
        .as_ref()
        .and_then(|c| c.tracks_override_json.as_ref())
        .is_some();

    let incoming_resources = resolve_track_resources(&tracks, track_resources, &[]);
    let effective_pl = state
        .db
        .apply_playlist_overlays(base_pl.clone())?
        .unwrap_or_else(|| base_pl.clone());
    let mut updated_tracks = effective_pl
        .relationships
        .get("tracks")
        .map(|r| r.data.clone())
        .unwrap_or_default();
    updated_tracks.extend(incoming_resources);

    base_pl.relationships.insert(
        "tracks".into(),
        Relationship {
            href: None,
            next: None,
            data: updated_tracks.clone(),
            attributes: HashMap::new(),
            meta: HashMap::new(),
        },
    );
    state.db.upsert_library_resource("playlists", &base_pl)?;

    let now = chrono::Utc::now().timestamp();
    let has_non_apple_track = tracks
        .iter()
        .any(|(id, _)| id.trim().is_empty() || id.starts_with("local-"));

    let (synced_to_apple, fallback_reason) =
        if !is_local_only && !has_non_apple_track && state.api.has_user_token() {
            match library::add_tracks_to_playlist(&state.api, &playlist_id, tracks).await {
                Ok(()) => {
                    if has_tracks_override {
                        let _ = state.db.clear_playlist_tracks_override(&playlist_id);
                    }
                    (true, None)
                }
                Err(err) if library::is_api_unsupported_or_offline(&err) => {
                    let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
                        playlist_id: playlist_id.clone(),
                        ..Default::default()
                    });
                    cust.tracks_override_json = Some(serde_json::to_string(&updated_tracks)?);
                    cust.updated_at = now;
                    state.db.upsert_playlist_customization(&cust)?;
                    (false, Some(err.to_string()))
                }
                Err(err) => return Err(err),
            }
        } else {
            let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
                playlist_id: playlist_id.clone(),
                is_local_only,
                ..Default::default()
            });
            cust.is_local_only = is_local_only;
            cust.tracks_override_json = Some(serde_json::to_string(&updated_tracks)?);
            cust.updated_at = now;
            state.db.upsert_playlist_customization(&cust)?;
            let reason = if is_local_only {
                Some("Local Sonora playlist".into())
            } else if has_tracks_override {
                Some("Playlist has local track overrides; updated locally in Sonora.".into())
            } else if has_non_apple_track {
                Some("Contains local-only track reference".into())
            } else {
                Some("Not signed in to Apple Music".into())
            };
            (false, reason)
        };

    let merged = state
        .db
        .apply_playlist_overlays(base_pl)?
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Playlist '{playlist_id}' has been deleted"),
        })?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple,
        fallback_reason,
    })
}

#[tauri::command]
pub async fn update_playlist_tracks(
    state: State<'_, AppState>,
    playlist_id: String,
    tracks: Vec<(String, String)>,
    track_resources: Option<Vec<Resource>>,
) -> AppResult<PlaylistMutationResult> {
    let mut base_pl = load_or_fetch_playlist_base(&state, &playlist_id).await?;
    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);

    let effective_pl = state
        .db
        .apply_playlist_overlays(base_pl.clone())?
        .unwrap_or_else(|| base_pl.clone());
    let existing_tracks = effective_pl
        .relationships
        .get("tracks")
        .map(|r| r.data.as_slice())
        .unwrap_or(&[]);

    let new_track_resources = resolve_track_resources(&tracks, track_resources, existing_tracks);
    base_pl.relationships.insert(
        "tracks".into(),
        Relationship {
            href: None,
            next: None,
            data: new_track_resources.clone(),
            attributes: HashMap::new(),
            meta: HashMap::new(),
        },
    );
    state.db.upsert_library_resource("playlists", &base_pl)?;

    let now = chrono::Utc::now().timestamp();
    let has_non_apple_track = tracks
        .iter()
        .any(|(id, _)| id.trim().is_empty() || id.starts_with("local-"));

    let (synced_to_apple, fallback_reason) =
        if !is_local_only && !has_non_apple_track && state.api.has_user_token() {
            match library::update_playlist_tracks(&state.api, &playlist_id, tracks).await {
                Ok(()) => {
                    state.db.clear_playlist_tracks_override(&playlist_id)?;
                    (true, None)
                }
                Err(err) if library::is_api_unsupported_or_offline(&err) => {
                    let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
                        playlist_id: playlist_id.clone(),
                        ..Default::default()
                    });
                    cust.tracks_override_json = Some(serde_json::to_string(&new_track_resources)?);
                    cust.updated_at = now;
                    state.db.upsert_playlist_customization(&cust)?;
                    (false, Some(err.to_string()))
                }
                Err(err) => return Err(err),
            }
        } else {
            let mut cust = existing_cust.unwrap_or_else(|| PlaylistCustomization {
                playlist_id: playlist_id.clone(),
                is_local_only,
                ..Default::default()
            });
            cust.is_local_only = is_local_only;
            cust.tracks_override_json = Some(serde_json::to_string(&new_track_resources)?);
            cust.updated_at = now;
            state.db.upsert_playlist_customization(&cust)?;
            let reason = if is_local_only {
                Some("Local Sonora playlist".into())
            } else if has_non_apple_track {
                Some("Contains local-only track reference".into())
            } else {
                Some("Not signed in to Apple Music".into())
            };
            (false, reason)
        };

    let merged = state
        .db
        .apply_playlist_overlays(base_pl)?
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Playlist '{playlist_id}' has been deleted"),
        })?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple,
        fallback_reason,
    })
}

fn resource_to_apple_track_ref(res: &Resource) -> Option<(String, String)> {
    let play_params = res.attributes.get("playParams");
    let catalog_id = play_params
        .and_then(|p| p.get("catalogId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let is_video = res.resource_type == "music-videos"
        || res.resource_type == "library-music-videos"
        || play_params
            .and_then(|p| p.get("kind"))
            .and_then(|v| v.as_str())
            == Some("musicVideo");

    if let Some(cid) = catalog_id {
        if !cid.starts_with("local-") {
            return Some((
                cid.to_string(),
                if is_video {
                    "music-videos".into()
                } else {
                    "songs".into()
                },
            ));
        }
    }

    let id = res.id.trim();
    if id.is_empty() || id.starts_with("local-") {
        return None;
    }

    if id.starts_with("i.") {
        return Some((
            id.to_string(),
            if is_video {
                "library-music-videos".into()
            } else {
                "library-songs".into()
            },
        ));
    }

    let kind = match res.resource_type.as_str() {
        "library-songs" | "songs" | "music-videos" | "library-music-videos" => {
            res.resource_type.clone()
        }
        _ if is_video => "music-videos".into(),
        _ => "songs".into(),
    };
    Some((id.to_string(), kind))
}

#[tauri::command]
pub async fn sync_playlist_with_cloud(
    state: State<'_, AppState>,
    playlist_id: String,
) -> AppResult<PlaylistMutationResult> {
    let existing_cust = state.db.get_playlist_customization(&playlist_id)?;
    let is_local_only = playlist_id.starts_with("local-pl-")
        || existing_cust.as_ref().is_some_and(|c| c.is_local_only);

    if is_local_only {
        return Err(AppError::Internal(
            "Local Sonora playlists cannot be synced directly to Apple Music".into(),
        ));
    }
    if !state.api.has_user_token() {
        return Err(AppError::Unauthorized(
            "Sign in to Apple Music to sync playlist with cloud".into(),
        ));
    }

    let mut sync_notes: Vec<String> = Vec::new();

    if let Some(ref cust) = existing_cust {
        if cust.custom_name.is_some() || cust.custom_description.is_some() {
            let base = load_or_fetch_playlist_base(&state, &playlist_id).await.ok();
            let target_name = cust
                .custom_name
                .clone()
                .or_else(|| {
                    base.as_ref().and_then(|pl| {
                        pl.attributes
                            .get("name")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                })
                .unwrap_or_else(|| "Playlist".to_string());
            let target_desc = cust.custom_description.clone().or_else(|| {
                base.as_ref().and_then(|pl| {
                    pl.attributes
                        .get("description")
                        .and_then(|d| d.get("standard").or_else(|| d.get("short")))
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                })
            });

            if let Err(err) = library::update_playlist_metadata(
                &state.api,
                &playlist_id,
                &target_name,
                target_desc.as_deref(),
            )
            .await
            {
                if library::is_api_unsupported_or_offline(&err) {
                    sync_notes.push("Apple Music rejected metadata upload; pulled latest cloud details.".into());
                } else {
                    return Err(err);
                }
            }
        }

        if let Some(ref tracks_json) = cust.tracks_override_json {
            let override_tracks: Vec<Resource> = serde_json::from_str(tracks_json)?;
            let refs: Vec<(String, String)> = override_tracks
                .iter()
                .filter_map(resource_to_apple_track_ref)
                .collect();
            if refs.len() == override_tracks.len() {
                if let Err(err) =
                    library::update_playlist_tracks(&state.api, &playlist_id, refs).await
                {
                    if library::is_api_unsupported_or_offline(&err) {
                        sync_notes.push("Apple Music rejected track list upload; pulled latest cloud tracks.".into());
                    } else {
                        return Err(err);
                    }
                }
            } else {
                sync_notes.push("Local-only tracks were replaced with latest Apple Music cloud tracks.".into());
            }
        }
    }

    state.db.clear_playlist_cloud_overrides(&playlist_id)?;

    let cloud_pl = library::get_library_playlist_details(&state.api, &playlist_id).await?;
    state.db.upsert_library_resource("playlists", &cloud_pl)?;

    let merged = state
        .db
        .apply_playlist_overlays(cloud_pl)?
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Playlist '{playlist_id}' has been deleted"),
        })?;

    Ok(PlaylistMutationResult {
        playlist: merged,
        synced_to_apple: true,
        fallback_reason: if sync_notes.is_empty() {
            None
        } else {
            Some(sync_notes.join(" "))
        },
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::client::AppleMusicClient;
    use crate::auth::jwt_extractor::TokenManager;
    use crate::cache::db::CacheDb;
    use crate::native::discord::DiscordRpcManager;
    use serde_json::{json, Value};
    use std::sync::RwLock;

    fn make_song_resource(idx: usize) -> Resource {
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!(format!("Song {idx}")));
        attrs.insert("artistName".into(), json!("Artist"));
        attrs.insert("albumName".into(), json!("Album"));
        attrs.insert("durationInMillis".into(), json!(180_000));
        Resource {
            id: format!("i.song-{idx}"),
            resource_type: "library-songs".into(),
            href: None,
            attributes: attrs,
            relationships: HashMap::new(),
            views: HashMap::new(),
            meta: HashMap::new(),
        }
    }

    fn make_song_json(idx: usize) -> Value {
        json!({
            "id": format!("i.song-{idx}"),
            "type": "library-songs",
            "attributes": {
                "name": format!("Song {idx}"),
                "artistName": "Artist",
                "albumName": "Album",
                "durationInMillis": 180_000
            }
        })
    }

    async fn spawn_mock_playlist_server(playlist_id: &'static str, total: usize) -> String {
        use axum::{extract::Query, routing::get, Json, Router};
        let tracks_route = format!("/v1/me/library/playlists/{playlist_id}/tracks");
        let pl_route = format!("/v1/me/library/playlists/{playlist_id}");

        let app = Router::new()
            .route(
                &tracks_route,
                get(move |Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let end = (offset + 100).min(total);
                    let data: Vec<Value> = (offset..end).map(make_song_json).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({ "data": data, "next": next }))
                }),
            )
            .route(
                &pl_route,
                get(move || async move {
                    let end = 100.min(total);
                    let data: Vec<Value> = (0..end).map(make_song_json).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({
                        "data": [{
                            "id": playlist_id,
                            "type": "library-playlists",
                            "attributes": { "name": "Cloud 250 Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": next,
                                    "meta": { "total": total }
                                }
                            }
                        }]
                    }))
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind listener");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(async move {
            axum::serve(listener, app).await.expect("serve mock api");
        });
        format!("http://{addr}")
    }

    fn make_test_state(base_url: &str, user_token: Option<String>) -> AppState {
        let http = reqwest::Client::new();
        let tokens = TokenManager::new(http.clone());
        let api = AppleMusicClient::new_with_base_url_and_tokens(
            http.clone(),
            tokens.clone(),
            base_url,
            "test-dev-token",
            user_token,
        );
        let db = CacheDb::open_in_memory().expect("in-memory db");
        AppState {
            http,
            tokens,
            api,
            db,
            smtc: RwLock::new(None),
            discord: DiscordRpcManager::default(),
            proxy_port: RwLock::new(None),
        }
    }

    #[tokio::test]
    async fn load_or_fetch_playlist_base_refetches_summary_and_legacy_100_track_playlists() {
        let base_url = spawn_mock_playlist_server("p.base250", 250).await;
        let state = make_test_state(&base_url, Some("user-tok".into()));

        // 1. Cached summary playlist without tracks
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!("Summary Mix"));
        let summary = Resource {
            id: "p.base250".into(),
            resource_type: "library-playlists".into(),
            href: None,
            attributes: attrs.clone(),
            relationships: HashMap::new(),
            views: HashMap::new(),
            meta: HashMap::new(),
        };
        state
            .db
            .upsert_library_resource("playlists", &summary)
            .unwrap();

        let loaded_from_summary = load_or_fetch_playlist_base(&state, "p.base250")
            .await
            .expect("refetch from summary");
        assert_eq!(loaded_from_summary.relationships["tracks"].data.len(), 250);

        // 2. Cached legacy truncated 100-track playlist with next=None
        let tracks_100: Vec<Resource> = (0..100).map(make_song_resource).collect();
        let mut rels = HashMap::new();
        rels.insert(
            "tracks".into(),
            Relationship {
                href: None,
                next: None,
                data: tracks_100,
                attributes: HashMap::new(),
                meta: HashMap::new(),
            },
        );
        let legacy_100 = Resource {
            id: "p.base250".into(),
            resource_type: "library-playlists".into(),
            href: None,
            attributes: attrs,
            relationships: rels,
            views: HashMap::new(),
            meta: HashMap::new(),
        };
        state
            .db
            .upsert_library_resource("playlists", &legacy_100)
            .unwrap();

        let loaded_from_legacy = load_or_fetch_playlist_base(&state, "p.base250")
            .await
            .expect("refetch legacy 100-track cache");
        assert_eq!(loaded_from_legacy.relationships["tracks"].data.len(), 250);

        let persisted = state
            .db
            .get_library_resource("playlists", "p.base250")
            .unwrap()
            .unwrap();
        assert_eq!(persisted.relationships["tracks"].data.len(), 250);
    }

    #[tokio::test]
    async fn get_playlist_details_inner_persists_250_tracks_and_clears_stale_100_override() {
        let base_url = spawn_mock_playlist_server("p.details250", 250).await;
        let state = make_test_state(&base_url, Some("user-tok".into()));

        let stale_100: Vec<Resource> = (0..100).map(make_song_resource).collect();
        state
            .db
            .upsert_playlist_customization(&PlaylistCustomization {
                playlist_id: "p.details250".into(),
                is_local_only: false,
                is_deleted: false,
                custom_name: None,
                custom_description: None,
                custom_artwork_data_url: None,
                tracks_override_json: Some(serde_json::to_string(&stale_100).unwrap()),
                updated_at: 100,
            })
            .unwrap();

        let pl = get_playlist_details_inner(&state, "p.details250", true)
            .await
            .expect("get_playlist_details_inner succeeds");
        assert_eq!(pl.relationships["tracks"].data.len(), 250);
        assert!(pl.relationships["tracks"].next.is_none());
        assert!(
            state
                .db
                .get_playlist_customization("p.details250")
                .unwrap()
                .is_none(),
            "stale <=100 tracks override should be cleared"
        );
        let cached = state
            .db
            .get_library_resource("playlists", "p.details250")
            .unwrap()
            .unwrap();
        assert_eq!(cached.relationships["tracks"].data.len(), 250);
    }
}
