use crate::api::client::AppleMusicClient;
use crate::api::library::paginate_playlist_tracks;
use crate::api::models::{
    ApiListResponse, ChartsResponse, Resource, SearchHintsResponse, SearchResponse,
};
use crate::error::{AppError, AppResult};

const DEFAULT_EXTEND: &str = "editorialVideo,editorialArtwork,artistUrl,audioVariants";

pub async fn get_charts(
    client: &AppleMusicClient,
    types: &str,
    limit: u32,
) -> AppResult<ChartsResponse> {
    let sf = client.get_storefront().await;
    let lim = limit.to_string();
    client
        .get_json(
            &format!("/v1/catalog/{sf}/charts"),
            &[
                ("types", types),
                ("limit", &lim),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await
}

pub async fn get_genres(client: &AppleMusicClient) -> AppResult<ApiListResponse> {
    let sf = client.get_storefront().await;
    client
        .get_json(&format!("/v1/catalog/{sf}/genres"), &[("limit", "100")])
        .await
}

pub async fn get_live_radio_stations(client: &AppleMusicClient) -> AppResult<ApiListResponse> {
    let sf = client.get_storefront().await;
    client
        .get_json(
            &format!("/v1/catalog/{sf}/stations"),
            &[
                ("filter[featured]", "apple-music-live-radio"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await
}

pub async fn get_search_hints(
    client: &AppleMusicClient,
    term: &str,
    limit: u32,
) -> AppResult<Vec<String>> {
    let sf = client.get_storefront().await;
    let lim = limit.to_string();
    let resp: SearchHintsResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/search/hints"),
            &[("term", term), ("limit", &lim)],
        )
        .await?;
    Ok(resp.results.terms)
}

pub async fn search_catalog(
    client: &AppleMusicClient,
    term: &str,
    types: &str,
    limit: u32,
) -> AppResult<SearchResponse> {
    let sf = client.get_storefront().await;
    let lim = limit.to_string();
    client
        .get_json(
            &format!("/v1/catalog/{sf}/search"),
            &[
                ("term", term),
                ("types", types),
                ("limit", &lim),
                ("extend", DEFAULT_EXTEND),
                ("with", "topResults"),
            ],
        )
        .await
}

pub async fn get_album_details(client: &AppleMusicClient, id: &str) -> AppResult<Resource> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/albums/{id}"),
            &[
                ("include", "tracks,artists,record-labels"),
                ("include[songs]", "artists,albums"),
                ("views", "other-versions,appears-on,related-albums"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Album '{id}' not found"),
        })
}

pub async fn get_artist_details(client: &AppleMusicClient, id: &str) -> AppResult<Resource> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/artists/{id}"),
            &[
                ("include", "albums,songs,playlists,music-videos"),
                ("views", "top-songs,featured-albums,full-albums,singles,live-albums,compilation-albums,similar-artists,playlists"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Artist '{id}' not found"),
        })
}

pub async fn get_playlist_details(client: &AppleMusicClient, id: &str) -> AppResult<Resource> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/playlists/{id}"),
            &[
                ("include", "tracks,curator"),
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
            message: format!("Playlist '{id}' not found"),
        })?;

    if let Some(tracks_rel) = playlist.relationships.get_mut("tracks") {
        let tracks_path = format!("/v1/catalog/{sf}/playlists/{id}/tracks");
        paginate_playlist_tracks(
            client,
            &tracks_path,
            tracks_rel,
            &[("include[songs]", "artists,albums")],
        )
        .await?;
    }

    Ok(playlist)
}

pub async fn get_song_details(client: &AppleMusicClient, id: &str) -> AppResult<Resource> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/songs/{id}"),
            &[
                ("include", "albums,artists"),
                ("extend", DEFAULT_EXTEND),
            ],
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: format!("Song '{id}' not found"),
        })
}

pub async fn get_song_station(client: &AppleMusicClient, song_id: &str) -> AppResult<Resource> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .post_json(
            &format!("/v1/catalog/{sf}/songs/{song_id}/station"),
            &[("extend", DEFAULT_EXTEND)],
            None,
        )
        .await?;
    resp.data
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Api {
            status: 404,
            message: "Could not create song radio station".into(),
        })
}

