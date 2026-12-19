//! 从旧版 SPlayer-Tauri (`top.imsyy.splayer.tauri`) 只读导入网易云账号与听歌历史，
//! 以及 Rplayer 原生版的独立持久化存储（Cookie 文件权限固定 `0600`，缓存文件不含 Cookie）。

use crate::{
    netease_client::{SubArtistItem, parse_song_value},
    offline_cache::write_file_atomic,
};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use splayer_core::netease::{
    OnlineAlbum, OnlineTrack, PlaylistSummary, UserProfile, has_music_u, with_pic_size,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const RPLAYER_APP_ID: &str = "local.rplayer.desktop";
const LEGACY_TAURI_ID: &str = "top.imsyy.splayer.tauri";
const COOKIE_FILE: &str = "account_cookie.txt";
const CACHE_FILE: &str = "account_cache.json";
const MAX_IMPORTED_HISTORY: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyHistoryRecord {
    pub track: OnlineTrack,
    pub started_at: u64,
    pub listened_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyImportData {
    pub source_path: PathBuf,
    pub cookie: Option<String>,
    pub profile: Option<UserProfile>,
    pub level: Option<u32>,
    pub history: Vec<LegacyHistoryRecord>,
    pub history_total: usize,
    pub search_history: Vec<String>,
}

/// Rplayer 独立缓存文件（严格不保存原始 Cookie）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountCache {
    pub profile: Option<UserProfile>,
    pub level: Option<u32>,
    pub playlists: Vec<PlaylistSummary>,
    pub liked_ids: Vec<String>,
    pub liked_tracks: Vec<OnlineTrack>,
    pub daily_songs: Vec<OnlineTrack>,
    pub cloud_tracks: Vec<OnlineTrack>,
    pub cloud_count: usize,
    pub cloud_size: u64,
    pub cloud_max_size: u64,
    pub sub_albums: Vec<OnlineAlbum>,
    pub sub_artists: Vec<SubArtistItem>,
    pub history: Vec<LegacyHistoryRecord>,
    pub history_total: usize,
    pub search_history: Vec<String>,
    pub last_synced_at: Option<u64>,
}

/// 获取 Rplayer 数据目录（macOS 下为 `~/Library/Application Support/local.rplayer.desktop`）。
pub fn rplayer_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    #[cfg(target_os = "macos")]
    {
        Some(home.join("Library/Application Support").join(RPLAYER_APP_ID))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(home.join(".local/share").join(RPLAYER_APP_ID))
    }
}

pub fn covers_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("covers")
}

pub fn cover_key(url: &str) -> [u8; 32] {
    Sha256::digest(url.as_bytes()).into()
}

pub fn cover_cache_path(data_dir: &Path, key: &[u8; 32]) -> PathBuf {
    covers_dir(data_dir).join(format!("{}.img", hex::encode(&key[..16])))
}

