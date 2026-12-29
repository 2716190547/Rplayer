use crate::proxy::ProxyServer;
use serde_json::Value;
use crate::source_health::{self, Outcome};
use std::time::Instant;
use std::sync::LazyLock;
use md5::{Digest, Md5};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;

/// 解析后的规范化歌曲查询结构体
#[derive(Debug, Clone)]
pub struct ParsedSong {
    pub raw_title: String,
    pub main_title: String,
    pub simp_title: String,
    pub trad_title: String,
    pub simp_main_title: String,
    pub trad_main_title: String,

    pub raw_artist: String,
    pub main_artist: String,
    pub all_artists: Vec<String>,
    pub simp_main_artist: String,
    pub trad_main_artist: String,
    pub simp_artist_spaced: String,

    pub is_live: bool,
    pub is_instrumental: bool,
}

/// 归一化用于模糊字符串命中判定（忽略标点与空格）
pub fn normalize_title_for_match(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// 去除成对书名号/引号外壳与多余括号内容，并提取纯净主歌名
pub fn clean_song_title(s: &str) -> String {
    let quote_chars = ['"', '\'', '“', '”', '‘', '’', '`', '《', '》', '「', '」', '『', '』', '〈', '〉'];
    let mut trimmed = s.trim();

    // 1. 递归解开最外层成对包裹的括号或书名号/引号（例如《說好不哭》或【晴天】或「千里之外」）
    let wrap_pairs = [
        ('(', ')'), ('（', '）'),
        ('[', ']'), ('【', '】'),
        ('{', '}'),
        ('<', '>'),
        ('《', '》'),
        ('「', '」'),
        ('『', '』'),
        ('〈', '〉'),
        ('〔', '〕'),
    ];

    let mut changed = true;
    while changed {
        changed = false;
        let t = trimmed.trim_matches(&quote_chars[..]).trim();
        if t.len() != trimmed.len() {
            trimmed = t;
            changed = true;
        }
        for &(open, close) in &wrap_pairs {
            if trimmed.starts_with(open)
                && trimmed.ends_with(close)
                && trimmed.len() > open.len_utf8() + close.len_utf8()
            {
                let inner = trimmed[open.len_utf8()..trimmed.len() - close.len_utf8()].trim();
                if !inner.is_empty() {
                    trimmed = inner;
                    changed = true;
                    break;
                }
            }
        }
    }

    // 2. 剥除所有书名号与引号残余（如《晴天》 (Live) 变为 晴天 (Live)）
    let mut dequoted = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        if !quote_chars.contains(&c) {
            dequoted.push(c);
        }
    }

    // 3. 去除注解性质的成对括号及其内部内容（如 (Live), [Remastered], 【官方版】, （伴奏）等）
    let annotation_brackets = [
        ('(', ')'), ('（', '）'),
        ('[', ']'), ('【', '】'),
        ('{', '}'),
        ('〔', '〕'),
    ];

    let mut out = String::with_capacity(dequoted.len());
    let mut depth = 0;
    for c in dequoted.chars() {
        if annotation_brackets.iter().any(|&(o, _)| o == c) {
            depth += 1;
        } else if annotation_brackets.iter().any(|&(_, cl)| cl == c) {
            if depth > 0 {
                depth -= 1;
            }
        } else if depth == 0 {
            out.push(c);
        }
    }

    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        trimmed.to_string()
    } else {
        cleaned
    }
}

/// 剥离曲目附带的长副标题（如影视主题曲、Remastered、Live 版本后缀）
pub fn strip_subtitles(s: &str) -> String {
    let without_brackets = clean_song_title(s);

    // 1. 常见副标题连接符切分 (如 " - ", "——", " – ", " — ", "- ", " -")
    let split_patterns = [" - ", "——", " – ", " — ", "- ", " -"];
    let mut base_cand: Option<&str> = None;
    for pat in &split_patterns {
        let parts: Vec<&str> = without_brackets.splitn(2, pat).collect();
        if parts.len() == 2 && !parts[0].trim().is_empty() {
            base_cand = Some(parts[0].trim());
            break;
        }
    }

    // 2. 特殊紧凑连字符切分：如 "Try-《功夫熊猫3》" 或 "Try-功夫熊猫"
    if base_cand.is_none()
        && let Some(idx) = without_brackets.find('-')
            && idx > 0 {
                let after = without_brackets[idx + 1..].trim_start();
                // 若破折号后面紧跟书名号、括号或影视主题词，则判定为副标题分隔
                if after.starts_with('《')
                    || after.starts_with('（')
                    || after.starts_with('(')
                    || after.starts_with('【')
                    || after.contains("主题曲")
                    || after.contains("插曲")
                    || after.contains("片尾曲")
                    || after.contains("电影")
                    || after.contains("影视")
                    || after.contains("OST")
                {
                    let left = without_brackets[..idx].trim();
                    if !left.is_empty() {
                        base_cand = Some(left);
                    }
                }
            }

    let base = base_cand.unwrap_or_else(|| without_brackets.trim());
    let mut cleaned = base.to_string();

    // 3. 常见版本与影视后缀剥除
    let suffixes = [
        " live", " 现场版", " 演唱会版", " 演唱会", " remastered", " remaster",
        " 伴奏", " 原声版", " 高清版", " 完整版", " 重制版", " 主题曲", " 片尾曲",
        " 插曲", " 影视原声", " 动漫原声", " 录音室版", " 纯音乐", " acoustic", " edit",
        " 电影全球主题曲", " 电影主题曲", " 影视主题曲", " 全球主题曲", " 宣传曲", " 推广曲", " 片头曲",
        "电影全球主题曲", "电影主题曲", "影视主题曲", "全球主题曲", "宣传曲", "推广曲", "片头曲",
        "主题曲", "片尾曲", "插曲", "影视原声", "动漫原声", "现场版", "演唱会版",
    ];
    let lower = cleaned.to_lowercase();
    for suffix in &suffixes {
        if lower.ends_with(suffix) && cleaned.len() > suffix.len() {
            let left = cleaned[..cleaned.len() - suffix.len()].trim();
            if !left.is_empty() {
                cleaned = left.to_string();
                break;
            }
        }
    }

    if cleaned.is_empty() {
        without_brackets.trim().to_string()
    } else {
        cleaned
    }
}

