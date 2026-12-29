use crate::proxy::ProxyServer;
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
        || target
            .is_some_and(|t| t > 0 && seconds > 0 && seconds.abs_diff(t) > (t / 20).clamp(3, 12))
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
    for keyword in &search_queries {
        let search_url = format!(
            "https://api.bilibili.com/x/web-interface/search/type?search_type=video&keyword={}&page=1",
            urlencoding::encode(keyword)
        );

        let mut buvid_hasher = Md5::new();
        buvid_hasher.update(format!("splayer_{}", parsed.simp_main_title).as_bytes());
        let buvid = format!("{:x}infoc", buvid_hasher.finalize());
        let cookie = format!("buvid3={}; b_nut=1700000000; CURRENT_FNVAL=4048", buvid);

        let search_res = client
            .get(&search_url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
            .header("Referer", "https://www.bilibili.com/")
            .header("Cookie", cookie)
            .timeout(std::time::Duration::from_millis(3000))
            .send()
            .await?.error_for_status()?;
        let json = search_res.json::<serde_json::Value>().await?;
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

/// 4. 咪咕音乐备用源引擎
async fn resolve_from_migu(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    let mut failure = Outcome::NoMatch;
    let keyword = format!("{} {}", parsed.simp_main_title, parsed.simp_main_artist);
    let search_url = format!(
        "https://m.music.migu.cn/migu/remoting/scr_search_tag?rows=5&type=2&keyword={}&pgc=1",
        urlencoding::encode(&keyword)
    );

    let res = client
        .get(&search_url)
        .header("Referer", "https://m.music.migu.cn")
        .header(
            "User-Agent",
            "Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X)",
        )
        .timeout(std::time::Duration::from_millis(2500))
        .send()
        .await?
        .error_for_status()?;

    let val = res.json::<serde_json::Value>().await?;
    let musics = val["musics"].as_array().ok_or(Outcome::Invalid)?;

    for m in musics {
        let title = m["songName"]
            .as_str()
            .or_else(|| m["name"].as_str())
            .unwrap_or("");
        let artist = m["singerName"]
            .as_str()
            .or_else(|| m["singer"].as_str())
            .unwrap_or("");
        if !matches_recording(parsed, title, artist, seconds(&m["duration"]), target_dur) {
            continue;
        }
        failure = Outcome::Unplayable;
        if let Some(mp3) = m.get("mp3").and_then(|v| v.as_str())
            && mp3.starts_with("http")
            && verify_audio_url(client, mp3, target_dur).await
        {
            return Ok(mp3.to_string());
        }
    }

    Err(failure)
}

/// 5. 酷狗音乐备用源引擎
async fn resolve_from_kugou(
    client: &reqwest::Client,
    parsed: &ParsedSong,
    target_dur: Option<u64>,
) -> Result<String, Outcome> {
    let mut failure = Outcome::NoMatch;
    let keyword = format!("{} {}", parsed.simp_main_title, parsed.simp_main_artist);
    let search_url = format!(
        "https://mobilecdn.kugou.com/api/v3/search/song?keyword={}&page=1&pagesize=5",
        urlencoding::encode(&keyword)
    );

    let res = client
        .get(&search_url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .timeout(std::time::Duration::from_millis(2500))
        .send()
        .await?
        .error_for_status()?;

    let val = res.json::<serde_json::Value>().await?;
    let lists = val["data"]["info"].as_array().ok_or(Outcome::Invalid)?;

    for song in lists {
        let (artist, title) = song["filename"]
            .as_str()
            .and_then(|f| f.split_once(" - "))
            .unwrap_or_default();
        if !matches_recording(
            parsed,
            song["songname"].as_str().unwrap_or(title),
            song["singername"].as_str().unwrap_or(artist),
            seconds(&song["duration"]),
            target_dur,
        ) {
            continue;
        }
        failure = Outcome::Unplayable;
        let hash = song
            .get("320hash")
            .or_else(|| song.get("sqhash"))
            .or_else(|| song.get("hash"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let album_id = song.get("album_id").and_then(|v| v.as_str()).unwrap_or("0");
        if hash.is_empty() {
            continue;
        }

        let mut hasher = Md5::new();
        hasher.update(format!("{}kgcloudv2", hash.to_lowercase()).as_bytes());
        let key = format!("{:x}", hasher.finalize());

        let play_url = format!(
            "https://trackercdn.kugou.com/i/v2/?key={}&hash={}&appid=1005&pid=2&cmd=25&behavior=play&album_id={}",
            key,
            hash.to_lowercase(),
            album_id
        );

        if let Ok(play_res) = client
            .get(&play_url)
            .timeout(std::time::Duration::from_millis(2000))
            .send()
            .await
            && let Ok(play_val) = play_res.json::<serde_json::Value>().await
            && let Some(urls) = play_val.get("url").and_then(|u| u.as_array())
        {
            for u in urls {
                if let Some(u_str) = u.as_str()
                    && u_str.starts_with("http")
                    && verify_audio_url(client, u_str, target_dur).await
                {
                    return Ok(u_str.to_string());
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
    let client = CLIENT.as_ref()?;
    let parsed = parse_song_query(title, artist);
    let id = urlencoding::encode(song_id);
    use Provider::*;
    let mut providers = vec![
        ("Kuwo / Bodian", Kuwo),
        (
            "Byfuns",
            Mirror(format!("https://api.byfuns.top/1/?id={id}&level=lossless")),
        ),
        (
            "Injahow",
            Mirror(format!("https://api.injahow.cn/meting/?type=url&id={id}")),
        ),
        ("Bilibili", Bilibili),
        (
            "Baka",
            Mirror(format!(
                "https://api.baka.plus/meting/?type=url&id={id}&br=999"
            )),
        ),
        ("Migu", Migu),
        (
            "Bikonoo",
            Mirror(format!(
                "https://ncm.bikonoo.com/api/163_music.php?ids={id}&level=lossless&type=json"
            )),
        ),
        ("Kugou", Kugou),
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
    // 每批两路错峰启动，最晚一路 800ms 即可开始。只在主任务为胜出的地址签发代理。
    for (index, (name, provider)) in providers.into_iter().enumerate() {
        let query = parsed.clone();
        probes.spawn(async move {
            if index >= 2 {
                tokio::time::sleep(Duration::from_millis(200 * (index as u64 / 2))).await;
            }
            let started = Instant::now();
            let video = matches!(provider, Bilibili);
            let limit = match provider {
                Kuwo | Bilibili => 4000,
                _ => 2500,
            };
            let result = timeout(Duration::from_millis(limit), async {
                match provider {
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
            return Some(url);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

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
