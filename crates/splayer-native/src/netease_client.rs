//! 网易云原生客户端。
//! 复用 `splayer-core::netease` 的脱敏解析模型，所有错误与日志严禁输出原始 Cookie。

use aes::Aes128;
use cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use md5::{Digest, Md5};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use splayer_core::netease::{
    OnlineAlbum, OnlineArtist, OnlineTrack, PlaylistDetail, PlaylistSummary, QrCheckView,
    SearchPage, UserProfile, ensure_ok_code, has_music_u, parse_likelist, parse_login_status,
    parse_playlist_detail, parse_qr_check, parse_search_songs, parse_user_playlists, with_pic_size,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const EAPI_KEY: &[u8; 16] = b"e82ckenh8dichen8";
const DEFAULT_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
const IGNORED_COOKIE_ATTRS: &[&str] = &[
    "path", "expires", "domain", "samesite", "httponly", "max-age", "secure",
];

fn deserialize_u64_flex<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Value::deserialize(deserializer)?;
    match val {
        Value::Number(n) => Ok(n
            .as_u64()
            .or_else(|| n.as_f64().map(|f| f.max(0.0) as u64))
            .unwrap_or(0)),
        Value::String(s) => Ok(s.trim().parse::<u64>().unwrap_or(0)),
        _ => Ok(0),
    }
}

/// 解析 Cookie 字符串，过滤 `Set-Cookie` 属性字段。
pub fn parse_cookie_map(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for part in raw.split([';', ',']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() {
            continue;
        }
        let lower = key.to_ascii_lowercase();
        if IGNORED_COOKIE_ATTRS.contains(&lower.as_str()) {
            continue;
        }
        map.insert(key.to_string(), val.to_string());
    }
    map
}

/// 序列化 Cookie 键值对。
pub fn cookie_map_to_string(map: &BTreeMap<String, String>) -> String {
    map.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// 将新收到的 Cookie 或 `Set-Cookie` 合并进已有 Cookie。
pub fn merge_cookie_strings(existing: &str, incoming: &str) -> String {
    let mut map = parse_cookie_map(existing);
    for (k, v) in parse_cookie_map(incoming) {
        map.insert(k, v);
    }
    cookie_map_to_string(&map)
}

pub fn cover_key(url: &str) -> [u8; 32] {
    sha2::Sha256::digest(url.as_bytes()).into()
}

/// 规范化网易云图片或音频 URL，将 `http://` 升级为 `https://`。
pub fn normalize_https_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    }
}