/// 复合歌手支持：拆分斜杠、逗号、顿号、&、feat、with，提取主歌手、全部候选歌手与搜索关键词
pub fn parse_artists(raw_artist: &str) -> (String, Vec<String>, String) {
    let split_chars = ['/', '\\', '&', '、', ',', '，', ';', '；', '|'];
    let mut clean_artists: Vec<String> = Vec::new();
    let mut aliases: Vec<String> = Vec::new();

    let normalized = raw_artist
        .replace(" feat. ", "/")
        .replace(" feat ", "/")
        .replace(" ft. ", "/")
        .replace(" ft ", "/")
        .replace(" with ", "/")
        .replace(" / ", "/");

    for token in normalized.split(&split_chars[..]) {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 提取括号内部的别名（如从 "周杰伦 (Jay Chou)" 中提取 "Jay Chou" 或从 "徐化文（四熹丸子）" 中提取 "四熹丸子"）
        let mut inner_alias = String::new();
        let open_match = trimmed.char_indices().find(|&(_, c)| c == '(' || c == '（');
        let close_match = trimmed.char_indices().rfind(|&(_, c)| c == ')' || c == '）');
        if let (Some((start, open_ch)), Some((end, _))) = (open_match, close_match) {
            let content_start = start + open_ch.len_utf8();
            if end >= content_start
                && trimmed.is_char_boundary(content_start)
                && trimmed.is_char_boundary(end)
            {
                let alias = trimmed[content_start..end].trim();
                if !alias.is_empty() {
                    inner_alias = alias.to_string();
                }
            }
        }

        let clean_name = clean_song_title(trimmed);
        if !clean_name.is_empty() && !clean_artists.contains(&clean_name) {
            clean_artists.push(clean_name);
        }

        if !inner_alias.is_empty() && !aliases.contains(&inner_alias) && !clean_artists.contains(&inner_alias) {
            aliases.push(inner_alias);
        }
    }

    if clean_artists.is_empty() {
        let a = raw_artist.trim().to_string();
        return (a.clone(), vec![a.clone()], a);
    }

    let main_artist = clean_artists[0].clone();
    let artist_spaced = clean_artists.join(" ");

    let mut all_artists = clean_artists;
    for alias in aliases {
        all_artists.push(alias);
    }

    (main_artist, all_artists, artist_spaced)
}

/// 解析清洗歌曲查询入参，提供繁简双向对齐与副标题/多歌手提取
pub fn parse_song_query(title: &str, artist: &str) -> ParsedSong {
    let raw_t = title.trim();
    let raw_a = artist.trim();
    let [is_live, is_instrumental, ..] = versions(raw_t);

    let main_title = strip_subtitles(raw_t);
    let simp_title = crate::zh::to_simplified(raw_t);
    let trad_title = crate::zh::to_traditional(raw_t);
    let simp_main_title = crate::zh::to_simplified(&main_title);
    let trad_main_title = crate::zh::to_traditional(&main_title);

    let (main_artist, all_artists, artist_spaced) = parse_artists(raw_a);
    let simp_main_artist = crate::zh::to_simplified(&main_artist);
    let trad_main_artist = crate::zh::to_traditional(&main_artist);
    let simp_artist_spaced = crate::zh::to_simplified(&artist_spaced);

    ParsedSong {
        raw_title: raw_t.to_string(),
        main_title,
        simp_title,
        trad_title,
        simp_main_title,
        trad_main_title,

        raw_artist: raw_a.to_string(),
        main_artist,
        all_artists,
        simp_main_artist,
        trad_main_artist,
        simp_artist_spaced,

        is_live,
        is_instrumental,
    }
}

fn versions(title: &str) -> [bool; 5] {
    let text = crate::zh::to_simplified(title).to_lowercase();
    let word = |tag: &str| {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == tag)
    };
    [
        word("live") || text.contains("现场") || text.contains("演唱会"),
        text.contains("伴奏") || word("instrumental") || word("karaoke"),
        text.contains("翻唱") || word("cover"),
        word("dj") || word("remix") || text.contains("混音"),
        word("acoustic") || text.contains("不插电"),
    ]
}

fn duration_matches(seconds: u64, target: Option<u64>) -> bool {
    target.is_none_or(|t| t == 0 || seconds == 0 || seconds.abs_diff(t) <= (t / 20).clamp(3, 12))
}

fn matches_recording(
    query: &ParsedSong,
    title: &str,
    artist: &str,
    seconds: u64,
    target: Option<u64>,
) -> bool {
    let norm = |s: &str| normalize_title_for_match(&crate::zh::to_simplified(s));
    let name = norm(&strip_subtitles(title));
    if name.is_empty()
        || name != norm(&query.main_title)
        || versions(title) != versions(&query.raw_title)
        || !duration_matches(seconds, target)
    {
        return false;
    }
    let (_, artists, _) = parse_artists(artist);
    artists.iter().any(|a| {
        let a = norm(a);
        !a.is_empty() && query.all_artists.iter().any(|b| norm(b) == a)
    })
}

fn seconds(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(0)
}

/// 回退源只能提供远端媒体地址，本地播放地址由当前代理签发。
pub fn ensure_safe_https_or_proxy(url: &str, proxy: Option<&ProxyServer>) -> Option<String> {
    let mut url = reqwest::Url::parse(url).ok()?;
    let host = url.domain()?.trim_end_matches('.');
    if !host.contains('.')
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    if url.scheme() == "http" {
        if ["126.net", "bilivideo.com", "akamaized.net"]
            .iter()
            .any(|&cdn| {
                host == cdn
                    || host
                        .strip_suffix(cdn)
                        .is_some_and(|prefix| prefix.ends_with('.'))
            })
        {
            url.set_scheme("https").ok()?;
        } else {
            return proxy?.proxy_url(url.as_str(), None);
        }
    }
    (url.scheme() == "https").then(|| url.into())
}

fn media_type(resp: &reqwest::Response) -> bool {
    let mime = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    mime.starts_with("audio/")
        || mime.starts_with("video/mp4")
        || mime.starts_with("application/octet-stream")
}

