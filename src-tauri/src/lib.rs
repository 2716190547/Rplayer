pub mod unm;
pub mod zh;
pub mod db;
pub mod cue;
pub mod scanner;
pub mod tag_editor;
pub mod proxy;
pub mod tray_icon_data;
pub mod commands;

use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_global_shortcut::ShortcutState;

use commands::*;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "macos")]
                {
                    macos_restore_from_tray(app, &window.as_ref().window());
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let state = app.state::<HotkeyState>();
                        if let Ok(en) = state.enabled.lock() {
                            if !*en {
                                return;
                            }
                        }
                        let shortcut_key = shortcut.to_string().to_lowercase();
                        let target_action = {
                            let bindings = state.bindings.lock().unwrap();
                            bindings.get(&shortcut_key).cloned()
                        };
                        if let Some(action_id) = target_action {
                            let _ = app.emit("hotkey:trigger", action_id);
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            hotkey_register,
            hotkey_unregister,
            hotkey_unregister_all,
            hotkey_set_global_enabled,
            resolve_unm_source,
            get_app_version,
            fetch_netease_api,
            window_minimize,
            window_hide,
            window_show,
            window_toggle_devtools,
            window_toggle_maximize,
            window_close,
            window_is_maximized,
            update_tray_state,
            library_scan,
            library_cancel_scan,
            library_is_scanning,
            library_get_tracks,
            library_get_albums,
            library_get_artists,
            library_get_album_tracks,
            library_get_artist_tracks,
            library_get_tracks_by_ids,
            library_search_tracks,
            library_get_track_count,
            library_get_random_tracks,
            library_get_scan_dirs,
            library_add_scan_dir,
            library_remove_scan_dir,
            library_delete_tracks,
            library_read_tags,
            library_write_tags,
            library_pick_cover_image,
            window_toggle_desktop_lyric,
            window_is_desktop_lyric_open
        ])
        .setup(|app| {
            app.manage(HotkeyState {
                bindings: Mutex::new(HashMap::new()),
                enabled: Mutex::new(true),
            });

            // 初始化本地曲库 SQLite 数据库
            let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
            let db_path = app_data_dir.join("library.db");
            let conn = db::init_database(&db_path)?;
            app.manage(db::DbState {
                conn: Mutex::new(conn),
            });

            #[cfg(target_os = "macos")]
            if let Some(main_win) = app.get_webview_window("main") {
                if let Ok(ns_ptr) = main_win.ns_window() {
                    let ns_win: &objc2_app_kit::NSWindow = unsafe { &*ns_ptr.cast() };
                    ns_win.setOpaque(false);
                    ns_win.setBackgroundColor(Some(&objc2_app_kit::NSColor::clearColor()));
                    if let Some(content_view) = ns_win.contentView() {
                        content_view.setWantsLayer(true);
                    }
                    ns_win.invalidateShadow();
                }
            }

            // 启动内置本地音频流代理（为 VIP 歌曲防盗链与 DASH 音频提供本地极速免跨域通道）
            let _ = tauri::async_runtime::block_on(async {
                proxy::start_audio_proxy().await
            });

            // 构造系统托盘菜单
            let title_i = MenuItem::with_id(app, "title", "SPlayer", true, None::<&str>)?;
            let like_i = MenuItem::with_id(app, "toggle_like", "喜欢", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let prev_i = MenuItem::with_id(app, "prev", "上一首", true, None::<&str>)?;
            let play_pause_i = MenuItem::with_id(app, "play_pause", "播放", true, None::<&str>)?;
            let next_i = MenuItem::with_id(app, "next", "下一首", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let show_i = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "退出播放器", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &title_i,
                    &like_i,
                    &sep1,
                    &prev_i,
                    &play_pause_i,
                    &next_i,
                    &sep2,
                    &show_i,
                    &quit_i,
                ],
            )?;

            app.manage(TrayState {
                title_item: title_i.clone(),
                like_item: like_i.clone(),
                play_pause_item: play_pause_i.clone(),
            });

            let tray_builder = {
                #[cfg(target_os = "macos")]
                {
                    let template_icon = tauri::image::Image::new(
                        tray_icon_data::TRAY_TEMPLATE_RGBA,
                        tray_icon_data::TRAY_TEMPLATE_W,
                        tray_icon_data::TRAY_TEMPLATE_H,
                    );
                    TrayIconBuilder::new()
                        .icon(template_icon)
                        .icon_as_template(true)
                }
                #[cfg(not(target_os = "macos"))]
                {
                    if let Some(icon) = app.default_window_icon() {
                        TrayIconBuilder::new().icon(icon.clone())
                    } else {
                        TrayIconBuilder::new()
                    }
                }
            };

            let _ = tray_builder
                .tooltip("SPlayer")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    match event.id.as_ref() {
                        "title" | "show" => {
                            if let Some(window) = app.get_webview_window("main") {
                                #[cfg(target_os = "macos")]
                                {
                                    macos_restore_from_tray(app, &window.as_ref().window());
                                }
                                #[cfg(not(target_os = "macos"))]
                                {
                                    let _ = window.show();
                                    let _ = window.unminimize();
                                    let _ = window.set_focus();
                                }
                            }
                        }
                        "toggle_like" => {
                            let _ = app.emit("player:event", serde_json::json!({ "type": "toggleLike" }));
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.api?.player?.dispatch?.('toggleLike')");
                            }
                        }
                        "prev" => {
                            let _ = app.emit("player:event", serde_json::json!({ "type": "prev" }));
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.api?.player?.dispatch?.('prev')");
                            }
                        }
                        "play_pause" => {
                            let _ = app.emit("player:event", serde_json::json!({ "type": "togglePlay" }));
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.api?.player?.dispatch?.('togglePlay')");
                            }
                        }
                        "next" => {
                            let _ = app.emit("player:event", serde_json::json!({ "type": "next" }));
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.api?.player?.dispatch?.('next')");
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                #[cfg(target_os = "macos")]
                                {
                                    macos_hide_to_tray(app, &window.as_ref().window());
                                }
                                #[cfg(not(target_os = "macos"))]
                                {
                                    let _ = app.emit("tray:sleep", true);
                                    let _ = window.hide();
                                }
                            } else {
                                #[cfg(target_os = "macos")]
                                {
                                    macos_restore_from_tray(app, &window.as_ref().window());
                                }
                                #[cfg(not(target_os = "macos"))]
                                {
                                    let _ = window.show();
                                    let _ = window.unminimize();
                                    let _ = window.set_focus();
                                    let _ = app.emit("tray:sleep", false);
                                }
                            }
                        }
                    }
                })
                .build(app);

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    #[cfg(target_os = "macos")]
                    {
                        api.prevent_close();
                        macos_hide_to_tray(window.app_handle(), window);
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running SPlayer-Tauri application");
}
