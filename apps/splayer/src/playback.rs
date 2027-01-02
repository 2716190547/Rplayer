//! 按队列位置选曲。网络结果与播放器事件都只提交给本次选曲和本次尝试。
use super::*;
use account_sync::{AudioSource, PlayRequest, ResolvedAudio};
use desktop::{Origin, pick};
use splayer_core::{
    queue::{Action, Queue},
    requests::{Failure, Recovery, Request, Requests},
};

pub(super) enum ListAction {
    Row(usize),
    All,
    Shuffle,
}

pub(super) struct Playback {
    requests: Requests,
    pub request: Request,
    pub now: u64,
    pub notice: Option<String>,
    pub skip_at: Option<u64>,
    pub resolving: bool,
    pub quality: Option<&'static str>,
    trial: Option<ResolvedAudio>,
    pending_provider: Option<&'static str>,
    automatic: bool,
    pub preloading: bool,
    stopped: bool,
    started: bool,
}

impl Playback {
    pub fn new() -> Self {
        let mut requests = Requests::default();
        Self {
            request: requests.select(),
            requests,
            now: 0,
            skip_at: None,
            notice: None,
            resolving: false,
            trial: None,
            pending_provider: None,
            quality: None,
            automatic: false,
            preloading: true,
            stopped: false,
            started: false,
        }
    }
}

impl Session {
    pub(super) fn list_origin(&self) -> Origin {
        match self.pages.page {
            PageId::Library => Origin::Library,
            PageId::Liked => Origin::Likes(self.pages.liked_tab),
            PageId::Daily => Origin::Daily,
            PageId::Cloud => Origin::Cloud,
            PageId::History => Origin::History,
            PageId::Search => Origin::Search,
            PageId::OnlineDetail => Origin::Detail,
            PageId::Collection => self
                .selected_playlist()
                .map_or(Origin::Single, |pl| Origin::Playlist(pl.id.clone())),
            _ => Origin::Single,
        }
    }

    pub(super) fn selected_playlist(&self) -> Option<&pages::PlaylistBrief> {
        self.pages
            .playlists
            .iter()
            .find(|p| self.pages.selected_playlist.as_deref() == Some(&p.id))
            .or_else(|| self.pages.playlists.first())
    }

    pub(super) fn source_rows(&self, origin: &Origin) -> Vec<CatalogRow> {
        match origin {
            Origin::Library => (0..self.pages.library.len())
                .map(|i| self.pages.library_row(i).clone())
                .collect(),
            Origin::Likes(LikedTab::Online) => self.pages.online_liked_tracks.clone(),
            Origin::Likes(LikedTab::Local) => self
                .pages
                .local_liked_indices()
                .into_iter()
                .map(|i| self.pages.library[i].clone())
                .collect(),
            Origin::Playlist(id) => {
                let Some(pl) = self.pages.playlists.iter().find(|p| p.id == *id) else {
                    return vec![];
                };
                if pl.is_online {
                    return pl.tracks.clone();
                }
                self.pages
                    .local_playlist_indices(pl)
                    .into_iter()
                    .map(|i| self.pages.library[i].clone())
                    .collect()
            }
            Origin::Daily => {
                if !self.pages.daily_songs.is_empty() {
                    self.pages.daily_songs.clone()
                } else {
                    self.pages.library.clone()
                }
            }
            Origin::Cloud => self.pages.cloud_tracks.clone(),
            Origin::History => self.pages.history.clone(),
            Origin::Search => {
                let q = self.pages.search_query.trim();
                let mut rows: Vec<CatalogRow> = pages::filter_catalog(&self.pages.library, q)
                    .into_iter()
                    .cloned()
                    .collect();
                if q == self.pages.online_search_query {
                    rows.extend(self.pages.online_search_results.iter().cloned());
                }
                rows
            }
            Origin::Detail => self
                .detail
                .as_ref()
                .map(|d| d.tracks.clone())
                .unwrap_or_default(),
            Origin::Single => vec![],
        }
    }

    pub(super) fn row_active(&self, row: &CatalogRow, index: usize) -> bool {
        if self.pages.page == PageId::Queue {
            return self.hub.queue.current_index() == Some(index);
        }
        let origin = self.list_origin();
        self.is_current_row(row)
            && (origin == Origin::Single
                || self.hub.origin != origin
                || self.hub.queue.current_slot() == Some(index))
    }

