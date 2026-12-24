//! 跨平台更新状态机与桌面端和 Android 异步版本检测、下载控制器。

use rune::Waker;
pub use splayer_core::update::{
    LATEST_RELEASE_URL, LICENSE_URL, RELEASES_URL, REPO_URL, ReleaseInfo, is_newer_for_channel,
    website_url,
};
use std::path::PathBuf;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
#[path = "updater_install.rs"]
mod install;

const INITIAL_CHECK_DELAY_MS: u64 = 30_000;
const CHECK_INTERVAL_MS: u64 = 6 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Latest,
    Available(ReleaseInfo),
    Downloading {
        info: ReleaseInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    Ready {
        info: ReleaseInfo,
        path: PathBuf,
    },
    Installing {
        info: ReleaseInfo,
    },
    Error(String),
}

pub struct UpdateEvent {
    pub serial: u64,
    pub include_beta: bool,
    pub manual: bool,
    pub result: Result<Option<ReleaseInfo>, String>,
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
#[allow(dead_code)]
enum DownloadEvent {
    Progress {
        serial: u64,
        include_beta: bool,
        downloaded: u64,
        total: Option<u64>,
    },
    Finished {
        serial: u64,
        include_beta: bool,
        info: ReleaseInfo,
        result: Result<PathBuf, String>,
    },
}

pub struct UpdateState {
    pub status: UpdateStatus,
    pub checking: bool,
    pub downloading: bool,
    pub installing: bool,
    serial: u64,
    next_check_ms: Option<u64>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    rx: Option<std::sync::mpsc::Receiver<UpdateEvent>>,
    #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
    tx: Option<std::sync::mpsc::Sender<UpdateEvent>>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    download_rx: Option<std::sync::mpsc::Receiver<DownloadEvent>>,
    #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
    download_tx: Option<std::sync::mpsc::Sender<DownloadEvent>>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            checking: false,
            downloading: false,
            installing: false,
            serial: 0,
            next_check_ms: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            rx: None,
            #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
            tx: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
            download_rx: None,
            #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
            download_tx: None,
        }
    }
}

impl UpdateState {
    fn discard_ready_file(&self) {
        if let UpdateStatus::Ready { path, .. } = &self.status {
            remove_download_file(path);
        }
    }

    pub fn cleanup_ready_package(&self) {
        self.discard_ready_file();
    }

    /// iOS 和 Web 由各自宿主或站点分发。
    pub fn supported() -> bool {
        !cfg!(any(target_arch = "wasm32", target_os = "ios"))
    }

    /// 参照 Rclash：启动 30 秒后首次静默检查，此后每 6 小时自动复查。
    pub fn schedule_startup_check(&mut self) {
        if Self::supported() {
            self.next_check_ms = Some(INITIAL_CHECK_DELAY_MS);
        }
    }

    /// 在 `poll` 中触发到期的后台静默检测，并返回下一次需要唤醒的毫秒延迟。
    pub fn poll_scheduled(&mut self, now_ms: u64, include_beta: bool, wake: &Waker) -> Option<u64> {
        let due = self.next_check_ms?;
        if !Self::supported() {
            self.next_check_ms = None;
            return None;
        }
        if now_ms < due {
            return Some(due - now_ms);
        }
        self.next_check_ms = Some(now_ms.saturating_add(CHECK_INTERVAL_MS));
        if !self.checking
            && !self.downloading
            && !self.installing
            && !matches!(
                self.status,
                UpdateStatus::Available(_) | UpdateStatus::Ready { .. }
            )
        {
            self.start_check(include_beta, false, wake.clone());
        }
        Some(CHECK_INTERVAL_MS)
    }

