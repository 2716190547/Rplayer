pub mod account_sync;
#[cfg(target_os = "android")]
pub mod android;
mod audio;
mod hotkeys;
mod lyrics;
#[cfg(target_os = "linux")]
mod mpris;
mod playback;
mod settings;
pub mod tray;
pub mod updater;
mod views_pages;
mod views_shell;
#[cfg(target_arch = "wasm32")]
mod web;

pub use splayer_state::{desktop, local_state, pages};
pub use splayer_ui::{brand, color, icons, ui};

use account_sync::{
    AccountCmd, AccountEvent, AccountHandle, CommentRequest, DetailRequest, DetailSource,
    LikeChange, QrState,
};
use audio::Audio;
use color::{AccentPreset, CoverPalette};
use desktop::{ControlCommand, DesktopHub, SurfaceId};
use pages::{
    CatalogRow, CloseBehavior, CoverLayout, EqPreset, LayoutMode, LikedTab, ModalKind, PageId,
    PageState, SubAlbumCard, SubArtistCard, catalog_row_from_online, default_local_catalog,
    sample_catalog,
};
use rune::{
    AppSpec, CloseResponse, Color, Curve, Cx, Easing, El, Image, ImageCache, Live, PlayerState,
    QuitReason, QuitResponse, TextEdit, Transition, Tx, Waker, col, el, row,
};
use splayer_core::netease::{CommentPage, OnlineTrack, SessionState};
use std::{
    cell::Cell,
    collections::{HashSet, VecDeque},
    path::PathBuf,
    time::Duration,
};
use tray::{TrayCommand, TrayController, TraySnapshot};
use ui::{LayoutClass, Locale, Palette, Strings, ThemeMode};
use views_pages::{page_content, render_modal};
use views_shell::{
    MOBILE_DOCK_GAP, MOBILE_DOCK_H, MOBILE_DOCK_INSET, MOBILE_DOCK_OVERLAP, MOBILE_HEADER_H,
    PLAYER_BAR_H, QUEUE_DRAWER_W, SIDEBAR_COLLAPSED_W, SIDEBAR_EXPANDED_W, full_player,
    mobile_player_bar, mobile_tab_bar, player_bar, queue_drawer, sidebar, top_header,
};

const WIDTH: f32 = 532.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum CommentTab {
    #[default]
    Hot,
    Latest,
}

#[derive(Default)]
struct CommentPanel {
    page: Option<CommentPage>,
    pending: Option<CommentRequest>,
    failed: bool,
    tab: CommentTab,
}

struct OnlineDetail {
    name: String,
    cover: Option<String>,
    request: DetailRequest,
    tracks: Vec<CatalogRow>,
    pending: bool,
    failed: bool,
    more: bool,
}

pub struct Session {
    song_menu: Option<(CatalogRow, rune::PointerPress)>,
    detail: Option<OnlineDetail>,
    detail_serial: u64,
    #[cfg(target_arch = "wasm32")]
    pending_cache: Option<PathBuf>,
    path: PathBuf,
    wake: Waker,
    pub audio: Audio,
    cover: Option<Image>,
    lines: Vec<lyrics::Line>,
    pub line: Option<usize>,
    lyric_ms: u64,
    progress: Live<f32>,
    bar_width: Cell<f32>,
    preview: Option<u64>,
    second: u64,
    elapsed_ms: u64,
    visible: bool,
    pub theme: ThemeMode,
    pub locale: Locale,
    pub accent_preset: AccentPreset,
    pub layout_mode: LayoutMode,
    pub cover_layout: CoverLayout,
    pub sidebar_collapsed: bool,
    pub mobile_drawer_open: bool,
    /// 移动端顶栏搜索框是否从图标展开；有输入内容时始终保持展开。
    pub mobile_search_open: bool,
    // 尚未手动选择时，单栏默认看封面，双栏默认显示歌词。
    full_show_lyrics: Option<bool>,
    full_lyrics_forced: bool,
    pub full_more_open: bool,
    pub queue_open: bool,
    queue_scroll_pending: bool,
    lyric_scroll_pending: bool,
    lyric_glide_start: Option<u64>,
    pub lyric_manual_scroll: bool,
    lyric_step_h: f32,
    comments: Option<CommentPanel>,
    comment_serial: u64,
    pub volume: f32,
    pub muted: bool,
    pub audio_preference: account_sync::AudioPreference,
    pub playback_rate: f32,
    pub show_remaining: bool,
    pub eq_enabled: bool,
    pub eq_preset: EqPreset,
    pub sleep_timer_min: Option<u32>,
    pub sleep_deadline_ms: Option<u64>,
    pub lyric_offset_ms: i64,
    hotkeys: hotkeys::Hotkeys,
    pub shortcuts: bool,
    pub show_translation: bool,
    pub bar_lyrics: bool,
    pub save_translation: bool,
    pub online_covers: bool,
    pub record_history: bool,
    pub include_beta_updates: bool,
    pub updater: updater::UpdateState,
    lyric_import: rune::Latest<Result<Vec<lyrics::Line>, String>>,
    lyric_export: rune::Latest<Result<(), String>>,
    original_lyrics: Option<Vec<lyrics::Line>>,
    pub motion_enabled: bool,
    pub fullscreen: bool,
    pub close_behavior: CloseBehavior,
    pub close_remember: bool,
    pub onboarding_completed: bool,
    pub background_mode: bool,
    pub tray: Option<TrayController>,
    #[cfg(target_os = "linux")]
    mpris: Option<mpris::MprisController>,
    pub modal: Option<(String, String)>,
    pub modal_kind: Option<ModalKind>,
    pub search_input: TextEdit,
    pub new_playlist_input: TextEdit,
    pub cookie_input: TextEdit,
    qr_id: u64,
    qr: Option<QrState>,
    pub cover_palette: CoverPalette,
    cover_palette_key: Option<String>,
    cover_backdrop_key: Option<String>,
    pub cover_backdrop: Option<Image>,
    pub play_morph: ui::PlayButtonAnim,
    pub pages: PageState,
    pub hub: DesktopHub,
    pub account: Option<AccountHandle>,
    pub active_online_track: Option<CatalogRow>,
    saved_queue_account_id: Option<i64>,
    pending_likes: VecDeque<LikeChange>,
    online_source: Option<account_sync::AudioSource>,
    playback: playback::Playback,
    playlist_loads: std::collections::HashMap<String, Result<(usize, usize), ()>>,
    img_cache: ImageCache,
    visible_covers: HashSet<String>,
    local_scan_rx: Option<std::sync::mpsc::Receiver<local_state::LocalLibraryEvent>>,
    local_scan_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

pub type State = Option<Session>;

fn setup(state: &mut State, wake: Waker) {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let path = PathBuf::from("low.wav");
    #[cfg(target_os = "ios")]
    let path = std::env::current_exe()
        .expect("无法定位 iOS 应用包")
        .with_file_name("low.wav");
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // macOS .app 安装包把默认样本放在 Contents/Resources/ 下，优先读取包内资源。
            if let Ok(exe) = std::env::current_exe()
                && let Some(bundled) = exe
                    .parent()
                    .and_then(|dir| dir.parent())
                    .map(|contents| contents.join("Resources/low.wav"))
                    .filter(|p| p.is_file())
            {
                return bundled;
            }
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/p0-01/low.wav")
        });
    let mut session = Session::open(path, wake);
    settings::load_preferences(&mut session);
    session.audio.set_rate(session.playback_rate, 0);
    if let Some(saved_pls) = local_state::load_local_playlists() {
        session.pages.playlists.retain(|p| p.is_online);
        session.pages.playlists.extend(saved_pls);
    }
    session.pages.stats_records = local_state::load_play_stats();
    let (scan_dirs, db_rows) = local_state::load_local_library_db();
    session.pages.local_scan_dirs = scan_dirs;
    if !db_rows.is_empty() {
        session.pages.replace_library(db_rows, false);
    }
    if let Some(saved) = local_state::load_playback_state() {
        session.restore_playback_state(saved);
    }
    session.start_tray();
    #[cfg(target_os = "linux")]
    session.start_mpris();
    session.updater.schedule_startup_check();
    #[cfg(not(target_arch = "wasm32"))]
    session.start_account_sync();
    *state = Some(session);
}

fn palette_for_path(path: &std::path::Path) -> CoverPalette {
    if path.file_name().is_some_and(|n| n == "high.wav") {
        CoverPalette {
            accent: 0xf97316,
            bg_primary: 0x1e1310,
            bg_secondary: 0x382018,
        }
    } else if path.file_name().is_some_and(|n| n == "album.wav") {
        CoverPalette {
            accent: 0x8b5cf6,
            bg_primary: 0x151120,
            bg_secondary: 0x281e3f,
        }
    } else {
        CoverPalette::default()
    }
}

