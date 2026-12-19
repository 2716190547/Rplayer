use splayer_native::db::{get_tracks, init_database};
use splayer_native::scanner::{ScanProgress, scan_directories, track_id_for_path};
use splayer_native::tag_editor::{TagEditRequest, read_tags, write_tags_and_refresh};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("rplayer_p3_05_{name}_{nanos}"));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy_p0_fixtures(dest: &std::path::Path) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/p0-01");
    for name in ["low.wav", "high.wav", "album.wav", "album.cue", "low.png"] {
        let src = root.join(name);
        assert!(
            src.exists(),
            "缺少 P0-01 样本 {}，请先运行 node scripts/generate_p0_samples.mjs",
            src.display()
        );
        std::fs::copy(&src, dest.join(name)).unwrap();
    }
}

#[test]
fn scan_repeat_cue_split_cancel_restart_and_id_consistency() {
    let tmp = TempDir::new("scan");
    let media_dir = tmp.0.join("media");
    let covers_dir = tmp.0.join("covers");
    std::fs::create_dir_all(&media_dir).unwrap();
    copy_p0_fixtures(&media_dir);

    let db_path = tmp.0.join("library.db");
    let conn = Mutex::new(init_database(&db_path).unwrap());
    let dirs = vec![media_dir.to_string_lossy().to_string()];

    // 首次全量扫描
    let cancel = AtomicBool::new(false);
    let mut events: Vec<ScanProgress> = Vec::new();
    let first = scan_directories(&conn, &dirs, false, &covers_dir, &cancel, |e| {
        events.push(e);
    })
    .unwrap();
    assert!(!first.cancelled);
    assert_eq!(
        events.iter().filter(|e| e.phase == "done").count(),
        1,
        "首次扫描应仅发出一次 done 事件"
    );

    let tracks_first = get_tracks(&conn.lock().unwrap()).unwrap();
    // low.wav + high.wav + 2 条 CUE 分轨（album.wav 容器本身被排除）
    assert_eq!(tracks_first.len(), 4);
    let mut cue_tracks: Vec<_> = tracks_first
        .iter()
        .filter(|t| t.cue_path.is_some())
        .collect();
    cue_tracks.sort_by_key(|t| t.track.unwrap_or(0));
    assert_eq!(cue_tracks.len(), 2);
    assert_eq!(cue_tracks[0].cue_start_ms, Some(0));
    assert_eq!(cue_tracks[0].cue_end_ms, Some(73_000));
    assert_eq!(cue_tracks[0].duration, 73_000);
    assert_eq!(cue_tracks[1].cue_start_ms, Some(73_000));
    assert_eq!(cue_tracks[1].cue_end_ms, Some(300_000));
    assert_eq!(cue_tracks[1].duration, 227_000);

    let ids_first: Vec<String> = tracks_first.iter().map(|t| t.id.clone()).collect();

    // 重复增量扫描：无重复、跳过未改动音频、CUE 时长与 ID 不变
    let mut repeat_events = Vec::new();
    let repeat = scan_directories(&conn, &dirs, true, &covers_dir, &cancel, |e| {
        repeat_events.push(e);
    })
    .unwrap();
    assert!(!repeat.cancelled);
    assert_eq!(repeat.skipped, 3);
    assert_eq!(
        repeat_events.iter().filter(|e| e.phase == "done").count(),
        1
    );

    let tracks_second = get_tracks(&conn.lock().unwrap()).unwrap();
    assert_eq!(tracks_second.len(), 4);
    let ids_second: Vec<String> = tracks_second.iter().map(|t| t.id.clone()).collect();
    assert_eq!(ids_first, ids_second);
    let cue_second: Vec<_> = tracks_second
        .iter()
        .filter(|t| t.cue_path.is_some())
        .collect();
    assert!(cue_second.iter().any(|t| t.duration == 227_000));

    // 中途取消：只发出一次 done 事件，之后重启仍保持无重复且 ID 一致
    let mid_cancel = AtomicBool::new(false);
    let mut cancel_events = Vec::new();
    let cancelled = scan_directories(&conn, &dirs, false, &covers_dir, &mid_cancel, |e| {
        if e.phase == "scanning" {
            mid_cancel.store(true, Ordering::SeqCst);
        }
        cancel_events.push(e);
    })
    .unwrap();
    assert!(cancelled.cancelled);
    assert_eq!(
        cancel_events.iter().filter(|e| e.phase == "done").count(),
        1,
        "取消扫描也应仅发出一次 done 事件"
    );

    // 预设取消标志的遍历期取消
    let pre_cancel = AtomicBool::new(true);
    let mut pre_events = Vec::new();
    let pre_summary = scan_directories(&conn, &dirs, false, &covers_dir, &pre_cancel, |e| {
        pre_events.push(e);
    })
    .unwrap();
    assert!(pre_summary.cancelled);
    assert_eq!(pre_events.iter().filter(|e| e.phase == "done").count(), 1);

    // 解除取消后重启扫描
    pre_cancel.store(false, Ordering::SeqCst);
    let restarted = scan_directories(&conn, &dirs, true, &covers_dir, &pre_cancel, |_| {}).unwrap();
    assert!(!restarted.cancelled);
    let tracks_after = get_tracks(&conn.lock().unwrap()).unwrap();
    assert_eq!(tracks_after.len(), 4);
    assert_eq!(
        tracks_after.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
        ids_first
    );
}

