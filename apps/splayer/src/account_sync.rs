//! 桌面账号同步与原生平台在线曲目、评论请求。
//! 后台线程持有独立的 Tokio 运行时与 `NeteaseClient`，通过 `mpsc` + `Waker` 将结果投递回 UI，避免阻塞 GPU 渲染。

use crate::lyrics;
use splayer_core::netease::{CommentPage, OnlineAlbum, OnlineTrack, PlaylistSummary, UserProfile};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub track: OnlineTrack,
    pub started_at: u64,
    pub listened_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubArtistEntry {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    pub album_count: u64,
}

#[derive(Debug, Clone)]
pub struct AccountHydratePayload {
    pub profile: Option<UserProfile>,
    pub level: Option<u32>,
    pub playlists: Vec<PlaylistSummary>,
    pub liked_ids: Vec<String>,
    pub liked_tracks: Vec<OnlineTrack>,
    pub daily_songs: Vec<OnlineTrack>,
    pub cloud_tracks: Vec<OnlineTrack>,
    pub cloud_count: usize,
    pub cloud_size: u64,
    pub cloud_max_size: u64,
    pub sub_albums: Vec<OnlineAlbum>,
    pub sub_artists: Vec<SubArtistEntry>,
    pub history: Vec<HistoryEntry>,
    pub history_total: usize,
    pub search_history: Vec<String>,
    pub last_synced_at: Option<u64>,
}

pub use splayer_core::netease::LikeChange;