    pub(super) fn play_row(&mut self, index: usize, row: CatalogRow) {
        if self.pages.page == PageId::Queue {
            self.select_position(index);
        } else if self.list_origin() == Origin::Single {
            if self.is_current_row(&row) {
                self.press();
            } else {
                self.play_catalog_row(row);
            }
        } else {
            self.play_list(ListAction::Row(index));
        }
    }

    pub(super) fn play_list(&mut self, action: ListAction) {
        let origin = self.list_origin();
        if matches!(origin, Origin::Likes(LikedTab::Online))
            && self.pages.online_liked_tracks.len() != self.pages.online_liked_ids.len()
            || matches!(origin, Origin::Playlist(_))
                && self
                    .selected_playlist()
                    .is_some_and(|pl| pl.is_online && !pl.tracks_loaded)
        {
            self.modal = Some((
                "播放提示".into(),
                "请等曲目加载完整后再播放，加载失败时可点重试。".into(),
            ));
            return;
        }
        let rows = self.source_rows(&origin);
        if rows.is_empty() {
            return;
        }
        let (index, random) = match action {
            ListAction::All => (0, false),
            ListAction::Shuffle => (pick(rows.len()), true),
            ListAction::Row(i) if i < rows.len() => {
                (i, self.hub.origin == origin && self.hub.queue.is_shuffled())
            }
            _ => return,
        };
        if self.pages.demo_loaded
            && rows[index].path.is_none()
            && rows[index].online_track.is_none()
        {
            self.modal = Some((
                "无法播放".into(),
                "万首样本仅用于浏览和排序。切回本地曲库即可播放音频。".into(),
            ));
            return;
        }
        if matches!(action, ListAction::Row(_))
            && self.hub.origin == origin
            && self.hub.queue.current_slot() == Some(index)
            && self.hub.queue.len() == rows.len()
            && self
                .hub
                .queue
                .items()
                .iter()
                .zip(&rows)
                .all(|(a, b)| a.same_recording(b))
        {
            self.press();
            return;
        }
        self.replace_queue(rows, index, origin, random);
    }

    fn replace_queue(&mut self, rows: Vec<CatalogRow>, index: usize, origin: Origin, random: bool) {
        let Some(item) = rows.get(index) else { return };
        let keep = self
            .hub
            .queue
            .current()
            .is_some_and(|r| r.same_recording(item))
            && self.playback.started
            && !self.playback.resolving
            && self.playback.skip_at.is_none()
            && !self.playback.stopped;
        self.hub.origin = origin;
        let repeat = self.hub.queue.repeat_one;
        self.hub.queue = Queue::new(rows, index);
        self.hub.queue.repeat_one = repeat;
        if random {
            self.hub.queue.shuffle(pick);
        }
        if keep {
            if self.audio.state == PlayerState::Ready {
                self.press();
            }
        } else {
            self.start_current(false);
        }
    }

    pub(super) fn shuffle_home(&mut self) {
        if self.hub.queue.is_empty() {
            let rows: Vec<_> = self
                .pages
                .library
                .iter()
                .filter(|r| r.path.is_some())
                .cloned()
                .collect();
            if !rows.is_empty() {
                let index = pick(rows.len());
                self.replace_queue(rows, index, Origin::Library, true);
            }
        } else {
            let action = self.hub.queue.select(pick(self.hub.queue.len()));
            self.hub.queue.shuffle(pick);
            if action != Action::Stay || !self.playback.started {
                self.start_current(false);
            } else if self.audio.state == PlayerState::Ready {
                self.press();
            }
        }
    }

    pub(super) fn toggle_shuffle(&mut self) {
        if self.hub.queue.is_shuffled() {
            self.hub.queue.unshuffle();
        } else {
            self.hub.queue.shuffle(pick);
        }
    }

    pub(super) fn toggle_repeat(&mut self) {
        self.hub.queue.repeat_one = !self.hub.queue.repeat_one;
        self.save_playback_snapshot();
    }

    pub(super) fn select_position(&mut self, index: usize) {
        if self.hub.queue.current_index() == Some(index) {
            self.press();
        } else if matches!(self.hub.queue.select(index), Action::Load(_)) {
            self.start_current(false);
        }
    }

