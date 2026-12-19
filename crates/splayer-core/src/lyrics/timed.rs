use super::{Line, MAX_TIME, Word, meaningful, seconds};

fn stamp(s: &str) -> Option<u64> {
    let (minutes, rest) = s.split_once(':')?;
    let ms = seconds(&rest.replace(':', "."))?;
    Some(
        minutes
            .parse::<u64>()
            .ok()?
            .checked_mul(60000)?
            .checked_add(ms)?
            .min(MAX_TIME),
    )
}

fn enhanced(body: &str, start_time: u64) -> Option<Line> {
    let mut line = Line::plain("", start_time, 0);
    let mut rest = body;
    let mut at = start_time;
    while !rest.is_empty() {
        let (tag, tail) = rest.strip_prefix('<')?.split_once('>')?;
        let time = stamp(tag)?;
        if time < at {
            return None;
        }
        if let Some(last) = line.words.last_mut() {
            last.end_time = time;
        }
        at = time;
        let (word, remaining) = tail.split_at(tail.find('<').unwrap_or(tail.len()));
        if !word.is_empty() {
            line.words.push(Word {
                word: word.into(),
                start_time: at,
                end_time: 0,
            });
        } else if remaining.is_empty() {
            line.end_time = time;
        }
        rest = remaining;
    }
    Some(line)
}

fn range(s: &str) -> Option<(u64, u64)> {
    let (start, duration) = s.split_once(',')?;
    let start = start.parse::<u64>().ok()?;
    Some((start, start.checked_add(duration.parse().ok()?)?))
}

// YRC 的时间标记在文字之前，QRC 在文字之后。跳过普通括号，保留和声。
fn karaoke(body: &str, start: u64, end: u64) -> Line {
    let mut line = Line::plain("", start, end);
    let mut previous = None;
    let mut pos = 0;
    for (index, _) in body.match_indices('(') {
        let tail = &body[index + 1..];
        let Some(len) = tail
            .bytes()
            .position(|b| !(b.is_ascii_digit() || b == b','))
        else {
            break;
        };
        if !tail[len..].starts_with(')') {
            continue;
        }
        let tag = &tail[..len];
        let yrc = tag.matches(',').count() == 2;
        let Some(times) = range(if yrc {
            tag.rsplit_once(',').unwrap().0
        } else {
            tag
        }) else {
            continue;
        };
        let text = &body[pos..index];
        if !text.is_empty() {
            let (start_time, end_time) = previous.unwrap_or(times);
            line.words.push(Word {
                word: text.into(),
                start_time,
                end_time,
            });
        }
        previous = yrc.then_some(times);
        pos = index + len + 2;
    }
    if let Some((start_time, end_time)) = previous
        && pos < body.len()
    {
        line.words.push(Word {
            word: body[pos..].into(),
            start_time,
            end_time,
        });
    } else if pos < body.len()
        && let Some(word) = line.words.last_mut()
    {
        word.word.push_str(&body[pos..]);
    }
    if line.words.is_empty() || !line.words.is_sorted_by_key(|w| w.start_time) {
        return Line::plain(body, start, end);
    }
    line
}

pub(super) fn parse(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut lrc = Vec::new();
    // 防止超长重复时间标签放大正文占用。
    let mut budget = 4 * 1024 * 1024usize;
    for raw in text.lines().map(str::trim) {
        let Some((header, mut body)) = raw.strip_prefix('[').and_then(|s| s.split_once(']')) else {
            continue;
        };
        if let Some((start, end)) = range(header) {
            lines.push(karaoke(body, start, end));
            continue;
        }
        let Some(first) = stamp(header) else { continue };
        let mut stamps = vec![first];
        while let Some((tag, tail)) = body.strip_prefix('[').and_then(|s| s.split_once(']'))
            && let Some(time) = stamp(tag)
        {
            stamps.push(time);
            body = tail;
        }
        let body = body.trim();
        for time in stamps {
            let Some(left) = budget.checked_sub(body.len() + 64) else {
                return vec![];
            };
            budget = left;
            lrc.push((time, body));
        }
    }
    lrc.sort_by_key(|&(time, _)| time);
    for group in lrc.chunk_by(|a, b| a.0 == b.0) {
        let (time, body) = group[0];
        let mut line = enhanced(body, time).unwrap_or_else(|| Line::plain(body, time, 0));
        let mut extras = group[1..]
            .iter()
            .map(|(_, text)| *text)
            .filter(|text| meaningful(text));
        line.translated_lyric = extras.next().unwrap_or_default().into();
        line.roman_lyric = extras.next().unwrap_or_default().into();
        lines.push(line);
    }
    lines
}
