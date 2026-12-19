//! 存量数据迁移、核对、中断丢弃与试用期导出。
//! 旧库始终以只读方式打开，导入过程先写临时副本并在校验通过后原子切换。

use crate::db::{self, init_database};
use crate::offline_cache::write_file_atomic;
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub const MIGRATION_VERSION: u32 = 1;
const MARKER_FILE: &str = "migration-state.json";
const SENSITIVE_KEYS: &[&str] = &[
    "cookie",
    "netease_cookie",
    "token",
    "music_u",
    "password",
    "secret",
    "session",
    "authorization",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationMarker {
    pub version: u32,
    pub completed: bool,
    pub track_count: usize,
    pub cue_track_count: usize,
    pub playlist_link_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportStats {
    pub version: u32,
    pub track_count: usize,
    pub cue_track_count: usize,
    pub playlist_count: usize,
    pub playlist_link_count: usize,
    pub scan_dir_count: usize,
    pub already_completed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedQueueItem {
    pub track_id: String,
    pub title: String,
    #[serde(default)]
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue_item_id: Option<String>,
    #[serde(default)]
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedLegacyBundle {
    pub version: u32,
    pub play_list: Vec<NormalizedQueueItem>,
    pub original_play_list: Vec<NormalizedQueueItem>,
    pub config: Map<String, Value>,
    pub stripped_credential_keys: Vec<String>,
    /// 回退和冷启动默认静音暂停，禁止自动发声
    pub auto_play: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyExportInput {
    version: u32,
    #[serde(default)]
    queue: Option<Value>,
    #[serde(default)]
    config: Option<Map<String, Value>>,
    #[serde(default)]
    offline_keys: Vec<String>,
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SENSITIVE_KEYS.iter().any(|k| lower.contains(k))
}

fn strip_sensitive_fields(
    input: &Map<String, Value>,
    stripped: &mut Vec<String>,
) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in input {
        if is_sensitive_key(k) {
            stripped.push(k.clone());
            continue;
        }
        let cleaned = match v {
            Value::Object(nested) => Value::Object(strip_sensitive_fields(nested, stripped)),
            other => other.clone(),
        };
        out.insert(k.clone(), cleaned);
    }
    out
}

fn normalize_queue_entry(entry: &Value) -> Option<NormalizedQueueItem> {
    let obj = entry.as_object()?;
    // 同时兼容旧版 Track 与带上下文的 PlaybackQueueItem({ track, queueItemId? })
    let (track_obj, queue_item_id) = if let Some(inner) = obj.get("track").and_then(Value::as_object)
    {
        (
            inner,
            obj.get("queueItemId")
                .or_else(|| obj.get("id"))
                .and_then(Value::as_str)
                .map(str::to_string),
        )
    } else {
        (obj, None)
    };
    let track_id = track_obj.get("id")?.as_str()?.to_string();
    let title = track_obj
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let source = track_obj
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("local")
        .to_string();

    Some(NormalizedQueueItem {
        track_id,
        title,
        source,
        queue_item_id,
        raw: entry.clone(),
    })
}

/// 解析旧端导出的队列与设置：保留未识别设置字段，剔除会话凭据，冷启动/回退保持暂停
pub fn import_legacy_export(raw_json: &str) -> Result<ImportedLegacyBundle, String> {
    let parsed: LegacyExportInput = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
    if parsed.version != MIGRATION_VERSION {
        return Err(format!("unsupported export version: {}", parsed.version));
    }

    let parse_list = |key: &str| -> Vec<NormalizedQueueItem> {
        parsed
            .queue
            .as_ref()
            .and_then(|q| q.get(key))
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(normalize_queue_entry).collect())
            .unwrap_or_default()
    };

    let mut stripped = Vec::new();
    let config = parsed
        .config
        .as_ref()
        .map(|m| strip_sensitive_fields(m, &mut stripped))
        .unwrap_or_default();

    Ok(ImportedLegacyBundle {
        version: parsed.version,
        play_list: parse_list("playList"),
        original_play_list: parse_list("originalPlayList"),
        config,
        stripped_credential_keys: stripped,
        auto_play: false,
    })
}

/// 导出试用期新增队列、设置与离线键，供回退时保留试用期数据且不含凭据
pub fn export_trial_data(
    bundle: &ImportedLegacyBundle,
    offline_keys: &[String],
    out_path: &Path,
) -> Result<(), String> {
    let mut stripped = Vec::new();
    let safe_config = strip_sensitive_fields(&bundle.config, &mut stripped);
    let payload = serde_json::json!({
        "version": MIGRATION_VERSION,
        "autoPlay": false,
        "queue": {
            "playList": bundle.play_list.iter().map(|i| &i.raw).collect::<Vec<_>>(),
            "originalPlayList": bundle.original_play_list.iter().map(|i| &i.raw).collect::<Vec<_>>(),
        },
        "config": safe_config,
        "offlineKeys": offline_keys,
    });
    let bytes = serde_json::to_vec_pretty(&payload).map_err(|e| e.to_string())?;
    write_file_atomic(out_path, &bytes)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TrackFingerprint {
    id: String,
    path: Option<String>,
    cue_start_ms: Option<u64>,
    cue_end_ms: Option<u64>,
    duration: u64,
}

fn snapshot_tracks(conn: &Connection) -> Result<BTreeSet<TrackFingerprint>, String> {
    let tracks = db::get_all_raw_tracks(conn)?;
    Ok(tracks
        .into_iter()
        .map(|t| TrackFingerprint {
            id: t.id,
            path: t.path,
            cue_start_ms: t.cue_start_ms,
            cue_end_ms: t.cue_end_ms,
            duration: t.duration,
        })
        .collect())
}

fn snapshot_playlist_links(conn: &Connection) -> Result<BTreeSet<(String, String, i64)>, String> {
    let mut stmt = conn
        .prepare("SELECT playlist_id, track_id, position FROM playlist_tracks")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(|e| e.to_string())?;
    let mut set = BTreeSet::new();
    for r in rows {
        set.insert(r.map_err(|e| e.to_string())?);
    }
    Ok(set)
}

/// 从只读旧库副本幂等导入曲库数据至独立目标目录。
/// `simulate_interrupt` 为 `true` 时在写入中途模拟异常并丢弃临时目录，不留下完成标记。
pub fn import_library_copy(
    src_db_path: &Path,
    dest_dir: &Path,
    simulate_interrupt: bool,
) -> Result<LibraryImportStats, String> {
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let marker_path = dest_dir.join(MARKER_FILE);
    let dest_db_path = dest_dir.join("library.db");

    if marker_path.exists() && dest_db_path.exists() {
        let raw = fs::read_to_string(&marker_path).map_err(|e| e.to_string())?;
        if let Ok(marker) = serde_json::from_str::<MigrationMarker>(&raw)
            && marker.completed
            && marker.version == MIGRATION_VERSION
        {
            let conn = Connection::open_with_flags(&dest_db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|e| e.to_string())?;
            let tracks = db::get_all_raw_tracks(&conn)?;
            let links = snapshot_playlist_links(&conn)?;
            let scan_dirs = db::get_scan_dirs(&conn)?;
            let playlist_count: usize = conn
                .query_row("SELECT COUNT(*) FROM playlists", [], |r| r.get(0))
                .unwrap_or(0);
            return Ok(LibraryImportStats {
                version: MIGRATION_VERSION,
                track_count: tracks.len(),
                cue_track_count: tracks.iter().filter(|t| t.cue_path.is_some()).count(),
                playlist_count,
                playlist_link_count: links.len(),
                scan_dir_count: scan_dirs.len(),
                already_completed: true,
            });
        }
    }

    let src = Connection::open_with_flags(src_db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("failed to open source db read-only: {e}"))?;
    let src_tracks = db::get_all_raw_tracks(&src)?;
    let src_fingerprints = snapshot_tracks(&src)?;
    let src_links = snapshot_playlist_links(&src)?;
    let src_dirs = db::get_scan_dirs(&src)?;

    let mut src_playlists = Vec::new();
    {
        let mut stmt = src
            .prepare("SELECT id, type, title, description, cover, created_at, updated_at FROM playlists")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for r in rows {
            src_playlists.push(r.map_err(|e| e.to_string())?);
        }
    }

    let staging_dir = dest_dir.join(format!("staging-v{MIGRATION_VERSION}"));
    let _ = fs::remove_dir_all(&staging_dir);
    fs::create_dir_all(&staging_dir).map_err(|e| e.to_string())?;
    let staging_db = staging_dir.join("library.db");

    let stage_result = (|| -> Result<LibraryImportStats, String> {
        let mut dst = init_database(&staging_db)?;
        let tx = dst.transaction().map_err(|e| e.to_string())?;

        for t in &src_tracks {
            let artists_json = serde_json::to_string(&t.artists).unwrap_or_else(|_| "[]".to_string());
            let album_json = t.album.as_ref().and_then(|a| serde_json::to_string(a).ok());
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
            tx.execute(
                r#"INSERT OR IGNORE INTO tracks
                   (id, path, cue_path, cue_audio_path, cue_start_ms, cue_end_ms, title, track, artists, album, duration, cover, codec, sample_rate, bit_rate, channels, bits_per_sample, file_size, file_mtime, file_ctime, scanned_at)
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, 0)"#,
                params![
                    t.id,
                    t.path.as_deref().unwrap_or(""),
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
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        if simulate_interrupt {
            return Err("simulated interruption during migration".to_string());
        }

        for dir in &src_dirs {
            tx.execute(
                "INSERT OR IGNORE INTO scan_dirs (path, added_at) VALUES (?1, 0)",
                params![dir],
            )
            .map_err(|e| e.to_string())?;
        }

        for (id, ty, title, desc, cover, created_at, updated_at) in &src_playlists {
            tx.execute(
                "INSERT OR IGNORE INTO playlists (id, type, title, description, cover, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, ty, title, desc, cover, created_at, updated_at],
            )
            .map_err(|e| e.to_string())?;
        }

        for (pid, tid, pos) in &src_links {
            tx.execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position, added_at) VALUES (?1, ?2, ?3, 0)",
                params![pid, tid, pos],
            )
            .map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())?;

        // 核对曲目 ID、路径、CUE 起止点与歌单关联完全一致
        let dst_fingerprints = snapshot_tracks(&dst)?;
        if dst_fingerprints != src_fingerprints {
            return Err("migrated track verification mismatch".to_string());
        }
        let dst_links = snapshot_playlist_links(&dst)?;
        if dst_links != src_links {
            return Err("migrated playlist_tracks verification mismatch".to_string());
        }

        let cue_track_count = src_tracks.iter().filter(|t| t.cue_path.is_some()).count();
        Ok(LibraryImportStats {
            version: MIGRATION_VERSION,
            track_count: src_tracks.len(),
            cue_track_count,
            playlist_count: src_playlists.len(),
            playlist_link_count: src_links.len(),
            scan_dir_count: src_dirs.len(),
            already_completed: false,
        })
    })();

    let stats = match stage_result {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(e);
        }
    };

    fs::rename(&staging_db, &dest_db_path).map_err(|e| {
        let _ = fs::remove_dir_all(&staging_dir);
        e.to_string()
    })?;
    let _ = fs::remove_dir_all(&staging_dir);

    let marker = MigrationMarker {
        version: MIGRATION_VERSION,
        completed: true,
        track_count: stats.track_count,
        cue_track_count: stats.cue_track_count,
        playlist_link_count: stats.playlist_link_count,
    };
    let marker_bytes = serde_json::to_vec_pretty(&marker).map_err(|e| e.to_string())?;
    write_file_atomic(&marker_path, &marker_bytes)?;

    Ok(stats)
}
