use std::path::Path;
use std::sync::Mutex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioQualityItem {
    pub codec: String,
    pub sample_rate: u32,
    pub bit_rate: u32,
    pub channels: u32,
    pub bits_per_sample: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cue_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cue_audio_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cue_start_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cue_end_ms: Option<u64>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<u32>,
    pub artists: Vec<ArtistItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<AlbumItem>,
    pub duration: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mtime: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ctime: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<AudioQualityItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub artist: String,
    pub track_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub name: String,
    pub track_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FileRecord {
    pub path: String,
    pub mtime: i64,
    pub size: u64,
}

pub struct DbState {
    pub conn: Mutex<Connection>,
}

pub fn init_database(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(db_path).map_err(|e| format!("Failed to open DB: {}", e))?;
    let _ = conn.pragma_update(None, "journal_mode", "WAL");

    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS tracks (
            id TEXT PRIMARY KEY,
            path TEXT NOT NULL UNIQUE,
            cue_path TEXT,
            cue_audio_path TEXT,
            cue_start_ms INTEGER,
            cue_end_ms INTEGER,
            title TEXT NOT NULL,
            track INTEGER,
            artists TEXT NOT NULL DEFAULT '[]',
            album TEXT,
            duration INTEGER NOT NULL,
            cover TEXT,
            codec TEXT,
            sample_rate INTEGER,
            bit_rate INTEGER,
            channels INTEGER,
            bits_per_sample INTEGER,
            file_size INTEGER NOT NULL,
            file_mtime INTEGER,
            file_ctime INTEGER,
            scanned_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
        CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album);
        CREATE INDEX IF NOT EXISTS idx_tracks_cue_audio ON tracks(cue_audio_path);

        CREATE TABLE IF NOT EXISTS scan_dirs (
            path TEXT PRIMARY KEY,
            added_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS playlists (
            id TEXT PRIMARY KEY,
            type TEXT NOT NULL DEFAULT 'local',
            title TEXT NOT NULL,
            description TEXT,
            cover TEXT,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS playlist_tracks (
            playlist_id TEXT NOT NULL,
            track_id TEXT NOT NULL,
            position INTEGER NOT NULL,
            added_at INTEGER NOT NULL,
            PRIMARY KEY (playlist_id, track_id)
        );
        "#,
    )
    .map_err(|e| format!("Failed to init schema: {}", e))?;

    Ok(conn)
}

fn row_to_track(row: &rusqlite::Row) -> rusqlite::Result<Track> {
    let id: String = row.get(0)?;
    let path: String = row.get(1)?;
    let cue_path: Option<String> = row.get(2)?;
    let cue_audio_path: Option<String> = row.get(3)?;
    let cue_start_ms: Option<u64> = row.get(4)?;
    let cue_end_ms: Option<u64> = row.get(5)?;
    let title: String = row.get(6)?;
    let track: Option<u32> = row.get(7)?;
    let artists_json: String = row.get(8)?;
    let album_json: Option<String> = row.get(9)?;
    let duration: u64 = row.get(10)?;
    let cover: Option<String> = row.get(11)?;
    let codec: Option<String> = row.get(12)?;
    let sample_rate: Option<u32> = row.get(13)?;
    let bit_rate: Option<u32> = row.get(14)?;
    let channels: Option<u32> = row.get(15)?;
    let bits_per_sample: Option<u32> = row.get(16)?;
    let file_size: u64 = row.get(17)?;
    let file_mtime: Option<i64> = row.get(18)?;
    let file_ctime: Option<i64> = row.get(19)?;

    let artists: Vec<ArtistItem> = serde_json::from_str(&artists_json).unwrap_or_default();
    let album: Option<AlbumItem> = album_json.and_then(|s| serde_json::from_str(&s).ok());

    let quality = codec.map(|c| AudioQualityItem {
        codec: c,
        sample_rate: sample_rate.unwrap_or(0),
        bit_rate: bit_rate.unwrap_or(0),
        channels: channels.unwrap_or(0),
        bits_per_sample: bits_per_sample.unwrap_or(0),
    });

    Ok(Track {
        id,
        source: "local".to_string(),
        path: Some(path),
        cue_path,
        cue_audio_path,
        cue_start_ms,
        cue_end_ms,
        title,
        track,
        artists,
        album,
        duration,
        cover,
        file_size: Some(file_size),
        mtime: file_mtime,
        ctime: file_ctime,
        quality,
    })
}

const TRACK_SELECT_FIELDS: &str = "id, path, cue_path, cue_audio_path, cue_start_ms, cue_end_ms, title, track, artists, album, duration, cover, codec, sample_rate, bit_rate, channels, bits_per_sample, file_size, file_mtime, file_ctime";

const EXCLUDE_CUE_CONTAINER: &str = "path NOT IN (SELECT cue_audio_path FROM tracks WHERE cue_audio_path IS NOT NULL)";

pub fn get_tracks(conn: &Connection) -> Result<Vec<Track>, String> {
    let sql = format!("SELECT {} FROM tracks WHERE {} ORDER BY title COLLATE NOCASE ASC", TRACK_SELECT_FIELDS, EXCLUDE_CUE_CONTAINER);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_all_raw_tracks(conn: &Connection) -> Result<Vec<Track>, String> {
    let sql = format!("SELECT {} FROM tracks", TRACK_SELECT_FIELDS);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_track_count(conn: &Connection) -> Result<usize, String> {
    let sql = format!("SELECT COUNT(*) FROM tracks WHERE {}", EXCLUDE_CUE_CONTAINER);
    let count: usize = conn.query_row(&sql, [], |row| row.get(0)).unwrap_or(0);
    Ok(count)
}

pub fn get_random_tracks(conn: &Connection, limit: usize) -> Result<Vec<Track>, String> {
    let safe_limit = limit.min(500);
    let sql = format!("SELECT {} FROM tracks WHERE {} ORDER BY RANDOM() LIMIT ?", TRACK_SELECT_FIELDS, EXCLUDE_CUE_CONTAINER);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![safe_limit as i64], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_tracks_by_ids(conn: &Connection, ids: &[String]) -> Result<Vec<Track>, String> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!("SELECT {} FROM tracks WHERE id IN ({})", TRACK_SELECT_FIELDS, placeholders);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    
    let rows = stmt
        .query_map(rusqlite::params_from_iter(ids), |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn search_tracks(conn: &Connection, query: &str) -> Result<Vec<Track>, String> {
    let pattern = format!("%{}%", query.trim());
    let sql = format!(
        "SELECT {} FROM tracks WHERE (title LIKE ?1 OR artists LIKE ?1 OR album LIKE ?1) AND {} ORDER BY title COLLATE NOCASE ASC",
        TRACK_SELECT_FIELDS, EXCLUDE_CUE_CONTAINER
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![pattern], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_albums(conn: &Connection) -> Result<Vec<AlbumSummary>, String> {
    let sql = format!(
        r#"SELECT
             json_extract(album, '$.name') AS name,
             MAX(CASE WHEN cover IS NOT NULL THEN cover END) AS cover,
             MAX(artists) AS artists,
             COUNT(*) AS trackCount
           FROM tracks
           WHERE album IS NOT NULL AND json_extract(album, '$.name') IS NOT NULL AND json_extract(album, '$.name') != ''
             AND {}
           GROUP BY name
           ORDER BY name COLLATE NOCASE ASC"#,
        EXCLUDE_CUE_CONTAINER
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let name: String = row.get(0)?;
            let cover: Option<String> = row.get(1)?;
            let artists_json: String = row.get(2)?;
            let track_count: usize = row.get(3)?;
            let artists: Vec<ArtistItem> = serde_json::from_str(&artists_json).unwrap_or_default();
            let artist_str = artists.into_iter().map(|a| a.name).collect::<Vec<_>>().join(" / ");
            Ok(AlbumSummary {
                name,
                cover,
                artist: artist_str,
                track_count,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows {
        if let Ok(item) = r {
            list.push(item);
        }
    }
    Ok(list)
}

pub fn get_album_tracks(conn: &Connection, album_name: &str) -> Result<Vec<Track>, String> {
    let sql = format!(
        "SELECT {} FROM tracks WHERE json_extract(album, '$.name') = ?1 AND {} ORDER BY track ASC, title COLLATE NOCASE ASC",
        TRACK_SELECT_FIELDS, EXCLUDE_CUE_CONTAINER
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![album_name], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_artists(conn: &Connection) -> Result<Vec<ArtistSummary>, String> {
    let sql = r#"
        SELECT
          json_extract(a.value, '$.name') AS name,
          COUNT(DISTINCT t.id) AS trackCount,
          MAX(CASE WHEN t.cover IS NOT NULL THEN t.cover END) AS cover
        FROM tracks t, json_each(t.artists) a
        WHERE json_extract(a.value, '$.name') IS NOT NULL
          AND TRIM(json_extract(a.value, '$.name')) != ''
          AND t.path NOT IN (SELECT cue_audio_path FROM tracks WHERE cue_audio_path IS NOT NULL)
        GROUP BY name
        ORDER BY name COLLATE NOCASE ASC
    "#;
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let name: String = row.get(0)?;
            let track_count: usize = row.get(1)?;
            let cover: Option<String> = row.get(2)?;
            Ok(ArtistSummary {
                name,
                track_count,
                cover,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows {
        if let Ok(item) = r {
            list.push(item);
        }
    }
    Ok(list)
}

pub fn get_artist_tracks(conn: &Connection, artist_name: &str) -> Result<Vec<Track>, String> {
    let sql = format!(
        r#"SELECT DISTINCT t.{} FROM tracks t, json_each(t.artists) a
           WHERE LOWER(json_extract(a.value, '$.name')) = LOWER(?1)
             AND t.path NOT IN (SELECT cue_audio_path FROM tracks WHERE cue_audio_path IS NOT NULL)
           ORDER BY t.title COLLATE NOCASE ASC"#,
        TRACK_SELECT_FIELDS.replace(", ", ", t.")
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![artist_name], |row| row_to_track(row))
        .map_err(|e| e.to_string())?;

    let mut tracks = Vec::new();
    for r in rows {
        if let Ok(t) = r {
            tracks.push(t);
        }
    }
    Ok(tracks)
}

pub fn get_file_records(conn: &Connection) -> Result<Vec<FileRecord>, String> {
    let sql = "SELECT path, COALESCE(file_mtime, 0) as mtime, file_size as size FROM tracks WHERE cue_path IS NULL";
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(FileRecord {
                path: row.get(0)?,
                mtime: row.get(1)?,
                size: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut records = Vec::new();
    for r in rows {
        if let Ok(rec) = r {
            records.push(rec);
        }
    }
    Ok(records)
}

pub fn upsert_tracks(conn: &mut Connection, tracks: &[Track]) -> Result<(), String> {
    if tracks.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx
            .prepare(
                r#"INSERT OR REPLACE INTO tracks
                   (id, path, cue_path, cue_audio_path, cue_start_ms, cue_end_ms, title, track, artists, album, duration, cover, codec, sample_rate, bit_rate, channels, bits_per_sample, file_size, file_mtime, file_ctime, scanned_at)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)"#,
            )
            .map_err(|e| e.to_string())?;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        for t in tracks {
            let artists_json = serde_json::to_string(&t.artists).unwrap_or_else(|_| "[]".to_string());
            let album_json = t.album.as_ref().and_then(|a| serde_json::to_string(a).ok());
            let path_str = t.path.as_deref().unwrap_or("");
            let (codec, sample_rate, bit_rate, channels, bits_per_sample) = match &t.quality {
                Some(q) => (
                    Some(q.codec.clone()),
                    Some(q.sample_rate),
                    Some(q.bit_rate),
                    Some(q.channels),
                    Some(q.bits_per_sample),
                ),
                None => (None, None, None, None, None),
            };

            stmt.execute(params![
                t.id,
                path_str,
                t.cue_path,
                t.cue_audio_path,
                t.cue_start_ms,
                t.cue_end_ms,
                t.title,
                t.track,
                artists_json,
                album_json,
                t.duration,
                t.cover,
                codec,
                sample_rate,
                bit_rate,
                channels,
                bits_per_sample,
                t.file_size.unwrap_or(0),
                t.mtime,
                t.ctime,
                now,
            ])
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn delete_tracks_by_paths(conn: &mut Connection, paths: &[String]) -> Result<(usize, usize), String> {
    if paths.is_empty() {
        return Ok((0, 0));
    }
    let mut deleted = 0;
    let mut failed = 0;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt_tracks = tx
            .prepare("DELETE FROM tracks WHERE path = ?1 OR cue_audio_path = ?1 OR cue_path = ?1")
            .map_err(|e| e.to_string())?;
        let mut stmt_pt = tx
            .prepare(
                "DELETE FROM playlist_tracks WHERE track_id IN (SELECT id FROM tracks WHERE path = ?1 OR cue_audio_path = ?1 OR cue_path = ?1)"
            )
            .map_err(|e| e.to_string())?;

        for p in paths {
            let _ = stmt_pt.execute(params![p]);
            match stmt_tracks.execute(params![p]) {
                Ok(n) if n > 0 => deleted += 1,
                _ => failed += 1,
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok((deleted, failed))
}

pub fn delete_tracks_by_dir(conn: &mut Connection, dir: &str) -> Result<(), String> {
    let clean_dir = dir.trim_end_matches(['/', '\\']);
    let prefix1 = format!("{}/%", clean_dir);
    let prefix2 = format!("{}\\%", clean_dir);

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    {
        tx.execute(
            "DELETE FROM playlist_tracks WHERE track_id IN (SELECT id FROM tracks WHERE path LIKE ?1 OR path LIKE ?2 OR cue_path LIKE ?1 OR cue_path LIKE ?2 OR cue_audio_path LIKE ?1 OR cue_audio_path LIKE ?2)",
            params![prefix1, prefix2],
        )
        .map_err(|e| e.to_string())?;

        tx.execute(
            "DELETE FROM tracks WHERE path LIKE ?1 OR path LIKE ?2 OR cue_path LIKE ?1 OR cue_path LIKE ?2 OR cue_audio_path LIKE ?1 OR cue_audio_path LIKE ?2",
            params![prefix1, prefix2],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_scan_dirs(conn: &Connection) -> Result<Vec<String>, String> {
    let mut stmt = conn.prepare("SELECT path FROM scan_dirs ORDER BY added_at ASC").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |row| row.get(0)).map_err(|e| e.to_string())?;
    let mut dirs = Vec::new();
    for r in rows {
        if let Ok(d) = r {
            dirs.push(d);
        }
    }
    Ok(dirs)
}

pub fn add_scan_dir(conn: &Connection, dir: &str) -> Result<(), String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    conn.execute(
        "INSERT OR IGNORE INTO scan_dirs (path, added_at) VALUES (?1, ?2)",
        params![dir, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_scan_dir(conn: &mut Connection, dir: &str) -> Result<(), String> {
    conn.execute("DELETE FROM scan_dirs WHERE path = ?1", params![dir])
        .map_err(|e| e.to_string())?;
    delete_tracks_by_dir(conn, dir)?;
    Ok(())
}
