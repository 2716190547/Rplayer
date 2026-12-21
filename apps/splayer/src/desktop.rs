//! P4-04 桌面控制与订阅中心：托盘、快捷键和浮窗复用同一队列，
//! 重复打开/关闭/隐藏同一窗口不会产生重复订阅或多次切歌。

use crate::pages::{CatalogRow, LikedTab};
use splayer_core::queue::{Action, Navigation, Queue};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Library,
    Likes(LikedTab),
    Playlist(String),
    Daily,
    Cloud,
    History,
    Search,
    Detail,
    Single,
}

pub fn pick(upper: usize) -> usize {
    fastrand::usize(..upper)
}
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SurfaceId {
    Main,
    DesktopLyric,
    Tray,
    GlobalHotkey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlCommand {
    TogglePlay,
    Next,
    Prev,
    Ended,
    ToggleLike,
    ShowMain,
    HideMain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackNotice {
    pub sequence: u64,
    pub action: Action,
    pub track_id: Option<String>,
    pub playing: bool,
    pub command: ControlCommand,
}

#[derive(Debug, Clone)]
struct Subscriber {
    visible: bool,
    high_freq_frames: u64,
    state_events: usize,
}

/// 统一管理多窗口订阅与控制指令。
/// 隐藏的窗口暂停高频帧推送，仅保留低频播放状态事件；重新注册同一窗口会原地替换。
pub struct DesktopHub {
    pub queue: Queue<CatalogRow>,
    pub origin: Origin,
    pub playing: bool,
    pub liked: bool,
    pub desktop_lyric_open: bool,
    sequence: u64,
    subscribers: BTreeMap<SurfaceId, Subscriber>,
}

impl DesktopHub {
    pub fn new(items: Vec<CatalogRow>) -> Self {
        Self {
            queue: Queue::new(items, 0),
            origin: Origin::Library,
            playing: false,
            liked: false,
            desktop_lyric_open: false,
            sequence: 0,
            subscribers: BTreeMap::new(),
        }
    }

    pub fn subscribe(&mut self, surface: SurfaceId, visible: bool) {
        self.subscribers.insert(
            surface,
            Subscriber {
                visible,
                high_freq_frames: 0,
                state_events: 0,
            },
        );
    }

    pub fn unsubscribe(&mut self, surface: SurfaceId) {
        self.subscribers.remove(&surface);
    }

    pub fn set_visible(&mut self, surface: SurfaceId, visible: bool) {
        if let Some(sub) = self.subscribers.get_mut(&surface) {
            sub.visible = visible;
        }
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }

    pub fn frame_pushes(&self, surface: SurfaceId) -> u64 {
        self.subscribers
            .get(&surface)
            .map_or(0, |s| s.high_freq_frames)
    }

    pub fn state_event_count(&self, surface: SurfaceId) -> usize {
        self.subscribers
            .get(&surface)
            .map_or(0, |s| s.state_events)
    }

    /// 仅向当前可见的窗口投递高频帧刷新
    pub fn push_visual_frame(&mut self) -> usize {
        let mut delivered = 0;
        for sub in self.subscribers.values_mut() {
            if sub.visible {
                sub.high_freq_frames += 1;
                delivered += 1;
            }
        }
        delivered
    }

    /// 所有桌面入口复用同一队列和序号防重，返回是否产生了状态变化
    pub fn dispatch(&mut self, command: ControlCommand) -> PlaybackNotice {
        let mut action = Action::Stay;
        match command {
            ControlCommand::TogglePlay => self.playing = !self.playing,
            ControlCommand::Next => {
                action = self.queue.navigate(Navigation::Next, pick);
            }
            ControlCommand::Prev => {
                action = self.queue.navigate(Navigation::Previous, pick);
            }
            ControlCommand::Ended => action = self.queue.navigate(Navigation::Ended, pick),
            ControlCommand::ToggleLike => self.liked = !self.liked,
            ControlCommand::ShowMain => self.set_visible(SurfaceId::Main, true),
            ControlCommand::HideMain => self.set_visible(SurfaceId::Main, false),
        }

        self.sequence += 1;
        let notice = PlaybackNotice {
            sequence: self.sequence,
            action,
            track_id: self.queue.current().map(|t| t.id.clone()),
            playing: self.playing,
            command,
        };
        for sub in self.subscribers.values_mut() {
            sub.state_events += 1;
        }
        notice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopen_hide_and_commands_never_duplicate_subscriptions_or_skips() {
        let mut items = crate::pages::sample_catalog(3);
        for (item, id) in items.iter_mut().zip(["a", "b", "c"]) {
            item.id = id.into();
        }
        let mut hub = DesktopHub::new(items);
        hub.subscribe(SurfaceId::Main, true);
        hub.subscribe(SurfaceId::Tray, false);
        hub.subscribe(SurfaceId::GlobalHotkey, false);
        assert_eq!(hub.subscriber_count(), 3);

        // 反复开关歌词浮窗 5 次，订阅数必须稳定在 4
        for _ in 0..5 {
            hub.subscribe(SurfaceId::DesktopLyric, true);
            hub.desktop_lyric_open = true;
            hub.unsubscribe(SurfaceId::DesktopLyric);
            hub.desktop_lyric_open = false;
        }
        hub.subscribe(SurfaceId::DesktopLyric, true);
        hub.desktop_lyric_open = true;
        assert_eq!(hub.subscriber_count(), 4);

        // 隐藏主窗口和浮窗后停止高频帧推送，但仍收到低频切歌事件
        hub.dispatch(ControlCommand::HideMain);
        hub.set_visible(SurfaceId::DesktopLyric, false);
        assert_eq!(hub.push_visual_frame(), 0);
        let notice = hub.dispatch(ControlCommand::Next);
        assert_eq!(notice.track_id.as_deref(), Some("b"));
        assert_eq!(hub.frame_pushes(SurfaceId::Main), 0);
        assert_eq!(hub.state_event_count(SurfaceId::Main), 2);
        assert_eq!(hub.state_event_count(SurfaceId::DesktopLyric), 2);

        // 重新显示主窗口后恢复帧推送，单次 next 仅前进一首
        hub.dispatch(ControlCommand::ShowMain);
        assert_eq!(hub.push_visual_frame(), 1);
        let notice2 = hub.dispatch(ControlCommand::Next);
        assert_eq!(notice2.track_id.as_deref(), Some("c"));
    }
}