    pub(super) fn remove_queue_item(&mut self, index: usize) {
        let removing_current = self.hub.queue.current_index() == Some(index);
        if self.hub.queue.remove(index).is_none() {
            return;
        }
        if self.hub.queue.is_empty() {
            self.clear_queue();
        } else if removing_current {
            self.start_current(false);
        }
    }

    pub(super) fn clear_queue(&mut self) {
        self.stop_playback();
        self.active_online_track = None;
        self.clear_cover_visuals();
        let repeat = self.hub.queue.repeat_one;
        self.hub.queue = Queue::new(vec![], 0);
        self.hub.queue.repeat_one = repeat;
        self.hub.origin = Origin::Single;
        self.lines.clear();
        self.line = None;
        self.lyric_ms = 0;
        self.second = 0;
        self.preview = None;
        self.progress.set(0.0);
        self.save_playback_snapshot();
    }

    pub(super) fn seek_to_lyric_line(&mut self, index: usize) {
        // 拖动进度条时屏蔽歌词点击，防止松手或误触覆写用户正在定位的位置。
        if self.preview.is_some() || self.audio.duration_ms == 0 {
            return;
        }
        let Some(line) = self.lines.get(index) else {
            return;
        };
        // 正偏移使歌词提前（ms + offset >= start_time），跳转音频需反向扣除偏移。
        let target_ms = (line.start_time as i64 - self.lyric_offset_ms)
            .max(0)
            .min(self.audio.duration_ms as i64) as u64;
        self.audio.seek(target_ms);
        self.second = target_ms / 1000;
        self.line = Some(index);
        self.lyric_ms = line.start_time;
        self.lyric_manual_scroll = false;
        self.lyric_scroll_pending = true;
        self.progress
            .set(self.bar_width.get() * target_ms as f32 / self.audio.duration_ms.max(1) as f32);
    }

    pub(super) fn play_next_in_queue(&mut self, item: CatalogRow) {
        if self.hub.queue.is_empty() {
            self.play_catalog_row(item);
            return;
        }
        let at = self
            .hub
            .queue
            .current_index()
            .map_or(self.hub.queue.len(), |i| i + 1);
        self.hub.queue.insert(at, vec![item]);
    }

    pub(super) fn append_to_queue(&mut self, item: CatalogRow) {
        if self.hub.queue.is_empty() {
            self.play_catalog_row(item);
            return;
        }
        let len = self.hub.queue.len();
        self.hub.queue.insert(len, vec![item]);
    }

    pub fn play_catalog_row(&mut self, item: CatalogRow) {
        self.replace_queue(vec![item], 0, Origin::Single, false);
    }

    pub fn play_track_id(&mut self, id: &str) {
        if let Some(item) = self.pages.library.iter().find(|r| r.id == id).cloned() {
            self.play_catalog_row(item);
        }
    }

    pub fn next_track(&mut self) {
        self.navigate(ControlCommand::Next, false);
    }
    pub fn prev_track(&mut self) {
        self.navigate(ControlCommand::Prev, false);
    }

    fn navigate(&mut self, command: ControlCommand, automatic: bool) {
        match self.hub.dispatch(command).action {
            Action::Load(_) => self.start_current(automatic),
            Action::Restart => {
                // Rune 的 play 在 Ended 后从头播放，保留已授权的地址。
                self.playback.request = self.playback.requests.select();
                self.audio.toggle();
            }
            Action::Stay | Action::NextFm => {}
        }
    }

    fn cancel_resolution(&mut self) {
        if let Some(account) = &self.account {
            account.request_play(None);
        }
        self.playback.resolving = false;
        self.playback.trial = None;
        self.playback.pending_provider = None;
        self.playback.skip_at = None;
        self.playback.notice = None;
        if self.modal_kind == Some(ModalKind::Trial) {
            self.modal_kind = None;
        }
    }

    pub(super) fn stop_playback(&mut self) {
        self.cancel_resolution();
        self.playback.requests.stop();
        self.playback.stopped = true;
        self.audio.stop();
        self.hub.playing = false;
        self.online_source = None;
        self.playback.quality = None;
    }

    pub(super) fn playback_is_stopped(&self) -> bool {
        self.playback.stopped
    }

