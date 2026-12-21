use crate::api::catalog;
use crate::api::client::AppleMusicClient;
use crate::api::library;
use crate::cache::db::CacheDb;
use crate::error::AppResult;
use crate::models::LibrarySyncStats;

pub async fn sync_library(api: &AppleMusicClient, db: &CacheDb) -> AppResult<LibrarySyncStats> {
    let (tracks_res, albums_res, artists_res, playlists_res, videos_res) = tokio::join!(
        library::fetch_all_library_songs(api),
        library::fetch_library_page(api, "albums", 0, 100),
        library::fetch_library_page(api, "artists", 0, 100),
        library::fetch_all_library_playlists(api),
        library::fetch_library_page(api, "music-videos", 0, 100)
    );

    let tracks = tracks_res?;
    let track_count = db.upsert_library_tracks(&tracks)?;

    let albums = albums_res.map(|r| r.data).unwrap_or_default();
    let artists = artists_res.map(|r| r.data).unwrap_or_default();
    let videos = videos_res.map(|r| r.data).unwrap_or_default();

    db.save_library_resources("albums", &albums)?;
    db.save_library_resources("artists", &artists)?;
    if let Ok(all_playlists) = playlists_res {
        db.replace_synced_playlists(&all_playlists)?;
    }
    db.save_library_resources("music-videos", &videos)?;

    let merged_playlists = db.get_merged_library_playlists()?;

    Ok(LibrarySyncStats {
        tracks: track_count,
        albums: albums.len(),
        artists: artists.len(),
        playlists: merged_playlists.len(),
    })
}

pub async fn get_artist_details_resolved(
    api: &AppleMusicClient,
    id: &str,
    is_library: bool,
) -> AppResult<crate::models::Resource> {
    if is_library || id.starts_with("r.") {
        let lib_artist = library::get_library_artist_details(api, id).await?;
        if let Some(catalog_id) = lib_artist
            .relationships
            .get("catalog")
            .and_then(|rel| rel.data.first())
            .map(|res| res.id.as_str())
            .filter(|cid| !cid.trim().is_empty())
        {
            if let Ok(catalog_artist) = catalog::get_artist_details(api, catalog_id).await {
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
            if let Ok(search) = catalog::search_catalog(api, name, "artists", 5).await {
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
                        if let Ok(catalog_artist) = catalog::get_artist_details(api, &hit.id).await
                        {
                            return Ok(catalog_artist);
                        }
                    }
                }
            }
        }

        Ok(lib_artist)
    } else {
        catalog::get_artist_details(api, id).await
    }
}
