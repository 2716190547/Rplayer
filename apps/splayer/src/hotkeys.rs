//! 应用内和全局快捷键共用动作、录制与持久化逻辑。
use crate::{Session, State, settings::save_preference};
use rune::{
    AppHandle, KeyEvent, PhysicalInput, PhysicalKeyCode, Shortcut, ShortcutError, ShortcutId, Tx,
};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone)]
pub struct Binding {
    pub id: String,
    pub global: bool,
    pub key: Option<Shortcut>,
    title: (&'static str, &'static str),
    repeat: bool,
    run: fn(&mut Session),
}

impl Binding {
    pub fn title(&self, zh: bool) -> &'static str {
        if zh { self.title.0 } else { self.title.1 }
    }
}

fn defaults() -> Vec<Binding> {
    let mut bindings = Vec::new();
    let mut add =
        |id: &str, title, local: &str, global: Option<&str>, repeat, run: fn(&mut Session)| {
            let mut push = |scope: &str, key: &str| {
                bindings.push(Binding {
                    id: format!("{scope}-{id}"),
                    global: scope == "global",
                    key: (!key.is_empty()).then(|| key.parse().expect("默认快捷键无效")),
                    title,
                    repeat,
                    run,
                })
            };
            push("local", local);
            if cfg!(any(
                target_os = "macos",
                target_os = "windows",
                target_os = "linux"
            )) && let Some(key) = global
            {
                push("global", key);
            }
        };
    add(
        "play",
        ("播放或暂停", "Play or pause"),
        "space",
        Some("mod+shift+space"),
        false,
        Session::press,
    );
    add(
        "prev",
        ("上一首", "Previous track"),
        "shift+left",
        Some("mod+shift+left"),
        false,
        Session::prev_track,
    );
    add(
        "next",
        ("下一首", "Next track"),
        "shift+right",
        Some("mod+shift+right"),
        false,
        Session::next_track,
    );
    add(
        "louder",
        ("音量增加 5%", "Volume up 5%"),
        "up",
        Some("mod+shift+up"),
        true,
        |s| s.set_volume(s.volume + 0.05),
    );
    add(
        "quieter",
        ("音量降低 5%", "Volume down 5%"),
        "down",
        Some("mod+shift+down"),
        true,
        |s| s.set_volume(s.volume - 0.05),
    );
    add(
        "back",
        ("后退 5 秒", "Back 5 seconds"),
        "left",
        Some(""),
        true,
        |s| s.audio.seek(s.audio.media_ms().saturating_sub(5000)),
    );
    add(
        "forward",
        ("前进 5 秒", "Forward 5 seconds"),
        "right",
        Some(""),
        true,
        |s| s.audio.seek(s.audio.media_ms().saturating_add(5000)),
    );
    add(
        "mute",
        ("静音或恢复声音", "Mute or unmute"),
        "m",
        Some(""),
        false,
        Session::toggle_mute,
    );
    add(
        "queue",
        ("播放队列", "Toggle queue"),
        "q",
        None,
        false,
        Session::toggle_queue,
    );
    add(
        "player",
        ("全屏播放器", "Toggle full player"),
        "f",
        None,
        false,
        |s| {
            s.close_comments();
            s.fullscreen = !s.fullscreen;
        },
    );
    bindings
}

type Registrations = HashMap<Shortcut, ShortcutId>;

pub struct Hotkeys {
    pub handle: Option<AppHandle<State>>,
    pub enabled: bool,
    pub pending: bool,
    pub bindings: Vec<Binding>,
    pub recording: Option<usize>,
    pub warning: Option<String>,
    suppress_repeat: bool,
    ids: Registrations,
    error: Option<String>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            handle: None,
            enabled: false,
            pending: false,
            bindings: defaults(),
            recording: None,
            warning: None,
            suppress_repeat: false,
            ids: Registrations::new(),
            error: None,
        }
    }
}

fn valid(key: &Shortcut, global: bool) -> bool {
    !matches!(
        key.physical_key(),
        PhysicalKeyCode::Escape | PhysicalKeyCode::Tab
    ) && (!global || key.require_modifier().is_ok())
}