pub async fn get_related_songs_for_autoplay(
    client: &AppleMusicClient,
    song_id: &str,
) -> AppResult<Vec<Resource>> {
    let sf = client.get_storefront().await;
    let resp: ApiListResponse = client
        .get_json(
            &format!("/v1/catalog/{sf}/songs/{song_id}"),
            &[("include", "artists"), ("extend", DEFAULT_EXTEND)],
        )
        .await?;

    if let Some(song) = resp.data.into_iter().next() {
        if let Some(artists) = song.relationships.get("artists") {
            if let Some(artist) = artists.data.first() {
                let artist_full = get_artist_details(client, &artist.id).await?;
                if let Some(top_songs) = artist_full.views.get("top-songs") {
                    let tracks: Vec<Resource> = top_songs
                        .data
                        .iter()
                        .filter(|t| t.id != song_id)
                        .take(12)
                        .cloned()
                        .collect();
                    if !tracks.is_empty() {
                        return Ok(tracks);
                    }
                }
            }
        }
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn make_catalog_song(idx: usize) -> Value {
        json!({
            "id": format!("cat-{idx}"),
            "type": "songs",
            "attributes": {
                "name": format!("Catalog Song {idx}"),
                "artistName": "Catalog Artist",
                "albumName": "Catalog Album",
                "durationInMillis": 200_000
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
        AppleMusicClient::new_with_base_url_and_tokens(http, tokens, base_url, "test-dev", None)
    }

    #[tokio::test]
    async fn catalog_playlist_loads_250_tracks_with_400_include_fallback() {
        use axum::{extract::RawQuery, http::StatusCode, routing::get, Json, Router};

        let app = Router::new()
            .route(
                "/v1/catalog/us/playlists/pl.cat250/tracks",
                get(|RawQuery(raw): RawQuery| async move {
                    let qs = raw.unwrap_or_default();
                    if qs.contains("include") {
                        assert!(
                            qs.contains("include%5Bsongs%5D") || qs.contains("include[songs]"),
                            "catalog /tracks must send scoped include[songs], got {qs}"
                        );
                        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "bad include" })));
                    }
                    let offset: usize = qs
                        .split('&')
                        .find_map(|p| p.strip_prefix("offset="))
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 250usize;
                    let end = (offset + 100).min(total);
                    let data: Vec<Value> = (offset..end).map(make_catalog_song).collect();
                    let next = if end < total {
                        Some(format!("?offset={end}"))
                    } else {
                        None
                    };
                    (StatusCode::OK, Json(json!({ "data": data, "next": next })))
                }),
            )
            .route(
                "/v1/catalog/us/playlists/pl.cat250",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_catalog_song).collect();
                    Json(json!({
                        "data": [{
                            "id": "pl.cat250",
                            "type": "playlists",
                            "attributes": { "name": "Catalog 250" },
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
        let pl = get_playlist_details(&client, "pl.cat250")
            .await
            .expect("catalog 250-track playlist should load");
        let tracks = pl.relationships.get("tracks").expect("tracks rel");
        assert!(tracks.next.is_none());
        assert_eq!(tracks.data.len(), 250);
        assert_eq!(tracks.data[249].id, "cat-249");
    }

    #[tokio::test]
    async fn catalog_playlist_handles_small_pages_and_error_propagation() {
        use axum::{extract::Query, http::StatusCode, routing::get, Json, Router};
        use std::collections::HashMap;

        let app = Router::new()
            .route(
                "/v1/catalog/us/playlists/pl.small/tracks",
                get(|Query(params): Query<HashMap<String, String>>| async move {
                    let offset: usize = params
                        .get("offset")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let total = 135usize;
                    let end = (offset + 45).min(total);
                    let data: Vec<Value> = (offset..end).map(make_catalog_song).collect();
                    let next = if end < total {
                        Some(format!("/v1/catalog/us/playlists/pl.small/tracks?offset={end}"))
                    } else {
                        None
                    };
                    Json(json!({ "data": data, "next": next }))
                }),
            )
            .route(
                "/v1/catalog/us/playlists/pl.small",
                get(|| async move {
                    let data: Vec<Value> = (0..45).map(make_catalog_song).collect();
                    Json(json!({
                        "data": [{
                            "id": "pl.small",
                            "type": "playlists",
                            "attributes": { "name": "Catalog Small Pages" },
                            "relationships": {
                                "tracks": {
                                    "data": data,
                                    "next": "?offset=45",
                                    "meta": { "total": 135 }
                                }
                            }
                        }]
                    }))
                }),
            )
            .route(
                "/v1/catalog/us/playlists/pl.fail/tracks",
                get(|| async move {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": "server error" })),
                    )
                }),
            )
            .route(
                "/v1/catalog/us/playlists/pl.fail",
                get(|| async move {
                    let data: Vec<Value> = (0..100).map(make_catalog_song).collect();
                    Json(json!({
                        "data": [{
                            "id": "pl.fail",
                            "type": "playlists",
                            "attributes": { "name": "Catalog Failing Page" },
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
        let pl = get_playlist_details(&client, "pl.small")
            .await
            .expect("small page catalog playlist should load");
        assert_eq!(pl.relationships["tracks"].data.len(), 135);

        let err = get_playlist_details(&client, "pl.fail")
            .await
            .expect_err("mid-pagination catalog failure must propagate");
        match err {
            AppError::Api { status, .. } => assert_eq!(status, 500),
            other => panic!("expected AppError::Api 500, got {other:?}"),
        }
    }
}