    pub fn start_check(&mut self, include_beta: bool, manual: bool, wake: Waker) {
        if self.installing {
            return;
        }
        if !Self::supported() {
            if manual {
                self.status = UpdateStatus::Error("请在官网或应用发布页查看新版本".into());
            }
            return;
        }
        self.discard_ready_file();
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        self.checking = true;
        if manual || !matches!(self.status, UpdateStatus::Available(_)) {
            self.status = UpdateStatus::Checking;
        }
        #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
        {
            if self.tx.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                self.tx = Some(tx);
                self.rx = Some(rx);
            }
            let Some(sender) = self.tx.clone() else {
                return;
            };
            let current = env!("CARGO_PKG_VERSION").to_string();
            let spawned = std::thread::Builder::new()
                .name("rplayer-update".into())
                .spawn(move || {
                    let result = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| format!("无法创建运行时: {e}"))
                        .and_then(|rt| {
                            rt.block_on(splayer_native::update::check_for_updates(
                                &current,
                                include_beta,
                            ))
                        });
                    let _ = sender.send(UpdateEvent {
                        serial,
                        include_beta,
                        manual,
                        result,
                    });
                    wake();
                });
            if let Err(err) = spawned {
                self.checking = false;
                if manual {
                    self.status = UpdateStatus::Error(err.to_string());
                } else {
                    self.status = UpdateStatus::Idle;
                }
            }
        }
        #[cfg(any(test, target_arch = "wasm32", target_os = "ios"))]
        let _ = (serial, include_beta, manual, wake);
    }

    /// 下载已发现的当前平台资产，并在完成后保留经过 SHA-256 校验的临时文件。
    pub fn start_download(&mut self, info: ReleaseInfo, include_beta: bool, wake: Waker) {
        if !Self::supported() || self.downloading || self.installing {
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        self.checking = false;
        self.downloading = true;
        self.status = UpdateStatus::Downloading {
            info: info.clone(),
            downloaded: 0,
            total: None,
        };
        #[cfg(all(not(test), not(any(target_arch = "wasm32", target_os = "ios"))))]
        {
            if self.download_tx.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                self.download_tx = Some(tx);
                self.download_rx = Some(rx);
            }
            let Some(sender) = self.download_tx.clone() else {
                self.downloading = false;
                self.status = UpdateStatus::Error("无法创建更新下载通道".into());
                return;
            };
            let asset_name = splayer_native::update::preferred_asset_name(&info.version);
            let nonce = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                Ok(duration) => duration.as_nanos(),
                Err(err) => {
                    self.downloading = false;
                    self.status = UpdateStatus::Error(format!("无法创建更新下载目录: {err}"));
                    return;
                }
            };
            let Some(root) = download_root() else {
                self.downloading = false;
                self.status = UpdateStatus::Error("无法访问应用的更新缓存目录".into());
                return;
            };
            let download_dir = root.join(format!(
                "rplayer-update-download-{}-{serial}-{nonce}",
                std::process::id()
            ));
            if let Err(err) = std::fs::create_dir(&download_dir) {
                self.downloading = false;
                self.status = UpdateStatus::Error(format!("无法创建更新下载目录: {err}"));
                return;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Err(err) =
                    std::fs::set_permissions(&download_dir, std::fs::Permissions::from_mode(0o700))
                {
                    let _ = std::fs::remove_dir(&download_dir);
                    self.downloading = false;
                    self.status = UpdateStatus::Error(format!("无法设置更新下载目录权限: {err}"));
                    return;
                }
            }
            let path = download_dir.join(asset_name);
            let worker_path = path.clone();
            let progress_wake = wake.clone();
            let spawned = std::thread::Builder::new()
                .name("rplayer-update-download".into())
                .spawn(move || {
                    let result = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| format!("无法创建下载运行时: {e}"))
                        .and_then(|rt| {
                            let mut last_progress = std::time::Instant::now();
                            rt.block_on(splayer_native::update::download_release_asset(
                                &info,
                                &worker_path,
                                |downloaded, total| {
                                    if Some(downloaded) != total
                                        && last_progress.elapsed().as_millis() < 150
                                    {
                                        return;
                                    }
                                    last_progress = std::time::Instant::now();
                                    let _ = sender.send(DownloadEvent::Progress {
                                        serial,
                                        include_beta,
                                        downloaded,
                                        total,
                                    });
                                    progress_wake();
                                },
                            ))
                        })
                        .map(|_| worker_path.clone());
                    if result.is_err() {
                        remove_download_file(&worker_path);
                    }
                    if sender
                        .send(DownloadEvent::Finished {
                            serial,
                            include_beta,
                            info,
                            result,
                        })
                        .is_err()
                    {
                        remove_download_file(&worker_path);
                    }
                    wake();
                });
            if let Err(err) = spawned {
                self.downloading = false;
                self.status = UpdateStatus::Error(err.to_string());
                remove_download_file(&path);
            }
        }
        #[cfg(any(test, target_arch = "wasm32", target_os = "ios"))]
        let _ = (serial, include_beta, info, wake);
    }

    /// 启动平台安装辅助进程，等待当前应用退出后替换安装文件并重新启动。
    pub fn start_install(&mut self) -> Result<(), String> {
        if self.installing {
            return Err("更新安装已在进行中".into());
        }
        #[cfg(target_os = "android")]
        {
            let UpdateStatus::Ready { info, path } = &self.status else {
                return Err("当前没有可安装的更新".into());
            };
            // 用户可以在系统设置或安装确认页取消，返回后仍可重试同一份已校验的包。
            let result = crate::android::install_update(path, &info.version);
            if result.is_err() {
                remove_download_file(path);
            }
            result
        }
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            let (info, path) = match &self.status {
                UpdateStatus::Ready { info, path } => (info.clone(), path.clone()),
                _ => return Err("当前没有可安装的更新".into()),
            };
            if let Err(err) = install::start(&path, &info.url) {
                remove_download_file(&path);
                return Err(err);
            }
            self.installing = true;
            self.status = UpdateStatus::Installing { info };
            Ok(())
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
        Err("当前平台不支持应用内安装更新".into())
    }

    pub fn on_channel_changed(&mut self, include_beta: bool) {
        if self.installing {
            return;
        }
        self.discard_ready_file();
        if let UpdateStatus::Available(info) = &self.status
            && !is_newer_for_channel(
                env!("CARGO_PKG_VERSION"),
                &info.tag,
                info.is_prerelease,
                include_beta,
            )
        {
            self.status = UpdateStatus::Idle;
        }
        // 作废仍在飞行的旧通道请求，避免切回正式版后又被测试版响应覆盖。
        self.serial = self.serial.wrapping_add(1);
        self.checking = false;
        self.downloading = false;
        if !matches!(self.status, UpdateStatus::Available(_)) {
            self.status = UpdateStatus::Idle;
        }
    }

    #[cfg_attr(any(target_arch = "wasm32", target_os = "ios"), allow(dead_code))]
    fn apply_event(&mut self, evt: UpdateEvent, current_include_beta: bool) -> bool {
        if evt.serial != self.serial || evt.include_beta != current_include_beta {
            return false;
        }
        self.discard_ready_file();
        self.checking = false;
        self.status = match evt.result {
            Ok(Some(info)) => UpdateStatus::Available(info),
            Ok(None) => {
                if evt.manual {
                    UpdateStatus::Latest
                } else {
                    UpdateStatus::Idle
                }
            }
            Err(err) => {
                if evt.manual {
                    UpdateStatus::Error(err)
                } else {
                    UpdateStatus::Idle
                }
            }
        };
        true
    }

    pub fn drain(&mut self, current_include_beta: bool) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
        {
            let mut events = Vec::new();
            if let Some(rx) = self.rx.as_ref() {
                while let Ok(evt) = rx.try_recv() {
                    events.push(evt);
                }
            }
            let mut changed = false;
            for evt in events {
                changed |= self.apply_event(evt, current_include_beta);
            }
            let mut download_events = Vec::new();
            if let Some(rx) = self.download_rx.as_ref() {
                while let Ok(evt) = rx.try_recv() {
                    download_events.push(evt);
                }
            }
            for evt in download_events {
                changed |= self.apply_download_event(evt, current_include_beta);
            }
            changed
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
        {
            let _ = current_include_beta;
            false
        }
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn apply_download_event(&mut self, evt: DownloadEvent, current_include_beta: bool) -> bool {
        match evt {
            DownloadEvent::Progress {
                serial,
                include_beta,
                downloaded,
                total,
            } if serial == self.serial
                && include_beta == current_include_beta
                && matches!(self.status, UpdateStatus::Downloading { .. }) =>
            {
                if let UpdateStatus::Downloading {
                    downloaded: current,
                    total: current_total,
                    ..
                } = &mut self.status
                {
                    *current = downloaded;
                    *current_total = total;
                }
                true
            }
            DownloadEvent::Finished {
                serial,
                include_beta,
                info,
                result,
            } if serial == self.serial && include_beta == current_include_beta => {
                self.downloading = false;
                self.status = match result {
                    Ok(path) => UpdateStatus::Ready { info, path },
                    Err(err) => UpdateStatus::Error(err),
                };
                true
            }
            DownloadEvent::Finished {
                result: Ok(path), ..
            } => {
                remove_download_file(&path);
                false
            }
            _ => false,
        }
    }

    #[cfg(test)]
    pub fn apply_event_for_test(&mut self, evt: UpdateEvent, current_include_beta: bool) -> bool {
        self.apply_event(evt, current_include_beta)
    }
}