impl Session {
    fn local_media(
        path: &std::path::Path,
        wake: &Waker,
        img_cache: &ImageCache,
    ) -> (Audio, Option<Image>, Vec<lyrics::Line>) {
        #[cfg(target_os = "android")]
        {
            // 两首离线样本直接从 APK 内存流播放，无需共享存储权限。
            let (audio, cover, lines): (&[u8], &[u8], &[u8]) = match path.to_str() {
                Some("high.wav") => (
                    include_bytes!("../../../fixtures/p0-01/high.wav"),
                    include_bytes!("../../../fixtures/p0-01/high.png"),
                    include_bytes!("../../../fixtures/p0-01/high.json"),
                ),
                _ => (
                    include_bytes!("../../../fixtures/p0-01/low.wav"),
                    include_bytes!("../../../fixtures/p0-01/low.png"),
                    include_bytes!("../../../fixtures/p0-01/low.json"),
                ),
            };
            (
                Audio::open(android::Source::Sample(audio), wake.clone()),
                Some(img_cache.load(cover.to_vec())),
                serde_json::from_slice(lines).unwrap_or_default(),
            )
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        {
            let cover = path.with_extension("png");
            (
                Audio::open(path, wake.clone()),
                cover
                    .is_file()
                    .then(|| img_cache.file_scaled(cover, 512.0, 2.0)),
                lyrics::load(path),
            )
        }
        #[cfg(target_arch = "wasm32")]
        {
            let name = path.to_string_lossy();
            (
                Audio::open(rune::MediaSource::Url(web::audio_url(&name)), wake.clone()),
                Some(img_cache.load(web::cover_bytes(&name))),
                serde_json::from_str(&web::lyrics_json(&name)).unwrap_or_default(),
            )
        }
    }

    pub fn open(path: PathBuf, wake: Waker) -> Self {
        let img_cache = ImageCache::new(wake.clone());
        let (audio, cover, lines) = Self::local_media(&path, &wake, &img_cache);
        let mut pages = PageState::new(default_local_catalog(&path));
        if path.is_file() && !pages.library.iter().any(|r| r.path.as_ref() == Some(&path)) {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            pages.library.insert(
                0,
                CatalogRow {
                    id: name.clone(),
                    title: name,
                    artist: String::new(),
                    album: String::new(),
                    path: Some(path.clone()),
                    duration_ms: 0,
                    play_count: 0,
                    format: path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_uppercase(),
                    ..pages.library[0].clone()
                },
            );
        }
        let mut hub = DesktopHub::new(pages.library.clone());
        if let Some(index) = pages.library.iter().position(|r| {
            r.path.as_ref() == Some(&path)
                || path.file_stem().and_then(|name| name.to_str()) == Some(&r.id)
        }) {
            hub.queue.select(index);
        }
        hub.subscribe(SurfaceId::Main, true);
        hub.subscribe(SurfaceId::Tray, false);
        hub.subscribe(SurfaceId::GlobalHotkey, false);
        let cover_palette = palette_for_path(&path);
        Self {
            song_menu: None,
            detail: None,
            detail_serial: 0,
            audio,
            cover,
            lines,
            #[cfg(target_arch = "wasm32")]
            pending_cache: Some(path.clone()),
            path,
            lyric_import: rune::Latest::new(wake.clone()),
            lyric_export: rune::Latest::new(wake.clone()),
            wake,
            line: None,
            preview: None,
            second: 0,
            elapsed_ms: 0,
            visible: false,
            lyric_ms: 0,
            progress: Live::new(0.0),
            bar_width: Cell::new(WIDTH),
            theme: ThemeMode::System,
            locale: Locale::ZhCn,
            accent_preset: AccentPreset::default(),
            layout_mode: LayoutMode::Default,
            cover_layout: CoverLayout::Centered,
            sidebar_collapsed: false,
            mobile_drawer_open: false,
            mobile_search_open: false,
            full_show_lyrics: None,
            full_lyrics_forced: false,
            full_more_open: false,
            queue_open: false,
            queue_scroll_pending: false,
            lyric_scroll_pending: false,
            lyric_glide_start: None,
            lyric_manual_scroll: false,
            lyric_step_h: 0.0,
            comments: None,
            comment_serial: 0,
            volume: 0.25,
            muted: false,
            audio_preference: Default::default(),
            playback_rate: 1.0,
            show_remaining: false,
            eq_enabled: false,
            eq_preset: EqPreset::Flat,
            sleep_timer_min: None,
            sleep_deadline_ms: None,
            lyric_offset_ms: 0,
            hotkeys: hotkeys::Hotkeys::default(),
            shortcuts: true,
            show_translation: true,
            bar_lyrics: true,
            save_translation: true,
            online_covers: true,
            record_history: true,
            include_beta_updates: false,
            updater: updater::UpdateState::default(),
            original_lyrics: None,
            motion_enabled: true,
            fullscreen: false,
            close_behavior: CloseBehavior::Ask,
            close_remember: false,
            onboarding_completed: false,
            background_mode: false,
            tray: None,
            #[cfg(target_os = "linux")]
            mpris: None,
            modal: None,
            modal_kind: None,
            search_input: TextEdit::new(""),
            new_playlist_input: TextEdit::new(""),
            cookie_input: TextEdit::new(""),
            qr_id: 0,
            qr: None,
            cover_palette,
            cover_palette_key: None,
            cover_backdrop_key: None,
            cover_backdrop: None,
            play_morph: ui::PlayButtonAnim::new(false),
            pages,
            hub,
            account: None,
            active_online_track: None,
            saved_queue_account_id: None,
            pending_likes: VecDeque::new(),
            online_source: None,
            playback: playback::Playback::new(),
            playlist_loads: Default::default(),
            img_cache,
            visible_covers: HashSet::new(),
            local_scan_rx: None,
            local_scan_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn start_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        self.tray = TrayController::start(self.wake.clone());
        self.sync_tray();
    }

    pub fn tray_snapshot(&self) -> TraySnapshot {
        TraySnapshot {
            title: self.current_title().to_string(),
            artist: self.current_artist().to_string(),
            playing: self.audio.state == PlayerState::Playing,
            liked: self.current_track_liked(),
            background_mode: self.background_mode,
            zh: self.locale == Locale::ZhCn,
        }
    }

    pub fn sync_tray(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let snap = self.tray_snapshot();
        if let Some(tray) = &mut self.tray {
            tray.sync(snap);
        }
    }

    /// 进入后台托盘轻量模式：关闭主窗口（由 Rune 释放 GPU 与交换链），保留音频与托盘。
    pub fn enter_background_mode(&mut self, tx: &mut Tx) {
        self.hotkeys.cancel();
        self.background_mode = true;
        self.visible = false;
        self.cancel_qr();
        self.modal = None;
        self.modal_kind = None;
        self.close_remember = false;
        self.mobile_drawer_open = false;
        self.hub.dispatch(ControlCommand::HideMain);
        tx.cancel_quit();
        self.sync_tray();
        tx.close_window();
    }

    pub fn exit_background_mode(&mut self) {
        if !self.background_mode {
            return;
        }
        self.background_mode = false;
        self.hub.dispatch(ControlCommand::ShowMain);
        self.sync_tray();
    }

    pub fn complete_onboarding(&mut self) {
        self.onboarding_completed = true;
        settings::save_preference("onboarding_completed", true.into());
    }

    pub fn set_close_behavior(&mut self, behavior: CloseBehavior) {
        self.close_behavior = behavior;
        settings::save_preference("close_behavior", behavior.as_str().into());
    }

    pub fn quit_app(&mut self, tx: &mut Tx) {
        self.cancel_qr();
        self.modal = None;
        self.modal_kind = None;
        self.close_remember = false;
        self.tray = None;
        #[cfg(target_os = "linux")]
        {
            self.mpris = None;
        }
        tx.quit();
    }

    pub fn handle_tray_command(&mut self, cmd: TrayCommand) {
        match cmd {
            #[cfg(target_os = "windows")]
            TrayCommand::TaskbarTheme(dark) => {
                if let Some(tray) = &self.tray {
                    tray.update_taskbar_icon(dark);
                }
            }
            TrayCommand::ShowMain => self.exit_background_mode(),
            TrayCommand::TogglePlay => self.press(),
            TrayCommand::Next => self.next_track(),
            TrayCommand::Prev => self.prev_track(),
            TrayCommand::ToggleLike => self.toggle_current_like(),
            TrayCommand::Quit => {
                self.tray = None;
            }
        }
    }

    pub fn start_account_sync(&mut self) {
        if self.account.is_some() {
            return;
        }
        let handle = AccountHandle::start(self.wake.clone());
        handle.send(AccountCmd::Startup);
        self.account = Some(handle);
    }

    pub fn send_account_cmd(&mut self, cmd: AccountCmd) {
        if matches!(cmd, AccountCmd::Logout) {
            self.stop_online();
        }
        if let AccountCmd::LoadPlaylistDetail(id) = &cmd {
            if matches!(self.playlist_loads.get(id), Some(Ok(_))) {
                return;
            }
            let sent = self
                .account
                .as_ref()
                .is_some_and(|handle| handle.send(AccountCmd::LoadPlaylistDetail(id.clone())));
            self.playlist_loads
                .insert(id.clone(), if sent { Ok((0, 0)) } else { Err(()) });
            return;
        }
        if let Some(handle) = &self.account {
            handle.send(cmd);
        }
    }

    fn open_detail(&mut self, source: DetailSource, name: &str, cover: Option<String>) {
        self.detail = Some(OnlineDetail {
            name: name.into(),
            cover,
            request: DetailRequest {
                source,
                offset: 0,
                serial: 0,
            },
            tracks: vec![],
            pending: false,
            failed: false,
            more: true,
        });
        self.pages.navigate(PageId::OnlineDetail);
        self.load_detail();
    }

    fn load_detail(&mut self) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        if detail.pending || !detail.more {
            return;
        }
        self.detail_serial += 1;
        detail.request.serial = self.detail_serial;
        detail.pending = self
            .account
            .as_ref()
            .is_some_and(|a| a.send(AccountCmd::LoadDetail(detail.request)));
        detail.failed = !detail.pending;
    }

    fn close_comments(&mut self) {
        let Some(panel) = self.comments.take() else {
            return;
        };
        self.queue_scroll_pending = self.queue_open;
        if panel.pending.is_some() && let Some(account) = &self.account {
            account.request_comments(None);
        }
    }

    fn toggle_comments(&mut self) {
        if self.comments.is_some() {
            self.close_comments();
        } else {
            self.full_more_open = false;
            self.comments = Some(CommentPanel::default());
            self.load_comments();
        }
    }

    fn refresh_comments(&mut self) {
        let Some(panel) = &mut self.comments else {
            return;
        };
        let had_pending = panel.pending.take().is_some();
        panel.page = None;
        panel.failed = false;
        if had_pending && let Some(account) = &self.account {
            account.request_comments(None);
        }
        self.load_comments();
    }

    fn load_comments(&mut self) {
        let Some(panel) = &mut self.comments else {
            return;
        };
        let Some(track) = &self.active_online_track else {
            return;
        };
        if panel.pending.is_some() || track.source != "netease" {
            return;
        }
        let offset = match &panel.page {
            Some(page) => match page.next_offset {
                Some(next) => next,
                None => return,
            },
            None => 0,
        };
        self.comment_serial += 1;
        let req = CommentRequest {
            song_id: track.id.clone(),
            serial: self.comment_serial,
            offset,
        };
        panel.failed = !self
            .account
            .as_ref()
            .is_some_and(|a| a.request_comments(Some(req.clone())));
        if !panel.failed {
            panel.pending = Some(req);
        }
    }

    fn toggle_queue(&mut self) {
        self.full_more_open = false;
        // 评论可临时覆盖队列，点队列按钮时直接切回队列。
        self.queue_open = self.comments.is_some() || !self.queue_open;
        self.close_comments();
        self.queue_scroll_pending = self.queue_open;
    }

    /// 评论和队列暂用右栏，关闭后恢复用户选择；加载中不随空歌词来回跳动。
    pub(crate) fn effective_cover_centered(&self) -> bool {
        if self.queue_open || self.comments.is_some() {
            return false;
        }
        if self.full_show_lyrics == Some(false) {
            return true;
        }
        !self.full_lyrics_forced
            && !self.playback.resolving
            && self.audio.state != PlayerState::Loading
            && self.lines.is_empty()
            && self.hub.queue.current().is_some()
    }

    fn set_full_lyrics(&mut self, show: bool) {
        self.full_more_open = false;
        self.queue_open = false;
        self.close_comments();
        self.full_show_lyrics = Some(show);
        self.full_lyrics_forced = show;
    }

    fn start_qr(&mut self) {
        self.qr_id += 1;
        self.cookie_input = TextEdit::new("");
        self.qr = Some(
            if self
                .account
                .as_ref()
                .is_some_and(|handle| handle.send(AccountCmd::StartQr(self.qr_id)))
            {
                QrState::Loading
            } else {
                QrState::Failed
            },
        );
    }

    fn cancel_qr(&mut self) {
        if self.qr.take().is_some() {
            self.send_account_cmd(AccountCmd::CancelQr);
        }
    }

    fn image_for(&self, url: Option<&str>, size: f32) -> Option<Image> {
        if self.background_mode || !self.online_covers {
            return None;
        }
        let url = url.filter(|u| !u.trim().is_empty())?;
        self.account.as_ref()?.cover(&self.img_cache, url, size)
    }

    fn current_cover(&self) -> Option<Image> {
        match &self.active_online_track {
            Some(track) => self.image_for(track.cover_url.as_deref(), 256.0),
            None => self.cover.clone(),
        }
    }

    /// 全屏主封面按需请求更高分辨率原图；列表与模糊背景继续使用小图缓存。
    fn current_cover_full(&self) -> Option<Image> {
        match &self.active_online_track {
            Some(track) => {
                let url = track
                    .online_track
                    .as_ref()
                    .and_then(|t| t.cover_original.as_deref())
                    .or(track.cover_url.as_deref());
                self.image_for(url, 512.0)
            }
            None => self.cover.clone(),
        }
    }

    pub fn open_playlist(&mut self, playlist_id: &str) {
        self.pages.selected_playlist = Some(playlist_id.to_string());
        self.pages.navigate(PageId::Collection);
        self.fullscreen = false;
        let need_fetch = self
            .pages
            .playlists
            .iter()
            .find(|p| p.id == playlist_id)
            .is_some_and(|p| p.is_online && !p.tracks_loaded);
        if need_fetch {
            self.send_account_cmd(AccountCmd::LoadPlaylistDetail(playlist_id.to_string()));
        }
    }

    fn load_online_likes(&mut self, ids: Vec<String>, tracks: Vec<OnlineTrack>) {
        if let Some(pl) = self.pages.playlists.iter().find(|p| p.is_online)
            && !matches!(self.playlist_loads.get(&pl.id), Some(Err(())))
        {
            self.playlist_loads.remove(&pl.id);
        }
        self.pages.replace_online_likes(ids, tracks);
        // 账号线程顺序处理命令。同步结果或失败回滚到达时，保留之后的点击。
        for change in &self.pending_likes {
            self.pages.apply_online_like(change);
        }
        self.hub.liked = self.current_track_liked();
    }

    pub fn apply_account_event(&mut self, evt: AccountEvent) {
        match evt {
            AccountEvent::Detail(req, result) => {
                let Some(detail) = &mut self.detail else {
                    return;
                };
                if !detail.pending || detail.request != req {
                    return;
                }
                detail.pending = false;
                match result {
                    Ok((tracks, more)) => {
                        // 翻页偏移按服务端行数累加，列表按歌曲 ID 去重。
                        detail.request.offset += tracks.len();
                        let mut seen: HashSet<_> =
                            detail.tracks.iter().map(|r| r.id.clone()).collect();
                        let old_len = detail.tracks.len();
                        detail.tracks.extend(
                            tracks
                                .into_iter()
                                .filter(|t| seen.insert(t.id.clone()))
                                .map(catalog_row_from_online),
                        );
                        detail.more = more && detail.tracks.len() > old_len;
                    }
                    Err(_) => detail.failed = true,
                }
            }
            AccountEvent::Comments(req, result) => {
                let Some(panel) = &mut self.comments else {
                    return;
                };
                if panel.pending.as_ref() != Some(&req)
                    || !self
                        .active_online_track
                        .as_ref()
                        .is_some_and(|t| t.id == req.song_id)
                {
                    return;
                }
                panel.pending = None;
                match result {
                    Ok(page) => match &mut panel.page {
                        Some(current) => current.append(page),
                        None => panel.page = Some(page),
                    },
                    Err(_) => panel.failed = true,
                }
            }
            AccountEvent::Qr(id, status) => {
                if self.qr_id == id
                    && self.qr.is_some()
                    && matches!(self.modal_kind, Some(ModalKind::Login))
                {
                    self.qr = Some(status);
                }
            }
            AccountEvent::LegacyAvailability(ok) => {
                self.pages.legacy_import_available = ok;
            }
            AccountEvent::SyncStatus {
                syncing,
                message,
                error,
            } => {
                self.pages.is_syncing = syncing;
                self.pages.sync_status = message;
                self.pages.sync_error = error;
            }
            AccountEvent::AccountHydrated(payload) => {
                let was_logged_in = self.pages.is_logged_in();
                if let Some(profile) = payload.profile {
                    if let Some(saved_uid) = self.saved_queue_account_id.take()
                        && saved_uid != profile.user_id
                    {
                        self.strip_online_queue_items();
                    }
                    self.cancel_qr();
                    self.cookie_input = TextEdit::new("");
                    self.pages.session = SessionState::Active { profile };
                }
                if let Some(lv) = payload.level {
                    self.pages.user_level = Some(lv);
                }
                if !payload.playlists.is_empty() {
                    self.pages.merge_playlists(&payload.playlists);
                }
                self.load_online_likes(payload.liked_ids, payload.liked_tracks);
                if !was_logged_in && self.pages.is_logged_in() {
                    self.pages.liked_tab = LikedTab::Online;
                }
                if !payload.daily_songs.is_empty() {
                    self.pages.daily_songs = payload
                        .daily_songs
                        .into_iter()
                        .map(catalog_row_from_online)
                        .collect();
                }
                self.pages.cloud_count = payload.cloud_count;
                self.pages.cloud_size_bytes = payload.cloud_size;
                self.pages.cloud_max_size_bytes = payload.cloud_max_size;
                if !payload.cloud_tracks.is_empty() {
                    self.pages.cloud_tracks = payload
                        .cloud_tracks
                        .into_iter()
                        .map(catalog_row_from_online)
                        .collect();
                }
                if !payload.sub_albums.is_empty() {
                    self.pages.sub_albums =
                        payload.sub_albums.iter().map(SubAlbumCard::from).collect();
                }
                if !payload.sub_artists.is_empty() {
                    self.pages.sub_artists = payload
                        .sub_artists
                        .iter()
                        .map(|a| SubArtistCard {
                            id: a.id.clone(),
                            name: a.name.clone(),
                            cover_url: a.cover.clone(),
                            album_count: a.album_count,
                            accent: pages::accent_for_key(&a.id),
                        })
                        .collect();
                }
                if !payload.history.is_empty() {
                    self.pages.history = payload
                        .history
                        .into_iter()
                        .map(|h| catalog_row_from_online(h.track))
                        .collect();
                    self.pages.history_total = payload.history_total.max(self.pages.history.len());
                }
                if !payload.search_history.is_empty() {
                    self.pages.search_history = payload.search_history;
                }
                self.pages.last_synced_at = payload.last_synced_at;
            }
            AccountEvent::PlaylistProgress(id, shown, total) => {
                self.playlist_loads.insert(id, Ok((shown, total)));
            }
            AccountEvent::PlaylistFailed(id) => {
                self.playlist_loads.insert(id, Err(()));
            }
            AccountEvent::PlaylistDetailLoaded {
                playlist_id,
                tracks,
            } => {
                self.playlist_loads.remove(&playlist_id);
                let rows: Vec<_> = tracks.into_iter().map(catalog_row_from_online).collect();
                if let Some(pl) = self
                    .pages
                    .playlists
                    .iter_mut()
                    .find(|p| p.id == playlist_id)
                {
                    pl.track_ids = rows.iter().map(|t| t.id.clone()).collect();
                    pl.track_count = rows.len();
                    pl.tracks = rows;
                    pl.tracks_loaded = true;
                }
            }
            AccountEvent::OnlineSearchLoaded { query, tracks } => {
                if self.pages.search_query.trim() != query {
                    return;
                }
                self.pages.online_search_query = query;
                self.pages.online_search_results =
                    tracks.into_iter().map(catalog_row_from_online).collect();
            }
            AccountEvent::OnlinePlay(request, result) => self.resolve_play(request, result),
            AccountEvent::OnlineLyrics(request, lines) => self.resolve_lyrics(request, lines),
            AccountEvent::LikeSaved => {
                self.pending_likes.pop_front();
            }
            AccountEvent::PlaylistTrackAdded { .. } => {}
            AccountEvent::PlaylistTrackAddFailed {
                playlist_id,
                track_id,
                error,
            } => {
                if let Some(pl) = self
                    .pages
                    .playlists
                    .iter_mut()
                    .find(|p| p.id == playlist_id)
                {
                    pl.track_ids.retain(|id| id != &track_id);
                    pl.tracks.retain(|r| r.id != track_id);
                    pl.track_count = pl.track_ids.len();
                }
                self.modal = Some((
                    "加入歌单失败".to_string(),
                    if error.is_empty() {
                        "服务端未确认写入，已回滚".to_string()
                    } else {
                        error
                    },
                ));
            }
            AccountEvent::LikedTracksLoaded {
                ids,
                tracks,
                failed_change,
            } => {
                if let Some(reason) = failed_change {
                    self.pending_likes.pop_front();
                    let message = if reason.is_empty() {
                        "网易云未确认本次操作，请稍后重试".to_string()
                    } else {
                        reason
                    };
                    self.pages.sync_error = Some(format!("红心同步失败：{message}"));
                    self.modal = Some(("红心同步失败".to_string(), message));
                }
                self.load_online_likes(ids, tracks);
            }
            AccountEvent::LoggedOut => {
                self.cancel_qr();
                self.close_comments();
                self.pages.session = SessionState::Anonymous;
                self.pages.user_level = None;
                self.pages.playlists.retain(|p| !p.is_online);
                self.pages.selected_playlist = self.pages.playlists.first().map(|p| p.id.clone());
                self.pending_likes.clear();
                self.pages.online_liked_ids.clear();
                self.pages.online_liked_tracks.clear();
                self.pages.daily_songs.clear();
                self.pages.cloud_tracks.clear();
                self.pages.cloud_count = 0;
                self.pages.cloud_size_bytes = 0;
                self.pages.cloud_max_size_bytes = 0;
                self.pages.sub_albums.clear();
                self.pages.sub_artists.clear();
                self.detail = None;
                self.pages.back_stack.retain(|p| *p != PageId::OnlineDetail);
                self.pages
                    .forward_stack
                    .retain(|p| *p != PageId::OnlineDetail);
                if self.pages.page == PageId::OnlineDetail {
                    self.pages.page = PageId::Home;
                }
                self.pages.online_search_results.clear();
                self.pages.liked_tab = LikedTab::Local;
                self.pages.is_syncing = false;
                self.song_menu = None;
                self.pages.sync_status = "已退出登录".to_string();
                self.pages.sync_error = None;
                self.pages.last_synced_at = None;
                self.saved_queue_account_id = None;
                self.stop_online();
                self.strip_online_queue_items();
                self.playlist_loads.clear();
            }
        }
    }

    pub fn current_track_id(&self) -> &str {
        if let Some(t) = &self.active_online_track {
            return t.id.as_str();
        }
        if let Some(row) = self.hub.queue.current()
            && (!self.playback.preloading || row.path.as_ref() == Some(&self.path))
        {
            return &row.id;
        }
        self.path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("low")
    }

    fn buffering(&self) -> bool {
        self.playback.resolving
            || (self.online_source.is_some() && self.audio.state == PlayerState::Loading)
    }

    fn play_label(&self, strings: &Strings) -> &'static str {
        if self.buffering() {
            strings.tr("加载中", "Loading")
        } else if self.audio.state == PlayerState::Playing {
            strings.pause
        } else {
            strings.play
        }
    }