#[test]
fn tag_read_write_roundtrip_keeps_track_id_and_syncs_incremental_mtime() {
    let tmp = TempDir::new("tags");
    let media_dir = tmp.0.join("media");
    let covers_dir = tmp.0.join("covers");
    std::fs::create_dir_all(&media_dir).unwrap();
    copy_p0_fixtures(&media_dir);

    let wav_path = media_dir.join("low.wav");
    let cover_path = media_dir.join("low.png");
    let wav_str = wav_path.to_string_lossy().to_string();
    let expected_id = track_id_for_path(&wav_str);

    let db_path = tmp.0.join("library.db");
    let conn = Mutex::new(init_database(&db_path).unwrap());
    let dirs = vec![media_dir.to_string_lossy().to_string()];
    let cancel = AtomicBool::new(false);

    scan_directories(&conn, &dirs, false, &covers_dir, &cancel, |_| {}).unwrap();

    let edit = TagEditRequest {
        path: wav_str.clone(),
        title: Some("重命名样本".to_string()),
        artist: Some("歌手乙".to_string()),
        album: Some("测试专辑".to_string()),
        album_artist: Some("专辑歌手".to_string()),
        year: Some(2026),
        genre: Some("Electronic".to_string()),
        track_number: Some(2),
        disc_number: Some(1),
        lyrics: Some("[00:00.00]测试歌词".to_string()),
        cover_path: Some(cover_path.to_string_lossy().to_string()),
        cover_url: None,
    };

    let outcomes = {
        let mut guard = conn.lock().unwrap();
        write_tags_and_refresh(&mut guard, &[edit], &covers_dir)
    };
    assert_eq!(outcomes.len(), 1);
    assert!(outcomes[0].success, "tag write failed: {:?}", outcomes[0].error);
    let updated = outcomes[0].track.as_ref().unwrap();
    assert_eq!(updated.id, expected_id);
    assert_eq!(updated.title, "重命名样本");

    let tags = read_tags(&wav_str).unwrap();
    assert_eq!(tags.title.as_deref(), Some("重命名样本"));
    assert_eq!(tags.artist.as_deref(), Some("歌手乙"));
    assert_eq!(tags.album.as_deref(), Some("测试专辑"));
    assert_eq!(tags.year, Some(2026));
    assert_eq!(tags.track_number, Some(2));
    assert!(tags.has_cover);

    // 毫秒级 mtime 写回一致后，增量扫描应直接跳过全部 3 个音频文件
    let after = scan_directories(&conn, &dirs, true, &covers_dir, &cancel, |_| {}).unwrap();
    assert_eq!(after.skipped, 3);
}