/// 自动定位旧版 SPlayer-Tauri 的 WebKit LocalStorage SQLite 文件。
pub fn find_legacy_tauri_localstorage() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let root = home
        .join("Library/WebKit")
        .join(LEGACY_TAURI_ID)
        .join("WebsiteData");
    if !root.exists() {
        return None;
    }
    let mut candidates = Vec::new();
    for entry in walkdir::WalkDir::new(&root)
        .max_depth(6)
        .into_iter()
        .flatten()
    {
        let p = entry.path();
        if p.is_file()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("localstorage.sqlite3"))
        {
            let mtime = p
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            candidates.push((mtime, p.to_path_buf()));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

fn decode_webkit_value(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.len() % 2 == 0 {
        let has_zero = bytes.iter().skip(1).step_by(2).any(|&b| b == 0);
        if has_zero || std::str::from_utf8(bytes).is_err() {
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse_profile_value(v: &Value) -> Option<UserProfile> {
    let user_id = v.get("userId").and_then(Value::as_i64)?;
    if user_id <= 0 {
        return None;
    }
    Some(UserProfile {
        user_id,
        nickname: v
            .get("nickname")
            .and_then(Value::as_str)
            .unwrap_or("网易云用户")
            .to_string(),
        avatar_url: with_pic_size(v.get("avatarUrl").and_then(Value::as_str), 240),
        background_url: with_pic_size(v.get("backgroundUrl").and_then(Value::as_str), 1024),
        signature: v.get("signature").and_then(Value::as_str).map(str::to_string),
        vip_type: v.get("vipType").and_then(Value::as_i64),
        gender: v.get("gender").and_then(Value::as_i64),
        province: v.get("province").and_then(Value::as_i64),
        city: v.get("city").and_then(Value::as_i64),
    })
}

fn parse_legacy_history(raw_json: &str) -> (Vec<LegacyHistoryRecord>, usize) {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw_json) else {
        return (Vec::new(), 0);
    };
    let total = items.len();
    let mut records = Vec::new();
    for item in items.iter().take(MAX_IMPORTED_HISTORY) {
        let Some(track_val) = item.get("track") else {
            continue;
        };
        let Some(mut track) = parse_history_track(track_val) else {
            continue;
        };
        if track.source.is_empty() {
            track.source = "netease".to_string();
        }
        records.push(LegacyHistoryRecord {
            track,
            started_at: item.get("startedAt").and_then(Value::as_u64).unwrap_or(0),
            listened_ms: item.get("listenedMs").and_then(Value::as_u64).unwrap_or(0),
        });
    }
    (records, total)
}

fn parse_history_track(v: &Value) -> Option<OnlineTrack> {
    if let Some(mut track) = parse_song_value(v) {
        if let Some(src) = v.get("source").and_then(Value::as_str) {
            track.source = src.to_string();
        }
        if track.title.trim().is_empty()
            && let Some(t) = v.get("title").and_then(Value::as_str)
        {
            track.title = t.to_string();
        }
        if track.cover.is_none() {
            track.cover = with_pic_size(v.get("cover").and_then(Value::as_str), 180);
        }
        return Some(track);
    }
    let id = match v.get("id")? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    let title = v
        .get("title")
        .or_else(|| v.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("未命名曲目")
        .to_string();
    let artists = v
        .get("artists")
        .or_else(|| v.get("ar"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let aid = match a.get("id") {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Number(n)) => n.to_string(),
                        _ => "0".to_string(),
                    };
                    Some(splayer_core::netease::OnlineArtist {
                        id: aid,
                        name: a.get("name").and_then(Value::as_str)?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cover = with_pic_size(v.get("cover").and_then(Value::as_str), 180);
    let cover_original = with_pic_size(v.get("coverOriginal").and_then(Value::as_str), 1024);
    let album = v.get("album").and_then(|a| {
        if let Some(s) = a.as_str() {
            return Some(OnlineAlbum {
                id: "0".to_string(),
                name: s.to_string(),
                cover: cover.clone(),
            });
        }
        Some(OnlineAlbum {
            id: match a.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                _ => "0".to_string(),
            },
            name: a.get("name").and_then(Value::as_str)?.to_string(),
            cover: cover.clone(),
        })
    });
    Some(OnlineTrack {
        id,
        source: v
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("netease")
            .to_string(),
        title,
        comment: None,
        artists,
        album,
        duration: v.get("duration").and_then(Value::as_u64).unwrap_or(0),
        cover,
        cover_original,
        quality: None,
        fee: v.get("fee").and_then(Value::as_i64),
        cloud: v.get("cloud").and_then(Value::as_bool),
    })
}

/// 将旧版 `localstorage.sqlite3` 及配套 `-wal`/`-shm` 复制到临时目录后只读解析，
/// 避免与运行中的 SPlayer.app 发生文件锁冲突。
pub fn read_legacy_localstorage(db_path: &Path) -> Result<LegacyImportData, String> {
    if !db_path.is_file() {
        return Err(format!("legacy localStorage not found: {}", db_path.display()));
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!("rplayer-legacy-import-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("create temp dir failed: {e}"))?;
    let tmp_db = tmp_dir.join("localstorage.sqlite3");

    let copy_result = (|| -> Result<(), String> {
        fs::copy(db_path, &tmp_db).map_err(|e| format!("copy legacy db failed: {e}"))?;
        for suffix in ["-wal", "-shm"] {
            let src_extra = PathBuf::from(format!("{}{suffix}", db_path.display()));
            if src_extra.is_file() {
                let dst_extra = PathBuf::from(format!("{}{suffix}", tmp_db.display()));
                let _ = fs::copy(&src_extra, &dst_extra);
            }
        }
        Ok(())
    })();
    if let Err(e) = copy_result {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let parse_result = (|| -> Result<LegacyImportData, String> {
        let conn = Connection::open_with_flags(
            &tmp_db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("open copied legacy db failed: {e}"))?;

        let read_key = |key: &str| -> Option<String> {
            let mut stmt = conn
                .prepare("SELECT value FROM ItemTable WHERE key = ?1")
                .ok()?;
            let mut rows = stmt.query([key]).ok()?;
            let row = rows.next().ok()??;
            let raw = row.get_ref(0).ok()?;
            match raw {
                rusqlite::types::ValueRef::Blob(b) => Some(decode_webkit_value(b)),
                rusqlite::types::ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
                _ => None,
            }
        };

        let cookie = read_key("netease_cookie").filter(|c| has_music_u(c));
        let mut profile = read_key("netease_user_profile")
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| parse_profile_value(&v));
        let mut level = None;
        if let Some(user_raw) = read_key("user")
            && let Ok(v) = serde_json::from_str::<Value>(&user_raw)
        {
            level = v.get("level").and_then(Value::as_u64).map(|n| n as u32);
            if profile.is_none()
                && let Some(p) = v.get("profile")
            {
                profile = parse_profile_value(p);
            }
        }
        let (history, history_total) = read_key("splayer_play_history_records")
            .map(|s| parse_legacy_history(&s))
            .unwrap_or_default();
        let search_history = read_key("data")
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| {
                v.get("searchHistory").and_then(Value::as_array).map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .take(12)
                        .map(str::to_string)
                        .collect()
                })
            })
            .unwrap_or_default();

        Ok(LegacyImportData {
            source_path: db_path.to_path_buf(),
            cookie,
            profile,
            level,
            history,
            history_total,
            search_history,
        })
    })();

    let _ = fs::remove_dir_all(&tmp_dir);
    parse_result
}

pub fn save_cookie(data_dir: &Path, cookie: &str) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let path = data_dir.join(COOKIE_FILE);
    write_file_atomic(&path, cookie.trim().as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&path, perms).map_err(|e| format!("chmod cookie file failed: {e}"))?;
    }
    Ok(())
}

pub fn load_cookie(data_dir: &Path) -> Option<String> {
    let path = data_dir.join(COOKIE_FILE);
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim().to_string();
    has_music_u(&trimmed).then_some(trimmed)
}

pub fn clear_account_files(data_dir: &Path) {
    let _ = fs::remove_file(data_dir.join(COOKIE_FILE));
    let _ = fs::remove_file(data_dir.join(CACHE_FILE));
}

pub fn save_account_cache(data_dir: &Path, cache: &AccountCache) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let path = data_dir.join(CACHE_FILE);
    let bytes = serde_json::to_vec(cache).map_err(|e| e.to_string())?;
    write_file_atomic(&path, &bytes)
}

pub fn load_account_cache(data_dir: &Path) -> Option<AccountCache> {
    let path = data_dir.join(CACHE_FILE);
    let raw = fs::read(path).ok()?;
    serde_json::from_slice(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le_bytes(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn imports_utf16le_legacy_store_and_persists_without_leaking_cookie() {
        let dir = std::env::temp_dir().join(format!("rplayer-legacy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("localstorage.sqlite3");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB NOT NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            rusqlite::params!["netease_cookie", utf16le_bytes("MUSIC_U=secret_token; __csrf=xyz")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                "netease_user_profile",
                utf16le_bytes(r#"{"userId":42,"nickname":"测试听众","vipType":11}"#)
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            rusqlite::params!["user", utf16le_bytes(r#"{"level":8}"#)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            rusqlite::params![
                "splayer_play_history_records",
                utf16le_bytes(r#"[{"track":{"id":"99","source":"netease","title":"夜曲","artists":[{"id":"1","name":"周杰伦"}],"duration":220000},"startedAt":1700000000,"listenedMs":120000}]"#)
            ],
        )
        .unwrap();
        drop(conn);

        let imported = read_legacy_localstorage(&db_path).unwrap();
        assert!(imported.cookie.as_deref().is_some_and(has_music_u));
        assert_eq!(imported.profile.as_ref().unwrap().nickname, "测试听众");
        assert_eq!(imported.level, Some(8));
        assert_eq!(imported.history_total, 1);
        assert_eq!(imported.history[0].track.title, "夜曲");

        let dest = dir.join("rplayer");
        save_cookie(&dest, imported.cookie.as_deref().unwrap()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dest.join(COOKIE_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let cache = AccountCache {
            profile: imported.profile,
            level: imported.level,
            history: imported.history,
            history_total: 1,
            ..Default::default()
        };
        save_account_cache(&dest, &cache).unwrap();
        let cache_json = fs::read_to_string(dest.join(CACHE_FILE)).unwrap();
        assert!(!cache_json.contains("secret_token"));
        assert!(!cache_json.contains("MUSIC_U"));

        let _ = fs::remove_dir_all(&dir);
    }
}