impl Hotkeys {
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub fn load(&mut self, prefs: &Value) {
        let mut bindings = defaults();
        for b in &mut bindings {
            match prefs.get(&b.id) {
                Some(Value::Null) => b.key = None,
                Some(Value::String(raw)) => {
                    if let Ok(key) = raw.parse()
                        && valid(&key, b.global)
                    {
                        b.key = Some(key);
                    }
                }
                _ => {}
            }
        }
        // 整组校验允许用户交换两个默认键位。
        if !bindings
            .iter()
            .enumerate()
            .any(|(i, b)| b.key.is_some() && bindings[..i].iter().any(|other| other.key == b.key))
        {
            self.bindings = bindings;
        }
    }

    fn preferences(&self) -> Value {
        Value::Object(
            self.bindings
                .iter()
                .map(|b| (b.id.clone(), b.key.as_ref().map(ToString::to_string).into()))
                .collect(),
        )
    }

    pub fn begin(&mut self, index: usize) {
        if !self.pending {
            self.recording = (self.recording != Some(index)).then_some(index);
            self.warning = None;
        }
    }

    pub fn cancel(&mut self) {
        self.recording = None;
        self.warning = None;
    }

    pub fn record(&mut self, index: usize, event: &PhysicalInput, tx: &mut Tx, zh: bool) -> bool {
        use PhysicalKeyCode::*;
        if self.recording != Some(index) {
            return false;
        }
        match *event {
            PhysicalInput::FocusLost => self.cancel(),
            PhysicalInput::Key {
                key,
                mods,
                pressed: true,
                repeat: false,
                ..
            } => match key {
                Escape => self.cancel(),
                Tab => {
                    self.cancel();
                    return false;
                }
                Backspace | Delete if mods.is_empty() => self.assign(index, None, zh),
                ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight
                | SuperLeft | SuperRight | Fn | Meta | Hyper => {}
                _ => match Shortcut::from_physical_key(key, mods) {
                    Ok(key) => self.assign(index, Some(key), zh),
                    Err(_) => {
                        self.warning = Some(
                            if zh {
                                "不支持该按键，请换一个。"
                            } else {
                                "Unsupported key. Try another."
                            }
                            .into(),
                        )
                    }
                },
            },
            _ => {}
        }
        if self.recording.is_none() {
            // 录制结束后仍按住音量或进度键时，忽略该次按下产生的连发。
            self.suppress_repeat = true;
            tx.blur();
        }
        true
    }

    fn assign(&mut self, index: usize, key: Option<Shortcut>, zh: bool) {
        let binding = &self.bindings[index];
        if let Some(key) = &key {
            if !valid(key, binding.global) {
                self.warning = Some(
                    if zh {
                        "请加上 Ctrl、Alt 或 Cmd / Win，也可使用功能键。"
                    } else {
                        "Include Ctrl, Alt or Cmd / Win, or use a function key."
                    }
                    .into(),
                );
                return;
            }
            if let Some(other) = self
                .bindings
                .iter()
                .find(|b| b.id != binding.id && b.key.as_ref() == Some(key))
            {
                let title = other.title(zh);
                let scope = match (other.global, zh) {
                    (true, true) => "全局",
                    (false, true) => "应用内",
                    (true, false) => "global",
                    (false, false) => "in-app",
                };
                self.warning = Some(if zh {
                    format!("已用于{scope}「{title}」")
                } else {
                    format!("Already used by {title} ({scope}).")
                });
                return;
            }
        }
        let mut next = self.bindings.clone();
        next[index].key = key;
        self.replace(next);
    }

    pub fn reset(&mut self) {
        self.replace(defaults());
    }

    fn replace(&mut self, next: Vec<Binding>) {
        if self.pending {
            return;
        }
        self.cancel();
        if self.enabled
            && self
                .bindings
                .iter()
                .zip(&next)
                .any(|(a, b)| a.global && a.key != b.key)
        {
            self.register(true, Some(next), false);
        } else {
            self.bindings = next;
            save_preference("shortcut_bindings", self.preferences());
            if !self.enabled {
                self.error = None;
            }
        }
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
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
            "切换到其他应用后仍可使用。"
        } else {
            "Works in other apps."
        }
        .into()
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    pub fn change(&mut self, enable: bool, remember: bool) {
        self.register(enable, None, remember);
    }

