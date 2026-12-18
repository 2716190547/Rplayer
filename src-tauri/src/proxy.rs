use std::sync::atomic::{AtomicU16, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

static PROXY_PORT: AtomicU16 = AtomicU16::new(0);

/// 获取当前代理服务端口
pub fn get_proxy_port() -> u16 {
    PROXY_PORT.load(Ordering::Relaxed)
}

/// 将需要防盗链/特殊 MIME 的媒体地址包装为本地代理 URL
/// 采用 hex 编码传输 target_url 与 referer，杜绝任何 & 或特殊字符被截断
pub fn get_proxy_url(target_url: &str, referer: Option<&str>) -> String {
    let port = get_proxy_port();
    if port == 0 {
        return target_url.to_string();
    }
    let ref_param = referer.unwrap_or("https://www.bilibili.com/");
    format!(
        "http://127.0.0.1:{}/stream?hex_url={}&hex_ref={}",
        port,
        hex::encode(target_url),
        hex::encode(ref_param)
    )
}


/// 启动嵌入式本地音频流代理服务
pub async fn start_audio_proxy() -> Result<u16, Box<dyn std::error::Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    PROXY_PORT.store(port, Ordering::Relaxed);

    tauri::async_runtime::spawn(async move {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .read_timeout(std::time::Duration::from_secs(20))
            .pool_idle_timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap_or_default();

        loop {
            let (mut socket, _) = match listener.accept().await {
                Ok(res) => res,
                Err(_) => break,
            };

            let client = client.clone();
            tauri::async_runtime::spawn(async move {
                handle_client(&mut socket, client).await;
            });
        }
    });

    Ok(port)
}

async fn handle_client(socket: &mut tokio::net::TcpStream, client: reqwest::Client) {
    let mut req_bytes = Vec::with_capacity(4096);
    let mut read_buf = [0u8; 4096];
    while req_bytes.len() < 32768 {
        let n = match socket.read(&mut read_buf).await {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        req_bytes.extend_from_slice(&read_buf[..n]);
        if req_bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    if req_bytes.is_empty() {
        return;
    }

    let req_str = String::from_utf8_lossy(&req_bytes);
    let first_line = req_str.lines().next().unwrap_or("");
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let uri = parts[1];

    // 处理浏览器跨域预检请求
    if method == "OPTIONS" {
        let cors_resp = "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        let _ = socket.write_all(cors_resp.as_bytes()).await;
        return;
    }

    if !uri.starts_with("/stream") {
        let not_found = "HTTP/1.1 404 Not Found\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        let _ = socket.write_all(not_found.as_bytes()).await;
        return;
    }

    let query_str = if let Some(idx) = uri.find('?') {
        &uri[idx + 1..]
    } else {
        ""
    };

    let mut target_url = String::new();
    let mut referer = "https://www.bilibili.com/".to_string();

    for param in query_str.split('&') {
        let kv: Vec<&str> = param.splitn(2, '=').collect();
        if kv.len() == 2 {
            let key = kv[0];
            let val = kv[1];
            if key == "hex_url" {
                if let Ok(bytes) = hex::decode(val) {
                    if let Ok(s) = String::from_utf8(bytes) {
                        target_url = s;
                    }
                }
            } else if key == "hex_ref" {
                if let Ok(bytes) = hex::decode(val) {
                    if let Ok(s) = String::from_utf8(bytes) {
                        referer = s;
                    }
                }
            } else if key == "url" && target_url.is_empty() {
                target_url = urlencoding::decode(val).unwrap_or_default().to_string();
            } else if key == "ref" && referer == "https://www.bilibili.com/" {
                referer = urlencoding::decode(val).unwrap_or_default().to_string();
            }
        }
    }

    if target_url.is_empty() {
        let bad_req = "HTTP/1.1 400 Bad Request\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        let _ = socket.write_all(bad_req.as_bytes()).await;
        return;
    }

    // 提取 Range 请求头，确保支持探针与快进快退拖动 Seek
    let mut range_header = None;
    for line in req_str.lines() {
        if line.to_lowercase().starts_with("range:") {
            if let Some(idx) = line.find(':') {
                range_header = Some(line[idx + 1..].trim().to_string());
            }
        }
    }

    let mut req_builder = client
        .get(&target_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .header("Referer", referer);

    if let Some(ref r) = range_header {
        req_builder = req_builder.header("Range", r);
    }

    let mut upstream_res = match req_builder.send().await {
        Ok(res) => res,
        Err(e) => {
            let err_resp = format!(
                "HTTP/1.1 502 Bad Gateway\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                e.to_string().len(),
                e
            );
            let _ = socket.write_all(err_resp.as_bytes()).await;
            return;
        }
    };

    let status = upstream_res.status().as_u16();
    // 若上游返回非 200 / 206 状态（如 403, 404, 416），直接透传 HTTP 状态，杜绝将错误文本作为音频流透传
    if !upstream_res.status().is_success() && status != 206 {
        let err_status_text = upstream_res.status().canonical_reason().unwrap_or("Error");
        let err_resp = format!(
            "HTTP/1.1 {} {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            status, err_status_text
        );
        let _ = socket.write_all(err_resp.as_bytes()).await;
        return;
    }

    let status_text = if status == 206 { "Partial Content" } else { "OK" };

    let content_range = upstream_res.headers().get("content-range").and_then(|h| h.to_str().ok()).map(|s| s.to_string());
    let content_length = upstream_res.headers().get("content-length").and_then(|h| h.to_str().ok()).map(|s| s.to_string());

    // 决定规范的音频 MIME 类型：作为专用音频播放代理，绝不向播放器输出 video/* 格式，优先规范为 audio/*
    let content_type = if let Some(ct) = upstream_res.headers().get("content-type").and_then(|h| h.to_str().ok()) {
        if ct.contains("audio/") {
            ct.to_string()
        } else if ct.contains("video/mp4") || ct.contains("video/") {
            "audio/mp4".to_string()
        } else if target_url.contains(".mp3") {
            "audio/mpeg".to_string()
        } else if target_url.contains(".flac") {
            "audio/flac".to_string()
        } else if target_url.contains(".m4a") || target_url.contains(".m4s") {
            "audio/mp4".to_string()
        } else {
            "audio/mp4".to_string()
        }
    } else if target_url.contains(".mp3") {
        "audio/mpeg".to_string()
    } else if target_url.contains(".flac") {
        "audio/flac".to_string()
    } else {
        "audio/mp4".to_string()
    };

    // 核心改进：明确设置 Connection: close，配合 Accept-Ranges: bytes，杜绝复用半关闭 socket 导致的 ECONNRESET
    let mut header_str = format!(
        "HTTP/1.1 {} {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nAccept-Ranges: bytes\r\nContent-Type: {}\r\nConnection: close\r\n",
        status, status_text, content_type
    );

    if let Some(cr) = content_range {
        header_str.push_str(&format!("Content-Range: {}\r\n", cr));
    }
    if let Some(cl) = content_length {
        header_str.push_str(&format!("Content-Length: {}\r\n", cl));
    }
    header_str.push_str("\r\n");

    if socket.write_all(header_str.as_bytes()).await.is_err() {
        return;
    }

    // 若为 HEAD 请求，仅发送头部即可返回
    if method == "HEAD" {
        return;
    }

    // 异步分片透传音频数据流
    while let Ok(Some(chunk)) = upstream_res.chunk().await {
        if socket.write_all(&chunk).await.is_err() {
            break;
        }
    }
    let _ = socket.flush().await;
}
