use crate::api::models::{AppSettings, CachedTrack, Relationship, Resource};
use crate::error::{AppError, AppResult};
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_ARTWORK_DATA_URL_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistCustomization {
    pub playlist_id: String,
    pub is_local_only: bool,
    pub is_deleted: bool,
    pub custom_name: Option<String>,
    pub custom_description: Option<String>,
    pub custom_artwork_data_url: Option<String>,
    pub tracks_override_json: Option<String>,
    pub updated_at: i64,
}

pub fn validate_artwork_data_url(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(input) = raw else {
        return Ok(None);
    };
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::Internal(
            "Invalid artwork data URL: empty value".into(),
        ));
    }
    if trimmed.len() > MAX_ARTWORK_DATA_URL_BYTES {
        return Err(AppError::Internal(
            "Custom artwork exceeds 2 MB size limit".into(),
        ));
    }

    let (header, b64) = trimmed.split_once(',').ok_or_else(|| {
        AppError::Internal("Invalid artwork data URL: missing base64 delimiter".into())
    })?;

    let header_lower = header.to_ascii_lowercase();
    let allowed = matches!(
        header_lower.as_str(),
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/jpg;base64"
            | "data:image/webp;base64"
            | "data:image/gif;base64"
    );
    if !allowed {
        return Err(AppError::Internal(
            "Unsupported artwork format; allowed types are PNG, JPEG, WEBP, and GIF".into(),
        ));
    }

    if b64.is_empty() {
        return Err(AppError::Internal(
            "Invalid artwork data URL: empty payload".into(),
        ));
    }

    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|_| AppError::Internal("Invalid artwork data URL: invalid base64".into()))?;
    if decoded.is_empty() || decoded.len() > MAX_ARTWORK_DATA_URL_BYTES {
        return Err(AppError::Internal(
            "Custom artwork exceeds 2 MB size limit".into(),
        ));
    }

    Ok(Some(trimmed.to_string()))
}

pub struct CacheDb {
    conn: Mutex<Connection>,
}

impl CacheDb {
    pub fn open_default() -> AppResult<Self> {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("Sonora");
        std::fs::create_dir_all(&dir)?;
        Self::open_path(&dir.join("sonora.db"))
    }