    fn playback_badge(&self, strings: &Strings) -> Option<&'static str> {
        use account_sync::AudioSource;
        if self.buffering() {
            return Some(self.play_label(strings));
        }
        match self.online_source {
            Some(AudioSource::Trial) => Some(strings.tr("试听", "Preview")),
            Some(AudioSource::Cloud) => Some(strings.tr("云盘", "Cloud")),
            Some(AudioSource::Fallback) => Some(strings.tr("替代音源", "Alt")),
            Some(AudioSource::Original)
                if self.active_online_track.as_ref().is_some_and(|t| t.cloud) =>
            {
                Some(strings.tr("云盘", "Cloud"))
            }
            _ => None,
        }
    }

    fn playback_title(&self, strings: &Strings) -> std::borrow::Cow<'_, str> {
        let title = self.current_title();
        match self.playback_badge(strings) {
            Some(source) => format!("[{source}] {title}").into(),
            None => title.into(),
        }
    }

    pub fn current_title(&self) -> &str {
        if let Some(t) = &self.active_online_track {
            return t.title.as_str();
        }
        self.hub
            .queue
            .current()
            .filter(|r| r.id == self.current_track_id())
            .map(|r| r.title.as_str())
            .unwrap_or_else(|| {
                self.path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("未命名曲目")
            })
    }

    pub fn current_artist(&self) -> &str {
        if let Some(t) = &self.active_online_track {
            return t.artist.as_str();
        }
        self.hub
            .queue
            .current()
            .filter(|r| r.id == self.current_track_id())
            .map(|r| r.artist.as_str())
            .unwrap_or("Rplayer 本地音频")
    }

    pub fn current_album(&self) -> &str {
        if let Some(t) = &self.active_online_track {
            return t.album.as_str();
        }
        self.hub
            .queue
            .current()
            .filter(|r| r.id == self.current_track_id())
            .map(|r| r.album.as_str())
            .unwrap_or("P0 离线基准辑")
    }

    fn is_current_row(&self, item: &CatalogRow) -> bool {
        match &self.active_online_track {
            Some(track) => item.same_recording(track),
            None => {
                item.online_track.is_none()
                    && item.id == self.current_track_id()
                    && item.path.as_ref().is_none_or(|path| path == &self.path)
            }
        }
    }

    pub fn current_track_liked(&self) -> bool {
        if let Some(track) = &self.active_online_track {
            self.pages.is_liked(track)
        } else {
            self.pages.liked_ids.contains(self.current_track_id())
        }
    }

    pub fn toggle_current_like(&mut self) {
        if let Some(row) = &self.active_online_track {
            let Some(track) = row.online_track.clone() else {
                self.modal = Some(("喜欢歌曲".into(), "缺少在线曲目信息，请重新加载歌曲".into()));
                return;
            };
            self.toggle_online_like(track);
        } else {
            let id = self.current_track_id().to_owned();
            self.toggle_local_like(&id);
        }
    }

    fn toggle_local_like(&mut self, id: &str) {
        self.pages.toggle_like(id);
        if self.active_online_track.is_none() && self.current_track_id() == id {
            self.notify_current_like();
        }
    }

    fn toggle_online_like(&mut self, track: std::sync::Arc<OnlineTrack>) {
        if !self.pages.is_logged_in() {
            self.modal = Some(("喜欢歌曲".into(), "请先登录网易云账号".into()));
            return;
        }
        let change = LikeChange {
            like: !self.pages.online_liked_ids.contains(&track.id),
            track,
        };
        if !self
            .account
            .as_ref()
            .is_some_and(|handle| handle.send(AccountCmd::ToggleLike(change.clone())))
        {
            self.modal = Some((
                "红心同步失败".into(),
                "账号同步服务不可用，请重启应用".into(),
            ));
            return;
        }
        self.pages.apply_online_like(&change);
        if self.active_online_track.is_some() && self.current_track_id() == change.track.id {
            self.notify_current_like();
        }
        self.pending_likes.push_back(change);
    }

    fn notify_current_like(&mut self) {
        self.hub.dispatch(ControlCommand::ToggleLike);
        self.hub.liked = self.current_track_liked();
    }

    pub fn set_playback_rate(&mut self, rate: f32) {
        let clamped = if rate.is_finite() {
            rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.playback_rate = clamped;
        self.audio.set_rate(clamped, self.playback.now);
        settings::save_preference("playback_rate", serde_json::json!(clamped));
    }

    pub fn set_sleep_timer(&mut self, minutes: Option<u32>) {
        self.sleep_timer_min = minutes;
        self.sleep_deadline_ms = minutes.map(|m| self.playback.now.saturating_add(u64::from(m) * 60_000));
    }

    pub fn save_playback_snapshot(&self) {
        let account_id = self
            .pages
            .user_profile()
            .map(|p| p.user_id)
            .or(self.saved_queue_account_id);
        let state = local_state::SavedPlaybackState {
            account_id,
            items: self
                .hub
                .queue
                .items()
                .iter()
                .map(local_state::SavedQueueItem::from)
                .collect(),
            current_index: self.hub.queue.current_slot(),
            repeat_one: self.hub.queue.repeat_one,
            position_ms: self.second.saturating_mul(1000),
            volume: self.volume,
            muted: self.muted,
        };
        local_state::save_playback_state(&state);
    }

    fn strip_online_queue_items(&mut self) {
        let has_online = self
            .hub
            .queue
            .items()
            .iter()
            .any(|item| item.path.is_none() && item.source != "local");
        if !has_online {
            return;
        }
        let repeat = self.hub.queue.repeat_one;
        let old_current = self.hub.queue.current_slot();
        let mut next_current = None;
        let mut kept = Vec::new();
        for (idx, item) in self.hub.queue.items().iter().cloned().enumerate() {
            if item.path.is_some() || item.source == "local" {
                if old_current == Some(idx) {
                    next_current = Some(kept.len());
                }
                kept.push(item);
            }
        }
        let idx = next_current.unwrap_or(0);
        let mut q = splayer_core::queue::Queue::new(kept, idx);
        q.repeat_one = repeat;
        self.hub.queue = q;
        self.active_online_track = None;
    }

    /// 重启恢复轻量播放现场，默认保持暂停态，不持久化临时在线 URL。
    /// 启动时账号状态尚未同步完成，先保留原账号归属并延后到账号水合/登出时剥离。
    pub fn restore_playback_state(&mut self, saved: local_state::SavedPlaybackState) {
        let current_account = self.pages.user_profile().map(|p| p.user_id);
        let saved = if current_account.is_some() {
            self.saved_queue_account_id = None;
            saved.filter_for_account(current_account)
        } else {
            self.saved_queue_account_id = saved.account_id;
            saved
        };
        self.volume = saved.volume.clamp(0.0, 1.0);
        self.muted = saved.muted;
        self.audio
            .set_volume(if self.muted { 0.0 } else { self.volume });
        if !saved.items.is_empty() {
            let rows: Vec<CatalogRow> = saved
                .items
                .into_iter()
                .map(local_state::SavedQueueItem::into_catalog_row)
                .collect();
            let idx = saved.current_index.unwrap_or(0).min(rows.len() - 1);
            let mut q = splayer_core::queue::Queue::new(rows, idx);
            q.repeat_one = saved.repeat_one;
            self.hub.queue = q;
            self.hub.origin = desktop::Origin::Single;
            self.second = saved.position_ms / 1000;
            if let Some(item) = self.hub.queue.current().cloned() {
                if item.online_track.is_some() {
                    self.active_online_track = Some(item);
                    self.online_source = None;
                } else if let Some(path) = item.path
                    && path.is_file()
                {
                    self.active_online_track = None;
                    self.path = path;
                    self.cover_palette = palette_for_path(&self.path);
                    self.reload_local_media();
                }
            }
        }
        self.hub.playing = false;
    }

    pub fn add_track_to_playlist(&mut self, playlist_id: &str, track_id: &str) {
        let track_row = self
            .hub
            .queue
            .items()
            .iter()
            .find(|r| r.id == track_id)
            .or_else(|| self.active_online_track.as_ref().filter(|r| r.id == track_id))
            .or_else(|| self.pages.library.iter().find(|r| r.id == track_id))
            .or_else(|| self.pages.daily_songs.iter().find(|r| r.id == track_id))
            .or_else(|| self.pages.cloud_tracks.iter().find(|r| r.id == track_id))
            .or_else(|| {
                self.pages
                    .online_search_results
                    .iter()
                    .find(|r| r.id == track_id)
            })
            .cloned();
        let liked_id = self
            .pages
            .playlists
            .iter()
            .find(|p| p.is_online && !p.subscribed)
            .map(|p| p.id.clone());
        if liked_id.as_deref() == Some(playlist_id) {
            if let Some(online) = track_row.and_then(|r| r.online_track) {
                if !self.pages.online_liked_ids.contains(&online.id) {
                    self.toggle_online_like(online);
                }
            } else {
                self.modal = Some((
                    "加入歌单".into(),
                    "仅支持将网易云在线歌曲加入「我喜欢的音乐」".into(),
                ));
            }
            return;
        }
        let Some(pl) = self.pages.playlists.iter_mut().find(|p| p.id == playlist_id) else {
            return;
        };
        if pl.is_online {
            if pl.subscribed {
                self.modal = Some(("加入歌单".into(), "收藏的在线歌单为只读，无法添加曲目".into()));
                return;
            }
            let Some(row) = track_row else { return };
            let Some(online) = row.online_track.clone() else {
                self.modal = Some(("加入歌单".into(), "本地歌曲暂不能写入在线歌单".into()));
                return;
            };
            if pl.track_ids.contains(&online.id) {
                return;
            }
            pl.track_ids.push(online.id.clone());
            pl.tracks.push(row);
            pl.track_count = pl.track_ids.len();
            if !self.account.as_ref().is_some_and(|a| {
                a.send(AccountCmd::AddToPlaylist {
                    playlist_id: playlist_id.to_string(),
                    track: online.clone(),
                })
            }) {
                self.apply_account_event(AccountEvent::PlaylistTrackAddFailed {
                    playlist_id: playlist_id.to_string(),
                    track_id: online.id.clone(),
                    error: "账号同步服务不可用，请稍后重试".into(),
                });
            }
        } else {
            if !pl.track_ids.contains(&track_id.to_string()) {
                pl.track_ids.push(track_id.to_string());
                pl.track_count = pl.track_ids.len();
            }
            local_state::save_local_playlists(&self.pages.playlists);
        }
    }

    pub fn start_local_scan(&mut self, add_dir: Option<String>, remove_dir: Option<String>) {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            self.local_scan_cancel
                .store(true, std::sync::atomic::Ordering::Release);
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            self.local_scan_cancel = cancel.clone();
            self.pages.local_scanning = true;
            self.pages.local_scan_progress = "正在扫描…".into();
            self.local_scan_rx = Some(local_state::spawn_local_scan(
                add_dir,
                remove_dir,
                true,
                cancel,
                self.wake.clone(),
            ));
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        let _ = (add_dir, remove_dir);
    }

    pub fn cancel_local_scan(&mut self) {
        self.local_scan_cancel
            .store(true, std::sync::atomic::Ordering::Release);
        self.pages.local_scanning = false;
        self.pages.local_scan_progress = "已取消扫描".into();
    }

    pub fn set_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.volume = v;
        self.muted = v <= 0.001;
        self.audio.set_volume(if self.muted { 0.0 } else { v });
        self.save_playback_snapshot();
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.audio
            .set_volume(if self.muted { 0.0 } else { self.volume });
        self.save_playback_snapshot();
    }

    fn replace_audio(&mut self, mut audio: Audio, lines: Vec<lyrics::Line>) {
        audio.set_volume(if self.muted { 0.0 } else { self.volume });
        audio.set_rate(self.playback_rate, self.playback.now);
        self.audio = audio;
        self.lyric_import.cancel();
        self.original_lyrics = None;
        self.lines = lines;
        self.line = None;
        self.preview = None;
        self.second = 0;
        self.lyric_ms = 0;
        self.progress.set(0.0);
    }

    fn clear_cover_visuals(&mut self) {
        self.cover_palette_key = None;
        self.cover_backdrop_key = None;
        self.cover_backdrop = None;
    }

    /// 封面像素就绪后仅执行一次主色提取与低分辨率模糊底图生成，避免每帧处理图像。
    fn sync_cover_visuals(&mut self) -> bool {
        let key = match &self.active_online_track {
            Some(track) => track
                .cover_url
                .as_deref()
                .filter(|u| !u.trim().is_empty())
                .map(|u| format!("url:{u}")),
            None => self
                .cover
                .is_some()
                .then(|| format!("local:{}", self.path.display())),
        };
        let Some(key) = key else {
            let had = self.cover_palette_key.is_some() || self.cover_backdrop.is_some();
            self.clear_cover_visuals();
            return had;
        };
        let need_palette = self.cover_palette_key.as_deref() != Some(key.as_str());
        let need_backdrop =
            self.fullscreen && self.cover_backdrop_key.as_deref() != Some(key.as_str());
        if !need_palette && !need_backdrop {
            return false;
        }
        let Some(img) = self.current_cover() else {
            return false;
        };
        if img.error().is_some() || img.pixels().size() == (0, 0) {
            return false;
        }
        let Some((iw, ih, rgba)) = img.pixels().to_rgba() else {
            return false;
        };
        let mut updated = false;
        if need_palette {
            self.cover_palette = color::extract_palette_rgba(&rgba);
            self.cover_palette_key = Some(key.clone());
            updated = true;
        }
        if need_backdrop
            && let Some((bw, bh, blurred)) = color::build_blurred_cover_backdrop(iw, ih, &rgba)
        {
            self.cover_backdrop = Some(self.img_cache.rgba(bw, bh, blurred));
            self.cover_backdrop_key = Some(key);
            updated = true;
        }
        updated
    }

    fn reload_local_media(&mut self) {
        let (audio, cover, lines) = Self::local_media(&self.path, &self.wake, &self.img_cache);
        self.cover = cover;
        self.clear_cover_visuals();
        self.replace_audio(audio, lines);
    }

    fn dismiss(&mut self, tx: &mut Tx, navigate_back: bool) -> bool {
        if self.modal.is_some() || self.modal_kind.is_some() {
            if matches!(self.modal_kind, Some(ModalKind::CloseConfirm { .. })) {
                tx.cancel_quit();
            }
            if self.modal_kind == Some(ModalKind::Trial) {
                self.stop_playback();
            }
            self.cancel_qr();
            self.cookie_input = TextEdit::new("");
            self.modal = None;
            self.modal_kind = None;
            self.close_remember = false;
        } else if self.song_menu.take().is_some() {
            return true;
        } else if self.full_more_open {
            self.full_more_open = false;
        } else if self.comments.is_some() {
            self.close_comments();
        } else if self.queue_open {
            self.queue_open = false;
        } else if self.mobile_drawer_open {
            self.mobile_drawer_open = false;
        } else if self.fullscreen {
            self.fullscreen = false;
        } else {
            return navigate_back && self.pages.go_back();
        }
        true
    }

    pub fn lyric_index_at(&self, ms: u64) -> Option<usize> {
        lyrics::current(&self.lines, ms, self.lyric_offset_ms)
    }

    fn refresh(&mut self, ms: u64, tx: &mut Tx) -> bool {
        let line = self.lyric_index_at(ms);
        let second = ms / 1000;
        let line_moved = self.line != line;
        let changed = line_moved || self.second != second;
        let advance = self.line.zip(line).is_some_and(|(a, b)| b == a + 1);
        self.line = line;
        self.second = second;
        self.lyric_ms = ms.saturating_add_signed(self.lyric_offset_ms);
        if self.fullscreen && self.lyric_step_h > 0.0 && self.preview.is_none() {
            // 仅连续播放时平滑跟行，拖动或跳转直接定位，避免快速滚过整段歌词。
            let glide = self.motion_enabled && advance && !self.lyric_scroll_pending;
            if glide {
                tx.animated();
            }
            if !self.lyric_manual_scroll && (line_moved || self.lyric_scroll_pending) {
                self.lyric_scroll_pending = false;
                self.lyric_glide_start = (glide && self.audio.state == PlayerState::Playing)
                    .then_some(self.playback.now);
                let target = line.unwrap_or(0) as f32 * self.lyric_step_h;
                let key = format!("lyrics-scroll-{}", self.current_track_id());
                if glide {
                    tx.scroll_to_with(key, 0.0, target, lyrics::scroll_spring());
                } else {
                    tx.scroll_to_y(key, target);
                }
            }
        }
        self.progress
            .set(self.bar_width.get() * ms as f32 / self.audio.duration_ms.max(1) as f32);
        changed
    }

    fn preset_color(&self, preset: AccentPreset, dark: bool) -> u32 {
        let source = if self.cover_palette_key.is_some() {
            Some(self.cover_palette.accent)
        } else if let Some(track) = &self.active_online_track {
            track.cover_url.as_ref().map(|_| track.accent)
        } else {
            self.cover
                .as_ref()
                .filter(|img| img.error().is_none())
                .map(|_| self.cover_palette.accent)
        };
        preset.rgb(dark, source)
    }

    pub fn active_palette(&self, system_dark: bool) -> Palette {
        let accent = self.preset_color(self.accent_preset, self.theme.resolve_is_dark(system_dark));
        let mut p = Palette::for_mode(self.theme, system_dark, Some(accent));
        if self.fullscreen && p.is_dark {
            p.bg =
                color::background_color(self.cover_palette, self.elapsed_ms, self.motion_enabled);
        }
        p
    }
}

pub fn poll(state: &mut State, seconds: f64, tx: &mut Tx) -> bool {
    let Some(s) = state else { return false };
    let now = (seconds * 1000.0) as u64;
    s.playback.now = now;
    #[cfg(target_os = "android")]
    android::drain_commands(s);
    // 定时关闭需在可见性判断之前检查，保证前台与后台隐藏态到点均立即停止播放。
    let mut sleep_fired = false;
    if let Some(deadline) = s.sleep_deadline_ms {
        if now >= deadline {
            s.sleep_deadline_ms = None;
            s.sleep_timer_min = None;
            s.stop_playback();
            s.playback.notice = Some("定时关闭已触发，已停止播放".into());
            sleep_fired = true;
        } else {
            tx.wake_after(Duration::from_millis(deadline - now));
        }
    }
    let mut scan_changed = false;
    if let Some(rx) = &s.local_scan_rx {
        while let Ok(evt) = rx.try_recv() {
            scan_changed = true;
            match evt {
                local_state::LocalLibraryEvent::Progress { scanned, total } => {
                    s.pages.local_scan_progress = format!("扫描中 {scanned} / {total}");
                }
                local_state::LocalLibraryEvent::Done { dirs, rows, error } => {
                    s.pages.local_scanning = false;
                    s.pages.local_scan_dirs = dirs;
                    if error.is_none() || !rows.is_empty() {
                        s.pages.replace_library(rows, false);
                    }
                    s.pages.local_scan_progress = error.unwrap_or_else(|| "扫描完成".into());
                    s.local_scan_rx = None;
                    break;
                }
            }
        }
    }
    let file_changed = lyrics::poll_files(s);
    let had_update_events = s.updater.drain(s.include_beta_updates);
    if let Some(delay_ms) = s.updater.poll_scheduled(now, s.include_beta_updates, &s.wake) {
        tx.wake_after(Duration::from_millis(delay_ms));
    }
    let account_events = s
        .account
        .as_ref()
        .map(AccountHandle::drain)
        .unwrap_or_default();
    let had_account_events = !account_events.is_empty();
    for evt in account_events {
        s.apply_account_event(evt);
    }
    let tray_cmds = s
        .tray
        .as_ref()
        .map(TrayController::drain)
        .unwrap_or_default();
    let had_tray_cmds = !tray_cmds.is_empty();
    for cmd in tray_cmds {
        s.handle_tray_command(cmd);
    }
    #[cfg(target_os = "linux")]
    let had_mpris_cmds = {
        let cmds = s
            .mpris
            .as_ref()
            .map(mpris::MprisController::drain)
            .unwrap_or_default();
        let had = !cmds.is_empty();
        for cmd in cmds {
            s.handle_mpris_command(cmd, tx);
        }
        had
    };
    #[cfg(not(target_os = "linux"))]
    let had_mpris_cmds = false;
    let win_visible = tx.window_visible();
    let restored = !s.visible && win_visible;
    s.visible = win_visible;
    if restored && s.background_mode {
        s.exit_background_mode();
    }
    s.hub.set_visible(SurfaceId::Main, s.visible);
    let was_playing = s.audio.state == PlayerState::Playing;
    let changed = s.audio.sync(now, restored);
    let advanced = s.update_playback();
    #[cfg(target_os = "android")]
    android::publish(s);
    if let Some(deadline) = s.playback.skip_at {
        tx.wake_after(Duration::from_millis(deadline.saturating_sub(now)));
    }
    let changed = changed || advanced;
    #[cfg(target_arch = "wasm32")]
    web::sync_media_session(
        &s.path.file_name().unwrap_or_default().to_string_lossy(),
        s.audio.state == PlayerState::Playing,
        s.audio.media_ms() as f64 / 1000.0,
        s.audio.duration_ms as f64 / 1000.0,
    );
    #[cfg(target_arch = "wasm32")]
    if s.pending_cache.is_some()
        && s.audio.state == PlayerState::Playing
        && !s.audio.seeking()
        && splayer_core::cache::take_due(&mut s.pending_cache, &s.path, s.audio.media_ms())
            .is_some()
    {
        web::save_samples();
    }
    if changed || had_account_events || had_tray_cmds || had_mpris_cmds || restored {
        s.sync_tray();
    }
    #[cfg(target_os = "linux")]
    s.sync_mpris();
    // 后台轻量模式或窗口不可见时，彻底停止高频帧调度、歌词逐字刷新与背景呼吸动画。
    if !s.visible || s.background_mode {
        return changed
            || sleep_fired
            || scan_changed
            || file_changed
            || had_update_events
            || had_account_events
            || had_tray_cmds
            || had_mpris_cmds;
    }
    s.hub.push_visual_frame();
    // 暂停时冻结背景和频谱，拖动进度条仍由指针事件更新。
    let playing = s.audio.state == PlayerState::Playing;
    // 音频状态由轮询确认，播放/暂停不一定与按钮事件落在同一帧。
    if was_playing != playing && s.fullscreen && s.motion_enabled && !restored {
        s.lyric_glide_start = None;
        tx.animated();
    }
    let buffering = s.buffering();
    let morph_changed = s.play_morph.step(playing, buffering, now, s.motion_enabled);
    let cover_changed = s.sync_cover_visuals();
    let animate = s.fullscreen && s.motion_enabled && playing;
    if animate {
        s.elapsed_ms = now;
    }
    if animate
        || (s.audio.ticking() && s.preview.is_none())
        || s.play_morph.is_animating()
        || (buffering && s.motion_enabled)
    {
        tx.wake_after(Duration::ZERO);
    }
    let ms = s.preview.unwrap_or_else(|| s.audio.position(now));
    let moved = s.refresh(ms, tx);
    // 不在此处调用 tx.instant()，避免播放轮询与用户点击同帧时打断页面/抽屉/弹窗过渡动效。
    file_changed
        || had_update_events
        || had_account_events
        || had_tray_cmds
        || had_mpris_cmds
        || changed
        || moved
        || restored
        || animate
        || morph_changed
        || cover_changed
}

