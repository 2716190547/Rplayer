use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub struct HotkeyState {
    pub bindings: Mutex<HashMap<String, String>>,
    pub enabled: Mutex<bool>,
}

pub fn normalize_accelerator(accel: &str) -> String {
    accel
        .replace("CommandOrControl", if cfg!(target_os = "macos") { "Super" } else { "Ctrl" })
        .replace("CmdOrCtrl", if cfg!(target_os = "macos") { "Super" } else { "Ctrl" })
        .replace("Command", "Super")
        .replace("Control", "Ctrl")
}

#[tauri::command]
pub fn hotkey_register(app: tauri::AppHandle, id: String, accelerator: String) -> Result<bool, String> {
    let normalized = normalize_accelerator(&accelerator);
    let shortcut = match Shortcut::from_str(&normalized) {
        Ok(s) => s,
        Err(e) => return Err(format!("Invalid accelerator [{}]: {}", accelerator, e)),
    };

    let state = app.state::<HotkeyState>();
    let shortcut_key = shortcut.to_string().to_lowercase();
    let _ = app.global_shortcut().unregister(shortcut);

    match app.global_shortcut().register(shortcut) {
        Ok(_) => {
            let mut bindings = state.bindings.lock().unwrap();
            bindings.insert(shortcut_key, id);
            Ok(true)
        }
        Err(e) => Err(format!("Failed to register shortcut [{}]: {}", accelerator, e)),
    }
}

#[tauri::command]
pub fn hotkey_unregister(app: tauri::AppHandle, accelerator: String) -> Result<bool, String> {
    let normalized = normalize_accelerator(&accelerator);
    if let Ok(shortcut) = Shortcut::from_str(&normalized) {
        let shortcut_key = shortcut.to_string().to_lowercase();
        let state = app.state::<HotkeyState>();
        let mut bindings = state.bindings.lock().unwrap();
        bindings.remove(&shortcut_key);
        let _ = app.global_shortcut().unregister(shortcut);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub fn hotkey_unregister_all(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<HotkeyState>();
    let mut bindings = state.bindings.lock().unwrap();
    bindings.clear();
    app.global_shortcut().unregister_all().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hotkey_set_global_enabled(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let state = app.state::<HotkeyState>();
    let mut en = state.enabled.lock().unwrap();
    *en = enabled;
    Ok(())
}
