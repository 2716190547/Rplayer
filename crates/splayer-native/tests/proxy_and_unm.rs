use splayer_native::proxy::{ProxyConfig, ProxyServer, normalize_audio_content_type};
use splayer_native::unm::{
    clean_song_title, ensure_safe_https_or_proxy, parse_artists, parse_song_query, strip_subtitles,
    verify_audio_url,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

struct MockServer {
    port: u16,
    shutdown_tx: watch::Sender<bool>,
}

impl MockServer {
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

async fn start_mock_upstream(
    payload: Arc<Vec<u8>>,
    slow_disconnect_flag: Arc<AtomicBool>,
    range_hit_count: Arc<AtomicUsize>,
) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((mut socket, _)) = accepted else { break };
                    let payload = Arc::clone(&payload);
                    let flag = Arc::clone(&slow_disconnect_flag);
                    let hits = Arc::clone(&range_hit_count);
                    let mut rx = shutdown_rx.clone();
                    tokio::spawn(async move {
                        let mut buf = [0u8; 4096];
                        let n = match tokio::select! {
                            _ = rx.changed() => return,
                            r = socket.read(&mut buf) => r,
                        } {
                            Ok(n) if n > 0 => n,
                            _ => return,
                        };
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let first = req.lines().next().unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let range = req.lines().find_map(|line| {
                            if line.len() > 6 && line[..6].eq_ignore_ascii_case("range:") {
                                Some(line[6..].trim().to_string())
                            } else {
                                None
                            }
                        });

                        if path == "/hang" {
                            tokio::select! {
                                _ = rx.changed() => {}
                                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                            }
                            return;
                        }

                        if path == "/slow-stream" {
                            let hdr = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 10000000\r\nConnection: close\r\n\r\n";
                            if socket.write_all(hdr.as_bytes()).await.is_err() {
                                flag.store(true, Ordering::SeqCst);
                                return;
                            }
                            let chunk = vec![0xABu8; 4096];
                            loop {
                                tokio::select! {
                                    _ = rx.changed() => break,
                                    _ = tokio::time::sleep(Duration::from_millis(20)) => {
                                        if socket.write_all(&chunk).await.is_err() {
                                            flag.store(true, Ordering::SeqCst);
                                            break;
                                        }
                                    }
                                }
                            }
                            return;
                        }

                        if path == "/forbidden" {
                            let _ = socket.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nforbidden").await;
                            return;
                        }

                        if path == "/range-error" {
                            let _ = socket.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                            return;
                        }

                        if path == "/trial/clip.mp3" || path == "/small.mp3" {
                            let size = 500_000usize;
                            let hdr = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mpeg\r\nContent-Range: bytes 0-1024/{size}\r\nContent-Length: 1025\r\nConnection: close\r\n\r\n"
                            );
                            let _ = socket.write_all(hdr.as_bytes()).await;
                            let _ = socket.write_all(&vec![0u8; 1025]).await;
                            return;
                        }

                        if path == "/full-song.mp3" {
                            let size = 2_000_000usize;
                            let hdr = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mpeg\r\nContent-Range: bytes 0-1024/{size}\r\nContent-Length: 1025\r\nConnection: close\r\n\r\n"
                            );
                            let _ = socket.write_all(hdr.as_bytes()).await;
                            let _ = socket.write_all(&vec![0u8; 1025]).await;
                            return;
                        }

                        let content_type = if path == "/video-audio.m4s" {
                            "video/mp4"
                        } else {
                            "audio/wav"
                        };

                        if let Some(r) = range
                            && let Some(spec) = r.strip_prefix("bytes=")
                        {
                            hits.fetch_add(1, Ordering::SeqCst);
                            let (s, e) = spec.split_once('-').unwrap_or(("0", ""));
                            let start: usize = s.parse().unwrap_or(0);
                            let end: usize = if e.is_empty() {
                                payload.len() - 1
                            } else {
                                e.parse::<usize>().unwrap_or(payload.len() - 1).min(payload.len() - 1)
                            };
                            if start > end || start >= payload.len() {
                                let _ = socket.write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                                return;
                            }
                            let slice = &payload[start..=end];
                            let hdr = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Type: {content_type}\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                payload.len(),
                                slice.len()
                            );
                            let _ = socket.write_all(hdr.as_bytes()).await;
                            let _ = socket.write_all(slice).await;
                            return;
                        }

                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            payload.len()
                        );
                        let _ = socket.write_all(hdr.as_bytes()).await;
                        let _ = socket.write_all(&payload).await;
                    });
                }
            }
        }
    });

    MockServer { port, shutdown_tx }
}