/// 移动端 / 窄视口完整响应式壳（避让 macOS 红绿灯顶栏 + 悬浮 Mini 播放条 + 底部四栏 Tab 导航 + 「更多」侧滑抽屉）。
fn mobile_shell(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    usable_w: f32,
    usable_h: f32,
    safe: [f32; 4],
    chrome: rune::ChromeInsets,
) -> El {
    let layout = LayoutClass::Compact;
    let [top, right, bottom, left] = safe;
    let dock_h = MOBILE_DOCK_H + (MOBILE_DOCK_GAP - bottom).max(0.0);
    // 横屏键盘弹出后若连一行都放不下，先给搜索结果让出空间。
    let show_dock = usable_h >= MOBILE_HEADER_H + dock_h + 56.0;
    let reserved = if show_dock {
        dock_h - MOBILE_DOCK_OVERLAP
    } else {
        0.0
    };
    let mut root = el()
        .key("shell-mobile")
        .w_full()
        .h_full()
        .fill(Color::srgb(palette.bg))
        .child(
            col()
                .w_full()
                .h_full()
                .pt(top)
                .pr(right)
                .pb(bottom + reserved)
                .pl(left)
                .child(top_header(s, strings, palette, usable_w, layout, chrome))
                .child(page_content(s, strings, palette, usable_w, layout)),
        );
    if show_dock {
        let dock_w = (usable_w - 2.0 * MOBILE_DOCK_INSET).max(1.0);
        let dock_y = top + usable_h - dock_h;
        root = root
            .child(
                el().absolute(left, dock_y)
                    .size(usable_w, MOBILE_DOCK_OVERLAP)
                    .gradient(color::alpha(palette.bg, 0.0), Color::srgb(palette.bg))
                    .no_window_drag(),
            )
            .child(
                col()
                    .key("mobile-dock")
                    .absolute(left + MOBILE_DOCK_INSET, dock_y)
                    .w(dock_w)
                    .gap(MOBILE_DOCK_GAP)
                    .child(mobile_player_bar(s, strings, palette, dock_w))
                    .child(mobile_tab_bar(s, strings, palette, dock_w)),
            );
    }

    let window_h = top + usable_h + bottom;
    if s.mobile_drawer_open {
        let drawer_w = (usable_w * 0.80).clamp(240.0, 288.0);
        // 面板背景延伸到屏幕边缘，只有内容避让安全区和窗口控件。
        let inset = if chrome.leading > 0.0 || drawer_w + chrome.trailing > usable_w {
            chrome.height
        } else {
            0.0
        };
        root = root
            .child(
                el().key("mobile-drawer-backdrop")
                    .role("button")
                    .label("关闭菜单")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .fill(Color::srgba_u8(
                        0,
                        0,
                        0,
                        if palette.is_dark { 142 } else { 88 },
                    ))
                    .transition(Transition::opacity())
                    .transition_motion(
                        Curve::tween(0.16, Easing::EASE_OUT),
                        Curve::tween(0.12, Easing::EASE_IN),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.mobile_drawer_open = false;
                        }
                    }),
            )
            .child(
                el().key("mobile-drawer-panel")
                    .absolute(0.0, 0.0)
                    .size(left + drawer_w, window_h)
                    .fill(Color::srgb(palette.panel))
                    .pl(left)
                    .pt(top)
                    .transition(Transition::offset(-28.0, 0.0).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::tween(0.22, Easing::EASE_OUT),
                        Curve::tween(0.16, Easing::EASE_IN),
                    )
                    .shadow(
                        16.0,
                        38.0,
                        Color::srgba_u8(0, 0, 0, if palette.is_dark { 110 } else { 36 }),
                    )
                    .child(
                        sidebar(s, strings, palette, usable_h, false, Some(drawer_w), false)
                            .pt(inset),
                    ),
            );
    }

    if s.queue_open {
        let drawer_w = (usable_w - 32.0).clamp(260.0, 332.0);
        root = root
            .child(
                el().key("mobile-queue-backdrop")
                    .role("button")
                    .label("关闭队列")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .fill(Color::srgba_u8(
                        0,
                        0,
                        0,
                        if palette.is_dark { 142 } else { 88 },
                    ))
                    .transition(Transition::opacity())
                    .transition_motion(
                        Curve::tween(0.16, Easing::EASE_OUT),
                        Curve::tween(0.12, Easing::EASE_IN),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.queue_open = false;
                        }
                    }),
            )
            .child(
                el().key("shell-queue")
                    .absolute(left + usable_w - drawer_w, 0.0)
                    .size(drawer_w + right, window_h)
                    .fill(Color::srgb(palette.panel))
                    .pt(top)
                    .pr(right)
                    .transition(Transition::offset(28.0, 0.0).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::tween(0.22, Easing::EASE_OUT),
                        Curve::tween(0.16, Easing::EASE_IN),
                    )
                    .child(queue_drawer(
                        s,
                        strings,
                        palette,
                        usable_h,
                        drawer_w,
                        chrome.trailing,
                    )),
            );
    }

    root
}

fn view(state: &State, cx: &mut Cx<State>) -> El {
    let chrome = cx.chrome_insets();
    let mut safe = cx.safe_area();
    safe[2] = safe[2].max(cx.keyboard_inset());
    let [top, right, bottom, left] = safe;
    let (w, h) = cx.window_size();
    let system_dark = cx.system_dark();
    let usable_w = (w - left - right).max(1.0);
    let usable_h = (h - top - bottom).max(1.0);
    let layout = if cfg!(any(target_os = "android", target_os = "ios")) && usable_h < 500.0 {
        LayoutClass::Compact
    } else {
        LayoutClass::from_viewport(usable_w)
    };
    let Some(s) = state else {
        return col().w_full().h_full().fill(Color::srgb(
            Palette::for_mode(ThemeMode::System, system_dark, None).bg,
        ));
    };

    let palette = s.active_palette(system_dark);
    #[cfg(target_os = "windows")]
    cx.caption_color(if s.fullscreen || palette.is_dark {
        Color::srgb_u8(255, 255, 255)
    } else {
        Color::srgb_u8(0, 0, 0)
    });
    let strings = Strings::for_locale(s.locale);
    let hover_enter = Curve::tween(0.14, Easing::EASE_OUT);
    let hover_exit = Curve::tween(0.18, Easing::EASE_OUT);

    if !s.motion_enabled {
        cx.reduced_motion(true);
    }
    let animate = !cx.is_reduced_motion();
    let open = Curve::tween(0.48, Easing::cubic(0.24, 0.06, 0.18, 1.0));
    let close = Curve::tween(0.36, Easing::cubic(0.36, 0.02, 0.26, 1.0));
    // 底页退出时只保留画面，播放期间无需重建隐藏列表。收起时整页随外层缩放恢复。
    let mut base = el().key("base-layer").w_full().h_full();
    if !s.fullscreen {
        let shell = if layout.is_mobile() {
            mobile_shell(s, &strings, palette, usable_w, usable_h, safe, chrome)
        } else {
            el().absolute(left, top)
                .size(usable_w, usable_h)
                .child(desktop_shell(
                    s, &strings, palette, usable_w, usable_h, layout, chrome,
                ))
        };
        let content = el().key("shell-content").w_full().h_full();
        let content = if animate {
            let mut zoom = Transition::scale(0.975).fade_last(0.01);
            zoom.insertion.opacity = 1.0;
            content.transition(zoom).transition_motion(close, open)
        } else {
            content.transition(Transition::none())
        };
        base = base.child(content.child(shell.mount_whole()));
    }
    let mut root = el()
        .key("app-root")
        .w_full()
        .h_full()
        .fill(Color::srgb(palette.bg))
        .hover_motion_within(hover_enter, hover_exit)
        .child(base);
    if s.fullscreen {
        let overlay = el().key("fullscreen-overlay").absolute(0.0, 0.0).size(w, h);
        let overlay = if animate {
            root = root.child(
                el().key("player-scrim")
                    .absolute(0.0, 0.0)
                    .size(w, h)
                    .fill(Color::srgba_u8(0, 0, 0, 60))
                    .transition(Transition::opacity())
                    .transition_motion(open, close),
            );
            overlay
                .transition(Transition::move_edge(rune::Edge::Bottom).fade_last(0.02))
                .transition_motion(open, close)
        } else {
            overlay.transition(Transition::none())
        };
        let player = full_player(s, &strings, palette, w, h, safe, chrome, animate);
        root = root.child(overlay.child(player.mount_whole()));
    }
    if let Some(message) = &s.playback.notice {
        let width = usable_w.min(400.0) - 32.0;
        root = root.child(
            el().key("playback-notice")
                .absolute(left + (usable_w - width) * 0.5, top + 64.0)
                .w(width)
                .py(10.0)
                .px(16.0)
                .radius(12.0)
                .fill(Color::srgb(palette.panel))
                .border(1.0, Color::srgb(palette.border_subtle))
                .child(ui::label(message, 13.0, 500.0, palette.text).max_lines(2)),
        );
    }
    if let Some((item, point)) = &s.song_menu {
        root = root.child(views_pages::song_menu(
            s, item, point, &strings, palette, w, h,
        ));
    }
    if let Some(modal) = render_modal(s, &strings, palette, usable_w, usable_h) {
        // 遮罩覆盖整个窗口，只有卡片避让安全区和键盘。系统返回也要在模态范围内接收。
        root = root.child(
            el().key("modal-backdrop")
                .absolute(0.0, 0.0)
                .size(w, h)
                .fill(Color::srgba_u8(
                    0, 0, 0, if palette.is_dark { 142 } else { 96 },
                ))
                .transition(Transition::opacity())
                .transition_motion(
                    Curve::tween(0.16, Easing::EASE_OUT),
                    Curve::tween(0.12, Easing::EASE_IN),
                )
                .child(modal.absolute(left, top).size(usable_w, usable_h))
                .modal_tx(false, |state: &mut State, tx| {
                    if let Some(s) = state {
                        s.dismiss(tx, false);
                    }
                })
                .on_back_gesture(handle_back),
        );
    } else if s.song_menu.is_some()
        || s.queue_open
        || s.mobile_drawer_open
        || s.fullscreen
        || !s.pages.back_stack.is_empty()
    {
        root = root.on_back_gesture(handle_back);
    }
    root
}

fn handle_back(state: &mut State, event: rune::BackGestureEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    if !matches!(event, rune::BackGestureEvent::Committed) {
        return true;
    }
    let handled = state.as_mut().is_some_and(|s| s.dismiss(tx, true));
    if handled {
        // 系统返回绕过普通输入队列，宿主需要显式的动效请求。
        tx.animated();
    }
    handled
}

fn desktop_shell(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    usable_w: f32,
    usable_h: f32,
    layout: LayoutClass,
    chrome: rune::ChromeInsets,
) -> El {
    // 平板断点自动折叠侧栏，但不覆盖用户在桌面宽屏下的显式偏好。
    let effective_collapsed = s.sidebar_collapsed || layout.is_tablet();
    let side_w = if effective_collapsed {
        SIDEBAR_COLLAPSED_W
    } else {
        SIDEBAR_EXPANDED_W
    };
    // 只有剩余内容宽度充裕时才并排停靠队列抽屉，否则改为右侧悬浮覆盖层，避免挤压正文。
    let dock_queue = !layout.is_tablet() && (usable_w - side_w) >= 860.0;
    let docked_drawer_w = if s.queue_open && dock_queue {
        QUEUE_DRAWER_W
    } else {
        0.0
    };
    let overlay_queue = s.queue_open && !dock_queue;
    // 停靠时窗口按钮位于队列上方，主栏不重复留白。
    let mut header_chrome = chrome;
    header_chrome.trailing = (chrome.trailing - docked_drawer_w).max(0.0);
    let queue_panel = |height: f32| {
        queue_drawer(s, strings, palette, height, QUEUE_DRAWER_W, chrome.trailing)
            .key("shell-queue")
            .transition(Transition::offset(28.0, 0.0).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.22, Easing::EASE_OUT),
                Curve::tween(0.16, Easing::EASE_IN),
            )
    };

    let mut shell = match s.layout_mode {
        LayoutMode::Default => {
            let body_h = (usable_h - PLAYER_BAR_H).max(200.0);
            let main_w = (usable_w - side_w - docked_drawer_w).max(260.0);
            let content_row = row()
                .key("shell-default-body")
                .w(usable_w)
                .h(body_h)
                .child(sidebar(
                    s,
                    strings,
                    palette,
                    body_h,
                    effective_collapsed,
                    None,
                    layout.is_tablet(),
                ))
                .child(
                    col()
                        .key("shell-main-col")
                        .w(main_w)
                        .h(body_h)
                        .child(top_header(
                            s,
                            strings,
                            palette,
                            main_w,
                            layout,
                            header_chrome,
                        ))
                        .child(page_content(s, strings, palette, main_w, layout)),
                )
                .child(if s.queue_open && dock_queue {
                    queue_panel(body_h)
                } else {
                    el().key("shell-queue-empty")
                });
            col()
                .key("shell-default")
                .w_full()
                .h_full()
                .fill(Color::srgb(palette.bg))
                .child(content_row)
                .child(player_bar(s, strings, palette, usable_w))
        }
        LayoutMode::SidebarFull => {
            let right_w = (usable_w - side_w).max(260.0);
            let body_h = (usable_h - PLAYER_BAR_H).max(200.0);
            let main_w = (right_w - docked_drawer_w).max(260.0);
            row()
                .key("shell-sidebar-full")
                .w_full()
                .h_full()
                .fill(Color::srgb(palette.bg))
                .child(sidebar(
                    s,
                    strings,
                    palette,
                    usable_h,
                    effective_collapsed,
                    None,
                    layout.is_tablet(),
                ))
                .child(
                    col()
                        .key("shell-sf-right")
                        .w(right_w)
                        .h(usable_h)
                        .child(
                            row()
                                .key("shell-sf-body")
                                .w(right_w)
                                .h(body_h)
                                .child(
                                    col()
                                        .key("shell-main-col")
                                        .w(main_w)
                                        .h(body_h)
                                        .child(top_header(
                                            s,
                                            strings,
                                            palette,
                                            main_w,
                                            layout,
                                            header_chrome,
                                        ))
                                        .child(page_content(s, strings, palette, main_w, layout)),
                                )
                                .child(if s.queue_open && dock_queue {
                                    queue_panel(body_h)
                                } else {
                                    el().key("shell-queue-empty")
                                }),
                        )
                        .child(player_bar(s, strings, palette, right_w)),
                )
        }
        LayoutMode::Floating => {
            let side_h = (usable_h - 24.0).max(200.0);
            let main_w = (usable_w - side_w - 24.0 - docked_drawer_w).max(260.0);
            let dock_area_w = (usable_w - side_w - 24.0).max(260.0);
            let root_row = row()
                .key("shell-floating-body")
                .w_full()
                .h_full()
                .pt(12.0)
                .pr(12.0)
                .pb(12.0)
                .pl(12.0)
                .gap(12.0)
                .fill(Color::srgb(palette.bg))
                .child(sidebar(
                    s,
                    strings,
                    palette,
                    side_h,
                    effective_collapsed,
                    None,
                    layout.is_tablet(),
                ))
                .child(
                    col()
                        .key("shell-main-col")
                        .w(main_w)
                        .h(side_h)
                        .child(top_header(
                            s,
                            strings,
                            palette,
                            main_w,
                            layout,
                            header_chrome,
                        ))
                        .child(page_content(s, strings, palette, main_w, layout)),
                )
                .child(if s.queue_open && dock_queue {
                    queue_panel(side_h)
                } else {
                    el().key("shell-queue-empty")
                });
            el().key("shell-floating")
                .w_full()
                .h_full()
                .fill(Color::srgb(palette.bg))
                .child(root_row)
                .child(
                    row()
                        .key("shell-floating-dock")
                        .absolute(side_w + 24.0, usable_h - PLAYER_BAR_H - 18.0)
                        .w(dock_area_w)
                        .justify_center()
                        .child(player_bar(s, strings, palette, dock_area_w)),
                )
        }
    };

    if overlay_queue {
        let overlay_h = (usable_h - PLAYER_BAR_H).max(200.0);
        shell = shell
            .child(
                el().key("overlay-queue-backdrop")
                    .role("button")
                    .label("关闭队列")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h(overlay_h)
                    .fill(Color::srgba_u8(
                        0,
                        0,
                        0,
                        if palette.is_dark { 96 } else { 42 },
                    ))
                    .transition(Transition::opacity())
                    .transition_motion(
                        Curve::tween(0.16, Easing::EASE_OUT),
                        Curve::tween(0.12, Easing::EASE_IN),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.queue_open = false;
                        }
                    }),
            )
            .child(
                el().key("shell-queue-overlay")
                    .absolute((usable_w - QUEUE_DRAWER_W).max(0.0), 0.0)
                    .w(QUEUE_DRAWER_W)
                    .h(overlay_h)
                    .child(queue_panel(overlay_h)),
            );
    }

    shell
}