/// 拒绝伪装成成功响应的网页、已知提示音及明显截断的文件。
pub async fn verify_audio_url(client: &reqwest::Client, url: &str, target_dur: Option<u64>) -> bool {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return false;
    }
    let lower = url.to_lowercase();
    if lower.contains("/trial/") || lower.contains("_trial.") || lower.contains("588957081.mp3") {
        return false;
    }
    // 直接使用 GET 带 Range: bytes=0-1024 探针
    if let Ok(resp) = client
        .get(url)
        .header("Range", "bytes=0-1024")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .timeout(std::time::Duration::from_millis(3000))
        .send()
        .await
        && (resp.status().is_success() || resp.status().as_u16() == 206) {
            if !media_type(&resp) { return false; }
            let mut detected_total_bytes: Option<u64> = None;
            if let Some(cr) = resp.headers().get("content-range")
                && let Ok(cr_str) = cr.to_str()
                    && let Some(total_str) = cr_str.split('/').next_back()
                        && let Ok(total_bytes) = total_str.trim().parse::<u64>() {
                            detected_total_bytes = Some(total_bytes);
                        }
            if detected_total_bytes.is_none() && resp.status().as_u16() != 206
                && let Some(cl) = resp.headers().get(reqwest::header::CONTENT_LENGTH)
                    && let Ok(len_str) = cl.to_str()
                        && let Ok(bytes) = len_str.parse::<u64>() {
                            detected_total_bytes = Some(bytes);
                        }

            if let Some(bytes) = detected_total_bytes {
                if bytes == 181_521
                    || bytes == 81_629
                    || bytes == 185_336
                    || bytes == 212_416
                    || bytes == 354_821
                    || bytes == 588_957
                {
                    return false;
                }
                // 真实短曲也可能小于 1 MB，按元数据时长折算最低体积。
                let min_bytes = match target_dur {
                    Some(dur @ 1..=119) => dur * 6_000,
                    Some(dur) if dur >= 120 => dur.saturating_mul(7_500).min(1_500_000),
                    _ => 1_000_000,
                };
                if bytes < min_bytes {
                    return false;
                }
            }
            return true;
        }
    false
}

/// 核心：生成波点音乐（Bodian）签名
fn generate_bodian_sign(base_url: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let with_ts = format!("{}&timestamp={}", base_url, now);

    let parts: Vec<&str> = with_ts.splitn(2, '?').collect();
    if parts.len() < 2 {
        return with_ts;
    }
    let (path_part, query_part) = (parts[0], parts[1]);
    let pathname = if let Some(idx) = path_part.find("://") {
        let after_scheme = &path_part[idx + 3..];
        if let Some(slash_idx) = after_scheme.find('/') {
            &after_scheme[slash_idx..]
        } else {
            "/"
        }
    } else {
        "/"
    };

    let mut filtered_chars: Vec<char> = query_part
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    filtered_chars.sort();

    let data_to_encrypt = format!(
        "kuwotest{}{}",
        filtered_chars.into_iter().collect::<String>(),
        pathname
    );
    let mut hasher = Md5::new();
    hasher.update(data_to_encrypt.as_bytes());
    let sign = format!("{:x}", hasher.finalize());

    format!("{}&sign={}", with_ts, sign)
}