#[tokio::test]
async fn proxy_supports_200_206_seek_head_options_and_errors() {
    let payload: Arc<Vec<u8>> = Arc::new((0..128_000usize).map(|i| (i % 251) as u8).collect());
    let disconnected = Arc::new(AtomicBool::new(false));
    let range_hits = Arc::new(AtomicUsize::new(0));
    let upstream = start_mock_upstream(payload.clone(), disconnected, range_hits.clone()).await;

    let mut proxy = ProxyServer::start(ProxyConfig {
        connect_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_millis(300),
        pool_idle_timeout: Duration::from_secs(5),
    })
    .await
    .unwrap();
    let client = reqwest::Client::new();

    // 200 OK 且 video/mp4 规范化为 audio/mp4
    let url = proxy
        .proxy_url(
            &upstream.url("/video-audio.m4s"),
            Some("https://example.test/"),
        )
        .unwrap();
    let resp = client.get(&url).send().await.unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    assert_eq!(resp.headers().get("content-type").unwrap(), "audio/mp4");
    assert_eq!(resp.headers().get("accept-ranges").unwrap(), "bytes");
    assert_eq!(resp.bytes().await.unwrap().as_ref(), payload.as_slice());

    // 连续 Range 跳转（206）
    let seek_url = proxy.proxy_url(&upstream.url("/tone.wav"), None).unwrap();
    // 旧曲目的地址失效，也不能从回环接口指定任意上游。
    assert_eq!(client.get(&url).send().await.unwrap().status(), 400);
    let forged = format!(
        "http://127.0.0.1:{}/stream?url=https://example.test",
        proxy.port()
    );
    assert_eq!(client.get(forged).send().await.unwrap().status(), 400);
    assert_eq!(client.post(&seek_url).send().await.unwrap().status(), 405);
    for (header, expected_range, slice) in [
        ("bytes=0-1023", "bytes 0-1023/128000", &payload[0..=1023]),
        (
            "bytes=50000-65535",
            "bytes 50000-65535/128000",
            &payload[50000..=65535],
        ),
        (
            "bytes=120000-",
            "bytes 120000-127999/128000",
            &payload[120000..],
        ),
    ] {
        let r = client
            .get(&seek_url)
            .header("Range", header)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 206);
        assert_eq!(r.headers().get("content-type").unwrap(), "audio/wav");
        assert_eq!(r.headers().get("content-range").unwrap(), expected_range);
        assert_eq!(r.bytes().await.unwrap().as_ref(), slice);
    }
    assert_eq!(range_hits.load(Ordering::SeqCst), 3);

    // HEAD 与 OPTIONS
    let head = client.head(&seek_url).send().await.unwrap();
    assert_eq!(head.status().as_u16(), 200);
    assert_eq!(head.bytes().await.unwrap().len(), 0);

    let opts = client
        .request(reqwest::Method::OPTIONS, &seek_url)
        .send()
        .await
        .unwrap();
    assert_eq!(opts.status().as_u16(), 200);
    assert_eq!(
        opts.headers().get("access-control-allow-origin").unwrap(),
        "*"
    );

    // 非 200/206 状态透传且不返回错误正文
    let forbidden = client
        .get(proxy.proxy_url(&upstream.url("/forbidden"), None).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status().as_u16(), 403);
    assert!(forbidden.bytes().await.unwrap().is_empty());

    let range_err = client
        .get(
            proxy
                .proxy_url(&upstream.url("/range-error"), None)
                .unwrap(),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(range_err.status().as_u16(), 416);

    // 路径与参数校验
    let not_found = client
        .get(format!("http://127.0.0.1:{}/unknown", proxy.port()))
        .send()
        .await
        .unwrap();
    assert_eq!(not_found.status().as_u16(), 404);

    let bad_req = client
        .get(format!("http://127.0.0.1:{}/stream", proxy.port()))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_req.status().as_u16(), 400);

    // 上游超时返回 504
    let started = Instant::now();
    let timed_out = client
        .get(proxy.proxy_url(&upstream.url("/hang"), None).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(timed_out.status().as_u16(), 504);
    assert!(started.elapsed() < Duration::from_secs(2));

    proxy.shutdown().await;
    assert_eq!(
        normalize_audio_content_type(None, "https://example.test/a.flac"),
        "audio/flac"
    );
}

