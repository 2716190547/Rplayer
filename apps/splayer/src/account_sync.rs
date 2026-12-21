//! 桌面端网易云账号同步工作线程与跨平台空实现。
//! 后台线程持有独立的 Tokio 运行时与 `NeteaseClient`，通过 `mpsc` + `Waker` 将结果投递回 UI，避免阻塞 GPU 渲染。

use crate::lyrics;
use splayer_core::netease::{OnlineAlbum, OnlineTrack, PlaylistSummary, UserProfile};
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

#[derive(Debug, Clone)]
pub struct LikeChange {
    pub track: Arc<OnlineTrack>,
    pub like: bool,
}

impl LikeChange {
    // 服务端的红心 ID 可能比已加载的详情多，分别更新，避免丢失未加载的曲目。
    pub fn apply<T>(
        &self,
        ids: &mut Vec<String>,
        tracks: &mut Vec<T>,
        id_of: fn(&T) -> &str,
        convert: fn(Arc<OnlineTrack>) -> T,
    ) {
        ids.retain(|id| id != &self.track.id);
        tracks.retain(|t| id_of(t) != self.track.id);
        if self.like {
            ids.insert(0, self.track.id.clone());
            tracks.insert(0, convert(self.track.clone()));
        }
    }
}

#[derive(Debug, Clone)]
pub enum AccountCmd {
    Startup,
    ImportLegacy,
    ImportCookie(String),
    SyncAll,
    LoadPlaylistDetail(String),
    ToggleLike(LikeChange),
    PlayOnlineTrack { track_id: String },
    SearchOnline(String),
    Logout,
}

#[derive(Debug)]
pub enum AccountEvent {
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
    OnlinePlayReady {
        track_id: String,
        url: String,
        lines: Vec<lyrics::Line>,
    },
    OnlinePlayFailed {
        track_id: String,
        reason: String,
    },
    LikeSaved,
    LikedTracksLoaded {
        ids: Vec<String>,
        tracks: Vec<OnlineTrack>,
        failed_change: Option<String>,
    },
    LoggedOut,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
mod imp {
    use super::*;
    use rune::Waker;
    use splayer_core::{
        lyrics::{pair, parse},
        netease::{PlaylistDetail, has_music_u},
    };
    use splayer_native::{
        legacy_account::{
            AccountCache, clear_account_files, cover_cache_path, cover_key,
            find_legacy_tauri_localstorage, load_account_cache, load_cookie,
            read_legacy_localstorage, rplayer_data_dir, save_account_cache, save_cookie,
        },
        netease_client::{NeteaseClient, SubArtistItem},
    };
    use std::{
        collections::HashSet,
        fs,
        path::PathBuf,
        sync::{
            OnceLock,
            mpsc::{self, Receiver, Sender},
        },
        thread,
        time::{SystemTime, UNIX_EPOCH},
    };
    use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

    pub struct AccountHandle {
        tx: UnboundedSender<AccountCmd>,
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

    fn replace_liked_detail(cache: &mut AccountCache, detail: PlaylistDetail, fresh_ids: bool) {
        // 优先使用本轮获取的完整红心列表。单独刷新歌单时也要保留未加载详情的 ID。
        if !fresh_ids {
            cache.liked_ids = detail
                .tracks
                .iter()
                .map(|t| t.id.clone())
                .chain(detail.missing_track_ids)
                .collect();
        }
        // 刚取消最后一首时，歌单接口可能仍返回旧曲目。
        if cache.liked_ids.is_empty() {
            cache.liked_tracks.clear();
        } else {
            cache.liked_tracks = detail.tracks;
        }
        if let Some(pl) = cache.playlists.first_mut() {
            pl.track_count = Some(cache.liked_ids.len() as u64);
        }
    }

