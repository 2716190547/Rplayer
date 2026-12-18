use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueTrackInfo {
    pub id: String,
    pub title: String,
    pub artists: Vec<super::db::ArtistItem>,
    pub album: Option<super::db::AlbumItem>,
    pub track: u32,
    pub path: String,
    pub cue_path: String,
    pub cue_audio_path: String,
    pub cue_start_ms: u64,
    pub cue_end_ms: Option<u64>,
    pub duration: u64,
}

#[derive(Debug, Clone)]
struct ParsedTrack {
    number: u32,
    title: Option<String>,
    performer: Option<String>,
    index01_ms: Option<u64>,
}

#[derive(Debug, Clone)]
struct ParsedFile {
    file_name: String,
    tracks: Vec<ParsedTrack>,
}

pub fn parse_cue_file(cue_path: &Path, content: &str, container_durations: &std::collections::HashMap<String, u64>) -> Vec<CueTrackInfo> {
    let mut album_title: Option<String> = None;
    let mut album_performer: Option<String> = None;
    let mut files: Vec<ParsedFile> = Vec::new();
    let mut current_file: Option<ParsedFile> = None;
    let mut current_track: Option<ParsedTrack> = None;

    let clean_content = content.trim_start_matches('\u{feff}');
    for line in clean_content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let command = match parts.next() {
            Some(c) => c.to_uppercase(),
            None => continue,
        };
        let value = parts.next().unwrap_or("").trim();

        match command.as_str() {
            "TITLE" => {
                let val = extract_quoted_or_word(value);
                if current_track.is_some() {
                    if let Some(t) = current_track.as_mut() {
                        t.title = Some(val);
                    }
                } else {
                    album_title = Some(val);
                }
            }
            "PERFORMER" => {
                let val = extract_quoted_or_word(value);
                if current_track.is_some() {
                    if let Some(t) = current_track.as_mut() {
                        t.performer = Some(val);
                    }
                } else {
                    album_performer = Some(val);
                }
            }
            "FILE" => {
                if let Some(mut prev_file) = current_file.take() {
                    if let Some(prev_track) = current_track.take() {
                        prev_file.tracks.push(prev_track);
                    }
                    files.push(prev_file);
                }
                let audio_name = extract_quoted_or_word(value);
                current_file = Some(ParsedFile {
                    file_name: audio_name,
                    tracks: Vec::new(),
                });
            }
            "TRACK" => {
                if let Some(prev_track) = current_track.take() {
                    if let Some(cf) = current_file.as_mut() {
                        cf.tracks.push(prev_track);
                    }
                }
                let num_str = value.split_whitespace().next().unwrap_or("0");
                let number: u32 = num_str.parse().unwrap_or(0);
                current_track = Some(ParsedTrack {
                    number,
                    title: None,
                    performer: None,
                    index01_ms: None,
                });
            }
            "INDEX" => {
                let mut index_parts = value.split_whitespace();
                let index_type = index_parts.next().unwrap_or("");
                let time_str = index_parts.next().unwrap_or("");
                if index_type == "01" {
                    if let Some(ms) = parse_time_to_ms(time_str) {
                        if let Some(t) = current_track.as_mut() {
                            t.index01_ms = Some(ms);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(mut last_file) = current_file {
        if let Some(last_track) = current_track {
            last_file.tracks.push(last_track);
        }
        files.push(last_file);
    }

    let cue_dir = cue_path.parent().unwrap_or_else(|| Path::new(""));
    let mut results = Vec::new();

    for file in files {
        let audio_path = resolve_cue_audio_path(cue_dir, &file.file_name);
        let audio_path_str = audio_path.to_string_lossy().to_string();
        let total_duration = container_durations
            .get(&audio_path_str.to_lowercase())
            .copied()
            .unwrap_or(0);

        let track_count = file.tracks.len();
        for (i, t) in file.tracks.iter().enumerate() {
            let start_ms = t.index01_ms.unwrap_or(0);
            let end_ms = if i + 1 < track_count {
                file.tracks[i + 1].index01_ms
            } else if total_duration > start_ms {
                Some(total_duration)
            } else {
                None
            };

            let duration = match end_ms {
                Some(end) if end > start_ms => end - start_ms,
                _ => 0,
            };

            let cue_path_str = cue_path.to_string_lossy().to_string();
            let virtual_path = format!("cue://{}#track={:02}", cue_path_str, t.number);
            
            let mut hasher = Sha256::new();
            hasher.update(virtual_path.as_bytes());
            let id = hex::encode(hasher.finalize())[..16].to_string();

            let artist_name = t
                .performer
                .clone()
                .or_else(|| album_performer.clone())
                .unwrap_or_else(|| "Unknown Artist".to_string());

            let album_name = album_title.clone().unwrap_or_default();

            results.push(CueTrackInfo {
                id,
                title: t.title.clone().unwrap_or_else(|| format!("Track {:02}", t.number)),
                artists: vec![super::db::ArtistItem {
                    id: None,
                    name: artist_name.clone(),
                    avatar: None,
                }],
                album: if !album_name.is_empty() {
                    Some(super::db::AlbumItem {
                        id: None,
                        name: album_name,
                        cover: None,
                        artist: Some(album_performer.clone().unwrap_or(artist_name)),
                    })
                } else {
                    None
                },
                track: t.number,
                path: virtual_path,
                cue_path: cue_path_str,
                cue_audio_path: audio_path_str.clone(),
                cue_start_ms: start_ms,
                cue_end_ms: end_ms,
                duration,
            });
        }
    }

    results
}

fn extract_quoted_or_word(val: &str) -> String {
    let trimmed = val.trim();
    if trimmed.starts_with('"') {
        if let Some(end) = trimmed[1..].find('"') {
            return trimmed[1..=end].to_string();
        }
    }
    trimmed.split_whitespace().next().unwrap_or("").to_string()
}

fn parse_time_to_ms(val: &str) -> Option<u64> {
    let parts: Vec<&str> = val.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let minutes: u64 = parts[0].parse().ok()?;
    let seconds: u64 = parts[1].parse().ok()?;
    let frames: u64 = parts[2].parse().ok()?;
    if seconds >= 60 || frames >= 75 {
        return None;
    }
    Some((minutes * 60 + seconds) * 1000 + (frames * 1000) / 75)
}

fn resolve_cue_audio_path(dir: &Path, file_name: &str) -> PathBuf {
    let direct = dir.join(file_name);
    if direct.exists() {
        return direct;
    }
    // Try case-insensitive or common extensions (flac, wav, ape)
    let stem = Path::new(file_name).file_stem().and_then(|s| s.to_str()).unwrap_or(file_name);
    for ext in &["flac", "ape", "wav", "mp3", "m4a"] {
        let candidate = dir.join(format!("{}.{}", stem, ext));
        if candidate.exists() {
            return candidate;
        }
    }
    direct
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_cue_sheet() {
        let cue_content = r#"
REM GENRE "Rock"
PERFORMER "Pink Floyd"
TITLE "The Dark Side of the Moon"
FILE "album.flac" WAVE
  TRACK 01 AUDIO
    TITLE "Speak to Me"
    PERFORMER "Pink Floyd"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Breathe"
    PERFORMER "Pink Floyd"
    INDEX 01 01:13:00
        "#;
        let mut durations = std::collections::HashMap::new();
        durations.insert("album.flac".to_string(), 300000);

        let tracks = parse_cue_file(Path::new("album.cue"), cue_content, &durations);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "Speak to Me");
        assert_eq!(tracks[0].cue_start_ms, 0);
        assert_eq!(tracks[0].cue_end_ms, Some(73000));
        assert_eq!(tracks[0].duration, 73000);

        assert_eq!(tracks[1].title, "Breathe");
        assert_eq!(tracks[1].cue_start_ms, 73000);
        assert_eq!(tracks[1].cue_end_ms, Some(300000));
        assert_eq!(tracks[1].duration, 227000);
    }
}