/// 通过波点音乐（Bodian）手机端协议获取 320kbps 原版高音质全曲
async fn get_bodian_audio_url(client: &reqwest::Client, music_id: &str, target_dur: Option<u64>) -> Option<String> {
    let device_id = "100861142333";
    let ad_url = "https://bd-api.kuwo.cn/api/service/advert/watch?uid=-1&token=&timestamp=1724306124436&sign=15a676d66285117ad714e8c8371691da";

    let _ = client
        .post(ad_url)
        .header("user-agent", "Dart/2.19 (dart:io)")
        .header("plat", "ar")
        .header("channel", "aliopen")
        .header("devid", device_id)
        .header("ver", "3.9.0")
        .header("host", "bd-api.kuwo.cn")
        .header("qimei36", "1e9970cbcdc20a031dee9f37100017e1840e")
        .header("content-type", "application/json; charset=utf-8")
        .body(r#"{"type":5,"subType":5,"musicId":0,"adToken":""}"#)
        .send()
        .await;

    let raw_url = format!(
        "https://bd-api.kuwo.cn/api/play/music/v2/audioUrl?&br=320kmp3&musicId={}",
        music_id
    );
    let signed_url = generate_bodian_sign(&raw_url);

    let resp = client
        .get(&signed_url)
        .header("user-agent", "Dart/2.19 (dart:io)")
        .header("plat", "ar")
        .header("channel", "aliopen")
        .header("devid", device_id)
        .header("ver", "3.9.0")
        .header("host", "bd-api.kuwo.cn")
        .header("X-Forwarded-For", "1.0.1.114")
        .send()
        .await
        .ok()?;

    let json = resp.json::<serde_json::Value>().await.ok()?;
    if let Some(audio_url) = json
        .get("data")
        .and_then(|d| d.get("audioHttpsUrl").or_else(|| d.get("audioUrl")))
        .and_then(|u| u.as_str())
        && audio_url.starts_with("http") && verify_audio_url(client, audio_url, target_dur).await {
            return Some(audio_url.to_string());
        }

    None
}

struct Candidate {
    rid: String,
    score: i32,
}

/// 1. 原版波点 / 酷我高保真综合通道（使用繁简归一与多歌手对齐）
async fn resolve_from_bodian_and_kuwo(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    let keywords = [
        format!("{} {}", parsed.simp_main_title, parsed.simp_main_artist),
        parsed.simp_main_title.clone(),
        format!("{} {}", parsed.trad_main_title, parsed.trad_main_artist),
    ];

    let mut failure = Outcome::NoMatch;
    for (i, kw) in keywords.iter().enumerate() {
        if keywords[..i].contains(kw) {
            continue;
        }
        let search_url = format!(
            "https://search.kuwo.cn/r.s?&correct=1&vipver=1&stype=comprehensive&encoding=utf8&rformat=json&mobi=1&show_copyright_off=1&searchapi=6&all={}",
            urlencoding::encode(kw)
        );

        let val = client
            .get(&search_url)
            .send()
            .await?
            .error_for_status()?
            .json::<serde_json::Value>()
            .await?;
        let list_opt = val
            .get("content")
            .and_then(|c| c.get(1))
            .and_then(|m| m.get("musicpage"))
            .and_then(|p| p.get("abslist"))
            .and_then(|a| a.as_array())
            .or_else(|| val.get("abslist").and_then(|a| a.as_array()));

        let list = list_opt.ok_or(Outcome::Invalid)?;
        let mut candidates: Vec<Candidate> = Vec::new();

        for item in list {
            let raw_song_name = item.get("SONGNAME").and_then(|v| v.as_str()).unwrap_or("");
            let raw_song_artist = item.get("ARTIST").and_then(|v| v.as_str()).unwrap_or("");
            let dur = seconds(&item["DURATION"]);
            let rid_raw = item.get("MUSICRID").and_then(|v| v.as_str()).unwrap_or("");
            let rid = rid_raw.replace("MUSIC_", "");

            if rid.is_empty() {
                continue;
            }

            if !matches_recording(parsed, raw_song_name, raw_song_artist, dur, target_dur) {
                continue;
            }
            let score = match target_dur {
                Some(target) if dur > 0 => 20 - dur.abs_diff(target) as i32,
                _ => 0,
            };
            candidates.push(Candidate { rid, score });
        }

        if candidates.is_empty() {
            continue;
        }
        failure = Outcome::Unplayable;
        candidates.sort_by_key(|a| std::cmp::Reverse(a.score));

        // 优先：波点移动端 320k 原版通道
        for c in candidates.iter().take(6) {
            if let Some(url) = get_bodian_audio_url(client, &c.rid, target_dur).await {
                return Ok(url);
            }
        }

        // 次选：落雪标准音源引擎酷我高音质通道
        for c in candidates.iter().take(4) {
            let lx_kuwo_url = format!(
                "https://music-api.gdstudio.xyz/api.php?types=url&source=kuwo&id={}&br=320",
                c.rid
            );
            if let Ok(res) = client
                .get(&lx_kuwo_url)
                .timeout(std::time::Duration::from_millis(1800))
                .send()
                .await
                && let Ok(val) = res.json::<serde_json::Value>().await
                && let Some(u) = val.get("url").and_then(|u| u.as_str())
                && u.starts_with("http")
                && verify_audio_url(client, u, target_dur).await
            {
                return Ok(u.to_string());
            }
        }

        // 兜底：酷我原生直链 (严格质检)
        for c in candidates.iter().take(6) {
            for fmt in &["mp3", "aac"] {
                let play_url = format!(
                    "https://antiserver.kuwo.cn/anti.s?type=convert_url&rid={}&format={}&response=url",
                    c.rid, fmt
                );
                if let Ok(play_res) = client
                    .get(&play_url)
                    .timeout(std::time::Duration::from_millis(2000))
                    .send()
                    .await
                    && let Ok(audio_url_raw) = play_res.text().await
                {
                    let audio_url = audio_url_raw.trim();
                    if audio_url.starts_with("http")
                        && verify_audio_url(client, audio_url, target_dur).await
                    {
                        return Ok(audio_url.to_string());
                    }
                }
            }
        }
    }

    Err(failure)
}

/// 单个网易云镜像或落雪端点探测
async fn query_single_ncm_endpoint(
    client: &reqwest::Client,
    ep: &str,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    let res = client
        .get(ep)
        .header("X-Request-Source", "splayer-lx")
        .send()
        .await?
        .error_for_status()?;
    let url = if media_type(&res) {
        if res.url().as_str() == ep {
            return Err(Outcome::Invalid);
        }
        res.url().to_string()
    } else {
        let text = res.text().await?;
        let text = text.trim();
        if text.starts_with("http://") || text.starts_with("https://") {
            text.to_owned()
        } else {
            let json: serde_json::Value =
                serde_json::from_str(text).map_err(|_| Outcome::Invalid)?;
            json["url"]
                .as_str()
                .or_else(|| json["data"]["url"].as_str())
                .or_else(|| json["data"].as_str())
                .ok_or(Outcome::NoMatch)?
                .to_owned()
        }
    };
    if verify_audio_url(client, &url, target_dur).await {
        Ok(url)
    } else {
        Err(Outcome::Unplayable)
    }
}

// WBI 使用导航接口返回的公开图片名。只缓存本进程的派生值，不持久化访客标识。
async fn bili_key(client: &reqwest::Client) -> Result<String, Outcome> {
    static CACHE: tokio::sync::Mutex<Option<(Instant, String)>> =
        tokio::sync::Mutex::const_new(None);
    let mut cached = CACHE.lock().await;
    if let Some((at, key)) = &*cached
        && at.elapsed() < Duration::from_secs(1800)
    {
        return Ok(key.clone());
    }
    let nav = json_response(
        client
            .get("https://api.bilibili.com/x/web-interface/nav")
            .header("Referer", "https://www.bilibili.com/"),
    )
    .await?;
    let mut names = String::new();
    for field in ["img_url", "sub_url"] {
        let name = nav["data"]["wbi_img"][field]
            .as_str()
            .and_then(|url| url.rsplit('/').next())
            .and_then(|file| file.split('.').next())
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or(Outcome::Invalid)?;
        names.push_str(name);
    }
    let order = [
        46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19,
        29, 28, 14, 39, 12, 38, 41, 13,
    ];
    let key: String = order
        .into_iter()
        .map(|i| char::from(names.as_bytes()[i]))
        .collect();
    *cached = Some((Instant::now(), key.clone()));
    Ok(key)
}

fn bili_search_url(keyword: &str, key: &str, timestamp: u64) -> String {
    let cleaned = keyword.replace(['!', '\'', '(', ')', '*'], "");
    let query = format!(
        "keyword={}&page=1&search_type=video&wts={timestamp}",
        urlencoding::encode(&cleaned)
    );
    let digest = Md5::digest(format!("{query}{key}").as_bytes());
    format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{query}&w_rid={digest:x}")
}

/// B 站搜索需要同时核对歌手、标题、版本及时长。
async fn resolve_from_bilibili(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    // 构造多级搜索词梯度：严格关键词 -> 主歌名检索降级 -> 繁体原词检索
    let has_valid_artist = !parsed.simp_main_artist.is_empty()
        && parsed.simp_main_artist != "未知歌手"
        && parsed.simp_main_artist != "未知"
        && parsed.simp_main_artist.to_lowercase() != "unknown";

    let primary_kw = if parsed.is_live {
        if parsed.all_artists.len() > 1 && has_valid_artist {
            format!("{} {} Live", parsed.simp_artist_spaced, parsed.simp_main_title)
        } else if has_valid_artist {
            format!("{} {} Live", parsed.simp_main_artist, parsed.simp_main_title)
        } else {
            format!("{} Live", parsed.simp_main_title)
        }
    } else if parsed.all_artists.len() > 1 && has_valid_artist {
        format!("{} {}", parsed.simp_artist_spaced, parsed.simp_main_title)
    } else if has_valid_artist {
        format!("{} {}", parsed.simp_main_artist, parsed.simp_main_title)
    } else {
        parsed.simp_main_title.clone()
    };

    let degraded_kw = parsed.simp_main_title.clone();
    let trad_kw = if has_valid_artist {
        format!("{} {}", parsed.trad_main_artist, parsed.trad_main_title)
    } else {
        parsed.trad_main_title.clone()
    };

    let mut search_queries = Vec::new();
    for kw in [primary_kw, degraded_kw, trad_kw] {
        let trimmed = kw.trim().to_string();
        if !trimmed.is_empty() && !search_queries.contains(&trimmed) {
            search_queries.push(trimmed);
        }
    }

    let mut failure = Outcome::NoMatch;
    let key = bili_key(client).await?;
    for keyword in &search_queries {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let json = json_response(
            client.get(bili_search_url(keyword, &key, timestamp))
                .header("Referer", "https://www.bilibili.com/")
        ).await?;
        match json["code"].as_i64() {
            Some(0) => {}
            Some(-412 | -352) => return Err(Outcome::Challenge),
            Some(-403) => return Err(Outcome::Restricted),
            _ => return Err(Outcome::Invalid),
        }
        // B 站也会在 code=0 时返回验证凭据，此时停止后续关键词请求。
        if json["data"]["v_voucher"].is_string() {
            return Err(Outcome::Challenge);
        }
        let list = json["data"]["result"].as_array().ok_or(Outcome::Invalid)?;

        let mut candidates: Vec<(i32, String)> = Vec::new();

        for v in list.iter().take(20) {
            let bvid = match v.get("bvid").and_then(|b| b.as_str()) {
                Some(b) => b.to_string(),
                None => continue,
            };
            let raw_title = v.get("title").and_then(|t| t.as_str()).unwrap_or("");
            let clean_video_title = raw_title
                .replace("<em class=\"keyword\">", "")
                .replace("</em>", "");
            let author = v.get("author").and_then(|a| a.as_str()).unwrap_or("");
            let cand_full_text = format!("{} {}", clean_video_title, author);
            let cand_simp = crate::zh::to_simplified(&cand_full_text).to_lowercase();
            let cand_norm = normalize_title_for_match(&cand_simp);

            // 1. 噪声过滤：演奏、伴奏、翻唱、恶搞、变速与长合集
            if !parsed.is_instrumental
                && (cand_simp.contains("伴奏")
                    || cand_simp.contains("instrumental")
                    || cand_simp.contains("钢琴")
                    || cand_simp.contains("吉他")
                    || cand_simp.contains("教程")
                    || cand_simp.contains("小提琴")
                    || cand_simp.contains("二胡")
                    || cand_simp.contains("古筝")
                    || cand_simp.contains("长笛")
                    || cand_simp.contains("笛子")
                    || cand_simp.contains("原琴")
                    || cand_simp.contains("纯音乐")
                    || cand_simp.contains("合集")
                    || cand_simp.contains("串烧")
                    || cand_simp.contains("0.8")
                    || cand_simp.contains("慢速")
                    || cand_simp.contains("加速")
                    || cand_simp.contains("降调")
                    || cand_simp.contains("预告")
                    || cand_simp.contains("片段"))
                {
                    continue;
                }

            if versions(&clean_video_title) != versions(&parsed.raw_title) {
                continue;
            }
            // 2. 歌名关键词繁简对齐强校验（主歌名或原歌名命中均算通过）
            let query_simp_title = parsed.simp_main_title.to_lowercase();
            let query_full_simp = parsed.simp_title.to_lowercase();
            let norm_simp_title = normalize_title_for_match(&query_simp_title);
            let norm_full_simp = normalize_title_for_match(&query_full_simp);

            let matches_title = (!query_simp_title.is_empty() && cand_simp.contains(&query_simp_title))
                || (!query_full_simp.is_empty() && cand_simp.contains(&query_full_simp))
                || (!norm_simp_title.is_empty() && cand_norm.contains(&norm_simp_title))
                || (!norm_full_simp.is_empty() && cand_norm.contains(&norm_full_simp));

            if !matches_title {
                continue;
            }

            // 3. 时长解析与完整歌曲质检（杜绝 45 秒残篇试听）
            let dur_str = v.get("duration").and_then(|d| d.as_str()).unwrap_or("0:0");
            let parts: Vec<&str> = dur_str.split(':').collect();
            let sec: u64 = if parts.len() == 2 {
                let m: u64 = parts[0].parse().unwrap_or(0);
                let s: u64 = parts[1].parse().unwrap_or(0);
                m * 60 + s
            } else if parts.len() == 3 {
                let h: u64 = parts[0].parse().unwrap_or(0);
                let m: u64 = parts[1].parse().unwrap_or(0);
                let s: u64 = parts[2].parse().unwrap_or(0);
                h * 3600 + m * 60 + s
            } else {
                0
            };

            let mut score: i32 = 100;

            if let Some(target) = target_dur.filter(|&t| t > 0) {
                let diff = sec.abs_diff(target);
                if diff > (target / 16).clamp(4, 16) { continue; }
                score += 80 - 4 * diff as i32;
            } else if !(60..=720).contains(&sec) {
                continue;
            }

            // 4. 歌手加分（主歌手或任何复合合作歌手命中，包含 UP 主作者）
            let query_simp_artist = parsed.simp_main_artist.to_lowercase();
            let norm_simp_artist = normalize_title_for_match(&query_simp_artist);
            let mut matches_artist = !query_simp_artist.is_empty()
                && (cand_simp.contains(&query_simp_artist) || (!norm_simp_artist.is_empty() && cand_norm.contains(&norm_simp_artist)));
            if !matches_artist {
                for a in &parsed.all_artists {
                    let a_simp = crate::zh::to_simplified(a).to_lowercase();
                    let a_norm = normalize_title_for_match(&a_simp);
                    if (!a_simp.is_empty() && cand_simp.contains(&a_simp))
                        || (!a_norm.is_empty() && cand_norm.contains(&a_norm))
                    {
                        matches_artist = true;
                        break;
                    }
                }
            }
            if has_valid_artist && !matches_artist {
                continue;
            }

            // 6. 优质母带/无损版本加分
            if cand_simp.contains("无损")
                || cand_simp.contains("hi-res")
                || cand_simp.contains("完整版")
                || cand_simp.contains("4k")
                || cand_simp.contains("1080p")
            {
                score += 30;
            }

            candidates.push((score, bvid));
        }

        candidates.sort_by_key(|a| std::cmp::Reverse(a.0));

        for (_score, bvid) in candidates.iter().take(3) {
            failure = Outcome::Unplayable;
            let view_url = format!("https://api.bilibili.com/x/web-interface/view?bvid={}", bvid);
            let view_res = match client
                .get(&view_url)
                .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
                .header("Referer", "https://www.bilibili.com/")
                .timeout(std::time::Duration::from_millis(3000))
                .send()
                .await
            {
                Ok(r) => r,
                Err(_) => continue,
            };
            let view_json = match view_res.json::<serde_json::Value>().await {
                Ok(j) => j,
                Err(_) => continue,
            };
            let cid = match view_json.get("data").and_then(|d| d.get("cid")).and_then(|c| c.as_i64()) {
                Some(c) => c,
                None => continue,
            };

            let play_url = format!(
                "https://api.bilibili.com/x/player/playurl?bvid={}&cid={}&fnval=4048",
                bvid, cid
            );
            let play_res = match client
                .get(&play_url)
                .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
                .header("Referer", "https://www.bilibili.com/")
                .timeout(std::time::Duration::from_millis(3000))
                .send()
                .await
            {
                Ok(r) => r,
                Err(_) => continue,
            };
            let play_json = match play_res.json::<serde_json::Value>().await {
                Ok(j) => j,
                Err(_) => continue,
            };

            let mut audio_nodes: Vec<&serde_json::Value> = Vec::new();
            // 1. 优先提取 B 站高清无损 Hi-Res FLAC 音轨
            if let Some(flac_audio) = play_json
                .get("data")
                .and_then(|d| d.get("dash"))
                .and_then(|d| d.get("flac"))
                .and_then(|f| f.get("audio"))
            {
                audio_nodes.push(flac_audio);
            }
            // 2. 提取 Dolby 杜比全景声音轨
            if let Some(dolby_audio) = play_json
                .get("data")
                .and_then(|d| d.get("dash"))
                .and_then(|d| d.get("dolby"))
                .and_then(|f| f.get("audio"))
                .and_then(|a| a.as_array())
            {
                for a in dolby_audio {
                    audio_nodes.push(a);
                }
            }
            // 3. 提取标准 DASH 音频流，按 bandwidth 降序排序，确保优先选用 192k/320k 极高音质母带，杜绝默认 64k 劣质音频
            if let Some(audios) = play_json
                .get("data")
                .and_then(|d| d.get("dash"))
                .and_then(|d| d.get("audio"))
                .and_then(|a| a.as_array())
            {
                let mut sorted_audios: Vec<&serde_json::Value> = audios.iter().collect();
                sorted_audios.sort_by(|x, y| {
                    let bw_y = y.get("bandwidth").and_then(|b| b.as_u64()).unwrap_or(0);
                    let bw_x = x.get("bandwidth").and_then(|b| b.as_u64()).unwrap_or(0);
                    bw_y.cmp(&bw_x)
                });
                for a in sorted_audios {
                    audio_nodes.push(a);
                }
            }

            for a in audio_nodes {
                let mut urls = Vec::new();
                // 1. 优先提取 backupUrl 中的官方主干 CDN 节点
                if let Some(backups) = a.get("backupUrl").and_then(|b| b.as_array()) {
                    for b in backups {
                        if let Some(b_str) = b.as_str()
                            && (b_str.contains("bilivideo.com") || b_str.contains("akamaized.net"))
                                && !b_str.contains(":8082")
                                && !b_str.contains(":4483")
                            {
                                urls.push(b_str.to_string());
                            }
                    }
                }
                // 2. 备选 baseUrl
                if let Some(base) = a.get("baseUrl").and_then(|u| u.as_str())
                    && !base.contains(":8082") && !base.contains(":4483") && !urls.contains(&base.to_string()) {
                        urls.push(base.to_string());
                    }
                // 3. 兜底备用
                if let Some(backups) = a.get("backupUrl").and_then(|b| b.as_array()) {
                    for b in backups {
                        if let Some(b_str) = b.as_str()
                            && !urls.contains(&b_str.to_string()) {
                                urls.push(b_str.to_string());
                            }
                    }
                }

                for u in urls {
                    if let Ok(head) = client
                        .get(&u)
                        .header("Range", "bytes=0-1024")
                        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
                        .header("Referer", "https://www.bilibili.com/")
                        .timeout(std::time::Duration::from_millis(2500))
                        .send()
                        .await
                        && head.status().is_success() && media_type(&head) {
                            return Ok(u);
                        }
                }
            }
            }
        }

    Err(failure)
}

fn keyword(parsed: &ParsedSong) -> String {
    format!("{} {}", parsed.simp_main_title, parsed.simp_main_artist)
}

async fn json_response(request: reqwest::RequestBuilder) -> Result<Value, Outcome> {
    Ok(request.send().await?.error_for_status()?.json().await?)
}

async fn verified(
    client: &reqwest::Client,
    url: &str,
    duration: Option<u64>,
) -> Result<String, Outcome> {
    let parsed = reqwest::Url::parse(url).map_err(|_| Outcome::Invalid)?;
    if !matches!(parsed.scheme(), "https" | "http")
        || !parsed.domain().is_some_and(|host| {
            host == "api.i-meto.com" || host == "dl.stream.qqmusic.qq.com"
                || host.ends_with(".migu.cn") || host.ends_with(".kugou.com")
        })
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(Outcome::Invalid);
    }
    if verify_audio_url(client, url, duration).await {
        Ok(url.to_owned())
    } else {
        Err(Outcome::Unplayable)
    }
}