    fn liked_details_stale(cache: &AccountCache) -> bool {
        // 旧版本可能已写入新 ID，却保留了旧详情。大歌单允许只缓存部分曲目。
        let mut ids: HashSet<_> = cache.liked_ids.iter().collect();
        cache.liked_tracks.len() < ids.len().min(600)
            || cache.liked_tracks.iter().any(|t| !ids.remove(&t.id))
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

    /// 启动时自动执行的轻量增量同步：仅拉取发生变化的红心详情、云盘增量、过期日推与订阅列表。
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

        // 2. 红心 ID 变化或旧缓存与详情不一致时，重新拉取喜欢歌单。
        let mut liked_changed = liked_details_stale(cache);
        let likes = client.likelist(uid).await;
        let fresh_ids = likes.is_ok();
        if let Ok(ids) = likes
            && ids != cache.liked_ids
        {
            cache.liked_ids = ids;
            liked_changed = true;
            changed = true;
            updated_parts.push("红心");
        }
        if liked_changed && let Some(liked_pid) = cache.playlists.first().map(|p| p.id.clone()) {
            match client.playlist_detail(&liked_pid, 600).await {
                Ok(Some(detail)) => {
                    replace_liked_detail(cache, detail, fresh_ids);
                    changed = true;
                }
                Ok(None) => {}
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
                                if hit_existing
                                    || !page.has_more
                                    || fetched < 200
                                    || cloud_all.len() >= 1000
                                {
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
                        cloud_all.truncate(1000);
                        cache.cloud_tracks = cloud_all;
                    } else if !cloud_all.is_empty() || cache.cloud_count == 0 {
                        cache.cloud_tracks = cloud_all;
                    }
                    changed = true;
                    updated_parts.push("云盘");
                }
            }
            Err(e) => errors.push(format!("云盘探测：{e}")),
        }

        // 5. 订阅专辑与歌手：为空或超过 12 小时时增量检查。
        if cache.sub_albums.is_empty() || stale_subs {
            if let Ok((albums, _)) = client.album_sublist(0, 100).await
                && albums != cache.sub_albums
            {
                cache.sub_albums = albums;
                changed = true;
                updated_parts.push("专辑");
            }
        }
        if cache.sub_artists.is_empty() || stale_subs {
            if let Ok((artists, _)) = client.artist_sublist(0, 100).await
                && artists != cache.sub_artists
            {
                cache.sub_artists = artists;
                changed = true;
                updated_parts.push("歌手");
            }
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
        match client.login_status().await {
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

        if let Ok(Some(lv)) = client.user_level().await {
            cache.level = Some(lv);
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

        // 先把账号资料和本地历史推上屏，后续各接口完成后再次更新。
        persist_and_emit_cache(data_dir, cache, tx, wake);

        match client.user_playlists(uid, 200).await {
            Ok(list) => cache.playlists = list,
            Err(e) => errors.push(format!("歌单：{e}")),
        }
        let likes = client.likelist(uid).await;
        let fresh_ids = likes.is_ok();
        match likes {
            Ok(ids) => cache.liked_ids = ids,
            Err(e) => errors.push(format!("红心列表：{e}")),
        }
        match client.recommend_songs().await {
            Ok(songs) => cache.daily_songs = songs,
            Err(e) => errors.push(format!("每日推荐：{e}")),
        }

        // 云盘分批拉取（最多 1000 首，防止超大云盘阻塞首屏）。
        let mut cloud_all = Vec::new();
        let mut offset = 0u64;
        loop {
            match client.user_cloud(offset, 200).await {
                Ok(page) => {
                    cache.cloud_count = page.count;
                    cache.cloud_size = page.size;
                    cache.cloud_max_size = page.max_size;
                    let fetched = page.tracks.len();
                    cloud_all.extend(page.tracks);
                    if !page.has_more || fetched < 200 || cloud_all.len() >= 1000 {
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
            match client.playlist_detail(&liked_pid, 600).await {
                Ok(Some(detail)) => {
                    replace_liked_detail(cache, detail, fresh_ids);
                }
                Ok(None) => {}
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
        let legacy_path = find_legacy_tauri_localstorage()
            .ok_or_else(|| "未检测到旧版 SPlayer-Tauri 数据目录".to_string())?;
        let data = read_legacy_localstorage(&legacy_path)?;
        let Some(cookie) = data.cookie else {
            return Err("旧版数据中未找到有效的 MUSIC_U 登录凭据".to_string());
        };
        client.set_cookie(cookie.clone());
        if let Some(dir) = data_dir {
            save_cookie(dir, &cookie)?;
        }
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

    impl AccountHandle {
        pub fn start(wake: Waker) -> Self {
            let (cmd_tx, mut cmd_rx) = unbounded_channel::<AccountCmd>();
            let (evt_tx, evt_rx) = mpsc::channel::<AccountEvent>();

            let covers = Arc::new(OnceLock::new());
            let source = covers.clone();
            thread::Builder::new()
                .name("rplayer-netease-sync".to_string())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        return;
                    };
                    let data_dir = rplayer_data_dir();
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
                        while let Some(cmd) = cmd_rx.recv().await {
                            match cmd {
                                AccountCmd::Startup => {
                                    let legacy_ok = find_legacy_tauri_localstorage().is_some();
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
                                            sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake).await;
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
                                    client.set_cookie(trimmed.clone());
                                    if let Some(dir) = &data_dir {
                                        let _ = save_cookie(dir, &trimmed);
                                    }
                                    sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake).await;
                                }
                                AccountCmd::SyncAll => {
                                    sync_all(&client, &data_dir, &mut cache, &evt_tx, &wake).await;
                                }
                                AccountCmd::LoadPlaylistDetail(pid) => {
                                    match client.playlist_detail(&pid, 400).await {
                                        Ok(Some(detail)) => {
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
                                        Ok(None) => {}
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
                                AccountCmd::PlayOnlineTrack { track_id } => {
                                    let mut resolved = None;
                                    for level in ["exhigh", "standard", "lossless"] {
                                        if let Ok(Some(url)) = client.song_url(&track_id, level).await {
                                            resolved = Some(url);
                                            break;
                                        }
                                    }
                                    match resolved {
                                        Some(url) => {
                                            let lines = client
                                                .song_lyric(&track_id)
                                                .await
                                                .map(parse_online_lyrics)
                                                .unwrap_or_default();
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::OnlinePlayReady {
                                                    track_id,
                                                    url,
                                                    lines,
                                                },
                                            );
                                        }
                                        None => {
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::OnlinePlayFailed {
                                                    track_id,
                                                    reason: "未获取到可播放地址（可能为 VIP 曲目、版权受限或凭据已过期）".to_string(),
                                                },
                                            );
                                        }
                                    }
                                }
                                AccountCmd::SearchOnline(query) => {
                                    let q = query.trim().to_string();
                                    if q.is_empty() {
                                        continue;
                                    }
                                    match client.cloudsearch(&q, 0, 50).await {
                                        Ok(page) => {
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::OnlineSearchLoaded {
                                                    query: q,
                                                    tracks: page.items,
                                                },
                                            );
                                        }
                                        Err(e) => {
                                            send_event(
                                                &evt_tx,
                                                &wake,
                                                AccountEvent::SyncStatus {
                                                    syncing: false,
                                                    message: "在线搜索失败".to_string(),
                                                    error: Some(e),
                                                },
                                            );
                                        }
                                    }
                                }
                                AccountCmd::Logout => {
                                    client.set_cookie(String::new());
                                    cache = AccountCache::default();
                                    if let Some(dir) = &data_dir {
                                        clear_account_files(dir);
                                    }
                                    let legacy_ok = find_legacy_tauri_localstorage().is_some();
                                    send_event(&evt_tx, &wake, AccountEvent::LegacyAvailability(legacy_ok));
                                    send_event(&evt_tx, &wake, AccountEvent::LoggedOut);
                                }
                            }
                        }
                    });
                })
                .expect("spawn netease sync worker");

            Self {
                tx: cmd_tx,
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
                    let _ = splayer_native::offline_cache::write_file_atomic(&path, &bytes);
                    Ok(bytes.into())
                }),
            )
        }