fn download_root() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    return rune::android::cache_dir();
    #[cfg(not(target_os = "android"))]
    Some(std::env::temp_dir())
}

fn remove_download_file(path: &std::path::Path) {
    let _ = std::fs::remove_file(path);
    let Some(parent) = path.parent() else {
        return;
    };
    let Some(root) = download_root() else { return };
    if parent.parent() == Some(root.as_path())
        && parent
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("rplayer-update-download-"))
    {
        let _ = std::fs::remove_dir(parent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_check_waits_30s_then_repeats_every_six_hours() {
        let mut st = UpdateState::default();
        let wake: Waker = std::sync::Arc::new(|| {});
        st.schedule_startup_check();
        assert_eq!(st.poll_scheduled(0, false, &wake), Some(30_000));
        assert!(!st.checking);
        assert_eq!(
            st.poll_scheduled(30_000, false, &wake),
            Some(6 * 3600 * 1000)
        );
        assert!(st.checking);
        st.checking = false;
        assert_eq!(
            st.poll_scheduled(30_000 + 60_000, false, &wake),
            Some(6 * 3600 * 1000 - 60_000)
        );
        assert!(!st.checking);
    }

    #[test]
    fn switching_channel_clears_ineligible_prerelease_and_stale_responses() {
        let mut st = UpdateState {
            status: UpdateStatus::Available(ReleaseInfo {
                tag: "v9.9.9-beta.1".into(),
                version: "9.9.9-beta.1".into(),
                url: format!("{RELEASES_URL}/tag/v9.9.9-beta.1"),
                is_prerelease: true,
                assets: Vec::new(),
            }),
            serial: 2,
            checking: true,
            ..Default::default()
        };

        // 切回正式通道应立即清除测试版候选并作废旧响应编号。
        st.on_channel_changed(false);
        assert_eq!(st.status, UpdateStatus::Idle);
        assert!(!st.checking);
        assert!(!st.apply_event_for_test(
            UpdateEvent {
                serial: 2,
                include_beta: true,
                manual: true,
                result: Ok(Some(ReleaseInfo {
                    tag: "v9.9.9-beta.2".into(),
                    version: "9.9.9-beta.2".into(),
                    url: format!("{RELEASES_URL}/tag/v9.9.9-beta.2"),
                    is_prerelease: true,
                    assets: Vec::new(),
                })),
            },
            false,
        ));
        assert_eq!(st.status, UpdateStatus::Idle);
    }

    #[test]
    fn silent_check_keeps_idle_on_network_error() {
        let mut st = UpdateState {
            serial: 1,
            checking: true,
            status: UpdateStatus::Checking,
            ..Default::default()
        };
        assert!(st.apply_event_for_test(
            UpdateEvent {
                serial: 1,
                include_beta: false,
                manual: false,
                result: Err("timeout".into()),
            },
            false,
        ));
        assert_eq!(st.status, UpdateStatus::Idle);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn stale_download_completion_removes_the_unusable_package() {
        let path = std::env::temp_dir().join(format!(
            "rplayer-stale-update-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&path, b"stale update").unwrap();
        let mut st = UpdateState {
            serial: 2,
            ..Default::default()
        };
        assert!(!st.apply_download_event(
            DownloadEvent::Finished {
                serial: 1,
                include_beta: false,
                info: ReleaseInfo {
                    tag: "v0.2.2".into(),
                    version: "0.2.2".into(),
                    url: format!("{RELEASES_URL}/tag/v0.2.2"),
                    is_prerelease: false,
                    assets: Vec::new(),
                },
                result: Ok(path.clone()),
            },
            false,
        ));
        assert!(!path.exists());
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn current_download_progress_updates_the_visible_status() {
        let info = ReleaseInfo {
            tag: "v0.2.2".into(),
            version: "0.2.2".into(),
            url: format!("{RELEASES_URL}/tag/v0.2.2"),
            is_prerelease: false,
            assets: Vec::new(),
        };
        let mut st = UpdateState {
            serial: 3,
            downloading: true,
            status: UpdateStatus::Downloading {
                info: info.clone(),
                downloaded: 0,
                total: Some(100),
            },
            ..Default::default()
        };
        assert!(st.apply_download_event(
            DownloadEvent::Progress {
                serial: 3,
                include_beta: false,
                downloaded: 75,
                total: Some(100),
            },
            false,
        ));
        assert_eq!(
            st.status,
            UpdateStatus::Downloading {
                info,
                downloaded: 75,
                total: Some(100),
            }
        );
    }

    #[test]
    fn install_requires_a_verified_ready_package() {
        let mut st = UpdateState::default();
        assert!(st.start_install().is_err());
        assert!(!st.installing);
        assert_eq!(st.status, UpdateStatus::Idle);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn cleanup_removes_only_private_update_download_directories() {
        let dir = download_root().unwrap().join(format!(
            "rplayer-update-download-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let package = dir.join("update.zip");
        std::fs::write(&package, b"test").unwrap();
        remove_download_file(&package);
        assert!(!dir.exists());
    }
}