pub fn load_demo_library(session: &mut Session, count: usize) {
    session.pages.replace_library(sample_catalog(count), true);
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub fn set_app_handle(handle: rune::AppHandle<State>) {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        let shortcuts = handle.clone();
        handle.update(move |state, _| {
            if let Some(s) = state {
                s.hotkeys.handle = Some(shortcuts);
                if s.hotkeys.enabled {
                    s.hotkeys.change(true, false);
                }
            }
        });
    }
    tray::register_app(handle);
}

/// 拦截用户主动关闭窗口（红叉 / Cmd+W），按偏好直接动作或弹出确认框。
pub fn on_close_request(state: &mut State, tx: &mut Tx) -> CloseResponse {
    let Some(s) = state else {
        return CloseResponse::Close;
    };
    s.cancel_qr();
    match s.close_behavior {
        CloseBehavior::Background => {
            s.enter_background_mode(tx);
            CloseResponse::Defer
        }
        CloseBehavior::Quit => {
            s.quit_app(tx);
            CloseResponse::Defer
        }
        CloseBehavior::Ask => {
            s.close_remember = false;
            s.modal_kind = Some(ModalKind::CloseConfirm { from_quit: false });
            CloseResponse::Defer
        }
    }
}

/// 拦截 Cmd+Q / Dock 退出；系统关机/注销时直接放行，用户主动退出时按偏好提示是否保留后台。
pub fn on_quit_request(state: &mut State, reason: QuitReason, tx: &mut Tx) -> QuitResponse {
    if reason.is_session_end() {
        return QuitResponse::Quit;
    }
    let Some(s) = state else {
        return QuitResponse::Quit;
    };
    if s.updater.installing {
        return QuitResponse::Quit;
    }
    s.cancel_qr();
    match s.close_behavior {
        CloseBehavior::Quit => QuitResponse::Quit,
        CloseBehavior::Background => {
            if !s.background_mode {
                s.enter_background_mode(tx);
            }
            QuitResponse::Defer
        }
        CloseBehavior::Ask => {
            if s.background_mode {
                s.exit_background_mode();
                tray::request_open_main();
            }
            s.close_remember = false;
            s.modal_kind = Some(ModalKind::CloseConfirm { from_quit: true });
            QuitResponse::Defer
        }
    }
}

/// 点击 Dock 图标或重新打开应用时退出轻量后台模式并交由 Rune 恢复主窗口。
pub fn on_reopen(state: &mut State, _has_visible_windows: bool, _tx: &mut Tx) -> bool {
    if let Some(s) = state {
        s.exit_background_mode();
    }
    false
}

/// 窗口显隐切换时同步轻量模式可见性标志。
pub fn on_visibility(state: &mut State, visible: bool, _tx: &mut Tx) {
    if let Some(s) = state {
        if !visible {
            s.hotkeys.cancel();
        }
        s.visible = visible;
        s.hub.set_visible(SurfaceId::Main, visible);
        if visible {
            s.exit_background_mode();
        }
    }
}

/// 进程退出前立刻移除系统菜单栏托盘图标，避免残留。
pub fn on_quit(state: &mut State, _tx: &mut Tx) {
    if let Some(s) = state {
        s.updater.cleanup_ready_package();
        s.cancel_qr();
        s.tray = None;
        #[cfg(target_os = "linux")]
        {
            s.mpris = None;
        }
    }
}

