mod timed;
mod xml;

use serde::Deserialize;

const MAX_TIME: u64 = 60_039_999;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub start_time: u64,
    #[serde(default)]
    pub end_time: u64,
    pub words: Vec<Word>,
    #[serde(default)]
    pub translated_lyric: String,
    #[serde(default)]
    pub roman_lyric: String,
    #[serde(default, rename = "isBG")]
    pub is_bg: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub word: String,
    pub start_time: u64,
    pub end_time: u64,
}

impl Line {
    pub fn text(&self) -> String {
        self.words.iter().map(|word| word.word.as_str()).collect()
    }

    fn plain(text: &str, start_time: u64, end_time: u64) -> Self {
        let mut line = Self {
            start_time,
            end_time,
            ..Self::default()
        };
        if !text.is_empty() {
            line.words.push(Word {
                word: text.into(),
                start_time,
                end_time,
            });
        }
        line
    }

    fn mark_background(&mut self) {
        if let [first, ..] = &self.words[..]
            && first.word.starts_with(['(', '（'])
            && self.words.last().unwrap().word.ends_with([')', '）'])
        {
            self.is_bg = true;
            self.words[0].word.remove(0);
            self.words.last_mut().unwrap().word.pop();
            self.words.retain(|w| !w.word.is_empty());
        }
    }
}

/// 正偏移使歌词提前。负偏移超过已播放时长时，连第零秒的行也不应显示。
pub fn current(lines: &[Line], ms: u64, offset: i64) -> Option<usize> {
    let time = ms.checked_add_signed(offset)?;
    let end = lines.partition_point(|line| line.start_time <= time);
    lines[..end]
        .iter()
        .rposition(|line| !line.is_bg)
        .or_else(|| end.checked_sub(1))
}

/// 解析外部歌词。时间戳完全不可用时保留原文，让播放流程继续。
pub fn parse(text: &str) -> Vec<Line> {
    let text = text.trim().trim_start_matches('\u{feff}').trim_start();
    if text.is_empty() {
        return vec![];
    }
    let mut lines = if text.starts_with('<') {
        xml::parse(text)
    } else {
        timed::parse(text)
    };
    if lines.is_empty() {
        return vec![Line::plain(text, 0, MAX_TIME)];
    }
    lines.sort_by_key(|l| l.start_time);
    let mut next = MAX_TIME;
    for line in lines.iter_mut().rev() {
        line.mark_background();
        if line.end_time <= line.start_time {
            line.end_time = next.max(line.start_time);
        }
        if let Some(last) = line.words.last_mut()
            && last.end_time <= last.start_time
        {
            last.end_time = line.end_time.max(last.start_time);
        }
        if !line.is_bg {
            next = line.start_time;
        }
    }
    lines
}

fn meaningful(s: &str) -> bool {
    !s.is_empty() && s != "//" && !s.contains("作品的著作权")
}

/// 与旧版双指针对齐一致，一条翻译最多使用一次。
pub fn pair(lines: &mut [Line], translation: &[Line], roman: &[Line]) {
    for (extra, is_roman) in [(translation, false), (roman, true)] {
        let mut iter = extra.iter().peekable();
        for line in lines.iter_mut().filter(|l| !l.is_bg) {
            while let Some(t) = iter.peek() {
                if line.start_time.abs_diff(t.start_time) <= 300 {
                    let text = t.text();
                    let text = text.trim();
                    if meaningful(text) {
                        if is_roman {
                            line.roman_lyric = text.into();
                        } else {
                            line.translated_lyric = text.into();
                        }
                    }
                    iter.next();
                    break;
                }
                if t.start_time > line.start_time {
                    break;
                }
                iter.next();
            }
        }
    }
}

fn seconds(value: &str) -> Option<u64> {
    let (s, fraction) = value.split_once('.').unwrap_or((value, ""));
    if !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let ms = fraction
        .bytes()
        .chain(std::iter::repeat(b'0'))
        .take(3)
        .fold(0, |n, d| n * 10 + u64::from(d - b'0'));
    s.parse::<u64>().ok()?.checked_mul(1000)?.checked_add(ms)
}
