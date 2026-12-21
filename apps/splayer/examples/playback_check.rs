//! 用真实 Rune 窗口和音频设备回放 P0 样本。只在显式运行此示例时自动发声。
use rune::{PlayerState, Tx};
use splayer::{Session, State};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};
use std::{fs, path::PathBuf};

#[derive(Default)]
struct Check {
    window: Option<rune::AppHandle<State>>,
    step: usize,
    repaired: bool,
    whole_app: bool,
    lrc: bool,
    since: Option<Instant>,
    paused: u64,
    offsets: Vec<u64>,
    marker: u64,
}

thread_local! { static CHECK: RefCell<Check> = RefCell::default(); }

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("rplayer-check-{}", std::process::id()))
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/p0-01")
}

fn check(state: &mut State, seconds: f64, tx: &mut Tx) -> bool {
    let changed = splayer::poll(state, seconds, tx);
    let Some(s) = state else { return changed };
    CHECK.with_borrow_mut(|test| {
        let elapsed = test
            .since
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis();
        let now = (seconds * 1000.0) as u64;
        let media = s.audio.media_ms();
        let position = s.audio.position(now);
        let phase = s.audio.state.clone();
        let landed = !s.audio.seeking();
        if elapsed > 8000 {
            eprintln!(
                "超时 step={} {phase:?} media={media} clock={position} visible={}",
                test.step,
                tx.window_visible()
            );
            fs::remove_dir_all(directory()).unwrap();
            std::process::exit(1);
        }
        if phase == PlayerState::Playing && landed && tx.window_visible() {
            test.offsets.push(media.abs_diff(position));
            // 样本每秒有一个音频标记，对照跨过边界的首帧媒体读数。
            let marker = position / 1000 * 1000;
            if marker != test.marker && matches!(marker, 1000 | 5000) {
                println!(
                    "marker={marker} media={media} clock={position} line={:?}",
                    s.line
                );
                test.marker = marker;
            }
        }
        let visible = tx.window_visible();
        // 隐藏时只设超时保护，确认音频后端能自行唤醒并推进队列。
        tx.wake_after(if test.step == 10 {
            Duration::from_secs(5)
        } else {
            Duration::from_millis(40)
        });
        if test.step == 0 && !test.repaired && matches!(phase, PlayerState::Failed(_)) {
            println!("bad-file {phase:?}");
            fs::copy(fixture().join("low.wav"), directory().join("low.wav")).unwrap();
            test.repaired = true;
            s.press();
            return;
        }
        let window = test.window.as_ref().unwrap();
        match test.step {
            0 if test.repaired && phase == PlayerState::Playing && s.audio.duration_ms == 20000 => {
            }
            1 if media >= 1250 && phase == PlayerState::Playing => s.press(),
            2 if phase == PlayerState::Ready => test.paused = position,
            3 if elapsed >= 500 && position == test.paused => {
                s.audio.seek(6000);
                s.audio.seek(15000);
            }
            // 隐藏时视图保持冻结。损坏歌词用例单独核对媒体、已载入的时间轴与恢复播放。
            4 if test.lrc && landed && media == 15000 && position == 15000 => {
                assert_eq!(s.lyric_index_at(position), Some(3));
                s.press();
            }
            5 if test.lrc && phase == PlayerState::Playing && media >= 15300 => {
                assert_eq!(s.lyric_index_at(position), Some(3));
                println!("lrc-resumed media={media} clock={position} visible={visible}");
                fs::remove_dir_all(directory()).unwrap();
                tx.quit();
            }
            4 if landed && media == 15000 && position == 15000 && s.line == Some(3) => {
                s.audio.seek(4500);
            }
            5 if landed && position == 4500 && s.line == Some(0) => s.press(),
            6 if media >= 5200 && s.line == Some(1) => {
                if test.whole_app {
                    window.hide_app();
                } else {
                    window.hide();
                }
            }
            7 if !visible && elapsed >= 750 && media >= 5800 => {
                if test.whole_app {
                    window.unhide_app();
                }
                window.open();
            }
            8 if visible && position.abs_diff(media) < 50 => s.audio.seek(19100),
            9 if phase == PlayerState::Playing
                && s.current_track_id() == "high"
                && media >= 300 =>
            {
                assert_eq!(s.hub.queue.current_index(), Some(1));
                s.audio.seek(19000);
                window.hide();
            }
            10 if !visible && phase == PlayerState::Playing && s.current_track_id() == "low" => {
                assert!(elapsed < 4500, "后台切歌必须由媒体事件唤醒");
                assert_eq!(s.hub.queue.current_index(), Some(0));
                window.open();
            }
            11 if visible && phase == PlayerState::Playing && (300..2500).contains(&media) => {
                assert_eq!(s.pages.history.len(), 2);
                test.offsets.sort_unstable();
                println!(
                    "samples={} clock_p95_ms={}",
                    test.offsets.len(),
                    test.offsets[test.offsets.len() * 95 / 100]
                );
                fs::remove_dir_all(directory()).unwrap();
                tx.quit();
            }
            _ => return,
        }
        println!(
            "step={} {phase:?} media={media} clock={position} visible={visible} line={:?}",
            test.step, s.line
        );
        test.step += 1;
        test.since = Some(Instant::now());
    });
    changed
}

fn main() {
    let mut spec = splayer::app();
    assert!(
        fixture().join("low.wav").is_file(),
        "先运行 node scripts/generate_p0_samples.mjs"
    );
    fs::create_dir(directory()).unwrap();
    fs::write(directory().join("low.wav"), b"invalid wave").unwrap();
    for name in ["low.json", "low.png", "high.wav", "high.json", "high.png"] {
        fs::copy(fixture().join(name), directory().join(name))
            .expect("先运行 node scripts/generate_p0_samples.mjs");
    }
    if std::env::args().any(|arg| arg == "--lrc") {
        fs::write(directory().join("low.json"), b"invalid json").unwrap();
        fs::write(
            directory().join("low.lrc"),
            "[00:00.00]开头\n[00:05.00]第二句\n[00:10.00]第三句\n[00:15.00]<错误>尾句",
        )
        .unwrap();
    }
    spec.setup = Some(|state, wake| {
        let mut session = Session::open(directory().join("low.wav"), wake);
        session.muted = std::env::args().any(|arg| arg == "--muted");
        if std::env::args().any(|arg| arg == "--lrc") {
            session.volume = 0.001;
        }
        *state = Some(session);
    });
    spec.poll = Some(check);
    let app = rune::App::new(spec);
    CHECK.with_borrow_mut(|test| {
        test.window = Some(app.handle());
        test.lrc = std::env::args().any(|arg| arg == "--lrc");
        test.whole_app = std::env::args().any(|arg| arg == "--hide-app");
    });
    app.run();
}
