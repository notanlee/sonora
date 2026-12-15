use crate::api::client::AppleMusicClient;
use crate::api::models::{ApiListResponse, Resource, SearchResponse};
use crate::error::{AppError, AppResult};
use serde_json::{json, Value};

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
        if page.next.is_none() || count == 0 || offset >= 15000 {
            break;
        }
        offset += limit;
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
        if page.next.is_none() || count == 0 || offset >= 1900 {
            break;
        }
        offset += limit;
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
        let mut next_opt = tracks_rel.next.take();
        let total = tracks_rel
            .meta
            .get("total")
            .and_then(|v| v.as_u64())
            .map(|v| (v as usize).min(5000));
        let loaded = tracks_rel.data.len();

        if let Some(max_total) = total.filter(|&t| t > loaded && next_opt.is_some()) {
            let offsets: Vec<usize> = (loaded..max_total).step_by(100).collect();
            let mut fetched_batches: Vec<(usize, Vec<Resource>)> = Vec::with_capacity(offsets.len());

            for chunk in offsets.chunks(6) {
                let mut set = tokio::task::JoinSet::new();
                for &offset in chunk {
                    let c = client.clone();
                    let pid = id.to_string();
                    set.spawn(async move {
                        let off_str = offset.to_string();
                        let page: ApiListResponse = c
                            .get_json(
                                &format!("/v1/me/library/playlists/{pid}/tracks"),
                                &[
                                    ("offset", &off_str),
                                    ("limit", "100"),
                                    ("include", "catalog,artists,albums"),
                                ],
                            )
                            .await?;
                        Ok::<_, AppError>((offset, page.data))
                    });
                }

                while let Some(joined) = set.join_next().await {
                    if let Ok(Ok(batch)) = joined {
                        if !batch.1.is_empty() {
                            fetched_batches.push(batch);
                        }
                    }
                }
            }

            fetched_batches.sort_by_key(|(offset, _)| *offset);
            for (_, batch) in fetched_batches {
                tracks_rel.data.extend(batch);
            }
        } else {
            let mut pages = 0u32;
            while let Some(next_url) = next_opt {
                if pages >= 50 || next_url.trim().is_empty() {
                    break;
                }
                pages += 1;
                let page: ApiListResponse = client
                    .get_json(&next_url, &[("include", "catalog,artists,albums")])
                    .await?;
                if page.data.is_empty() {
                    break;
                }
                tracks_rel.data.extend(page.data);
                next_opt = page.next;
            }
        }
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
}
