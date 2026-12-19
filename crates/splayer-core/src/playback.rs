//! 单曲播放时钟。宿主按顺序传入控制事件，采样和读取使用同一单调时间轴上的毫秒值。

const SYNC_TOLERANCE_MS: f64 = 1_000.0;
const SYNC_CONVERGE_RATE: f64 = 0.2;

pub struct PlaybackClock {
    duration_ms: u64,
    anchor_ms: f64,
    anchor_at_ms: u64,
    playing: bool,
    speed: f64,
    resync_pending: bool,
    pending_seek: Option<u64>,
}

impl PlaybackClock {
    /// 从曲首暂停状态开始。每次加载新曲目时创建一个时钟。
    pub fn new(duration_ms: u64) -> Self {
        Self {
            duration_ms,
            anchor_ms: 0.0,
            anchor_at_ms: 0,
            playing: false,
            speed: 1.0,
            resync_pending: false,
            pending_seek: None,
        }
    }

    /// 仅在读取时截去不足一毫秒的部分，避免变速或暂停时反复丢失精度。
    pub fn position_ms(&self, now_ms: u64) -> u64 {
        self.interpolated_ms(now_ms) as u64
    }

    fn interpolated_ms(&self, now_ms: u64) -> f64 {
        if !self.playing || self.pending_seek.is_some() {
            return self.anchor_ms;
        }
        let elapsed_ms = now_ms.saturating_sub(self.anchor_at_ms);
        (self.anchor_ms + elapsed_ms as f64 * self.speed).min(self.duration_ms as f64)
    }

    fn reanchor(&mut self, position_ms: f64, now_ms: u64) {
        self.anchor_ms = position_ms.min(self.duration_ms as f64);
        self.anchor_at_ms = now_ms;
    }

    pub fn set_playing(&mut self, playing: bool, now_ms: u64) {
        if playing != self.playing {
            self.reanchor(self.interpolated_ms(now_ms), now_ms);
            self.playing = playing;
            self.resync_pending = true;
        }
    }

    /// 沿用旧客户端的速率范围，先按旧速率结算已经播放的时间。
    pub fn set_speed(&mut self, speed: f64, now_ms: u64) {
        let speed = if speed.is_finite() {
            speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        if speed != self.speed {
            self.reanchor(self.interpolated_ms(now_ms), now_ms);
            self.speed = speed;
        }
    }

    /// 状态切换后的首帧直接对齐。稳定播放时只平滑小于一秒的偏差。
    pub fn sync_position(&mut self, position_ms: u64, sampled_at_ms: u64) {
        if self.pending_seek.is_some() || sampled_at_ms < self.anchor_at_ms {
            return;
        }
        let mut position = position_ms as f64;
        if self.playing && !self.resync_pending {
            let current = self.interpolated_ms(sampled_at_ms);
            let delta = position - current;
            if delta.abs() < SYNC_TOLERANCE_MS {
                position = current + delta * SYNC_CONVERGE_RATE;
            }
        }
        self.reanchor(position, sampled_at_ms);
        self.resync_pending = false;
    }

    /// 宿主为每次拖动分配唯一编号，并在对应的后端回调中传回。
    pub fn begin_seek(&mut self, seek_id: u64, target_ms: u64) {
        self.pending_seek = Some(seek_id);
        self.anchor_ms = target_ms.min(self.duration_ms) as f64;
    }

    /// 只接受最后一次拖动的首次完成，按后端实际位置恢复插值。
    pub fn finish_seek(&mut self, seek_id: u64, actual_ms: u64, now_ms: u64) -> bool {
        if self.pending_seek != Some(seek_id) {
            return false;
        }
        self.pending_seek = None;
        self.reanchor(actual_ms as f64, now_ms);
        self.resync_pending = false;
        true
    }
}
