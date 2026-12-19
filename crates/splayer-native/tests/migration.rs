use splayer_native::db::{add_scan_dir, get_tracks, init_database};
use splayer_native::migration::{export_trial_data, import_legacy_export, import_library_copy};
use splayer_native::scanner::scan_directories;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("rplayer_p3_08_{name}_{nanos}"));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn migration_interrupts_cleanly_is_idempotent_and_strips_credentials() {
    let tmp = TempDir::new("mig");
    let media_dir = tmp.0.join("media");
    let src_dir = tmp.0.join("old_app");
    let dst_dir = tmp.0.join("new_app");
    std::fs::create_dir_all(&media_dir).unwrap();
    std::fs::create_dir_all(&src_dir).unwrap();

    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/p0-01");
    for name in ["low.wav", "high.wav", "album.wav", "album.cue"] {
        std::fs::copy(fixtures.join(name), media_dir.join(name)).unwrap();
    }

    let src_db = src_dir.join("library.db");
    let covers_dir = src_dir.join("covers");
    let track_id = {
        let conn = init_database(&src_db).unwrap();
        add_scan_dir(&conn, &media_dir.to_string_lossy()).unwrap();
        let mutex = Mutex::new(conn);
        let cancel = AtomicBool::new(false);
        scan_directories(
            &mutex,
            &[media_dir.to_string_lossy().to_string()],
            false,
            &covers_dir,
            &cancel,
            |_| {},
        )
        .unwrap();
        let guard = mutex.lock().unwrap();
        let tracks = get_tracks(&guard).unwrap();
        let first_id = tracks[0].id.clone();
        guard
            .execute(
                "INSERT INTO playlists (id, type, title, created_at, updated_at) VALUES ('pl1', 'local', '喜爱', 1, 1)",
                [],
            )
            .unwrap();
        guard
            .execute(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at) VALUES ('pl1', ?1, 0, 1)",
                [&first_id],
            )
            .unwrap();
        first_id
    };

    // 1. 模拟中途中断：不留完成标记，不产生损坏的 library.db，临时目录被清理
    assert!(import_library_copy(&src_db, &dst_dir, true).is_err());
    assert!(!dst_dir.join("library.db").exists());
    assert!(!dst_dir.join("migration-state.json").exists());
    assert!(!dst_dir.join("staging-v1").exists());

    // 2. 首次正式导入：核对曲目数、CUE 分轨、歌单关联
    let first = import_library_copy(&src_db, &dst_dir, false).unwrap();
    assert!(!first.already_completed);
    assert_eq!(first.track_count, 5); // 含容器记录
    assert_eq!(first.cue_track_count, 2);
    assert_eq!(first.playlist_count, 1);
    assert_eq!(first.playlist_link_count, 1);
    assert_eq!(first.scan_dir_count, 1);

    // 3. 重复导入第二次：幂等、无重复记录
    let second = import_library_copy(&src_db, &dst_dir, false).unwrap();
    assert!(second.already_completed);
    assert_eq!(second.track_count, first.track_count);
    assert_eq!(second.playlist_link_count, first.playlist_link_count);

    // 4. 旧库仍可正常打开且数据完整，包含原关联
    let old_conn = init_database(&src_db).unwrap();
    let old_tracks = get_tracks(&old_conn).unwrap();
    assert_eq!(old_tracks.len(), 4);
    let linked: String = old_conn
        .query_row(
            "SELECT track_id FROM playlist_tracks WHERE playlist_id = 'pl1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(linked, track_id);

    // 5. 队列（混合旧 Track 与 PlaybackQueueItem）、设置（保留未知字段）、剥离凭据、冷启动不自动发声
    let raw_export = r#"{
        "version": 1,
        "queue": {
            "playList": [
                {"id": "low", "title": "低音", "source": "local"},
                {"queueItemId": "occ-2", "track": {"id": "low", "title": "低音", "source": "local"}}
            ],
            "originalPlayList": [
                {"id": "low", "title": "低音", "source": "local"}
            ]
        },
        "config": {
            "theme": "dark",
            "futureUnknownFlag": true,
            "netease_cookie": "MUSIC_U=SECRET_VALUE",
            "nested": {"sessionToken": "TOP_SECRET", "volume": 0.5}
        },
        "offlineKeys": ["o:netease:42:lossless"]
    }"#;
    let bundle = import_legacy_export(raw_export).unwrap();
    assert!(!bundle.auto_play);
    assert_eq!(bundle.play_list.len(), 2);
    assert_eq!(bundle.play_list[1].queue_item_id.as_deref(), Some("occ-2"));
    assert_eq!(bundle.config.get("futureUnknownFlag").unwrap(), true);
    assert!(!bundle.config.contains_key("netease_cookie"));
    assert!(bundle.stripped_credential_keys.contains(&"netease_cookie".to_string()));
    assert!(bundle.stripped_credential_keys.contains(&"sessionToken".to_string()));

    // 6. 试用期数据单独导出，不包含任何凭据且 autoPlay 为 false
    let trial_export_path = dst_dir.join("trial-export-v1.json");
    export_trial_data(&bundle, &["o:netease:42:lossless".to_string()], &trial_export_path)
        .unwrap();
    let exported_text = std::fs::read_to_string(&trial_export_path).unwrap();
    assert!(!exported_text.contains("SECRET_VALUE"));
    assert!(!exported_text.contains("TOP_SECRET"));
    let exported_json: serde_json::Value = serde_json::from_str(&exported_text).unwrap();
    assert_eq!(exported_json.get("autoPlay").and_then(|v| v.as_bool()), Some(false));
}