        pub fn send(&self, cmd: AccountCmd) -> bool {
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
                covers: Default::default(),
            });
            session.apply_account_event(AccountEvent::AccountHydrated(to_payload(&cache)));
            session.active_online_track = Some(catalog_row_from_online(
                detail.tracks.into_iter().next().unwrap(),
            ));
            (session, cache, commands)
        }

        #[test]
        fn retry_online_media_keeps_account_and_ignores_stale_failures() {
            let (mut s, _, mut commands) = fixture();
            s.audio.state = rune::PlayerState::Failed("播放地址过期".into());
            s.press();
            s.press();
            let AccountCmd::PlayOnlineTrack { track_id } = commands.try_recv().unwrap() else {
                panic!("应重新获取在线地址");
            };
            assert_eq!(track_id, "42");
            assert!(commands.try_recv().is_err());
            s.apply_account_event(AccountEvent::OnlinePlayFailed {
                track_id: "41".into(),
                reason: "上一首失败".into(),
            });
            assert!(s.modal.is_none());
            assert_eq!(s.pending_online_play_id.as_deref(), Some("42"));
            assert!(s.pages.is_logged_in());
        }

        #[test]
        fn cached_cover_is_scaled_reused_and_can_be_loaded_again() {
            let (s, _, _) = fixture();
            let dir = std::env::temp_dir().join(format!("rplayer-cover-{}", std::process::id()));
            let url = "https://example.invalid/cover.png";
            let path = cover_cache_path(&dir, &cover_key(url));
            let png = include_bytes!("../../../packaging/linux/hicolor/128x128/apps/rplayer.png");
            splayer_native::offline_cache::write_file_atomic(&path, png).unwrap();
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
            assert_eq!(s.pages.local_liked_rows().len(), 1);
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
            assert!(s.pending_online_play_id.is_none());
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
            clear_account_files(&dir);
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
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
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