    pub(super) fn stop_online(&mut self) {
        if self.active_online_track.take().is_some() {
            self.stop_playback();
            self.lines.clear();
            self.line = None;
            let repeat = self.hub.queue.repeat_one;
            self.hub.queue = Queue::new(self.pages.library.clone(), 0);
            self.hub.origin = Origin::Library;
            self.hub.queue.repeat_one = repeat;
            self.clear_cover_visuals();
            self.lyric_import.cancel();
            self.original_lyrics = None;
            if let Some(path) = self.hub.queue.current().and_then(|t| t.path.clone()) {
                self.cover_palette = palette_for_path(&path);
                self.path = path;
                self.reload_local_media();
            }
        }
    }

    fn start_current(&mut self, automatic: bool) {
        let Some(item) = self.hub.queue.current().cloned() else {
            return;
        };
        if self.comments.is_some() {
            self.close_comments();
            self.comments = Some(CommentPanel::default());
        }
        self.full_lyrics_forced = false;
        self.lyric_manual_scroll = false;
        self.lyric_scroll_pending = true;
        self.active_online_track = item.online_track.is_some().then(|| item.clone());
        self.begin_attempt(automatic);
        if self.active_online_track.is_some() {
            self.cover_palette = CoverPalette::default();
            self.request_online_audio();
            self.load_comments();
        } else if let Some(path) = item.path {
            #[cfg(target_arch = "wasm32")]
            {
                self.pending_cache = Some(path.clone());
            }
            self.path = path;
            self.cover_palette = palette_for_path(&self.path);
            self.reload_local_media();
            self.audio.toggle();
        } else {
            self.fail_playback("找不到本地音频文件");
        }
    }

    fn begin_attempt(&mut self, automatic: bool) {
        self.cancel_resolution();
        if !automatic {
            self.playback.requests.stop();
        }
        self.playback.request = self.playback.requests.select();
        self.playback.automatic = automatic;
        self.playback.preloading = false;
        self.playback.stopped = false;
        self.playback.started = false;
        self.playback.quality = None;
        self.online_source = None;
        self.clear_cover_visuals();
        self.audio.stop();
        self.lyric_import.cancel();
        self.original_lyrics = None;
        self.lines.clear();
        self.line = None;
        self.preview = None;
        self.second = 0;
        self.progress.set(0.0);
        if self
            .modal
            .as_ref()
            .is_some_and(|(title, _)| title == "播放提示")
        {
            self.modal = None;
        }
    }

    fn request_online_audio(&mut self) {
        let Some(row) = &self.active_online_track else {
            return;
        };
        let req = PlayRequest {
            preference: self.audio_preference,
            request: self.playback.request,
            track_id: row.id.clone(),
            cloud_id: self.pages.cloud_recording(row),
            title: row.title.clone(),
            artist: row.artist.clone(),
            duration_secs: (row.duration_ms > 0).then(|| (row.duration_ms + 500) / 1000),
        };
        self.playback.resolving = true;
        if !self
            .account
            .as_ref()
            .is_some_and(|a| a.request_play(Some(req)))
        {
            self.fail_playback("在线播放服务不可用");
        }
        // 用户选曲后可能立即锁屏，不能等下一帧或地址解析完成才启动前台服务。
        #[cfg(target_os = "android")]
        crate::android::publish(self);
    }

    pub(super) fn resolve_play(
        &mut self,
        request: Request,
        result: Result<ResolvedAudio, &'static str>,
    ) {
        if !self.playback.resolving || request != self.playback.request {
            return;
        }
        self.playback.resolving = false;
        match result {
            Err(reason) => self.fail_playback(reason),
            Ok(audio) if audio.source == AudioSource::Trial => {
                if self.playback.automatic {
                    self.fail_playback("仅可试听，已跳过");
                } else {
                    self.playback.trial = Some(audio);
                    self.modal_kind = Some(ModalKind::Trial);
                }
            }
            Ok(audio) => self.open_resolved(audio),
        }
    }

    pub(super) fn resolve_lyrics(&mut self, request: Request, lines: Vec<lyrics::Line>) {
        if request != self.playback.request || self.playback.stopped {
            return;
        }
        if let Some(trial) = &mut self.playback.trial {
            trial.lines = lines;
        } else if self.online_source.is_some() {
            // 等待期间导入的本地歌词优先，在线歌词留作恢复原文。
            if let Some(original) = &mut self.original_lyrics {
                *original = lines;
            } else {
                self.lines = lines;
                self.line = None;
                self.lyric_scroll_pending = true;
            }
        }
    }

