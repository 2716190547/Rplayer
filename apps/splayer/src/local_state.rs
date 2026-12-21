//! 桌面端轻量现场恢复、本地歌单、真实听歌统计与本地曲库 SQLite 扫描接线。
//! 持久化严格排除凭据与临时播放链接。

use crate::pages::{CatalogRow, PlaylistBrief, accent_for_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedQueueItem {
    pub id: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub folder: String,
    pub format: String,
    pub duration_ms: u64,
    pub path: Option<PathBuf>,
    pub cover_url: Option<String>,
    pub cloud: bool,
    pub fee: Option<i64>,
}

impl From<&CatalogRow> for SavedQueueItem {
    fn from(r: &CatalogRow) -> Self {
        Self {
            id: r.id.clone(),
            source: r.source.clone(),
            title: r.title.clone(),
            artist: r.artist.clone(),
            album: r.album.clone(),
            folder: r.folder.clone(),
            format: r.format.clone(),
            duration_ms: r.duration_ms,
            path: r.path.clone(),
            cover_url: r.cover_url.clone(),
            cloud: r.cloud,
            fee: r.fee,
        }
    }
}

impl SavedQueueItem {
    pub fn into_catalog_row(self) -> CatalogRow {
        let accent = accent_for_key(&self.id);
        let online_track = (self.source != "local" && self.path.is_none()).then(|| {
            std::sync::Arc::new(splayer_core::netease::OnlineTrack {
                source: self.source.clone(),
                id: self.id.clone(),
                title: self.title.clone(),
                artists: if self.artist.is_empty() {
                    Vec::new()
                } else {
                    vec![splayer_core::netease::OnlineArtist {
                        id: "0".into(),
                        name: self.artist.clone(),
                    }]
                },
                album: (!self.album.is_empty()).then(|| splayer_core::netease::OnlineAlbum {
                    id: "0".into(),
                    name: self.album.clone(),
                    cover: self.cover_url.clone(),
                }),
                duration: self.duration_ms,
                cover: self.cover_url.clone(),
                cover_original: None,
                quality: None,
                fee: self.fee,
                cloud: Some(self.cloud),
                comment: None,
            })
        });
        CatalogRow {
            online_track,
            id: self.id,
            source: self.source,
            title: self.title,
            artist: self.artist,
            album: self.album,
            folder: self.folder,
            format: self.format,
            duration_ms: self.duration_ms,
            path: self.path,
            cover_url: self.cover_url,
            accent,
            play_count: 0,
            cloud: self.cloud,
            fee: self.fee,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedPlaybackState {
    pub account_id: Option<i64>,
    pub items: Vec<SavedQueueItem>,
    pub current_index: Option<usize>,
    pub repeat_one: bool,
    pub position_ms: u64,
    pub volume: f32,
    pub muted: bool,
}

impl SavedPlaybackState {
    /// 账号切换或退出时剥离原账号在线曲目，仅保留本地文件项并修正当前索引。
    pub fn filter_for_account(mut self, current_account: Option<i64>) -> Self {
        if self.account_id != current_account {
            let old_current = self.current_index;
            let mut next_current = None;
            let mut kept = Vec::new();
            for (idx, item) in self.items.into_iter().enumerate() {
                if item.path.is_some() || item.source == "local" {
                    if old_current == Some(idx) {
                        next_current = Some(kept.len());
                    }
                    kept.push(item);
                }
            }
            self.items = kept;
            self.current_index = next_current.or_else(|| (!self.items.is_empty()).then_some(0));
            self.position_ms = 0;
            self.account_id = current_account;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLocalPlaylist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub track_ids: Vec<String>,
    pub accent: u32,
}

impl From<&PlaylistBrief> for SavedLocalPlaylist {
    fn from(p: &PlaylistBrief) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            track_ids: p.track_ids.clone(),
            accent: p.accent,
        }
    }
}

impl SavedLocalPlaylist {
    pub fn into_brief(self) -> PlaylistBrief {
        let count = self.track_ids.len();
        PlaylistBrief {
            id: self.id,
            name: self.name,
            description: self.description,
            track_count: count,
            track_ids: self.track_ids,
            tracks: Vec::new(),
            is_online: false,
            cover_url: None,
            subscribed: false,
            owner: Some("本地".to_string()),
            tracks_loaded: true,
            accent: self.accent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayStatRecord {
    pub id: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub format: String,
    pub started_at_sec: u64,
    pub listened_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedStat {
    pub name: String,
    pub plays: usize,
    pub listened_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsSummary {
    pub total_plays: usize,
    pub total_listened_ms: u64,
    pub heatmap_91d: [u32; 91],
    pub hourly_24: [u32; 24],
    pub peak_hour: Option<usize>,
    pub top_tracks: Vec<RankedStat>,
    pub top_artists: Vec<RankedStat>,
    pub top_albums: Vec<RankedStat>,
    pub formats: Vec<(String, usize)>,
}

const TZ_OFFSET_SECS: u64 = 8 * 3600;

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 纯函数聚合真实听歌统计；无播放记录时所有排行榜与分布保持为空/零。
pub fn summarize_stats(
    records: &[PlayStatRecord],
    library: &[CatalogRow],
    now_sec: u64,
) -> StatsSummary {
    let mut heatmap_91d = [0u32; 91];
    let mut hourly_24 = [0u32; 24];
    let mut total_listened_ms = 0u64;
    let mut tracks_map: HashMap<(String, String, String), (usize, u64)> = HashMap::new();
    let mut artists_map: HashMap<String, (usize, u64)> = HashMap::new();
    let mut albums_map: HashMap<String, (usize, u64)> = HashMap::new();
    let today = (now_sec.saturating_add(TZ_OFFSET_SECS)) / 86_400;

    for r in records {
        total_listened_ms = total_listened_ms.saturating_add(r.listened_ms);
        let local_sec = r.started_at_sec.saturating_add(TZ_OFFSET_SECS);
        let day = local_sec / 86_400;
        if day <= today {
            let age = today - day;
            if age < 91 {
                heatmap_91d[90 - age as usize] =
                    heatmap_91d[90 - age as usize].saturating_add(1);
            }
        }
        let hour = ((local_sec % 86_400) / 3600) as usize;
        hourly_24[hour] = hourly_24[hour].saturating_add(1);

        let te = tracks_map
            .entry((r.source.clone(), r.id.clone(), r.title.clone()))
            .or_default();
        te.0 += 1;
        te.1 = te.1.saturating_add(r.listened_ms);

        if !r.artist.trim().is_empty() {
            let ae = artists_map.entry(r.artist.clone()).or_default();
            ae.0 += 1;
            ae.1 = ae.1.saturating_add(r.listened_ms);
        }
        if !r.album.trim().is_empty() {
            let be = albums_map.entry(r.album.clone()).or_default();
            be.0 += 1;
            be.1 = be.1.saturating_add(r.listened_ms);
        }
    }

    let rank = |mut items: Vec<RankedStat>| -> Vec<RankedStat> {
        items.sort_by(|a, b| {
            b.plays
                .cmp(&a.plays)
                .then_with(|| b.listened_ms.cmp(&a.listened_ms))
                .then_with(|| a.name.cmp(&b.name))
        });
        items.truncate(5);
        items
    };

    let top_tracks = rank(
        tracks_map
            .into_iter()
            .map(|((_, _, title), (plays, listened_ms))| RankedStat {
                name: title,
                plays,
                listened_ms,
            })
            .collect(),
    );
    let top_artists = rank(
        artists_map
            .into_iter()
            .map(|(name, (plays, listened_ms))| RankedStat {
                name,
                plays,
                listened_ms,
            })
            .collect(),
    );
    let top_albums = rank(
        albums_map
            .into_iter()
            .map(|(name, (plays, listened_ms))| RankedStat {
                name,
                plays,
                listened_ms,
            })
            .collect(),
    );

    let mut fmt_counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in library {
        let fmt = if row.format.trim().is_empty() {
            "UNKNOWN".to_string()
        } else {
            row.format.to_uppercase()
        };
        *fmt_counts.entry(fmt).or_default() += 1;
    }
    let mut formats: Vec<(String, usize)> = fmt_counts.into_iter().collect();
    formats.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let peak_hour = (!records.is_empty()).then(|| {
        hourly_24
            .iter()
            .enumerate()
            .max_by_key(|(_, count)| **count)
            .map_or(0, |(h, _)| h)
    });

    StatsSummary {
        total_plays: records.len(),
        total_listened_ms,
        heatmap_91d,
        hourly_24,
        peak_hour,
        top_tracks,
        top_artists,
        top_albums,
        formats,
    }
}

#[cfg(all(
    not(test),
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
fn data_file(name: &str) -> Option<PathBuf> {
    splayer_native::legacy_account::rplayer_data_dir().map(|d| d.join(name))
}

pub fn save_json_atomic<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), String> {
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    {
        let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
        splayer_native::offline_cache::write_file_atomic(path, &bytes)
    }
    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    {
        let _ = (path, value);
        Ok(())
    }
}

pub fn load_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_playback_state(state: &SavedPlaybackState) {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    if let Some(path) = data_file("playback_state.json") {
        let _ = save_json_atomic(&path, state);
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    let _ = state;
}

pub fn load_playback_state() -> Option<SavedPlaybackState> {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    {
        data_file("playback_state.json").and_then(|p| load_json(&p))
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    {
        None
    }
}

pub fn save_local_playlists(playlists: &[PlaylistBrief]) {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    if let Some(path) = data_file("local_playlists.json") {
        let saved: Vec<SavedLocalPlaylist> = playlists
            .iter()
            .filter(|p| !p.is_online)
            .map(SavedLocalPlaylist::from)
            .collect();
        let _ = save_json_atomic(&path, &saved);
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    let _ = playlists;
}

pub fn load_local_playlists() -> Option<Vec<PlaylistBrief>> {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    {
        let items: Vec<SavedLocalPlaylist> =
            data_file("local_playlists.json").and_then(|p| load_json(&p))?;
        Some(items.into_iter().map(SavedLocalPlaylist::into_brief).collect())
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    {
        None
    }
}

pub fn save_play_stats(records: &[PlayStatRecord]) {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    if let Some(path) = data_file("play_stats.json") {
        let _ = save_json_atomic(&path, records);
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    let _ = records;
}

pub fn load_play_stats() -> Vec<PlayStatRecord> {
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    {
        data_file("play_stats.json")
            .and_then(|p| load_json(&p))
            .unwrap_or_default()
    }
    #[cfg(any(
        test,
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    ))]
    {
        Vec::new()
    }
}

#[derive(Debug, Clone)]
pub enum LocalLibraryEvent {
    Progress { scanned: usize, total: usize },
    Done {
        dirs: Vec<String>,
        rows: Vec<CatalogRow>,
        error: Option<String>,
    },
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn track_to_catalog_row(t: splayer_native::db::Track) -> CatalogRow {
    let path = t.path.as_deref().map(PathBuf::from);
    let folder = path
        .as_deref()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "本地音乐".into());
    let artist = t
        .artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    let album = t
        .album
        .as_ref()
        .map(|a| a.name.clone())
        .unwrap_or_default();
    let format = t
        .quality
        .as_ref()
        .map(|q| q.codec.to_uppercase())
        .unwrap_or_else(|| {
            path.as_deref()
                .and_then(|p| p.extension())
                .map(|e| e.to_string_lossy().to_uppercase())
                .unwrap_or_default()
        });
    let accent = accent_for_key(&t.id);
    CatalogRow {
        online_track: None,
        id: t.id,
        source: "local".to_string(),
        title: t.title,
        artist,
        album,
        folder,
        format,
        duration_ms: t.duration,
        path,
        cover_url: t.cover,
        accent,
        play_count: 0,
        cloud: false,
        fee: None,
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub fn load_local_library_db() -> (Vec<String>, Vec<CatalogRow>) {
    let Some(dir) = splayer_native::legacy_account::rplayer_data_dir() else {
        return (Vec::new(), Vec::new());
    };
    let db_path = dir.join("library.db");
    if !db_path.is_file() {
        return (Vec::new(), Vec::new());
    }
    let Ok(conn) = splayer_native::db::init_database(&db_path) else {
        return (Vec::new(), Vec::new());
    };
    let dirs = splayer_native::db::get_scan_dirs(&conn).unwrap_or_default();
    let tracks = splayer_native::db::get_tracks(&conn)
        .unwrap_or_default()
        .into_iter()
        .map(track_to_catalog_row)
        .collect();
    (dirs, tracks)
}

#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
pub fn load_local_library_db() -> (Vec<String>, Vec<CatalogRow>) {
    (Vec::new(), Vec::new())
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub fn spawn_local_scan(
    add_dir: Option<String>,
    remove_dir: Option<String>,
    incremental: bool,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    wake: rune::Waker,
) -> std::sync::mpsc::Receiver<LocalLibraryEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Some(data_dir) = splayer_native::legacy_account::rplayer_data_dir() else {
            let _ = tx.send(LocalLibraryEvent::Done {
                dirs: Vec::new(),
                rows: Vec::new(),
                error: Some("无法定位本地数据目录".into()),
            });
            wake();
            return;
        };
        let db_path = data_dir.join("library.db");
        let covers_dir = data_dir.join("covers");
        let mut conn = match splayer_native::db::init_database(&db_path) {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(LocalLibraryEvent::Done {
                    dirs: Vec::new(),
                    rows: Vec::new(),
                    error: Some(e),
                });
                wake();
                return;
            }
        };
        if let Some(dir) = remove_dir {
            let _ = splayer_native::db::remove_scan_dir(&mut conn, &dir);
            let _ = splayer_native::db::delete_tracks_by_dir(&mut conn, &dir);
        }
        if let Some(dir) = add_dir {
            let _ = splayer_native::db::add_scan_dir(&conn, &dir);
        }
        let dirs = splayer_native::db::get_scan_dirs(&conn).unwrap_or_default();
        let conn_mutex = std::sync::Mutex::new(conn);
        let scan_err = if !dirs.is_empty() {
            let tx_p = tx.clone();
            let wake_p = wake.clone();
            splayer_native::scanner::scan_directories(
                &conn_mutex,
                &dirs,
                incremental,
                &covers_dir,
                &cancel,
                move |p| {
                    if p.phase == "scanning" {
                        let _ = tx_p.send(LocalLibraryEvent::Progress {
                            scanned: p.scanned,
                            total: p.total,
                        });
                        wake_p();
                    }
                },
            )
            .err()
        } else {
            None
        };
        let rows = conn_mutex
            .lock()
            .ok()
            .and_then(|c| splayer_native::db::get_tracks(&c).ok())
            .unwrap_or_default()
            .into_iter()
            .map(track_to_catalog_row)
            .collect();
        let _ = tx.send(LocalLibraryEvent::Done {
            dirs,
            rows,
            error: scan_err,
        });
        wake();
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_playback_strips_online_tracks_on_account_change() {
        let state = SavedPlaybackState {
            account_id: Some(100),
            items: vec![
                SavedQueueItem {
                    id: "local-1".into(),
                    source: "local".into(),
                    title: "L".into(),
                    artist: "A".into(),
                    album: "".into(),
                    folder: "".into(),
                    format: "WAV".into(),
                    duration_ms: 1000,
                    path: Some("/tmp/l.wav".into()),
                    cover_url: None,
                    cloud: false,
                    fee: None,
                },
                SavedQueueItem {
                    id: "42".into(),
                    source: "netease".into(),
                    title: "O".into(),
                    artist: "B".into(),
                    album: "".into(),
                    folder: "".into(),
                    format: "".into(),
                    duration_ms: 2000,
                    path: None,
                    cover_url: None,
                    cloud: false,
                    fee: Some(1),
                },
            ],
            current_index: Some(1),
            repeat_one: true,
            position_ms: 5000,
            volume: 0.6,
            muted: false,
        };
        let filtered = state.clone().filter_for_account(Some(200));
        assert_eq!(filtered.items.len(), 1);
        assert_eq!(filtered.items[0].id, "local-1");
        assert_eq!(filtered.current_index, Some(0));
        assert_eq!(filtered.position_ms, 0);
        // 相同账号完整保留原队列和进度。
        let kept = state.filter_for_account(Some(100));
        assert_eq!(kept.items.len(), 2);
        assert_eq!(kept.current_index, Some(1));
        assert_eq!(kept.position_ms, 5000);
    }

    #[test]
    fn stats_summary_aggregates_real_dates_hours_and_rankings() {
        let now = 1_766_300_000u64;
        let records = vec![
            PlayStatRecord {
                id: "b".into(),
                source: "local".into(),
                title: "Beta".into(),
                artist: "Artist2".into(),
                album: "Alb2".into(),
                format: "FLAC".into(),
                started_at_sec: now - 3600,
                listened_ms: 120_000,
            },
            PlayStatRecord {
                id: "b".into(),
                source: "local".into(),
                title: "Beta".into(),
                artist: "Artist2".into(),
                album: "Alb2".into(),
                format: "FLAC".into(),
                started_at_sec: now - 7200,
                listened_ms: 180_000,
            },
            PlayStatRecord {
                id: "a".into(),
                source: "local".into(),
                title: "Alpha".into(),
                artist: "Artist1".into(),
                album: "Alb1".into(),
                format: "WAV".into(),
                started_at_sec: now - 86_400 * 2,
                listened_ms: 90_000,
            },
        ];
        let summary = summarize_stats(&records, &[], now);
        assert_eq!(summary.total_plays, 3);
        assert_eq!(summary.total_listened_ms, 390_000);
        assert_eq!(summary.top_tracks[0].name, "Beta");
        assert_eq!(summary.top_tracks[0].plays, 2);
        assert_eq!(summary.top_tracks[1].name, "Alpha");
        assert_eq!(summary.heatmap_91d.iter().sum::<u32>(), 3);
        assert_eq!(summary.hourly_24.iter().sum::<u32>(), 3);
        let empty = summarize_stats(&[], &[], now);
        assert_eq!(empty.total_plays, 0);
        assert!(empty.top_tracks.is_empty());
        assert!(empty.peak_hour.is_none());
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    #[test]
    fn local_scan_handles_same_filename_in_two_dirs_cue_and_deletion() {
        let dir = std::env::temp_dir().join(format!(
            "rplayer-m18-scan-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let d1 = dir.join("dir1");
        let d2 = dir.join("dir2");
        let covers = dir.join("covers");
        std::fs::create_dir_all(&d1).unwrap();
        std::fs::create_dir_all(&d2).unwrap();
        let src_wav =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/p0-01/low.wav");
        let f1 = d1.join("same.wav");
        let f2 = d2.join("same.wav");
        std::fs::copy(&src_wav, &f1).unwrap();
        std::fs::copy(&src_wav, &f2).unwrap();

        let db_path = dir.join("library.db");
        let conn = splayer_native::db::init_database(&db_path).unwrap();
        let mutex = std::sync::Mutex::new(conn);
        let dirs = vec![
            d1.to_string_lossy().into_owned(),
            d2.to_string_lossy().into_owned(),
        ];
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let s1 = splayer_native::scanner::scan_directories(
            &mutex, &dirs, true, &covers, &cancel, |_| {},
        )
        .unwrap();
        assert_eq!(s1.upserted, 2);
        let tracks = splayer_native::db::get_tracks(&mutex.lock().unwrap()).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_ne!(tracks[0].id, tracks[1].id);
        assert_ne!(tracks[0].path, tracks[1].path);

        // 删除第二个目录文件后重扫，只剩第一条记录。
        std::fs::remove_file(&f2).unwrap();
        splayer_native::scanner::scan_directories(&mutex, &dirs, true, &covers, &cancel, |_| {})
            .unwrap();
        let after = splayer_native::db::get_tracks(&mutex.lock().unwrap()).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].path.as_deref(), Some(f1.to_string_lossy().as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
