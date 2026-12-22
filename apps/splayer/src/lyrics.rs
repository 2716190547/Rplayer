use crate::{Session, State};
use rune::{FileDialogOptions, FileHandle, Spring, Tx};
pub use splayer_core::lyrics::{Line, current};
use std::io::Read;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::{fs, path::Path};

const MAX_LYRIC_BYTES: u64 = 4 * 1024 * 1024;

fn read_lyrics(file: FileHandle) -> Result<Vec<Line>, String> {
    let mut bytes = Vec::new();
    file.reader()
        .and_then(|reader| reader.take(MAX_LYRIC_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_LYRIC_BYTES {
        return Err("歌词文件不能超过 4 MB".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "请选择 UTF-8 编码的歌词")?;
    let lines = splayer_core::lyrics::parse(text);
    if lines.is_empty() {
        return Err("歌词文件为空".into());
    }
    Ok(lines)
}

pub fn import(s: &mut Session, tx: &mut Tx) {
    let track = s.current_track_id().to_owned();
    let options = FileDialogOptions::new().filter("Lyrics", &["lrc", "yrc", "qrc", "ttml"]);
    tx.pick_file(options, move |state: &mut State, result, _| {
        let Some(s) = state else { return };
        if s.current_track_id() != track {
            return;
        }
        match result {
            Ok(Some(file)) => s.lyric_import.request(file, read_lyrics),
            Ok(None) => {}
            Err(e) => s.modal = Some(("无法打开歌词".into(), e.to_string())),
        }
    });
}

fn lrc(lines: &[Line], translation: bool) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for line in lines {
        let ms = line.start_time;
        let time = format!("[{:02}:{:02}.{:03}]", ms / 60000, ms / 1000 % 60, ms % 1000);
        let _ = writeln!(result, "{time}{}", line.text().replace(['\r', '\n'], " "));
        if translation && !line.translated_lyric.is_empty() {
            let _ = writeln!(
                result,
                "{time}{}",
                line.translated_lyric.replace(['\r', '\n'], " ")
            );
        }
    }
    result
}

pub fn export(s: &mut Session, tx: &mut Tx) {
    if s.lines.is_empty() || s.lyric_export.is_busy() {
        return;
    }
    let content = lrc(&s.lines, s.save_translation);
    let options = FileDialogOptions {
        file_name: Some(format!(
            "{}.lrc",
            s.current_title().replace(['/', '\\', ':'], "_")
        )),
        ..FileDialogOptions::new().filter("LRC", &["lrc"])
    };
    tx.pick_save_file(options, move |state: &mut State, result, _| {
        let Some(s) = state else { return };
        match result {
            Ok(Some(file)) => s.lyric_export.request(file, move |file| {
                file.write_bytes(content.as_bytes())
                    .map_err(|e| e.to_string())
            }),
            Ok(None) => {}
            Err(e) => s.modal = Some(("无法保存歌词".into(), e.to_string())),
        }
    });
}

pub fn poll_files(s: &mut Session) -> bool {
    let imported = s.lyric_import.take();
    let exported = s.lyric_export.take();
    let changed = imported.is_some() || exported.is_some();
    match imported {
        Some(Ok(lines)) => {
            let original = std::mem::replace(&mut s.lines, lines);
            s.original_lyrics.get_or_insert(original);
            s.line = None;
        }
        Some(Err(e)) => s.modal = Some(("无法读取歌词".into(), e)),
        None => {}
    }
    if let Some(Err(e)) = exported {
        s.modal = Some(("无法保存歌词".into(), e));
    }
    changed
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn load(path: &Path) -> Vec<Line> {
    use splayer_core::lyrics::{pair, parse};
    let read = |ext: &str| {
        let file = path.with_extension(ext);
        if !file.is_file() || fs::metadata(&file).ok()?.len() > MAX_LYRIC_BYTES {
            return None;
        }
        fs::read_to_string(file).ok()
    };
    if let Some(json) = read("json")
        && let Ok(lines) = serde_json::from_str::<Vec<Line>>(&json)
        && !lines.is_empty()
        && lines.is_sorted_by_key(|l| l.start_time)
    {
        return lines;
    }
    for ext in ["ttml", "yrc", "qrc", "lrc"] {
        if let Some(text) = read(ext).filter(|s| !s.trim().is_empty()) {
            let mut lines = parse(&text);
            let extra = |ext| read(ext).map(|s| parse(&s)).unwrap_or_default();
            pair(&mut lines, &extra("trans.lrc"), &extra("roma.lrc"));
            return lines;
        }
    }
    Vec::new()
}

pub fn scroll_spring() -> Spring {
    Spring::from_stiffness_damping(90.0, 15.0, 0.9)
}

/// 列表已按当前行的弹簧滚动，后续行只补上延迟前后的位移差，保持虚拟行高不变。
pub fn follow_offset(elapsed_ms: u64, rows_after: usize, step: f32) -> f32 {
    if rows_after == 0 || elapsed_ms >= 1000 {
        return 0.0;
    }
    let t = elapsed_ms as f32 / 1000.0;
    let delay = rows_after.min(5) as f32 * 0.035;
    let spring = scroll_spring();
    let progress = |time| spring.sample(0.0, 0.0, 1.0, time).0;
    (progress(t) - progress((t - delay).max(0.0))) * step
}

// 返回已唱过的字符数，小数部分用于当前字符的颜色过渡，停顿期间保持上一字的进度。
pub fn filled_chars(line: &Line, ms: u64) -> f32 {
    let mut width = 0.0;
    for word in &line.words {
        if ms < word.start_time {
            break;
        }
        let chars = word.word.chars().count() as f32;
        if ms < word.end_time {
            return width
                + chars * (ms - word.start_time) as f32 / (word.end_time - word.start_time) as f32;
        }
        width += chars;
    }
    width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_lyrics_validate_bytes_and_round_trip_translation() {
        let lines = read_lyrics(FileHandle::from_bytes(
            "song.lrc",
            "[01:02.345]Light\n[01:02.345]光",
        ))
        .unwrap();
        assert_eq!(lines[0].start_time, 62345);
        assert_eq!(lrc(&lines, false), "[01:02.345]Light\n");
        assert_eq!(lrc(&lines, true), "[01:02.345]Light\n[01:02.345]光\n");
        for bytes in [vec![], vec![0xff], vec![0; MAX_LYRIC_BYTES as usize + 1]] {
            assert!(read_lyrics(FileHandle::from_bytes("bad.lrc", bytes)).is_err());
        }
    }

    #[test]
    fn boundary_and_last_character() {
        let lines: Vec<Line> = serde_json::from_str(
            r#"[
            {"startTime":14000,"words":[{"word":"窗","startTime":14000,"endTime":15000}]},
            {"startTime":15000,"words":[{"word":"余","startTime":15000,"endTime":16000}]}
        ]"#,
        )
        .unwrap();
        assert_eq!(current(&lines, 13999, 0), None);
        assert_eq!(current(&lines, 14999, 0), Some(0));
        assert_eq!(filled_chars(&lines[0], 14500), 0.5);
        assert_eq!(current(&lines, 15000, 0), Some(1));
        assert_eq!(filled_chars(&lines[1], 15000), 0.0);
        assert_eq!(filled_chars(&lines[1], 20000), 1.0);
    }
}
