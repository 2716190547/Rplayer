use tauri::Manager;
use tauri_plugin_dialog::DialogExt;
use sha2::{Digest, Sha256};
use crate::db;
use crate::scanner;
use crate::tag_editor;

#[tauri::command]
pub fn library_read_tags(path: String) -> Result<tag_editor::TrackTags, String> {
    tag_editor::read_tags(&path)
}

#[tauri::command]
pub fn library_write_tags(
    app: tauri::AppHandle,
    edits: Vec<tag_editor::TagEditRequest>,
) -> Result<Vec<tag_editor::TagWriteOutcome>, String> {
    let app_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let covers_dir = app_data_dir.join("covers");
    let mut outcomes = Vec::new();
    let state = app.state::<db::DbState>();

    for edit in edits {
        match tag_editor::write_single_tag(&edit, &covers_dir) {
            Ok(_) => {
                let path_str = edit.path.clone();
                let path_buf = std::path::PathBuf::from(&path_str);
                let metadata = std::fs::metadata(&path_buf).ok();
                let file_size = metadata.as_ref().map(|m| m.len() as u64);
                let mtime = metadata
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64);
                let ctime = mtime;

                let mut hasher = Sha256::new();
                hasher.update(path_str.as_bytes());
                let id = hex::encode(hasher.finalize())[..16].to_string();

                let (track_meta, duration, quality, cover_opt) =
                    scanner::parse_audio_file(&path_buf, &id, &covers_dir);

                let updated_track = db::Track {
                    id,
                    source: "local".to_string(),
                    path: Some(path_str.clone()),
                    cue_path: None,
                    cue_audio_path: None,
                    cue_start_ms: None,
                    cue_end_ms: None,
                    title: track_meta.title.unwrap_or_else(|| {
                        path_buf
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Unknown")
                            .to_string()
                    }),
                    track: track_meta.track,
                    artists: track_meta.artists,
                    album: track_meta.album,
                    duration,
                    cover: cover_opt,
                    file_size,
                    mtime,
                    ctime,
                    quality,
                };

                let mut conn = state.conn.lock().map_err(|e| e.to_string())?;
                let _ = db::upsert_tracks(&mut conn, &[updated_track.clone()]);
                outcomes.push(tag_editor::TagWriteOutcome {
                    path: edit.path,
                    success: true,
                    error: None,
                    track: Some(updated_track),
                });
            }
            Err(err) => {
                outcomes.push(tag_editor::TagWriteOutcome {
                    path: edit.path,
                    success: false,
                    error: Some(err),
                    track: None,
                });
            }
        }
    }
    Ok(outcomes)
}

#[tauri::command]
pub async fn library_pick_cover_image(app: tauri::AppHandle) -> Result<Option<serde_json::Value>, String> {
    let file = app.dialog().file().add_filter("Images", &["jpg", "jpeg", "png", "webp"]).blocking_pick_file();
    if let Some(f) = file {
        let path_str = f.as_path().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| f.to_string());
        if let Ok(bytes) = std::fs::read(&path_str) {
            let ext = std::path::Path::new(&path_str).extension().and_then(|s| s.to_str()).unwrap_or("jpg");
            let mime = if ext == "png" { "image/png" } else { "image/jpeg" };
            let b64 = format!("data:{};base64,{}", mime, data_encoding::BASE64.encode(&bytes));
            return Ok(Some(serde_json::json!({
                "path": path_str,
                "dataUrl": b64,
            })));
        }
    }
    Ok(None)
}
