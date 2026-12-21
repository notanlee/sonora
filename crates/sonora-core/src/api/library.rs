use crate::api::client::{filter_duplicate_query_params, AppleMusicClient};
use crate::error::{AppError, AppResult};
use crate::models::{ApiListResponse, Relationship, Resource, SearchResponse};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const DEFAULT_EXTEND: &str = "editorialVideo,artistUrl,audioVariants";

pub async fn get_recommendations(client: &AppleMusicClient) -> AppResult<ApiListResponse> {
    client
        .get_json(
            "/v1/me/recommendations",
            &[("limit", "20"), ("extend", DEFAULT_EXTEND)],
        )
        .await
}

pub async fn get_recently_played(client: &AppleMusicClient) -> AppResult<ApiListResponse> {
    client
        .get_json(
            "/v1/me/recent/played",
            &[("limit", "20"), ("extend", DEFAULT_EXTEND)],
        )
        .await
}

pub async fn get_heavy_rotation(client: &AppleMusicClient) -> AppResult<ApiListResponse> {
    client
        .get_json(
            "/v1/me/history/heavy-rotation",
            &[("limit", "20"), ("extend", DEFAULT_EXTEND)],
        )
        .await
}

pub async fn search_library(
    client: &AppleMusicClient,
    term: &str,
    types: &str,
    limit: u32,
) -> AppResult<SearchResponse> {
    let lim = limit.to_string();
    client
        .get_json(
            "/v1/me/library/search",
            &[("term", term), ("types", types), ("limit", &lim)],
        )
        .await
}

pub async fn fetch_library_page(
    client: &AppleMusicClient,
    kind: &str,
    offset: u32,
    limit: u32,
) -> AppResult<ApiListResponse> {
    let off = offset.to_string();
    let lim = limit.to_string();
    client
        .get_json(
            &format!("/v1/me/library/{kind}"),
            &[
                ("offset", &off),
                ("limit", &lim),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await
}

pub async fn fetch_all_library_songs(client: &AppleMusicClient) -> AppResult<Vec<Resource>> {
    let mut all = Vec::new();
    let mut offset = 0u32;
    let limit = 100u32;
    loop {
        let page = fetch_library_page(client, "songs", offset, limit).await?;
        let count = page.data.len();
        all.extend(page.data);
        if page.next.is_none() || count == 0 {
            break;
        }
        offset += count as u32;
        if offset >= 15_000 {
            break;
        }
    }
    Ok(all)
}

pub async fn fetch_all_library_playlists(client: &AppleMusicClient) -> AppResult<Vec<Resource>> {
    let mut all = Vec::new();
    let mut offset = 0u32;
    let limit = 100u32;
    loop {
        let page = fetch_library_page(client, "playlists", offset, limit).await?;
        let count = page.data.len();
        all.extend(page.data);
        if page.next.is_none() || count == 0 {
            break;
        }
        offset += count as u32;
        if offset >= 10_000 {
            break;
        }
    }
    Ok(all)
}

pub async fn get_library_album_details(client: &AppleMusicClient, id: &str) -> AppResult<Resource> {
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/me/library/albums/{id}"),
            &[
                ("include", "tracks,artists"),
                ("include[library-songs]", "catalog"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Library album '{id}' not found"),
        })
}

pub async fn get_library_artist_details(
    client: &AppleMusicClient,
    id: &str,
) -> AppResult<Resource> {
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/me/library/artists/{id}"),
            &[("include", "albums,catalog"), ("extend", DEFAULT_EXTEND)],
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Library artist '{id}' not found"),
        })
}

const MAX_PLAYLIST_TRACKS: usize = 50_000;
const MAX_SEQUENTIAL_PAGES: usize = 500;
const PARALLEL_CHUNK_SIZE: usize = 4;

fn resolve_next_tracks_url(tracks_path: &str, next: &str) -> Option<String> {
    let trimmed = next.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('?') {
        Some(format!("{tracks_path}{trimmed}"))
    } else {
        Some(trimmed.to_string())
    }
}

fn strip_include_query_params(url: &str) -> String {
    let (before_frag, frag) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let Some((base, qs)) = before_frag.split_once('?') else {
        return url.to_string();
    };
    let kept: Vec<&str> = qs
        .split('&')
        .filter(|pair| {
            if pair.is_empty() {
                return false;
            }
            let raw_key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
            let decoded = urlencoding::decode(&raw_key.replace('+', " "))
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| raw_key.to_string());
            decoded != "include" && !decoded.starts_with("include[")
        })
        .collect();
    let mut out = if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    };
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