#[derive(Debug)]
pub enum QrState {
    Loading,
    Waiting(rune::Pixels),
    Confirming,
    Verifying,
    Expired,
    Failed,
    SaveFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailSource {
    Artist(u64),
    Album(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetailRequest {
    pub source: DetailSource,
    pub offset: usize,
    pub serial: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioPreference {
    Fast,
    #[default]
    Balanced,
    Quality,
}

#[derive(Clone)]
pub struct PlayRequest {
    pub preference: AudioPreference,
    pub request: splayer_core::requests::Request,
    pub track_id: String,
    pub cloud_id: Option<String>,
    pub title: String,
    pub artist: String,
    pub duration_secs: Option<u64>,
}

pub struct ResolvedAudio {
    pub provider: Option<&'static str>,
    pub url: String,
    pub source: AudioSource,
    pub quality: Option<&'static str>,
    pub lines: Vec<lyrics::Line>,
}

pub enum AccountCmd {
    LoadDetail(DetailRequest),
    StartQr(u64),
    CancelQr,
    Startup,
    ImportLegacy,
    ImportCookie(String),
    SyncAll,
    LoadPlaylistDetail(String),
    ToggleLike(LikeChange),
    AddToPlaylist {
        playlist_id: String,
        track: Arc<OnlineTrack>,
    },
    SearchOnline(String),
    Logout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentRequest {
    pub song_id: String,
    pub serial: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioSource {
    Original,
    Cloud,
    Fallback,
    Trial,
}

pub enum AccountEvent {
    PlaylistProgress(String, usize, usize),
    PlaylistFailed(String),
    Detail(DetailRequest, Result<(Vec<OnlineTrack>, bool), String>),
    Comments(CommentRequest, Result<CommentPage, String>),
    Qr(u64, QrState),
    LegacyAvailability(bool),
    SyncStatus {
        syncing: bool,
        message: String,
        error: Option<String>,
    },
    AccountHydrated(Box<AccountHydratePayload>),
    PlaylistDetailLoaded {
        playlist_id: String,
        tracks: Vec<OnlineTrack>,
    },
    OnlineSearchLoaded {
        query: String,
        tracks: Vec<OnlineTrack>,
    },
    OnlinePlay(
        splayer_core::requests::Request,
        Result<ResolvedAudio, &'static str>,
    ),
    OnlineLyrics(splayer_core::requests::Request, Vec<lyrics::Line>),
    LikeSaved,
    PlaylistTrackAdded {
        playlist_id: String,
        track_id: String,
    },
    PlaylistTrackAddFailed {
        playlist_id: String,
        track_id: String,
        error: String,
    },
    LikedTracksLoaded {
        ids: Vec<String>,
        tracks: Vec<OnlineTrack>,
        failed_change: Option<String>,
    },
    LoggedOut,
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    use rune::Waker;
    use splayer_core::netease::{PlaylistDetail, QrStatus, has_music_u};
    use splayer_native::{
        legacy_account::{
            AccountCache, clear_account_files, cover_cache_path, cover_key, load_account_cache,
            load_cookie, save_account_cache, save_cookie,
        },
        netease_client::{NeteaseClient, SubArtistItem},
    };
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    use splayer_native::legacy_account::{
        find_legacy_tauri_localstorage, read_legacy_localstorage,
    };
    #[cfg(any(target_os = "ios", target_os = "android"))]
    use splayer_native::legacy_account::RPLAYER_APP_ID;
    use std::{
        collections::HashSet,
        fs,
        path::PathBuf,
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
            mpsc::{self, Receiver, Sender},
        },
        thread,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

    pub struct AccountHandle {
        tx: UnboundedSender<AccountCmd>,
        pub(super) playback: tokio::sync::watch::Sender<Option<PlayRequest>>,
        pub(super) comments: tokio::sync::watch::Sender<Option<CommentRequest>>,
        active_qr: Arc<AtomicU64>,
        rx: Receiver<AccountEvent>,
        covers: Arc<OnceLock<CoverSource>>,
    }

    struct CoverSource {
        client: NeteaseClient,
        runtime: tokio::runtime::Handle,
        dir: PathBuf,
    }

    fn to_payload(cache: &AccountCache) -> Box<AccountHydratePayload> {
        Box::new(AccountHydratePayload {
            profile: cache.profile.clone(),
            level: cache.level,
            playlists: cache.playlists.clone(),
            liked_ids: cache.liked_ids.clone(),
            liked_tracks: cache.liked_tracks.clone(),
            daily_songs: cache.daily_songs.clone(),
            cloud_tracks: cache.cloud_tracks.clone(),
            cloud_count: cache.cloud_count,
            cloud_size: cache.cloud_size,
            cloud_max_size: cache.cloud_max_size,
            sub_albums: cache.sub_albums.clone(),
            sub_artists: cache
                .sub_artists
                .iter()
                .map(|a| SubArtistEntry {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    cover: a.cover.clone(),
                    album_count: a.album_count,
                })
                .collect(),
            history: cache
                .history
                .iter()
                .map(|h| HistoryEntry {
                    track: h.track.clone(),
                    started_at: h.started_at,
                    listened_ms: h.listened_ms,
                })
                .collect(),
            history_total: cache.history_total,
            search_history: cache.search_history.clone(),
            last_synced_at: cache.last_synced_at,
        })
    }

    fn send_event(tx: &Sender<AccountEvent>, wake: &Waker, evt: AccountEvent) {
        let _ = tx.send(evt);
        wake();
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn account_data_dir() -> Option<PathBuf> {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            return rune::dirs::AppDirs::new(RPLAYER_APP_ID)
                .map(|dirs| dirs.data().to_path_buf());
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            splayer_native::legacy_account::rplayer_data_dir()
        }
    }

    fn legacy_import_available() -> bool {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            return find_legacy_tauri_localstorage().is_some();
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            false
        }
    }

    fn persist_and_emit_cache(
        data_dir: &Option<PathBuf>,
        cache: &AccountCache,
        tx: &Sender<AccountEvent>,
        wake: &Waker,
    ) {
        if let Some(dir) = data_dir {
            let _ = save_account_cache(dir, cache);
        }
        send_event(tx, wake, AccountEvent::AccountHydrated(to_payload(cache)));
    }

    /// 用服务端 likelist 更新红心 ID 集合，尽量保留既有歌单顺序。
    /// 网易云 `/api/song/like/get` 返回顺序与歌单 `trackIds` 不同，不能直接覆写顺序。
    fn merge_liked_ids(current: &[String], fresh: Vec<String>) -> (Vec<String>, bool) {
        let mut fresh_set = HashSet::with_capacity(fresh.len());
        let fresh_unique: Vec<String> = fresh
            .into_iter()
            .filter(|id| fresh_set.insert(id.clone()))
            .collect();
        let current_set: HashSet<&str> = current.iter().map(String::as_str).collect();
        if current.len() == fresh_set.len()
            && current_set.len() == fresh_set.len()
            && fresh_set.iter().all(|id| current_set.contains(id.as_str()))
        {
            return (current.to_vec(), false);
        }
        // 新红心插在前面，仍在集合中的旧 ID 保持原有歌单顺序。
        let mut seen = HashSet::with_capacity(fresh_set.len());
        let mut merged: Vec<String> = fresh_unique
            .into_iter()
            .filter(|id| !current_set.contains(id.as_str()) && seen.insert(id.clone()))
            .collect();
        merged.extend(
            current
                .iter()
                .filter(|id| fresh_set.contains(id.as_str()) && seen.insert((*id).clone()))
                .cloned(),
        );
        (merged, true)
    }

    fn replace_liked_detail(cache: &mut AccountCache, detail: PlaylistDetail, fresh_ids: bool) {
        // 歌单详情的 trackIds 才是真实顺序；likelist 仅作集合校验，避免乱序覆盖。
        if !fresh_ids {
            cache.liked_ids = detail.track_ids;
        } else if !cache.liked_ids.is_empty() {
            let (merged, _) =
                merge_liked_ids(&detail.track_ids, std::mem::take(&mut cache.liked_ids));
            cache.liked_ids = merged;
        }
        // 刚取消最后一首时，歌单接口可能仍返回旧曲目。
        if cache.liked_ids.is_empty() {
            cache.liked_tracks.clear();
        } else if fresh_ids {
            let id_set: HashSet<&str> = cache.liked_ids.iter().map(String::as_str).collect();
            cache.liked_tracks = detail
                .tracks
                .into_iter()
                .filter(|t| id_set.contains(t.id.as_str()))
                .collect();
        } else {
            cache.liked_tracks = detail.tracks;
        }
        if let Some(pl) = cache.playlists.first_mut() {
            pl.track_count = Some(cache.liked_ids.len() as u64);
        }
    }

    fn liked_details_stale(cache: &AccountCache) -> bool {
        // 旧版本可能已写入乱序 ID，或保留过期、截断的详情。
        let mut ids: HashSet<_> = cache.liked_ids.iter().collect();
        if cache.liked_tracks.len() < ids.len()
            || cache.liked_tracks.iter().any(|t| !ids.remove(&t.id))
        {
            return true;
        }
        cache.liked_tracks.len() == cache.liked_ids.len()
            && cache
                .liked_ids
                .iter()
                .zip(&cache.liked_tracks)
                .any(|(id, t)| id != &t.id)
    }

    fn update_liked_cache(cache: &mut AccountCache, change: &LikeChange) {
        change.apply(
            &mut cache.liked_ids,
            &mut cache.liked_tracks,
            |t| &t.id,
            |t| (*t).clone(),
        );
        if let Some(pl) = cache.playlists.first_mut() {
            pl.track_count = Some(cache.liked_ids.len() as u64);
        }
    }

    async fn load_playlist(
        client: &NeteaseClient,
        id: &str,
        tx: &Sender<AccountEvent>,
        wake: &Waker,
    ) -> Result<PlaylistDetail, String> {
        send_event(tx, wake, AccountEvent::PlaylistProgress(id.into(), 0, 0));
        let result = client
            .playlist_detail(id, |shown, total| {
                send_event(
                    tx,
                    wake,
                    AccountEvent::PlaylistProgress(id.into(), shown, total),
                );
            })
            .await;
        match result {
            Ok(Some(detail)) if detail.missing_track_ids.is_empty() => Ok(detail),
            _ => {
                send_event(tx, wake, AccountEvent::PlaylistFailed(id.into()));
                Err("歌单详情未完整加载，请重试".into())
            }
        }
    }

    async fn sync_incremental(
        client: &NeteaseClient,
        data_dir: &Option<PathBuf>,
        cache: &mut AccountCache,
        tx: &Sender<AccountEvent>,
        wake: &Waker,
    ) {
        if !client.has_session() {
            return;
        }
        send_event(
            tx,
            wake,
            AccountEvent::SyncStatus {
                syncing: true,
                message: "正在检查账号增量更新…".to_string(),
                error: None,
            },
        );

        let now = now_secs();
        let last = cache.last_synced_at.unwrap_or(0);
        let stale_day =
            last == 0 || (now / 86_400) != (last / 86_400) || now.saturating_sub(last) > 6 * 3600;
        let stale_subs = last == 0 || now.saturating_sub(last) > 12 * 3600;
        let mut changed = false;
        let mut updated_parts = Vec::new();
        let mut errors = Vec::new();

        match client.login_status().await {
            Ok(Some(profile)) => {
                if cache.profile.as_ref() != Some(&profile) {
                    cache.profile = Some(profile);
                    changed = true;
                }
            }
            Ok(None) => {
                send_event(
                    tx,
                    wake,
                    AccountEvent::SyncStatus {
                        syncing: false,
                        message: "登录凭据已失效，请重新导入或登录".to_string(),
                        error: Some("服务端返回未登录状态".to_string()),
                    },
                );
                return;
            }
            Err(e) => errors.push(format!("账号状态：{e}")),
        }

        if let Ok(Some(lv)) = client.user_level().await
            && cache.level != Some(lv)
        {
            cache.level = Some(lv);
            changed = true;
        }

        let Some(uid) = cache.profile.as_ref().map(|p| p.user_id) else {
            send_event(
                tx,
                wake,
                AccountEvent::SyncStatus {
                    syncing: false,
                    message: "未能获取用户 ID".to_string(),
                    error: errors.first().cloned(),
                },
            );
            return;
        };

        // 1. 歌单摘要（轻量接口）
        if let Ok(list) = client.user_playlists(uid, 200).await
            && list != cache.playlists
        {
            cache.playlists = list;
            changed = true;
            updated_parts.push("歌单");
        }

        // 2. 红心 ID 集合变化或旧缓存详情/顺序不一致时，重新拉取喜欢歌单。
        let mut liked_changed = liked_details_stale(cache);
        let likes = client.likelist(uid).await;
        let fresh_ids = likes.is_ok();
        if let Ok(ids) = likes {
            let (merged, set_changed) = merge_liked_ids(&cache.liked_ids, ids);
            if set_changed {
                cache.liked_ids = merged;
                liked_changed = true;
                changed = true;
                updated_parts.push("红心");
            }
        }
        if liked_changed && let Some(liked_pid) = cache.playlists.first().map(|p| p.id.clone()) {
            match load_playlist(client, &liked_pid, tx, wake).await {
                Ok(detail) => {
                    replace_liked_detail(cache, detail, fresh_ids);
                    changed = true;
                }
                Err(e) => errors.push(format!("喜欢歌单：{e}")),
            }
        }

        // 3. 每日推荐：跨天/超过 6 小时/本地为空时更新。
        if cache.daily_songs.is_empty() || stale_day {
            match client.recommend_songs().await {
                Ok(songs) => {
                    if songs != cache.daily_songs {
                        cache.daily_songs = songs;
                        changed = true;
                        updated_parts.push("日推");
                    }
                }
                Err(e) => errors.push(format!("每日推荐：{e}")),
            }
        }

        // 4. 云盘：先探测 count + size，仅当有变化或缓存为空时拉取增量/全量。
        match client.user_cloud(0, 1).await {
            Ok(probe) => {
                let same_cloud = probe.count == cache.cloud_count
                    && probe.size == cache.cloud_size
                    && !cache.cloud_tracks.is_empty();
                if !same_cloud {
                    let prev_count = cache.cloud_count;
                    let mut cloud_all = Vec::new();
                    let mut offset = 0u64;
                    let existing_ids: HashSet<_> =
                        cache.cloud_tracks.iter().map(|t| &t.id).collect();
                    let only_added = probe.count > prev_count && !existing_ids.is_empty();
                    let mut hit_existing = false;
                    loop {
                        match client.user_cloud(offset, 200).await {
                            Ok(page) => {
                                cache.cloud_count = page.count;
                                cache.cloud_size = page.size;
                                cache.cloud_max_size = page.max_size;
                                let fetched = page.tracks.len();
                                for track in page.tracks {
                                    if only_added && existing_ids.contains(&track.id) {
                                        hit_existing = true;
                                        break;
                                    }
                                    cloud_all.push(track);
                                }
                                if hit_existing || !page.has_more || fetched < 200 || cloud_all.len() >= 20_000 {
                                    break;
                                }
                                offset += fetched as u64;
                            }
                            Err(e) => {
                                errors.push(format!("云盘：{e}"));
                                break;
                            }
                        }
                    }
                    if only_added && hit_existing && !cloud_all.is_empty() {
                        cloud_all.append(&mut cache.cloud_tracks);
                        let mut seen = HashSet::new();
                        cloud_all.retain(|t| seen.insert(t.id.clone()));
                        cloud_all.truncate(20_000);
                        cache.cloud_tracks = cloud_all;
                    } else if !cloud_all.is_empty() || cache.cloud_count == 0 {
                        let mut seen = HashSet::new();
                        cloud_all.retain(|t| seen.insert(t.id.clone()));
                        cache.cloud_tracks = cloud_all;
                    }
                    changed = true;
                    updated_parts.push("云盘");
                }
            }
            Err(e) => errors.push(format!("云盘探测：{e}")),
        }

        // 5. 订阅专辑与歌手：为空或超过 12 小时时增量检查。
        if (cache.sub_albums.is_empty() || stale_subs)
            && let Ok((albums, _)) = client.album_sublist(0, 100).await
            && albums != cache.sub_albums
        {
            cache.sub_albums = albums;
            changed = true;
            updated_parts.push("专辑");
        }
        if (cache.sub_artists.is_empty() || stale_subs)
            && let Ok((artists, _)) = client.artist_sublist(0, 100).await
            && artists != cache.sub_artists
        {
            cache.sub_artists = artists;
            changed = true;
            updated_parts.push("歌手");
        }

        if let Some(dir) = data_dir {
            let latest = client.cookie_snapshot();
            if has_music_u(&latest) {
                let _ = save_cookie(dir, &latest);
            }
        }

        cache.last_synced_at = Some(now);
        if changed {
            persist_and_emit_cache(data_dir, cache, tx, wake);
        } else if let Some(dir) = data_dir {
            let _ = save_account_cache(dir, cache);
        }

        let (msg, err) = if !errors.is_empty() {
            (
                format!("增量同步部分失败（{} 项）", errors.len()),
                Some(errors.join("；")),
            )
        } else if updated_parts.is_empty() {
            ("已是最新状态".to_string(), None)
        } else {
            (format!("已增量更新：{}", updated_parts.join(" · ")), None)
        };
        send_event(
            tx,
            wake,
            AccountEvent::SyncStatus {
                syncing: false,
                message: msg,
                error: err,
            },
        );
    }

    async fn sync_all(
        client: &NeteaseClient,
        data_dir: &Option<PathBuf>,
        cache: &mut AccountCache,
        tx: &Sender<AccountEvent>,
        wake: &Waker,
        verified: Option<UserProfile>,
    ) {
        if !client.has_session() {
            send_event(
                tx,
                wake,
                AccountEvent::SyncStatus {
                    syncing: false,
                    message: "未登录网易云账号".to_string(),
                    error: None,
                },
            );
            return;
        }
        send_event(
            tx,
            wake,
            AccountEvent::SyncStatus {
                syncing: true,
                message: "正在同步网易云账号数据…".to_string(),
                error: None,
            },
        );

        let mut errors = Vec::new();
        let profile = match verified {
            Some(profile) => Ok(Some(profile)),
            None => client.login_status().await,
        };
        match profile {
            Ok(Some(profile)) => {
                cache.profile = Some(profile);
            }
            Ok(None) => {
                send_event(
                    tx,
                    wake,
                    AccountEvent::SyncStatus {
                        syncing: false,
                        message: "登录凭据已失效，请重新导入或登录".to_string(),
                        error: Some("服务端返回未登录状态".to_string()),
                    },
                );
                return;
            }
            Err(e) => errors.push(format!("账号状态：{e}")),
        }

        let Some(uid) = cache.profile.as_ref().map(|p| p.user_id) else {
            send_event(
                tx,
                wake,
                AccountEvent::SyncStatus {
                    syncing: false,
                    message: "未能获取用户 ID".to_string(),
                    error: errors.first().cloned(),
                },
            );
            return;
        };

        // 登录已核验，先显示账号资料，等级和列表随下一次更新一起返回。
        persist_and_emit_cache(data_dir, cache, tx, wake);
        if let Ok(Some(lv)) = client.user_level().await {
            cache.level = Some(lv);
        }

        match client.user_playlists(uid, 200).await {
            Ok(list) => cache.playlists = list,
            Err(e) => errors.push(format!("歌单：{e}")),
        }
        let likes = client.likelist(uid).await;
        let fresh_ids = likes.is_ok();
        match likes {
            Ok(ids) => {
                let (merged, _) = merge_liked_ids(&cache.liked_ids, ids);
                cache.liked_ids = merged;
            }
            Err(e) => errors.push(format!("红心列表：{e}")),
        }
        match client.recommend_songs().await {
            Ok(songs) => cache.daily_songs = songs,
            Err(e) => errors.push(format!("每日推荐：{e}")),
        }

        // 云盘分批拉取全部曲目（设 20,000 安全上限防止异常分页死循环）。
        let mut cloud_all = Vec::new();
        let mut seen_cloud = HashSet::new();
        let mut offset = 0u64;
        loop {
            match client.user_cloud(offset, 200).await {
                Ok(page) => {
                    cache.cloud_count = page.count;
                    cache.cloud_size = page.size;
                    cache.cloud_max_size = page.max_size;
                    let fetched = page.tracks.len();
                    for track in page.tracks {
                        if seen_cloud.insert(track.id.clone()) {
                            cloud_all.push(track);
                        }
                    }
                    if !page.has_more || fetched < 200 || cloud_all.len() >= 20_000 {
                        break;
                    }
                    offset += fetched as u64;
                }
                Err(e) => {
                    errors.push(format!("云盘：{e}"));
                    break;
                }
            }
        }
        if !cloud_all.is_empty() || cache.cloud_count == 0 {
            cache.cloud_tracks = cloud_all;
        }

        if let Ok((albums, _)) = client.album_sublist(0, 100).await {
            cache.sub_albums = albums;
        }
        if let Ok((artists, _)) = client.artist_sublist(0, 100).await {
            cache.sub_artists = artists.into_iter().map(|a: SubArtistItem| a).collect();
        }

        // 自动拉取「我喜欢的音乐」歌单详情，保证红心页与首页立即可用。
        if let Some(liked_pid) = cache.playlists.first().map(|p| p.id.clone()) {
            match load_playlist(client, &liked_pid, tx, wake).await {
                Ok(detail) => {
                    replace_liked_detail(cache, detail, fresh_ids);
                }
                Err(e) => errors.push(format!("喜欢歌单：{e}")),
            }
        }

        // 同步期间服务端若下发了续期 Cookie，原子落盘。
        if let Some(dir) = data_dir {
            let latest = client.cookie_snapshot();
            if has_music_u(&latest) {
                let _ = save_cookie(dir, &latest);
            }
        }

        cache.last_synced_at = Some(now_secs());
        persist_and_emit_cache(data_dir, cache, tx, wake);

        let (msg, err) = if errors.is_empty() {
            (
                format!(
                    "已同步：{} 个歌单 · {} 首红心 · {} 首日推 · {} 首云盘",
                    cache.playlists.len(),
                    cache.liked_ids.len(),
                    cache.daily_songs.len(),
                    cache.cloud_count
                ),
                None,
            )
        } else {
            (
                format!("部分数据已同步（{} 项失败）", errors.len()),
                Some(errors.join("；")),
            )
        };
        send_event(
            tx,
            wake,
            AccountEvent::SyncStatus {
                syncing: false,
                message: msg,
                error: err,
            },
        );
    }

    fn apply_legacy_import(
        client: &NeteaseClient,
        data_dir: &Option<PathBuf>,
        cache: &mut AccountCache,
    ) -> Result<String, String> {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let legacy_path = find_legacy_tauri_localstorage()
                .ok_or_else(|| "未检测到旧版 SPlayer-Tauri 数据目录".to_string())?;
            let data = read_legacy_localstorage(&legacy_path)?;
            let Some(cookie) = data.cookie else {
                return Err("旧版数据中未找到有效的 MUSIC_U 登录凭据".to_string());
            };
            save_cookie(data_dir.as_deref().ok_or("账号目录不可用")?, &cookie)?;
            client.set_cookie(cookie);
            if let Some(profile) = data.profile {
                cache.profile = Some(profile);
            }
            if let Some(level) = data.level {
                cache.level = Some(level);
            }
            if !data.history.is_empty() {
                cache.history = data.history;
                cache.history_total = data.history_total;
            }
            if !data.search_history.is_empty() {
                cache.search_history = data.search_history;
            }
            Ok(format!(
                "已从旧版导入凭据与 {} 条听歌记录",
                cache.history_total
            ))
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            let _ = (client, data_dir, cache);
            Err("旧版导入仅支持桌面版".to_string())
        }
    }

    fn qr_pixels(key: &str) -> Result<rune::Pixels, QrState> {
        let url = format!(
            "https://music.163.com/login?codekey={}",
            urlencoding::encode(key)
        );
        let code = qrcode::QrCode::new(url).map_err(|_| QrState::Failed)?;
        // 四个模块的白色静区，预放大保证高 DPI 下模块边缘清晰。
        let side = (code.width() + 8) * 8;
        let mut rgba = vec![255; side * side * 4];
        for y in 32..side - 32 {
            for x in 32..side - 32 {
                if code[(x / 8 - 4, y / 8 - 4)] == qrcode::Color::Dark {
                    let i = (y * side + x) * 4;
                    rgba[i..i + 3].fill(0);
                }
            }
        }
        Ok(rune::Pixels::from_rgba(side as u32, side as u32, rgba))
    }

    async fn poll_qr(report: impl Fn(QrState)) -> Result<(String, UserProfile), QrState> {
        let client = NeteaseClient::new(String::new()).map_err(|_| QrState::Failed)?;
        let key = client.login_qr_key().await.map_err(|_| QrState::Failed)?;
        let pixels = qr_pixels(&key)?;
        report(QrState::Waiting(pixels.clone()));
        let mut last = QrStatus::Waiting;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let check = client
                .login_qr_check(&key)
                .await
                .map_err(|_| QrState::Failed)?;
            match check.status {
                QrStatus::Expired => return Err(QrState::Expired),
                QrStatus::Confirmed if check.has_music_u => {
                    report(QrState::Verifying);
                    let profile = client
                        .login_status()
                        .await
                        .ok()
                        .flatten()
                        .filter(|p| p.user_id > 0 && client.has_session())
                        .ok_or(QrState::Failed)?;
                    return Ok((client.cookie_snapshot(), profile));
                }
                QrStatus::Confirmed | QrStatus::Unknown(_) => return Err(QrState::Failed),
                status if status == last => continue,
                QrStatus::Waiting => report(QrState::Waiting(pixels.clone())),
                QrStatus::Confirming => report(QrState::Confirming),
            }
            last = check.status;
        }
    }

    fn commit_qr(
        active: &AtomicU64,
        id: u64,
        dir: Option<&std::path::Path>,
        client: &NeteaseClient,
        cookie: String,
    ) -> Result<bool, QrState> {
        // UI 在发送取消时立即作废编号，即便账号线程还在处理前一条命令。
        if active
            .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(false);
        }
        save_cookie(dir.ok_or(QrState::SaveFailed)?, &cookie).map_err(|_| QrState::SaveFailed)?;
        client.set_cookie(cookie);
        Ok(true)
    }

    impl AccountHandle {
        pub fn start(wake: Waker) -> Self {
            let (cmd_tx, mut cmd_rx) = unbounded_channel::<AccountCmd>();
            let (evt_tx, evt_rx) = mpsc::channel::<AccountEvent>();
            let (playback, audio_requests) = tokio::sync::watch::channel(None);
            let (comments, requests) = tokio::sync::watch::channel(None);

            let covers = Arc::new(OnceLock::new());
            let source = covers.clone();
            let active_qr = Arc::new(AtomicU64::new(0));
            let active = active_qr.clone();
            thread::Builder::new()
                .name("rplayer-netease-sync".to_string())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        return;
                    };
                    let data_dir = account_data_dir();
                    let initial_cookie = data_dir
                        .as_deref()
                        .and_then(load_cookie)
                        .unwrap_or_default();
                    let Ok(client) = NeteaseClient::new(initial_cookie) else {
                        return;
                    };
                    let mut cache = data_dir
                        .as_deref()
                        .and_then(load_account_cache)
                        .unwrap_or_default();
                    if let Some(dir) = &data_dir {
                        let _ = source.set(CoverSource {
                            client: client.clone(),
                            runtime: rt.handle().clone(),
                            dir: dir.clone(),
                        });
                    }

                    rt.block_on(async move {
                        tokio::spawn(online::playback(
                            client.clone(),
                            audio_requests,
                            evt_tx.clone(),
                            wake.clone(),
                        ));
                        tokio::spawn(online::comments(client.clone(), requests, evt_tx.clone(), wake.clone()));
                        let (qr_tx, mut qr_rx) = unbounded_channel::<(u64, String, UserProfile)>();
                        let mut qr_task: Option<tokio::task::JoinHandle<()>> = None;
                        loop {
                            let cmd = tokio::select! {
                                cmd = cmd_rx.recv() => match cmd { Some(cmd) => cmd, None => break },
                                Some((id, cookie, profile)) = qr_rx.recv() => {
                                    match commit_qr(&active, id, data_dir.as_deref(), &client, cookie) {
                                        Ok(true) => {
                                            cache = AccountCache::default();
                                            sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake, Some(profile)).await;
                                        }
                                        Ok(false) => {}
                                        Err(status) => send_event(&evt_tx, &wake, AccountEvent::Qr(id, status)),
                                    }
                                    continue;
                                }
                            };
                            if matches!(cmd, AccountCmd::StartQr(_) | AccountCmd::CancelQr | AccountCmd::Logout | AccountCmd::ImportCookie(_) | AccountCmd::ImportLegacy)
                                && let Some(task) = qr_task.take() {
                                task.abort();
                            }
                            match cmd {
                                AccountCmd::StartQr(id) => {
                                    if active.load(Ordering::Acquire) != id { continue; }
                                    let (events, wake, done) = (evt_tx.clone(), wake.clone(), qr_tx.clone());
                                    qr_task = Some(tokio::spawn(async move {
                                        let report = |status| send_event(&events, &wake, AccountEvent::Qr(id, status));
                                        match tokio::time::timeout(Duration::from_secs(180), poll_qr(report)).await {
                                            Ok(Ok((cookie, profile))) => { let _ = done.send((id, cookie, profile)); }
                                            Ok(Err(status)) => report(status),
                                            Err(_) => report(QrState::Expired),
                                        }
                                    }));
                                }
                                AccountCmd::CancelQr => {}
                                AccountCmd::Startup => {
                                    let legacy_ok = legacy_import_available();
                                    send_event(&evt_tx, &wake, AccountEvent::LegacyAvailability(legacy_ok));
                                    if cache.profile.is_some()
                                        || !cache.playlists.is_empty()
                                        || !cache.history.is_empty()
                                    {
                                        send_event(
                                            &evt_tx,
                                            &wake,
                                            AccountEvent::AccountHydrated(to_payload(&cache)),
                                        );
                                    }
                                    if !client.has_session() && legacy_ok {
                                        match apply_legacy_import(&client, &data_dir, &mut cache) {
                                            Ok(msg) => {
                                                persist_and_emit_cache(&data_dir, &cache, &evt_tx, &wake);
                                                send_event(
                                                    &evt_tx,
                                                    &wake,
                                                    AccountEvent::SyncStatus {
                                                        syncing: true,
                                                        message: msg,
                                                        error: None,
                                                    },
                                                );
                                            }
                                            Err(err) => {
                                                send_event(
                                                    &evt_tx,
                                                    &wake,
                                                    AccountEvent::SyncStatus {
                                                        syncing: false,
                                                        message: "未登录网易云账号".to_string(),
                                                        error: Some(err),
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    if client.has_session() {
                                        sync_incremental(&client, &data_dir, &mut cache, &evt_tx, &wake).await;
                                    }
                                }
                                AccountCmd::ImportLegacy => {
                                    match apply_legacy_import(&client, &data_dir, &mut cache) {
                                        Ok(msg) => {
                                            persist_and_emit_cache(&data_dir, &cache, &evt_tx, &wake);
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::SyncStatus {
                                                    syncing: true,
                                                    message: msg,
                                                    error: None,
                                                },
                                            );
                                            sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake, None).await;
                                        }
                                        Err(e) => {
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::SyncStatus {
                                                    syncing: false,
                                                    message: "从旧版导入失败".to_string(),
                                                    error: Some(e),
                                                },
                                            );
                                        }
                                    }
                                }
                                AccountCmd::ImportCookie(raw_cookie) => {
                                    let trimmed = raw_cookie.trim().to_string();
                                    if !has_music_u(&trimmed) {
                                        send_event(
                                            &evt_tx,
                                            &wake,
                                            AccountEvent::SyncStatus {
                                                syncing: false,
                                                message: "Cookie 缺少有效的 MUSIC_U 字段".to_string(),
                                                error: Some("请粘贴完整网易云 Cookie".to_string()),
                                            },
                                        );
                                        continue;
                                    }
                                    if !data_dir.as_deref().is_some_and(|dir| save_cookie(dir, &trimmed).is_ok()) {
                                        send_event(&evt_tx, &wake, AccountEvent::SyncStatus {
                                            syncing: false, message: "登录失败".into(), error: Some("无法保存登录凭据，请检查目录权限".into()),
                                        });
                                        continue;
                                    }
                                    client.set_cookie(trimmed);
                                    sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake, None).await;
                                }
                                AccountCmd::SyncAll => {
                                    sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake, None).await;
                                }
                                AccountCmd::LoadPlaylistDetail(pid) => {
                                    match load_playlist(&client, &pid, &evt_tx, &wake).await {
                                        Ok(detail) => {
                                            if cache.playlists.first().is_some_and(|p| p.id == pid) {
                                                replace_liked_detail(&mut cache, detail, false);
                                                if let Some(dir) = &data_dir {
                                                    let _ = save_account_cache(dir, &cache);
                                                }
                                                send_event(&evt_tx, &wake, AccountEvent::LikedTracksLoaded {
                                                    ids: cache.liked_ids.clone(),
                                                    tracks: cache.liked_tracks.clone(),
                                                    failed_change: None,
                                                });
                                                continue;
                                            }
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::PlaylistDetailLoaded {
                                                    playlist_id: pid,
                                                    tracks: detail.tracks,
                                                },
                                            );
                                        }
                                        Err(e) => {
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::SyncStatus {
                                                    syncing: false,
                                                    message: "加载歌单详情失败".to_string(),
                                                    error: Some(e),
                                                },
                                            );
                                        }
                                    }
                                }
                                AccountCmd::ToggleLike(change) => {
                                    let result = if client.has_session() {
                                        client.toggle_like(&change.track.id, change.like).await
                                    } else {
                                        Err("登录凭据已失效，请重新登录".to_string())
                                    };
                                    let event = match result {
                                        Ok(()) => {
                                            update_liked_cache(&mut cache, &change);
                                            if let Some(dir) = &data_dir {
                                                let _ = save_account_cache(dir, &cache);
                                            }
                                            AccountEvent::LikeSaved
                                        }
                                        Err(reason) => AccountEvent::LikedTracksLoaded {
                                            ids: cache.liked_ids.clone(),
                                            tracks: cache.liked_tracks.clone(),
                                            failed_change: Some(reason),
                                        },
                                    };
                                    send_event(&evt_tx, &wake, event);
                                }
                                AccountCmd::AddToPlaylist { playlist_id, track } => {
                                    let result = if client.has_session() {
                                        client
                                            .playlist_manipulate_tracks(
                                                "add",
                                                &playlist_id,
                                                &track.id,
                                            )
                                            .await
                                    } else {
                                        Err("登录凭据已失效，请重新登录".to_string())
                                    };
                                    let event = match result {
                                        Ok(()) => AccountEvent::PlaylistTrackAdded {
                                            playlist_id,
                                            track_id: track.id.clone(),
                                        },
                                        Err(error) => AccountEvent::PlaylistTrackAddFailed {
                                            playlist_id,
                                            track_id: track.id.clone(),
                                            error,
                                        },
                                    };
                                    send_event(&evt_tx, &wake, event);
                                }
                                AccountCmd::LoadDetail(req) => {
                                    let tx = evt_tx.clone();
                                    let wake = wake.clone();
                                    let client = client.clone();
                                    tokio::spawn(async move {
                                        send_event(&tx,&wake,online::detail(&client,req).await);
                                    });
                                }
                                AccountCmd::SearchOnline(query) => {
                                    send_event(&evt_tx, &wake, online::search(&client, query).await);
                                }
                                AccountCmd::Logout => {
                                    client.set_cookie(String::new());
                                    cache = AccountCache::default();
                                    let cleanup_error = data_dir
                                        .as_ref()
                                        .and_then(|dir| clear_account_files(dir).err());
                                    let legacy_ok = legacy_import_available();
                                    send_event(&evt_tx, &wake, AccountEvent::LegacyAvailability(legacy_ok));
                                    send_event(&evt_tx, &wake, AccountEvent::LoggedOut);
                                    if let Some(error) = cleanup_error {
                                        send_event(&evt_tx, &wake, AccountEvent::SyncStatus {
                                            syncing: false,
                                            message: "已退出登录，但本地账号文件清理失败".into(),
                                            error: Some(error),
                                        });
                                    }
                                }
                            }
                        }
                    });
                })
                .expect("spawn netease sync worker");

            Self {
                tx: cmd_tx,
                playback,
                comments,
                active_qr,
                rx: evt_rx,
                covers,
            }
        }

        // Rune 的有界工作池负责读盘和下载。像素随视图释放，移出视图的排队任务可取消。
        pub fn cover(&self, cache: &rune::ImageCache, url: &str, size: f32) -> Option<rune::Image> {
            let covers = self.covers.clone();
            let key = cover_key(url);
            let url = url.to_owned();
            let limits = rune::ImageLimits::new().with_max_encoded_bytes(8 * 1024 * 1024);
            Some(
                cache.fetch_keyed_scaled_with_limits(key, size, 2.0, limits, move |max| {
                    let source = covers
                        .get()
                        .ok_or_else(|| rune::ImageError("封面服务未就绪".into()))?;
                    let path = cover_cache_path(&source.dir, &key);
                    if let Ok(meta) = path.metadata()
                        && (1..=max as u64).contains(&meta.len())
                        && let Ok(bytes) = fs::read(&path)
                    {
                        return Ok(bytes.into());
                    }
                    let bytes = source
                        .runtime
                        .block_on(source.client.fetch_bytes(&url, max))
                        .map_err(rune::ImageError)?;
                    let _ = splayer_native::legacy_account::write_file_atomic(&path, &bytes);
                    Ok(bytes.into())
                }),
            )
        }

        pub fn send(&self, cmd: AccountCmd) -> bool {
            match &cmd {
                AccountCmd::StartQr(id) => self.active_qr.store(*id, Ordering::Release),
                AccountCmd::CancelQr
                | AccountCmd::Logout
                | AccountCmd::ImportCookie(_)
                | AccountCmd::ImportLegacy => self.active_qr.store(0, Ordering::Release),
                _ => {}
            }
            self.tx.send(cmd).is_ok()
        }

        pub fn drain(&self) -> Vec<AccountEvent> {
            self.rx.try_iter().collect()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::{LikedTab, PageId, Session, TrayCommand, catalog_row_from_online, view};
        use rune::{Env, Runtime};
        use splayer_core::netease::{parse_login_status, parse_playlist_detail};

        fn fixture() -> (
            Session,
            AccountCache,
            tokio::sync::mpsc::UnboundedReceiver<AccountCmd>,
        ) {
            let detail = parse_playlist_detail(
                r#"{"code":200,"playlist":{
                "id":7,"name":"我喜欢的音乐","trackCount":0,
                "tracks":[{"id":42,"name":"测试歌曲","ar":[{"id":1,"name":"歌手"}]}]
            }}"#,
            )
            .unwrap()
            .unwrap();
            let cache = AccountCache {
                profile: parse_login_status(
                    r#"{"code":200,"data":{"profile":{"userId":9,"nickname":"听众"}}}"#,
                )
                .unwrap(),
                playlists: vec![detail.meta],
                ..Default::default()
            };
            let (tx, commands) = unbounded_channel();
            let mut session = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
            session.account = Some(AccountHandle {
                tx,
                rx: mpsc::channel().1,
                playback: tokio::sync::watch::channel(None).0,
                comments: tokio::sync::watch::channel(None).0,
                active_qr: Default::default(),
                covers: Default::default(),
            });
            session.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            session.active_online_track = Some(catalog_row_from_online(
                detail.tracks.into_iter().next().unwrap(),
            ));
            (session, cache, commands)
        }

        fn playlist_session(
            count: usize,
        ) -> (Session, tokio::sync::watch::Receiver<Option<PlayRequest>>) {
            let (mut s, _, _) = fixture();
            s.motion_enabled = false;
            let base = s.active_online_track.take().unwrap().online_track.unwrap();
            let tracks: Vec<_> = (42..42 + count)
                .map(|i| OnlineTrack {
                    id: i.to_string(),
                    title: format!("歌曲 {i}"),
                    ..(*base).clone()
                })
                .collect();
            // 故意打乱 likelist 的顺序，队列应跟随歌单曲目顺序。
            let ids = tracks.iter().rev().map(|t| t.id.clone()).collect();
            s.load_online_likes(ids, tracks);
            let requests = s.account.as_ref().unwrap().playback.subscribe();
            (s, requests)
        }

        fn trial() -> ResolvedAudio {
            ResolvedAudio {
                provider: None,
                url: "file:///rplayer-test-preview.wav".into(),
                source: AudioSource::Trial,
                quality: None,
                lines: vec![],
            }
        }

        #[test]
        fn playlist_and_likes_click_build_queue_and_navigate_across_screens() {
            for liked in [true, false] {
                let (mut s, requests) = playlist_session(3);
                if liked {
                    s.pages.navigate(PageId::Liked);
                } else {
                    s.open_playlist("7");
                }
                let mut rt = Runtime::new(Some(s), view, (1120.0, 820.0), Env::new(false, 2.0));
                rt.on_key = crate::app().on_key;
                rt.frame(0.0);
                rt.click(if liked {
                    "oliked-row-43-1"
                } else {
                    "col-row-43-1"
                });
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "43");
                let s = rt.state.as_mut().unwrap();
                assert_eq!(s.hub.queue.current_index(), Some(1));
                assert_eq!(s.hub.queue.len(), 3);
                assert!(s.pages.history.is_empty());
                s.pages.liked_tab = LikedTab::Local;
                s.queue_open = true;
                rt.invalidate();
                rt.frame(0.1);
                assert!(rt.find("drawer-q-2").is_some());
                rt.click("drawer-q-2");
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "44");
                let s = rt.state.as_mut().unwrap();
                s.queue_open = false;
                s.pages.liked_tab = LikedTab::Online;
                rt.invalidate();
                rt.frame(0.1);
                rt.click(if liked {
                    "liked-play-all"
                } else {
                    "col-play-all"
                });
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "42");
                rt.key_with(
                    rune::KeyEvent {
                        key: rune::Key::Right,
                        mods: rune::Mods::SHIFT,
                    },
                    rune::PhysicalKeyCode::ArrowRight,
                    None,
                );
                rt.frame(0.016);
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "43");
                let s = rt.state.as_mut().unwrap();
                s.pages.navigate(PageId::Queue);
                s.pages.online_liked_tracks.clear();
                s.pages.playlists.clear();
                s.handle_tray_command(TrayCommand::Next);
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "44");
                rt.invalidate();
                rt.frame(0.1);
                rt.click("queue-row-0");
                assert_eq!(requests.borrow().as_ref().unwrap().track_id, "42");
            }
        }

        #[test]
        fn playlist_scroll_past_150_refresh_and_shuffle_preserve_selection() {
            let (mut s, requests) = playlist_session(10000);
            s.open_playlist("7");
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.frame(0.0);
            assert!(rt.find("col-row-192-150").is_none());
            rt.click("col-shuffle");
            assert!(rt.state.as_ref().unwrap().hub.queue.is_shuffled());
            rt.update(|_, tx| tx.scroll_into_view("col-row-192-150"));
            for _ in 0..16 {
                rt.frame(0.05);
            }
            assert!(rt.find("col-row-42-0").is_none());
            rt.click("col-row-192-150");
            let s = rt.state.as_mut().unwrap();
            assert_eq!(requests.borrow().as_ref().unwrap().track_id, "192");
            s.toggle_shuffle();
            assert_eq!(s.hub.queue.current_index(), Some(150));
            s.load_online_likes(vec![], vec![]);
            s.next_track();
            assert_eq!(requests.borrow().as_ref().unwrap().track_id, "193");
        }

        #[test]
        fn aba_stale_result_trial_skip_logout_and_failure_limit() {
            let (mut s, requests) = playlist_session(7);
            s.pages.navigate(PageId::Liked);
            s.play_list(crate::playback::ListAction::All);
            let first = s.playback.request;
            s.next_track();
            s.prev_track();
            let latest = s.playback.request;
            assert_ne!(first, latest);
            s.apply_account_event(AccountEvent::OnlinePlay(first, Ok(trial())));
            s.apply_account_event(AccountEvent::OnlinePlay(first, Err("旧失败")));
            assert!(s.playback.resolving && s.modal_kind.is_none() && s.modal.is_none());
            s.apply_account_event(AccountEvent::OnlinePlay(latest, Ok(trial())));
            assert_eq!(s.modal_kind, Some(crate::ModalKind::Trial));
            assert!(s.online_source.is_none());
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.frame(0.0);
            rt.click("trial-next");
            let s = rt.state.as_mut().unwrap();
            assert_eq!(requests.borrow().as_ref().unwrap().track_id, "43");
            for n in 0..5 {
                let result = if n == 0 {
                    Err("网络失败")
                } else {
                    Ok(trial())
                };
                s.apply_account_event(AccountEvent::OnlinePlay(s.playback.request, result));
                assert!(s.modal_kind.is_none());
                s.playback.now += 1000;
                assert_eq!(s.update_playback(), n < 4);
            }
            assert_eq!(s.current_track_id(), "47");
            assert!(s.pages.history.is_empty());
            s.next_track();
            let pending = s.playback.request;
            s.send_account_cmd(AccountCmd::Logout);
            assert!(requests.borrow().is_none());
            s.apply_account_event(AccountEvent::OnlinePlay(pending, Ok(trial())));
            assert!(s.modal_kind.is_none() && s.active_online_track.is_none());
        }

        #[test]
        fn retry_incomplete_playlist_keeps_origin_and_trial_requires_confirmation() {
            let (mut s, _, mut commands) = fixture();
            let audio = s.account.as_ref().unwrap().playback.subscribe();
            let track = s.active_online_track.take().unwrap().online_track.unwrap();
            s.load_online_likes(vec!["42".into()], vec![]);
            s.open_playlist("7");
            assert!(matches!(
                commands.try_recv(),
                Ok(AccountCmd::LoadPlaylistDetail(_))
            ));
            s.apply_account_event(AccountEvent::PlaylistFailed("7".into()));
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.frame(0.0);
            rt.click("col-play-all");
            assert!(audio.borrow().is_none());
            rt.click("col-refresh");
            assert!(matches!(
                commands.try_recv(),
                Ok(AccountCmd::LoadPlaylistDetail(_))
            ));
            let s = rt.state.as_mut().unwrap();
            s.apply_account_event(AccountEvent::LikedTracksLoaded {
                ids: vec!["42".into()],
                tracks: vec![(*track).clone()],
                failed_change: None,
            });
            assert!(s.playlist_loads.is_empty());
            s.play_list(crate::playback::ListAction::All);
            s.apply_account_event(AccountEvent::OnlinePlay(s.playback.request, Ok(trial())));
            assert!(s.online_source.is_none() && s.pages.history.is_empty());
            s.accept_trial();
            assert_eq!(s.online_source, Some(AudioSource::Trial));
            assert!(s.playback.quality.is_none());
            s.audio.state = rune::PlayerState::Playing;
            s.update_playback();
            assert_eq!(s.pages.history.len(), 1);
            let mut local = s.pages.library[0].clone();
            local.id = "42".into();
            assert!(!s.is_current_row(&local));
            s.pages.record_history(local);
            assert_eq!(s.pages.history.len(), 2);
        }

        #[test]
        fn detail_pagination_retries_and_ignores_replaced_or_logged_out_requests() {
            let (mut s, _, mut commands) = fixture();
            let mut next = || match commands.try_recv().unwrap() {
                AccountCmd::LoadDetail(req) => req,
                _ => panic!("expected detail"),
            };
            let song = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .as_ref()
                .unwrap()
                .as_ref()
                .clone();
            s.open_detail(DetailSource::Album(1), "album", None);
            let old = next();
            s.open_detail(DetailSource::Artist(1), "artist", None);
            let first = next();
            s.apply_account_event(AccountEvent::Detail(old, Ok((vec![song.clone()], false))));
            assert!(s.detail.as_ref().unwrap().tracks.is_empty());
            s.apply_account_event(AccountEvent::Detail(first, Ok((vec![song.clone()], true))));
            s.load_detail();
            s.load_detail();
            let second = next();
            assert_eq!(second.offset, 1);
            s.apply_account_event(AccountEvent::Detail(second, Err("offline".into())));
            assert_eq!(s.detail.as_ref().unwrap().tracks.len(), 1);
            s.load_detail();
            let retry = next();
            assert_eq!(retry.offset, 1);
            assert_ne!(retry.serial, second.serial);
            let mut another = song.clone();
            another.id = "99".into();
            s.apply_account_event(AccountEvent::Detail(
                retry,
                Ok((vec![song, another], false)),
            ));
            assert_eq!(s.detail.as_ref().unwrap().tracks.len(), 2);
            assert_eq!(s.current_track_id(), "42");
            let mut rt = Runtime::new(Some(s), view, (393.0, 852.0), Env::new(false, 2.0));
            rt.frame(0.0);
            assert!(rt.find("detail-track-99").is_some());
            let s = rt.state.as_mut().unwrap();
            s.open_detail(DetailSource::Album(3), "other", None);
            let last = next();
            s.apply_account_event(AccountEvent::LoggedOut);
            s.apply_account_event(AccountEvent::Detail(last, Ok((vec![], false))));
            assert!(s.detail.is_none());
            assert_eq!(s.pages.page, PageId::Home);
        }

        #[test]
        fn qr_only_commits_current_attempt_once_and_reports_save_failure() {
            let dir = std::env::temp_dir().join(format!(
                "rplayer-qr-{}-{}",
                std::process::id(),
                now_secs()
            ));
            let active = AtomicU64::new(2);
            let client = NeteaseClient::new(String::new()).unwrap();
            let commit = |id, dir| commit_qr(&active, id, dir, &client, "MUSIC_U=test".to_owned());
            assert!(!commit(1, Some(&dir)).unwrap());
            assert!(!client.has_session());
            assert!(matches!(commit(2, None), Err(QrState::SaveFailed)));
            assert!(!client.has_session());
            active.store(3, Ordering::Release);
            assert!(commit(3, Some(&dir)).unwrap());
            assert!(client.has_session());
            assert!(load_cookie(&dir).is_some_and(|c| has_music_u(&c)));
            assert!(!commit(3, Some(&dir)).unwrap());
            clear_account_files(&dir).unwrap();
            fs::remove_dir(dir).unwrap();
        }

        #[test]
        fn logout_cleanup_failure_stays_visible_after_session_reset() {
            let (mut s, _, _) = fixture();
            s.apply_account_event(AccountEvent::LoggedOut);
            s.apply_account_event(AccountEvent::SyncStatus {
                syncing: false,
                message: "已退出登录，但本地账号文件清理失败".into(),
                error: Some("account_cookie.txt: permission denied".into()),
            });
            assert!(!s.pages.is_logged_in());
            assert_eq!(s.pages.sync_status, "已退出登录，但本地账号文件清理失败");
            assert_eq!(
                s.pages.sync_error.as_deref(),
                Some("account_cookie.txt: permission denied")
            );
        }

        #[test]
        fn qr_modal_refresh_cancel_and_existing_methods() {
            let (mut s, _, mut cmds) = fixture();
            s.apply_account_event(AccountEvent::LoggedOut);
            s.modal_kind = Some(crate::ModalKind::Login);
            s.motion_enabled = false;
            let mut rt = Runtime::new(Some(s), view, (390.0, 580.0), Env::new(false, 2.0));
            rt.on_key = crate::app().on_key;
            rt.frame(0.0);
            rt.click("login-qr");
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::StartQr(1))));
            rt.state
                .as_mut()
                .unwrap()
                .apply_account_event(AccountEvent::Qr(
                    1,
                    QrState::Waiting(qr_pixels("fixture").unwrap()),
                ));
            rt.invalidate();
            rt.frame(0.4);
            assert!(rt.find("login-qr-code").is_some());
            for status in [QrState::Confirming, QrState::Expired] {
                rt.state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::Qr(1, status));
                rt.invalidate();
                rt.frame(0.4);
                assert!(rt.find("login-qr-code").is_none());
            }
            rt.click("login-qr-refresh");
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::StartQr(2))));
            let s = rt.state.as_mut().unwrap();
            s.apply_account_event(AccountEvent::Qr(1, QrState::Verifying));
            assert!(matches!(s.qr, Some(QrState::Loading)));
            s.apply_account_event(AccountEvent::Qr(2, QrState::Failed));
            rt.invalidate();
            rt.frame(0.4);
            rt.click("login-methods");
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::CancelQr)));
            rt.state
                .as_mut()
                .unwrap()
                .apply_account_event(AccountEvent::Qr(2, QrState::Confirming));
            assert!(rt.state.as_ref().unwrap().qr.is_none());
            rt.click("login-import-legacy");
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::ImportLegacy)));
            rt.set_keyboard_inset(300.0);
            rt.invalidate();
            rt.frame(0.016);
            let ([_, submit_y, _, submit_h], _) = rt.presented("login-cookie-submit").unwrap();
            assert!(submit_y + submit_h <= 280.0, "Cookie submit should stay above the keyboard");
            rt.state
                .as_mut()
                .unwrap()
                .cookie_input
                .replace_text("MUSIC_U=test");
            rt.click("login-cookie-submit");
            assert!(matches!(cmds.try_recv(),Ok(AccountCmd::ImportCookie(c)) if has_music_u(&c)));
            assert!(rt.state.as_ref().unwrap().cookie_input.text.is_empty());
            rt.click("login-qr");
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::StartQr(3))));
            rt.key(rune::Key::Escape.into());
            rt.frame(0.016);
            assert!(matches!(cmds.try_recv(), Ok(AccountCmd::CancelQr)));
            assert!(rt.state.as_ref().unwrap().modal_kind.is_none());
        }

        #[test]
        fn anonymous_search_opens_comments_for_the_online_song_on_narrow_screens() {
            let (mut s, _, mut commands) = fixture();
            let track = s.active_online_track.take().unwrap().online_track.unwrap();
            s.apply_account_event(AccountEvent::LoggedOut);
            s.pages.search_query = "测试歌曲".into();
            s.pages.navigate(PageId::Search);
            s.motion_enabled = false;
            let mut requests = s.account.as_ref().unwrap().comments.subscribe();
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.frame(0.0);
            assert!(rt.find("search-tabs").is_some());
            rt.click("search-online-btn");
            assert!(
                matches!(commands.try_recv(),Ok(AccountCmd::SearchOnline(q)) if q == "测试歌曲")
            );
            rt.update(|state, _| {
                state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::OnlineSearchLoaded {
                        query: "测试歌曲".into(),
                        tracks: vec![(*track).clone()],
                    })
            });
            rt.frame(0.1);
            let audio = rt
                .state
                .as_ref()
                .unwrap()
                .account
                .as_ref()
                .unwrap()
                .playback
                .subscribe();
            rt.click("search-ol-42-0");
            assert_eq!(audio.borrow().as_ref().unwrap().track_id, "42");
            rt.click("mobile-bar-open-full");
            rt.click("full-comments-btn");
            assert_eq!(requests.borrow_and_update().as_ref().unwrap().song_id, "42");
            rt.click("comments-close");
            rt.frame(0.016);
            assert!(requests.borrow().is_none());
            rt.click("full-cover-wrap");
            assert!(rt.find("lyric-offset-reset").is_some());
        }

        #[test]
        fn comments_retry_and_switch_panels_in_both_layouts() {
            use splayer_core::netease::parse_song_comments;
            for size in [(390.0, 844.0), (1240.0, 820.0)] {
                let (mut s, _, _cmds) = fixture();
                s.fullscreen = true;
                s.motion_enabled = false;
                s.second = 12;
                let mut watch = s.account.as_ref().unwrap().comments.subscribe();
                let mut rt = Runtime::new(Some(s), view, size, Env::new(true, 2.0));
                rt.on_key = crate::app().on_key;
                rt.frame(0.0);
                assert!(watch.borrow().is_none());
                rt.click("full-comments-btn");
                let req = watch.borrow_and_update().clone().unwrap();
                assert_eq!((req.song_id.as_str(), req.offset), ("42", 0));
                let page = parse_song_comments(
                    r#"{"code":200,"comments":[{"commentId":1,"content":"一条评论"}],
                    "hotComments":[{"commentId":2,"content":"热评"}],"more":true,"total":2}"#,
                    0,
                );
                rt.state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::Comments(req, page));
                rt.invalidate();
                rt.frame(0.4);
                assert!(rt.find("comment-hot-2").is_some());
                rt.click("comments-tab-latest");
                rt.frame(0.016);
                assert!(rt.find("comment-latest-1").is_some());
                rt.click("comments-more");
                let req = watch.borrow_and_update().clone().unwrap();
                assert_eq!(req.offset, 1);
                rt.state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::Comments(
                        req.clone(),
                        Err("offline".into()),
                    ));
                rt.invalidate();
                rt.frame(0.4);
                assert!(rt.find("comment-latest-1").is_some());
                rt.click("comments-more");
                let retry = watch.borrow_and_update().clone().unwrap();
                assert_eq!(req.offset, retry.offset);
                assert_ne!(req.serial, retry.serial);
                let s = rt.state.as_mut().unwrap();
                s.apply_account_event(AccountEvent::Comments(req, Ok(CommentPage::default())));
                assert!(s.comments.as_ref().unwrap().pending.is_some());
                s.apply_account_event(AccountEvent::Comments(
                    retry,
                    parse_song_comments(
                        r#"{"code":200,"comments":[{"commentId":3,"content":"下一页"}]}"#,
                        1,
                    ),
                ));
                rt.invalidate();
                rt.frame(0.4);
                assert!(rt.find("comment-latest-3").is_some());
                assert!(rt.find("comments-more").is_none());
                // 刷新清空已有结果并重新发起 offset=0 请求。
                rt.click("comments-refresh");
                let refreshed = watch.borrow_and_update().clone().unwrap();
                assert_eq!(refreshed.offset, 0);
                rt.state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::Comments(
                        refreshed,
                        parse_song_comments(
                            r#"{"code":200,"comments":[{"commentId":4,"content":"刷新后"}],"hotComments":[]}"#,
                            0,
                        ),
                    ));
                rt.invalidate();
                rt.frame(0.1);
                assert!(rt.find("comment-latest-4").is_some());
                // 返回先关闭评论栏，保留原有队列状态和播放进度。
                assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
                rt.frame(0.016);
                assert!(rt.state.as_ref().unwrap().comments.is_none());
                assert!(rt.find("comments-panel").is_none());
                rt.key(rune::Key::Text("q".into()).into());
                rt.frame(0.016);
                assert!(rt.state.as_ref().unwrap().queue_open);
                // 评论暂时代替队列，关闭后回到队列。
                rt.click("full-comments-btn");
                assert!(rt.state.as_ref().unwrap().queue_open);
                assert!(rt.state.as_ref().unwrap().comments.is_some());
                assert!(rt.find("full-queue-panel").is_none());
                let [x, y, w, h] = rt.presented("comments-panel").unwrap().0;
                assert!(y > 0.0 && y + h < rt.find("play").unwrap().1);
                assert!(x + w <= size.0);
                if size.0 >= 820.0 {
                    let [left, _, side, _] = rt.presented("full-cover-wrap").unwrap().0;
                    assert!(x > left + side);
                }
                assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
                rt.frame(0.016);
                assert!(watch.borrow().is_none());
                let s = rt.state.as_ref().unwrap();
                assert!(s.fullscreen && s.comments.is_none() && s.queue_open);
                assert_eq!(s.second, 12);
            }
        }

        #[test]
        fn long_comments_scroll_to_the_next_page_on_a_phone() {
            let (mut s, _, _cmds) = fixture();
            let mut requests = s.account.as_ref().unwrap().comments.subscribe();
            s.fullscreen = true;
            s.toggle_comments();
            let request = requests.borrow_and_update().clone().unwrap();
            let rows: Vec<_> = (1..=20)
                .map(|i| {
                    serde_json::json!({
                        "commentId":i, "content":"长评论".repeat(50),
                        "user":{"nickname":"昵称".repeat(18)}, "time":1712345678000_i64
                    })
                })
                .collect();
            let body = serde_json::json!({"code":200,"more":true,"comments":rows}).to_string();
            s.apply_account_event(AccountEvent::Comments(
                request,
                splayer_core::netease::parse_song_comments(&body, 0),
            ));
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(true, 2.0));
            rt.frame(0.0);
            rt.click("comments-tab-latest");
            rt.frame(0.016);
            assert!(rt.scroll_max_f64("comments-scroll-42").unwrap().1 > 1500.0);
            rt.update(|_, tx| tx.scroll_to_bottom_instant("comments-scroll-42"));
            rt.frame(0.1);
            rt.click("comments-more");
            assert_eq!(requests.borrow().as_ref().unwrap().offset, 20);
        }

        #[test]
        fn comments_reject_stale_song_offset_and_local_requests() {
            let (mut s, _, _cmds) = fixture();
            let mut watch = s.account.as_ref().unwrap().comments.subscribe();
            s.toggle_comments();
            let first = watch.borrow_and_update().clone().unwrap();
            let mut track = s.active_online_track.clone().unwrap();
            track.id = "43".into();
            s.play_catalog_row(track);
            let next = watch.borrow_and_update().clone().unwrap();
            assert_eq!(next.song_id, "43");
            let mut wrong = next.clone();
            wrong.offset = 20;
            for req in [first, wrong] {
                s.apply_account_event(AccountEvent::Comments(req, Ok(CommentPage::default())));
                assert_eq!(s.comments.as_ref().unwrap().pending.as_ref(), Some(&next));
            }
            s.apply_account_event(AccountEvent::Comments(next, Ok(CommentPage::default())));
            s.fullscreen = true;
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(true, 2.0));
            rt.frame(0.0);
            assert!(rt.find("comments-empty").is_some());
            let s = rt.state.as_mut().unwrap();
            s.active_online_track = None;
            s.close_comments();
            s.toggle_comments();
            rt.invalidate();
            rt.frame(0.1);
            assert!(rt.find("comments-local").is_some());
            assert!(!watch.has_changed().unwrap());
        }

        #[test]
        fn retry_online_media_keeps_account_and_ignores_stale_failures() {
            let (mut s, _, _) = fixture();
            let mut audio = s.account.as_ref().unwrap().playback.subscribe();
            s.audio.state = rune::PlayerState::Failed("播放地址过期".into());
            let old = s.playback.request;
            s.press();
            assert_eq!(audio.borrow_and_update().as_ref().unwrap().track_id, "42");
            s.press();
            assert!(!audio.has_changed().unwrap());
            s.apply_account_event(AccountEvent::OnlinePlay(old, Err("上一首失败")));
            assert!(s.modal.is_none());
            assert!(s.playback.resolving);
            assert!(s.pages.is_logged_in());
        }

        #[test]
        fn cached_cover_is_scaled_reused_and_can_be_loaded_again() {
            let (s, _, _) = fixture();
            let dir = std::env::temp_dir().join(format!("rplayer-cover-{}", std::process::id()));
            let url = "https://example.invalid/cover.png";
            let path = cover_cache_path(&dir, &cover_key(url));
            let png = include_bytes!("../../../packaging/linux/hicolor/128x128/apps/rplayer.png");
            splayer_native::legacy_account::write_file_atomic(&path, png).unwrap();
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let account = s.account.as_ref().unwrap();
            assert!(
                account
                    .covers
                    .set(CoverSource {
                        dir: dir.clone(),
                        client: NeteaseClient::new(String::new()).unwrap(),
                        runtime: rt.handle().clone(),
                    })
                    .is_ok()
            );
            let small = s.image_for(Some(url), 48.0).unwrap();
            assert_eq!(small.wait(), Ok([96, 96]));
            let again = s.image_for(Some(url), 48.0).unwrap();
            assert_eq!(again.id(), small.id());
            drop((again, small));
            let large = s.image_for(Some(url), 256.0).unwrap();
            assert_eq!(large.wait(), Ok([128, 128]));
            fs::remove_dir_all(dir).unwrap();
        }

        #[test]
        fn sync_moves_loaded_playlist_tracks_and_preserves_local_lists() {
            let (mut s, mut cache, _) = fixture();
            let mut other = cache.playlists[0].clone();
            other.id = "8".into();
            cache.playlists.push(other);
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            let track = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .as_ref()
                .unwrap();
            s.apply_account_event(AccountEvent::PlaylistDetailLoaded {
                playlist_id: "8".into(),
                tracks: vec![(**track).clone()],
            });
            let before = s.pages.playlists[1].tracks.as_ptr();
            cache.playlists[1].name = "新名称".into();
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            let playlist = &s.pages.playlists[1];
            assert_eq!(playlist.name, "新名称");
            assert_eq!(playlist.track_ids, ["42"]);
            assert_eq!(playlist.tracks.as_ptr(), before);
            assert!(!s.pages.playlists[2].is_online);
        }

        #[test]
        fn fresh_empty_likes_override_stale_playlist_details() {
            let (s, mut cache, _) = fixture();
            let track = s.active_online_track.unwrap().online_track.unwrap();
            let detail = PlaylistDetail {
                meta: cache.playlists[0].clone(),
                tracks: vec![(*track).clone()],
                track_ids: vec!["42".into(), "43".into()],
                missing_track_ids: vec!["43".into()],
            };
            replace_liked_detail(&mut cache, detail, true);
            assert!(cache.liked_ids.is_empty());
            assert!(cache.liked_tracks.is_empty());
            assert_eq!(cache.playlists[0].track_count, Some(0));
            assert!(!liked_details_stale(&cache));
        }

        #[test]
        fn liked_rows_and_counts_use_distinct_sources_and_valid_details() {
            let (mut s, _, _) = fixture();
            let track = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .clone()
                .unwrap();
            s.pages.library[1].id = track.id.clone();
            s.pages.library.push(s.pages.library[0].clone());
            let mut stale = (*track).clone();
            stale.id = "41".into();
            s.load_online_likes(
                vec!["42".into(), "42".into(), "43".into()],
                vec![stale, (*track).clone(), (*track).clone()],
            );
            assert_eq!(s.pages.playlists[0].track_ids, ["42", "43"]);
            assert_eq!(s.pages.playlists[0].tracks.len(), 1);
            assert_eq!(s.pages.playlists[0].tracks[0].id, "42");
            assert_eq!(s.pages.local_liked_indices().len(), 1);
            assert!(!s.pages.is_liked(&s.pages.library[1]));
            assert!(s.current_track_liked());
            s.pages.toggle_like("42");
            assert_eq!(s.pages.total_liked_count(), 4);

            let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(false, 2.0));
            rt.frame(0.0);
            let has_text = |rt: &Runtime<crate::State>, text: &str| {
                rt.elements()
                    .iter()
                    .any(|e| !e.exiting && e.text.as_deref() == Some(text))
            };
            assert!(has_text(&rt, "我喜欢的 · 4"));
            rt.click("nav-liked");
            assert!(has_text(&rt, "已显示 1 首，共 2 首"));
            assert!(rt.find("oliked-row-42-0").is_some());
            rt.click("liked-local");
            assert!(has_text(&rt, "2 首收藏"));
            assert!(rt.find("liked-row-42").is_some());
            assert_eq!(rt.state.as_ref().unwrap().pages.total_liked_count(), 4);
            rt.click("liked-online");
            assert_eq!(rt.state.as_ref().unwrap().pages.total_liked_count(), 4);
            rt.update(|state, _| {
                let s = state.as_mut().unwrap();
                s.load_online_likes(vec![], vec![(*track).clone()]);
                assert!(!s.current_track_liked());
                assert!(s.pages.is_liked(&s.pages.library[1]));
                assert_eq!(s.pages.total_liked_count(), 2);
            });
            rt.frame(0.016);
            assert!(rt.find("liked-sync-now").is_some());
            assert!(has_text(&rt, "0 首收藏"));
            rt.update(|state, _| {
                state
                    .as_mut()
                    .unwrap()
                    .apply_account_event(AccountEvent::LoggedOut)
            });
            rt.click("liked-online");
            assert!(rt.find("liked-open-login").is_some());
            assert_eq!(rt.state.as_ref().unwrap().pages.total_liked_count(), 2);
            rt.click("liked-open-login");
            assert!(rt.find("login-cookie-input").is_some());
            assert!(rt.find("login-qr-code").is_none());
        }

        #[test]
        fn online_likes_can_scroll_past_120_with_missing_details() {
            let (mut s, _, _) = fixture();
            let track = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .clone()
                .unwrap();
            let ids: Vec<_> = (1..=135).map(|i| i.to_string()).collect();
            let tracks = ids
                .iter()
                .take(121)
                .map(|id| OnlineTrack {
                    id: id.clone(),
                    ..(*track).clone()
                })
                .collect();
            s.load_online_likes(ids, tracks);
            s.pages.navigate(PageId::Liked);
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.frame(0.0);
            assert!(
                rt.elements()
                    .iter()
                    .any(|e| e.text.as_deref() == Some("已显示 121 首，共 135 首"))
            );
            assert!(rt.find("oliked-row-1-0").is_some());
            assert!(rt.find("oliked-row-121-120").is_none());
            rt.update(|_, tx| tx.scroll_into_view("oliked-row-121-120"));
            for _ in 0..16 {
                rt.frame(0.05);
            }
            assert!(rt.find("oliked-row-121-120").is_some());
            assert!(rt.find("oliked-row-1-0").is_none());
            assert_eq!(rt.state.as_ref().unwrap().pages.total_liked_count(), 136);
        }

        #[test]
        fn playback_like_actions_keep_the_opposite_tab_selected() {
            for online in [true, false] {
                let (mut s, _, _commands) = fixture();
                let tab = if online {
                    LikedTab::Local
                } else {
                    s.active_online_track = None;
                    s.path = "high.wav".into();
                    LikedTab::Online
                };
                s.pages.liked_tab = tab;
                s.pages.navigate(PageId::Liked);
                let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(false, 2.0));
                rt.click("bar-like");
                let s = rt.state.as_mut().unwrap();
                assert_eq!(s.pages.liked_tab, tab);
                assert!(s.tray_snapshot().liked);
                s.handle_tray_command(TrayCommand::ToggleLike);
                assert_eq!(s.pages.liked_tab, tab);
                assert!(!s.current_track_liked());
                rt.click("bar-open-full");
                rt.click("full-like");
                let s = rt.state.as_ref().unwrap();
                assert_eq!(s.pages.liked_tab, tab);
                assert!(s.current_track_liked());
                assert_eq!(s.pages.playlists[0].track_count, usize::from(online));
            }
        }

        #[test]
        fn row_unlike_and_failed_sync_preserve_playback_and_the_next_click() {
            let (mut s, _, mut commands) = fixture();
            let current = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .clone()
                .unwrap();
            let other = OnlineTrack {
                id: "41".into(),
                ..(*current).clone()
            };
            let ids = vec![other.id.clone(), current.id.clone()];
            let tracks = vec![other, (*current).clone()];
            s.load_online_likes(ids.clone(), tracks.clone());
            s.pages.navigate(PageId::Liked);
            let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(false, 2.0));
            rt.click("oliked-row-41-0-like");
            let s = rt.state.as_ref().unwrap();
            assert_eq!(s.current_track_id(), "42");
            assert!(!s.playback.resolving);
            assert!(s.tray_snapshot().liked);
            assert_eq!(s.pages.playlists[0].track_ids, ["42"]);

            rt.click("oliked-row-42-0-like");
            for id in ["41", "42"] {
                let AccountCmd::ToggleLike(change) = commands.try_recv().unwrap() else {
                    panic!("行尾红心不应触发播放");
                };
                assert_eq!(change.track.id, id);
                assert!(!change.like);
            }
            assert!(commands.try_recv().is_err());
            let s = rt.state.as_mut().unwrap();
            assert!(!s.current_track_liked());
            assert!(!s.hub.liked);
            s.apply_account_event(AccountEvent::LikedTracksLoaded {
                ids,
                tracks,
                failed_change: Some("网络错误".into()),
            });
            assert_eq!(s.pages.playlists[0].track_ids, ["41"]);
            assert_eq!(s.pages.online_liked_tracks[0].id, "41");
            assert!(!s.tray_snapshot().liked);
            assert_eq!(s.current_track_id(), "42");
            assert_eq!(s.pages.liked_tab, LikedTab::Online);
        }

        #[test]
        fn heart_click_updates_both_views_and_persists_track_details() {
            let (session, mut cache, mut commands) = fixture();
            let mut rt = Runtime::new(Some(session), view, (1180.0, 760.0), Env::new(false, 2.0));
            rt.frame(0.0);
            let (x, y) = rt.find("bar-like").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            let AccountCmd::ToggleLike(change) = commands.try_recv().unwrap() else {
                panic!("点击红心必须提交喜欢请求");
            };
            assert!(change.like);
            let s = rt.state.as_mut().unwrap();
            assert!(s.current_track_liked());
            assert_eq!(s.pages.playlists[0].track_count, 1);
            assert_eq!(s.pages.playlists[0].track_ids, ["42"]);
            let (x, y) = rt.find("nav-liked").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.032);
            assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Liked);
            assert!(rt.find("oliked-row-42-0").is_some());
            let (x, y) = rt.find("nav-pl-7").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.048);
            assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Collection);
            assert!(rt.find("col-row-42-0").is_some());

            update_liked_cache(&mut cache, &change);
            let dir = std::env::temp_dir().join(format!("rplayer-like-{}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            save_account_cache(&dir, &cache).unwrap();
            let mut saved = load_account_cache(&dir).unwrap();
            clear_account_files(&dir).unwrap();
            fs::remove_dir(dir).unwrap();
            assert_eq!(saved.liked_ids, ["42"]);
            assert_eq!(saved.liked_tracks, [(*change.track).clone()]);
            assert_eq!(saved.playlists[0].track_count, Some(1));
            let s = rt.state.as_mut().unwrap();
            s.apply_account_event(AccountEvent::LikeSaved);
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&saved)));
            s.toggle_current_like();
            let AccountCmd::ToggleLike(remove) = commands.try_recv().unwrap() else {
                panic!("取消红心必须提交取消请求");
            };
            assert!(!remove.like);
            update_liked_cache(&mut saved, &remove);
            assert!(saved.liked_tracks.is_empty());
            assert!(saved.liked_ids.is_empty());
            assert_eq!(saved.playlists[0].track_count, Some(0));
            assert_eq!(s.pages.total_liked_count(), 1);
            assert!(s.pages.online_liked_tracks.is_empty());
            assert!(s.pages.playlists[0].tracks.is_empty());
            assert!(s.pages.liked_ids.contains("low"));
        }

        #[test]
        fn add_to_liked_playlist_is_idempotent() {
            let (session, _, mut commands) = fixture();
            let mut rt = Runtime::new(Some(session), view, (1180.0, 760.0), Env::new(false, 2.0));
            rt.frame(0.0);
            for key in ["bar-add-pl", "add-pl-7", "bar-add-pl", "add-pl-7"] {
                let (x, y) = rt.find(key).unwrap();
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(0.2);
            }
            let s = rt.state.as_ref().unwrap();
            assert_eq!(s.pages.playlists[0].track_ids, ["42"]);
            assert!(matches!(commands.try_recv(), Ok(AccountCmd::ToggleLike(_))));
            assert!(commands.try_recv().is_err());
        }

        #[test]
        fn sync_and_failed_likes_preserve_later_clicks() {
            let (mut s, cache, _commands) = fixture();
            s.pages.liked_tab = LikedTab::Local;
            s.toggle_current_like();
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            assert!(s.current_track_liked());
            s.toggle_current_like();
            s.toggle_current_like();
            let failure = || AccountEvent::LikedTracksLoaded {
                ids: vec![],
                tracks: vec![],
                failed_change: Some("网络错误".into()),
            };
            s.apply_account_event(failure());
            assert_eq!(s.pages.playlists[0].track_ids, ["42"]);
            assert_eq!(s.pages.online_liked_tracks.len(), 1);
            s.apply_account_event(AccountEvent::LikeSaved);
            s.apply_account_event(failure());
            assert!(!s.current_track_liked());
            assert!(s.pages.online_liked_tracks.is_empty());
            assert!(s.pages.playlists[0].tracks.is_empty());
            assert_eq!(s.pages.liked_tab, LikedTab::Local);
            assert!(!s.tray_snapshot().liked);
            assert!(s.modal.is_some());
        }

        #[test]
        fn stale_detail_cache_and_failed_unlike_restore_original_order() {
            let (mut s, mut cache, _commands) = fixture();
            let track = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .clone()
                .unwrap();
            let mut first = (*track).clone();
            first.id = "41".into();
            cache.liked_ids = vec![first.id.clone(), track.id.clone()];
            cache.liked_tracks = vec![first];
            assert!(liked_details_stale(&cache));
            cache.liked_tracks.push((*track).clone());
            assert!(!liked_details_stale(&cache));
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            s.toggle_current_like();
            assert_eq!(s.pages.playlists[0].track_ids, ["41"]);
            s.apply_account_event(AccountEvent::LikedTracksLoaded {
                ids: cache.liked_ids,
                tracks: cache.liked_tracks,
                failed_change: Some("登录已失效".into()),
            });
            assert_eq!(s.pages.online_liked_ids, ["41", "42"]);
            assert_eq!(s.pages.playlists[0].tracks[1].id, "42");
            assert!(s.current_track_liked());
        }

        #[test]
        fn unordered_likelist_does_not_shuffle_liked_order() {
            let (mut s, mut cache, _commands) = fixture();
            let base = s
                .active_online_track
                .as_ref()
                .unwrap()
                .online_track
                .clone()
                .unwrap();
            let make = |id: &str| {
                let mut t = (*base).clone();
                t.id = id.into();
                t
            };
            // 模拟旧缓存：liked_tracks 为歌单顺序，liked_ids 为 likelist 乱序。
            cache.liked_ids = vec!["43".into(), "41".into(), "42".into()];
            cache.liked_tracks = vec![make("41"), make("42"), make("43")];
            assert!(liked_details_stale(&cache));
            s.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            assert_eq!(s.pages.online_liked_ids, ["41", "42", "43"]);
            assert_eq!(
                s.pages
                    .online_liked_tracks
                    .iter()
                    .map(|r| r.id.as_str())
                    .collect::<Vec<_>>(),
                ["41", "42", "43"]
            );

            // 集合相同但顺序不同时不视为变更，也不覆盖现有歌单顺序。
            let ordered = vec!["41".into(), "42".into(), "43".into()];
            let (merged, changed) = merge_liked_ids(&ordered, vec!["43".into(), "41".into(), "42".into()]);
            assert!(!changed);
            assert_eq!(merged, ordered);

            // likelist 与歌单详情存在差异时，新增放前、已取消过滤、其余保留歌单顺序。
            cache.liked_ids = vec!["43".into(), "44".into(), "41".into()];
            let detail = PlaylistDetail {
                meta: cache.playlists[0].clone(),
                tracks: vec![make("41"), make("42"), make("43")],
                track_ids: vec!["41".into(), "42".into(), "43".into()],
                missing_track_ids: vec![],
            };
            replace_liked_detail(&mut cache, detail, true);
            assert_eq!(cache.liked_ids, ["44", "41", "43"]);
            assert_eq!(
                cache
                    .liked_tracks
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>(),
                ["41", "43"]
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod online {
    use super::*;
    use splayer_core::lyrics::{pair, parse};
    use splayer_native::netease_client::NeteaseClient;

    fn parse_online_lyrics(
        payload: splayer_native::netease_client::OnlineLyricPayload,
    ) -> Vec<lyrics::Line> {
        let base = payload.yrc.or(payload.lrc).unwrap_or_default();
        if base.trim().is_empty() {
            return Vec::new();
        }
        let mut lines = parse(&base);
        let trans = payload.tlyric.map(|s| parse(&s)).unwrap_or_default();
        let roma = payload.romalrc.map(|s| parse(&s)).unwrap_or_default();
        pair(&mut lines, &trans, &roma);
        lines
    }

    pub async fn detail(client: &NeteaseClient, req: DetailRequest) -> AccountEvent {
        let result = match req.source {
            DetailSource::Artist(id) => client.artist_songs(id, req.offset).await,
            DetailSource::Album(id) => client.album_songs(id).await.map(|tracks| (tracks, false)),
        };
        AccountEvent::Detail(req, result)
    }

    pub async fn search(client: &NeteaseClient, query: String) -> AccountEvent {
        match client.cloudsearch(query.trim(), 0, 50).await {
            Ok(page) => AccountEvent::OnlineSearchLoaded {
                query,
                tracks: page.items,
            },
            Err(e) => AccountEvent::SyncStatus {
                syncing: false,
                message: "在线搜索失败".into(),
                error: Some(e),
            },
        }
    }

    use splayer_native::netease_client::{AudioError, SongAudio};
    use splayer_native::proxy::ProxyServer;

    async fn resolve_audio<
        'a,
        F: Future<Output = Result<Option<SongAudio>, AudioError>>,
        U: Future<Output = Option<(&'static str, String)>>,
    >(
        id: &'a str,
        cloud_id: Option<&'a str>,
        preference: AudioPreference,
        fetch: impl Fn(&'a str, &'static str) -> F,
        fallback: impl FnOnce() -> U,
    ) -> Result<ResolvedAudio, &'static str> {
        let mut trial = None;
        let mut error = AudioError::Restricted;
        use splayer_native::source_health::{self, Outcome};
        use std::time::{Duration, Instant};
        let levels = match preference {
            AudioPreference::Fast => ["standard", "exhigh", "lossless"],
            AudioPreference::Balanced => ["exhigh", "standard", "lossless"],
            AudioPreference::Quality => ["lossless", "exhigh", "standard"],
        };
        let mut best = None;
        let mut network_failures = 0;
        for (candidate, level) in [
            (Some(id), levels[0]),
            (cloud_id.filter(|&cloud| cloud != id), "lossless"),
            (Some(id), levels[1]),
            (Some(id), levels[2]),
        ] {
            let Some(candidate) = candidate else { continue };
            let name = if candidate != id { "Cloud" } else { level };
            let started = Instant::now();
            let limit = if preference == AudioPreference::Fast {
                2
            } else {
                4
            };
            let response =
                tokio::time::timeout(Duration::from_secs(limit), fetch(candidate, level)).await;
            let outcome = match &response {
                Err(_) => Outcome::Timeout,
                Ok(Err(AudioError::Network)) => Outcome::Network,
                Ok(Err(AudioError::Credentials)) => Outcome::Credentials,
                Ok(Err(AudioError::Restricted) | Ok(None)) => Outcome::Restricted,
                Ok(Ok(Some(audio))) if audio.trial => Outcome::Trial,
                Ok(Ok(Some(_))) => Outcome::Ready,
            };
            source_health::record(name, outcome, started.elapsed(), false);
            if !matches!(outcome, Outcome::Network | Outcome::Timeout) {
                network_failures = 0;
            }
            let audio = match response.unwrap_or(Err(AudioError::Network)) {
                Ok(Some(audio)) => audio,
                Ok(None) => continue,
                Err(e) => {
                    if e == AudioError::Credentials || error == AudioError::Restricted {
                        error = e;
                    }
                    // 同一服务连续两次网络失败时停止重试，保留已有完整结果或试听。
                    if e == AudioError::Network {
                        network_failures += 1;
                        if network_failures >= 2 {
                            break;
                        }
                    }
                    continue;
                }
            };
            if audio.trial {
                if candidate == id && trial.is_none() {
                    trial = Some(ResolvedAudio {
                        provider: None,
                        url: audio.url,
                        source: AudioSource::Trial,
                        quality: None,
                        lines: vec![],
                    });
                }
            } else {
                let source = if candidate == id {
                    AudioSource::Original
                } else {
                    AudioSource::Cloud
                };
                let resolved = ResolvedAudio {
                    provider: Some(name),
                    url: audio.url,
                    source,
                    quality: audio.quality,
                    lines: vec![],
                };
                // 服务端可能自动降档。保留完整录音，再按实际返回的音质比较。
                let rank = match resolved.quality {
                    Some("Hi-Res" | "SQ" | "超清母带") => 4,
                    Some("HQ") => 3,
                    Some("较高") => 2,
                    Some("标准") => 1,
                    _ => 0,
                };
                if preference != AudioPreference::Quality || rank == 4 {
                    return Ok(resolved);
                }
                if best.as_ref().is_none_or(|(prev, _)| rank > *prev) {
                    best = Some((rank, resolved));
                }
                if level == "exhigh" && best.as_ref().is_some_and(|(rank, _)| *rank >= 3) {
                    break;
                }
            }
        }
        if let Some((_, resolved)) = best {
            return Ok(resolved);
        }
        // 官方与云盘都仅返回试听或不可用时，尝试多音源完整版回退，不掩盖凭据失效或断网无试听错误。
        if (trial.is_some() || error == AudioError::Restricted)
            && let Some((provider, url)) = fallback().await
        {
            return Ok(ResolvedAudio {
                provider: Some(provider),
                url,
                source: AudioSource::Fallback,
                quality: None,
                lines: vec![],
            });
        }
        trial.ok_or(match error {
            AudioError::Network => "音频请求失败，请检查网络",
            AudioError::Credentials => "登录凭据已失效，请重新登录",
            AudioError::Restricted => "暂无可用播放地址，请检查播放权限",
        })
    }

    #[tokio::test]
    async fn quality_keeps_the_best_complete_recording() {
        let audio = resolve_audio(
            "42",
            Some("99"),
            AudioPreference::Quality,
            |id, level| {
                std::future::ready(Ok(Some(SongAudio {
                    url: String::new(),
                    trial: false,
                    quality: Some(if id == "99" && level == "lossless" {
                        "SQ"
                    } else {
                        "标准"
                    }),
                })))
            },
            || std::future::ready(None),
        )
        .await
        .unwrap();
        assert_eq!(audio.source, AudioSource::Cloud);
        let fast = resolve_audio(
            "42",
            None,
            AudioPreference::Fast,
            |_, level| {
                std::future::ready(Ok(Some(SongAudio {
                    url: level.into(),
                    trial: false,
                    quality: None,
                })))
            },
            || std::future::ready(None),
        )
        .await
        .unwrap();
        assert_eq!(fast.url, "standard");
    }

    #[tokio::test]
    async fn resolve_complete_before_trial_and_distinguish_errors() {
        let song = |trial| SongAudio {
            url: "redacted".into(),
            trial,
            quality: Some("HQ"),
        };
        let result = resolve_audio(
            "42",
            Some("99"),
            AudioPreference::Balanced,
            |id, _| std::future::ready(Ok(Some(song(id == "42")))),
            || std::future::ready(Some(("test", "https://fallback.example/full".into()))),
        )
        .await
        .unwrap();
        assert_eq!(
            (result.source, result.quality),
            (AudioSource::Cloud, Some("HQ"))
        );
        // 官方试听时优先使用完整替代音源，不误标官方音质。
        let result = resolve_audio(
            "42",
            None,
            AudioPreference::Balanced,
            |_, _| std::future::ready(Ok(Some(song(true)))),
            || std::future::ready(Some(("test", "https://fallback.example/full".into()))),
        )
        .await
        .unwrap();
        assert_eq!(
            (result.source, result.quality),
            (AudioSource::Fallback, None)
        );
        let result = resolve_audio(
            "42",
            None,
            AudioPreference::Balanced,
            |_, _| std::future::ready(Ok(Some(song(true)))),
            || std::future::ready(None),
        )
        .await
        .unwrap();
        assert_eq!((result.source, result.quality), (AudioSource::Trial, None));
        for (error, reason) in [
            (None, "权限"),
            (Some(AudioError::Network), "网络"),
            (Some(AudioError::Credentials), "登录"),
        ] {
            let err = resolve_audio(
                "42",
                None,
                AudioPreference::Balanced,
                |_, _| std::future::ready(error.map_or(Ok(None), Err)),
                || std::future::ready(None),
            )
            .await
            .err()
            .unwrap();
            assert!(err.contains(reason));
        }
    }

    /// Windows 的 Media Foundation 需要回环地址，已有回环地址保留原 Referer。
    #[cfg(any(target_os = "windows", test))]
    fn proxied_audio_url(url: &str, source: AudioSource, proxy: &ProxyServer) -> Option<String> {
        if url.starts_with(&format!("http://127.0.0.1:{}/stream?", proxy.port())) {
            return Some(url.to_owned());
        }
        let referer = (source != AudioSource::Fallback || url.contains(".126.net"))
            .then_some("https://music.163.com/");
        proxy.proxy_url(url, referer)
    }

    #[tokio::test]
    async fn proxied_audio_url_preserves_local_stream_and_hides_upstream() {
        let proxy = ProxyServer::start(Default::default()).await.unwrap();
        let local = proxied_audio_url(
            "https://m801.music.126.net/a.mp3",
            AudioSource::Original,
            &proxy,
        )
        .unwrap();
        assert!(local.starts_with(&format!("http://127.0.0.1:{}/stream?", proxy.port())));
        assert!(!local.contains("126.net"));
        assert_eq!(
            proxied_audio_url(&local, AudioSource::Fallback, &proxy),
            Some(local)
        );
    }

    async fn play(
        client: &NeteaseClient,
        req: &PlayRequest,
        proxy: Option<&ProxyServer>,
    ) -> Result<ResolvedAudio, &'static str> {
        let audio = resolve_audio(
            &req.track_id,
            req.cloud_id.as_deref(),
            req.preference,
            |id, level| client.song_url(id, level),
            || splayer_native::unm::resolve_named_source(
                &req.title,
                &req.artist,
                req.duration_secs,
                &req.track_id,
                proxy,
            ),
        )
        .await;
        #[cfg(target_os = "windows")]
        let audio = audio.and_then(|mut audio| {
            let proxy = proxy.ok_or("本地音频代理未启动，无法播放在线音频")?;
            audio.url =
                proxied_audio_url(&audio.url, audio.source, proxy).ok_or("无法生成本地音频地址")?;
            Ok(audio)
        });
        audio
    }

    pub async fn playback(
        client: NeteaseClient,
        mut requests: tokio::sync::watch::Receiver<Option<PlayRequest>>,
        events: std::sync::mpsc::Sender<AccountEvent>,
        wake: rune::Waker,
    ) {
        let proxy = ProxyServer::start(Default::default()).await.ok();
        while requests.changed().await.is_ok() {
            if let Some(proxy) = &proxy {
                proxy.clear();
            }
            let Some(req) = requests.borrow_and_update().clone() else {
                continue;
            };
            tokio::select! {
                changed = requests.changed() => {
                    if changed.is_err() { break; }
                    requests.mark_changed();
                },
                _ = async {
                    // 音频就绪就唤醒播放器。歌词仍按原曲 ID 获取，切歌时一起取消。
                    let audio = async {
                        let result = play(&client, &req, proxy.as_ref()).await;
                        let ok = result.is_ok();
                        if events.send(AccountEvent::OnlinePlay(req.request, result)).is_ok() {
                            wake();
                        }
                        ok
                    };
                    let (ok, lyrics) = tokio::join!(audio, client.song_lyric(&req.track_id));
                    if ok && let Ok(payload) = lyrics {
                        let lines = parse_online_lyrics(payload);
                        if !lines.is_empty()
                            && events.send(AccountEvent::OnlineLyrics(req.request, lines)).is_ok()
                        {
                            wake();
                        }
                    }
                } => {}
            }
        }
    }

    // 独立于串行账号命令。切歌、关闭或新请求到达时直接丢弃旧的 HTTP future。
    pub async fn comments(
        client: NeteaseClient,
        mut requests: tokio::sync::watch::Receiver<Option<CommentRequest>>,
        events: std::sync::mpsc::Sender<AccountEvent>,
        wake: rune::Waker,
    ) {
        while requests.changed().await.is_ok() {
            let Some(req) = requests.borrow_and_update().clone() else {
                continue;
            };
            tokio::select! {
                changed = requests.changed() => {
                    if changed.is_err() { break; }
                    requests.mark_changed();
                },
                result = client.song_comments(&req.song_id, req.offset) => {
                    if events.send(AccountEvent::Comments(req, result)).is_err() { break; }
                    wake();
                }
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;
    use rune::Waker;

    pub struct AccountHandle;

    impl AccountHandle {
        pub fn start(_wake: Waker) -> Self {
            Self
        }
        pub fn cover(&self, _: &rune::ImageCache, _: &str, _: f32) -> Option<rune::Image> {
            None
        }
        pub fn send(&self, _cmd: AccountCmd) -> bool {
            false
        }
        pub fn drain(&self) -> Vec<AccountEvent> {
            Vec::new()
        }
    }
}

pub use imp::AccountHandle;

impl AccountHandle {
    pub fn request_play(&self, request: Option<PlayRequest>) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.playback.send(request).is_ok()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = request;
            false
        }
    }

    pub fn request_comments(&self, request: Option<CommentRequest>) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.comments.send(request).is_ok()
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = request;
            false
        }
    }
}
