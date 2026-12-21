//! 桌面全局快捷键沿用 shared/defaults/hotkeys.ts 的五项绑定。
use crate::{Session, State, settings::save_preference};
use rune::{AppHandle, ShortcutError, ShortcutId};

type Action = fn(&mut Session);
const BINDINGS: [(&str, Action); 5] = [
    ("Space", Session::press),
    ("Left", Session::prev_track),
    ("Right", Session::next_track),
    ("Up", |s| s.set_volume(s.volume + 0.05)),
    ("Down", |s| s.set_volume(s.volume - 0.05)),
];
pub const MODIFIER: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

#[derive(Default)]
pub struct Hotkeys {
    pub handle: Option<AppHandle<State>>,
    pub enabled: bool,
    pub pending: bool,
    ids: Vec<ShortcutId>,
    error: Option<String>,
}

impl Hotkeys {
    pub fn description(&self, zh: bool) -> String {
        if self.pending {
            return if zh {
                "正在更新快捷键…"
            } else {
                "Updating shortcuts…"
            }
            .into();
        }
        if let Some(error) = &self.error {
            return if zh {
                format!("快捷键设置失败，请检查按键冲突和系统权限。{error}")
            } else {
                format!("Could not update shortcuts. {error}")
            };
        }
        if zh {
            format!(
                "{MODIFIER} + Shift 配合空格播放或暂停，← / → 切歌，↑ / ↓ 调节音量。在其他应用中也生效。"
            )
        } else {
            format!(
                "{MODIFIER} + Shift with Space to play or pause, ← / → to change tracks, ↑ / ↓ for volume. Works in other apps."
            )
        }
    }

    pub fn change(&mut self, enable: bool, remember: bool) {
        if self.pending {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.pending = true;
        let mut ids = std::mem::take(&mut self.ids);
        // Wayland 授权可能等待用户操作。所有平台都在工作线程注册，回调由 Rune 投递给主线程。
        std::thread::spawn(move || {
            let result = update_bindings(
                &mut ids,
                enable,
                |key, action| {
                    handle.register_shortcut(key.parse()?, move |state, _| {
                        if let Some(s) = state
                            && s.hotkeys.enabled
                            && !s.hotkeys.pending
                        {
                            action(s);
                            s.sync_tray();
                        }
                    })
                },
                |id| handle.unregister_shortcut(id),
            );
            handle.update(move |state, _| {
                let Some(s) = state else { return };
                s.hotkeys.pending = false;
                s.hotkeys.enabled = enable && result.is_ok();
                s.hotkeys.ids = ids;
                s.hotkeys.error = result.err();
                if remember {
                    save_preference("global_shortcuts", s.hotkeys.enabled.into());
                }
            });
        });
    }
}

fn update_bindings(
    ids: &mut Vec<ShortcutId>,
    enable: bool,
    mut register: impl FnMut(&str, Action) -> Result<ShortcutId, ShortcutError>,
    mut unregister: impl FnMut(ShortcutId) -> Result<(), ShortcutError>,
) -> Result<(), String> {
    // 解绑失败时保留 ID，下一次操作先清理，避免同一组按键重复注册。
    let mut release = |ids: &mut Vec<ShortcutId>| {
        let mut failure = None;
        ids.retain(|&id| match unregister(id) {
            Ok(()) | Err(ShortcutError::UnknownId) => false,
            Err(e) => {
                failure = Some(e.to_string());
                true
            }
        });
        failure.map_or(Ok(()), Err)
    };
    release(ids)?;
    if enable {
        for (key, action) in BINDINGS {
            let chord = format!("{MODIFIER}+Shift+{key}");
            match register(&chord, action) {
                Ok(id) => ids.push(id),
                Err(err) => {
                    release(ids)?;
                    return Err(format!("{chord} ({err})"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_releases_partial_bindings_and_retry_registers_each_once() {
        let mut ids = vec![];
        let mut freed = vec![];
        let mut keys = Vec::new();
        let mut register = |key: &str, _: Action| {
            keys.push(key.parse::<rune::Shortcut>()?);
            if keys.len() == 3 {
                Err(ShortcutError::Conflict)
            } else {
                Ok(ShortcutId(keys.len() as u32))
            }
        };
        let mut release = |id| {
            freed.push(id);
            Ok(())
        };
        assert!(
            update_bindings(&mut ids, true, &mut register, &mut release)
                .unwrap_err()
                .contains("Right")
        );
        assert!(ids.is_empty());
        update_bindings(&mut ids, true, &mut register, &mut release).unwrap();
        assert_eq!(ids.len(), 5);
        update_bindings(&mut ids, false, &mut register, &mut release).unwrap();
        assert!(ids.is_empty());
        assert_eq!(freed.len(), 7);
        for i in 3..8 {
            assert!(!keys[3..i].contains(&keys[i]));
        }
    }

    #[test]
    fn failed_unregistration_can_be_retried() {
        let mut ids = vec![ShortcutId(1)];
        assert!(
            update_bindings(
                &mut ids,
                false,
                |_, _| unreachable!(),
                |_| Err(ShortcutError::Unsupported)
            )
            .is_err()
        );
        assert_eq!(ids.len(), 1);
        update_bindings(&mut ids, false, |_, _| unreachable!(), |_| Ok(())).unwrap();
        assert!(ids.is_empty());
    }
}