async fn fetch_tracks_page_by_url(
    client: &AppleMusicClient,
    url: &str,
    include_params: &[(&str, &str)],
) -> AppResult<ApiListResponse> {
    let mut query: Vec<(&str, &str)> = Vec::with_capacity(1 + include_params.len());
    query.push(("limit", "100"));
    query.extend_from_slice(include_params);

    match client.get_json::<ApiListResponse>(url, &query).await {
        Ok(resp) => Ok(resp),
        Err(AppError::Api { status: 400, .. }) => {
            tracing::warn!(url = %url, "Playlist tracks page returned 400; retrying without include params");
            let clean_url = strip_include_query_params(url);
            let fallback_query = filter_duplicate_query_params(&clean_url, &[("limit", "100")]);
            client
                .get_json::<ApiListResponse>(&clean_url, &fallback_query)
                .await
        }
        Err(err) => Err(err),
    }
}

async fn fetch_tracks_page_by_offset(
    client: &AppleMusicClient,
    tracks_path: &str,
    offset: usize,
    include_params: &[(&str, &str)],
) -> AppResult<ApiListResponse> {
    let off_str = offset.to_string();
    let mut query: Vec<(&str, &str)> = Vec::with_capacity(2 + include_params.len());
    query.push(("offset", &off_str));
    query.push(("limit", "100"));
    query.extend_from_slice(include_params);

    match client.get_json::<ApiListResponse>(tracks_path, &query).await {
        Ok(resp) => Ok(resp),
        Err(AppError::Api { status: 400, .. }) => {
            tracing::warn!(tracks_path = %tracks_path, offset, "Playlist tracks offset returned 400; retrying without include params");
            client
                .get_json::<ApiListResponse>(tracks_path, &[("offset", &off_str), ("limit", "100")])
                .await
        }
        Err(err) => Err(err),
    }
}

