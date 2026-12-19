//! 桌面系统托盘、后台轻量模式图标与退出偏好持久化。
//! 托盘回调运行在主线程或系统线程，仅通过 `mpsc` + `Waker` 将控制指令投递回 `Session`，
//! 或通过 `AppHandle` 安全恢复/退出主窗口，避免直接触碰 UI 状态。

use rune::Waker;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayCommand {
    #[cfg(target_os = "windows")]
    TaskbarTheme(bool),
    ShowMain,
    TogglePlay,
    Next,
    Prev,
    ToggleLike,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraySnapshot {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub liked: bool,
    pub background_mode: bool,
    pub zh: bool,
}

#[derive(Default)]
struct WindowHooks {
    open_main: Option<Box<dyn Fn() + Send + Sync>>,
    quit_now: Option<Box<dyn Fn() + Send + Sync>>,
}

static WINDOW_HOOKS: OnceLock<Mutex<WindowHooks>> = OnceLock::new();

/// 注册由 `main.rs` 注入的跨线程主窗口恢复与直接退出回调。
pub fn register_window_hooks(
    open_main: impl Fn() + Send + Sync + 'static,
    quit_now: impl Fn() + Send + Sync + 'static,
) {
    let slot = WINDOW_HOOKS.get_or_init(|| Mutex::new(WindowHooks::default()));
    if let Ok(mut guard) = slot.lock() {
        guard.open_main = Some(Box::new(open_main));
        guard.quit_now = Some(Box::new(quit_now));
    }
}

/// 唤醒并显示主窗口（关闭态会重建 GPU 表面并恢复同一 `Session`）。
pub fn request_open_main() {
    if let Some(slot) = WINDOW_HOOKS.get()
        && let Ok(guard) = slot.lock()
        && let Some(f) = &guard.open_main
    {
        f();
    }
}

/// 绕过关闭确认弹窗直接退出进程（供托盘菜单“彻底退出”使用）。
pub fn request_quit_now() {
    if let Some(slot) = WINDOW_HOOKS.get()
        && let Ok(guard) = slot.lock()
        && let Some(f) = &guard.quit_now
    {
        f();
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
mod imp {
    use super::*;
    use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
    use std::sync::mpsc::{self, Receiver, Sender};

    pub struct TrayController {
        tray: Tray,
        rx: Receiver<TrayCommand>,
        last: Option<TraySnapshot>,
    }

    impl TrayController {
        /// 在桌面主线程创建系统菜单栏托盘图标（macOS 使用 `template(true)` 自动适配深浅菜单栏）。
        pub fn start(wake: Waker) -> Option<Self> {
            let (tx, rx) = mpsc::channel();
            let icon = build_tray_icon();
            let spec = TraySpec::new("local.rplayer.desktop.tray", "", icon)
                .tooltip("Rplayer")
                .menu_on_primary_click(false)
                .menu(build_menu(&TraySnapshot {
                    title: "Rplayer".to_string(),
                    artist: String::new(),
                    playing: false,
                    liked: false,
                    background_mode: false,
                    zh: true,
                }));
            let tray = Tray::new(spec, move |event| {
                handle_event(event, &tx, &wake);
            })
            .ok()?;
            tray.set_accessibility_label("Rplayer");
            Some(Self {
                tray,
                rx,
                last: None,
            })
        }

        #[cfg(target_os = "windows")]
        pub fn update_taskbar_icon(&self, dark: bool) {
            if let Err(err) = self.tray.set_icon(color_tray_icon(Some(dark))) {
                eprintln!("更新任务栏图标失败: {err:?}");
            }
        }

        pub fn drain(&self) -> Vec<TrayCommand> {
            self.rx.try_iter().collect()
        }

        /// 仅在歌曲/播放状态/喜欢/后台状态变化时刷新原生托盘菜单与悬浮提示。
        pub fn sync(&mut self, snap: TraySnapshot) {
            if self.last.as_ref() == Some(&snap) {
                return;
            }
            let tooltip = if snap.artist.is_empty() {
                if snap.background_mode {
                    format!(
                        "{} · {}",
                        snap.title,
                        if snap.zh {
                            "后台轻量运行中"
                        } else {
                            "Background mode"
                        }
                    )
                } else {
                    snap.title.clone()
                }
            } else {
                let state_hint = match (snap.playing, snap.background_mode, snap.zh) {
                    (true, true, true) => " · 播放中（轻量后台）",
                    (false, true, true) => " · 已暂停（轻量后台）",
                    (true, false, true) => " · 播放中",
                    (false, false, true) => " · 已暂停",
                    (true, true, false) => " · Playing (Background)",
                    (false, true, false) => " · Paused (Background)",
                    (true, false, false) => " · Playing",
                    (false, false, false) => " · Paused",
                };
                format!("{} - {}{}", snap.title, snap.artist, state_hint)
            };
            self.tray.set_tooltip(tooltip);
            self.tray.set_menu(build_menu(&snap));
            self.last = Some(snap);
        }
    }

    fn handle_event(event: TrayEvent, tx: &Sender<TrayCommand>, wake: &Waker) {
        match event {
            #[cfg(target_os = "windows")]
            TrayEvent::ThemeChanged(dark) => {
                let _ = tx.send(TrayCommand::TaskbarTheme(dark));
                wake();
            }
            TrayEvent::Activate { .. } => {
                let _ = tx.send(TrayCommand::ShowMain);
                request_open_main();
                wake();
            }
            TrayEvent::MenuOpened => {
                wake();
            }
            TrayEvent::Menu(id) => match id.as_str() {
                "show" => {
                    let _ = tx.send(TrayCommand::ShowMain);
                    request_open_main();
                    wake();
                }
                "play" => {
                    let _ = tx.send(TrayCommand::TogglePlay);
                    wake();
                }
                "next" => {
                    let _ = tx.send(TrayCommand::Next);
                    wake();
                }
                "prev" => {
                    let _ = tx.send(TrayCommand::Prev);
                    wake();
                }
                "like" => {
                    let _ = tx.send(TrayCommand::ToggleLike);
                    wake();
                }
                "quit" => {
                    let _ = tx.send(TrayCommand::Quit);
                    request_quit_now();
                    wake();
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn build_menu(snap: &TraySnapshot) -> Vec<TrayItem> {
        let now_playing = if snap.artist.is_empty() {
            snap.title.clone()
        } else {
            format!("{} — {}", snap.title, snap.artist)
        };
        let status_label = if snap.background_mode {
            if snap.zh {
                "后台轻量模式运行中"
            } else {
                "Running in lightweight mode"
            }
        } else if snap.playing {
            if snap.zh {
                "正在播放"
            } else {
                "Now playing"
            }
        } else if snap.zh {
            "已暂停"
        } else {
            "Paused"
        };
        let show_label = if snap.background_mode {
            if snap.zh {
                "恢复主窗口"
            } else {
                "Restore Rplayer"
            }
        } else if snap.zh {
            "显示主窗口"
        } else {
            "Show Rplayer"
        };
        let play_label = match (snap.playing, snap.zh) {
            (true, true) => "暂停",
            (false, true) => "播放",
            (true, false) => "Pause",
            (false, false) => "Play",
        };
        let like_label = match (snap.liked, snap.zh) {
            (true, true) => "取消喜欢",
            (false, true) => "喜欢当前曲目",
            (true, false) => "Remove from Liked",
            (false, false) => "Like track",
        };
        vec![
            TrayItem::Action {
                id: "track".to_string(),
                label: now_playing,
                enabled: false,
            },
            TrayItem::Action {
                id: "status".to_string(),
                label: status_label.to_string(),
                enabled: false,
            },
            TrayItem::Separator,
            TrayItem::Action {
                id: "show".to_string(),
                label: show_label.to_string(),
                enabled: true,
            },
            TrayItem::Separator,
            TrayItem::Action {
                id: "play".to_string(),
                label: play_label.to_string(),
                enabled: true,
            },
            TrayItem::Action {
                id: "prev".to_string(),
                label: if snap.zh { "上一首" } else { "Previous" }.to_string(),
                enabled: true,
            },
            TrayItem::Action {
                id: "next".to_string(),
                label: if snap.zh { "下一首" } else { "Next" }.to_string(),
                enabled: true,
            },
            TrayItem::Check {
                id: "like".to_string(),
                label: like_label.to_string(),
                enabled: true,
                checked: snap.liked,
            },
            TrayItem::Separator,
            TrayItem::Action {
                id: "quit".to_string(),
                label: if snap.zh {
                    "彻底退出 Rplayer"
                } else {
                    "Quit Rplayer"
                }
                .to_string(),
                enabled: true,
            },
        ]
    }

    #[cfg(target_os = "macos")]
    fn build_tray_icon() -> TrayIcon {
        let normal = include_bytes!("../../../packaging/macos/tray-16.png");
        let retina = include_bytes!("../../../packaging/macos/tray-32.png");
        TrayIcon::from_png(normal)
            .expect("菜单栏 1× 图标无效")
            .with_representation(TrayIcon::from_png(retina).expect("菜单栏 2× 图标无效"))
            .point_size(16.0, 16.0)
            .template(true)
    }

    // 未获知任务栏实际底色时保留暖纸底板，不用应用主题推测系统栏外观。
    #[cfg(not(target_os = "macos"))]
    fn build_tray_icon() -> TrayIcon {
        color_tray_icon(rune::tray::taskbar_dark())
    }

    #[cfg(any(test, not(target_os = "macos")))]
    fn color_tray_icon(dark: Option<bool>) -> TrayIcon {
        macro_rules! frames {
            ($mode:literal) => {
                [
                    include_bytes!(concat!("../../../packaging/tray/", $mode, "-16.png"))
                        .as_slice(),
                    include_bytes!(concat!("../../../packaging/tray/", $mode, "-20.png"))
                        .as_slice(),
                    include_bytes!(concat!("../../../packaging/tray/", $mode, "-24.png"))
                        .as_slice(),
                    include_bytes!(concat!("../../../packaging/tray/", $mode, "-32.png"))
                        .as_slice(),
                ]
            };
        }
        let frames = match dark {
            Some(true) => frames!("dark"),
            Some(false) => frames!("light"),
            None => frames!("paper"),
        };
        frames
            .into_iter()
            .map(|bytes| TrayIcon::from_png(bytes).expect("托盘图标无效"))
            .reduce(TrayIcon::with_representation)
            .unwrap()
            .template(false)
    }

    #[test]
    fn color_tray_respects_panel_appearance_and_unknown_fallback() {
        for (dark, ink) in [
            (None, [35, 35, 33]),
            (Some(false), [35, 35, 33]),
            (Some(true), [240, 237, 230]),
        ] {
            let icon = color_tray_icon(dark);
            assert!(!icon.template);
            assert_eq!(icon.bitmap_count(), 4);
            for (bitmap, size) in icon.bitmaps().zip([16, 20, 24, 32]) {
                assert_eq!((bitmap.width, bitmap.height), (size, size));
                let pixels = bitmap.rgba.as_chunks::<4>().0;
                assert!(pixels.iter().any(|p| p[..3] == ink && p[3] == 255));
                assert_eq!(pixels.contains(&[244, 242, 237, 255]), dark.is_none());
            }
        }
    }

    #[test]
    fn tray_click_and_menu_send_one_command_each() {
        let (tx, rx) = mpsc::channel();
        let wake: Waker = std::sync::Arc::new(|| {});
        handle_event(TrayEvent::MenuOpened, &tx, &wake);
        assert!(rx.try_recv().is_err());
        handle_event(TrayEvent::Activate { token: None }, &tx, &wake);
        assert_eq!(rx.try_recv().unwrap(), TrayCommand::ShowMain);
        for (id, expected) in [
            ("show", TrayCommand::ShowMain),
            ("play", TrayCommand::TogglePlay),
            ("prev", TrayCommand::Prev),
            ("next", TrayCommand::Next),
            ("like", TrayCommand::ToggleLike),
            ("quit", TrayCommand::Quit),
        ] {
            handle_event(TrayEvent::Menu(id.into()), &tx, &wake);
            assert_eq!(rx.try_recv().unwrap(), expected);
            assert!(rx.try_recv().is_err());
        }
    }

    #[cfg(all(test, target_os = "macos"))]
    #[test]
    fn tray_has_two_black_template_scales() {
        let icon = build_tray_icon();
        assert!(icon.template);
        assert_eq!(icon.point_size.unwrap().as_f64(), (16.0, 16.0));
        assert_eq!(icon.bitmap_count(), 2);
        for (bitmap, size) in icon.bitmaps().zip([16, 32]) {
            assert_eq!((bitmap.width, bitmap.height), (size, size));
            let (pixels, rest) = bitmap.rgba.as_chunks::<4>();
            assert!(rest.is_empty());
            assert!(pixels.iter().all(|p| p[..3] == [0; 3]));
            assert!(pixels.iter().any(|p| p[3] == 255));
            assert_eq!(bitmap.rgba[3], 0);
        }
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
mod imp {
    use super::*;

    pub struct TrayController;

    impl TrayController {
        pub fn start(_wake: Waker) -> Option<Self> {
            None
        }

        pub fn drain(&self) -> Vec<TrayCommand> {
            Vec::new()
        }

        pub fn sync(&mut self, _snap: TraySnapshot) {}
    }
}

pub use imp::TrayController;