fn meting_link<'a>(data: &'a Value, parsed: &ParsedSong, id: &str) -> Result<&'a str, Outcome> {
    let item = data
        .as_array()
        .ok_or(Outcome::Invalid)?
        .first()
        .ok_or(Outcome::NoMatch)?;
    if !matches_recording(
        parsed,
        item["title"]
            .as_str()
            .or(item["name"].as_str())
            .unwrap_or(""),
        item["author"]
            .as_str()
            .or(item["artist"].as_str())
            .unwrap_or(""),
        0,
        None,
    ) {
        return Err(Outcome::NoMatch);
    }
    // 只接受同站签发且与本次歌曲 ID 一致的回调，不拼接或记录鉴权参数。
    let url = item["url"].as_str().ok_or(Outcome::Unplayable)?;
    let link = reqwest::Url::parse(url).map_err(|_| Outcome::Invalid)?;
    let has =
        |key: &str, expected: &str| link.query_pairs().any(|(k, v)| k == key && v == expected);
    if link.scheme() != "https"
        || link.domain() != Some("api.i-meto.com")
        || link.path() != "/meting/api"
        || !has("server", "netease")
        || !has("type", "url")
        || !has("id", id)
    {
        return Err(Outcome::Invalid);
    }
    Ok(url)
}

