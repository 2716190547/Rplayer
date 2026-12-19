use std::path::Path;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use lofty::picture::{Picture, PictureType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub lyrics: Option<String>,
    pub has_cover: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEditRequest {
    pub path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub lyrics: Option<String>,
    pub cover_path: Option<String>,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagWriteOutcome {
    pub path: String,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<super::db::Track>,
}

pub fn read_tags(file_path: &str) -> Result<TrackTags, String> {
    let path = Path::new(file_path);
    if !path.exists() {
        return Err(format!("File does not exist: {}", file_path));
    }

    let tagged_file = Probe::open(path)
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())?;

    let tag = tagged_file.primary_tag().or_else(|| tagged_file.first_tag());

    if let Some(t) = tag {
        let has_cover = !t.pictures().is_empty();
        let album_artist = t.get_string(&ItemKey::AlbumArtist).map(|s| s.to_string());
        let lyrics = t.get_string(&ItemKey::Lyrics).map(|s| s.to_string());

        Ok(TrackTags {
            title: t.title().as_deref().map(|s| s.to_string()),
            artist: t.artist().as_deref().map(|s| s.to_string()),
            album: t.album().as_deref().map(|s| s.to_string()),
            album_artist,
            year: t.year(),
            genre: t.genre().as_deref().map(|s| s.to_string()),
            track_number: t.track(),
            disc_number: t.disk(),
            lyrics,
            has_cover,
        })
    } else {
        Ok(TrackTags {
            title: None,
            artist: None,
            album: None,
            album_artist: None,
            year: None,
            genre: None,
            track_number: None,
            disc_number: None,
            lyrics: None,
            has_cover: false,
        })
    }
}

pub fn write_single_tag(
    edit: &TagEditRequest,
    _covers_dir: &Path,
) -> Result<(), String> {
    let path = Path::new(&edit.path);
    if !path.exists() {
        return Err("File not found".to_string());
    }

    let mut tagged_file = Probe::open(path)
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())?;

    let tag_type = tagged_file.primary_tag_type();
    let tag = match tagged_file.tag_mut(tag_type) {
        Some(t) => t,
        None => {
            tagged_file.insert_tag(Tag::new(tag_type));
            tagged_file.tag_mut(tag_type).unwrap()
        }
    };

    if let Some(title) = &edit.title {
        if title.is_empty() {
            tag.remove_title();
        } else {
            tag.set_title(title.clone());
        }
    }

    if let Some(artist) = &edit.artist {
        if artist.is_empty() {
            tag.remove_artist();
        } else {
            tag.set_artist(artist.clone());
        }
    }

    if let Some(album) = &edit.album {
        if album.is_empty() {
            tag.remove_album();
        } else {
            tag.set_album(album.clone());
        }
    }

    if let Some(year) = edit.year {
        if year == 0 {
            tag.remove_year();
        } else {
            tag.set_year(year);
        }
    }

    if let Some(genre) = &edit.genre {
        if genre.is_empty() {
            tag.remove_genre();
        } else {
            tag.set_genre(genre.clone());
        }
    }

    if let Some(track_no) = edit.track_number {
        if track_no == 0 {
            tag.remove_track();
        } else {
            tag.set_track(track_no);
        }
    }

    if let Some(disc_no) = edit.disc_number {
        if disc_no == 0 {
            tag.remove_disk();
        } else {
            tag.set_disk(disc_no);
        }
    }

    if let Some(album_artist) = &edit.album_artist {
        if album_artist.is_empty() {
            tag.remove_key(&ItemKey::AlbumArtist);
        } else {
            tag.insert_text(ItemKey::AlbumArtist, album_artist.clone());
        }
    }

    if let Some(lyrics) = &edit.lyrics {
        if lyrics.is_empty() {
            tag.remove_key(&ItemKey::Lyrics);
        } else {
            tag.insert_text(ItemKey::Lyrics, lyrics.clone());
        }
    }

    // Process new cover image if provided
    if let Some(cover_path_str) = &edit.cover_path {
        let cp = Path::new(cover_path_str);
        if cp.exists()
            && let Ok(cover_bytes) = std::fs::read(cp) {
                let pic = Picture::new_unchecked(
                    PictureType::CoverFront,
                    None,
                    None,
                    cover_bytes,
                );
                tag.remove_picture_type(PictureType::CoverFront);
                tag.push_picture(pic);
            }
    }

    tag.save_to_path(path, lofty::config::WriteOptions::default()).map_err(|e| e.to_string())?;
    Ok(())
}

/// 写入标签后立即刷新曲库记录，保持 Track ID 与增量扫描的毫秒时间戳一致
pub fn write_tags_and_refresh(
    conn: &mut rusqlite::Connection,
    edits: &[TagEditRequest],
    covers_dir: &Path,
) -> Vec<TagWriteOutcome> {
    let mut outcomes = Vec::with_capacity(edits.len());

    for edit in edits {
        match write_single_tag(edit, covers_dir) {
            Ok(()) => {
                let path_str = edit.path.clone();
                let path_buf = std::path::PathBuf::from(&path_str);
                let metadata = std::fs::metadata(&path_buf).ok();
                let file_size = metadata.as_ref().map(|m| m.len());
                let mtime = metadata
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64);
                let ctime = metadata
                    .as_ref()
                    .and_then(|m| m.created().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64);

                let id = crate::scanner::track_id_for_path(&path_str);
                let (track_meta, duration, quality, cover_opt) =
                    crate::scanner::parse_audio_file(&path_buf, &id, covers_dir);

                let updated_track = crate::db::Track {
                    id,
                    source: "local".to_string(),
                    path: Some(path_str),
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

                let _ = crate::db::upsert_tracks(conn, std::slice::from_ref(&updated_track));
                outcomes.push(TagWriteOutcome {
                    path: edit.path.clone(),
                    success: true,
                    error: None,
                    track: Some(updated_track),
                });
            }
            Err(err) => {
                outcomes.push(TagWriteOutcome {
                    path: edit.path.clone(),
                    success: false,
                    error: Some(err),
                    track: None,
                });
            }
        }
    }

    outcomes
}
