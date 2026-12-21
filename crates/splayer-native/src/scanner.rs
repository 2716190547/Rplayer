use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use lofty::prelude::*;
use lofty::probe::Probe;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::cue::parse_cue_file;
use crate::db::{self, AlbumItem, ArtistItem, AudioQualityItem, Track};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub phase: String, // "scanning" | "done" | "error"
    pub total: usize,
    pub scanned: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanSummary {
    pub cancelled: bool,
    pub total: usize,
    pub scanned: usize,
    pub upserted: usize,
    pub skipped: usize,
}

pub const SUPPORTED_AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "ape", "wav", "m4a", "ogg", "opus", "wma", "aac",
];

/// 按文件路径或虚拟 CUE 路径生成稳定的 16 位十六进制 ID，确保扫描与标签重写 ID 一致
pub fn track_id_for_path(path: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    hex::encode(hasher.finalize())[..16].to_string()
}

/// 扫描指定目录并写入传入的 SQLite 连接；所有状态、取消信号和进度通知均显式传入。
/// 无论正常完成还是中途取消，终止前仅发出一次 `phase: "done"` 进度事件。
pub fn scan_directories<F>(
    conn: &Mutex<Connection>,
    dirs: &[String],
    incremental: bool,
    covers_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<ScanSummary, String>
where
    F: FnMut(ScanProgress),
{
    let _ = fs::create_dir_all(covers_dir);

    let existing_records: HashMap<String, (i64, u64)> = {
        let guard = conn.lock().map_err(|e| e.to_string())?;
        db::get_file_records(&guard)
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.path.to_lowercase(), (r.mtime, r.size)))
            .collect()
    };

    let mut audio_files: Vec<PathBuf> = Vec::new();
    let mut cue_files: Vec<PathBuf> = Vec::new();
    let mut cancelled = false;

    'walk: for dir in dirs {
        let dir_path = Path::new(dir);
        if !dir_path.exists() {
            continue;
        }

        for entry in WalkDir::new(dir_path)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break 'walk;
            }

            if entry.file_type().is_file() {
                let p = entry.path();
                if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                    let ext_lower = ext.to_lowercase();
                    if ext_lower == "cue" {
                        cue_files.push(p.to_path_buf());
                    } else if SUPPORTED_AUDIO_EXTS.contains(&ext_lower.as_str()) {
                        audio_files.push(p.to_path_buf());
                    }
                }
            }
        }
    }

    if cancelled {
        on_progress(ScanProgress {
            phase: "done".to_string(),
            total: 0,
            scanned: 0,
            current: None,
            error: None,
        });
        return Ok(ScanSummary {
            cancelled: true,
            total: 0,
            scanned: 0,
            upserted: 0,
            skipped: 0,
        });
    }

    let total = audio_files.len() + cue_files.len();
    let mut scanned = 0;
    let mut upserted = 0;
    let mut skipped = 0;

    on_progress(ScanProgress {
        phase: "scanning".to_string(),
        total,
        scanned,
        current: None,
        error: None,
    });

    let mut tracks_to_upsert: Vec<Track> = Vec::new();
    let mut container_durations: HashMap<String, u64> = HashMap::new();
    let mut container_covers: HashMap<String, String> = HashMap::new();
    let mut scanned_paths: HashSet<String> = HashSet::new();

    // 1. 扫描常规音频文件
    for path_buf in &audio_files {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }

        let path_str = path_buf.to_string_lossy().to_string();
        let path_lower = path_str.to_lowercase();
        scanned_paths.insert(path_str.clone());

        let metadata = fs::metadata(path_buf).ok();
        let file_size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = metadata
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let ctime = metadata
            .as_ref()
            .and_then(|m| m.created().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let file_name = path_buf
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&path_str)
            .to_string();

        scanned += 1;
        if scanned % 15 == 0 || scanned == total {
            on_progress(ScanProgress {
                phase: "scanning".to_string(),
                total,
                scanned,
                current: Some(file_name.clone()),
                error: None,
            });
        }

        if incremental
            && let Some(&(old_mtime, old_size)) = existing_records.get(&path_lower)
            && old_mtime == mtime
            && old_size == file_size
        {
            skipped += 1;
            continue;
        }

        let id = track_id_for_path(&path_str);
        let (track_meta, duration, quality, cover_opt) =
            parse_audio_file(path_buf, &id, covers_dir);

        if duration > 0 {
            container_durations.insert(path_lower.clone(), duration);
        }
        if let Some(c) = &cover_opt {
            container_covers.insert(path_lower.clone(), c.clone());
        }

        tracks_to_upsert.push(Track {
            id,
            source: "local".to_string(),
            path: Some(path_str),
            cue_path: None,
            cue_audio_path: None,
            cue_start_ms: None,
            cue_end_ms: None,
            title: track_meta.title.unwrap_or_else(|| {
                path_buf
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&file_name)
                    .to_string()
            }),
            track: track_meta.track,
            artists: track_meta.artists,
            album: track_meta.album,
            duration,
            cover: cover_opt,
            file_size: Some(file_size),
            mtime: Some(mtime),
            ctime: Some(ctime),
            quality,
        });

        if tracks_to_upsert.len() >= 200 {
            let mut guard = conn.lock().map_err(|e| e.to_string())?;
            db::upsert_tracks(&mut guard, &tracks_to_upsert)?;
            upserted += tracks_to_upsert.len();
            tracks_to_upsert.clear();
        }
    }

    // 2. 扫描 CUE 分轨文件
    if !cancelled {
        for cue_path in &cue_files {
            if cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break;
            }

            let file_name = cue_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();

            scanned += 1;
            on_progress(ScanProgress {
                phase: "scanning".to_string(),
                total,
                scanned,
                current: Some(file_name),
                error: None,
            });

            if let Ok(content) = fs::read_to_string(cue_path) {
                // 增量扫描跳过容器文件时，从库中补读已有容器时长，避免 CUE 末轨时长归零
                for candidate in existing_records.keys() {
                    if !container_durations.contains_key(candidate)
                        && let Ok(guard) = conn.lock()
                        && let Ok(Some(dur)) = guard.query_row(
                            "SELECT duration FROM tracks WHERE LOWER(path) = ?1 AND cue_path IS NULL LIMIT 1",
                            rusqlite::params![candidate],
                            |row| row.get::<_, u64>(0),
                        ).map(Some).or_else(|e| {
                            if matches!(e, rusqlite::Error::QueryReturnedNoRows) {
                                Ok(None)
                            } else {
                                Err(e)
                            }
                        })
                    {
                        container_durations.insert(candidate.clone(), dur);
                    }
                }
                let cue_tracks = parse_cue_file(cue_path, &content, &container_durations);
                for ct in cue_tracks {
                    let audio_lower = ct.cue_audio_path.to_lowercase();
                    let cover = container_covers.get(&audio_lower).cloned();

                    tracks_to_upsert.push(Track {
                        id: ct.id,
                        source: "local".to_string(),
                        path: Some(ct.path),
                        cue_path: Some(ct.cue_path),
                        cue_audio_path: Some(ct.cue_audio_path),
                        cue_start_ms: Some(ct.cue_start_ms),
                        cue_end_ms: ct.cue_end_ms,
                        title: ct.title,
                        track: Some(ct.track),
                        artists: ct.artists,
                        album: ct.album,
                        duration: ct.duration,
                        cover,
                        file_size: None,
                        mtime: None,
                        ctime: None,
                        quality: None,
                    });
                }
            }
        }
    }

    if !tracks_to_upsert.is_empty() {
        let mut guard = conn.lock().map_err(|e| e.to_string())?;
        db::upsert_tracks(&mut guard, &tracks_to_upsert)?;
        upserted += tracks_to_upsert.len();
        tracks_to_upsert.clear();
    }

    // 仅在完整扫描未取消时清理本次目录内已被删除的物理文件记录，避免取消扫描误删。
    // 跳过当前不存在或未挂载的扫描目录，避免拔出外置盘后误清空曲库。
    if !cancelled {
        let found: HashSet<String> = audio_files
            .iter()
            .map(|p| p.to_string_lossy().to_lowercase())
            .collect();
        let norm_dirs: Vec<String> = dirs
            .iter()
            .filter(|d| Path::new(d.as_str()).is_dir())
            .map(|d| {
                let s = d.trim_end_matches(['/', '\\']).to_lowercase();
                if s.is_empty() { d.to_lowercase() } else { s }
            })
            .collect();
        if !norm_dirs.is_empty() {
            let mut guard = conn.lock().map_err(|e| e.to_string())?;
            let stale: Vec<String> = db::get_file_records(&guard)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|r| {
                    let lower = r.path.to_lowercase();
                    let in_scope = norm_dirs.iter().any(|d| path_in_dir(&lower, d));
                    (in_scope && !found.contains(&lower)).then_some(r.path)
                })
                .collect();
            if !stale.is_empty() {
                let _ = db::delete_tracks_by_paths(&mut guard, &stale)?;
            }
        }
    }

    on_progress(ScanProgress {
        phase: "done".to_string(),
        total,
        scanned,
        current: None,
        error: None,
    });

    Ok(ScanSummary {
        cancelled,
        total,
        scanned,
        upserted,
        skipped,
    })
}

