#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "ios")]
fn configure_playback() {
    use rune_objc::{NSString, av_foundation::*};
    // 两个符号都是 AVFoundation 提供的进程级 NSString 常量，包装时各自增加一次引用。
    let (Some(category), Some(mode)) = (unsafe {
        (
            NSString::retain_ptr(AVAudioSessionCategoryPlayback),
            NSString::retain_ptr(AVAudioSessionModeDefault),
        )
    }) else {
        eprintln!("无法读取 iOS 音频会话常量");
        return;
    };
    // 启动时只设置类别，由 AVPlayer 在用户实际播放时激活会话。
    if AVAudioSession::shared_instance()
        .set_category_mode_options(&category, &mode, AVAudioSessionCategoryOptions::empty())
        .is_err()
    {
        eprintln!("无法设置 iOS 播放会话，锁屏播放可能中断");
    }
}

fn main() {
    #[cfg(target_os = "ios")]
    configure_playback();
    #[cfg(target_os = "macos")]
    {
        let app = rune::App::new(splayer::app())
            .titlebar(rune::Titlebar::new(50.0))
            .chrome(rune::Chrome {
                full_size_content: true,
                // 红绿灯在 80px 折叠侧栏内水平居中，并收紧垂直留白以避免把侧栏首项推得过低。
                traffic_lights: Some((13.0, 15.0)),
                drag_regions: true,
            })
            .keep_running()
            .release_gpu_when_closed()
            .release_gpu_when_minimized(std::time::Duration::from_secs(30))
            .on_close_request(splayer::on_close_request)
            .on_quit_request_with_reason(splayer::on_quit_request)
            .on_reopen(splayer::on_reopen)
            .on_visibility(splayer::on_visibility)
            .on_quit(splayer::on_quit);
        splayer::set_app_handle(app.handle());
        app.run();
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        // 保留宿主默认关窗行为，以免无托盘的桌面环境无法恢复窗口。
        let app = rune::App::new(splayer::app());
        #[cfg(target_os = "windows")]
        let app = {
            // rune-update 将 EXE 的主图标组写入资源 1，窗口和任务栏复用这组图标。
            rune::set_app_icon_resource(1);
            app.titlebar(rune::Titlebar::new(50.0))
        };
        splayer::set_app_handle(app.handle());
        app.run();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        rune::run(splayer::app());
    }
}
