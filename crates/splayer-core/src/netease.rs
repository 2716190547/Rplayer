//! 网易云账号与在线业务响应解析，独立于网络传输和凭据存储。
//! 导出类型与日志辅助函数均不保留原始 Cookie。

use serde::{Deserialize, Serialize};

/// 下架曲目可能把名称字段返回为 null，按空字符串容错，避免整个列表解析失败。
fn deserialize_nullable_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// 校验网易云业务状态码
pub fn ensure_ok_code(
    code: Option<i64>,
    message: Option<&str>,
    msg: Option<&str>,
) -> Result<(), String> {
    if code == Some(200) {
        return Ok(());
    }
    Err(message.or(msg).unwrap_or("").to_string())
}

/// 规范化封面地址并拼接目标像素尺寸
pub fn with_pic_size(url: Option<&str>, size: u32) -> Option<String> {
    let raw = url?.trim();
    if raw.is_empty() {
        return None;
    }
    let formatted = if let Some(rest) = raw.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        raw.to_string()
    };
    if !formatted.starts_with("https://")
        && !formatted.starts_with("tauri://")
        && !formatted.starts_with("asset://")
        && !formatted.contains('/')
    {
        return None;
    }
    if formatted.contains("?param=") {
        Some(formatted)
    } else {
        Some(format!("{formatted}?param={size}y{size}"))
    }
}

/// 判断 Cookie 字符串中是否包含非空的 `MUSIC_U`
pub fn has_music_u(cookie: &str) -> bool {
    cookie.split(';').any(|part| {
        let trimmed = part.trim();
        trimmed
            .strip_prefix("MUSIC_U=")
            .is_some_and(|val| !val.trim().is_empty())
    })
}

