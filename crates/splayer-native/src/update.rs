//! 桌面端和 Android 版本检测和更新资产下载客户端。

use splayer_core::update::{
    RELEASES_API_URL, ReleaseAsset, ReleaseInfo, is_trusted_asset_url, pick_best_release_from_json,
};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// 返回当前平台优先使用的完整安装包名称。
pub fn preferred_asset_name(version: &str) -> String {
    let version = version.trim_start_matches('v');
    #[cfg(target_os = "windows")]
    {
        return format!("Rplayer-v{version}-windows-x86_64-setup.exe");
    }
    #[cfg(target_os = "macos")]
    {
        return format!("Rplayer-v{version}-macos-arm64.zip");
    }
    #[cfg(target_os = "linux")]
    {
        let arch = match std::env::consts::ARCH {
            "aarch64" => "aarch64",
            _ => "x86_64",
        };
        let extension = if is_dpkg_managed_install() {
            "deb"
        } else {
            "tar.gz"
        };
        return format!("Rplayer-v{version}-linux-{arch}.{extension}");
    }
    #[cfg(target_os = "android")]
    {
        return android_asset_name(version, std::env::consts::ARCH);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux", target_os = "android")))]
    {
        format!("Rplayer-v{version}")
    }
}

// 官网与历史发布包使用同一文件名，签名由发布流程单独校验。
#[cfg(any(target_os = "android", test))]
fn android_asset_name(version: &str, arch: &str) -> String {
    let abi = match arch {
        "aarch64" => "arm64-v8a",
        other => other,
    };
    format!("Rplayer-v{version}-android-{abi}-test.apk")
}

#[cfg(target_os = "linux")]
fn is_dpkg_managed_install() -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    std::process::Command::new("dpkg-query")
        .arg("-S")
        .arg(executable)
        .output()
        .is_ok_and(|result| result.status.success())
}

/// 解析发布包中的 SHA-256 清单，只接受标准的 64 位十六进制摘要。
pub fn parse_sha256sums(text: &str) -> Result<HashMap<String, String>, String> {
    let mut entries = HashMap::new();
    for (line_no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((hash, name)) = line.split_once(char::is_whitespace) else {
            return Err(format!("SHA256SUMS 第 {} 行格式无效", line_no + 1));
        };
        let hash = hash.trim();
        let name = name.trim().trim_start_matches('*');
        if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) || name.is_empty() {
            return Err(format!("SHA256SUMS 第 {} 行内容无效", line_no + 1));
        }
        entries.insert(name.to_string(), hash.to_ascii_lowercase());
    }
    Ok(entries)
}