    pub(super) fn accept_trial(&mut self) {
        if let Some(audio) = self.playback.trial.take() {
            self.modal_kind = None;
            self.open_resolved(audio);
        }
    }

    fn open_resolved(&mut self, result: ResolvedAudio) {
        self.online_source = Some(result.source);
        self.playback.pending_provider = result.provider;
        self.playback.quality = result.quality;
        #[cfg(target_os = "android")]
        let source = crate::android::Source::Url(&result.url);
        #[cfg(not(target_os = "android"))]
        let source = rune::MediaSource::Url(result.url);
        let audio = Audio::open(source, self.wake.clone());
        self.replace_audio(audio, result.lines);
        self.audio.toggle();
    }

    fn fail_playback(&mut self, reason: &str) {
        let p = &mut self.playback;
        let failure = if self.online_source.is_some() {
            Failure::Expired
        } else {
            Failure::Exhausted
        };
        let recovery = p
            .requests
            .failed(p.request, failure, self.hub.queue.len(), p.now);
        if recovery == Recovery::Ignore {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(name) = p.pending_provider.take() {
            splayer_native::source_health::record_start(name, false);
        }
        p.resolving = false;
        self.audio.stop();
        self.hub.playing = false;
        if let Recovery::Load(request) = recovery {
            p.request = request;
            p.quality = None;
            self.online_source = None;
            self.request_online_audio();
            return;
        }
        let message = format!("{} · {reason}", self.current_title());
        if let Recovery::WaitUntil(at) = recovery {
            self.playback.skip_at = Some(at);
            self.playback.notice = Some(message);
            (self.wake)();
        } else {
            self.stop_playback();
            self.modal = Some(("播放提示".into(), message));
        }
    }

    pub(super) fn update_playback(&mut self) -> bool {
        if self
            .playback
            .requests
            .skip_due(self.playback.request, self.playback.now)
        {
            self.navigate(ControlCommand::Next, true);
            return true;
        }
        if self.playback.stopped
            || self.playback.resolving
            || self.playback.skip_at.is_some()
            || self.playback.trial.is_some()
        {
            return false;
        }
        self.hub.playing = self.audio.state == PlayerState::Playing;
        match self.audio.state {
            PlayerState::Playing if self.playback.requests.loaded(self.playback.request) => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(name) = self.playback.pending_provider.take() {
                    splayer_native::source_health::record_start(name, true);
                }
                if !self.playback.started
                    && self.record_history
                    && let Some(row) = self.hub.queue.current()
                {
                    let stat = crate::local_state::PlayStatRecord {
                        id: row.id.clone(),
                        source: row.source.clone(),
                        title: row.title.clone(),
                        artist: row.artist.clone(),
                        album: row.album.clone(),
                        format: self
                            .playback
                            .quality
                            .map(str::to_owned)
                            .unwrap_or_else(|| row.format.clone()),
                        started_at_sec: crate::local_state::now_unix_secs(),
                        listened_ms: row.duration_ms.max(self.audio.duration_ms),
                    };
                    self.pages.record_history(row.clone());
                    self.pages.history_total =
                        self.pages.history_total.max(self.pages.history.len());
                    self.pages.stats_records.push(stat);
                    if self.pages.stats_records.len() > 2000 {
                        let drop_n = self.pages.stats_records.len() - 2000;
                        self.pages.stats_records.drain(..drop_n);
                    }
                    crate::local_state::save_play_stats(&self.pages.stats_records);
                    self.save_playback_snapshot();
                }
                self.playback.started = true;
            }
            PlayerState::Ended if self.playback.requests.ended(self.playback.request) => {
                self.navigate(ControlCommand::Ended, true);
            }
            // 初始预载失败留给用户重试，真正发起播放后再执行连续失败策略。
            PlayerState::Failed(ref err) if !self.playback.preloading => {
                let detail = redact_urls(err);
                eprintln!("音频加载失败: {detail}");
                self.fail_playback(&format!("音频加载失败（{detail}）"));
            }
            _ => return false,
        }
        true
    }

