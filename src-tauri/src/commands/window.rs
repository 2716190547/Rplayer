use tauri::Emitter;

#[cfg(target_os = "macos")]
pub fn macos_hide_to_tray(app: &tauri::AppHandle, window: &tauri::Window) {
    let _ = app.emit("tray:sleep", true);
    let _ = window.hide();
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    let _ = app.set_dock_visibility(false);
    let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
    let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    ns_app.hide(None);
}

#[cfg(target_os = "macos")]
pub fn macos_restore_from_tray(app: &tauri::AppHandle, window: &tauri::Window) {
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    let _ = app.set_dock_visibility(true);
    let mtm = unsafe { objc2_foundation::MainThreadMarker::new_unchecked() };
    let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    ns_app.unhide(None);
    #[allow(deprecated)]
    ns_app.activateIgnoringOtherApps(true);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    let _ = app.emit("tray:sleep", false);
}

#[tauri::command]
pub fn window_minimize(app: tauri::AppHandle, window: tauri::Window) {
    #[cfg(target_os = "macos")]
    {
        macos_hide_to_tray(&app, &window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.minimize();
    }
}

#[tauri::command]
pub fn window_hide(app: tauri::AppHandle, window: tauri::Window) {
    #[cfg(target_os = "macos")]
    {
        macos_hide_to_tray(&app, &window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app.emit("tray:sleep", true);
        let _ = window.hide();
    }
}

#[tauri::command]
pub fn window_show(app: tauri::AppHandle, window: tauri::Window) {
    #[cfg(target_os = "macos")]
    {
        macos_restore_from_tray(&app, &window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit("tray:sleep", false);
    }
}

#[tauri::command]
pub fn window_toggle_devtools(window: tauri::WebviewWindow) {
    if window.is_devtools_open() {
        window.close_devtools();
    } else {
        window.open_devtools();
    }
}

#[tauri::command]
pub fn window_toggle_maximize(window: tauri::Window) {
    if let Ok(is_fullscreen) = window.is_fullscreen() {
        if is_fullscreen {
            let _ = window.set_fullscreen(false);
            let _ = window.maximize();
            return;
        }
    }
    if let Ok(is_max) = window.is_maximized() {
        if is_max {
            let _ = window.unmaximize();
        } else {
            let _ = window.maximize();
        }
    }
}

#[tauri::command]
pub fn window_close(window: tauri::Window) {
    let _ = window.close();
}

#[tauri::command]
pub fn window_is_maximized(window: tauri::Window) -> bool {
    window.is_maximized().unwrap_or(false)
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub fn window_toggle_desktop_lyric(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("desktop-lyric") {
        let _ = window.close();
        return Ok(false);
    }

    let _window = tauri::WebviewWindowBuilder::new(
        &app,
        "desktop-lyric",
        tauri::WebviewUrl::App("windows/desktop-lyric/index.html".into()),
    )
    .title("SPlayer Desktop Lyric")
    .inner_size(800.0, 120.0)
    .resizable(true)
    .transparent(true)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .build()
    .map_err(|e| e.to_string())?;

    Ok(true)
}

#[tauri::command]
pub fn window_is_desktop_lyric_open(app: tauri::AppHandle) -> bool {
    use tauri::Manager;
    app.get_webview_window("desktop-lyric").is_some()
}