#[tokio::test]
async fn proxy_cancels_on_client_disconnect_and_shutdown() {
    let payload = Arc::new(vec![0u8; 64]);
    let disconnected = Arc::new(AtomicBool::new(false));
    let range_hits = Arc::new(AtomicUsize::new(0));
    let upstream = start_mock_upstream(payload, disconnected.clone(), range_hits).await;

    let mut proxy = ProxyServer::start(ProxyConfig {
        connect_timeout: Duration::from_secs(2),
        read_timeout: Duration::from_secs(5),
        pool_idle_timeout: Duration::from_secs(5),
    })
    .await
    .unwrap();
    let client = reqwest::Client::new();

    // 客户端断开后，代理停止读取并释放上游连接
    let resp = client
        .get(
            proxy
                .proxy_url(&upstream.url("/slow-stream"), None)
                .unwrap(),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    drop(resp);

    let wait_start = Instant::now();
    while !disconnected.load(Ordering::SeqCst) && wait_start.elapsed() < Duration::from_secs(2) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(disconnected.load(Ordering::SeqCst));

    // 进行中的慢请求在 shutdown 时立即终止
    let hang_url = proxy.proxy_url(&upstream.url("/hang"), None).unwrap();
    let req_task = tokio::spawn(async move { client.get(hang_url).send().await });
    tokio::time::sleep(Duration::from_millis(50)).await;

    let shut_start = Instant::now();
    proxy.shutdown().await;
    let res = req_task.await.unwrap();
    assert!(res.is_err());
    assert!(shut_start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn unm_helpers_and_audio_verification_work() {
    assert_eq!(clean_song_title("《晴天》 (Live)"), "晴天");
    assert_eq!(clean_song_title("【独家】《说好不哭》 (Live)"), "说好不哭");
    assert_eq!(
        strip_subtitles("Someone Like You (Live from the Royal Albert Hall) - Remastered"),
        "Someone Like You"
    );
    let (main_a, all_a, spaced_a) = parse_artists("周杰倫 (Jay Chou)/阿信");
    assert_eq!(main_a, "周杰倫");
    assert_eq!(spaced_a, "周杰倫 阿信");
    assert!(all_a.contains(&"Jay Chou".to_string()));

    let pq = parse_song_query("《說好不哭》 (Live)", "周杰倫");
    assert_eq!(pq.simp_main_title, "说好不哭");
    assert_eq!(pq.simp_main_artist, "周杰伦");
    assert!(pq.is_live);

    assert_eq!(
        ensure_safe_https_or_proxy("https://cdn.example.com/a.mp3", None).as_deref(),
        Some("https://cdn.example.com/a.mp3")
    );
    assert_eq!(
        ensure_safe_https_or_proxy("http://m8.music.126.net/a.mp3", None).as_deref(),
        Some("https://m8.music.126.net/a.mp3")
    );
    let proxy = ProxyServer::start(Default::default()).await.unwrap();
    let plain = "http://other.example.com/a.mp3?cdn=126.net";
    assert!(ensure_safe_https_or_proxy(plain, None).is_none());
    assert!(
        ensure_safe_https_or_proxy(plain, Some(&proxy))
            .unwrap()
            .starts_with(&format!("http://127.0.0.1:{}/stream?", proxy.port()))
    );
    assert!(ensure_safe_https_or_proxy("http://127.0.0.1/stream", Some(&proxy)).is_none());

    let payload = Arc::new(vec![0u8; 64]);
    let upstream = start_mock_upstream(
        payload,
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    )
    .await;
    let client = reqwest::Client::new();
    assert!(!verify_audio_url(&client, &upstream.url("/trial/clip.mp3"), Some(200)).await);
    assert!(!verify_audio_url(&client, &upstream.url("/small.mp3"), Some(200)).await);
    assert!(verify_audio_url(&client, &upstream.url("/full-song.mp3"), Some(200)).await);
}
