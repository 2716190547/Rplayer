//! 由 scripts/p0_perf.py --rune 启动，采样实际 Metal 呈现间隔和歌词时钟。
use rune::{App, AppHandle, PlayerState, Tx};
use serde_json::json;
use splayer::{Session, State};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    time::{Duration, Instant},
};

struct Meter {
    handle: AppHandle<State>,
    span: Duration,
    started: Option<Instant>,
    next: Duration,
    last_frame: Option<Instant>,
    intervals: BTreeMap<u64, u32>,
    offsets: BTreeMap<u64, u32>,
}

thread_local! { static METER: RefCell<Option<Meter>> = const { RefCell::new(None) }; }

fn sample(state: &mut State, seconds: f64, tx: &mut Tx) -> bool {
    let changed = splayer::poll(state, seconds, tx);
    let Some(s) = state else { return changed };
    METER.with_borrow_mut(|meter| {
        let m = meter.as_mut().unwrap();
        if m.started.is_none() {
            if s.audio.state == PlayerState::Ready {
                s.audio.set_volume(0.001);
                s.press();
            }
            if s.audio.state != PlayerState::Playing || s.audio.media_ms() < 2000 {
                tx.wake_after(Duration::from_millis(50));
                return;
            }
            m.started = Some(Instant::now());
        }
        let elapsed = m.started.unwrap().elapsed();
        let media = s.audio.media_ms();
        let clock = s.audio.position((seconds * 1000.0) as u64);
        if tx.window_visible() {
            *m.offsets.entry(clock.abs_diff(media)).or_default() += 1;
        } else {
            m.last_frame = None;
        }
        if elapsed >= m.next {
            let phase = if m.next <= m.span {
                "foreground"
            } else if m.next <= m.span * 2 {
                "hidden"
            } else {
                "restored"
            };
            println!(
                "P0 {}",
                json!({
                    "phase":phase, "mediaMs":media, "clockMs":clock, "hidden":!tx.window_visible(),
                    "paused":s.audio.state!=PlayerState::Playing,
                    "elapsed":elapsed.as_millis(), "intervals":m.intervals, "offsets":m.offsets
                })
            );
            m.intervals.clear();
            m.offsets.clear();
            if m.next == m.span {
                m.handle.hide();
            }
            if m.next == m.span * 2 {
                m.handle.open();
            }
            if phase == "restored" {
                tx.quit();
            }
            m.next += Duration::from_secs(5);
        }
        tx.wake_after(m.next.saturating_sub(elapsed));
    });
    changed
}

fn main() {
    let mut spec = splayer::app();
    spec.setup = Some(|state, wake| {
        let file = std::env::var_os("P0_WAV").expect("请使用 python3 scripts/p0_perf.py --rune");
        let mut session = Session::open(file.into(), wake);
        session.fullscreen = std::env::var_os("RPLAYER_PERF_FULL").is_some();
        *state = Some(session);
    });
    spec.poll = Some(sample);
    let app = App::new(spec);
    METER.replace(Some(Meter {
        handle: app.handle(),
        span: Duration::from_secs(std::env::var("P0_SECONDS").unwrap().parse().unwrap()),
        started: None,
        next: Duration::ZERO,
        last_frame: None,
        intervals: BTreeMap::new(),
        offsets: BTreeMap::new(),
    }));
    app.on_frame_presented(|frame| {
        if let Some(at) = frame.presented_at() {
            METER.with_borrow_mut(|meter| {
                let m = meter.as_mut().unwrap();
                if m.started.is_some()
                    && let Some(previous) = m.last_frame.replace(at)
                {
                    let ticks = (at.saturating_duration_since(previous).as_secs_f64() * 10000.0)
                        .round() as u64;
                    *m.intervals.entry(ticks).or_default() += 1;
                }
            });
        }
    })
    .run();
}
