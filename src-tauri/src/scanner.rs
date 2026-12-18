use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use lofty::prelude::*;
use lofty::probe::Probe;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use walkdir::WalkDir;

use crate::cue::parse_cue_file;
use crate::db::{
    self, AlbumItem, ArtistItem, AudioQualityItem, Track,
};

static CANCEL_FLAG: AtomicBool = AtomicBool::new(false);
static IS_SCANNING: AtomicBool = AtomicBool::new(false);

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

pub fn is_scanning() -> bool {
    IS_SCANNING.load(Ordering::SeqCst)
}

pub fn cancel_scan() {
    CANCEL_FLAG.store(true, Ordering::SeqCst);
}

const SUPPORTED_AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "ape", "wav", "m4a", "ogg", "opus", "wma", "aac",
];

pub async fn run_scan(
    app: AppHandle,
    dirs: Vec<String>,
    incremental: bool,
    covers_dir: PathBuf,
) -> Result<(), String> {
    if dirs.is_empty() {
        return Ok(());
    }

    if IS_SCANNING.swap(true, Ordering::SeqCst) {
        return Err("Scan already in progress".to_string());
    }
    CANCEL_FLAG.store(false, Ordering::SeqCst);

    let _ = fs::create_dir_all(&covers_dir);

    let result = tokio::task::spawn_blocking(move || {
        scan_worker(app, dirs, incremental, covers_dir)
    })
    .await;

    IS_SCANNING.store(false, Ordering::SeqCst);

    match result {
        Ok(res) => res,
        Err(e) => Err(format!("Scan worker panicked: {}", e)),
    }
}

fn scan_worker(
    app: AppHandle,
    dirs: Vec<String>,
    incremental: bool,
    covers_dir: PathBuf,
) -> Result<(), String> {
    let db_state = app.state::<db::DbState>();
    let existing_records: HashMap<String, (i64, u64)> = {
        let conn = db_state.conn.lock().unwrap();
        db::get_file_records(&conn)
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.path.to_lowercase(), (r.mtime, r.size)))
            .collect()
    };

    let mut audio_files: Vec<PathBuf> = Vec::new();
    let mut cue_files: Vec<PathBuf> = Vec::new();

    for dir in &dirs {
        let dir_path = Path::new(dir);
        if !dir_path.exists() {
            continue;
        }

        for entry in WalkDir::new(dir_path)
            .follow_links(true)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if CANCEL_FLAG.load(Ordering::SeqCst) {
                let _ = app.emit(
                    "library:scan-progress",
                    ScanProgress {
                        phase: "done".to_string(),
                        total: 0,
                        scanned: 0,
                        current: None,
                        error: None,
                    },
                );
                return Ok(());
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

    let total = audio_files.len() + cue_files.len();
    let mut scanned = 0;

    let _ = app.emit(
        "library:scan-progress",
        ScanProgress {
            phase: "scanning".to_string(),
            total,
            scanned,
            current: None,
            error: None,
        },
    );

    let mut tracks_to_upsert: Vec<Track> = Vec::new();
    let mut container_durations: HashMap<String, u64> = HashMap::new();
    let mut container_covers: HashMap<String, String> = HashMap::new();
    let mut scanned_paths: HashSet<String> = HashSet::new();

    // 1. Scan standard audio files
    for path_buf in &audio_files {
        if CANCEL_FLAG.load(Ordering::SeqCst) {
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
            let _ = app.emit(
                "library:scan-progress",
                ScanProgress {
                    phase: "scanning".to_string(),
                    total,
                    scanned,
                    current: Some(file_name.clone()),
                    error: None,
                },
            );
        }

        // Incremental check: if file already in DB and not changed, reuse existing
        if incremental {
            if let Some(&(old_mtime, old_size)) = existing_records.get(&path_lower) {
                if old_mtime == mtime && old_size == file_size {
                    continue;
                }
            }
        }

        let mut hasher = Sha256::new();
        hasher.update(path_str.as_bytes());
        let id = hex::encode(hasher.finalize())[..16].to_string();

        let (track_meta, duration, quality, cover_opt) = parse_audio_file(path_buf, &id, &covers_dir);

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

        // Batch write every 200 tracks
        if tracks_to_upsert.len() >= 200 {
            let mut conn = db_state.conn.lock().unwrap();
            let _ = db::upsert_tracks(&mut conn, &tracks_to_upsert);
            tracks_to_upsert.clear();
        }
    }

    // 2. Scan CUE files
    for cue_path in &cue_files {
        if CANCEL_FLAG.load(Ordering::SeqCst) {
            break;
        }

        let file_name = cue_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();

        scanned += 1;
        let _ = app.emit(
            "library:scan-progress",
            ScanProgress {
                phase: "scanning".to_string(),
                total,
                scanned,
                current: Some(file_name),
                error: None,
            },
        );

        if let Ok(content) = fs::read_to_string(cue_path) {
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

    // Flush remaining tracks
    if !tracks_to_upsert.is_empty() {
        let mut conn = db_state.conn.lock().unwrap();
        let _ = db::upsert_tracks(&mut conn, &tracks_to_upsert);
        tracks_to_upsert.clear();
    }

    let _ = app.emit(
        "library:scan-progress",
        ScanProgress {
            phase: "done".to_string(),
            total,
            scanned,
            current: None,
            error: None,
        },
    );

    Ok(())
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
            )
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
            // Split multiple artists by common separators: / , ;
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

        // Check for embedded picture cover
        if let Some(pic) = t.pictures().first() {
            let cover_file = covers_dir.join(format!("{}.jpg", track_id));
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
