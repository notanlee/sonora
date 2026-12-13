use crate::api::models::{AppSettings, CachedTrack, Resource};
use crate::error::AppResult;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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
}