    pub fn open_path(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            CREATE TABLE IF NOT EXISTS library_tracks (
                id TEXT PRIMARY KEY,
                catalog_id TEXT,
                name TEXT NOT NULL,
                artist_name TEXT NOT NULL,
                album_name TEXT NOT NULL,
                album_id TEXT,
                artist_id TEXT,
                genre TEXT,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                track_number INTEGER,
                artwork_url TEXT,
                is_explicit INTEGER NOT NULL DEFAULT 0,
                audio_variants_json TEXT NOT NULL DEFAULT '[]',
                play_params_json TEXT,
                date_added TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_tracks_name ON library_tracks(name);
            CREATE INDEX IF NOT EXISTS idx_tracks_artist ON library_tracks(artist_name);
            CREATE TABLE IF NOT EXISTS library_resources (
                kind TEXT NOT NULL,
                id TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (kind, id)
            );
            CREATE TABLE IF NOT EXISTS recent_searches (
                term TEXT PRIMARY KEY,
                searched_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS kv_store (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS playlist_customizations (
                playlist_id TEXT PRIMARY KEY,
                is_local_only INTEGER NOT NULL DEFAULT 0,
                is_deleted INTEGER NOT NULL DEFAULT 0,
                custom_name TEXT,
                custom_description TEXT,
                custom_artwork_data_url TEXT,
                tracks_override_json TEXT,
                updated_at INTEGER NOT NULL
            );
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> AppResult<Self> {
        Self::open_path(Path::new(":memory:"))
    }

    pub fn upsert_library_tracks(&self, resources: &[Resource]) -> AppResult<usize> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let mut count = 0usize;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO library_tracks (
                    id, catalog_id, name, artist_name, album_name, album_id, artist_id, genre,
                    duration_ms, track_number, artwork_url, is_explicit, audio_variants_json,
                    play_params_json, date_added
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                ON CONFLICT(id) DO UPDATE SET
                    catalog_id = excluded.catalog_id,
                    name = excluded.name,
                    artist_name = excluded.artist_name,
                    album_name = excluded.album_name,
                    album_id = excluded.album_id,
                    artist_id = excluded.artist_id,
                    genre = excluded.genre,
                    duration_ms = excluded.duration_ms,
                    track_number = excluded.track_number,
                    artwork_url = excluded.artwork_url,
                    is_explicit = excluded.is_explicit,
                    audio_variants_json = excluded.audio_variants_json,
                    play_params_json = excluded.play_params_json,
                    date_added = excluded.date_added",
            )?;

            for r in resources {
                let attrs = &r.attributes;
                let name = attrs
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Track");
                let artist = attrs
                    .get("artistName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Artist");
                let album = attrs
                    .get("albumName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown Album");
                let genre = attrs
                    .get("genreNames")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let duration_ms = attrs
                    .get("durationInMillis")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let track_number = attrs
                    .get("trackNumber")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as u32);
                let artwork_url = attrs
                    .get("artwork")
                    .and_then(|a| a.get("url"))
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string());
                let is_explicit = attrs
                    .get("contentRating")
                    .and_then(|v| v.as_str())
                    .map(|s| s == "explicit")
                    .unwrap_or(false);
                let audio_variants_json = attrs
                    .get("audioTraits")
                    .or_else(|| attrs.get("audioVariants"))
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "[]".into());
                let play_params = attrs.get("playParams");
                let play_params_json = play_params.map(|v| v.to_string());
                let catalog_id = play_params
                    .and_then(|p| p.get("catalogId"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let date_added = attrs
                    .get("dateAdded")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                let album_id = r
                    .relationships
                    .get("albums")
                    .and_then(|rel| rel.data.first())
                    .map(|d| d.id.clone());
                let artist_id = r
                    .relationships
                    .get("artists")
                    .and_then(|rel| rel.data.first())
                    .map(|d| d.id.clone());

                stmt.execute(params![
                    r.id,
                    catalog_id,
                    name,
                    artist,
                    album,
                    album_id,
                    artist_id,
                    genre,
                    duration_ms as i64,
                    track_number,
                    artwork_url,
                    if is_explicit { 1 } else { 0 },
                    audio_variants_json,
                    play_params_json,
                    date_added
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn get_all_library_tracks(&self) -> AppResult<Vec<CachedTrack>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, catalog_id, name, artist_name, album_name, album_id, artist_id, genre,
                    duration_ms, track_number, artwork_url, is_explicit, audio_variants_json,
                    play_params_json, date_added
             FROM library_tracks
             ORDER BY COALESCE(date_added, '') DESC, name ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let variants_str: String = row.get(12)?;
            let audio_variants: Vec<String> =
                serde_json::from_str(&variants_str).unwrap_or_default();
            Ok(CachedTrack {
                id: row.get(0)?,
                catalog_id: row.get(1)?,
                name: row.get(2)?,
                artist_name: row.get(3)?,
                album_name: row.get(4)?,
                album_id: row.get(5)?,
                artist_id: row.get(6)?,
                genre: row.get(7)?,
                duration_ms: row.get::<_, i64>(8)? as u64,
                track_number: row.get(9)?,
                artwork_url: row.get(10)?,
                is_explicit: row.get::<_, i64>(11)? != 0,
                audio_variants,
                play_params_json: row.get(13)?,
                date_added: row.get(14)?,
            })
        })?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn search_cached_tracks(&self, query: &str, limit: usize) -> AppResult<Vec<CachedTrack>> {
        let q = query.trim().to_lowercase();
        let all = self.get_all_library_tracks()?;
        if q.is_empty() {
            return Ok(all.into_iter().take(limit).collect());
        }

        let tokens: Vec<&str> = q.split_whitespace().collect();
        let mut scored: Vec<(i32, CachedTrack)> = all
            .into_iter()
            .filter_map(|track| {
                let name_l = track.name.to_lowercase();
                let artist_l = track.artist_name.to_lowercase();
                let album_l = track.album_name.to_lowercase();
                let genre_l = track.genre.as_deref().unwrap_or("").to_lowercase();

                let mut score = 0i32;
                for tok in &tokens {
                    let mut matched = false;
                    if name_l.starts_with(tok) {
                        score += 12;
                        matched = true;
                    } else if name_l.contains(tok) {
                        score += 8;
                        matched = true;
                    }
                    if artist_l.starts_with(tok) {
                        score += 9;
                        matched = true;
                    } else if artist_l.contains(tok) {
                        score += 6;
                        matched = true;
                    }
                    if album_l.contains(tok) {
                        score += 4;
                        matched = true;
                    }
                    if genre_l.contains(tok) {
                        score += 2;
                        matched = true;
                    }
                    if !matched {
                        return None;
                    }
                }
                Some((score, track))
            })
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(scored.into_iter().take(limit).map(|(_, t)| t).collect())
    }

    pub fn save_library_resources(&self, kind: &str, items: &[Resource]) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let now = chrono::Utc::now().timestamp();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO library_resources (kind, id, payload_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(kind, id) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    updated_at = excluded.updated_at",
            )?;
            for item in items {
                let json_str = serde_json::to_string(item)?;
                stmt.execute(params![kind, item.id, json_str, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_library_resources(&self, kind: &str) -> AppResult<Vec<Resource>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT payload_json FROM library_resources WHERE kind = ?1 ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map(params![kind], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            let s = r?;
            if let Ok(res) = serde_json::from_str::<Resource>(&s) {
                out.push(res);
            }
        }
        Ok(out)
    }

    pub fn upsert_library_resource(&self, kind: &str, item: &Resource) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = chrono::Utc::now().timestamp();
        let json_str = serde_json::to_string(item)?;
        conn.execute(
            "INSERT INTO library_resources (kind, id, payload_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(kind, id) DO UPDATE SET
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at",
            params![kind, item.id, json_str, now],
        )?;
        Ok(())
    }

    pub fn get_library_resource(&self, kind: &str, id: &str) -> AppResult<Option<Resource>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let payload: Option<String> = conn
            .query_row(
                "SELECT payload_json FROM library_resources WHERE kind = ?1 AND id = ?2",
                params![kind, id],
                |row| row.get(0),
            )
            .optional()?;
        match payload {
            Some(s) => Ok(serde_json::from_str::<Resource>(&s).ok()),
            None => Ok(None),
        }
    }

    pub fn delete_library_resource(&self, kind: &str, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute(
            "DELETE FROM library_resources WHERE kind = ?1 AND id = ?2",
            params![kind, id],
        )?;
        Ok(())
    }

    pub fn replace_synced_playlists(&self, apple_playlists: &[Resource]) -> AppResult<()> {
        let mut conn = self.conn.lock().expect("db mutex poisoned");
        let tx = conn.transaction()?;
        let now = chrono::Utc::now().timestamp();

        let mut existing_map: HashMap<String, Resource> = HashMap::new();
        {
            let mut stmt = tx.prepare(
                "SELECT id, payload_json FROM library_resources WHERE kind = 'playlists'",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (id, json_str) = r?;
                if let Ok(res) = serde_json::from_str::<Resource>(&json_str) {
                    existing_map.insert(id, res);
                }
            }
        }

        let mut custom_flags: HashMap<String, (bool, bool)> = HashMap::new();
        {
            let mut stmt = tx.prepare(
                "SELECT playlist_id, is_local_only, is_deleted FROM playlist_customizations",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)? != 0,
                    row.get::<_, i64>(2)? != 0,
                ))
            })?;
            for r in rows {
                let (id, is_local, is_deleted) = r?;
                custom_flags.insert(id, (is_local, is_deleted));
            }
        }

        let incoming_ids: HashSet<&str> = apple_playlists.iter().map(|p| p.id.as_str()).collect();

        // Remove stale non-local playlists that no longer exist on Apple (or were locally deleted)
        let stale_ids: Vec<String> = existing_map
            .keys()
            .filter(|id| {
                let (is_local, is_deleted) = custom_flags
                    .get(*id)
                    .copied()
                    .unwrap_or((id.starts_with("local-pl-"), false));
                if is_deleted {
                    return true;
                }
                if is_local || id.starts_with("local-pl-") {
                    return false;
                }
                !incoming_ids.contains(id.as_str())
            })
            .cloned()
            .collect();

        if !stale_ids.is_empty() {
            let mut del_stmt = tx.prepare(
                "DELETE FROM library_resources WHERE kind = 'playlists' AND id = ?1",
            )?;
            for id in stale_ids {
                del_stmt.execute(params![id])?;
            }
        }

        {
            let mut upsert_stmt = tx.prepare(
                "INSERT INTO library_resources (kind, id, payload_json, updated_at)
                 VALUES ('playlists', ?1, ?2, ?3)
                 ON CONFLICT(kind, id) DO UPDATE SET
                    payload_json = excluded.payload_json,
                    updated_at = excluded.updated_at",
            )?;

            for incoming in apple_playlists {
                let is_deleted = custom_flags
                    .get(&incoming.id)
                    .map(|(_, d)| *d)
                    .unwrap_or(false);
                if is_deleted {
                    continue;
                }

                let mut merged = incoming.clone();
                if !merged.relationships.contains_key("tracks") {
                    if let Some(prev) = existing_map.get(&merged.id) {
                        if let Some(prev_tracks) = prev.relationships.get("tracks") {
                            merged
                                .relationships
                                .insert("tracks".into(), prev_tracks.clone());
                        }
                    }
                }

                let json_str = serde_json::to_string(&merged)?;
                upsert_stmt.execute(params![merged.id, json_str, now])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn get_playlist_customization(
        &self,
        playlist_id: &str,
    ) -> AppResult<Option<PlaylistCustomization>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        Self::get_playlist_customization_with_conn(&conn, playlist_id)
    }

    fn get_playlist_customization_with_conn(
        conn: &Connection,
        playlist_id: &str,
    ) -> AppResult<Option<PlaylistCustomization>> {
        let row = conn
            .query_row(
                "SELECT playlist_id, is_local_only, is_deleted, custom_name, custom_description,
                        custom_artwork_data_url, tracks_override_json, updated_at
                 FROM playlist_customizations
                 WHERE playlist_id = ?1",
                params![playlist_id],
                |r| {
                    Ok(PlaylistCustomization {
                        playlist_id: r.get(0)?,
                        is_local_only: r.get::<_, i64>(1)? != 0,
                        is_deleted: r.get::<_, i64>(2)? != 0,
                        custom_name: r.get(3)?,
                        custom_description: r.get(4)?,
                        custom_artwork_data_url: r.get(5)?,
                        tracks_override_json: r.get(6)?,
                        updated_at: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn upsert_playlist_customization(&self, custom: &PlaylistCustomization) -> AppResult<()> {
        let validated_artwork =
            validate_artwork_data_url(custom.custom_artwork_data_url.as_deref())?;
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = if custom.updated_at > 0 {
            custom.updated_at
        } else {
            chrono::Utc::now().timestamp()
        };
        conn.execute(
            "INSERT INTO playlist_customizations (
                playlist_id, is_local_only, is_deleted, custom_name, custom_description,
                custom_artwork_data_url, tracks_override_json, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(playlist_id) DO UPDATE SET
                is_local_only = excluded.is_local_only,
                is_deleted = excluded.is_deleted,
                custom_name = excluded.custom_name,
                custom_description = excluded.custom_description,
                custom_artwork_data_url = excluded.custom_artwork_data_url,
                tracks_override_json = excluded.tracks_override_json,
                updated_at = excluded.updated_at",
            params![
                custom.playlist_id,
                if custom.is_local_only { 1 } else { 0 },
                if custom.is_deleted { 1 } else { 0 },
                custom.custom_name,
                custom.custom_description,
                validated_artwork,
                custom.tracks_override_json,
                now
            ],
        )?;
        Ok(())
    }

    pub fn clear_playlist_metadata_override(&self, playlist_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "UPDATE playlist_customizations
             SET custom_name = NULL, custom_description = NULL, updated_at = ?2
             WHERE playlist_id = ?1",
            params![playlist_id, now],
        )?;
        conn.execute(
            "DELETE FROM playlist_customizations
             WHERE playlist_id = ?1
               AND is_local_only = 0
               AND is_deleted = 0
               AND custom_name IS NULL
               AND custom_description IS NULL
               AND custom_artwork_data_url IS NULL
               AND tracks_override_json IS NULL",
            params![playlist_id],
        )?;
        Ok(())
    }

    pub fn clear_playlist_tracks_override(&self, playlist_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "UPDATE playlist_customizations
             SET tracks_override_json = NULL, updated_at = ?2
             WHERE playlist_id = ?1",
            params![playlist_id, now],
        )?;
        conn.execute(
            "DELETE FROM playlist_customizations
             WHERE playlist_id = ?1
               AND is_local_only = 0
               AND is_deleted = 0
               AND custom_name IS NULL
               AND custom_description IS NULL
               AND custom_artwork_data_url IS NULL
               AND tracks_override_json IS NULL",
            params![playlist_id],
        )?;
        Ok(())
    }

    pub fn clear_playlist_cloud_overrides(&self, playlist_id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "UPDATE playlist_customizations
             SET custom_name = NULL, custom_description = NULL, tracks_override_json = NULL, updated_at = ?2
             WHERE playlist_id = ?1",
            params![playlist_id, now],
        )?;
        conn.execute(
            "DELETE FROM playlist_customizations
             WHERE playlist_id = ?1
               AND is_local_only = 0
               AND is_deleted = 0
               AND custom_artwork_data_url IS NULL",
            params![playlist_id],
        )?;
        Ok(())
    }

    pub fn apply_playlist_overlays(&self, resource: Resource) -> AppResult<Option<Resource>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let cust = Self::get_playlist_customization_with_conn(&conn, &resource.id)?;
        Ok(Self::apply_customization_to_resource(resource, cust.as_ref()))
    }

    fn apply_customization_to_resource(
        mut resource: Resource,
        cust: Option<&PlaylistCustomization>,
    ) -> Option<Resource> {
        let is_local_prefix = resource.id.starts_with("local-pl-");
        if let Some(c) = cust {
            if c.is_deleted {
                return None;
            }
            if let Some(ref name) = c.custom_name {
                resource.attributes.insert("name".into(), json!(name));
            }
            if let Some(ref desc) = c.custom_description {
                resource.attributes.insert(
                    "description".into(),
                    json!({
                        "standard": desc,
                        "short": desc
                    }),
                );
            }
            if let Some(ref art_url) = c.custom_artwork_data_url {
                if let Some(Value::Object(map)) = resource.attributes.get_mut("artwork") {
                    map.insert("url".into(), json!(art_url));
                } else {
                    resource
                        .attributes
                        .insert("artwork".into(), json!({ "url": art_url }));
                }
            }
            if let Some(ref tracks_json) = c.tracks_override_json {
                if let Ok(tracks) = serde_json::from_str::<Vec<Resource>>(tracks_json) {
                    resource.relationships.insert(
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
            }

            let is_local_only = c.is_local_only || is_local_prefix;
            let has_local_changes = c.custom_name.is_some()
                || c.custom_description.is_some()
                || c.custom_artwork_data_url.is_some()
                || c.tracks_override_json.is_some();

            if is_local_only {
                resource.meta.insert("isLocalOnly".into(), json!(true));
            }
            if has_local_changes {
                resource.meta.insert("hasLocalChanges".into(), json!(true));
            }
        } else if is_local_prefix {
            resource.meta.insert("isLocalOnly".into(), json!(true));
        }

        Some(resource)
    }

    pub fn get_merged_library_playlists(&self) -> AppResult<Vec<Resource>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut cust_map: HashMap<String, PlaylistCustomization> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT playlist_id, is_local_only, is_deleted, custom_name, custom_description,
                        custom_artwork_data_url, tracks_override_json, updated_at
                 FROM playlist_customizations",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(PlaylistCustomization {
                    playlist_id: r.get(0)?,
                    is_local_only: r.get::<_, i64>(1)? != 0,
                    is_deleted: r.get::<_, i64>(2)? != 0,
                    custom_name: r.get(3)?,
                    custom_description: r.get(4)?,
                    custom_artwork_data_url: r.get(5)?,
                    tracks_override_json: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            })?;
            for r in rows {
                let c = r?;
                cust_map.insert(c.playlist_id.clone(), c);
            }
        }

        let mut stmt = conn.prepare(
            "SELECT payload_json FROM library_resources WHERE kind = 'playlists' ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            let s = r?;
            if let Ok(res) = serde_json::from_str::<Resource>(&s) {
                let cust = cust_map.get(&res.id);
                if let Some(merged) = Self::apply_customization_to_resource(res, cust) {
                    out.push(merged);
                }
            }
        }
        Ok(out)
    }

    pub fn clear_library_cache(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute_batch("DELETE FROM library_tracks; DELETE FROM library_resources;")?;
        Ok(())
    }

    pub fn add_recent_search(&self, term: &str) -> AppResult<()> {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().expect("db mutex poisoned");
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "INSERT INTO recent_searches (term, searched_at) VALUES (?1, ?2)
             ON CONFLICT(term) DO UPDATE SET searched_at = excluded.searched_at",
            params![trimmed, now],
        )?;
        conn.execute(
            "DELETE FROM recent_searches WHERE term NOT IN (
                SELECT term FROM recent_searches ORDER BY searched_at DESC LIMIT 20
            )",
            [],
        )?;
        Ok(())
    }

    pub fn get_recent_searches(&self) -> AppResult<Vec<String>> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let mut stmt = conn.prepare(
            "SELECT term FROM recent_searches ORDER BY searched_at DESC LIMIT 20",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn clear_recent_searches(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        conn.execute("DELETE FROM recent_searches", [])?;
        Ok(())
    }

    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM kv_store WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .ok();
        match val {
            Some(s) => Ok(serde_json::from_str(&s).unwrap_or_default()),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let conn = self.conn.lock().expect("db mutex poisoned");
        let json_str = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO kv_store (key, value) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json_str],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    fn mock_song(id: &str, name: &str, artist: &str, album: &str) -> Resource {
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!(name));
        attrs.insert("artistName".into(), json!(artist));
        attrs.insert("albumName".into(), json!(album));
        attrs.insert("durationInMillis".into(), json!(215_000));
        Resource {
            id: id.into(),
            resource_type: "library-songs".into(),
            href: None,
            attributes: attrs,
            relationships: HashMap::new(),
            views: HashMap::new(),
            meta: HashMap::new(),
        }
    }

    #[test]
    fn upserts_and_fuzzy_searches_cached_tracks() {
        let db = CacheDb::open_in_memory().expect("in-memory sqlite");
        let songs = vec![
            mock_song("1", "Midnight City", "M83", "Hurry Up, We're Dreaming"),
            mock_song("2", "Starboy", "The Weeknd", "Starboy"),
            mock_song("3", "Midnight Rain", "Taylor Swift", "Midnights"),
        ];
        let count = db.upsert_library_tracks(&songs).expect("upsert succeeds");
        assert_eq!(count, 3);

        let hits = db
            .search_cached_tracks("midnight m83", 10)
            .expect("search succeeds");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "Midnight City");

        let multi = db
            .search_cached_tracks("midnight", 10)
            .expect("multi search");
        assert_eq!(multi.len(), 2);
    }

    fn mock_playlist(id: &str, name: &str, tracks: Option<Vec<Resource>>) -> Resource {
        let mut attrs = HashMap::new();
        attrs.insert("name".into(), json!(name));
        attrs.insert(
            "artwork".into(),
            json!({ "url": "https://is1-ssl.mzstatic.com/image/thumb/pl/{w}x{h}bb.jpg" }),
        );
        let mut relationships = HashMap::new();
        if let Some(t) = tracks {
            relationships.insert(
                "tracks".into(),
                Relationship {
                    href: None,
                    next: None,
                    data: t,
                    attributes: HashMap::new(),
                    meta: HashMap::new(),
                },
            );
        }
        Resource {
            id: id.into(),
            resource_type: "library-playlists".into(),
            href: None,
            attributes: attrs,
            relationships,
            views: HashMap::new(),
            meta: HashMap::new(),
        }
    }

    #[test]
    fn validates_artwork_data_urls() {
        assert_eq!(validate_artwork_data_url(None).unwrap(), None);

        let png_b64 = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nfake");
        let valid_png = format!("data:image/png;base64,{png_b64}");
        assert_eq!(
            validate_artwork_data_url(Some(&valid_png)).unwrap().as_deref(),
            Some(valid_png.as_str())
        );

        let valid_webp = format!("data:image/webp;base64,{png_b64}");
        assert!(validate_artwork_data_url(Some(&valid_webp)).is_ok());

        let svg = format!("data:image/svg+xml;base64,{png_b64}");
        assert!(validate_artwork_data_url(Some(&svg)).is_err());

        assert!(validate_artwork_data_url(Some("https://example.com/a.png")).is_err());
        assert!(validate_artwork_data_url(Some("data:image/png;base64,!!!invalid!!!")).is_err());
        assert!(validate_artwork_data_url(Some("")).is_err());

        let huge_b64 =
            base64::engine::general_purpose::STANDARD.encode(vec![0u8; MAX_ARTWORK_DATA_URL_BYTES]);
        let too_big = format!("data:image/jpeg;base64,{huge_b64}");
        assert!(validate_artwork_data_url(Some(&too_big)).is_err());
    }

    #[test]
    fn playlist_customizations_sync_merge_and_reopen_persist() {
        let temp_dir = std::env::temp_dir().join(format!("sonora_db_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("sonora_test.db");

        let song1 = mock_song("101", "Track One", "Artist A", "Album A");
        let song2 = mock_song("102", "Track Two", "Artist B", "Album B");
        let png_b64 = base64::engine::general_purpose::STANDARD.encode(b"fake-png-bytes");
        let art_data_url = format!("data:image/png;base64,{png_b64}");

        {
            let db = CacheDb::open_path(&db_path).expect("open temp db");

            // 1. Seed two Apple playlists (one with cached tracks, one to delete) and one stale playlist
            let apple_p1 = mock_playlist("p.apple1", "Apple Chill", Some(vec![song1.clone()]));
            let apple_p2 = mock_playlist("p.apple2", "To Delete", None);
            let apple_stale = mock_playlist("p.stale", "Removed On Apple", None);
            db.save_library_resources("playlists", &[apple_p1, apple_p2, apple_stale])
                .unwrap();

            // 2. Create a local-only playlist with custom artwork and tracks
            let local_pl = mock_playlist("local-pl-1", "Local Mix", Some(vec![song2.clone()]));
            db.upsert_library_resource("playlists", &local_pl).unwrap();
            db.upsert_playlist_customization(&PlaylistCustomization {
                playlist_id: "local-pl-1".into(),
                is_local_only: true,
                is_deleted: false,
                custom_name: None,
                custom_description: Some("My local vibes".into()),
                custom_artwork_data_url: Some(art_data_url.clone()),
                tracks_override_json: Some(serde_json::to_string(&vec![song2.clone()]).unwrap()),
                updated_at: 1000,
            })
            .unwrap();

            // 3. Customize p.apple1 metadata + artwork + tracks override
            db.upsert_playlist_customization(&PlaylistCustomization {
                playlist_id: "p.apple1".into(),
                is_local_only: false,
                is_deleted: false,
                custom_name: Some("Apple Chill (Renamed)".into()),
                custom_description: Some("Custom desc".into()),
                custom_artwork_data_url: Some(art_data_url.clone()),
                tracks_override_json: Some(
                    serde_json::to_string(&vec![song2.clone(), song1.clone()]).unwrap(),
                ),
                updated_at: 1001,
            })
            .unwrap();

            // 4. Mark p.apple2 as deleted (tombstone)
            db.delete_library_resource("playlists", "p.apple2").unwrap();
            db.upsert_playlist_customization(&PlaylistCustomization {
                playlist_id: "p.apple2".into(),
                is_local_only: false,
                is_deleted: true,
                ..Default::default()
            })
            .unwrap();

            // 5. Simulate Apple sync returning summary playlists (without tracks!) including p.apple1 and p.apple2, omitting p.stale
            let summary_p1 = mock_playlist("p.apple1", "Apple Chill", None);
            let summary_p2 = mock_playlist("p.apple2", "To Delete", None);
            db.replace_synced_playlists(&[summary_p1, summary_p2]).unwrap();

            // Verify p.stale was removed, p.apple2 stays hidden, local-pl-1 survived, and p.apple1 base kept tracks
            let raw_playlists = db.load_library_resources("playlists").unwrap();
            let raw_ids: Vec<&str> = raw_playlists.iter().map(|p| p.id.as_str()).collect();
            assert!(raw_ids.contains(&"p.apple1"));
            assert!(raw_ids.contains(&"local-pl-1"));
            assert!(!raw_ids.contains(&"p.stale"));
            assert!(!raw_ids.contains(&"p.apple2"));

            let raw_p1 = db
                .get_library_resource("playlists", "p.apple1")
                .unwrap()
                .unwrap();
            assert_eq!(
                raw_p1
                    .relationships
                    .get("tracks")
                    .map(|t| t.data.len()),
                Some(1),
                "summary sync without tracks must preserve previously cached relationships.tracks"
            );
        }

        // 6. Reopen DB from disk and verify persistence + overlays + clearing overrides
        {
            let db = CacheDb::open_path(&db_path).expect("reopen db");
            let merged = db.get_merged_library_playlists().unwrap();
            assert_eq!(merged.len(), 2);

            let p1 = merged.iter().find(|p| p.id == "p.apple1").unwrap();
            assert_eq!(
                p1.attributes.get("name").and_then(|v| v.as_str()),
                Some("Apple Chill (Renamed)")
            );
            assert_eq!(
                p1.attributes
                    .get("description")
                    .and_then(|d| d.get("standard"))
                    .and_then(|v| v.as_str()),
                Some("Custom desc")
            );
            assert_eq!(
                p1.attributes
                    .get("artwork")
                    .and_then(|a| a.get("url"))
                    .and_then(|v| v.as_str()),
                Some(art_data_url.as_str())
            );
            assert_eq!(
                p1.relationships
                    .get("tracks")
                    .map(|t| t.data.iter().map(|s| s.id.as_str()).collect::<Vec<_>>()),
                Some(vec!["102", "101"])
            );
            assert_eq!(
                p1.meta.get("hasLocalChanges").and_then(|v| v.as_bool()),
                Some(true)
            );

            let local = merged.iter().find(|p| p.id == "local-pl-1").unwrap();
            assert_eq!(
                local.meta.get("isLocalOnly").and_then(|v| v.as_bool()),
                Some(true)
            );
            assert_eq!(local.resource_type, "library-playlists");

            // Clear metadata and tracks overrides on p.apple1 (e.g. after successful Apple sync)
            db.clear_playlist_metadata_override("p.apple1").unwrap();
            db.clear_playlist_tracks_override("p.apple1").unwrap();
            let p1_after = db
                .apply_playlist_overlays(
                    db.get_library_resource("playlists", "p.apple1")
                        .unwrap()
                        .unwrap(),
                )
                .unwrap()
                .unwrap();
            assert_eq!(
                p1_after.attributes.get("name").and_then(|v| v.as_str()),
                Some("Apple Chill")
            );
            assert_eq!(
                p1_after.relationships.get("tracks").map(|t| t.data.len()),
                Some(1)
            );
            // Artwork override is still present so hasLocalChanges remains true
            assert_eq!(
                p1_after.meta.get("hasLocalChanges").and_then(|v| v.as_bool()),
                Some(true)
            );

            // Clearing cloud overrides after also clearing artwork removes hasLocalChanges completely
            db.clear_playlist_cloud_overrides("p.apple1").unwrap();
            let mut cust_no_art = db.get_playlist_customization("p.apple1").unwrap().unwrap();
            cust_no_art.custom_artwork_data_url = None;
            db.upsert_playlist_customization(&cust_no_art).unwrap();
            db.clear_playlist_cloud_overrides("p.apple1").unwrap();
            assert!(db.get_playlist_customization("p.apple1").unwrap().is_none());
            let p1_clean = db
                .apply_playlist_overlays(
                    db.get_library_resource("playlists", "p.apple1")
                        .unwrap()
                        .unwrap(),
                )
                .unwrap()
                .unwrap();
            assert_eq!(
                p1_clean.meta.get("hasLocalChanges").and_then(|v| v.as_bool()),
                None
            );
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn playlist_cache_and_overlays_preserve_over_100_tracks() {
        let db = CacheDb::open_in_memory().expect("in-memory sqlite");
        let tracks_250: Vec<Resource> = (0..250)
            .map(|i| {
                mock_song(
                    &format!("i.s-{i}"),
                    &format!("Song {i}"),
                    "Artist",
                    "Album",
                )
            })
            .collect();
        let full_pl = mock_playlist("p.250", "Big Playlist", Some(tracks_250.clone()));
        db.upsert_library_resource("playlists", &full_pl)
            .expect("upsert 250-track playlist");

        // Summary sync without tracks must preserve all 250 cached tracks
        let summary_pl = mock_playlist("p.250", "Big Playlist Renamed", None);
        db.replace_synced_playlists(&[summary_pl])
            .expect("replace_synced_playlists");

        let after_sync = db
            .get_library_resource("playlists", "p.250")
            .expect("get cached")
            .expect("playlist exists");
        assert_eq!(after_sync.relationships["tracks"].data.len(), 250);
        assert_eq!(after_sync.relationships["tracks"].data[249].id, "i.s-249");

        // Overlays with 260-track override also preserve >100 tracks
        let mut tracks_260 = tracks_250;
        for i in 250..260 {
            tracks_260.push(mock_song(
                &format!("i.s-{i}"),
                &format!("Song {i}"),
                "Artist",
                "Album",
            ));
        }
        db.upsert_playlist_customization(&PlaylistCustomization {
            playlist_id: "p.250".into(),
            is_local_only: false,
            is_deleted: false,
            custom_name: Some("Big Playlist Custom".into()),
            custom_description: None,
            custom_artwork_data_url: None,
            tracks_override_json: Some(serde_json::to_string(&tracks_260).unwrap()),
            updated_at: 2000,
        })
        .expect("upsert customization");

        let overlaid = db
            .apply_playlist_overlays(after_sync)
            .expect("apply overlays")
            .expect("not deleted");
        assert_eq!(overlaid.relationships["tracks"].data.len(), 260);
        assert_eq!(overlaid.relationships["tracks"].data[259].id, "i.s-259");
    }
}