async fn resolve_meting(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    id: &str,
    duration: Option<u64>,
) -> Result<String, Outcome> {
    let data = json_response(client.get("https://api.i-meto.com/meting/api").query(&[
        ("server", "netease"),
        ("type", "song"),
        ("id", id),
    ]))
    .await?;
    verified(client, meting_link(&data, parsed, id)?, duration).await
}

fn migu_link(data: &Value) -> Result<&str, Outcome> {
    if seconds(&data["auditionsLength"]) > 0 {
        return Err(Outcome::Trial);
    }
    if seconds(&data["cannotCode"]) > 0 {
        return Err(Outcome::Restricted);
    }
    data["url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Outcome::Unplayable)
}

async fn resolve_from_migu(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    duration: Option<u64>,
) -> Result<String, Outcome> {
    const FILTER: &str = "{'song': 1, 'album': 0, 'singer': 0, 'tagSong': 1, 'mvSong': 0, 'bestShow': 1}";
    let songs = json_response(
        client.get("https://c.musicapp.migu.cn/v1.0/content/search_all.do")
            .query(&[
                ("text", keyword(parsed).as_str()),
                ("pageNo", "1"),
                ("pageSize", "8"),
                ("isCopyright", "1"),
                ("sort", "1"),
                ("searchSwitch", FILTER),
            ]),
    ).await?;
    let mut failure = Outcome::NoMatch;
    for song in songs["songResultData"]["result"]
        .as_array()
        .ok_or(Outcome::Invalid)?
    {
        let Some(singers) = song["singers"].as_array() else {
            continue;
        };
        let artist = singers
            .iter()
            .filter_map(|s| s["name"].as_str())
            .collect::<Vec<_>>()
            .join("/");
        if !matches_recording(
            parsed,
            song["name"].as_str().unwrap_or(""),
            &artist,
            0,
            duration,
        ) {
            continue;
        }
        let (Some(content), Some(copyright)) =
            (song["contentId"].as_str(), song["copyrightId"].as_str())
        else {
            continue;
        };
        let result = json_response(
            client
                .get("https://app.c.vip.migu.cn/strategy/pc/listen/v1.0")
                .header("Channel", "014X031")
                .query(&[
                    ("contentId", content),
                    ("copyrightId", copyright),
                    ("resourceType", "2"),
                    ("toneFlag", "PQ"),
                ]),
        )
        .await?;
        let data = &result["data"];
        if !data.is_object() {
            return Err(Outcome::Invalid);
        }
        // 搜索页没有时长，取播放响应里的录音信息再核对一次。
        let track = &data["song"];
        if track["contentId"].as_str().is_some_and(|id| id != content)
            || !matches_recording(
                parsed,
                track["songName"].as_str().unwrap_or_default(),
                &artist,
                seconds(&track["duration"]),
                duration,
            )
        {
            continue;
        }
        match migu_link(data) {
            Ok(url) => return verified(client, url, duration).await,
            Err(reason) => failure = reason,
        }
    }
    Err(failure)
}

async fn resolve_qq(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    duration: Option<u64>,
) -> Result<String, Outcome> {
    let search = json_response(
        client
            .get("https://c.y.qq.com/splcloud/fcgi-bin/smartbox_new.fcg")
            .header("Referer", "https://y.qq.com/")
            .query(&[("key", keyword(parsed).as_str()), ("format", "json")]),
    )
    .await?;
    let list = search["data"]["song"]["itemlist"]
        .as_array()
        .ok_or(Outcome::Invalid)?;
    let ids: Vec<_> = list
        .iter()
        .filter(|s| {
            matches_recording(
                parsed,
                s["name"].as_str().unwrap_or(""),
                s["singer"].as_str().unwrap_or(""),
                seconds(&s["interval"]),
                duration,
            )
        })
        .filter_map(|s| s["mid"].as_str())
        .filter(|s| !s.is_empty())
        .take(3)
        .collect();
    if ids.is_empty() {
        return Err(Outcome::NoMatch);
    }
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).map_err(|_| Outcome::Invalid)?;
    let request = serde_json::json!({
        "comm":{"ct":24,"cv":0},
        "req_1":{"module":"vkey.GetVkeyServer","method":"CgiGetVkey",
            "param":{"guid":u32::from_le_bytes(bytes).to_string(),"songmid":ids,
                "songtype":vec![0;ids.len()],"uin":"0","loginflag":0,"platform":"20"}}
    });
    let response = json_response(
        client
            .post("https://u.y.qq.com/cgi-bin/musicu.fcg")
            .header("Referer", "https://y.qq.com/")
            .json(&request),
    )
    .await?;
    let items = response["req_1"]["data"]["midurlinfo"]
        .as_array()
        .ok_or(Outcome::Invalid)?;
    for item in items {
        let Some(path) = item["purl"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if item["songmid"]
            .as_str()
            .is_some_and(|mid| !ids.contains(&mid))
            || path.starts_with("RS02")
        {
            continue;
        }
        let url = format!(
            "https://dl.stream.qqmusic.qq.com/{}",
            path.trim_start_matches('/')
        );
        return verified(client, &url, duration).await;
    }
    Err(Outcome::Restricted)
}

async fn resolve_from_kugou(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    let result = json_response(
        client
            .get("https://songsearch.kugou.com/song_search_v2")
            .query(&[
                ("keyword", keyword(parsed).as_str()),
                ("page", "1"),
                ("pagesize", "10"),
            ]),
    )
    .await?;
    let songs = result["data"]["lists"].as_array().ok_or(Outcome::Invalid)?;
    let mut failure = Outcome::NoMatch;
    for song in songs {
        if !matches_recording(
            parsed,
            song["SongName"].as_str().unwrap_or(""),
            song["SingerName"].as_str().unwrap_or(""),
            seconds(&song["Duration"]),
            target_dur,
        ) {
            continue;
        }
        let Some(hash) = ["FileHash", "HQFileHash", "SQFileHash"]
            .into_iter()
            .filter_map(|field| song[field].as_str())
            .find(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            continue;
        };
        let hash = hash.to_ascii_lowercase();
        let key = format!("{:x}", Md5::digest(format!("{hash}kgcloudv2").as_bytes()));
        let album = seconds(&song["AlbumID"]).to_string();
        let response = json_response(client.get("https://trackercdn.kugou.com/i/v2/").query(&[
            ("key", key.as_str()),
            ("hash", &hash),
            ("appid", "1005"),
            ("pid", "2"),
            ("cmd", "25"),
            ("behavior", "play"),
            ("album_id", &album),
        ]))
        .await?;
        if !duration_matches(seconds(&response["timeLength"]), target_dur) {
            continue;
        }
        failure = Outcome::Restricted;
        if let Some(urls) = response["url"].as_array() {
            for url in urls.iter().filter_map(Value::as_str).take(2) {
                match verified(client, url, target_dur).await {
                    Ok(url) => return Ok(url),
                    Err(reason) => failure = reason,
                }
            }
        }
    }
    Err(failure)
}

static CLIENT: LazyLock<Option<reqwest::Client>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(4))
        .build().ok()
});

