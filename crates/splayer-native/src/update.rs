//! 桌面端版本检测客户端（仅查询 GitHub Releases API，不执行未签名自动安装）。

use splayer_core::update::{RELEASES_API_URL, ReleaseInfo, pick_best_release_from_json};
use std::time::Duration;

const MAX_RESPONSE_BYTES: usize = 512 * 1024;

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
    let response = client
        .get(RELEASES_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("网络请求失败: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Err("更新响应体积超出上限".into());
    }
    pick_best_release_from_json(&body, current_version, include_beta)
}
