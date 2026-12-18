use tauri::menu::MenuItem;

pub struct TrayState {
    pub title_item: MenuItem<tauri::Wry>,
    pub like_item: MenuItem<tauri::Wry>,
    pub play_pause_item: MenuItem<tauri::Wry>,
}

#[tauri::command]
pub fn update_tray_state(
    state: tauri::State<TrayState>,
    title: String,
    playing: bool,
    liked: bool,
) -> Result<(), String> {
    let title_text = if title.trim().is_empty() {
        "SPlayer".to_string()
    } else {
        title
    };
    let _ = state.title_item.set_text(title_text);
    let _ = state.like_item.set_text(if liked { "已喜欢" } else { "喜欢" });
    let _ = state.play_pause_item.set_text(if playing { "暂停" } else { "播放" });
    Ok(())
}