enum Provider {
    Mirror(String),
    Meting(String),
    Qq,
    Kuwo,
    Bilibili,
    Migu,
    Kugou,
}

pub async fn resolve_source(
    title: &str,
    artist: &str,
    duration: Option<u64>,
    song_id: &str,
    proxy: Option<&ProxyServer>,
) -> Option<String> {
    resolve_named_source(title, artist, duration, song_id, proxy)
        .await
        .map(|(_, url)| url)
}

pub async fn resolve_named_source(
    title: &str,
    artist: &str,
    duration: Option<u64>,
    song_id: &str,
    proxy: Option<&ProxyServer>,
) -> Option<(&'static str, String)> {
    let client = CLIENT.as_ref()?;
    let parsed = parse_song_query(title, artist);
    let id = urlencoding::encode(song_id);
    use Provider::*;
    let mut providers = vec![
        ("Kuwo / Bodian", Kuwo),
        ("Migu", Migu),
        ("Kugou", Kugou),
        ("QQ Music", Qq),
        ("Meting", Meting(song_id.to_owned())),
        ("Bilibili", Bilibili),
        (
            "Byfuns",
            Mirror(format!("https://api.byfuns.top/1/?id={id}&level=lossless")),
        ),
        (
            "Injahow",
            Mirror(format!("https://api.injahow.cn/meting/?type=url&id={id}")),
        ),
        (
            "Baka",
            Mirror(format!(
                "https://api.baka.plus/meting/?type=url&id={id}&br=999"
            )),
        ),
        (
            "Bikonoo",
            Mirror(format!(
                "https://ncm.bikonoo.com/api/163_music.php?ids={id}&level=lossless&type=json"
            )),
        ),
        (
            "Qijieya",
            Mirror(format!("https://api.qijieya.cn/meting/?type=url&id={id}")),
        ),
        (
            "GD Studio",
            Mirror(format!(
                "https://music-api.gdstudio.xyz/api.php?types=url&source=netease&id={id}&br=999"
            )),
        ),
    ];
    let stats = source_health::snapshot();
    providers.retain(|(name, provider)| {
        (proxy.is_some() || !matches!(provider, Bilibili))
            && source_health::priority(stats.get(name)).is_some()
    });
    providers.sort_by_key(|(name, _)| source_health::priority(stats.get(name)));
    let mut probes = tokio::task::JoinSet::new();
    // 每批两路错峰启动，最晚一路 1 秒即可开始。只在主任务为胜出的地址签发代理。
    for (index, (name, provider)) in providers.into_iter().enumerate() {
        let query = parsed.clone();
        probes.spawn(async move {
            if index >= 2 {
                tokio::time::sleep(Duration::from_millis(200 * (index as u64 / 2))).await;
            }
            let started = Instant::now();
            let video = matches!(provider, Bilibili);
            let limit = match provider {
                Kuwo | Bilibili | Meting(_) => 4000,
                _ => 2500,
            };
            let result = timeout(Duration::from_millis(limit), async {
                match provider {
                    Meting(id) => resolve_meting(client, &query, &id, duration).await,
                    Qq => resolve_qq(client, &query, duration).await,
                    Mirror(ep) => query_single_ncm_endpoint(client, &ep, duration).await,
                    Kuwo => resolve_from_bodian_and_kuwo(client, &query, duration).await,
                    Bilibili => resolve_from_bilibili(client, &query, duration).await,
                    Migu => resolve_from_migu(client, &query, duration).await,
                    Kugou => resolve_from_kugou(client, &query, duration).await,
                }
            })
            .await
            .unwrap_or(Err(Outcome::Timeout));
            (name, video, started.elapsed(), result)
        });
    }
    while let Some(task) = probes.join_next().await {
        let Ok((name, video, elapsed, result)) = task else {
            continue;
        };
        let playable = result.and_then(|url| {
            if video {
                proxy.and_then(|p| p.proxy_url(&url, Some("https://www.bilibili.com/")))
            } else {
                ensure_safe_https_or_proxy(&url, proxy)
            }
            .ok_or(Outcome::Unplayable)
        });
        source_health::record(
            name,
            playable.as_ref().err().copied().unwrap_or(Outcome::Ready),
            elapsed,
            true,
        );
        if let Ok(url) = playable {
            return Some((name, url));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_trial_and_mismatched_callback() {
        use serde_json::json;
        assert_eq!(migu_link(&json!({"auditionsLength":"60","url":"sample"})), Err(Outcome::Trial));
        assert_eq!(migu_link(&json!({"cannotCode":440013})), Err(Outcome::Restricted));
        assert_eq!(migu_link(&json!({"url":"available"})), Ok("available"));
        let song = parse_song_query("示例", "歌手");
        let url = "https://api.i-meto.com/meting/api?type=url&server=netease&id=123&auth=test";
        let mut response = json!([{"title":"示例","author":"歌手","url":url}]);
        assert_eq!(meting_link(&response, &song, "123"), Ok(url));
        assert_eq!(meting_link(&response, &song, "42"), Err(Outcome::Invalid));
        response[0]["url"] = json!(url.replace("api.i-meto.com", "localhost"));
        assert_eq!(meting_link(&response, &song, "123"), Err(Outcome::Invalid));
    }

    #[test]
    fn recording_requires_artist_version_and_duration() {
        let q = parse_song_query("說好不哭", "周杰倫 / 阿信");
        assert!(matches_recording(&q, "说好不哭", "周杰伦", 201, Some(200)));
        assert!(!matches_recording(&q, "说好不哭", "别人", 200, Some(200)));
        assert!(!matches_recording(&q, "说好不哭", "阿信", 180, Some(200)));
        for tag in ["Live", "伴奏", "翻唱", "Remix", "Acoustic"] {
            assert!(!matches_recording(
                &q,
                &format!("说好不哭 ({tag})"),
                "阿信",
                200,
                Some(200)
            ));
        }
        let short = parse_song_query("Alive", "A");
        assert!(!short.is_live);
        assert!(matches_recording(&short, "Alive", "A", 31, Some(30)));
    }
}
