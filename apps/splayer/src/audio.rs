#[cfg(target_os = "android")]
use crate::android::Player;
#[cfg(not(target_os = "android"))]
use rune::Player;
use rune::{PlayerState, Waker};
use splayer_core::playback::PlaybackClock;

pub struct Audio {
    pub(super) player: Option<Player>,
    pub state: PlayerState,
    pub duration_ms: u64,
    rate: f32,
    clock: PlaybackClock,
    sequence: u64,
    pending: Option<(u64, u64)>,
}

fn millis(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
}

impl Audio {
    #[cfg(target_os = "android")]
    pub fn open(source: crate::android::Source<'_>, wake: Waker) -> Self {
        Self::from_player(Player::open(source, wake))
    }

    #[cfg(not(target_os = "android"))]
    pub fn open(source: impl Into<rune::MediaSource>, wake: Waker) -> Self {
        let player = Player::audio(source);
        player.set_waker(wake);
        Self::from_player(player)
    }

    fn from_player(player: Player) -> Self {
        player.set_volume(0.25);
        // iOS 锁屏验证使用 20 秒合成样本，循环由后端维持，不依赖前台绘制。
        #[cfg(target_os = "ios")]
        player.set_looping(true);
        #[cfg(not(target_os = "android"))]
        player.preload();
        Self {
            player: Some(player),
            state: PlayerState::Loading,
            duration_ms: 0,
            rate: 1.0,
            clock: PlaybackClock::new(0),
            sequence: 0,
            pending: None,
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if let Some(player) = &self.player {
            player.set_volume(volume);
        }
    }

    /// 同步调整底层播放速率与插值时钟，保持歌词时间轴一致。
    pub fn set_rate(&mut self, rate: f32, now: u64) {
        let rate = if rate.is_finite() {
            rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        self.rate = rate;
        self.clock.set_speed(rate as f64, now);
        if let Some(player) = &self.player {
            player.set_rate(rate);
        }
    }

    pub fn stop(&mut self) {
        if let Some(player) = self.player.take() {
            player.pause();
        }
        self.duration_ms = 0;
        self.state = PlayerState::Ready;
        self.pending = None;
        self.clock = PlaybackClock::new(0);
    }

    pub fn toggle(&self) {
        if let Some(player) = &self.player {
            if player.is_playing() {
                player.pause();
            } else {
                player.play();
            }
        }
    }

    pub fn seek(&mut self, target_ms: u64) {
        if self.duration_ms == 0 {
            return;
        }
        self.sequence += 1;
        self.pending = Some((self.sequence, target_ms));
        self.clock.begin_seek(self.sequence, target_ms);
        if let Some(player) = &self.player {
            player.seek(target_ms.min(self.duration_ms) as f64 / 1000.0);
        }
    }

    pub fn position(&self, now: u64) -> u64 {
        self.clock.position_ms(now)
    }

    pub fn media_ms(&self) -> u64 {
        self.player
            .as_ref()
            .map_or(0, |player| millis(player.time()))
    }

    pub fn seeking(&self) -> bool {
        self.pending.is_some()
    }

    pub fn ticking(&self) -> bool {
        self.pending.is_some() || self.state == PlayerState::Playing
    }

    pub fn sync(&mut self, now: u64, restored: bool) -> bool {
        let Some(player) = &self.player else {
            return false;
        };
        let state = player.state();
        let duration = player.duration().map(millis).unwrap_or(0);
        let changed = self.state != state || self.duration_ms != duration;
        self.state = state;
        if matches!(self.state, PlayerState::Failed(_)) {
            self.pending = None;
            self.clock.set_playing(false, now);
            return changed;
        }
        // AVPlayer 暂停后仍可能补发舍入相差 1 ms 的位置，已冻结的画面只接受新拖动。
        if !changed && !restored && !self.ticking() {
            return false;
        }
        if duration != self.duration_ms || restored {
            self.duration_ms = duration;
            self.clock = PlaybackClock::new(duration);
            self.clock.set_speed(self.rate as f64, now);
            if let Some((id, target)) = self.pending {
                self.clock.begin_seek(id, target);
            }
        }
        self.clock
            .set_playing(self.state == PlayerState::Playing, now);
        // Rune 的 AVPlayer 后端内部按序号丢弃过期完成事件。只在最新请求落地后取实际位置。
        if !player.is_seeking() {
            let ms = millis(player.time());
            if let Some((id, _)) = self.pending.take() {
                self.clock.finish_seek(id, ms, now);
            } else {
                self.clock.sync_position(ms, now);
            }
        }
        changed
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}
