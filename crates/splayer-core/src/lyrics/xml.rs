use super::{Line, Word, seconds, timed};
use roxmltree::{Document, Node, ParsingOptions};

fn time(value: &str) -> Option<u64> {
    if let Some(ms) = value.strip_suffix("ms") {
        return ms.parse().ok();
    }
    let mut parts = value.trim_end_matches('s').rsplit(':');
    let ms = seconds(parts.next()?)?;
    let min = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let hour = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    hour.checked_mul(60)?
        .checked_add(min)?
        .checked_mul(60000)?
        .checked_add(ms)
}

fn role<'a>(node: Node<'a, '_>) -> &'a str {
    node.attributes()
        .find(|a| a.name() == "role")
        .map_or("", |a| a.value())
}

fn verse(node: Node<'_, '_>, parent: Option<&Line>) -> Option<Line> {
    let begin = node.attribute("begin").and_then(time);
    let end = node.attribute("end").and_then(time);
    let mut line = Line {
        is_bg: parent.is_some(),
        ..Line::default()
    };
    let mut plain = String::new();
    let mut timed = true;
    for child in node.children() {
        if !child.is_element() && !child.is_text() || role(child) == "x-bg" {
            continue;
        }
        let text: String = child
            .descendants()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect();
        match role(child) {
            "x-translation" => line.translated_lyric = text,
            "x-roman" => line.roman_lyric = text,
            _ => {
                plain.push_str(&text);
                if text.trim().is_empty() {
                    if let Some(last) = line.words.last_mut() {
                        last.word.push_str(&text);
                    }
                    continue;
                }
                match (
                    child.attribute("begin").and_then(time),
                    child.attribute("end").and_then(time),
                ) {
                    (Some(start_time), Some(end_time)) if end_time >= start_time => {
                        line.words.push(Word {
                            word: text,
                            start_time,
                            end_time,
                        });
                    }
                    _ => timed = false,
                }
            }
        }
    }
    if plain.trim().is_empty() {
        return None;
    }
    line.start_time = begin
        .or_else(|| line.words.first().map(|w| w.start_time))
        .or_else(|| parent.map(|p| p.start_time))?;
    line.end_time = end
        .or_else(|| line.words.last().map(|w| w.end_time))
        .or_else(|| parent.map(|p| p.end_time))
        .unwrap_or(0);
    if !timed || !line.words.is_sorted_by_key(|w| w.start_time) {
        line.words = Line::plain(plain.trim(), line.start_time, line.end_time).words;
    }
    Some(line)
}

pub(super) fn parse(text: &str) -> Vec<Line> {
    let options = ParsingOptions {
        nodes_limit: 100_000,
        ..Default::default()
    };
    let Ok(doc) = Document::parse_with_options(text, options) else {
        return vec![];
    };
    if doc.root_element().tag_name().name() != "tt" {
        // QRC 明文有属性和 CDATA 两种包装，原始换行会被 XML 属性归一化。
        if let Some(content) = doc
            .descendants()
            .find_map(|node| node.attribute("LyricContent"))
        {
            return timed::parse(&content.replace(" [", "\n["));
        }
        let content = doc
            .descendants()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect::<Vec<_>>()
            .join("\n");
        return timed::parse(&content);
    }
    let mut lines = Vec::new();
    for node in doc.descendants().filter(|n| {
        n.tag_name().name() == "p"
            && matches!(
                n.parent_element().map(|p| p.tag_name().name()),
                Some("div" | "body" | "tt")
            )
            && !n.ancestors().skip(1).any(|p| p.tag_name().name() == "p")
    }) {
        let Some(line) = verse(node, None) else {
            continue;
        };
        let bg = node
            .children()
            .find(|n| role(*n) == "x-bg")
            .and_then(|child| verse(child, Some(&line)));
        lines.push(line);
        lines.extend(bg);
    }
    lines
}