    fn register(&mut self, enable: bool, next: Option<Vec<Binding>>, remember: bool) {
        if self.pending {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.cancel();
        self.pending = true;
        let mut ids = std::mem::take(&mut self.ids);
        let wanted: Vec<_> = next
            .as_ref()
            .unwrap_or(&self.bindings)
            .iter()
            .filter(|b| enable && b.global)
            .filter_map(|b| b.key.clone())
            .collect();
        // Wayland 授权可能等待用户操作，注册放在工作线程，回调由 Rune 投递给主线程。
        std::thread::spawn(move || {
            let result = update_bindings(
                &mut ids,
                &wanted,
                |key| {
                    handle.register_shortcut(key.clone(), move |state, _| {
                        let Some(s) = state else { return };
                        if !s.hotkeys.enabled || s.hotkeys.pending {
                            return;
                        }
                        if let Some(index) = s.hotkeys.recording {
                            s.hotkeys.assign(
                                index,
                                Some(key.clone()),
                                s.locale == crate::Locale::ZhCn,
                            );
                        } else if let Some(b) = s
                            .hotkeys
                            .bindings
                            .iter()
                            .find(|b| b.global && b.key.as_ref() == Some(&key))
                        {
                            (b.run)(s);
                            s.sync_tray();
                        }
                    })
                },
                |id| handle.unregister_shortcut(id),
            );
            handle.update(move |state, _| {
                let Some(s) = state else { return };
                let h = &mut s.hotkeys;
                h.pending = false;
                h.ids = ids;
                h.error = result.err();
                if h.error.is_none() {
                    if let Some(next) = next {
                        h.bindings = next;
                        save_preference("shortcut_bindings", h.preferences());
                    }
                    h.enabled = enable;
                } else {
                    h.enabled = h.enabled
                        && enable
                        && h.bindings
                            .iter()
                            .filter(|b| b.global)
                            .filter_map(|b| b.key.as_ref())
                            .all(|key| h.ids.contains_key(key));
                }
                if remember {
                    save_preference("global_shortcuts", h.enabled.into());
                }
            });
        });
    }
}

// 先占用新组合，失败时仅撤销新增的注册。保留解绑失败的 ID 供下次重试。
fn update_bindings(
    ids: &mut Registrations,
    wanted: &[Shortcut],
    mut register: impl FnMut(Shortcut) -> Result<ShortcutId, ShortcutError>,
    mut unregister: impl FnMut(ShortcutId) -> Result<(), ShortcutError>,
) -> Result<(), String> {
    let mut added = Vec::new();
    let mut failure = None;
    for key in wanted {
        if ids.contains_key(key) {
            continue;
        }
        match register(key.clone()) {
            Ok(id) => {
                ids.insert(key.clone(), id);
                added.push(key);
            }
            Err(err) => {
                failure = Some(format!("{key} ({err})"));
                break;
            }
        }
    }
    let rollback = failure.is_some();
    ids.retain(|key, id| {
        let keep = if rollback {
            !added.contains(&key)
        } else {
            wanted.contains(key)
        };
        if keep {
            return true;
        }
        match unregister(*id) {
            Ok(()) | Err(ShortcutError::UnknownId) => false,
            Err(err) => {
                failure = Some(format!("{key} ({err})"));
                true
            }
        }
    });
    failure.map_or(Ok(()), Err)
}

impl Session {
    pub(super) fn shortcut(&mut self, event: &KeyEvent, tx: &Tx) -> bool {
        if self.hotkeys.suppress_repeat {
            if tx.key_repeat() {
                return true;
            }
            self.hotkeys.suppress_repeat = false;
        }
        if !self.shortcuts
            || self.modal.is_some()
            || self.modal_kind.is_some()
            || self.mobile_drawer_open
        {
            return false;
        }
        let physical = tx
            .physical_key()
            .and_then(|code| Shortcut::from_physical_key(code, event.mods).ok());
        let Some(b) = self.hotkeys.bindings.iter().find(|b| {
            !b.global
                && b.key.as_ref().is_some_and(|key| match &physical {
                    Some(input) => input == key,
                    None => key.to_chord().matches_tx(event, tx),
                })
        }) else {
            return false;
        };
        if !tx.key_repeat() || b.repeat {
            (b.run)(self);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app,
        pages::{PageId, SettingsTab},
        view,
    };
    use rune::{Env, Key, Mods, Runtime};
    use std::sync::Arc;

    fn settings(width: f32) -> Runtime<State> {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.page = PageId::Settings;
        s.pages.settings_tab = SettingsTab::Hotkeys;
        let mut rt = Runtime::new(Some(s), view, (width, 1200.0), Env::new(false, 2.0));
        rt.on_key = app().on_key;
        rt.frame(0.0);
        rt
    }

    #[test]
    fn recording_rebinds_without_executing_and_restores_defaults() {
        let mut rt = settings(1440.0);
        let old = KeyEvent {
            key: Key::Up,
            mods: Mods::NONE,
        };
        let new = KeyEvent {
            key: Key::Text("K".into()),
            mods: Mods::SHIFT,
        };
        rt.click("local-louder");
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().hotkeys.recording.is_some());
        rt.key_with(new.clone(), PhysicalKeyCode::KeyK, Some('k'));
        rt.frame(0.016);
        let s = rt.state.as_ref().unwrap();
        assert_eq!(s.hotkeys.recording, None);
        assert_eq!(s.hotkeys.preferences()["local-louder"], "shift+k");
        assert_eq!(s.volume, 0.25);
        rt.repeat_key(new.clone());
        rt.key(old.clone());
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().volume, 0.25);
        rt.key_with(new.clone(), PhysicalKeyCode::KeyK, Some('k'));
        rt.repeat_key(new);
        rt.frame(0.016);
        assert!((rt.state.as_ref().unwrap().volume - 0.35).abs() < 0.001);
        rt.click("reset-shortcuts");
        rt.frame(0.016);
        rt.key(old);
        rt.frame(0.016);
        assert!((rt.state.as_ref().unwrap().volume - 0.40).abs() < 0.001);
    }

