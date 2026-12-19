//! macOS Metal 冷启动采样。每轮独立进程，收到第一帧实际呈现通知后退出。
use std::{process::Command, time::SystemTime};

fn main() {
    if std::env::var_os("RPLAYER_START").is_none() {
        for _ in 0..10 {
            let status = Command::new(std::env::current_exe().unwrap())
                .env("RPLAYER_START", epoch_ms().to_string())
                .status()
                .unwrap();
            assert!(status.success());
        }
        return;
    }
    let start: u128 = std::env::var("RPLAYER_START").unwrap().parse().unwrap();
    let app = rune::App::new(splayer::app());
    let handle = app.handle();
    let mut done = false;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(10));
        eprintln!("等待 Metal 呈现超时");
        std::process::exit(1);
    });
    app.on_frame_presented(move |frame| {
        if !done && frame.presented_at().is_some() {
            done = true;
            println!("{} ms", epoch_ms().saturating_sub(start));
            handle.quit();
        }
    })
    .run();
}

fn epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_millis()
}