/// EAPI AES-128-ECB + PKCS7 加密，与旧版 `src/bridge/neteaseCrypto.ts` 完全一致。
pub fn eapi_encrypt(uri: &str, payload: &Value) -> String {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let message = format!("nobody{uri}use{text}md5forencrypt");
    let mut hasher = Md5::new();
    hasher.update(message.as_bytes());
    let digest = hex::encode(hasher.finalize());
    let data = format!("{uri}-36cd479b6b5-{text}-36cd479b6b5-{digest}");

    let mut bytes = data.into_bytes();
    let pad_len = 16 - (bytes.len() % 16);
    bytes.resize(bytes.len() + pad_len, pad_len as u8);

    let cipher = Aes128::new(GenericArray::from_slice(EAPI_KEY));
    for chunk in bytes.as_chunks_mut::<16>().0 {
        cipher.encrypt_block(GenericArray::from_mut_slice(chunk));
    }
    hex::encode_upper(bytes)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudPage {
    pub tracks: Vec<OnlineTrack>,
    pub count: usize,
    pub size: u64,
    pub max_size: u64,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubArtistItem {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    pub album_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineLyricPayload {
    pub yrc: Option<String>,
    pub lrc: Option<String>,
    pub tlyric: Option<String>,
    pub romalrc: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    Network,
    Credentials,
    Restricted,
}

pub struct SongAudio {
    pub quality: Option<&'static str>,
    pub url: String,
    pub trial: bool,
}

impl SongAudio {
    fn parse(item: &Value) -> Option<Self> {
        let url = item.get("url")?.as_str()?.trim();
        if url.is_empty() {
            return None;
        }
        // 试听片段同样返回 200 和有效 URL，不能凭时长判断，短曲也可能只有 30 秒。
        let trial = item["freeTrialInfo"].is_object()
            || ["freeTimeTrialPrivilege", "freeTrialPrivilege"]
                .iter()
                .any(|key| {
                    item[*key]["remainTime"]
                        .as_i64()
                        .is_some_and(|time| time > 0)
                });
        Some(Self {
            url: normalize_https_url(url),
            trial,
            quality: match item["level"].as_str() {
                Some("standard") => Some("标准"),
                Some("higher") => Some("较高"),
                Some("exhigh") => Some("HQ"),
                Some("lossless") => Some("SQ"),
                Some("hires") => Some("Hi-Res"),
                Some("jyeffect") => Some("高清环绕声"),
                Some("sky") => Some("沉浸环绕声"),
                Some("jymaster") => Some("超清母带"),
                _ => None,
            },
        })
    }
}

#[derive(Clone)]
pub struct NeteaseClient {
    http: reqwest::Client,
    cookie: Arc<Mutex<String>>,
}

impl NeteaseClient {
    pub fn new(initial_cookie: String) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(DEFAULT_UA)
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|e| format!("init http client failed: {e}"))?;
        Ok(Self {
            http,
            cookie: Arc::new(Mutex::new(initial_cookie)),
        })
    }

    pub fn set_cookie(&self, cookie: String) {
        if let Ok(mut guard) = self.cookie.lock() {
            *guard = cookie;
        }
    }

    pub fn has_session(&self) -> bool {
        self.cookie.lock().map(|c| has_music_u(&c)).unwrap_or(false)
    }

    pub fn cookie_snapshot(&self) -> String {
        self.cookie.lock().map(|c| c.clone()).unwrap_or_default()
    }

    async fn request_eapi(&self, uri: &str, data: Map<String, Value>) -> Result<Value, String> {
        let (body, cookies) = self.eapi_response(uri, data).await?;
        if !cookies.is_empty()
            && let Ok(mut guard) = self.cookie.lock()
        {
            *guard = merge_cookie_strings(&guard, &cookies);
        }
        Ok(body)
    }

    // 扫码确认必须单独检查这一次响应下发的凭据，不能从历史 Cookie 推断成功。
    async fn eapi_response(
        &self,
        uri: &str,
        mut data: Map<String, Value>,
    ) -> Result<(Value, String), String> {
        let stored_cookie = self.cookie_snapshot();
        let mut cookie_map = parse_cookie_map(&stored_cookie);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);

        let mut header = Map::new();
        header.insert(
            "osver".into(),
            Value::String(
                cookie_map
                    .get("osver")
                    .cloned()
                    .unwrap_or_else(|| "Windows 10".to_string()),
            ),
        );
        header.insert(
            "deviceId".into(),
            Value::String(
                cookie_map
                    .get("deviceId")
                    .cloned()
                    .unwrap_or_else(|| "0000000000000000".to_string()),
            ),
        );
        header.insert(
            "os".into(),
            Value::String(
                cookie_map
                    .get("os")
                    .cloned()
                    .unwrap_or_else(|| "pc".to_string()),
            ),
        );
        header.insert(
            "appver".into(),
            Value::String(
                cookie_map
                    .get("appver")
                    .cloned()
                    .unwrap_or_else(|| "2.9.7".to_string()),
            ),
        );
        header.insert("versioncode".into(), Value::String("140".to_string()));
        header.insert(
            "__csrf".into(),
            Value::String(cookie_map.get("__csrf").cloned().unwrap_or_default()),
        );
        header.insert("channel".into(), Value::String("netease".to_string()));
        header.insert("requestId".into(), Value::String(format!("{now_ms}_0001")));
        if let Some(music_u) = cookie_map.get("MUSIC_U").cloned() {
            header.insert("MUSIC_U".into(), Value::String(music_u));
        }

        for (k, v) in &header {
            if let Some(s) = v.as_str() {
                cookie_map.insert(k.clone(), s.to_string());
            }
        }
        data.insert("header".into(), Value::Object(header));

        let params = eapi_encrypt(uri, &Value::Object(data));
        let path = uri.strip_prefix("/api").unwrap_or(uri);
        let url = format!("https://interface.music.163.com/eapi{path}");
        let cookie_header = cookie_map_to_string(&cookie_map);

        let resp = self
            .http
            .post(&url)
            .header("Cookie", cookie_header)
            .form(&[("params", params)])
            .send()
            .await
            .map_err(|e| format!("request {uri} failed: {e}"))?;

        let cookies = resp
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .fold(String::new(), |old, value| {
                merge_cookie_strings(&old, value)
            });
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| format!("read {uri} body failed: {e}"))?;
        if !status.is_success() {
            return Err(format!("request {uri} HTTP {status}"));
        }
        let body =
            serde_json::from_str(&text).map_err(|e| format!("parse {uri} json failed: {e}"))?;
        Ok((body, cookies))
    }

    pub async fn login_status(&self) -> Result<Option<UserProfile>, String> {
        let body = self
            .request_eapi("/api/w/nuser/account/get", Map::new())
            .await?;
        let text = body.to_string();
        parse_login_status(&text).map_err(|e| e.to_string())
    }

    pub async fn user_level(&self) -> Result<Option<u32>, String> {
        let body = self.request_eapi("/api/user/level", Map::new()).await?;
        Ok(body
            .get("data")
            .and_then(|d| d.get("level"))
            .and_then(Value::as_u64)
            .map(|v| v as u32))
    }

    pub async fn user_playlists(
        &self,
        uid: i64,
        limit: u64,
    ) -> Result<Vec<PlaylistSummary>, String> {
        let mut params = Map::new();
        params.insert("uid".into(), json!(uid));
        params.insert("limit".into(), json!(limit));
        params.insert("offset".into(), json!(0));
        let body = self.request_eapi("/api/user/playlist", params).await?;
        parse_user_playlists(&body.to_string())
    }

    pub async fn likelist(&self, uid: i64) -> Result<Vec<String>, String> {
        let mut params = Map::new();
        params.insert("uid".into(), json!(uid));
        let body = self.request_eapi("/api/song/like/get", params).await?;
        parse_likelist(&body.to_string())
    }

    pub async fn song_details(&self, ids: &[String]) -> Result<Vec<OnlineTrack>, String> {
        let mut out = Vec::new();
        for chunk in ids.chunks(200) {
            let c_items: Vec<Value> = chunk
                .iter()
                .filter_map(|id| id.parse::<i64>().ok().map(|n| json!({ "id": n })))
                .collect();
            if c_items.is_empty() {
                continue;
            }
            let mut params = Map::new();
            params.insert(
                "c".into(),
                json!(serde_json::to_string(&c_items).unwrap_or_default()),
            );
            let body = self.request_eapi("/api/v3/song/detail", params).await?;
            ensure_ok_code(
                body.get("code").and_then(Value::as_i64),
                body.get("message").and_then(Value::as_str),
                body.get("msg").and_then(Value::as_str),
            )?;
            if let Some(songs) = body.get("songs").and_then(Value::as_array) {
                for s in songs {
                    if let Some(track) = parse_song_value(s) {
                        out.push(track);
                    }
                }
            }
        }
        Ok(out)
    }

    /// 在打开歌单或同步红心时，按缺失 ID 分页请求，不向播放器发布乱序的中间结果。
    pub async fn playlist_detail(
        &self,
        id: &str,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<Option<PlaylistDetail>, String> {
        let mut params = Map::new();
        let pid: Value = id
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| json!(id));
        params.insert("id".into(), pid);
        params.insert("n".into(), json!(100_000));
        params.insert("s".into(), json!(8));
        let body = self.request_eapi("/api/v6/playlist/detail", params).await?;
        let Some(mut detail) = parse_playlist_detail(&body.to_string())? else {
            return Ok(None);
        };
        let total = detail.track_ids.len();
        if !detail.missing_track_ids.is_empty() {
            progress(detail.tracks.len(), total);
            for ids in detail.missing_track_ids.chunks(200) {
                detail.tracks.extend(self.song_details(ids).await?);
                progress(detail.tracks.len().min(total), total);
            }
            detail.order_tracks();
        }
        Ok(Some(detail))
    }

    // 详情请求可与退出并发，只读取响应体，避免旧请求回写会话。
    pub async fn artist_songs(
        &self,
        id: u64,
        offset: usize,
    ) -> Result<(Vec<OnlineTrack>, bool), String> {
        let mut params = Map::new();
        params.insert("id".into(), json!(id));
        params.insert("offset".into(), json!(offset));
        params.insert("limit".into(), json!(50));
        params.insert("order".into(), json!("hot"));
        let (body, _) = self.eapi_response("/api/v1/artist/songs", params).await?;
        parse_detail_songs(&body)
    }

    pub async fn album_songs(&self, id: u64) -> Result<Vec<OnlineTrack>, String> {
        let (body, _) = self
            .eapi_response(&format!("/api/v1/album/{id}"), Map::new())
            .await?;
        parse_detail_songs(&body).map(|(tracks, _)| tracks)
    }

    pub async fn recommend_songs(&self) -> Result<Vec<OnlineTrack>, String> {
        let body = self
            .request_eapi("/api/v3/discovery/recommend/songs", Map::new())
            .await?;
        ensure_ok_code(
            body.get("code").and_then(Value::as_i64),
            body.get("message").and_then(Value::as_str),
            body.get("msg").and_then(Value::as_str),
        )?;
        let tracks = body
            .get("data")
            .and_then(|d| d.get("dailySongs"))
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(parse_song_value).collect())
            .unwrap_or_default();
        Ok(tracks)
    }

    pub async fn user_cloud(&self, offset: u64, limit: u64) -> Result<CloudPage, String> {
        #[derive(Deserialize)]
        struct RawCloudItem {
            #[serde(default, rename = "simpleSong")]
            simple_song: Option<Value>,
        }
        #[derive(Deserialize)]
        struct RawCloudBody {
            #[serde(default)]
            code: Option<i64>,
            #[serde(default)]
            message: Option<String>,
            #[serde(default)]
            msg: Option<String>,
            #[serde(default)]
            data: Vec<RawCloudItem>,
            #[serde(default, deserialize_with = "deserialize_u64_flex")]
            count: u64,
            #[serde(default, deserialize_with = "deserialize_u64_flex")]
            size: u64,
            #[serde(default, rename = "maxSize", deserialize_with = "deserialize_u64_flex")]
            max_size: u64,
            #[serde(default, rename = "hasMore")]
            has_more: Option<bool>,
        }
        let mut params = Map::new();
        params.insert("offset".into(), json!(offset));
        params.insert("limit".into(), json!(limit));
        let body = self.request_eapi("/api/v1/cloud/get", params).await?;
        let raw: RawCloudBody = serde_json::from_value(body).map_err(|e| e.to_string())?;
        ensure_ok_code(raw.code, raw.message.as_deref(), raw.msg.as_deref())?;
        let tracks: Vec<OnlineTrack> = raw
            .data
            .into_iter()
            .filter_map(|item| item.simple_song.and_then(|v| parse_song_value(&v)))
            .map(|mut t| {
                t.cloud = Some(true);
                t
            })
            .collect();
        let has_more = raw
            .has_more
            .unwrap_or((offset + tracks.len() as u64) < raw.count);
        Ok(CloudPage {
            tracks,
            count: raw.count as usize,
            size: raw.size,
            max_size: raw.max_size,
            has_more,
        })
    }

    pub async fn album_sublist(
        &self,
        offset: u64,
        limit: u64,
    ) -> Result<(Vec<OnlineAlbum>, bool), String> {
        let mut params = Map::new();
        params.insert("offset".into(), json!(offset));
        params.insert("limit".into(), json!(limit));
        let body = self.request_eapi("/api/album/sublist", params).await?;
        ensure_ok_code(
            body.get("code").and_then(Value::as_i64),
            body.get("message").and_then(Value::as_str),
            body.get("msg").and_then(Value::as_str),
        )?;
        let items = body
            .get("data")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let id = v.get("id")?.as_i64()?.to_string();
                        let name = v.get("name")?.as_str()?.to_string();
                        let cover = with_pic_size(v.get("picUrl").and_then(Value::as_str), 240);
                        Some(OnlineAlbum { id, name, cover })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let has_more = body
            .get("hasMore")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok((items, has_more))
    }

    pub async fn artist_sublist(
        &self,
        offset: u64,
        limit: u64,
    ) -> Result<(Vec<SubArtistItem>, bool), String> {
        let mut params = Map::new();
        params.insert("offset".into(), json!(offset));
        params.insert("limit".into(), json!(limit));
        let body = self.request_eapi("/api/artist/sublist", params).await?;
        ensure_ok_code(
            body.get("code").and_then(Value::as_i64),
            body.get("message").and_then(Value::as_str),
            body.get("msg").and_then(Value::as_str),
        )?;
        let items = body
            .get("data")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let id = v.get("id")?.as_i64()?.to_string();
                        let name = v.get("name")?.as_str()?.to_string();
                        let cover = with_pic_size(v.get("picUrl").and_then(Value::as_str), 240);
                        let album_count = v.get("albumSize").and_then(Value::as_u64).unwrap_or(0);
                        Some(SubArtistItem {
                            id,
                            name,
                            cover,
                            album_count,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let has_more = body
            .get("hasMore")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok((items, has_more))
    }

    pub async fn toggle_like(&self, track_id: &str, like: bool) -> Result<(), String> {
        let mut params = Map::new();
        params.insert("alg".into(), json!("itembased"));
        params.insert("trackId".into(), json!(track_id));
        params.insert("like".into(), json!(like.to_string()));
        params.insert("time".into(), json!("3"));
        let body = self.request_eapi("/api/radio/like", params).await?;
        ensure_ok_code(
            body.get("code").and_then(Value::as_i64),
            body.get("message").and_then(Value::as_str),
            body.get("msg").and_then(Value::as_str),
        )
    }

    /// 添加或移除用户自建在线歌单中的单曲（`op` 取 `"add"` 或 `"del"`）。
    pub async fn playlist_manipulate_tracks(
        &self,
        op: &str,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<(), String> {
        let mut params = Map::new();
        params.insert("op".into(), json!(op));
        params.insert("pid".into(), json!(playlist_id));
        params.insert("trackIds".into(), json!(format!("[{track_id}]")));
        params.insert("imme".into(), json!("true"));
        let body = self
            .request_eapi("/api/playlist/manipulate/tracks", params)
            .await?;
        let code = body.get("code").and_then(Value::as_i64);
        if code == Some(502) {
            return Ok(());
        }
        ensure_ok_code(
            code,
            body.get("message").and_then(Value::as_str),
            body.get("msg").and_then(Value::as_str),
        )
    }

    pub async fn song_url(
        &self,
        song_id: &str,
        level: &str,
    ) -> Result<Option<SongAudio>, AudioError> {
        let mut params = Map::new();
        let ids_json = match song_id.parse::<i64>() {
            Ok(num) => format!("[{num}]"),
            Err(_) => json!([song_id]).to_string(),
        };
        params.insert("ids".into(), json!(ids_json));
        params.insert("level".into(), json!(level));
        params.insert("encodeType".into(), json!("flac"));
        let body = self
            .request_eapi("/api/song/enhance/player/url/v1", params)
            .await
            .map_err(|_| AudioError::Network)?;
        if splayer_core::netease::is_explicit_auth_failure(
            None,
            body["code"].as_i64(),
            body["msg"].as_str(),
            body["message"].as_str(),
            None,
        ) {
            return Err(AudioError::Credentials);
        }
        for code in [
            body["code"].as_i64(),
            body.pointer("/data/0/code").and_then(Value::as_i64),
        ] {
            match code {
                Some(301 | 401 | -101) => return Err(AudioError::Credentials),
                Some(403 | 404 | -110) => return Err(AudioError::Restricted),
                Some(200) | None => {}
                _ => return Err(AudioError::Network),
            }
        }
        Ok(body.pointer("/data/0").and_then(SongAudio::parse))
    }

    /// 公开只读接口，不附带账号 Cookie，也不合并响应中的凭据。
    pub async fn song_comments(
        &self,
        song_id: &str,
        offset: u64,
    ) -> Result<splayer_core::netease::CommentPage, String> {
        let id = song_id
            .parse::<u64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or("无效的歌曲 ID")?;
        let url = format!(
            "https://music.163.com/api/v1/resource/comments/R_SO_4_{id}?limit=20&offset={offset}"
        );
        let body = self
            .http
            .get(url)
            .header("Referer", "https://music.163.com/")
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| "评论请求失败")?
            .text()
            .await
            .map_err(|_| "评论读取失败")?;
        splayer_core::netease::parse_song_comments(&body, offset)
    }

    pub async fn song_lyric(&self, song_id: &str) -> Result<OnlineLyricPayload, String> {
        let mut params = Map::new();
        let tid: Value = song_id
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| json!(song_id));
        params.insert("id".into(), tid);
        params.insert("cp".into(), json!(false));
        for k in ["tv", "lv", "rv", "kv", "yv", "ytv", "yrv"] {
            params.insert(k.into(), json!(0));
        }
        let body = self.request_eapi("/api/song/lyric/v1", params).await?;
        let text = |field: &str| {
            body.get(field)
                .and_then(|o| o.get("lyric"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty())
        };
        Ok(OnlineLyricPayload {
            yrc: text("yrc"),
            lrc: text("lrc"),
            tlyric: text("tlyric"),
            romalrc: text("romalrc"),
        })
    }

    pub async fn cloudsearch(
        &self,
        keywords: &str,
        offset: u64,
        limit: u64,
    ) -> Result<SearchPage<OnlineTrack>, String> {
        let mut params = Map::new();
        params.insert("s".into(), json!(keywords));
        params.insert("type".into(), json!("1"));
        params.insert("limit".into(), json!(limit));
        params.insert("offset".into(), json!(offset));
        params.insert("total".into(), json!(true));
        let body = self.request_eapi("/api/cloudsearch/pc", params).await?;
        parse_search_songs(&body.to_string(), offset)
    }

    pub async fn login_qr_key(&self) -> Result<String, String> {
        let mut params = Map::new();
        params.insert("type".into(), json!(1));
        let body = self
            .request_eapi("/api/login/qrcode/unikey", params)
            .await?;
        body.get("unikey")
            .or_else(|| body.get("data").and_then(|d| d.get("unikey")))
            .and_then(Value::as_str)
            .filter(|key| !key.trim().is_empty())
            .map(str::to_string)
            .ok_or_else(|| "missing qr unikey".to_string())
    }

    pub async fn login_qr_check(&self, key: &str) -> Result<QrCheckView, String> {
        let mut params = Map::new();
        params.insert("key".into(), json!(key));
        params.insert("type".into(), json!(1));
        let (body, headers) = self
            .eapi_response("/api/login/qrcode/client/login", params)
            .await?;
        self.apply_qr_response(&body, &headers)
    }

    fn apply_qr_response(&self, body: &Value, headers: &str) -> Result<QrCheckView, String> {
        use splayer_core::netease::QrStatus;
        let mut view = parse_qr_check(&body.to_string()).map_err(|_| "扫码响应格式错误")?;
        let mut received = parse_cookie_map(body["cookie"].as_str().unwrap_or_default());
        received.extend(parse_cookie_map(headers));
        view.has_music_u = view.status == QrStatus::Confirmed
            && received.get("MUSIC_U").is_some_and(|v| !v.is_empty());
        let mut session = parse_cookie_map(&self.cookie_snapshot());
        session.remove("MUSIC_U");
        if !view.has_music_u {
            received.remove("MUSIC_U");
        }
        session.extend(received);
        self.set_cookie(cookie_map_to_string(&session));
        Ok(view)
    }

    pub async fn fetch_bytes(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let target = normalize_https_url(url);
        let mut resp = self
            .http
            .get(&target)
            .send()
            .await
            .map_err(|e| format!("download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("download HTTP {}", resp.status()));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            if chunk.len() > max_bytes - bytes.len() {
                return Err("封面文件过大".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return Err("封面文件为空".into());
        }
        Ok(bytes)
    }
}

/// 将单曲 JSON 转为 `OnlineTrack`（兼容 `/api/v3/song/detail`、日推与云盘 `simpleSong`）。
pub fn parse_song_value(v: &Value) -> Option<OnlineTrack> {
    let id = v.get("id")?.as_i64()?.to_string();
    let title = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("未命名曲目")
        .to_string();
    let artists: Vec<OnlineArtist> = v
        .get("ar")
        .or_else(|| v.get("artists"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    Some(OnlineArtist {
                        id: a.get("id").and_then(Value::as_i64).unwrap_or(0).to_string(),
                        name: a.get("name").and_then(Value::as_str)?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let album_val = v.get("al").or_else(|| v.get("album"));
    let raw_pic = album_val
        .and_then(|a| a.get("picUrl"))
        .and_then(Value::as_str)
        .or_else(|| v.get("picUrl").and_then(Value::as_str));
    let cover = with_pic_size(raw_pic, 180);
    let cover_original = with_pic_size(raw_pic, 1024);
    let album = album_val.and_then(|a| {
        Some(OnlineAlbum {
            id: a.get("id").and_then(Value::as_i64).unwrap_or(0).to_string(),
            name: a.get("name").and_then(Value::as_str)?.to_string(),
            cover: cover.clone(),
        })
    });
    let duration = v
        .get("dt")
        .or_else(|| v.get("duration"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let comment = v
        .get("alia")
        .or_else(|| v.get("alias"))
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .find(|s| !s.trim().is_empty())
        })
        .map(str::to_string);
    let quality = if let Some(hr) = v.get("hr").filter(|x| !x.is_null()) {
        Some(splayer_core::netease::OnlineQuality {
            codec: "flac".to_string(),
            sample_rate: hr.get("sr").and_then(Value::as_u64).unwrap_or(96_000) as u32,
            bits_per_sample: 24,
            bit_rate: hr.get("br").and_then(Value::as_u64).unwrap_or(0) as u32,
            channels: 2,
        })
    } else if let Some(sq) = v.get("sq").filter(|x| !x.is_null()) {
        Some(splayer_core::netease::OnlineQuality {
            codec: "flac".to_string(),
            sample_rate: sq.get("sr").and_then(Value::as_u64).unwrap_or(44_100) as u32,
            bits_per_sample: 16,
            bit_rate: sq.get("br").and_then(Value::as_u64).unwrap_or(0) as u32,
            channels: 2,
        })
    } else {
        v.get("h")
            .or_else(|| v.get("m"))
            .or_else(|| v.get("l"))
            .filter(|x| !x.is_null())
            .map(|m| splayer_core::netease::OnlineQuality {
                codec: "mp3".to_string(),
                sample_rate: m.get("sr").and_then(Value::as_u64).unwrap_or(44_100) as u32,
                bits_per_sample: 16,
                bit_rate: m.get("br").and_then(Value::as_u64).unwrap_or(0) as u32,
                channels: 2,
            })
    };
    Some(OnlineTrack {
        id,
        source: "netease".to_string(),
        title,
        comment,
        artists,
        album,
        duration,
        cover,
        cover_original,
        quality,
        fee: v.get("fee").and_then(Value::as_i64),
        cloud: v.get("pc").filter(|x| !x.is_null()).map(|_| true),
    })
}

fn parse_detail_songs(body: &Value) -> Result<(Vec<OnlineTrack>, bool), String> {
    ensure_ok_code(
        body["code"].as_i64(),
        body["message"].as_str(),
        body["msg"].as_str(),
    )?;
    let songs = body["songs"].as_array().ok_or("缺少歌曲列表")?;
    let tracks = songs
        .iter()
        .map(|s| parse_song_value(s).ok_or("缺少歌曲 ID"))
        .collect::<Result<Vec<_>, _>>()?;
    let more = !tracks.is_empty() && body["more"].as_bool().unwrap_or(false);
    Ok((tracks, more))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_audio_distinguishes_trial_from_short_tracks() {
        let mut item = json!({"url":"http://example.test/a","time":30040,"freeTrialInfo":{"start":0,"end":30}});
        assert!(SongAudio::parse(&item).unwrap().trial);
        item["freeTrialInfo"] = Value::Null;
        let short = SongAudio::parse(&item).unwrap();
        assert!(!short.trial);
        assert_eq!(short.url, "https://example.test/a");
        assert_eq!(short.quality, None);
        item["level"] = json!("exhigh");
        assert_eq!(SongAudio::parse(&item).unwrap().quality, Some("HQ"));
        item["freeTimeTrialPrivilege"] = json!({"remainTime":20});
        assert!(SongAudio::parse(&item).unwrap().trial);
        item["url"] = json!(" ");
        assert!(SongAudio::parse(&item).is_none());
    }

    #[test]
    fn detail_requires_rows_and_stops_at_an_empty_page() {
        assert!(parse_detail_songs(&json!({"code":403,"songs":[]})).is_err());
        assert!(parse_detail_songs(&json!({"code":200})).is_err());
        assert!(parse_detail_songs(&json!({"code":200,"songs":[{}]})).is_err());
        let (_, more) = parse_detail_songs(&json!({"code":200,"songs":[],"more":true})).unwrap();
        assert!(!more);
        let (tracks, more) = parse_detail_songs(
            &json!({"code":200,"songs":[{"id":42,"name":"sample"}],"more":true}),
        )
        .unwrap();
        assert!(more);
        assert_eq!(tracks[0].id, "42");
    }

    #[test]
    fn qr_only_accepts_credentials_from_the_confirming_response() {
        let client = NeteaseClient::new("MUSIC_U=old; NMTID=keep".into()).unwrap();
        for (code, body, headers, expected) in [
            (803, "", "", None),
            (801, "MUSIC_U=early", "", None),
            (802, "", "MUSIC_U=early", None),
            (800, "", "MUSIC_U=expired", None),
            (803, "", "MUSIC_U=head; HttpOnly", Some("head")),
            (803, "MUSIC_U=body", "", Some("body")),
            (
                803,
                "MUSIC_U=body; __csrf=token",
                "MUSIC_U=head",
                Some("head"),
            ),
            (803, "", "__csrf=token", None),
        ] {
            let view = client
                .apply_qr_response(&json!({"code":code,"cookie":body}), headers)
                .unwrap();
            assert_eq!(view.has_music_u, expected.is_some());
            let map = parse_cookie_map(&client.cookie_snapshot());
            assert_eq!(map.get("MUSIC_U").map(String::as_str), expected);
            assert_eq!(map["NMTID"], "keep");
            assert!(!format!("{view:?}").contains("MUSIC_U="));
        }
    }

    #[test]
    fn cookie_merge_ignores_attributes_and_updates_values() {
        let existing = "NMTID=old; MUSIC_U=abc; __csrf=111";
        let incoming = "MUSIC_U=xyz; Path=/; HttpOnly; Max-Age=3600";
        let merged = merge_cookie_strings(existing, incoming);
        assert!(merged.contains("MUSIC_U=xyz"));
        assert!(merged.contains("NMTID=old"));
        assert!(merged.contains("__csrf=111"));
        assert!(!merged.contains("Path="));
        assert!(!merged.contains("HttpOnly"));
    }

    #[test]
    fn eapi_encrypt_outputs_uppercase_hex_block_aligned() {
        let payload = json!({ "uid": 12345 });
        let out = eapi_encrypt("/api/user/playlist", &payload);
        assert_eq!(
            out,
            "B794DDEDF8B618087E534DC803FDE82C5E0023679BCAEF6A43314E846D0A2C02E45B1D9A3FE3F1B27CE1082CBC25EC67AC205DD4A63CDBF58CC48A3B3E150699D574292D9DC03839870A1960165A284CFD2473CFCDF9B2017F8CD604739742AB"
        );
    }
}
