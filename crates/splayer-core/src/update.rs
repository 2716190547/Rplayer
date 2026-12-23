//! 跨平台更新版本号解析、通道筛选与 GitHub Releases 响应解析（无宿主或网络依赖）。

use serde::{Deserialize, Serialize};

pub const REPO_URL: &str = "https://github.com/2716190547/Rplayer";
pub const RELEASES_URL: &str = "https://github.com/2716190547/Rplayer/releases";
pub const LATEST_RELEASE_URL: &str =
    "https://github.com/2716190547/Rplayer/releases/latest";
pub const LICENSE_URL: &str = "https://github.com/2716190547/Rplayer/blob/main/LICENSE";
pub const WEBSITE_EN: &str = "https://2716190547.github.io/Rplayer/";
pub const WEBSITE_ZH_CN: &str = "https://2716190547.github.io/Rplayer/zh-cn/";
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/2716190547/Rplayer/releases?per_page=20";

/// 根据界面语言返回对应的官网入口。
pub fn website_url(zh: bool) -> &'static str {
    if zh { WEBSITE_ZH_CN } else { WEBSITE_EN }
}

/// 精简后的 SemVer 2.0 版本号（拒绝 build metadata，避免更新比较歧义）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Vec<PreId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreId {
    Num(u64),
    Alpha(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => a.cmp(b),
            (Self::Num(_), Self::Alpha(_)) => Ordering::Less,
            (Self::Alpha(_), Self::Num(_)) => Ordering::Greater,
            (Self::Alpha(a), Self::Alpha(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => {}
            ord => return ord,
        }
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                    match a.cmp(b) {
                        Ordering::Equal => {}
                        ord => return ord,
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        }
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_numeric_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if part.len() > 1 && part.starts_with('0') {
        return None;
    }
    part.parse().ok()
}

/// 解析 `0.2.0` 或 `v0.2.0-beta.1` 格式的语义化版本号。
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
    if without_v.contains('+') {
        return None;
    }
    let (core, pre_raw) = match without_v.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (without_v, None),
    };
    let mut nums = core.split('.');
    let major = parse_numeric_part(nums.next()?)?;
    let minor = parse_numeric_part(nums.next()?)?;
    let patch = parse_numeric_part(nums.next()?)?;
    if nums.next().is_some() {
        return None;
    }
    let mut pre = Vec::new();
    if let Some(pre_str) = pre_raw {
        if pre_str.is_empty() {
            return None;
        }
        for id in pre_str.split('.') {
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return None;
            }
            if id.bytes().all(|b| b.is_ascii_digit()) {
                pre.push(PreId::Num(parse_numeric_part(id)?));
            } else {
                pre.push(PreId::Alpha(id.to_string()));
            }
        }
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