    pub fn press(&mut self) {
        if self.playback.resolving {
            return;
        }
        if self.playback.trial.is_some() {
            self.modal_kind = Some(ModalKind::Trial);
            return;
        }
        if self.playback.stopped || self.playback.skip_at.is_some() {
            // 失败项可能没有路径，不能直接重开上一首留下的本地文件。
            self.start_current(false);
            return;
        }
        if matches!(self.audio.state, PlayerState::Failed(_))
            || (self.active_online_track.is_some() && self.online_source.is_none())
        {
            self.begin_attempt(false);
            if self.active_online_track.is_some() {
                self.request_online_audio();
            } else {
                self.reload_local_media();
                self.audio.toggle();
            }
        } else {
            self.audio.toggle();
            self.playback.preloading = false;
            self.hub.dispatch(ControlCommand::TogglePlay);
        }
    }
}

/// 底层错误可能带签名 URL，只保留 `?` 之前的部分，便于诊断又不泄露凭据。
fn redact_urls(err: &str) -> String {
    err.split(' ')
        .map(|w| {
            if w.contains("://") {
                w.split('?').next().unwrap_or(w)
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn redact_urls_drops_query() {
        assert_eq!(
            redact_urls("0x80070057 https://m801.music.126.net/a.mp3?vuutv=secret"),
            "0x80070057 https://m801.music.126.net/a.mp3"
        );
    }

    fn local() -> Session {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/p0-01/low.wav");
        let mut s = Session::open(path, Arc::new(|| {}));
        s.muted = true;
        s
    }

    #[test]
    fn duplicate_positions_shuffle_and_same_song_in_another_list_keep_progress() {
        let mut s = local();
        s.pages.page = PageId::Collection;
        let pl = &mut s.pages.playlists[0];
        pl.track_ids = vec!["low".into(), "high".into(), "low".into()];
        s.pages.selected_playlist = Some(pl.id.clone());
        s.play_list(ListAction::Row(2));
        assert_eq!(s.hub.queue.current_index(), Some(2));
        assert!(!s.row_active(&s.pages.library[0], 0));
        s.audio.state = PlayerState::Playing;
        s.update_playback();
        let req = s.playback.request;
        s.second = 9;
        s.toggle_shuffle();
        assert_eq!(s.hub.queue.current_slot(), Some(2));
        s.toggle_shuffle();
        assert_eq!(s.hub.queue.current_index(), Some(2));
        s.pages.page = PageId::Liked;
        s.pages.liked_tab = LikedTab::Local;
        s.play_list(ListAction::Row(0));
        assert_eq!(s.hub.queue.len(), 1);
        assert_eq!(s.playback.request, req);
        assert_eq!(s.second, 9);
        assert_eq!(s.pages.history.len(), 1);
        s.audio.state = PlayerState::Ready;
        s.update_playback();
        s.pages.history.clear();
        s.audio.state = PlayerState::Playing;
        s.update_playback();
        assert!(s.pages.history.is_empty());
    }

    #[test]
    fn retry_missing_file_does_not_replay_the_previous_track() {
        let mut s = local();
        let mut missing = s.pages.library[1].clone();
        missing.path = None;
        s.play_catalog_row(missing);
        s.press();
        assert!(s.playback.stopped);
        assert_eq!(s.audio.state, PlayerState::Ready);
        assert_eq!(s.current_track_id(), "high");
        assert!(s.pages.history.is_empty());
    }

    #[test]
    fn repeat_only_on_end_and_manual_command_cancels_scheduled_skip() {
        let mut s = local();
        s.toggle_repeat();
        s.audio.state = PlayerState::Playing;
        s.update_playback();
        s.audio.state = PlayerState::Ended;
        assert!(s.update_playback());
        assert_eq!(s.hub.queue.current_index(), Some(0));
        assert!(!s.update_playback());
        s.handle_tray_command(TrayCommand::Next);
        assert_eq!(s.hub.queue.current_index(), Some(1));
        s.fail_playback("网络失败");
        assert_eq!(s.playback.skip_at, Some(1000));
        s.prev_track();
        s.playback.now = 1100;
        s.update_playback();
        assert_eq!(s.hub.queue.current_index(), Some(0));
        assert!(s.playback.skip_at.is_none());
    }
}
