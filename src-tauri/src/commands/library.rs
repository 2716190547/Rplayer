use tauri::Manager;
use tauri_plugin_dialog::DialogExt;
use crate::db;
use crate::scanner;

#[tauri::command]
pub async fn library_scan(app: tauri::AppHandle, incremental: Option<bool>) -> Result<(), String> {
    let db_state = app.state::<db::DbState>();
    let dirs = {
        let conn = db_state.conn.lock().map_err(|e| e.to_string())?;
        db::get_scan_dirs(&conn)?
    };
    if dirs.is_empty() {
        return Err("SCAN_NO_DIRS".to_string());
    }
    let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let covers_dir = app_data_dir.join("covers");
    scanner::run_scan(app, dirs, incremental.unwrap_or(true), covers_dir).await
}

#[tauri::command]
pub fn library_cancel_scan() {
    scanner::cancel_scan();
}

#[tauri::command]
pub fn library_is_scanning() -> bool {
    scanner::is_scanning()
}

#[tauri::command]
pub fn library_get_tracks(state: tauri::State<'_, db::DbState>) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_tracks(&conn)
}

#[tauri::command]
pub fn library_get_albums(state: tauri::State<'_, db::DbState>) -> Result<Vec<db::AlbumSummary>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_albums(&conn)
}

#[tauri::command]
pub fn library_get_artists(state: tauri::State<'_, db::DbState>) -> Result<Vec<db::ArtistSummary>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_artists(&conn)
}

#[tauri::command]
pub fn library_get_album_tracks(
    state: tauri::State<'_, db::DbState>,
    album_name: String,
) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_album_tracks(&conn, &album_name)
}

#[tauri::command]
pub fn library_get_artist_tracks(
    state: tauri::State<'_, db::DbState>,
    artist_name: String,
) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_artist_tracks(&conn, &artist_name)
}

#[tauri::command]
pub fn library_get_tracks_by_ids(
    state: tauri::State<'_, db::DbState>,
    ids: Vec<String>,
) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_tracks_by_ids(&conn, &ids)
}

#[tauri::command]
pub fn library_search_tracks(
    state: tauri::State<'_, db::DbState>,
    query: String,
) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::search_tracks(&conn, &query)
}

#[tauri::command]
pub fn library_get_track_count(state: tauri::State<'_, db::DbState>) -> Result<usize, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_track_count(&conn)
}

#[tauri::command]
pub fn library_get_random_tracks(
    state: tauri::State<'_, db::DbState>,
    limit: usize,
) -> Result<Vec<db::Track>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_random_tracks(&conn, limit)
}

#[tauri::command]
pub fn library_get_scan_dirs(state: tauri::State<'_, db::DbState>) -> Result<Vec<String>, String> {
    let conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::get_scan_dirs(&conn)
}

#[tauri::command]
pub async fn library_add_scan_dir(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let folder = app.dialog().file().blocking_pick_folder();
    if let Some(f) = folder {
        let dir_str = f.as_path().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| f.to_string());
        let state = app.state::<db::DbState>();
        let conn = state.conn.lock().map_err(|e| e.to_string())?;
        db::add_scan_dir(&conn, &dir_str)?;
        Ok(Some(dir_str))
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub fn library_remove_scan_dir(state: tauri::State<'_, db::DbState>, dir: String) -> Result<(), String> {
    let mut conn = state.conn.lock().map_err(|e| e.to_string())?;
    db::remove_scan_dir(&mut conn, &dir)
}

#[tauri::command]
pub fn library_delete_tracks(
    state: tauri::State<'_, db::DbState>,
    paths: Vec<String>,
) -> Result<serde_json::Value, String> {
    let mut conn = state.conn.lock().map_err(|e| e.to_string())?;
    for p in &paths {
        let path = std::path::Path::new(p);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
    }
    let (deleted, failed) = db::delete_tracks_by_paths(&mut conn, &paths)?;
    Ok(serde_json::json!({ "deleted": deleted, "failed": failed }))
}