pub(crate) async fn paginate_playlist_tracks(
    client: &AppleMusicClient,
    tracks_path: &str,
    tracks_rel: &mut Relationship,
    include_params: &[(&str, &str)],
) -> AppResult<()> {
    let mut next_opt = tracks_rel
        .next
        .take()
        .and_then(|s| resolve_next_tracks_url(tracks_path, &s));
    let total = tracks_rel
        .meta
        .get("total")
        .and_then(|v| v.as_u64())
        .map(|v| (v as usize).min(MAX_PLAYLIST_TRACKS));
    let loaded = tracks_rel.data.len();

    if next_opt.is_none() && total.is_none_or(|t| t <= loaded) {
        tracks_rel.next = None;
        return Ok(());
    }

    let mut seen_next_urls: HashSet<String> = HashSet::new();
    let mut pages_fetched: usize = 0;

    let page1 = if let Some(next_url) = next_opt.take() {
        seen_next_urls.insert(next_url.clone());
        pages_fetched += 1;
        fetch_tracks_page_by_url(client, &next_url, include_params).await?
    } else {
        pages_fetched += 1;
        fetch_tracks_page_by_offset(client, tracks_path, loaded, include_params).await?
    };

    let page1_len = page1.data.len();
    let page1_next = page1
        .next
        .and_then(|s| resolve_next_tracks_url(tracks_path, &s));

    if page1_len == 0 {
        tracks_rel.next = None;
        return Ok(());
    }

    tracks_rel.data.extend(page1.data);
    let current_loaded = tracks_rel.data.len();

    if page1_next.is_none() && total.is_none_or(|t| current_loaded >= t) {
        tracks_rel.next = None;
        return Ok(());
    }

    let mut sequential_next: Option<String> = None;

    if page1_len >= 100 && total.is_some_and(|t| t > current_loaded) {
        let max_total = total.expect("checked is_some_and");
        let step = page1_len;
        let offsets: Vec<usize> = (current_loaded..max_total).step_by(step).collect();
        let mut fetched_batches: Vec<(usize, Vec<Resource>, Option<String>)> =
            Vec::with_capacity(offsets.len());

        let owned_include: Vec<(String, String)> = include_params
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();

        for chunk in offsets.chunks(PARALLEL_CHUNK_SIZE) {
            let mut set = tokio::task::JoinSet::new();
            for &offset in chunk {
                let c = client.clone();
                let path = tracks_path.to_string();
                let inc = owned_include.clone();
                set.spawn(async move {
                    let inc_refs: Vec<(&str, &str)> = inc
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();
                    let res = fetch_tracks_page_by_offset(&c, &path, offset, &inc_refs).await;
                    (offset, res)
                });
            }

            let mut chunk_results: HashMap<usize, AppResult<ApiListResponse>> =
                HashMap::with_capacity(chunk.len());
            while let Some(joined) = set.join_next().await {
                if let Ok((offset, res)) = joined {
                    chunk_results.insert(offset, res);
                }
            }

            for &offset in chunk {
                let page = match chunk_results.remove(&offset) {
                    Some(Ok(p)) => p,
                    Some(Err(first_err)) => {
                        tracing::warn!(offset, error = %first_err, "Retrying failed playlist tracks page sequentially");
                        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                        fetch_tracks_page_by_offset(client, tracks_path, offset, include_params)
                            .await?
                    }
                    None => {
                        tracing::warn!(offset, "Playlist tracks task failed to join; retrying sequentially");
                        fetch_tracks_page_by_offset(client, tracks_path, offset, include_params)
                            .await?
                    }
                };
                let next_resolved = page
                    .next
                    .and_then(|s| resolve_next_tracks_url(tracks_path, &s));
                fetched_batches.push((offset, page.data, next_resolved));
            }
        }

        fetched_batches.sort_by_key(|(offset, _, _)| *offset);

        let mut underfilled_next: Option<String> = None;
        let mut stopped_on_empty = false;
        let mut keep_count = fetched_batches.len();
        for (idx, (_offset, data, next_url)) in fetched_batches.iter().enumerate() {
            if data.is_empty() {
                keep_count = idx;
                stopped_on_empty = true;
                break;
            }
            if data.len() < step && next_url.is_some() {
                keep_count = idx + 1;
                underfilled_next = next_url.clone();
                break;
            }
        }

        let mut last_next: Option<String> = None;
        for (_, data, next_url) in fetched_batches.into_iter().take(keep_count) {
            tracks_rel.data.extend(data);
            last_next = next_url;
        }

        if let Some(next_url) = underfilled_next {
            sequential_next = Some(next_url);
        } else if !stopped_on_empty {
            sequential_next = last_next;
        }
    } else {
        sequential_next = page1_next;
    }

    while let Some(next_url) = sequential_next {
        if pages_fetched >= MAX_SEQUENTIAL_PAGES || tracks_rel.data.len() >= MAX_PLAYLIST_TRACKS {
            break;
        }
        if !seen_next_urls.insert(next_url.clone()) {
            break;
        }
        pages_fetched += 1;
        let page = fetch_tracks_page_by_url(client, &next_url, include_params).await?;
        if page.data.is_empty() {
            break;
        }
        tracks_rel.data.extend(page.data);
        sequential_next = page
            .next
            .and_then(|s| resolve_next_tracks_url(tracks_path, &s));
    }

    tracks_rel.next = None;
    Ok(())
}

pub async fn get_library_playlist_details(
    client: &AppleMusicClient,
    id: &str,
) -> AppResult<Resource> {
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/me/library/playlists/{id}"),
            &[
                ("include", "tracks"),
                ("include[library-songs]", "catalog,artists,albums"),
                ("include[songs]", "artists,albums"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await?;
    let mut playlist = resp
        .data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Library playlist '{id}' not found"),
        })?;

    if let Some(tracks_rel) = playlist.relationships.get_mut("tracks") {
        let tracks_path = format!("/v1/me/library/playlists/{id}/tracks");
        paginate_playlist_tracks(
            client,
            &tracks_path,
            tracks_rel,
            &[
                ("include[library-songs]", "catalog,artists,albums"),
                ("include[songs]", "artists,albums"),
            ],
        )
        .await?;
    }

    Ok(playlist)
}

pub async fn add_to_library(
    client: &AppleMusicClient,
    resource_type: &str,
    id: &str,
) -> AppResult<()> {
    let param_key = format!("ids[{resource_type}]");
    client
        .post_empty("/v1/me/library", &[(&param_key, id)], None)
        .await
}

