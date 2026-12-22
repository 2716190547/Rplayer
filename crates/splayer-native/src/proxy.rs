use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// 本地音频流代理配置
#[derive(Debug, Clone, Copy)]
pub struct ProxyConfig {
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
    pub pool_idle_timeout: Duration,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            read_timeout: Duration::from_secs(20),
            pool_idle_timeout: Duration::from_secs(30),
        }
    }
}

/// 独立于 Tauri 生命周期的本地音频流代理服务
///
/// 通过 `watch` 通道同时终止监听循环与进行中的转发连接，
/// 保证切歌、退出或重启时不会遗留悬挂任务。
pub struct ProxyServer {
    port: u16,
    shutdown_tx: watch::Sender<bool>,
    accept_task: Option<JoinHandle<()>>,
}

impl ProxyServer {
    /// 启动代理服务并绑定 `127.0.0.1` 随机端口
    pub async fn start(config: ProxyConfig) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let client = reqwest::Client::builder()
            .connect_timeout(config.connect_timeout)
            .read_timeout(config.read_timeout)
            .pool_idle_timeout(config.pool_idle_timeout)
            .build()
            .unwrap_or_default();

        let accept_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        let (mut socket, _) = match accepted {
                            Ok(res) => res,
                            Err(_) => break,
                        };
                        let client = client.clone();
                        let conn_shutdown = shutdown_rx.clone();
                        tokio::spawn(async move {
                            handle_client(&mut socket, client, conn_shutdown, config.read_timeout).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            port,
            shutdown_tx,
            accept_task: Some(accept_task),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// 构造指向当前代理实例的本地播放地址
    pub fn proxy_url(&self, target_url: &str, referer: Option<&str>) -> String {
        format_proxy_url(self.port, target_url, referer)
    }

    /// 通知服务停止监听并取消进行中的流转发，等待监听循环退出
    pub async fn shutdown(&mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(task) = self.accept_task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for ProxyServer {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

/// 将需要防盗链/特殊 MIME 的媒体地址包装为本地代理 URL
/// 采用 hex 编码传输 target_url 与 referer，避免 `&` 或特殊字符被截断。
/// `referer` 为 `None` 时不向上游发送 Referer，防盗链来源需显式传入。
pub fn format_proxy_url(port: u16, target_url: &str, referer: Option<&str>) -> String {
    if port == 0 {
        return target_url.to_string();
    }
    let mut url = format!(
        "http://127.0.0.1:{port}/stream?hex_url={}",
        hex::encode(target_url)
    );
    if let Some(referer) = referer {
        url.push_str("&hex_ref=");
        url.push_str(&hex::encode(referer));
    }
    url
}

async fn write_simple_response(socket: &mut TcpStream, status_line: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        status_line,
        body.len()
    );
    let _ = socket.write_all(header.as_bytes()).await;
    if !body.is_empty() {
        let _ = socket.write_all(body).await;
    }
}

fn parse_stream_params(query_str: &str) -> (String, Option<String>) {
    let mut target_url = String::new();
    let mut referer = None;

    for param in query_str.split('&') {
        let Some((key, val)) = param.split_once('=') else {
            continue;
        };
        if key == "hex_url" {
            if let Ok(bytes) = hex::decode(val)
                && let Ok(s) = String::from_utf8(bytes)
            {
                target_url = s;
            }
        } else if key == "hex_ref" {
            if let Ok(bytes) = hex::decode(val)
                && let Ok(s) = String::from_utf8(bytes)
            {
                referer = Some(s);
            }
        } else if key == "url" && target_url.is_empty() {
            target_url = urlencoding::decode(val).unwrap_or_default().to_string();
        } else if key == "ref" && referer.is_none() {
            referer = Some(urlencoding::decode(val).unwrap_or_default().to_string());
        }
    }

    (target_url, referer)
}

/// 将上游 MIME 规范化为音频类型，避免播放器把音视频分离流拒收为 `video/*`
pub fn normalize_audio_content_type(raw_ct: Option<&str>, target_url: &str) -> String {
    if let Some(ct) = raw_ct {
        if ct.contains("audio/") {
            return ct.to_string();
        }
        if ct.contains("video/mp4") || ct.contains("video/") {
            return "audio/mp4".to_string();
        }
    }
    let lower = target_url.to_lowercase();
    if lower.contains(".mp3") {
        "audio/mpeg".to_string()
    } else if lower.contains(".flac") {
        "audio/flac".to_string()
    } else if lower.contains(".wav") {
        "audio/wav".to_string()
    } else {
        "audio/mp4".to_string()
    }
}

async fn handle_client(
    socket: &mut TcpStream,
    client: reqwest::Client,
    mut shutdown_rx: watch::Receiver<bool>,
    read_timeout: Duration,
) {
    let mut req_bytes = Vec::with_capacity(4096);
    let mut read_buf = [0u8; 4096];
    while req_bytes.len() < 32768 {
        let read_res = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => return,
            res = socket.read(&mut read_buf) => res,
        };
        let n = match read_res {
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

    if method == "OPTIONS" {
        let cors_resp = "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        let _ = socket.write_all(cors_resp.as_bytes()).await;
        return;
    }

    if !uri.starts_with("/stream") {
        write_simple_response(socket, "404 Not Found", b"").await;
        return;
    }

    let query_str = uri.split_once('?').map(|(_, q)| q).unwrap_or("");
    let (target_url, referer) = parse_stream_params(query_str);
    if target_url.is_empty()
        || !(target_url.starts_with("http://") || target_url.starts_with("https://"))
    {
        write_simple_response(socket, "400 Bad Request", b"").await;
        return;
    }

    let mut range_header = None;
    for line in req_str.lines() {
        if line.len() > 6 && line[..6].eq_ignore_ascii_case("range:") {
            range_header = Some(line[6..].trim().to_string());
        }
    }

    let mut req_builder = client.get(&target_url).header("User-Agent", USER_AGENT);
    if let Some(referer) = referer {
        req_builder = req_builder.header("Referer", referer);
    }

    if let Some(ref r) = range_header {
        req_builder = req_builder.header("Range", r);
    }

    let upstream_send = tokio::select! {
        biased;
        _ = shutdown_rx.changed() => return,
        res = req_builder.send() => res,
    };

    let mut upstream_res = match upstream_send {
        Ok(res) => res,
        Err(e) => {
            let status = if e.is_timeout() {
                "504 Gateway Timeout"
            } else {
                "502 Bad Gateway"
            };
            write_simple_response(socket, status, e.to_string().as_bytes()).await;
            return;
        }
    };

    let status = upstream_res.status().as_u16();
    // 非 2xx/206 状态直接透传，避免把错误文本当成音频流交给解码器
    if !upstream_res.status().is_success() && status != 206 {
        let reason = upstream_res.status().canonical_reason().unwrap_or("Error");
        let status_line = format!("{status} {reason}");
        write_simple_response(socket, &status_line, b"").await;
        return;
    }

    let status_text = if status == 206 {
        "Partial Content"
    } else {
        "OK"
    };

    let content_range = upstream_res
        .headers()
        .get("content-range")
        .and_then(|h| h.to_str().ok())
        .map(str::to_string);
    let content_length = upstream_res
        .headers()
        .get("content-length")
        .and_then(|h| h.to_str().ok())
        .map(str::to_string);
    let content_type = normalize_audio_content_type(
        upstream_res
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok()),
        &target_url,
    );

    // 显式关闭长连接并宣告 Accept-Ranges，避免复用半关闭 socket 引发 ECONNRESET
    let mut header_str = format!(
        "HTTP/1.1 {status} {status_text}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: *\r\nAccept-Ranges: bytes\r\nContent-Type: {content_type}\r\nConnection: close\r\n"
    );
    if let Some(cr) = content_range {
        header_str.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    if let Some(cl) = content_length {
        header_str.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    header_str.push_str("\r\n");

    if socket.write_all(header_str.as_bytes()).await.is_err() {
        return;
    }

    if method == "HEAD" {
        return;
    }

    loop {
        let next_chunk = tokio::select! {
            biased;
            _ = shutdown_rx.changed() => break,
            res = tokio::time::timeout(read_timeout, upstream_res.chunk()) => res,
        };
        match next_chunk {
            Ok(Ok(Some(chunk))) => {
                if socket.write_all(&chunk).await.is_err() {
                    break;
                }
            }
            _ => break,
        }
    }
    let _ = socket.flush().await;
}