pub struct ParsedMeta {
    pub title: Option<String>,
    pub artists: Vec<ArtistItem>,
    pub album: Option<AlbumItem>,
    pub track: Option<u32>,
}

pub fn parse_audio_file(
    path: &Path,
    track_id: &str,
    covers_dir: &Path,
) -> (ParsedMeta, u64, Option<AudioQualityItem>, Option<String>) {
    let tagged_file = match Probe::open(path).and_then(|p| p.read()) {
        Ok(tf) => tf,
        Err(_) => {
            return (
                ParsedMeta {
                    title: None,
                    artists: vec![ArtistItem {
                        id: None,
                        name: "Unknown Artist".to_string(),
                        avatar: None,
                    }],
                    album: None,
                    track: None,
                },
                0,
                None,
                None,
            );
        }
    };

    let props = tagged_file.properties();
    let duration_ms = props.duration().as_millis() as u64;
    let codec = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "AUDIO".to_string());

    let quality = Some(AudioQualityItem {
        codec,
        sample_rate: props.sample_rate().unwrap_or(0),
        bit_rate: props.audio_bitrate().unwrap_or(0),
        channels: props.channels().unwrap_or(2) as u32,
        bits_per_sample: props.bit_depth().unwrap_or(16) as u32,
    });

    let tag = tagged_file.primary_tag().or_else(|| tagged_file.first_tag());

    let mut title = None;
    let mut artists = Vec::new();
    let mut album = None;
    let mut track_no = None;
    let mut cover_path = None;

    if let Some(t) = tag {
        title = t.title().as_deref().map(|s| s.trim().to_string());
        track_no = t.track();

        let artist_str = t.artist().as_deref().unwrap_or("").trim().to_string();
        if !artist_str.is_empty() {
            for part in artist_str.split(&['/', ';', ','][..]) {
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    artists.push(ArtistItem {
                        id: None,
                        name: trimmed.to_string(),
                        avatar: None,
                    });
                }
            }
        }
        if artists.is_empty() && !artist_str.is_empty() {
            artists.push(ArtistItem {
                id: None,
                name: artist_str.clone(),
                avatar: None,
            });
        }

        let album_name = t.album().as_deref().unwrap_or("").trim().to_string();
        if !album_name.is_empty() {
            album = Some(AlbumItem {
                id: None,
                name: album_name,
                cover: None,
                artist: Some(artist_str),
            });
        }

        if let Some(pic) = t.pictures().first() {
            let cover_file = covers_dir.join(format!("{track_id}.jpg"));
            if fs::write(&cover_file, pic.data()).is_ok() {
                cover_path = Some(cover_file.to_string_lossy().to_string());
            }
        }
    }

    if artists.is_empty() {
        artists.push(ArtistItem {
            id: None,
            name: "Unknown Artist".to_string(),
            avatar: None,
        });
    }

    (
        ParsedMeta {
            title,
            artists,
            album,
            track: track_no,
        },
        duration_ms,
        quality,
        cover_path,
    )
}