/// 判断候选版本在指定通道下是否严格高于当前版本。
/// 关闭 Beta 时拒绝预发布候选，但仍允许当前处于测试版的用户升级到更高正式版。
pub fn is_newer_for_channel(
    current: &str,
    candidate: &str,
    candidate_is_prerelease: bool,
    include_beta: bool,
) -> bool {
    let Some(cur) = parse_semver(current) else {
        return false;
    };
    let Some(cand) = parse_semver(candidate) else {
        return false;
    };
    let is_pre = candidate_is_prerelease || !cand.pre.is_empty();
    if !include_beta && is_pre {
        return false;
    }
    cand > cur
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

impl ReleaseAsset {
    pub fn is_checksum_manifest(&self) -> bool {
        self.name == "SHA256SUMS"
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub url: String,
    pub is_prerelease: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    pub fn asset(&self, name: &str) -> Option<&ReleaseAsset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

#[derive(Debug, Deserialize)]
struct GithubReleaseDto {
    tag_name: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAssetDto>,
}

#[derive(Debug, Deserialize)]
struct GithubAssetDto {
    name: Option<String>,
    browser_download_url: Option<String>,
    #[serde(default)]
    size: u64,
}

fn safe_release_url(raw: Option<&str>, tag: &str) -> String {
    let fallback = format!("{RELEASES_URL}/tag/{tag}");
    let Some(url) = raw.map(str::trim) else {
        return fallback;
    };
    if url.starts_with("https://github.com/2716190547/Rplayer/releases/")
        && !url
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        url.to_string()
    } else {
        fallback
    }
}

pub fn is_trusted_asset_url(raw: &str) -> bool {
    let url = raw.trim();
    if url.starts_with("https://github.com/2716190547/Rplayer/releases/download/")
        && !url
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        true
    } else {
        false
    }
}

fn safe_asset_url(raw: Option<&str>) -> Option<String> {
    let url = raw?.trim();
    is_trusted_asset_url(url).then(|| url.to_string())
}

/// 从 GitHub Releases API 列表中筛选当前通道最高的可升级版本。
pub fn pick_best_release_from_json(
    json: &str,
    current_version: &str,
    include_beta: bool,
) -> Result<Option<ReleaseInfo>, String> {
    let list: Vec<GithubReleaseDto> =
        serde_json::from_str(json).map_err(|e| format!("invalid releases JSON: {e}"))?;
    let mut best: Option<(SemVer, ReleaseInfo)> = None;
    for item in list {
        if item.draft {
            continue;
        }
        let Some(tag_raw) = item.tag_name else {
            continue;
        };
        let tag = tag_raw.trim();
        let Some(parsed) = parse_semver(tag) else {
            continue;
        };
        let is_prerelease = item.prerelease || !parsed.pre.is_empty();
        if !is_newer_for_channel(current_version, tag, is_prerelease, include_beta) {
            continue;
        }
        let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
        let url = safe_release_url(item.html_url.as_deref(), tag);
        let assets = item
            .assets
            .into_iter()
            .filter_map(|asset| {
                let name = asset.name?.trim().to_string();
                if name.is_empty() || name.contains('/') || name.contains('\\') {
                    return None;
                }
                Some(ReleaseAsset {
                    name,
                    url: safe_asset_url(asset.browser_download_url.as_deref())?,
                    size: asset.size,
                })
            })
            .collect();
        let replace = best.as_ref().is_none_or(|(best_ver, _)| parsed > *best_ver);
        if replace {
            best = Some((
                parsed,
                ReleaseInfo {
                    tag: tag.to_string(),
                    version,
                    url,
                    is_prerelease,
                    assets,
                },
            ));
        }
    }
    Ok(best.map(|(_, info)| info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_rejects_leading_zeros_build_metadata_and_bad_prerelease() {
        assert!(parse_semver("0.2.0").is_some());
        assert!(parse_semver("v0.2.0-beta.1").is_some());
        assert!(parse_semver("0.2.0-beta.01").is_none());
        assert!(parse_semver("0.2.0+build.1").is_none());
        assert!(parse_semver("0.2.0-").is_none());
        assert!(parse_semver("0.2").is_none());
        assert!(parse_semver("01.2.3").is_none());
    }

    #[test]
    fn beta_updates_are_opt_in_and_stable_supersedes_beta() {
        assert!(!is_newer_for_channel("0.2.0", "0.2.1-beta.1", false, false));
        assert!(!is_newer_for_channel("0.2.0", "0.2.1", true, false));
        assert!(is_newer_for_channel("0.2.0", "0.2.1-beta.1", true, true));
        assert!(is_newer_for_channel("0.2.0", "0.2.1", true, true));
        assert!(is_newer_for_channel(
            "0.2.1-beta.2",
            "0.2.1-beta.10",
            true,
            true
        ));
        assert!(is_newer_for_channel("0.2.1-beta.1", "0.2.1", false, false));
        assert!(!is_newer_for_channel("0.2.1", "0.2.1-beta.10", true, true));
        assert!(!is_newer_for_channel("0.2.0", "0.2.0", false, true));
    }

    #[test]
    fn picks_highest_eligible_release_and_sanitizes_url() {
        let payload = r#"[
            {"tag_name":"v0.3.0-beta.1","draft":true,"prerelease":true,"html_url":"https://github.com/2716190547/Rplayer/releases/tag/v0.3.0-beta.1"},
            {"tag_name":"v0.2.1-beta.2","draft":false,"prerelease":true,"html_url":"https://evil.example/fake","assets":[{"name":"Rplayer-v0.2.1-beta.2-windows-x86_64-setup.exe","browser_download_url":"https://github.com/2716190547/Rplayer/releases/download/v0.2.1-beta.2/Rplayer-v0.2.1-beta.2-windows-x86_64-setup.exe","size":1234},{"name":"bad.zip","browser_download_url":"https://evil.example/bad.zip","size":99}]},
            {"tag_name":"v0.2.0","draft":false,"prerelease":false,"html_url":"https://github.com/2716190547/Rplayer/releases/tag/v0.2.0"}
        ]"#;
        let stable = pick_best_release_from_json(payload, "0.1.0", false)
            .unwrap()
            .unwrap();
        assert_eq!(stable.tag, "v0.2.0");
        assert!(!stable.is_prerelease);

        let beta = pick_best_release_from_json(payload, "0.1.0", true)
            .unwrap()
            .unwrap();
        assert_eq!(beta.tag, "v0.2.1-beta.2");
        assert!(beta.is_prerelease);
        assert_eq!(
            beta.url,
            "https://github.com/2716190547/Rplayer/releases/tag/v0.2.1-beta.2"
        );
        let asset = beta
            .asset("Rplayer-v0.2.1-beta.2-windows-x86_64-setup.exe")
            .unwrap();
        assert_eq!(asset.size, 1234);
        assert!(beta.asset("bad.zip").is_none());
    }

    #[test]
    fn prerelease_flag_filters_unmarked_stable_tag_when_beta_is_off() {
        let payload = r#"[
            {"tag_name":"v0.1.0","draft":false,"prerelease":true,"html_url":"https://github.com/2716190547/Rplayer/releases/tag/v0.1.0"},
            {"tag_name":"v0.2.0","draft":false,"prerelease":true,"html_url":"https://github.com/2716190547/Rplayer/releases/tag/v0.2.0"}
        ]"#;
        assert!(
            pick_best_release_from_json(payload, "0.1.0", false)
                .unwrap()
                .is_none()
        );
        let beta = pick_best_release_from_json(payload, "0.1.0", true)
            .unwrap()
            .unwrap();
        assert_eq!(beta.tag, "v0.2.0");
    }

    #[test]
    fn website_url_switches_by_locale() {
        assert_eq!(website_url(true), WEBSITE_ZH_CN);
        assert_eq!(website_url(false), WEBSITE_EN);
    }
}