/// 将 Cookie 键值脱敏，供日志或错误上报安全使用
pub fn redact_cookie(cookie: &str) -> String {
    cookie
        .split(';')
        .filter_map(|part| {
            let trimmed = part.trim();
            let (key, _) = trimmed.split_once('=')?;
            let key = key.trim();
            if key.is_empty() {
                None
            } else {
                Some(format!("{key}=[REDACTED]"))
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// 仅在服务端明确要求登录时返回 `true`，避免弱网或 5xx 误清会话
pub fn is_explicit_auth_failure(
    status: Option<u16>,
    code: Option<i64>,
    msg: Option<&str>,
    message: Option<&str>,
    error_message: Option<&str>,
) -> bool {
    if code.or(status.map(i64::from)) == Some(301) {
        return true;
    }
    let combined = [msg, message, error_message]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let lower = combined.to_ascii_lowercase();

    const ZH_PATTERNS: &[&str] = &[
        "未登录",
        "需要登录",
        "请先登录",
        "登录失效",
        "登录已失效",
        "登录过期",
        "登录已过期",
        "登录状态失效",
        "登录状态已失效",
        "登录状态过期",
        "登录状态已过期",
        "登录凭据失效",
        "登录凭据已失效",
        "登录凭据过期",
        "登录凭据已过期",
    ];
    if ZH_PATTERNS.iter().any(|p| combined.contains(p)) {
        return true;
    }

    if lower.contains("need login")
        || lower.contains("need_login")
        || lower.contains("not login")
        || lower.contains("not_login")
        || lower.contains("login required")
    {
        return true;
    }

    let has_subject =
        lower.contains("login") || lower.contains("session") || lower.contains("cookie");
    let has_expired =
        lower.contains("expired") || lower.contains("invalid") || lower.contains("unauthori");
    has_subject && has_expired
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QrStatus {
    Expired,
    Waiting,
    Confirming,
    Confirmed,
    Unknown(i64),
}

impl QrStatus {
    pub fn from_code(code: i64) -> Self {
        match code {
            800 => Self::Expired,
            801 => Self::Waiting,
            802 => Self::Confirming,
            803 => Self::Confirmed,
            other => Self::Unknown(other),
        }
    }
}

/// 扫码轮询结果的脱敏视图：不携带原始 Cookie
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrCheckView {
    pub status: QrStatus,
    pub has_music_u: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub user_id: i64,
    pub nickname: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vip_type: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gender: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub province: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SessionState {
    Anonymous,
    Active { profile: UserProfile },
    Expired { reason: String },
}

impl SessionState {
    /// 根据接口失败信息决定是否把当前会话标为失效
    pub fn handle_failure(
        &mut self,
        status: Option<u16>,
        code: Option<i64>,
        msg: Option<&str>,
        message: Option<&str>,
        error_message: Option<&str>,
    ) -> bool {
        if is_explicit_auth_failure(status, code, msg, message, error_message) {
            let reason = msg
                .or(message)
                .or(error_message)
                .unwrap_or("auth_expired")
                .to_string();
            *self = Self::Expired { reason };
            true
        } else {
            false
        }
    }

    pub fn logout(&mut self) {
        *self = Self::Anonymous;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineArtist {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineAlbum {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineQuality {
    pub codec: String,
    pub sample_rate: u32,
    pub bits_per_sample: u32,
    pub bit_rate: u32,
    pub channels: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineTrack {
    pub id: String,
    pub source: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    pub artists: Vec<OnlineArtist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<OnlineAlbum>,
    pub duration: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_original: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<OnlineQuality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fee: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
    pub subscribed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub meta: PlaylistSummary,
    pub tracks: Vec<OnlineTrack>,
    pub track_ids: Vec<String>,
    pub missing_track_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Deserialize)]
struct RawQrCheck {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    cookie: Option<String>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url: Option<String>,
}

/// 解析扫码轮询响应（脱敏后仅保留是否含 `MUSIC_U`）
pub fn parse_qr_check(body: &str) -> Result<QrCheckView, serde_json::Error> {
    let raw: RawQrCheck = serde_json::from_str(body)?;
    Ok(QrCheckView {
        status: QrStatus::from_code(raw.code.unwrap_or(801)),
        has_music_u: raw.cookie.as_deref().is_some_and(has_music_u),
        nickname: raw.nickname,
        avatar_url: raw.avatar_url,
    })
}

#[derive(Deserialize)]
struct RawProfile {
    #[serde(default, rename = "userId")]
    user_id: Option<i64>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "avatarUrl")]
    avatar_url: Option<String>,
    #[serde(default, rename = "backgroundUrl")]
    background_url: Option<String>,
    #[serde(default)]
    signature: Option<String>,
    #[serde(default, rename = "vipType")]
    vip_type: Option<i64>,
    #[serde(default)]
    gender: Option<i64>,
    #[serde(default)]
    province: Option<i64>,
    #[serde(default)]
    city: Option<i64>,
}

#[derive(Deserialize)]
struct RawAccount {
    #[serde(default)]
    id: Option<i64>,
}

#[derive(Deserialize)]
struct RawLoginData {
    #[serde(default)]
    profile: Option<RawProfile>,
    #[serde(default)]
    account: Option<RawAccount>,
}

#[derive(Deserialize)]
struct RawLoginStatus {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    data: Option<RawLoginData>,
    #[serde(default)]
    profile: Option<RawProfile>,
    #[serde(default)]
    account: Option<RawAccount>,
}

/// 解析登录状态接口响应，未登录或非 200 时返回 `None`
pub fn parse_login_status(body: &str) -> Result<Option<UserProfile>, serde_json::Error> {
    let raw: RawLoginStatus = serde_json::from_str(body)?;
    if let Some(code) = raw.code
        && code != 200
    {
        return Ok(None);
    }
    let nested = raw.data.as_ref();
    let profile = nested.and_then(|d| d.profile.as_ref()).or(raw.profile.as_ref());
    let account = nested.and_then(|d| d.account.as_ref()).or(raw.account.as_ref());
    let Some(user_id) = profile.and_then(|p| p.user_id).or_else(|| account.and_then(|a| a.id)) else {
        return Ok(None);
    };
    Ok(Some(UserProfile {
        user_id,
        nickname: profile.and_then(|p| p.nickname.clone()).unwrap_or_default(),
        avatar_url: profile.and_then(|p| p.avatar_url.clone()),
        background_url: profile.and_then(|p| p.background_url.clone()),
        signature: profile.and_then(|p| p.signature.clone()),
        vip_type: profile.and_then(|p| p.vip_type),
        gender: profile.and_then(|p| p.gender),
        province: profile.and_then(|p| p.province),
        city: profile.and_then(|p| p.city),
    }))
}

#[derive(Deserialize)]
struct RawQuality {
    #[serde(default)]
    sr: Option<u32>,
    #[serde(default)]
    br: Option<u32>,
}

#[derive(Deserialize)]
struct RawArtist {
    id: i64,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    name: String,
}

#[derive(Deserialize)]
struct RawAlbum {
    id: i64,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    name: String,
    #[serde(default, rename = "picUrl")]
    pic_url: Option<String>,
}

#[derive(Deserialize)]
struct RawSong {
    id: i64,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    name: String,
    #[serde(default)]
    ar: Option<Vec<RawArtist>>,
    #[serde(default)]
    artists: Option<Vec<RawArtist>>,
    #[serde(default)]
    al: Option<RawAlbum>,
    #[serde(default)]
    album: Option<RawAlbum>,
    #[serde(default)]
    dt: Option<u64>,
    #[serde(default)]
    duration: Option<u64>,
    #[serde(default)]
    alia: Option<Vec<String>>,
    #[serde(default)]
    alias: Option<Vec<String>>,
    #[serde(default)]
    hr: Option<RawQuality>,
    #[serde(default)]
    sq: Option<RawQuality>,
    #[serde(default)]
    h: Option<RawQuality>,
    #[serde(default)]
    m: Option<RawQuality>,
    #[serde(default)]
    l: Option<RawQuality>,
    #[serde(default)]
    fee: Option<i64>,
    #[serde(default)]
    pc: Option<serde_json::Value>,
    #[serde(default, rename = "picUrl")]
    pic_url: Option<String>,
}

fn pick_quality(song: &RawSong) -> Option<OnlineQuality> {
    if let Some(hr) = &song.hr {
        return Some(OnlineQuality {
            codec: "flac".to_string(),
            sample_rate: hr.sr.unwrap_or(0).max(96_000),
            bits_per_sample: 24,
            bit_rate: hr.br.unwrap_or(0),
            channels: 2,
        });
    }
    if let Some(sq) = &song.sq {
        return Some(OnlineQuality {
            codec: "flac".to_string(),
            sample_rate: sq.sr.unwrap_or(0),
            bits_per_sample: 16,
            bit_rate: sq.br.unwrap_or(0),
            channels: 2,
        });
    }
    let mp3 = song.h.as_ref().or(song.m.as_ref()).or(song.l.as_ref())?;
    Some(OnlineQuality {
        codec: "mp3".to_string(),
        sample_rate: mp3.sr.unwrap_or(0),
        bits_per_sample: 16,
        bit_rate: mp3.br.unwrap_or(0),
        channels: 2,
    })
}

fn convert_song(song: RawSong) -> OnlineTrack {
    let quality = pick_quality(&song);
    let album = song.al.or(song.album);
    let raw_pic = album
        .as_ref()
        .and_then(|a| a.pic_url.as_deref())
        .or(song.pic_url.as_deref());
    let cover = with_pic_size(raw_pic, 180);
    let cover_original = with_pic_size(raw_pic, 1024);
    let artists = song
        .ar
        .or(song.artists)
        .unwrap_or_default()
        .into_iter()
        .map(|a| OnlineArtist {
            id: a.id.to_string(),
            name: a.name,
        })
        .collect();
    let comment = song
        .alia
        .or(song.alias)
        .and_then(|list| list.into_iter().find(|s| !s.trim().is_empty()));

    OnlineTrack {
        id: song.id.to_string(),
        source: "netease".to_string(),
        title: song.name,
        comment,
        artists,
        album: album.map(|a| OnlineAlbum {
            id: a.id.to_string(),
            name: a.name,
            cover: cover.clone(),
        }),
        duration: song.dt.or(song.duration).unwrap_or(0),
        cover,
        cover_original,
        quality,
        fee: song.fee,
        cloud: song.pc.map(|_| true),
    }
}

#[derive(Deserialize)]
struct RawSearchResult {
    #[serde(default)]
    songs: Vec<RawSong>,
    #[serde(default, rename = "songCount")]
    song_count: Option<u64>,
}

#[derive(Deserialize)]
struct RawSearchBody {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    result: Option<RawSearchResult>,
}

/// 解析云搜索单曲分页响应
pub fn parse_search_songs(
    body: &str,
    offset: u64,
) -> Result<SearchPage<OnlineTrack>, String> {
    let raw: RawSearchBody = serde_json::from_str(body).map_err(|e| e.to_string())?;
    ensure_ok_code(raw.code, raw.message.as_deref(), raw.msg.as_deref())?;
    let result = raw.result.unwrap_or(RawSearchResult {
        songs: Vec::new(),
        song_count: Some(0),
    });
    let items: Vec<OnlineTrack> = result.songs.into_iter().map(convert_song).collect();
    let total = result.song_count.unwrap_or(items.len() as u64);
    let has_more = offset.saturating_add(items.len() as u64) < total;
    Ok(SearchPage {
        items,
        total,
        has_more,
    })
}

#[derive(Deserialize)]
struct RawLikeList {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    ids: Vec<i64>,
}

/// 解析红心歌曲 ID 列表
pub fn parse_likelist(body: &str) -> Result<Vec<String>, String> {
    let raw: RawLikeList = serde_json::from_str(body).map_err(|e| e.to_string())?;
    ensure_ok_code(raw.code, raw.message.as_deref(), raw.msg.as_deref())?;
    Ok(raw.ids.into_iter().map(|id| id.to_string()).collect())
}

#[derive(Deserialize)]
struct RawCreator {
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default, rename = "userId")]
    user_id: Option<i64>,
}

#[derive(Deserialize)]
struct RawTrackId {
    id: i64,
}

#[derive(Deserialize)]
struct RawPlaylist {
    id: i64,
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    name: String,
    #[serde(default, rename = "coverImgUrl")]
    cover_img_url: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "trackCount")]
    track_count: Option<u64>,
    #[serde(default)]
    creator: Option<RawCreator>,
    #[serde(default, rename = "userId")]
    user_id: Option<i64>,
    #[serde(default)]
    subscribed: Option<bool>,
    #[serde(default)]
    tracks: Option<Vec<RawSong>>,
    #[serde(default, rename = "trackIds")]
    track_ids: Option<Vec<RawTrackId>>,
}

fn to_playlist_summary(raw: &RawPlaylist) -> PlaylistSummary {
    PlaylistSummary {
        id: raw.id.to_string(),
        name: raw.name.clone(),
        cover: with_pic_size(raw.cover_img_url.as_deref(), 180),
        description: raw.description.clone(),
        track_count: raw.track_count,
        owner: raw.creator.as_ref().and_then(|c| c.nickname.clone()),
        user_id: raw.user_id.or_else(|| raw.creator.as_ref().and_then(|c| c.user_id)),
        subscribed: raw.subscribed.unwrap_or(false),
    }
}

#[derive(Deserialize)]
struct RawUserPlaylists {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    playlist: Vec<RawPlaylist>,
}

/// 解析用户歌单列表
pub fn parse_user_playlists(body: &str) -> Result<Vec<PlaylistSummary>, String> {
    let raw: RawUserPlaylists = serde_json::from_str(body).map_err(|e| e.to_string())?;
    ensure_ok_code(raw.code, raw.message.as_deref(), raw.msg.as_deref())?;
    Ok(raw.playlist.iter().map(to_playlist_summary).collect())
}

#[derive(Deserialize)]
struct RawPlaylistDetailBody {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    playlist: Option<RawPlaylist>,
}

/// 解析歌单详情并计算尚未返回详情、需要补拉的 trackId 列表
pub fn parse_playlist_detail(body: &str) -> Result<Option<PlaylistDetail>, String> {
    let raw: RawPlaylistDetailBody = serde_json::from_str(body).map_err(|e| e.to_string())?;
    ensure_ok_code(raw.code, raw.message.as_deref(), raw.msg.as_deref())?;
    let Some(playlist) = raw.playlist else {
        return Ok(None);
    };
    let meta = to_playlist_summary(&playlist);
    let tracks: Vec<OnlineTrack> = playlist
        .tracks
        .unwrap_or_default()
        .into_iter()
        .map(convert_song)
        .collect();
    let mut track_ids: Vec<_> = playlist
        .track_ids
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.id.to_string())
        .collect();
    if track_ids.is_empty() {
        track_ids = tracks.iter().map(|t| t.id.clone()).collect();
    }
    let mut detail = PlaylistDetail {
        meta,
        track_ids,
        tracks,
        missing_track_ids: Vec::new(),
    };
    detail.order_tracks();
    Ok(Some(detail))
}

impl PlaylistDetail {
    /// 服务端补查可能乱序、漏项，且同一首歌可在原列表中出现多次。
    pub fn order_tracks(&mut self) {
        let by_id: std::collections::HashMap<_, _> = self
            .tracks
            .drain(..)
            .map(|track| (track.id.clone(), track))
            .collect();
        self.missing_track_ids.clear();
        for id in &self.track_ids {
            if let Some(track) = by_id.get(id) {
                self.tracks.push(track.clone());
            } else {
                self.missing_track_ids.push(id.clone());
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SongComment {
    pub id: u64,
    pub author: String,
    pub avatar: Option<String>,
    pub content: String,
    pub time_ms: Option<i64>,
    pub likes: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CommentPage {
    pub hot: Vec<SongComment>,
    pub latest: Vec<SongComment>,
    pub total: Option<u64>,
    pub next_offset: Option<u64>,
}

impl CommentPage {
    pub fn append(&mut self, page: Self) {
        let mut seen: std::collections::HashSet<_> = self.latest.iter().map(|c| c.id).collect();
        self.latest
            .extend(page.latest.into_iter().filter(|c| seen.insert(c.id)));
        self.total = page.total.or(self.total);
        self.next_offset = page.next_offset;
    }
}

pub fn parse_song_comments(body: &str, offset: u64) -> Result<CommentPage, String> {
    use serde_json::Value;

    fn number(v: &Value) -> Option<u64> {
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    }

    fn rows(values: &[Value]) -> Vec<SongComment> {
        let mut seen = std::collections::HashSet::new();
        values
            .iter()
            .filter_map(|v| {
                let id = number(&v["commentId"])?;
                let content = v["content"].as_str()?.trim();
                if content.is_empty() || !seen.insert(id) {
                    return None;
                }
                let user = &v["user"];
                Some(SongComment {
                    id,
                    author: user["nickname"].as_str().unwrap_or_default().to_owned(),
                    avatar: with_pic_size(user["avatarUrl"].as_str(), 64),
                    content: content.to_owned(),
                    time_ms: v["time"].as_i64(),
                    likes: number(&v["likedCount"]).unwrap_or_default(),
                })
            })
            .collect()
    }

    let data: Value = serde_json::from_str(body).map_err(|_| "评论响应格式错误")?;
    if number(&data["code"]) != Some(200) {
        return Err("评论请求失败".into());
    }
    let latest = data["comments"].as_array().ok_or("缺少评论列表")?;
    let total = number(&data["total"]);
    // offset 按服务端返回的原始行数推进，不能扣掉重复项、缺字段项或加上热评。
    let next = offset.saturating_add(latest.len() as u64);
    let more = data["more"]
        .as_bool()
        .unwrap_or_else(|| total.is_some_and(|n| next < n));
    Ok(CommentPage {
        hot: if offset == 0 {
            data["hotComments"]
                .as_array()
                .map(|a| rows(a))
                .unwrap_or_default()
        } else {
            Vec::new()
        },
        latest: rows(latest),
        total,
        next_offset: (more && next > offset).then_some(next),
    })
}

#[derive(Debug, Clone)]
pub struct LikeChange {
    pub track: std::sync::Arc<OnlineTrack>,
    pub like: bool,
}

impl LikeChange {
    // 服务端的红心 ID 可能比已加载的详情多，分别更新，避免丢失未加载的曲目。
    pub fn apply<T>(
        &self,
        ids: &mut Vec<String>,
        tracks: &mut Vec<T>,
        id_of: fn(&T) -> &str,
        convert: fn(std::sync::Arc<OnlineTrack>) -> T,
    ) {
        ids.retain(|id| id != &self.track.id);
        tracks.retain(|t| id_of(t) != self.track.id);
        if self.like {
            ids.insert(0, self.track.id.clone());
            tracks.insert(0, convert(self.track.clone()));
        }
    }
}