fn path_in_dir(lower_path: &str, lower_dir: &str) -> bool {
    if matches!(lower_dir, "/" | "\\") {
        lower_path.starts_with(lower_dir)
    } else {
        lower_path.starts_with(lower_dir)
            && matches!(lower_path.as_bytes().get(lower_dir.len()), Some(b'/' | b'\\'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_dir_keeps_tracks_and_root_dir_matches_boundary() {
        assert!(path_in_dir("/music/a.flac", "/"));
        assert!(path_in_dir("/music/a.flac", "/music"));
        assert!(!path_in_dir("/music2/a.flac", "/music"));

        let base = tempfile::tempdir().unwrap();
        let real_dir = base.path().join("present");
        let missing_dir = base.path().join("unmounted");
        fs::create_dir_all(&real_dir).unwrap();
        let track = Track {
            id: "offline-1".into(),
            source: "local".into(),
            path: Some(missing_dir.join("song.flac").to_string_lossy().into_owned()),
            cue_path: None,
            cue_audio_path: None,
            cue_start_ms: None,
            cue_end_ms: None,
            title: "Song".into(),
            track: None,
            artists: vec![],
            album: None,
            duration: 1000,
            cover: None,
            file_size: Some(10),
            mtime: Some(1),
            ctime: Some(1),
            quality: None,
        };
        let mut conn = db::init_database(&base.path().join("library.db")).unwrap();
        db::upsert_tracks(&mut conn, &[track]).unwrap();
        let mutex = Mutex::new(conn);
        let dirs = vec![
            real_dir.to_string_lossy().into_owned(),
            missing_dir.to_string_lossy().into_owned(),
        ];
        let cancel = AtomicBool::new(false);
        scan_directories(&mutex, &dirs, true, &base.path().join("covers"), &cancel, |_| {}).unwrap();
        assert_eq!(db::get_tracks(&mutex.lock().unwrap()).unwrap().len(), 1);
    }
}