/// 下载可信 Release 资产到临时路径，并在写入过程中计算摘要。
pub async fn download_asset_to_file<F>(
    asset: &ReleaseAsset,
    destination: &Path,
    expected_sha256: Option<&str>,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    if !is_trusted_asset_url(&asset.url) {
        return Err("更新资产地址不受信任".into());
    }
    // 摘要文件会一次性读入内存，不能沿用安装包的体积上限。
    let limit = if asset.is_checksum_manifest() { 256 * 1024 } else { MAX_DOWNLOAD_BYTES };
    if asset.size > limit {
        return Err("更新文件超过大小上限".into());
    }
    if let Some(expected) = expected_sha256
        && (expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return Err("更新摘要格式无效".into());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("Rplayer/{version}", version = env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("无法初始化下载客户端: {e}"))?;
    let mut response = client
        .get(&asset.url)
        .header(reqwest::header::ACCEPT, "application/octet-stream")
        .send()
        .await
        .map_err(|e| format!("下载更新失败: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("下载更新失败，HTTP {}", response.status().as_u16()));
    }
    let total = response.content_length().or((asset.size > 0).then_some(asset.size));
    if total.is_some_and(|size| size > limit) {
        return Err("更新文件超过大小上限".into());
    }

    let mut created = false;
    let result = async {
        let mut file = tokio::fs::File::create(destination)
            .await
            .map_err(|e| format!("无法创建更新临时文件: {e}"))?;
        created = true;
        let mut hasher = Sha256::new();
        let mut downloaded = 0u64;
        loop {
            let chunk = response
                .chunk()
                .await
                .map_err(|e| format!("读取更新文件失败: {e}"))?;
            let Some(chunk) = chunk else { break };
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if downloaded > limit {
                return Err("更新文件超过大小上限".into());
            }
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("保存更新文件失败: {e}"))?;
            on_progress(downloaded, total);
        }
        file.flush()
            .await
            .map_err(|e| format!("写入更新文件失败: {e}"))?;

        let actual = hex::encode(hasher.finalize());
        if let Some(expected) = expected_sha256
            && !actual.eq_ignore_ascii_case(expected.trim())
        {
            return Err("更新文件 SHA-256 校验失败".into());
        }
        Ok(downloaded)
    }
    .await;
    if created && result.is_err() {
        let _ = tokio::fs::remove_file(destination).await;
    }
    result
}

/// 下载一个发布版本的目标包并按同一 Release 的 SHA256SUMS 校验。
pub async fn download_release_asset<F>(
    info: &ReleaseInfo,
    destination: &Path,
    on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    let target_name = preferred_asset_name(&info.version);
    let target = info
        .asset(&target_name)
        .ok_or_else(|| format!("发布版本缺少当前平台资产 {target_name}"))?;
    let sums = info
        .assets
        .iter()
        .find(|asset| asset.is_checksum_manifest())
        .ok_or_else(|| "发布版本缺少 SHA256SUMS".to_string())?;

    let manifest_path = destination.with_extension("SHA256SUMS.part");
    let result = async {
        download_asset_to_file(sums, &manifest_path, None, |_, _| {}).await?;
        let manifest = tokio::fs::read(&manifest_path)
            .await
            .map_err(|e| format!("读取 SHA256SUMS 失败: {e}"))?;
        let entries = parse_sha256sums(
            std::str::from_utf8(&manifest).map_err(|_| "SHA256SUMS 不是有效文本".to_string())?,
        )?;
        let expected = entries
            .get(&target.name)
            .ok_or_else(|| format!("SHA256SUMS 缺少资产 {}", target.name))?;
        download_asset_to_file(target, destination, Some(expected), on_progress).await
    }
    .await;
    let _ = tokio::fs::remove_file(&manifest_path).await;
    result
}

/// 查询 GitHub Releases 并按当前通道筛选更高版本。
pub async fn check_for_updates(
    current_version: &str,
    include_beta: bool,
) -> Result<Option<ReleaseInfo>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("Rplayer/{current_version}"))
        .build()
        .map_err(|e| format!("无法初始化网络客户端: {e}"))?;
    let mut response = client
        .get(RELEASES_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("网络请求失败: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("读取响应失败: {e}"))? {
        if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
            return Err("更新响应体积超出上限".into());
        }
        body.extend_from_slice(&chunk);
    }
    let json = std::str::from_utf8(&body).map_err(|_| "更新响应不是有效文本".to_string())?;
    pick_best_release_from_json(json, current_version, include_beta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_apks_match_the_release_abi_and_channel() {
        assert_eq!(
            android_asset_name("0.2.2", "aarch64"),
            "Rplayer-v0.2.2-android-arm64-v8a-test.apk"
        );
        assert_eq!(
            android_asset_name("0.2.3-beta.1", "x86_64"),
            "Rplayer-v0.2.3-beta.1-android-x86_64-test.apk"
        );
        assert_ne!(android_asset_name("1.0.0", "arm"), android_asset_name("1.0.0", "aarch64"));
    }

    #[test]
    fn parses_checksum_manifest_and_rejects_invalid_rows() {
        let manifest = format!(
            "{}  Rplayer-v0.2.2-linux-x86_64.tar.gz\n{} *Rplayer-v0.2.2-windows-x86_64-setup.exe\n",
            "a".repeat(64),
            "B".repeat(64)
        );
        let entries = parse_sha256sums(&manifest).unwrap();
        assert_eq!(entries["Rplayer-v0.2.2-linux-x86_64.tar.gz"], "a".repeat(64));
        assert_eq!(
            entries["Rplayer-v0.2.2-windows-x86_64-setup.exe"],
            "b".repeat(64)
        );
        assert!(parse_sha256sums("bad line").is_err());
    }

    #[test]
    fn accepts_only_release_asset_urls() {
        assert!(is_trusted_asset_url(
            "https://github.com/2716190547/Rplayer/releases/download/v0.2.2/file.zip"
        ));
        assert!(!is_trusted_asset_url("https://evil.example/file.zip"));
    }
}
