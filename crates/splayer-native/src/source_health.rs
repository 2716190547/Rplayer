//! 只保留本次进程的聚合数据，键均为固定渠道名，绝不保存请求内容。
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ready,
    Trial,
    Restricted,
    Credentials,
    Network,
    Timeout,
    Http(u16),
    Challenge,
    Invalid,
    NoMatch,
    Unplayable,
}

impl From<reqwest::Error> for Outcome {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if let Some(status) = error.status() {
            Self::Http(status.as_u16())
        } else if error.is_decode() {
            Self::Invalid
        } else {
            Self::Network
        }
    }
}

#[derive(Clone, Copy)]
pub struct Stats {
    pub attempts: u64,
    pub ready: u64,
    pub started: u64,
    pub start_errors: u64,
    pub last: Outcome,
    pub last_ms: u64,
    pub average_ms: u64,
    failures: u8,
    retry: Option<Instant>,
}

impl Stats {
    pub fn remaining(&self) -> Duration {
        self.retry.map_or(Duration::ZERO, |at| {
            at.saturating_duration_since(Instant::now())
        })
    }

    fn update(&mut self, result: Outcome, ms: u64, now: Instant, fallback: bool) {
        self.last = result;
        self.last_ms = ms;
        self.average_ms = if self.attempts == 0 {
            ms
        } else {
            (3 * self.average_ms + ms) / 4
        };
        self.attempts += 1;
        self.ready += u64::from(result == Outcome::Ready);
        if !fallback {
            return;
        }
        // 缺歌、无权限和试听是曲目级结果。限流立即退避，其余服务故障连续三次才暂停。
        self.retry = None;
        match result {
            Outcome::Http(429 | 412) | Outcome::Challenge => self.failures = 3,
            Outcome::Network | Outcome::Timeout | Outcome::Invalid | Outcome::Http(500..=599) => {
                self.failures += 1;
            }
            _ => self.failures = 0,
        }
        if self.failures >= 3 {
            self.retry = Some(now + Duration::from_secs(60));
            self.failures = 0;
        }
    }
}

static STATS: LazyLock<Mutex<BTreeMap<&'static str, Stats>>> = LazyLock::new(Default::default);

pub fn snapshot() -> BTreeMap<&'static str, Stats> {
    STATS.lock().unwrap().clone()
}

pub fn record(name: &'static str, outcome: Outcome, elapsed: Duration, fallback: bool) {
    STATS
        .lock()
        .unwrap()
        .entry(name)
        .or_insert(Stats {
            attempts: 0,
            ready: 0,
            started: 0,
            start_errors: 0,
            last: outcome,
            last_ms: 0,
            average_ms: 0,
            failures: 0,
            retry: None,
        })
        .update(
            outcome,
            elapsed.as_millis() as u64,
            Instant::now(),
            fallback,
        );
}

/// 只统计播放器确认的首次起播或起播前失败，主动切歌不计入。
pub fn record_start(name: &'static str, success: bool) {
    if let Some(s) = STATS.lock().unwrap().get_mut(name) {
        if success {
            s.started += 1;
        } else {
            s.start_errors += 1;
        }
    }
}

// 排序只使用已完成的解析。给新渠道保留机会，冷却结束的渠道优先复探。
pub(crate) fn priority(stats: Option<&Stats>) -> Option<u64> {
    let Some(s) = stats else { return Some(1000) };
    if s.retry.is_some() {
        return s.remaining().is_zero().then_some(0);
    }
    Some(
        s.average_ms.min(2000)
            + 1600 * (s.attempts - s.ready) / (s.attempts + 1)
            + 600 * u64::from(s.failures)
            + 2000 * s.start_errors / (s.started + s.start_errors + 1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_tracks_service_faults_only() {
        let mut s = Stats {
            attempts: 0,
            ready: 0,
            started: 0,
            start_errors: 0,
            last: Outcome::Ready,
            last_ms: 0,
            average_ms: 0,
            failures: 0,
            retry: None,
        };
        let now = Instant::now();
        for _ in 0..4 {
            s.update(Outcome::NoMatch, 15, now, true);
        }
        assert!(priority(Some(&s)).is_some());
        for _ in 0..3 {
            s.update(Outcome::Timeout, 500, now, true);
        }
        assert_eq!(priority(Some(&s)), None);
        s.retry = Some(now);
        assert_eq!(priority(Some(&s)), Some(0));
        s.update(Outcome::Ready, 100, now, true);
        assert_eq!((s.ready, s.attempts), (1, 8));
        s.update(Outcome::Http(429), 50, now, true);
        assert_eq!(priority(Some(&s)), None);
    }
}