pub async fn remove_from_library(
    client: &AppleMusicClient,
    resource_type: &str,
    id: &str,
) -> AppResult<()> {
    let segment = if resource_type.ends_with('s') {
        resource_type.to_string()
    } else {
        format!("{resource_type}s")
    };
    client
        .delete_empty(&format!("/v1/me/library/{segment}/{id}"), &[])
        .await
}

pub async fn set_rating(
    client: &AppleMusicClient,
    resource_type: &str,
    id: &str,
    value: Option<i8>,
) -> AppResult<()> {
    let path = format!("/v1/me/ratings/{resource_type}/{id}");
    match value {
        Some(v) => {
            let body = json!({
                "type": "rating",
                "attributes": { "value": v }
            });
            let _: Value = client.put_json(&path, &[], Some(body)).await?;
            Ok(())
        }
        None => client.delete_empty(&path, &[]).await,
    }
}

pub async fn create_playlist(
    client: &AppleMusicClient,
    name: &str,
    description: Option<&str>,
    track_ids: Vec<(String, String)>,
) -> AppResult<Resource> {
    let mut attrs = serde_json::Map::new();
    attrs.insert("name".into(), json!(name));
    if let Some(desc) = description {
        if !desc.trim().is_empty() {
            attrs.insert("description".into(), json!(desc));
        }
    }

    let tracks_data: Vec<Value> = track_ids
        .into_iter()
        .map(|(id, kind)| json!({ "id": id, "type": kind }))
        .collect();

    let mut body = json!({
        "attributes": Value::Object(attrs)
    });
    if !tracks_data.is_empty() {
        body["relationships"] = json!({
            "tracks": { "data": tracks_data }
        });
    }

    let resp: ApiListResponse = client
        .post_json("/v1/me/library/playlists", &[], Some(body))
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 500,
            message: "Create playlist returned empty response".into(),
        })
}

pub async fn add_tracks_to_playlist(
    client: &AppleMusicClient,
    playlist_id: &str,
    tracks: Vec<(String, String)>,
) -> AppResult<()> {
    let data: Vec<Value> = tracks
        .into_iter()
        .map(|(id, kind)| json!({ "id": id, "type": kind }))
        .collect();
    let body = json!({ "data": data });
    client
        .post_empty(
            &format!("/v1/me/library/playlists/{playlist_id}/tracks"),
            &[],
            Some(body),
        )
        .await
}

pub async fn update_playlist_tracks(
    client: &AppleMusicClient,
    playlist_id: &str,
    ordered_tracks: Vec<(String, String)>,
) -> AppResult<()> {
    let data: Vec<Value> = ordered_tracks
        .into_iter()
        .map(|(id, kind)| json!({ "id": id, "type": kind }))
        .collect();
    let body = json!({ "data": data });
    client
        .put_empty(
            &format!("/v1/me/library/playlists/{playlist_id}/tracks"),
            &[],
            Some(body),
        )
        .await
}

pub async fn update_playlist_metadata(
    client: &AppleMusicClient,
    playlist_id: &str,
    name: &str,
    description: Option<&str>,
) -> AppResult<()> {
    let mut attrs = serde_json::Map::new();
    attrs.insert("name".into(), json!(name));
    if let Some(desc) = description {
        attrs.insert("description".into(), json!(desc));
    }
    let body = json!({ "attributes": Value::Object(attrs) });
    client
        .patch_empty(
            &format!("/v1/me/library/playlists/{playlist_id}"),
            &[],
            Some(body),
        )
        .await
}

pub async fn delete_library_playlist(
    client: &AppleMusicClient,
    playlist_id: &str,
) -> AppResult<()> {
    client
        .delete_empty(&format!("/v1/me/library/playlists/{playlist_id}"), &[])
        .await
}

