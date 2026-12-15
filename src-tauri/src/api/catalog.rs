use crate::api::client::AppleMusicClient;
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
                    let storefront = sf.clone();
                    let pid = id.to_string();
                    set.spawn(async move {
                        let off_str = offset.to_string();
                        let page: ApiListResponse = c
                            .get_json(
                                &format!("/v1/catalog/{storefront}/playlists/{pid}/tracks"),
                                &[
                                    ("offset", &off_str),
                                    ("limit", "100"),
                                    ("include", "artists,albums"),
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
                    .get_json(&next_url, &[("include", "artists,albums")])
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
