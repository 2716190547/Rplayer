use splayer_core::cache::Source;
use splayer_native::offline_cache::OfflineCacheStore;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("rplayer_p3_04_{name}_{nanos}"));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn offline_cache_isolates_sources_triggers_at_15s_and_cancels_on_switch() {
    let tmp = TempDir::new("store");
    let mut store = OfflineCacheStore::open(&tmp.0).unwrap();

    // 写入网易云 standard 与其他平台/服务器同 ID 样本
    let ncm_std = Source::Netease {
        id: "42",
        quality: "standard",
    };
    let qq = Source::QqMusic("42");
    let stream_a = Source::Streaming {
        server: "srvA",
        original_id: "42",
    };
    store
        .save_package(&ncm_std, b"ncm-std-bytes", "audio/mpeg", Some(b"png"), Some("[]"), 100)
        .unwrap();
    store
        .save_package(&qq, b"qq-bytes", "audio/mpeg", None, None, 200)
        .unwrap();
    store
        .save_package(&stream_a, b"srvA-bytes", "audio/flac", None, None, 300)
        .unwrap();

    // 网易云 lossless 缺失时同 ID 回退到 standard
    let ncm_lossless = Source::Netease {
        id: "42",
        quality: "lossless",
    };
    let hit = store.lookup(&ncm_lossless, 400).unwrap();
    assert_eq!(hit.meta.key, "o:netease:42:standard");
    assert_eq!(std::fs::read(&hit.audio_path).unwrap(), b"ncm-std-bytes");
    assert!(hit.cover_path.is_some());
    assert!(hit.lyrics_path.is_some());

    // 不同服务器/平台绝不互查
    assert!(
        store
            .lookup(
                &Source::Streaming {
                    server: "srvB",
                    original_id: "42",
                },
                500,
            )
            .is_none()
    );
    assert!(store.lookup(&Source::Kugou("42"), 500).is_none());

    // 启动本地下载源：验证 14,999 ms 不请求，15,000 ms 只下载一次，取消时不落盘
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let req_count = Arc::new(AtomicUsize::new(0));
    let req_count_srv = req_count.clone();
    let (srv_stop_tx, mut srv_stop_rx) = watch::channel(false);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = srv_stop_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((mut sock, _)) = accepted else { break };
                    let count = req_count_srv.clone();
                    tokio::spawn(async move {
                        let mut buf = [0u8; 1024];
                        let n = sock.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        count.fetch_add(1, Ordering::SeqCst);
                        if req.contains("/slow") {
                            let hdr = "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n";
                            let _ = sock.write_all(hdr.as_bytes()).await;
                            let _ = sock.write_all(&[1u8; 64]).await;
                            tokio::time::sleep(Duration::from_secs(5)).await;
                        } else {
                            let body = b"fresh-offline-audio";
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = sock.write_all(hdr.as_bytes()).await;
                            let _ = sock.write_all(body).await;
                        }
                    });
                }
            }
        }
    });

    let dl_src = Source::Netease {
        id: "77",
        quality: "lossless",
    };
    let mut pending = Some(1u64);
    let (_cancel_tx, mut cancel_rx) = watch::channel(false);

    // 14,999 ms 不触发下载
    assert!(
        store
            .download_if_due(
                &mut pending,
                &1u64,
                14_999,
                &dl_src,
                &format!("http://127.0.0.1:{port}/fast"),
                None,
                None,
                &mut cancel_rx,
                600,
            )
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(req_count.load(Ordering::SeqCst), 0);

    // 15,000 ms 仅触发一次
    let saved = store
        .download_if_due(
            &mut pending,
            &1u64,
            15_000,
            &dl_src,
            &format!("http://127.0.0.1:{port}/fast"),
            None,
            None,
            &mut cancel_rx,
            700,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.key, "o:netease:77:lossless");
    assert_eq!(req_count.load(Ordering::SeqCst), 1);

    // 再次到达 15,500 ms 不重复下载
    assert!(
        store
            .download_if_due(
                &mut pending,
                &1u64,
                15_500,
                &dl_src,
                &format!("http://127.0.0.1:{port}/fast"),
                None,
                None,
                &mut cancel_rx,
                800,
            )
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(req_count.load(Ordering::SeqCst), 1);

    // 重启存储（模拟断网恢复）仍可读取刚才落盘的离线包
    let mut reopened = OfflineCacheStore::open(&tmp.0).unwrap();
    let restored = reopened.lookup(&dl_src, 900).unwrap();
    assert_eq!(std::fs::read(&restored.audio_path).unwrap(), b"fresh-offline-audio");

    // 切歌取消未完成的慢下载，不应留下残缺包
    let cancel_src = Source::Netease {
        id: "88",
        quality: "lossless",
    };
    let (tx, mut rx) = watch::channel(false);
    let mut pending2 = Some(2u64);
    let slow_url = format!("http://127.0.0.1:{port}/slow");
    let cancel_handle = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(60)).await;
        let _ = tx.send(true);
    });
    let cancelled = reopened
        .download_if_due(
            &mut pending2,
            &2u64,
            15_000,
            &cancel_src,
            &slow_url,
            None,
            None,
            &mut rx,
            1000,
        )
        .await
        .unwrap();
    cancel_handle.await.unwrap();
    assert!(cancelled.is_none());
    assert!(reopened.lookup(&cancel_src, 1100).is_none());

    // LRU 淘汰应先移除最久未访问项（qq 在 200ms 访问过，最老）
    let removed = reopened.evict_lru_over(reopened.total_bytes() - 1).unwrap();
    assert_eq!(removed, 1);
    assert!(reopened.lookup(&qq, 1200).is_none());

    let _ = srv_stop_tx.send(true);
}