pub fn is_api_unsupported_or_offline(err: &AppError) -> bool {
    match err {
        AppError::Api { status, .. } => {
            matches!(status, 400 | 403 | 404 | 405 | 500 | 501 | 502 | 503)
        }
        AppError::Unauthorized(_) | AppError::Network(_) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_unsupported_or_offline_matches_expected_errors() {
        for status in [400, 403, 404, 405, 500, 501, 502, 503] {
            let err = AppError::Api {
                status,
                message: "unsupported".into(),
            };
            assert!(is_api_unsupported_or_offline(&err), "status {status} should fallback");
        }
        assert!(is_api_unsupported_or_offline(&AppError::Unauthorized(
            "missing token".into()
        )));
        assert!(!is_api_unsupported_or_offline(&AppError::Api {
            status: 429,
            message: "rate limited".into(),
        }));
        assert!(!is_api_unsupported_or_offline(&AppError::Internal(
            "validation".into()
        )));
    }

    fn make_track_json(idx: usize) -> serde_json::Value {
        serde_json::json!({
            "id": format!("i.track-{idx}"),
            "type": "library-songs",
            "attributes": {
                "name": format!("Track {idx}"),
                "artistName": "Test Artist",
                "albumName": "Test Album",
                "durationInMillis": 180_000
            }
        })
    }

    async fn spawn_mock_server(router: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(async move {
            axum::serve(listener, router).await.expect("serve mock api");
        });
        format!("http://{addr}")
    }

    fn make_test_client(base_url: &str) -> AppleMusicClient {
        let http = reqwest::Client::new();
        let tokens = crate::auth::jwt_extractor::TokenManager::new(http.clone());
        AppleMusicClient::new_with_base_url_and_tokens(
            http,
            tokens,
            base_url,
            "test-dev-token",
            Some("test-user-token".to_string()),
        )
    }

    #[tokio::test]
    async fn library_playlist_loads_250_tracks_across_parallel_pages() {
        use axum::{extract::Query, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new()
            .route(
                "/v1/me/library/playlists/p.big/tracks",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 250usize;
                    let end = (offset + 100).min(total);
                    let data: Vec<Value> = (offset..end).map(make_track_json).collect();
                    let next = if end < total {
                        Some(format!("/v1/me/library/playlists/p.big/tracks?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({ "data": data, "next": next }))
                }),
            )
            .route(
                "/v1/me/library/playlists/p.big",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_track_json).collect();
                    Json(json!({
                        "data": [{
                            "id": "p.big",
                            "type": "library-playlists",
                            "attributes": { "name": "Big 250 Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=100",
                                    "meta": { "total": 250 }
                                }
                            }
                        }]
                    }))
                }),
            );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let pl = get_library_playlist_details(&client, "p.big")
            .await
            .expect("250-track playlist should load");
        let tracks = pl.relationships.get("tracks").expect("tracks rel");
        assert!(tracks.next.is_none(), "tracks.next must be cleared");
        assert_eq!(tracks.data.len(), 250);
        for (i, t) in tracks.data.iter().enumerate() {
            assert_eq!(t.id, format!("i.track-{i}"));
        }
    }

    #[tokio::test]
    async fn library_playlist_handles_underfilled_parallel_page_without_gaps() {
        use axum::{extract::Query, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new()
            .route(
                "/v1/me/library/playlists/p.underfill/tracks",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 260usize;
                    let page_cap = if offset >= 200 { 30 } else { 100 };
                    let end = (offset + page_cap).min(total);
                    let data: Vec<Value> = (offset..end).map(make_track_json).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({ "data": data, "next": next }))
                }),
            )
            .route(
                "/v1/me/library/playlists/p.underfill",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_track_json).collect();
                    Json(json!({
                        "data": [{
                            "id": "p.underfill",
                            "type": "library-playlists",
                            "attributes": { "name": "Underfilled Parallel Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=100",
                                    "meta": { "total": 260 }
                                }
                            }
                        }]
                    }))
                }),
            );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let pl = get_library_playlist_details(&client, "p.underfill")
            .await
            .expect("underfilled parallel playlist should load");
        let tracks = pl.relationships.get("tracks").expect("tracks rel");
        assert!(tracks.next.is_none());
        assert_eq!(tracks.data.len(), 260);
        for (i, t) in tracks.data.iter().enumerate() {
            assert_eq!(t.id, format!("i.track-{i}"));
        }
    }

    #[tokio::test]
    async fn library_playlist_handles_query_only_next_and_400_include_fallback() {
        use axum::{extract::RawQuery, http::StatusCode, routing::get, Json, Router};

        let app = Router::new()
            .route(
                "/v1/me/library/playlists/p.inc400/tracks",
                get(|RawQuery(raw): RawQuery| async move {
                    let qs = raw.unwrap_or_default();
                    if qs.contains("include") {
                        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "bad include" })));
                    }
                    let offset: usize = qs
                        .split('&')
                        .find_map(|p| p.strip_prefix("offset="))
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 150usize;
                    let end = (offset + 40).min(total);
                    let data: Vec<Value> = (offset..end).map(make_track_json).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    (StatusCode::OK, Json(json!({ "data": data, "next": next })))
                }),
            )
            .route(
                "/v1/me/library/playlists/p.inc400",
                get(|| async move {
                    let data: Vec<Value> = (0..40).map(make_track_json).collect();
                    Json(json!({
                        "data": [{
                            "id": "p.inc400",
                            "type": "library-playlists",
                            "attributes": { "name": "400 Include Fallback Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=40"
                                }
                            }
                        }]
                    }))
                }),
            );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let pl = get_library_playlist_details(&client, "p.inc400")
            .await
            .expect("400 include fallback should succeed");
        let tracks = pl.relationships.get("tracks").expect("tracks rel");
        assert!(tracks.next.is_none());
        assert_eq!(tracks.data.len(), 150);
        for (i, t) in tracks.data.iter().enumerate() {
            assert_eq!(t.id, format!("i.track-{i}"));
        }
    }

    #[tokio::test]
    async fn library_playlist_propagates_mid_pagination_error() {
        use axum::{extract::Query, http::StatusCode, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new()
            .route(
                "/v1/me/library/playlists/p.err/tracks",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    if offset >= 200 {
                        return (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({ "error": "upstream boom" })),
                        );
                    }
                    let data: Vec<Value> = (offset..offset + 100).map(make_track_json).collect();
                    (
                        StatusCode::OK,
                        Json(json!({ "data": data, "next": "?offset=200" })),
                    )
                }),
            )
            .route(
                "/v1/me/library/playlists/p.err",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_track_json).collect();
                    Json(json!({
                        "data": [{
                            "id": "p.err",
                            "type": "library-playlists",
                            "attributes": { "name": "Mid Error Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=100",
                                    "meta": { "total": 350 }
                                }
                            }
                        }]
                    }))
                }),
            );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let err = get_library_playlist_details(&client, "p.err")
            .await
            .expect_err("mid-pagination error must not silently truncate");
        match err {
            AppError::Api { status, .. } => assert_eq!(status, 500),
            other => panic!("expected AppError::Api 500, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn library_playlist_handles_under_reported_meta_total() {
        use axum::{extract::Query, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new()
            .route(
                "/v1/me/library/playlists/p.underreport/tracks",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 260usize;
                    let end = (offset + 100).min(total);
                    let data: Vec<Value> = (offset..end).map(make_track_json).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({ "data": data, "next": next }))
                }),
            )
            .route(
                "/v1/me/library/playlists/p.underreport",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_track_json).collect();
                    Json(json!({
                        "data": [{
                            "id": "p.underreport",
                            "type": "library-playlists",
                            "attributes": { "name": "Underreported Total Mix" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=100",
                                    "meta": { "total": 200 }
                                }
                            }
                        }]
                    }))
                }),
            );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let pl = get_library_playlist_details(&client, "p.underreport")
            .await
            .expect("under-reported total playlist should load tail");
        let tracks = pl.relationships.get("tracks").expect("tracks rel");
        assert!(tracks.next.is_none());
        assert_eq!(tracks.data.len(), 260);
    }

    #[tokio::test]
    async fn fetch_all_library_playlists_advances_by_actual_count_past_1900() {
        use axum::{extract::Query, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new().route(
            "/v1/me/library/playlists",
            get(|Query(params): Query<HashMap<String, String>>| async move {
                let offset: usize = params
                    .get("offset")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                let total = 2100usize;
                let end = (offset + 50).min(total);
                let data: Vec<Value> = (offset..end)
                    .map(|idx| {
                        json!({
                            "id": format!("p.list-{idx}"),
                            "type": "library-playlists",
                            "attributes": { "name": format!("Playlist {idx}") }
                        })
                    })
                    .collect();
                let next = if end < total {
                    Some(format!("/v1/me/library/playlists?offset={end}"))
                } else {
                    None
                };
                Json(json!({ "data": data, "next": next }))
            }),
        );

        let base_url = spawn_mock_server(app).await;
        let client = make_test_client(&base_url);
        let playlists = fetch_all_library_playlists(&client)
            .await
            .expect("all 2100 playlists should load");
        assert_eq!(playlists.len(), 2100);
        assert_eq!(playlists[2099].id, "p.list-2099");
    }
}