    #[test]
    fn conflicts_cancel_clear_and_focus_loss_preserve_unrelated_actions() {
        let mut rt = settings(1440.0);
        rt.click("local-play");
        rt.frame(0.016);
        rt.key_with(
            KeyEvent {
                key: Key::Up,
                mods: Mods::NONE,
            },
            PhysicalKeyCode::ArrowUp,
            None,
        );
        rt.frame(0.016);
        let s = rt.state.as_ref().unwrap();
        assert!(s.hotkeys.warning.is_some());
        assert_eq!(s.volume, 0.25);
        rt.key_with(
            KeyEvent {
                key: Key::Escape,
                mods: Mods::NONE,
            },
            PhysicalKeyCode::Escape,
            None,
        );
        rt.frame(0.016);
        let h = &rt.state.as_ref().unwrap().hotkeys;
        assert_eq!(h.recording, None);
        assert_eq!(h.preferences()["local-play"], "space");
        rt.click("local-play");
        rt.frame(0.016);
        rt.key_with(
            KeyEvent {
                key: Key::Backspace,
                mods: Mods::NONE,
            },
            PhysicalKeyCode::Backspace,
            None,
        );
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().hotkeys.preferences()["local-play"].is_null());
        rt.click("local-play");
        rt.frame(0.016);
        rt.click("header-search-input");
        rt.frame(0.016);
        assert_eq!(rt.state.as_ref().unwrap().hotkeys.recording, None);
    }

    #[test]
    fn shortcut_controls_fit_both_layouts_and_cancel_on_navigation() {
        for width in [360.0, 1240.0] {
            let mut rt = settings(width);
            for key in [
                "reset-shortcuts",
                "local-play",
                "global-play",
                "global-next",
            ] {
                let ([x, _, w, _], _) = rt.presented(key).unwrap();
                assert!(x >= 0.0 && x + w <= width, "{key} {x} {w} @ {width}");
            }
            rt.click("local-play");
            rt.frame(0.016);
            assert!(rt.state.as_ref().unwrap().hotkeys.recording.is_some());
            if rt.find("settings-picker").is_some() {
                rt.click("settings-picker");
                rt.frame(0.016);
                rt.resolve_popup(Some("set-tab-Player")).unwrap();
            } else {
                rt.click("set-tab-Player");
            }
            rt.frame(0.016);
            assert_eq!(rt.state.as_ref().unwrap().pages.settings_tab, SettingsTab::Player);
            assert_eq!(rt.state.as_ref().unwrap().hotkeys.recording, None);
        }
    }

    #[cfg(not(any(
        target_arch = "wasm32",
        target_os = "ios",
        target_os = "android"
    )))]
    #[test]
    fn global_shortcuts_validate_even_when_disabled_and_preferences_round_trip() {
        let mut rt = settings(1440.0);
        rt.click("global-play");
        rt.frame(0.016);
        rt.key_with(
            KeyEvent {
                key: Key::Text("k".into()),
                mods: Mods::NONE,
            },
            PhysicalKeyCode::KeyK,
            Some('k'),
        );
        rt.frame(0.016);
        assert!(rt.state.as_ref().unwrap().hotkeys.warning.is_some());
        rt.key_with(
            KeyEvent {
                key: Key::Text("k".into()),
                mods: Mods::CTRL,
            },
            PhysicalKeyCode::KeyK,
            Some('k'),
        );
        rt.frame(0.016);
        let h = &mut rt.state.as_mut().unwrap().hotkeys;
        assert_eq!(h.preferences()["global-play"], "ctrl+k");
        let local = h
            .bindings
            .iter()
            .position(|b| b.id == "local-play")
            .unwrap();
        h.assign(local, Some("ctrl+k".parse().unwrap()), true);
        assert!(h.warning.as_deref().unwrap().contains("全局"));
        h.assign(local, None, true);
        let mut restored = Hotkeys::default();
        restored.load(&h.preferences());
        assert_eq!(restored.preferences(), h.preferences());
        restored.load(
            &serde_json::json!({"global-play":"a", "local-play":"escape","local-prev":"invalid"}),
        );
        assert_eq!(restored.preferences(), Hotkeys::default().preferences());
    }

    #[test]
    fn conflict_releases_partial_bindings_and_retry_registers_each_once() {
        let keys: Vec<_> = defaults()
            .into_iter()
            .filter(|b| b.global)
            .filter_map(|b| b.key)
            .collect();
        assert_eq!(keys.len(), 5);
        let mut ids = Registrations::new();
        let mut freed = vec![];
        let mut count = 0;
        let mut register = |_: Shortcut| {
            count += 1;
            if count == 3 {
                Err(ShortcutError::Conflict)
            } else {
                Ok(ShortcutId(count))
            }
        };
        let mut release = |id| {
            freed.push(id);
            Ok(())
        };
        assert!(
            update_bindings(&mut ids, &keys, &mut register, &mut release)
                .unwrap_err()
                .contains("right")
        );
        assert!(ids.is_empty());
        update_bindings(&mut ids, &keys, &mut register, &mut release).unwrap();
        assert_eq!(ids.len(), 5);
        let old = ids.clone();
        let mut next = keys.clone();
        next[0] = "ctrl+j".parse().unwrap();
        assert!(
            update_bindings(
                &mut ids,
                &next,
                |_| Err(ShortcutError::Conflict),
                &mut release
            )
            .is_err()
        );
        assert_eq!(ids, old);
        update_bindings(&mut ids, &next, &mut register, &mut release).unwrap();
        assert_eq!(count, 9);
        assert!(!ids.contains_key(&keys[0]));
        update_bindings(&mut ids, &[], |_| unreachable!(), &mut release).unwrap();
        assert!(ids.is_empty());
        assert_eq!(freed.len(), 8);
    }

    #[test]
    fn failed_unregistration_can_be_retried() {
        let mut ids = Registrations::from([("ctrl+p".parse().unwrap(), ShortcutId(1))]);
        assert!(
            update_bindings(
                &mut ids,
                &[],
                |_| unreachable!(),
                |_| Err(ShortcutError::Unsupported)
            )
            .is_err()
        );
        assert_eq!(ids.len(), 1);
        update_bindings(&mut ids, &[], |_| unreachable!(), |_| Ok(())).unwrap();
        assert!(ids.is_empty());
    }
}
