//! 跨平台更新状态机与桌面端异步版本检测控制器。
//! 当前仓库尚未配置 Ed25519 更新签名密钥，发现新版本后引导用户前往官方 Release 页面下载。

use rune::Waker;
pub use splayer_core::update::{
    LICENSE_URL, RELEASES_URL, REPO_URL, ReleaseInfo, is_newer_for_channel, website_url,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Latest,
    Available(ReleaseInfo),
    Error(String),
}

pub struct UpdateEvent {
    pub serial: u64,
    pub include_beta: bool,
    pub manual: bool,
    pub result: Result<Option<ReleaseInfo>, String>,
}

pub struct UpdateState {
    pub status: UpdateStatus,
    pub checking: bool,
    serial: u64,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    rx: Option<std::sync::mpsc::Receiver<UpdateEvent>>,
    #[cfg(all(
        not(test),
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    tx: Option<std::sync::mpsc::Sender<UpdateEvent>>,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            status: UpdateStatus::Idle,
            checking: false,
            serial: 0,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            rx: None,
            #[cfg(all(
                not(test),
                not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
            ))]
            tx: None,
        }
    }
}

impl UpdateState {
    /// 桌面端是否支持在线检测新版本（移动与 Web 由各自宿主或站点分发生效）。
    pub fn supported() -> bool {
        !cfg!(any(
            target_arch = "wasm32",
            target_os = "ios",
            target_os = "android"
        ))
    }

    pub fn start_check(&mut self, include_beta: bool, manual: bool, wake: Waker) {
        if !Self::supported() {
            if manual {
                self.status = UpdateStatus::Error("请在官网或应用发布页查看新版本".into());
            }
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        self.checking = true;
        if manual || !matches!(self.status, UpdateStatus::Available(_)) {
            self.status = UpdateStatus::Checking;
        }
        #[cfg(all(
            not(test),
            not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
        ))]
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
        #[cfg(any(test, target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        let _ = (serial, include_beta, manual, wake);
    }

    pub fn on_channel_changed(&mut self, include_beta: bool) {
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
        if !matches!(self.status, UpdateStatus::Available(_)) {
            self.status = UpdateStatus::Idle;
        }
    }

    pub fn drain(&mut self, current_include_beta: bool) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        {
            let Some(rx) = self.rx.as_ref() else {
                return false;
            };
            let mut changed = false;
            while let Ok(evt) = rx.try_recv() {
                if evt.serial != self.serial || evt.include_beta != current_include_beta {
                    continue;
                }
                self.checking = false;
                changed = true;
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
            }
            changed
        }
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        {
            let _ = current_include_beta;
            false
        }
    }

    #[cfg(test)]
    pub fn apply_event_for_test(&mut self, evt: UpdateEvent, current_include_beta: bool) -> bool {
        if evt.serial != self.serial || evt.include_beta != current_include_beta {
            return false;
        }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_channel_clears_ineligible_prerelease_and_stale_responses() {
        let mut st = UpdateState {
            status: UpdateStatus::Available(ReleaseInfo {
                tag: "v9.9.9-beta.1".into(),
                version: "9.9.9-beta.1".into(),
                url: format!("{RELEASES_URL}/tag/v9.9.9-beta.1"),
                is_prerelease: true,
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
}