pub fn app() -> AppSpec<State> {
    AppSpec {
        min_size: Some((390.0, 580.0)),
        setup: Some(setup),
        #[cfg(target_os = "android")]
        poll: Some(|state, _, tx| poll(state, android::elapsed(), tx)),
        #[cfg(not(target_os = "android"))]
        poll: Some(poll),
        on_key: Some(|state, event, tx| {
            let Some(s) = state else { return false };
            if tx.text_focused() {
                return false;
            }
            if event.key == rune::Key::Escape {
                return s.dismiss(tx, cfg!(target_os = "android"));
            }
            s.shortcut(event, tx)
        }),
        ..AppSpec::new("Rplayer", (1240.0, 820.0), || None, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::PageId;
    use rune::{Env, Runtime};
    use std::sync::Arc;

    #[test]
    fn playback_shortcuts_respect_focus_modifiers_and_disabled_state() {
        use rune::{Key, KeyEvent, Mods};
        let s = Session::open("missing.wav".into(), Arc::new(|| {}));
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.on_key = app().on_key;
        rt.frame(0.0);
        let up = KeyEvent {
            key: Key::Up,
            mods: Mods::NONE,
        };
        rt.key(up.clone());
        rt.frame(0.016);
        assert!((rt.state.as_ref().unwrap().volume - 0.30).abs() < 0.001);
        rt.key(KeyEvent {
            key: Key::Up,
            mods: Mods::SHIFT,
        });
        rt.frame(0.016);
        assert!((rt.state.as_ref().unwrap().volume - 0.30).abs() < 0.001);
        rt.click("header-search-input");
        rt.frame(0.016);
        rt.key(KeyEvent {
            key: Key::Text("m".into()),
            mods: Mods::NONE,
        });
        rt.frame(0.016);
        let s = rt.state.as_mut().unwrap();
        assert!(!s.muted);
        assert_eq!(s.search_input.text, "m");
        s.shortcuts = false;
        assert!(!s.shortcut(&up, &Tx::default()));
    }

    #[test]
    fn back_unwinds_panels_before_navigation_and_then_yields_to_android() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Settings);
        s.fullscreen = true;
        s.queue_open = true;
        s.modal_kind = Some(ModalKind::TrackInfo);
        s.shortcuts = false;
        let mut tx = Tx::default();
        assert!(s.dismiss(&mut tx, true));
        assert!(s.modal_kind.is_none() && s.queue_open);
        assert!(s.dismiss(&mut tx, true));
        assert!(!s.queue_open && s.fullscreen);
        assert!(s.dismiss(&mut tx, true));
        assert!(!s.fullscreen && s.pages.page == PageId::Settings);
        assert!(!s.dismiss(&mut tx, false));
        assert!(s.dismiss(&mut tx, true));
        assert_eq!(s.pages.page, PageId::Home);
        assert!(!s.dismiss(&mut tx, true));
    }

    #[test]
    fn modal_covers_insets_and_blocks_background_input_until_back() {
        use rune::TouchPhase;
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.page = PageId::Library;
        load_demo_library(&mut s, 100);
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        let (x, y) = rt.find("lib-row-t-00000-like").unwrap();
        let (tx, ty) = rt.find("tab-home").unwrap();
        rt.update(|state, _| state.as_mut().unwrap().modal_kind = Some(ModalKind::Trial));
        advance_frames(&mut rt, 20);
        assert_eq!(
            rt.presented("modal-backdrop").unwrap().0,
            [0.0, 0.0, 390.0, 844.0]
        );
        assert_eq!(
            rt.presented("modal-content").unwrap().0,
            [0.0, 59.0, 390.0, 751.0]
        );
        let ([_, top, _, height], _) = rt.presented("modal-card").unwrap();
        assert!((top + height / 2.0 - (59.0 + 844.0 - 34.0) / 2.0).abs() < 1.0);
        rt.touch(1, TouchPhase::Started, x, y, 0.4);
        rt.touch(1, TouchPhase::Ended, x, y, 0.45);
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.wheel(x, y, -120.0);
        for _ in 0..5 {
            rt.key(rune::Key::Tab.into());
            rt.frame(0.016);
            assert!(matches!(
                rt.presented_focus_key(),
                Some("modal-close" | "trial-play" | "trial-next")
            ));
        }
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.pages.page, PageId::Library);
        assert!(!s.pages.liked_ids.contains("t-00000"));
        assert_eq!(s.modal_kind, Some(ModalKind::Trial));
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        advance_frames(&mut rt, 20);
        assert_eq!(rt.find("lib-row-t-00000-like").unwrap(), (x, y));
        assert!(rt.state.as_ref().unwrap().modal_kind.is_none());
    }

    #[test]
    fn system_back_gesture_only_pops_on_commit_and_releases_at_home() {
        use rune::{BackGestureEvent, BackSwipeEdge};
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Settings);
        s.mobile_drawer_open = true;
        let mut rt = Runtime::new(Some(s), view, (390.0, 820.0), Env::new(false, 2.0));
        rt.core_mut().enable_motion_needs_cause();
        rt.frame(0.0);
        assert!(rt.back_gesture(BackGestureEvent::Started {
            touch_y: 120.0,
            edge: BackSwipeEdge::Left
        }));
        assert!(rt.back_gesture(BackGestureEvent::Cancelled));
        assert!(rt.state.as_ref().unwrap().mobile_drawer_open);
        assert!(rt.back_gesture(BackGestureEvent::Committed));
        advance_frames(&mut rt, 4);
        let alpha = rt.presented("mobile-drawer-panel").unwrap().1;
        assert!(alpha > 0.0 && alpha < 1.0);
        advance_frames(&mut rt, 12);
        assert!(rt.presented("mobile-drawer-panel").is_none());
        assert!(!rt.state.as_ref().unwrap().mobile_drawer_open);
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Settings);
        assert!(rt.back_gesture(BackGestureEvent::Committed));
        advance_frames(&mut rt, 4);
        let alpha = rt.presented("page-Settings").unwrap().1;
        assert!(alpha > 0.0 && alpha < 1.0);
        advance_frames(&mut rt, 12);
        assert!(rt.presented("page-Settings").is_none());
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Home);
        assert!(!rt.back_gesture(BackGestureEvent::Committed));
    }

    #[test]
    fn system_back_animates_queue_and_player_under_host_motion_policy() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.queue_open = true;
        let mut rt = Runtime::new(Some(s), view, (390.0, 820.0), Env::new(false, 2.0));
        rt.core_mut().enable_motion_needs_cause();
        rt.frame(0.0);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        advance_frames(&mut rt, 4);
        let alpha = rt.presented("shell-queue").unwrap().1;
        assert!(alpha > 0.0 && alpha < 1.0);
        advance_frames(&mut rt, 12);
        assert!(rt.presented("shell-queue").is_none());

        rt.click("mobile-bar-open-full");
        advance_frames(&mut rt, 32);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        advance_frames(&mut rt, 10);
        let y = rt.presented("fullscreen-overlay").unwrap().0[1];
        let dim = rt.presented("player-scrim").unwrap().1;
        let width = rt.presented("shell-content").unwrap().0[2];
        assert!(y > 0.0 && y < 820.0 && dim > 0.0 && dim < 1.0);
        assert!(width > 390.0 * 0.975 && width < 390.0);
        advance_frames(&mut rt, 16);
        assert!(rt.presented("fullscreen-overlay").is_none());
        assert!(rt.presented("player-scrim").is_none());
    }

    #[test]
    fn compact_keyboard_and_landscape_keep_controls_inside_safe_area() {
        for (w, h, keyboard) in [(360.0, 640.0, 320.0), (854.0, 393.0, 0.0)] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.fullscreen = keyboard == 0.0;
            let mut rt = Runtime::new(Some(s), view, (w, h), Env::new(false, 3.0));
            rt.set_safe_area([24.0, 10.0, 22.0, 18.0]);
            rt.set_keyboard_inset(keyboard);
            rt.frame(0.0);
            for key in ["timeline", "play"] {
                let ([x, y, width, height], _) = rt.presented(key).unwrap();
                assert!(
                    x >= 17.9 && x + width <= w - 9.9,
                    "{key} x={x}, width={width}"
                );
                assert!(
                    y >= 23.9 && y + height <= h - keyboard.max(22.0) + 0.1,
                    "{key} y={y}, height={height}, h={h}"
                );
            }
        }
    }

    #[test]
    fn player_shortcuts_and_touch_do_not_require_hover() {
        use rune::{Key, KeyEvent, Mods, TouchPhase};
        for (width, key) in [(390.0, "mobile-bar-open-full"), (1240.0, "bar-open-full")] {
            let s = Session::open("missing.wav".into(), Arc::new(|| {}));
            let mut rt = Runtime::new(Some(s), view, (width, 820.0), Env::new(false, 2.0));
            rt.on_key = app().on_key;
            rt.frame(0.0);
            let (x, y) = rt.find(key).unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.0);
            rt.touch(1, TouchPhase::Ended, x, y, 0.05);
            rt.frame(0.06);
            assert!(rt.state.as_ref().unwrap().fullscreen);
            for (key, open) in [(Key::Escape, false), (Key::Text("f".into()), true)] {
                rt.key(KeyEvent {
                    key,
                    mods: Mods::NONE,
                });
                rt.frame(0.016);
                assert_eq!(rt.state.as_ref().unwrap().fullscreen, open);
            }
        }
    }

    #[test]
    fn cover_hint_follows_pointer_and_keyboard_focus() {
        for (dark, locale, open, next) in [
            (false, Locale::ZhCn, "展开全屏播放器", "下一曲"),
            (true, Locale::EnUs, "Open full player", "Next track"),
        ] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.locale = locale;
            let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(dark, 2.0));
            rt.frame(0.0);
            let elements = rt.elements();
            let button = |key| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
            };
            let cover = button("bar-open-full");
            assert_eq!(cover.label.as_deref(), Some(open));
            assert_eq!(cover.help, cover.label);
            assert_eq!(button("bar-next").help.as_deref(), Some(next));
            let (x, y) = rt.find("bar-open-full").unwrap();
            for (x, y, expected) in [(x, y, 1.0), (500.0, 100.0, 0.0)] {
                rt.pointer_move(x, y);
                for _ in 0..20 {
                    rt.frame(0.016);
                }
                let opacity = rt.presented("bar-cover-hint").unwrap().1;
                assert!((opacity - expected).abs() < 0.01, "{opacity} != {expected}");
            }
            for _ in 0..elements.iter().filter(|e| e.focusable).count() {
                rt.key(rune::Key::Tab.into());
                rt.frame(0.016);
                if rt.presented_focus_key() == Some("bar-open-full") {
                    break;
                }
            }
            assert_eq!(rt.presented_focus_key(), Some("bar-open-full"));
            for _ in 0..20 {
                rt.frame(0.016);
            }
            assert!(rt.presented("bar-cover-hint").unwrap().1 > 0.99);
            rt.click("bar-open-full");
            rt.frame(0.016);
            assert!(rt.state.as_ref().unwrap().fullscreen);
            let next_button = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("full-next"))
                .unwrap();
            assert_eq!(next_button.help.as_deref(), Some(next));
        }
    }

    fn advance_frames(rt: &mut Runtime<State>, count: usize) {
        for _ in 0..count {
            rt.frame(0.016);
        }
    }

    #[test]
    fn desktop_cover_reveals_player_over_visible_shell_then_releases_it() {
        let s = Session::open("missing.wav".into(), Arc::new(|| {}));
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.click("bar-open-full");
        advance_frames(&mut rt, 7);
        let ([_, y, _, _], alpha) = rt.presented("fullscreen-overlay").unwrap();
        assert!(
            y > 0.0 && y < 820.0 && alpha > 0.99,
            "y={y}, opacity={alpha}"
        );
        let ([x, _, width, _], opacity) = rt.presented("shell-content").unwrap();
        assert!(
            opacity > 0.99 && x > 0.0 && width < 1240.0,
            "{x} {width} {opacity}"
        );
        let dim = rt.presented("player-scrim").unwrap().1;
        assert!(dim > 0.0 && dim < 1.0);
        advance_frames(&mut rt, 25);
        assert!(rt.presented("shell-content").is_none());
        assert!(rt.presented("fullscreen-overlay").unwrap().0[1].abs() < 0.1);
        rt.click("exit-fullscreen");
        advance_frames(&mut rt, 10);
        let y = rt.presented("fullscreen-overlay").unwrap().0[1];
        let width = rt.presented("shell-content").unwrap().0[2];
        let dim = rt.presented("player-scrim").unwrap().1;
        assert!(y > 0.0 && y < 820.0 && dim > 0.0 && dim < 1.0);
        assert!(width > 1240.0 * 0.975 && width < 1240.0, "{width}");
        advance_frames(&mut rt, 16);
        assert!(rt.find("bar-open-full").is_some());
        assert!(rt.presented("fullscreen-overlay").is_none());
        assert!(rt.presented("player-scrim").is_none());
        assert_eq!(rt.presented("shell-content").unwrap().0[2], 1240.0);
    }

    #[test]
    fn player_reverses_in_place_without_seeking_or_activating_hidden_tabs() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
        rt.on_key = app().on_key;
        rt.frame(0.0);
        let (x, y) = rt.find("tab-library").unwrap();
        rt.state.as_mut().unwrap().refresh(7500, &mut Tx::default());
        rt.click("mobile-bar-open-full");
        advance_frames(&mut rt, 6);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Home);
        for key in [rune::Key::Escape, rune::Key::Text("f".into())] {
            let before = rt.presented("fullscreen-overlay").unwrap().0[1];
            rt.key(key.into());
            rt.frame(0.016);
            let after = rt.presented("fullscreen-overlay").unwrap().0[1];
            assert!((after - before).abs() < 80.0, "{before} -> {after}");
            for _ in 0..10 {
                rt.frame(0.016);
                let travel = rt.presented("fullscreen-overlay").unwrap().0[1] / 844.0;
                let dim = rt.presented("player-scrim").unwrap().1;
                assert!((travel + dim - 1.0).abs() < 0.01);
            }
            let moved = rt.presented("fullscreen-overlay").unwrap().0[1];
            let s = rt.state.as_ref().unwrap();
            assert_eq!(moved < before, s.fullscreen, "{before} -> {moved}");
            assert!(!s.audio.seeking());
            assert!((s.progress.get() / s.bar_width.get() - 0.375).abs() < 0.001);
        }
        advance_frames(&mut rt, 26);
        assert!(rt.presented("shell-content").is_none());
        assert!(rt.presented("page-scroll").is_none());
        assert!(rt.presented("fullscreen-overlay").unwrap().0[1].abs() < 0.1);
    }

    #[test]
    fn player_skips_travel_for_app_and_system_motion_preferences() {
        for system in [false, true] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.motion_enabled = system;
            let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
            rt.set_system_reduced_motion(system);
            rt.core_mut().enable_motion_needs_cause();
            rt.frame(0.0);
            rt.click("mobile-bar-open-full");
            rt.frame(0.016);
            assert_eq!(rt.presented("fullscreen-overlay").unwrap().0[1], 0.0);
            assert!(rt.presented("player-scrim").is_none());
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert_eq!(rt.presented("shell-content").unwrap().0[2], 390.0);
            assert!(
                rt.presented("fullscreen-overlay")
                    .is_none_or(|(_, a)| a == 0.0)
            );
        }
    }

    #[test]
    fn compact_liked_tabs_share_the_whole_row() {
        for (width, locale) in [(320.0, Locale::EnUs), (390.0, Locale::ZhCn)] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.pages.page = PageId::Liked;
            s.locale = locale;
            s.motion_enabled = false;
            let mut rt = Runtime::new(Some(s), view, (width, 820.0), Env::new(false, 2.0));
            rt.frame(0.0);
            let [x, _, w, _] = rt.presented("page-Liked").unwrap().0;
            let [left, y, local, _] = rt.presented("liked-local").unwrap().0;
            let [right, y2, online, _] = rt.presented("liked-online").unwrap().0;
            assert_eq!(y, y2);
            assert!((local - online).abs() <= 1.0);
            assert!(left >= x && left - x <= 4.0);
            assert!((x + w - right - online).abs() <= 4.0);
            assert!((0.0..=3.0).contains(&(right - left - local)));
            rt.click("liked-online");
            assert_eq!(rt.state.as_ref().unwrap().pages.liked_tab, LikedTab::Online);
            rt.click("liked-local");
            assert_eq!(rt.state.as_ref().unwrap().pages.liked_tab, LikedTab::Local);
        }
    }

    #[test]
    fn drawer_links_to_playlists_beyond_the_shortcuts() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.favorite_tab = pages::FavoriteTab::Artists;
        s.mobile_drawer_open = true;
        s.motion_enabled = false;
        let sample = s.pages.playlists[0].clone();
        s.pages.playlists = (0..25)
            .map(|i| pages::PlaylistBrief {
                id: format!("list-{i}"),
                ..sample.clone()
            })
            .collect();
        let mut rt = Runtime::new(Some(s), view, (390.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.update(|_, tx| tx.scroll_to_bottom_instant("sidebar-scroll"));
        rt.frame(0.016);
        rt.click("nav-all-playlists");
        let s = rt.state.as_ref().unwrap();
        assert!(!s.mobile_drawer_open);
        assert_eq!(s.pages.page, PageId::Favorites);
        assert_eq!(s.pages.favorite_tab, pages::FavoriteTab::Playlists);
    }

    #[test]
    fn settings_sections_expose_actions_on_desktop_and_mobile() {
        use pages::SettingsTab::*;
        for (tab, key) in [
            (Hotkeys, "shortcuts"),
            (Lyric, "show_translation"),
            (ExternalLyric, "import-lyrics"),
            (Download, "save_translation"),
            (MediaSource, "source-library"),
            (LocalCache, "refresh-images"),
            (Other, "record_history"),
        ] {
            for w in [360.0, 1240.0] {
                let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
                s.pages.page = PageId::Settings;
                s.pages.settings_tab = tab;
                let mut rt = Runtime::new(Some(s), view, (w, 820.0), Env::new(false, 2.0));
                rt.frame(0.0);
                let ([x, _, width, _], _) =
                    rt.presented(key).unwrap_or_else(|| panic!("missing {key}"));
                assert!(x >= 0.0 && x + width <= w, "{key} {x} {width} @ {w}");
            }
        }
    }

    #[test]
    fn sorted_library_click_plays_the_displayed_track_and_updates_queue() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/p0-01/low.wav");
        let mut s = Session::open(path, Arc::new(|| {}));
        s.muted = true;
        s.pages.page = PageId::Library;
        s.pages.library[1].title = "000".into();
        s.pages.cycle_library_sort();
        let item = s.pages.library_row(0);
        assert_ne!(s.current_track_id(), item.id);
        let key = format!("lib-row-{}", item.id);
        let id = item.id.clone();
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.click(&format!("{key}-like"));
        let s = rt.state.as_ref().unwrap();
        assert!(s.pages.liked_ids.contains(&id));
        assert_eq!(s.current_track_id(), "low");
        assert_eq!(s.hub.queue.current().unwrap().id, "low");
        assert!(s.pages.history.is_empty());
        rt.click(&key);
        rt.frame(0.016);
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.current_track_id(), id);
        assert_eq!(s.hub.queue.current().unwrap().id, id);
    }

    #[test]
    fn row_hover_and_secondary_actions_target_the_displayed_song() {
        let mut s = Session::open("high.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Liked);
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.on_key = app().on_key;
        rt.frame(0.0);
        let (x, y) = rt.find("liked-row-low").unwrap();
        let icon = "liked-row-low-play-icon";
        assert!(rt.presented(icon).unwrap().1 < 0.01);
        rt.pointer_move(x, y);
        advance_frames(&mut rt, 16);
        assert!(rt.presented(icon).unwrap().1 > 0.99);
        for dismiss in [true, false] {
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
            rt.frame(0.016);
            assert!(rt.find("song-copy").is_some());
            assert_eq!(rt.state.as_ref().unwrap().current_track_id(), "high");
            if dismiss {
                rt.key(rune::Key::Escape.into());
            } else {
                rt.click("song-like");
            }
            rt.frame(0.016);
            assert!(rt.state.as_ref().unwrap().song_menu.is_none());
        }
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.current_track_id(), "high");
        assert!(s.pages.liked_ids.is_empty());
    }

    #[test]
    fn lyric_focus_glides_to_the_same_anchor_without_rewrapping() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.fullscreen = true;
        s.lines =
            splayer_core::lyrics::parse("[00:00.00]第一句\n[00:01.00]第二句\n[00:02.00]第三句");
        s.refresh(400, &mut Tx::default());
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(true, 2.0));
        rt.frame(0.0);
        advance_frames(&mut rt, 4);
        let y = |rt: &Runtime<State>, key| rt.presented(key).unwrap().0[1];
        let anchor = y(&rt, "lyric-line-0");
        let before = y(&rt, "lyric-line-1");
        rt.update(|s, tx| {
            s.as_mut().unwrap().refresh(1250, tx);
        });
        advance_frames(&mut rt, 4);
        let during = y(&rt, "lyric-line-1");
        assert!(
            anchor < during && during < before,
            "{anchor} {during} {before}"
        );
        advance_frames(&mut rt, 50);
        let after = y(&rt, "lyric-line-1");
        assert!(
            (after - anchor).abs() < 0.5,
            "anchor={anchor} during={during} before={before} after={after} step={}",
            rt.state.as_ref().unwrap().lyric_step_h
        );
    }

    #[test]
    fn pausing_spreads_lyrics_around_the_same_line_and_resuming_restores_spacing() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.fullscreen = true;
        s.audio.state = PlayerState::Playing;
        s.lines = splayer_core::lyrics::parse("[00:00]上句\n[00:05]当前句\n[00:10]下句");
        s.refresh(6000, &mut Tx::default());
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(true, 2.0));
        rt.frame(0.0);
        advance_frames(&mut rt, 4);
        let y = |rt: &Runtime<State>, key| rt.find(key).unwrap().1;
        let anchor = y(&rt, "lyric-line-1");
        let before = y(&rt, "lyric-line-2");
        rt.update(|state, tx| {
            state.as_mut().unwrap().audio.state = PlayerState::Ready;
            tx.animated();
        });
        advance_frames(&mut rt, 10);
        let during = y(&rt, "lyric-line-2");
        advance_frames(&mut rt, 55);
        assert!(before < during && during < y(&rt, "lyric-line-2"));
        assert!((y(&rt, "lyric-line-1") - anchor).abs() < 0.5);
        rt.update(|state, tx| {
            state.as_mut().unwrap().audio.state = PlayerState::Playing;
            tx.animated();
        });
        advance_frames(&mut rt, 65);
        assert!((y(&rt, "lyric-line-2") - before).abs() < 0.5);
    }

    #[test]
    fn mobile_lyrics_distinguish_seeking_from_returning_to_cover() {
        use rune::TouchPhase;
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.audio.duration_ms = 20_000;
        s.fullscreen = true;
        s.motion_enabled = false;
        s.lines = splayer_core::lyrics::parse("[00:00]开头\n[00:05]下一句\n[00:10]最后一句");
        s.refresh(1200, &mut Tx::default());
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.click("full-cover-wrap");
        rt.click("lyric-line-1");
        assert_eq!(rt.state.as_ref().unwrap().second, 5);
        rt.click("lyric-line-1");
        assert!(rt.find("full-cover-wrap").is_some());

        rt.click("full-cover-wrap");
        let (x, y) = rt.find("lyric-line-0").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.1);
        rt.touch(1, TouchPhase::Moved, x + 90.0, y + 3.0, 0.2);
        rt.touch(1, TouchPhase::Ended, x + 90.0, y + 3.0, 0.25);
        rt.frame(0.016);
        assert!(rt.find("full-cover-wrap").is_some());
        assert_eq!(rt.state.as_ref().unwrap().second, 5);

        rt.click("full-cover-wrap");
        let (_, y) = rt.find("lyric-line-0").unwrap();
        rt.touch(2, TouchPhase::Started, 330.0, y, 0.4);
        rt.touch(2, TouchPhase::Ended, 330.0, y, 0.45);
        rt.frame(0.016);
        assert!(rt.find("full-cover-wrap").is_some());
        assert_eq!(rt.state.as_ref().unwrap().second, 5);
    }

    #[test]
    fn touching_local_heart_removes_only_the_row_without_playing() {
        use rune::TouchPhase;
        let mut s = Session::open("high.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Liked);
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
        rt.frame(0.0);
        let (x, y) = rt.find("liked-row-low-like").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.0);
        rt.touch(1, TouchPhase::Ended, x, y, 0.05);
        rt.frame(0.06);
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.current_track_id(), "high");
        assert!(s.modal.is_none());
        assert!(s.pages.liked_ids.is_empty());
        assert!(rt.find("liked-row-low").is_none());
    }

    #[test]
    fn compact_touch_seeks_inside_safe_area() {
        use rune::TouchPhase;
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (393.0, 852.0), Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        let (x, y) = rt.find("timeline").unwrap();
        let (_, play_y) = rt.find("play").unwrap();
        assert!(y > 59.0 && play_y + 21.0 <= 852.0 - 34.0);
        let target = x + rt.presented("timeline").unwrap().0[2] * 0.25;
        rt.touch(1, TouchPhase::Started, x, y, 0.0);
        rt.touch(1, TouchPhase::Moved, target, y, 0.03);
        rt.frame(0.04);
        assert_eq!(rt.state.as_ref().unwrap().preview, Some(15000));
        rt.touch(1, TouchPhase::Ended, target, y, 0.05);
        rt.frame(0.06);
        let s = rt.state.as_ref().unwrap();
        assert!(s.audio.seeking());
        assert_eq!(s.preview, None);
    }

    #[test]
    fn drag_previews_then_seeks_on_release() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(
            Some(s),
            view,
            (680.0, 450.0),
            Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        rt.frame(0.0);
        let (x, y) = rt.find("timeline").unwrap();
        let bar_w = rt.state.as_ref().unwrap().bar_width.get();
        rt.pointer_down(x, y);
        rt.pointer_move(x + bar_w * 0.25, y);
        rt.frame(0.016);
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.preview, Some(15000));
        assert!(!s.audio.seeking());
        rt.pointer_up(x + bar_w * 0.25, y);
        rt.frame(0.016);
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.preview, None);
        assert!(s.audio.seeking());
    }

    #[test]
    fn virtual_library_can_scroll_to_the_last_track_and_back() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.page = PageId::Library;
        load_demo_library(&mut s, 10_000);
        let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(false, 2.0));
        rt.frame(0.0);
        assert!(rt.find("lib-row-t-00000").is_some());
        assert!(rt.find("lib-row-t-09999").is_none());
        rt.update(|_, tx| tx.scroll_into_view("lib-row-t-09999"));
        for _ in 0..16 {
            rt.frame(0.05);
        }
        assert!(rt.find("lib-row-t-09999").is_some());
        assert!(rt.find("lib-row-t-00000").is_none());
        assert!(rt.scroll_max_f64("page-scroll").unwrap().1 > 500_000.0);
        rt.update(|_, tx| tx.scroll_into_view("lib-row-t-00000"));
        for _ in 0..16 {
            rt.frame(0.05);
        }
        assert!(rt.find("lib-row-t-00000").is_some());
    }

    #[test]
    fn settings_theme_locale_motion_modal_and_ten_thousand_library() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        load_demo_library(&mut s, 10_000);
        s.modal = Some(("提示".to_string(), "测试弹窗".to_string()));
        let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);

        // 关闭弹窗
        let (cx, cy) = rt.find("modal-close").unwrap();
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().modal.is_none());

        // 切至曲库页（万首仅渲染可视窗口切片）
        let (lx, ly) = rt.find("nav-library").unwrap();
        rt.pointer_down(lx, ly);
        rt.pointer_up(lx, ly);
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Library);
        assert!(rt.find("lib-row-t-00000").is_some());
        assert!(rt.find("lib-row-t-09999").is_none());

        // 切至设置页并切换主题、语言与动效开关
        let (sx, sy) = rt.find("nav-settings").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(0.016);
        for key in ["theme-light", "toggle-locale", "toggle-motion"] {
            let (bx, by) = rt.find(key).unwrap();
            rt.pointer_down(bx, by);
            rt.pointer_up(bx, by);
            rt.frame(0.016);
        }
        let st = rt.state.as_ref().unwrap();
        assert_eq!(st.theme, ThemeMode::Light);
        assert_eq!(st.locale, Locale::EnUs);
        assert!(!st.motion_enabled);
    }

    #[test]
    fn theme_defaults_to_system_and_follows_os_appearance() {
        let s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        assert_eq!(s.theme, ThemeMode::System);
        assert!(s.active_palette(true).is_dark);
        assert!(!s.active_palette(false).is_dark);
    }

    #[test]
    fn theme_control_cycles_modes_and_tracks_settings() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Settings);
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        for (button, expected, icon) in [
            ("header-theme", ThemeMode::Light, "theme-ic-sun"),
            ("header-theme", ThemeMode::Dark, "theme-ic-moon"),
            ("header-theme", ThemeMode::System, "theme-ic-system"),
            ("theme-dark", ThemeMode::Dark, "theme-ic-moon"),
            ("theme-light", ThemeMode::Light, "theme-ic-sun"),
            ("theme-system", ThemeMode::System, "theme-ic-system"),
        ] {
            rt.click(button);
            for dark in [true, false] {
                rt.set_system_dark(dark);
                rt.frame(0.016);
                let s = rt.state.as_ref().unwrap();
                assert_eq!(s.theme, expected);
                assert_eq!(
                    s.active_palette(dark).is_dark,
                    expected == ThemeMode::Dark || (expected == ThemeMode::System && dark)
                );
                assert!(rt.find(icon).is_some());
                let theme = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("header-theme"))
                    .unwrap();
                assert_eq!(theme.label, theme.help);
                assert_eq!(theme.help, Some(expected.toggle_hint(true)));
            }
        }
    }

    #[test]
    fn cerulean_and_cover_fallback_follow_resolved_theme() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        assert_eq!(s.accent_preset, AccentPreset::Cerulean);
        for preset in [AccentPreset::Cerulean, AccentPreset::Cover] {
            s.accent_preset = preset;
            s.theme = ThemeMode::Light;
            let p = s.active_palette(true);
            assert_eq!(
                (p.bg, p.panel, p.accent, p.accent_ink),
                (0xfaf9f6, 0xf3f2ee, 0x3d6599, 0xfaf9f6)
            );
            s.theme = ThemeMode::Dark;
            let p = s.active_palette(false);
            assert_eq!(
                (p.bg, p.panel, p.accent, p.accent_ink),
                (0x1b1b1a, 0x161615, 0x729bd1, 0x1b1b1a)
            );
        }
        s.accent_preset = AccentPreset::Terracotta;
        assert_eq!(s.active_palette(true).accent, 0xd97757);
        assert_eq!(AccentPreset::Cover.rgb(false, Some(0xab4567)), 0xab4567);
    }

    #[test]
    fn accent_contrast_on_buttons_badges_and_selected_rows() {
        for dark in [true, false] {
            let presets = AccentPreset::ALL.map(|preset| preset.rgb(dark, None));
            for accent in presets
                .into_iter()
                .chain([0, 0xffffff, 0x777777, 0x888888, 0xffff00])
            {
                let p = Palette::for_mode(ThemeMode::System, dark, Some(accent));
                assert!(color::contrast(p.accent_ink, p.accent) >= 4.5);
                for bg in [p.panel, p.surface, p.bg, p.surface_alt] {
                    assert!(color::contrast(p.accent_fg, bg) >= 4.5, "{p:?}");
                    assert!(color::contrast(p.text, bg) >= 4.5);
                }
                for bg in [p.panel, p.surface, p.bg] {
                    assert!(color::contrast(p.muted, bg) >= 4.5);
                    assert!(color::contrast(p.danger, bg) >= 4.5);
                    let tinted = color::lerp_rgb(bg, accent, 0.16);
                    assert!(color::contrast(p.accent_fg, tinted) >= 4.5, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn secondary_labels_and_controls_keep_contrast_on_composited_rows() {
        for dark in [true, false] {
            let p = Palette::for_mode(ThemeMode::System, dark, None);
            let overlay = if dark { 0xffffff } else { 0 };
            for bg in [p.bg, p.surface, p.panel, p.surface_alt] {
                for fg in [p.muted, p.subtle, p.danger] {
                    assert!(color::contrast(fg, bg) >= 4.5, "{fg:x} on {bg:x}");
                }
            }
            for bg in [p.bg, p.panel, p.surface] {
                for opacity in if dark { [14, 20] } else { [10, 14] } {
                    let row = color::lerp_rgb(bg, overlay, opacity as f32 / 255.0);
                    for fg in [p.muted, p.subtle, p.accent_fg] {
                        assert!(color::contrast(fg, row) >= 4.5, "{fg:x} on {row:x}");
                    }
                }
                let rail = color::lerp_rgb(bg, overlay, if dark { 36.0 } else { 26.0 } / 255.0);
                assert!(color::contrast(p.accent_fg, rail) >= 3.0);
            }
            assert!(color::contrast(p.surface, p.muted) >= 3.0);
        }
    }

    #[test]
    fn brand_navigation_and_short_onboarding() {
        for size in [(1440.0, 900.0), (840.0, 900.0), (393.0, 852.0)] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.pages.navigate(PageId::Library);
            s.mobile_drawer_open = size.0 < 600.0;
            let mut rt = Runtime::new(Some(s), view, size, Env::new(true, 2.0));
            rt.frame(0.0);
            let (x, y) = rt.find("sidebar-logo").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            let s = rt.state.as_ref().unwrap();
            assert_eq!(s.pages.page, PageId::Home, "{size:?}");
            assert!(!s.mobile_drawer_open);
        }
        for locale in [Locale::ZhCn, Locale::EnUs] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.locale = locale;
            s.pages.navigate(PageId::Onboarding);
            let mut rt = Runtime::new(Some(s), view, (390.0, 580.0), Env::new(false, 2.0));
            rt.frame(0.0);
            let (x, y) = rt.find("ob-next").unwrap();
            assert!(
                x < 390.0 && y + 18.0 <= 580.0 - MOBILE_DOCK_H - MOBILE_DOCK_GAP,
                "{x} {y}"
            );
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            assert_eq!(rt.state.as_ref().unwrap().pages.onboarding_step, 1);
        }
    }

    #[test]
    fn fullscreen_player_toggles_motion_and_keeps_controls() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert!(!rt.state.as_ref().unwrap().fullscreen);
        assert!(rt.find("toggle-fullscreen").is_none());
        let (fx, fy) = rt.find("hero-open-full").unwrap();
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().fullscreen);
        assert!(rt.find("timeline").is_some());
        assert!(rt.find("play").is_some());
        advance_frames(&mut rt, 32);
        let (mx, my) = rt.find("toggle-motion").unwrap();
        assert!(my < 64.0, "motion toggle should be in top bar, got y={my}");
        let (ex, ey) = rt.find("exit-fullscreen").unwrap();
        assert!(ey > 650.0 && ex < 120.0, "collapse should live on bottom-left bar");
        assert!(rt.find("toggle-cover-layout").is_none());
        assert!(rt.find("toggle-cover-center").is_none());
        assert!(rt.find("full-lyric-btn").is_none());
        for key in ["full-comments-btn", "full-queue-btn", "full-shuffle", "full-repeat"] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert!((rt.presented("full-spectrum").unwrap().0[2] - 1180.0).abs() < 1.0);
        rt.pointer_down(mx, my);
        rt.pointer_up(mx, my);
        rt.frame(0.016);
        assert!(!rt.state.as_ref().unwrap().motion_enabled);
    }

    #[test]
    fn batch2_centered_cover_queue_bottom_bar_and_lyric_seek() {
        // M09: 1120x820 对称安全区下，居中封面 x 中心为 560 ± 2，队列暂回双栏，关闭恢复原选择。
        let make_lines = || -> Vec<lyrics::Line> {
            serde_json::from_str(
                r#"[
                {"startTime":0,"words":[{"word":"第一句","startTime":0,"endTime":5000}]},
                {"startTime":5000,"words":[{"word":"第二句","startTime":5000,"endTime":10000}]},
                {"startTime":10000,"words":[{"word":"第三句","startTime":10000,"endTime":15000}]}
            ]"#,
            )
            .unwrap()
        };
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        s.audio.state = PlayerState::Playing;
        s.lines = make_lines();
        s.fullscreen = true;
        s.motion_enabled = false;
        s.hub.queue = splayer_core::queue::Queue::new(sample_catalog(3), 1);
        let mut rt = Runtime::new(Some(s), view, (1120.0, 820.0), Env::new(true, 2.0));
        rt.frame(0.0);
        // 有歌词时默认双栏，播放键严格对齐窗口中线 560。
        let ([px, _, pw, _], _) = rt.presented("play").unwrap();
        assert!(((px + pw * 0.5) - 560.0).abs() <= 2.0, "play center={}", px + pw * 0.5);
        assert!(rt.find("lyric-line-0").is_some());
        // M12: 正偏移 +500ms 时点击 10000ms 歌词行，目标位置扣除偏移为 9500ms。
        rt.state.as_mut().unwrap().lyric_offset_ms = 500;
        rt.click("lyric-line-2");
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().second, 9);
        // 拖动进度条期间忽略歌词点击。
        rt.state.as_mut().unwrap().preview = Some(3000);
        rt.click("lyric-line-0");
        assert_eq!(rt.state.as_ref().unwrap().second, 9);
        rt.state.as_mut().unwrap().preview = None;
        // 点击封面切换到居中模式。
        rt.click("full-cover-wrap");
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().effective_cover_centered());
        let ([cx, _, cw, _], _) = rt.presented("full-cover-wrap").unwrap();
        assert!(
            ((cx + cw * 0.5) - 560.0).abs() <= 2.0,
            "cover center={} w={cw}",
            cx + cw * 0.5
        );
        rt.click("full-cover-wrap");
        rt.frame(0.016);
        assert!(rt.find("lyric-line-0").is_some());
        rt.click("full-cover-wrap");
        rt.frame(0.016);
        // 打开队列暂回双栏，关闭后恢复居中。
        rt.click("full-queue-btn");
        rt.frame(0.016);
        assert!(rt.find("full-queue-panel").is_some());
        assert!(!rt.state.as_ref().unwrap().effective_cover_centered());
        // M08: 移除当前项并确认清空停止播放。
        rt.click("full-q-remove-1");
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().hub.queue.len(), 2);
        rt.click("queue-clear-btn");
        rt.frame(0.016);
        assert_eq!(
            rt.state.as_ref().unwrap().modal_kind,
            Some(ModalKind::ClearQueueConfirm)
        );
        rt.click("clear-queue-confirm");
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().hub.queue.is_empty());
        assert!(rt.find("queue-empty").is_some());
        rt.click("close-queue-drawer");
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().effective_cover_centered());
        // M11: 检查宽屏和窄桌面下播放键始终居中，更多菜单可打开详情。
        for width in [1440.0, 900.0] {
            let mut s2 = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
            s2.fullscreen = true;
            s2.motion_enabled = false;
            let mut rt2 = Runtime::new(Some(s2), view, (width, 820.0), Env::new(true, 2.0));
            rt2.frame(0.0);
            let ([px, _, pw, _], _) = rt2.presented("play").unwrap();
            assert!(
                ((px + pw * 0.5) - width * 0.5).abs() <= 2.0,
                "width={width} play center={}",
                px + pw * 0.5
            );
        }
        rt.click("full-more-btn");
        rt.frame(0.016);
        assert!(rt.find("full-more-menu").is_some());
        rt.click("full-more-info");
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().modal_kind, Some(ModalKind::TrackInfo));
        // 无歌词且加载完成自动居中，加载中不跳动。
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.state = PlayerState::Loading;
        assert!(!s.effective_cover_centered());
        s.audio.state = PlayerState::Ready;
        assert!(s.effective_cover_centered());
        s.set_full_lyrics(true);
        assert!(!s.effective_cover_centered());
    }

    #[test]
    fn batch3_queue_menu_sleep_timer_speed_playlists_and_stats() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20_000;
        s.hub.queue = splayer_core::queue::Queue::new(sample_catalog(3), 0);
        let extra = sample_catalog(1)[0].clone();
        let mut next_item = extra.clone();
        next_item.id = "next-1".into();
        let mut tail_item = extra;
        tail_item.id = "tail-1".into();
        // M13: 下一首播放与追加队尾均不打断当前项。
        s.play_next_in_queue(next_item);
        s.append_to_queue(tail_item);
        assert_eq!(s.hub.queue.current_index(), Some(0));
        assert_eq!(s.hub.queue.get(1).unwrap().id, "next-1");
        assert_eq!(s.hub.queue.get(4).unwrap().id, "tail-1");
        // M17: 定时关闭在后台隐藏态到点也能停止播放。
        s.visible = false;
        s.background_mode = true;
        s.audio.state = PlayerState::Playing;
        s.set_sleep_timer(Some(1));
        assert!(s.sleep_deadline_ms.is_some());
        let mut state = Some(s);
        poll(&mut state, 61.0, &mut Tx::default());
        let s = state.as_mut().unwrap();
        assert!(s.sleep_deadline_ms.is_none());
        assert!(s.sleep_timer_min.is_none());
        assert!(s.playback.notice.as_deref().unwrap().contains("定时关闭"));
        // M17: 倍速切换同步更新会话速率。
        s.set_playback_rate(2.0);
        assert!((s.playback_rate - 2.0).abs() < 0.001);
        // M16: 区分只读在线歌单、可写在线歌单失败回滚、本地歌单写入。
        let online_liked = pages::PlaylistBrief {
            id: "liked-online".into(),
            name: "我喜欢的音乐".into(),
            description: String::new(),
            track_count: 0,
            track_ids: vec![],
            tracks: vec![],
            is_online: true,
            cover_url: None,
            subscribed: false,
            owner: None,
            tracks_loaded: true,
            accent: 0xe11d48,
        };
        let online_ro = pages::PlaylistBrief {
            id: "ro".into(),
            name: "只读".into(),
            subscribed: true,
            ..online_liked.clone()
        };
        let online_rw = pages::PlaylistBrief {
            id: "rw".into(),
            name: "可写".into(),
            subscribed: false,
            ..online_liked.clone()
        };
        s.pages.playlists.push(online_liked);
        s.pages.playlists.push(online_ro);
        s.pages.playlists.push(online_rw);
        let online_row = catalog_row_from_online(Arc::new(
            serde_json::from_value(serde_json::json!({
                "source":"netease","id":"999","title":"测试","artists":[{"id":"1","name":"歌手"}],"duration":1000
            }))
            .unwrap(),
        ));
        s.hub.queue.insert(0, vec![online_row]);
        s.add_track_to_playlist("ro", "999");
        assert!(s.modal.as_ref().unwrap().1.contains("只读"));
        s.modal = None;
        s.add_track_to_playlist("rw", "999");
        // 无后台账号服务时必须立即回滚并弹窗。
        assert!(
            s.pages
                .playlists
                .iter()
                .find(|p| p.id == "rw")
                .unwrap()
                .track_ids
                .is_empty()
        );
        assert!(s.modal.is_some());
        s.add_track_to_playlist("local-samples", "low");
        // M19: 关闭历史记录开关后播放不再新增统计记录。
        s.record_history = false;
        s.pages.stats_records.clear();
        s.audio.state = PlayerState::Playing;
        s.update_playback();
        assert!(s.pages.stats_records.is_empty());
        // M20: 四维迁移清单已更新。
        assert!(
            pages::LEGACY_PAGE_PARITY
                .iter()
                .any(|e| e.target == PageId::Download && !e.functional)
        );
    }

    #[test]
    fn caption_buttons_leave_header_and_player_controls_clickable() {
        let caption = 3.0 * rune::Titlebar::CAPTION_BUTTON_WIDTH;
        for (width, layout) in [
            (390.0, LayoutMode::Default),
            (768.0, LayoutMode::Floating),
            (820.0, LayoutMode::Default),
            (1240.0, LayoutMode::SidebarFull),
            (1240.0, LayoutMode::Floating),
        ] {
            for (leading, trailing) in [(0.0, caption), (76.0, 0.0)] {
                let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
                s.layout_mode = layout;
                s.pages.navigate(PageId::Settings);
                let mut rt =
                    Runtime::new(Some(s), view, (width, 820.0), Env::new(leading > 0.0, 2.0));
                rt.set_chrome_insets(rune::ChromeInsets::new(leading, trailing, 50.0));
                rt.frame(0.0);
                let check = |rt: &Runtime<State>, key: &str| {
                    let ([x, y, w, _], _) = rt.presented(key).unwrap();
                    assert!(
                        (y >= 50.0 || (x >= leading && x + w <= width - trailing)) && w > 0.0,
                        "{key} x={x} w={w} width={width} {layout:?} insets={leading},{trailing}"
                    );
                };
                for key in ["nav-back", "header-theme", "header-account"] {
                    check(&rt, key);
                }
                if width < LayoutClass::COMPACT_MAX {
                    rt.click("tab-more");
                    rt.settle_all();
                    rt.frame(0.016);
                    for key in ["mobile-drawer-panel", "desktop-sidebar"] {
                        let ([_, y, _, h], _) = rt.presented(key).unwrap();
                        assert_eq!((y, h), (0.0, 820.0), "{key}");
                    }
                    check(&rt, "sidebar-logo");
                    check(&rt, "close-mobile-drawer");
                    rt.click("close-mobile-drawer");
                    assert!(!rt.state.as_ref().unwrap().mobile_drawer_open);
                    rt.settle_all();
                    rt.frame(0.016);
                    check(&rt, "header-search-toggle");
                    rt.click("header-search-toggle");
                    rt.frame(0.016);
                    rt.settle_all();
                    rt.frame(0.016);
                }
                check(&rt, "header-search-input");
                rt.click("header-search-input");
                rt.key(rune::Key::Text("a".into()).into());
                rt.frame(0.016);
                assert_eq!(rt.state.as_ref().unwrap().search_input.text, "a");
                rt.click("header-account");
                rt.frame(0.016);
                assert!(matches!(
                    rt.state.as_ref().unwrap().modal_kind,
                    Some(ModalKind::Login)
                ));
                rt.state.as_mut().unwrap().modal_kind = None;
                rt.state.as_mut().unwrap().queue_open = true;
                rt.invalidate();
                rt.frame(0.016);
                rt.settle_all();
                rt.frame(0.016);
                check(&rt, "close-queue-drawer");
                rt.click("close-queue-drawer");
                assert!(!rt.state.as_ref().unwrap().queue_open);
                rt.click(if width < 768.0 {
                    "mobile-bar-open-full"
                } else {
                    "bar-open-full"
                });
                rt.settle_all();
                rt.frame(0.016);
                check(&rt, "full-queue-btn");
                check(&rt, "exit-fullscreen");
            }
        }
    }

    #[test]
    fn desktop_shell_navigation_layout_and_queue_drawer() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(true, 2.0));
        rt.frame(0.0);
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Home);
        assert!(rt.find("hero-play").is_some());

        for (nav, expected) in [
            ("nav-stats", PageId::Stats),
            ("nav-folders", PageId::Folders),
            ("nav-artists", PageId::Artists),
            ("nav-albums", PageId::Albums),
            ("nav-liked", PageId::Liked),
            ("nav-daily", PageId::Daily),
            ("nav-streaming", PageId::Streaming),
        ] {
            let (nx, ny) = rt.find(nav).unwrap();
            rt.pointer_down(nx, ny);
            rt.pointer_up(nx, ny);
            rt.frame(0.016);
            assert_eq!(rt.state.as_ref().unwrap().pages.page, expected);
        }

        assert!(rt.find("header-layout").is_none());
        rt.click("nav-settings");
        rt.frame(0.016);
        for (button, layout, shell) in [
            ("lay-full", LayoutMode::SidebarFull, "shell-sidebar-full"),
            ("lay-flt", LayoutMode::Floating, "shell-floating"),
            ("lay-def", LayoutMode::Default, "shell-default"),
        ] {
            rt.click(button);
            rt.frame(0.016);
            assert_eq!(rt.state.as_ref().unwrap().layout_mode, layout);
            assert!(rt.find(shell).is_some());
        }

        let (qx, qy) = rt.find("bar-queue-toggle").unwrap();
        rt.pointer_down(qx, qy);
        rt.pointer_up(qx, qy);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().queue_open);
        assert!(rt.find("close-queue-drawer").is_some());
    }

    #[test]
    fn home_hero_queue_does_not_overlap_quick_row_or_continue_section() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        // 模拟真实的 5 首日推（主焦点 1 首 + 右侧 4 行预览总高 192px，高于左侧 152px 封面）。
        s.pages.daily_songs = sample_catalog(5);
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        let (_, quick_y) = rt.find("qa-daily").expect("qa-daily exists");
        let (_, lib_y) = rt.find("home-goto-lib").expect("home-goto-lib exists");
        let preview_ids: Vec<String> = rt.state.as_ref().unwrap().pages.daily_songs[1..5]
            .iter()
            .map(|r| r.id.clone())
            .collect();
        let (_, first_y) = rt
            .find(&format!("hero-track-{}", preview_ids[0]))
            .expect("first hero track");
        let (_, last_y) = rt
            .find(&format!("hero-track-{}", preview_ids[3]))
            .expect("last hero track");
        assert!(
            first_y < last_y && last_y + 24.0 <= quick_y - 18.0,
            "hero_queue overlaps quick_row: first={first_y}, last={last_y}, quick={quick_y}, lib={lib_y}"
        );
        assert!(
            quick_y < lib_y - 24.0,
            "quick_row too close to continue section"
        );
    }

    #[test]
    fn account_hydration_updates_ui_and_logout_preserves_local_state() {
        use crate::account_sync::AccountHydratePayload;
        use splayer_core::netease::{OnlineArtist, OnlineTrack, PlaylistSummary, UserProfile};

        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        let local_pl_count = s.pages.playlists.len();
        s.apply_account_event(AccountEvent::AccountHydrated(Box::new(
            AccountHydratePayload {
                profile: Some(UserProfile {
                    user_id: 1024,
                    nickname: "测试云用户".to_string(),
                    avatar_url: None,
                    background_url: None,
                    signature: None,
                    vip_type: Some(11),
                    gender: None,
                    province: None,
                    city: None,
                }),
                level: Some(8),
                playlists: vec![PlaylistSummary {
                    id: "9999".to_string(),
                    name: "我喜欢的音乐".to_string(),
                    cover: None,
                    description: None,
                    track_count: Some(42),
                    owner: Some("测试云用户".to_string()),
                    user_id: Some(1024),
                    subscribed: false,
                }],
                liked_ids: vec!["555".to_string()],
                liked_tracks: vec![OnlineTrack {
                    id: "555".to_string(),
                    source: "netease".to_string(),
                    title: "云端夜曲".to_string(),
                    comment: None,
                    artists: vec![OnlineArtist {
                        id: "1".to_string(),
                        name: "示例歌手".to_string(),
                    }],
                    album: None,
                    duration: 210_000,
                    cover: None,
                    cover_original: None,
                    quality: None,
                    fee: Some(0),
                    cloud: Some(false),
                }],
                daily_songs: Vec::new(),
                cloud_tracks: Vec::new(),
                cloud_count: 12,
                cloud_size: 1024 * 1024 * 256,
                cloud_max_size: 1024 * 1024 * 1024 * 60,
                sub_albums: Vec::new(),
                sub_artists: Vec::new(),
                history: Vec::new(),
                history_total: 10,
                search_history: Vec::new(),
                last_synced_at: Some(1),
            },
        )));
        assert!(s.pages.is_logged_in());
        assert_eq!(s.pages.user_level, Some(8));
        assert_eq!(s.pages.liked_tab, LikedTab::Online);
        assert_eq!(s.pages.playlists.len(), local_pl_count + 1);
        assert!(s.pages.is_liked(&s.pages.online_liked_tracks[0]));

        s.apply_account_event(AccountEvent::LoggedOut);
        assert!(!s.pages.is_logged_in());
        assert_eq!(s.pages.liked_tab, LikedTab::Local);
        assert_eq!(s.pages.playlists.len(), local_pl_count);
        assert!(s.pages.online_liked_ids.is_empty());
    }

    #[test]
    fn restore_playback_keeps_online_queue_until_account_mismatch_or_logout() {
        let saved = local_state::SavedPlaybackState {
            account_id: Some(100),
            items: vec![
                local_state::SavedQueueItem {
                    id: "local-1".into(),
                    source: "local".into(),
                    title: "L".into(),
                    artist: "".into(),
                    album: "".into(),
                    folder: "".into(),
                    format: "WAV".into(),
                    duration_ms: 1000,
                    path: Some(PathBuf::from("missing.wav")),
                    cover_url: None,
                    cloud: false,
                    fee: None,
                },
                local_state::SavedQueueItem {
                    id: "42".into(),
                    source: "netease".into(),
                    title: "O".into(),
                    artist: "".into(),
                    album: "".into(),
                    folder: "".into(),
                    format: "".into(),
                    duration_ms: 2000,
                    path: None,
                    cover_url: None,
                    cloud: false,
                    fee: None,
                },
            ],
            current_index: Some(1),
            repeat_one: false,
            position_ms: 3000,
            volume: 0.5,
            muted: false,
        };
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.restore_playback_state(saved);
        assert_eq!(s.hub.queue.len(), 2);
        assert_eq!(s.saved_queue_account_id, Some(100));

        // 账号同步返回另一账号时剥离原账号在线曲目，仅保留本地项。
        let payload = account_sync::AccountHydratePayload {
            profile: Some(splayer_core::netease::UserProfile {
                user_id: 200,
                nickname: "other".into(),
                avatar_url: None,
                background_url: None,
                signature: None,
                vip_type: None,
                gender: None,
                province: None,
                city: None,
            }),
            level: None,
            playlists: Vec::new(),
            liked_ids: Vec::new(),
            liked_tracks: Vec::new(),
            daily_songs: Vec::new(),
            cloud_tracks: Vec::new(),
            cloud_count: 0,
            cloud_size: 0,
            cloud_max_size: 0,
            sub_albums: Vec::new(),
            sub_artists: Vec::new(),
            history: Vec::new(),
            history_total: 0,
            search_history: Vec::new(),
            last_synced_at: None,
        };
        s.apply_account_event(AccountEvent::AccountHydrated(Box::new(payload)));
        assert_eq!(s.hub.queue.len(), 1);
        assert_eq!(s.hub.queue.items()[0].id, "local-1");
        assert_eq!(s.saved_queue_account_id, None);
    }

    #[test]
    fn retry_local_media_keeps_session_and_resets_progress() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.pages.navigate(PageId::History);
        s.volume = 0.7;
        s.preview = Some(5_000);
        s.audio.state = PlayerState::Failed("读取失败".into());
        s.press();
        assert_eq!(s.pages.page, PageId::History);
        assert_eq!(s.volume, 0.7);
        assert_eq!(s.preview, None);
        assert_eq!(s.audio.state, PlayerState::Loading);
    }

    #[test]
    fn history_only_loads_visible_covers_and_releases_them_on_navigation() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.pages.page = PageId::History;
        s.pages.history = sample_catalog(100);
        for row in &mut s.pages.history {
            row.cover_url = Some(format!("https://example.invalid/{}", row.id));
        }
        let mut rt = Runtime::new(Some(s), view, (1180.0, 760.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.frame(0.2);
        let first = rt.state.as_ref().unwrap().visible_covers.clone();
        assert!((1..=16).contains(&first.len()), "{first:?}");
        rt.wheel(640.0, 420.0, -980.0);
        for _ in 0..12 {
            rt.frame(0.05);
        }
        let next = &rt.state.as_ref().unwrap().visible_covers;
        assert!((1..=16).contains(&next.len()));
        assert_ne!(&first, next);
        rt.update(|state, _| state.as_mut().unwrap().pages.navigate(PageId::Home));
        rt.frame(0.2);
        rt.frame(0.2);
        assert!(rt.state.as_ref().unwrap().visible_covers.is_empty());
    }

    #[test]
    fn breakpoints_follow_legacy_thresholds() {
        assert_eq!(LayoutClass::from_viewport(393.0), LayoutClass::Compact);
        assert_eq!(LayoutClass::from_viewport(767.0), LayoutClass::Compact);
        assert_eq!(LayoutClass::from_viewport(768.0), LayoutClass::Tablet);
        assert_eq!(LayoutClass::from_viewport(1023.0), LayoutClass::Tablet);
        assert_eq!(LayoutClass::from_viewport(1024.0), LayoutClass::Desktop);
        assert_eq!(LayoutClass::from_viewport(1439.0), LayoutClass::Desktop);
        assert_eq!(LayoutClass::from_viewport(1440.0), LayoutClass::Wide);
        assert_eq!(ui::grid_cols(362.0, 160.0, 14.0, 2, 5), 2);
        assert_eq!(ui::grid_cols(960.0, 168.0, 14.0, 2, 5), 5);
        assert_eq!(ui::clamp_modal_width(390.0, 500.0), 358.0);
    }

    #[test]
    fn landscape_keyboard_hides_dock_until_room_returns() {
        let s = Session::open("missing.wav".into(), Arc::new(|| {}));
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(false, 2.0));
        rt.frame(0.0);
        rt.click("tab-liked");
        rt.frame(0.016);
        rt.set_viewport((720.0, 375.0), 2.0);
        rt.set_safe_area([0.0, 24.0, 20.0, 24.0]);
        rt.set_keyboard_inset(210.0);
        advance_frames(&mut rt, 60);
        assert!(rt.presented("mobile-dock").is_none());
        let ([_, y, _, height], _) = rt.presented("page-scroll").unwrap();
        assert_eq!(y + height, 375.0 - 210.0);
        rt.set_keyboard_inset(0.0);
        advance_frames(&mut rt, 60);
        assert_eq!(rt.state.as_ref().unwrap().pages.page, PageId::Liked);
        assert!(
            (rt.find("mobile-tab-pill").unwrap().0 - rt.find("tab-liked").unwrap().0).abs() < 0.1
        );
        let ([_, y, _, height], _) = rt.presented("mobile-tab-bar").unwrap();
        assert_eq!(y + height, 375.0 - 20.0);
    }

    #[test]
    fn dock_follows_tabs_drawer_and_back_gesture() {
        use rune::BackGestureEvent::Committed;
        let s = Session::open("missing.wav".into(), Arc::new(|| {}));
        let mut rt = Runtime::new(Some(s), view, (390.0, 844.0), Env::new(true, 2.0));
        rt.frame(0.0);
        for (key, page) in [
            ("tab-liked", PageId::Liked),
            ("tab-library", PageId::Library),
            ("tab-home", PageId::Home),
            ("tab-more", PageId::Home),
        ] {
            let start = rt.find("mobile-tab-pill").unwrap().0;
            let target = rt.find(key).unwrap().0;
            rt.click(key);
            advance_frames(&mut rt, 4);
            let x = rt.find("mobile-tab-pill").unwrap().0;
            assert!(
                (start.min(target)..start.max(target)).contains(&x) && x != start,
                "{key}: {start} -> {x} -> {target}"
            );
            advance_frames(&mut rt, 25);
            assert!((rt.find("mobile-tab-pill").unwrap().0 - target).abs() < 0.1);
            assert_eq!(rt.state.as_ref().unwrap().pages.page, page);
        }
        assert!(rt.state.as_ref().unwrap().mobile_drawer_open);
        assert!(rt.back_gesture(Committed));
        advance_frames(&mut rt, 30);
        assert!(!rt.state.as_ref().unwrap().mobile_drawer_open);
        assert!(
            (rt.find("mobile-tab-pill").unwrap().0 - rt.find("tab-home").unwrap().0).abs() < 0.1
        );
        rt.click("bar-queue-toggle");
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().queue_open);
        assert!(rt.back_gesture(Committed));
        assert!(!rt.state.as_ref().unwrap().queue_open);
    }

    #[test]
    fn floating_dock_clears_last_virtual_row_and_keyboard() {
        use rune::TouchPhase;
        for (w, h, bottom, keyboard) in [
            (390.0, 844.0, 0.0, 0.0),
            (390.0, 844.0, 34.0, 0.0),
            // 扣除安全区和页面边距后宽 470，卡片内的歌曲行宽 452，仍走紧凑布局。
            (526.0, 844.0, 34.0, 0.0),
            (720.0, 375.0, 20.0, 0.0),
            (360.0, 640.0, 34.0, 320.0),
        ] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.pages.page = PageId::Library;
            load_demo_library(&mut s, 10_000);
            let mut rt = Runtime::new(Some(s), view, (w, h), Env::new(false, 2.0));
            rt.set_safe_area([24.0, 10.0, bottom, 18.0]);
            rt.set_keyboard_inset(keyboard);
            rt.frame(0.0);
            rt.update(|_, tx| tx.scroll_into_view("lib-row-t-09999"));
            advance_frames(&mut rt, 24);
            let ([left, top, width, height], _) = rt.presented("mobile-player-bar").unwrap();
            let ([x, y, tw, th], _) = rt.presented("mobile-tab-bar").unwrap();
            assert_eq!((left, width), (x, tw));
            assert_eq!(left, 18.0 + MOBILE_DOCK_INSET);
            assert_eq!(left + width, w - 10.0 - MOBILE_DOCK_INSET);
            assert_eq!(top + height + MOBILE_DOCK_GAP, y);
            assert_eq!(y + th, h - keyboard.max(bottom).max(MOBILE_DOCK_GAP));
            let ([_, row_y, _, row_h], _) = rt.presented("lib-row-t-09999").unwrap();
            let start = rt.presented("page-scroll").unwrap().0[1];
            assert!(
                row_y >= start && row_y + row_h <= top,
                "{w}: {row_y} + {row_h} outside {start}..{top}"
            );
            rt.update(|_, tx| tx.scroll_to_bottom_instant("page-scroll"));
            rt.frame(0.016);
            let ([_, row_y, _, row_h], _) = rt.presented("lib-row-t-09999").unwrap();
            assert!(row_y >= start && row_y + row_h <= top);
            let (x, y) = rt.find("lib-row-t-09999-like").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.1);
            rt.touch(1, TouchPhase::Ended, x, y, 0.15);
            rt.frame(0.06);
            assert!(
                rt.state
                    .as_ref()
                    .unwrap()
                    .pages
                    .liked_ids
                    .contains("t-09999")
            );
        }
    }

    #[test]
    fn mobile_shell_drawer_navigation_and_portrait_full_player() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (393.0, 852.0), Env::new(false, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);

        // 移动端具备底部四栏 Tab、悬浮迷你播放条与首页推荐入口
        assert!(rt.find("mobile-tab-bar").is_some());
        assert!(rt.find("tab-home").is_some());
        assert!(rt.find("tab-liked").is_some());
        assert!(rt.find("tab-library").is_some());
        assert!(rt.find("tab-more").is_some());
        assert!(rt.find("mobile-player-bar").is_some());
        assert!(rt.find("qa-daily").is_some());
        assert!(rt.find("nav-forward").is_none());
        assert!(rt.find("header-layout").is_none());

        // 点击「更多」打开侧滑导航抽屉并切换至设置页，抽屉应自动收起
        let (mx, my) = rt.find("tab-more").unwrap();
        rt.pointer_down(mx, my);
        rt.pointer_up(mx, my);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().mobile_drawer_open);
        let (sx, sy) = rt.find("nav-settings").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(0.016);
        let st = rt.state.as_ref().unwrap();
        assert_eq!(st.pages.page, PageId::Settings);
        assert!(!st.mobile_drawer_open);

        // 展开全屏竖版播放器并切换封面 ↔ 歌词
        let (bx, by) = rt.find("mobile-bar-open-full").unwrap();
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().fullscreen);
        let y = rt.presented("fullscreen-overlay").unwrap().0[1];
        assert!(y > 0.0 && y <= 852.0, "展开应从底部开始，y={y}");
        for _ in 0..8 {
            rt.frame(0.016);
        }
        let middle = rt.presented("fullscreen-overlay").unwrap().0[1];
        assert!(middle > 0.0 && middle < y, "展开时应逐渐上移，y={middle}");
        advance_frames(&mut rt, 24);
        assert!(rt.presented("fullscreen-overlay").unwrap().0[1].abs() < 0.1);
        assert!(rt.find("full-mobile-toggle").is_none());
        let (tx, ty) = rt.find("full-cover-wrap").unwrap();
        rt.pointer_down(tx, ty);
        rt.pointer_up(tx, ty);
        rt.frame(0.016);
        assert!(rt.find("lyric-offset-reset").is_some());
        rt.click("full-mobile-track");
        rt.frame(0.016);
        assert!(rt.find("full-cover-wrap").is_some());
        let (ex, ey) = rt.find("exit-fullscreen").unwrap();
        rt.pointer_down(ex, ey);
        rt.pointer_up(ex, ey);
        rt.frame(0.016);
        assert!(!rt.state.as_ref().unwrap().fullscreen);
    }

    #[test]
    fn tablet_auto_collapses_sidebar_and_overlays_queue_without_mutating_pref() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        let mut rt = Runtime::new(Some(s), view, (840.0, 900.0), Env::new(true, 2.0));
        rt.frame(0.0);
        // 平板视口自动折叠，但不篡改用户的桌面偏好 sidebar_collapsed，且底部展开按钮已移除。
        assert!(!rt.state.as_ref().unwrap().sidebar_collapsed);
        assert!(rt.find("toggle-sidebar-expand").is_none());
        assert!(rt.find("sidebar-logo").is_some());

        let (qx, qy) = rt.find("bar-queue-toggle").unwrap();
        rt.pointer_down(qx, qy);
        rt.pointer_up(qx, qy);
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().queue_open);
        assert!(rt.find("shell-queue-overlay").is_some());
        assert!(rt.find("close-queue-drawer").is_some());
    }

    #[test]
    fn collapsed_sidebar_logo_expands_sidebar_and_old_button_removed() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.sidebar_collapsed = true;
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        assert!(rt.find("toggle-sidebar-expand").is_none());
        let (lx, ly) = rt.find("sidebar-logo").unwrap();
        rt.pointer_down(lx, ly);
        rt.pointer_up(lx, ly);
        rt.frame(0.016);
        assert!(!rt.state.as_ref().unwrap().sidebar_collapsed);
    }

    #[test]
    fn close_confirm_enters_lightweight_background_and_reopen_restores() {
        let mut s = Session::open(PathBuf::from("missing.wav"), Arc::new(|| {}));
        s.audio.duration_ms = 20000;
        s.modal_kind = Some(ModalKind::CloseConfirm { from_quit: false });
        let mut rt = Runtime::new(Some(s), view, (1240.0, 820.0), Env::new(false, 2.0));
        rt.frame(0.0);
        assert!(rt.find("close-confirm-background").is_some());
        assert!(rt.find("close-confirm-quit").is_some());
        assert!(rt.find("close-confirm-cancel").is_some());

        // 选择保留后台运行 -> 进入轻量模式、关闭弹窗、停止主界面帧计数。
        let (bx, by) = rt.find("close-confirm-background").unwrap();
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(0.016);
        let st = rt.state.as_ref().unwrap();
        assert!(st.background_mode);
        assert!(!st.visible);
        assert!(st.modal_kind.is_none());
        assert_eq!(st.hub.frame_pushes(SurfaceId::Main), 0);

        // 恢复主窗口后退出轻量模式。
        rt.state
            .as_mut()
            .unwrap()
            .handle_tray_command(TrayCommand::ShowMain);
        assert!(!rt.state.as_ref().unwrap().background_mode);
    }

    #[test]
    fn close_behavior_round_trips_and_defaults_to_ask() {
        assert_eq!(CloseBehavior::default(), CloseBehavior::Ask);
        assert_eq!(
            CloseBehavior::from_str_lossy("background"),
            CloseBehavior::Background
        );
        assert_eq!(CloseBehavior::from_str_lossy("quit"), CloseBehavior::Quit);
        assert_eq!(CloseBehavior::from_str_lossy("unknown"), CloseBehavior::Ask);
        assert_eq!(CloseBehavior::Background.as_str(), "background");
    }
}
