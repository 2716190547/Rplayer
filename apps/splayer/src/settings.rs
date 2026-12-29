//! 设置页与原生平台偏好。
use crate::{
    Session, State,
    account_sync::AccountCmd,
    color::AccentPreset,
    icons, lyrics,
    pages::{CloseBehavior, LayoutMode, ModalKind, PageId, SettingsTab},
    ui::{
        Palette, PillStyle, Strings, ThemeMode, badge, icon_el, label, nav_row,
        pill_btn, section_header, segmented_tabs, setting_card, setting_row, switch_btn,
    },
    updater::{self, UpdateStatus},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::account_sync::AudioPreference;
use rune::{Color, Curve, Easing, El, Transition, Tx, col, el, row};
use std::sync::{Arc, OnceLock};

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
fn prefs_path() -> Option<std::path::PathBuf> {
    splayer_native::legacy_account::rplayer_data_dir().map(|dir| dir.join("preferences.json"))
}

#[cfg(target_os = "android")]
fn prefs_path() -> Option<std::path::PathBuf> {
    rune::android::files_dir().map(|dir| dir.join("preferences.json"))
}

#[cfg(target_os = "ios")]
fn prefs_path() -> Option<std::path::PathBuf> {
    Some(std::env::home_dir()?.join("Library/Application Support/Rplayer/preferences.json"))
}

pub fn load_preferences(s: &mut Session) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(prefs) = prefs_path()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
    {
        s.audio_preference = serde_json::from_value(prefs["audio_preference"].clone()).unwrap_or_default();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        s.apply_preferences(&prefs);
        #[cfg(target_os = "android")]
        {
            s.include_beta_updates = prefs["include_beta_updates"].as_bool().unwrap_or(false);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = s;
}

impl Session {
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn apply_preferences(&mut self, prefs: &serde_json::Value) {
        self.close_behavior = prefs["close_behavior"]
            .as_str()
            .map(CloseBehavior::from_str_lossy)
            .unwrap_or_default();
        self.onboarding_completed = prefs["onboarding_completed"].as_bool().unwrap_or_default();
        self.lyric_offset_ms = prefs["lyric_offset_ms"]
            .as_i64()
            .unwrap_or_default()
            .clamp(-10000, 10000);
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
        {
            self.hotkeys.enabled = prefs["global_shortcuts"].as_bool().unwrap_or(false);
        }
        self.hotkeys.load(&prefs["shortcut_bindings"]);
        self.shortcuts = prefs["shortcuts"].as_bool().unwrap_or(true);
        self.show_translation = prefs["show_translation"].as_bool().unwrap_or(true);
        self.bar_lyrics = prefs["bar_lyrics"].as_bool().unwrap_or(true);
        self.save_translation = prefs["save_translation"].as_bool().unwrap_or(true);
        self.online_covers = prefs["online_covers"].as_bool().unwrap_or(true);
        self.record_history = prefs["record_history"].as_bool().unwrap_or(true);
        self.include_beta_updates = prefs["include_beta_updates"].as_bool().unwrap_or(false);
        if let Some(rate) = prefs["playback_rate"].as_f64() {
            self.playback_rate = (rate as f32).clamp(0.5, 2.0);
        }
    }

    pub fn set_lyric_offset(&mut self, value: i64) {
        self.lyric_offset_ms = value.clamp(-10000, 10000);
        save_preference("lyric_offset_ms", self.lyric_offset_ms.into());
    }

    /// 切换是否接收 Beta 测试版更新；开启后立即触发一次手动检测。
    pub fn set_include_beta_updates(&mut self, enabled: bool) {
        if self.include_beta_updates == enabled {
            return;
        }
        self.include_beta_updates = enabled;
        save_preference("include_beta_updates", enabled.into());
        self.updater.on_channel_changed(enabled);
        if enabled && updater::UpdateState::supported() {
            self.updater.start_check(true, true, self.wake.clone());
        }
    }
}

// 只更新发生变化的字段，保留同一文件中的其他偏好。
pub fn save_preference(key: &str, value: serde_json::Value) {
    #[cfg(not(any(test, target_arch = "wasm32")))]
    {
        if cfg!(any(target_os = "android", target_os = "ios")) && key != "audio_preference"
            && !(cfg!(target_os = "android") && key == "include_beta_updates") {
            return;
        }
        let Some(path) = prefs_path() else { return };
        let mut prefs = match std::fs::read(&path) {
            Ok(data) => {
                match serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&data) {
                    Ok(prefs) => prefs,
                    Err(_) => return,
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
            Err(_) => return,
        };
        prefs.insert(key.to_string(), value);
        if let Ok(bytes) = serde_json::to_vec_pretty(&prefs) {
            let _ = splayer_native::legacy_account::write_file_atomic(&path, &bytes);
        }
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    let _ = (key, value);
}

fn tab_key(tab: SettingsTab) -> String {
    format!("set-tab-{tab:?}")
}

fn category_picker(current: SettingsTab, strings: &Strings, palette: Palette) -> El {
    let zh = strings.zh;
    let title = current.label(zh);
    pill_btn(
        "settings-picker",
        None,
        title,
        34.0,
        12.0,
        palette.secondary_pill(),
        move |_: &mut State, tx: &mut Tx| {
            let menu = rune::PopupMenu::picker(
                SettingsTab::ALL.map(|tab| (tab_key(tab), tab.label(zh))),
                &tab_key(current),
            );
            tx.popup_menu(menu, "settings-picker", |state: &mut State, picked, _| {
                if let (Some(s), Some(key)) = (state, picked)
                    && let Some(tab) = SettingsTab::ALL.into_iter().find(|&tab| tab_key(tab) == key)
                {
                    s.pages.settings_tab = tab;
                }
            });
        },
    )
    .label(format!("{} · {title}", strings.tr("设置分类", "Settings category")))
    .child(icon_el(&icons::CHEVRON_DOWN, 14.0, palette.muted))
}

fn keycap(value: &str, palette: Palette) -> El {
    el().px(10.0)
        .py(5.0)
        .radius(7.0)
        .fill(palette.active_tint_bg())
        .child(label(value, 12.0, 600.0, palette.accent_fg))
}

pub fn settings_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    const NAV_WIDTH: f32 = 192.0;
    const GAP: f32 = 20.0;
    let zh = strings.zh;
    let split = w >= 700.0;
    let right_w = if split { w - NAV_WIDTH - GAP } else { w };
    let current = s.pages.settings_tab;
    let use_picker = !split && rune::popup_menu_supported();
    let picker = use_picker.then(|| category_picker(current, strings, palette));
    let session_only = cfg!(any(target_arch = "wasm32", target_os = "ios", target_os = "android"));
    let subtitle = if cfg!(target_os = "android") && current == SettingsTab::About {
        None
    } else if session_only && current == SettingsTab::Player && !cfg!(target_arch = "wasm32") {
        Some(strings.tr("音质偏好会自动保存", "Audio preference is saved"))
    } else if session_only {
        Some(strings.tr("更改仅在本次使用期间生效", "Changes apply to this session"))
    } else if split {
        Some(strings.tr("系统与外观", "System and appearance"))
    } else {
        None
    };
    let header = section_header(strings.nav_settings, subtitle, picker, palette);

    let tr = |zh_text: &'static str, en_text: &'static str| if zh { zh_text } else { en_text };
    let panel = |title: &str, rows| col().w(right_w).child(setting_card(title, rows, palette));
    let toggle = |key, title: &str, desc: &str, on, field: fn(&mut Session) -> &mut bool| {
        setting_row(
            title,
            desc,
            switch_btn(key, on, title, palette, move |state: &mut State| {
                if let Some(s) = state {
                    let value = field(s);
                    *value = !*value;
                    save_preference(key, (*value).into());
                }
            }),
            palette,
        )
    };
    let button = |key: &'static str, title: &str, action: fn(&mut Session, &mut Tx)| {
        pill_btn(
            key,
            None,
            title,
            32.0,
            12.0,
            palette.tinted_pill(),
            move |state: &mut State, tx: &mut Tx| {
                if let Some(s) = state {
                    action(s, tx);
                }
            },
        )
    };
    let panel = match current {
        SettingsTab::Appearance => appearance(s, strings, palette, right_w),
        SettingsTab::General if !cfg!(target_os = "macos") => panel(strings.nav_settings, vec![
            setting_row(tr("运行平台", "Platform"), tr("界面随窗口大小自动调整。", "Layout adapts to the window."), keycap(std::env::consts::OS, palette), palette),
            setting_row(tr("外观与语言", "Appearance and language"), "", button("general-appearance", tr("调整", "Adjust"), |s, _| s.pages.settings_tab = SettingsTab::Appearance), palette),
        ]),
        SettingsTab::General => general(s, zh, palette, right_w),
        SettingsTab::Player => col()
            .w(right_w)
            .gap(16.0)
            .child(setting_card(
                if zh { "播放与音频" } else { "Playback & Audio" },
                vec![
                    #[cfg(not(target_arch = "wasm32"))]
                    setting_row(
                        tr("在线音质", "Online quality"),
                        match s.audio_preference {
                            AudioPreference::Fast => tr("下一首优先请求标准音质", "Standard quality first on the next track"),
                            AudioPreference::Balanced => tr("下一首优先请求 HQ 音质", "HQ first on the next track"),
                            AudioPreference::Quality => tr("下一首优先请求无损音质", "Lossless first on the next track"),
                        },
                        segmented_tabs("audio-preference", s.audio_preference, [
                            ("quality-fast", AudioPreference::Fast, tr("极速", "Fast")),
                            ("quality-balanced", AudioPreference::Balanced, tr("均衡", "Balanced")),
                            ("quality-best", AudioPreference::Quality, tr("音质优先", "Quality")),
                        ], false, palette, |state: &mut State, mode| {
                            if let Some(s) = state {
                                s.audio_preference = mode;
                                save_preference("audio_preference", serde_json::json!(mode));
                            }
                        }), palette,
                    ),
                    setting_row(
                        if zh { "默认音量" } else { "Volume" },
                        &format!("当前 {:.0}%", s.volume * 100.0),
                        pill_btn(
                            "set-open-eq",
                            Some(&icons::SLIDERS),
                            if zh { "均衡器" } else { "Equalizer" },
                            32.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state { s.modal_kind = Some(ModalKind::Equalizer); }
                            },
                        ),
                        palette,
                    ),
                    setting_row(
                        if zh { "倍速与音调" } else { "Speed & Pitch" },
                        &format!("当前 {:.2}x", s.playback_rate),
                        pill_btn(
                            "set-open-speed",
                            Some(&icons::GAUGE),
                            if zh { "调节" } else { "Adjust" },
                            32.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state { s.modal_kind = Some(ModalKind::Speed); }
                            },
                        ),
                        palette,
                    ),
                    setting_row(
                        if zh { "定时关闭" } else { "Sleep Timer" },
                        if s.sleep_timer_min.is_some() {
                            if zh { "已设定定时" } else { "Timer active" }
                        } else if zh {
                            "未开启"
                        } else {
                            "Off"
                        },
                        pill_btn(
                            "set-open-sleep",
                            Some(&icons::CLOCK),
                            if s.sleep_timer_min.is_some() { "管理" } else { "设置" },
                            32.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state { s.modal_kind = Some(ModalKind::SleepTimer); }
                            },
                        ),
                        palette,
                    ),
                ],
                palette,
            )),
        SettingsTab::About => about(s, zh, palette, right_w),
        SettingsTab::Services if s.account.is_none() => panel(tr("离线播放", "Offline playback"), vec![
            setting_row(tr("本地音乐", "Local music"), tr("当前平台使用离线曲库，未连接账号服务。", "This platform uses the offline library."), button("offline-library", strings.nav_library, |s, _| s.pages.navigate(PageId::Library)), palette),
        ]),
        SettingsTab::Services => services(s, zh, palette, right_w),
        SettingsTab::Hotkeys => {
            let mut rows = vec![toggle(
                "shortcuts",
                tr("启用应用内快捷键", "Enable in-app shortcuts"),
                tr(
                    "在窗口内生效，输入文字时自动暂停。",
                    "Suspended while editing text.",
                ),
                s.shortcuts,
                |s| &mut s.shortcuts,
            )];
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            {
                let title = tr("启用全局快捷键", "Enable global shortcuts");
                rows.push(setting_row(
                    title,
                    &s.hotkeys.description(zh),
                    switch_btn(
                        "global-shortcuts",
                        s.hotkeys.enabled,
                        title,
                        palette,
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.hotkeys.change(!s.hotkeys.enabled, true);
                            }
                        },
                    )
                    .disabled(s.hotkeys.pending),
                    palette,
                ));
            }
            rows.push(setting_row(
                tr("自定义按键", "Customize shortcuts"),
                tr(
                    "点击键位后按下新组合。退格清空，Esc 取消。",
                    "Click a key, then press a shortcut. Backspace clears, Esc cancels.",
                ),
                button(
                    "reset-shortcuts",
                    tr("全部恢复默认", "Restore defaults"),
                    |s, _| s.hotkeys.reset(),
                )
                .disabled(s.hotkeys.pending),
                palette,
            ));
            let mut cards = col().w(right_w).gap(16.0).child(setting_card(
                tr("播放控制", "Playback controls"),
                rows,
                palette,
            ));
            let local = shortcut_card(s, false, zh, palette);
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            {
                let global = shortcut_card(s, true, zh, palette);
                if right_w >= 704.0 {
                    let width = (right_w - 16.0) * 0.5;
                    cards = cards.child(
                        row()
                            .gap(16.0)
                            .child(col().w(width).child(local))
                            .child(col().w(width).child(global)),
                    );
                } else {
                    cards = cards.child(local).child(global);
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
            {
                cards = cards.child(local);
            }
            cards
        }
        SettingsTab::Lyric => {
            let mut offsets = row().items_center().gap(6.0);
            for (key, label, delta) in [
                ("offset-minus", "−0.5 s".into(), -500),
                ("offset-zero", format!("{:+.1} s", s.lyric_offset_ms as f32 / 1000.0), 0),
                ("offset-plus", "+0.5 s".into(), 500),
            ] {
                offsets = offsets.child(pill_btn(key, None, &label, 32.0, 9.0, palette.tinted_pill(), move |state: &mut State| {
                    if let Some(s) = state { s.set_lyric_offset(if delta == 0 { 0 } else { s.lyric_offset_ms + delta }); }
                }));
            }
            panel(tr("歌词显示", "Lyrics"), vec![
                setting_row(tr("时间偏移", "Timing"), tr("正值提前，负值延后。点击中间数值归零。", "Positive values advance lyrics. Tap the value to reset."), offsets, palette),
                toggle("show_translation", tr("显示译文", "Show translation"),
                    tr("在全屏歌词下方显示已有的译文。", "Show available translations below lyrics."), s.show_translation, |s| &mut s.show_translation),
                toggle("bar_lyrics", tr("播放栏歌词", "Lyrics in player bar"),
                    tr("播放时用当前歌词替换歌手名。", "Replace the artist with the current lyric during playback."), s.bar_lyrics, |s| &mut s.bar_lyrics),
            ])
        }
        SettingsTab::ExternalLyric => {
            let mut rows = vec![setting_row(tr("当前曲目", "Current track"), s.current_title(),
                keycap(&format!("{} {}", s.lines.len(), tr("行", "lines")), palette), palette)];
            if !cfg!(target_arch = "wasm32") {
                rows.push(setting_row(tr("从文件载入", "Load from file"), tr("支持 UTF-8 的 LRC、YRC、QRC 和 TTML，仅应用到本次播放。", "UTF-8 LRC, YRC, QRC or TTML for the current playback only."),
                    button("import-lyrics", tr("选择文件", "Choose file"), lyrics::import), palette));
            }
            if s.original_lyrics.is_some() {
                rows.push(setting_row(tr("恢复原歌词", "Restore lyrics"), tr("移除本次导入的歌词。", "Discard the imported lyrics."),
                    button("restore-lyrics", tr("恢复", "Restore"), |s, _| {
                        s.lyric_import.cancel();
                        if let Some(lines) = s.original_lyrics.take() {
                            s.lines = lines;
                            s.line = None;
                        }
                    }), palette));
            }
            rows.push(setting_row(tr("查看歌词", "Preview lyrics"), tr("在全屏播放器中查看同步效果。", "Preview timing in the full player."),
                button("preview-lyrics", tr("预览", "Preview"), |s, _| {
                    s.set_full_lyrics(true);
                    s.fullscreen = true;
                }), palette));
            panel(tr("外部歌词", "Lyric files"), rows)
        }
        SettingsTab::MediaSource => {
            let mut rows = vec![setting_row(strings.nav_library, &format!("{} {}", s.pages.library.len(), tr("首曲目", "tracks")),
                button("source-library", tr("浏览", "Browse"), |s, _| s.pages.navigate(PageId::Library)), palette)];
            if s.account.is_some() {
                rows.push(setting_row(tr("网易云音乐", "NetEase Cloud Music"),
                    s.pages.user_profile().map(|p| p.nickname.as_str()).unwrap_or(tr("未登录", "Signed out")),
                    button("source-account", tr("账号管理", "Account"), |s, _| s.pages.settings_tab = SettingsTab::Services), palette));
            }
            rows.push(setting_row(tr("流媒体服务器", "Streaming servers"), "Subsonic / Navidrome / Jellyfin",
                keycap(tr("暂不支持", "Unavailable"), palette), palette));
            #[cfg(not(target_arch = "wasm32"))]
            {
                use splayer_native::source_health::{self, Outcome};
                let stats = source_health::snapshot();
                rows.push(setting_row(tr("本次音源解析", "Source diagnostics"),
                    tr("完整地址数 / 已完成请求数 · 最近结果与耗时", "Full URLs / completed attempts · last result and time"),
                    keycap(&format!("{} {}", stats.len(), tr("路", "sources")), palette), palette));
                for (name, stat) in stats {
                    let title = match name {
                        "Cloud" => tr("个人云盘", "Cloud"),
                        "standard" => tr("网易云 · 标准", "NetEase · Standard"),
                        "exhigh" => tr("网易云 · HQ", "NetEase · HQ"),
                        "lossless" => tr("网易云 · 无损", "NetEase · Lossless"),
                        "Migu" => tr("咪咕", "Migu"),
                        "Kugou" => tr("酷狗", "Kugou"),
                        "QQ Music" => tr("QQ 音乐", "QQ Music"),
                        "Kuwo / Bodian" => tr("酷我 / 波点", "Kuwo / Bodian"),
                        _ => name,
                    };
                    let status = match stat.last {
                        Outcome::Ready => tr("已解析", "Ready"),
                        Outcome::Trial => tr("试听", "Preview"),
                        Outcome::Restricted => tr("受限", "Restricted"),
                        Outcome::Credentials => tr("登录失效", "Signed out"),
                        Outcome::Network => tr("网络错误", "Network error"),
                        Outcome::Timeout => tr("超时", "Timeout"),
                        Outcome::Challenge => tr("需要验证", "Verification required"),
                        Outcome::Http(code) => &format!("HTTP {code}"),
                        Outcome::Invalid => tr("响应异常", "Invalid response"),
                        Outcome::NoMatch => tr("未匹配", "No match"),
                        Outcome::Unplayable => tr("地址无效", "Invalid URL"),
                    };
                    let pause = if stat.remaining().is_zero() { "" } else { tr(" · 暂停中", " · Cooling down") };
                    let mut description = format!("{status} · {} ms{pause}", stat.last_ms);
                    let loads = stat.started + stat.start_errors;
                    if loads > 0 {
                        description.push_str(&format!(" · {} {}/{loads}", tr("起播", "Started"), stat.started));
                    }
                    rows.push(setting_row(title, &description,
                        keycap(&format!("{} / {}", stat.ready, stat.attempts), palette), palette));
                }
            }
            panel(tr("音乐来源", "Music sources"), rows)
        }
        SettingsTab::Download => {
            let control = if s.lines.is_empty() {
                keycap(strings.no_lyrics, palette)
            } else if cfg!(target_arch = "wasm32") {
                keycap(tr("仅原生客户端", "Native app only"), palette)
            } else if s.lyric_export.is_busy() {
                keycap(tr("保存中", "Saving"), palette)
            } else {
                button("export-lyrics", tr("另存为", "Save as"), lyrics::export)
            };
            panel(tr("保存到本地", "Save locally"), vec![
                setting_row(tr("当前歌词 · LRC", "Current lyrics · LRC"), s.current_title(), control, palette),
                toggle("save_translation", tr("保存译文", "Include translation"), tr("有译文时按相同时间戳另存一行。", "Write translations at the same timestamp."), s.save_translation, |s| &mut s.save_translation),
                setting_row(tr("歌曲下载", "Audio downloads"), tr("当前版本可保存歌词，暂不提供在线音频下载。", "Only lyrics can be saved in this version."), keycap(tr("不可用", "Unavailable"), palette), palette),
            ])
        }
        SettingsTab::LocalCache => {
            let stats = rune::ImageCache::gpu_stats();
            let mut rows = vec![setting_row(tr("图像显存占用", "Image GPU memory"),
                &format!("{} {}", stats.textures, tr("张纹理", "textures")), keycap(&format!("{:.1} MB", stats.resident_bytes as f64 / 1048576.0), palette), palette)];
            if s.account.is_some() {
                rows.push(toggle("online_covers", tr("加载在线封面", "Load online covers"),
                    tr("关闭后停止读取和请求在线封面，保留已缓存文件。", "Stop loading online artwork without deleting cached files."), s.online_covers, |s| &mut s.online_covers));
            }
            rows.push(setting_row(tr("图像内存缓存", "Image memory cache"), tr("重建图像缓存，保留当前封面与磁盘文件。", "Rebuild the cache without deleting files or current artwork."),
                button("refresh-images", tr("重新加载", "Reload"), |s, _| {
                    s.img_cache = rune::ImageCache::new(s.wake.clone());
                    s.modal = Some(("图像缓存".into(), "已重建内存缓存，封面将在使用时重新加载。".into()));
                }), palette));
            panel(tr("封面缓存", "Artwork cache"), rows)
        }
        SettingsTab::Other => panel(tr("隐私与帮助", "Privacy and help"), vec![
            toggle("record_history", tr("记录播放历史", "Record playback history"), tr("只影响本机新增的记录，不改变云端同步。", "Applies to new local entries only."), s.record_history, |s| &mut s.record_history),
            setting_row(tr("使用引导", "Getting started"), tr("重新查看初次使用说明。", "Review the first-run guide."),
                button("show-guide", tr("打开", "Open"), |s, _| {
                    s.pages.onboarding_step = 0;
                    s.pages.navigate(PageId::Onboarding);
                }), palette),
        ]),
    };

    let panel_wrapped = panel
        .key(format!("set-panel-{current:?}"))
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .transition_motion(
            Curve::tween(0.18, Easing::EASE_OUT),
            Curve::tween(0.11, Easing::EASE_IN),
        );
    let page = col().w_full().gap(if split { 18.0 } else { 12.0 }).child(header);
    if use_picker {
        return page.child(panel_wrapped);
    }

    // 没有系统菜单的窄屏仍展示所有入口，交给 Rune 换行。
    let menu = if split {
        col().w(NAV_WIDTH).padding(10.0)
    } else {
        row().w_full().padding(4.0).flex_wrap()
    }
    .key("settings-strip")
    .role("tablist")
    .focus_group()
    .gap(2.0)
    .radius(12.0)
    .continuous_corners()
    .fill(Color::srgb(palette.surface))
    .border(1.0, Color::srgb(palette.border_subtle))
    .children(SettingsTab::ALL.into_iter().map(|tab| {
        let active = current == tab;
        let title = tab.label(zh);
        let item = nav_row(tab_key(tab), "settings-nav-pill", title, active, palette).h(36.0);
        let item = if split {
            item.w_full().px(12.0)
        } else {
            item.grow(1.0).min_w(if zh { 64.0 } else { 88.0 }).justify_center()
        };
        item.child(label(
            title,
            13.0,
            if active { 600.0 } else { 500.0 },
            if active { palette.accent_fg } else { palette.muted },
        ))
        .on_press(move |state: &mut State| {
            if let Some(s) = state {
                s.pages.settings_tab = tab;
            }
        })
    }));
    if split {
        page.child(row().w_full().gap(GAP).child(menu).child(panel_wrapped))
    } else {
        page.child(menu).child(panel_wrapped)
    }
}

fn shortcut_card(s: &Session, global: bool, zh: bool, palette: Palette) -> El {
    let title = match (global, zh) {
        (true, true) => "全局快捷键",
        (true, false) => "Global shortcuts",
        (false, true) => "应用内快捷键",
        (false, false) => "In-app shortcuts",
    };
    let h = &s.hotkeys;
    let mut rows = Vec::new();
    for (index, binding) in h
        .bindings
        .iter()
        .enumerate()
        .filter(|(_, b)| b.global == global)
    {
        let active = h.recording == Some(index);
        let name = binding.title(zh);
        let value = if active {
            if zh { "请按键…" } else { "Press keys…" }.to_string()
        } else if let Some(key) = &binding.key {
            let mut caps = key.keycaps();
            if zh && key.physical_key() == rune::PhysicalKeyCode::Space {
                *caps.last_mut().unwrap() = "空格".into();
            }
            caps.join(if cfg!(target_os = "macos") { " " } else { "+" })
        } else {
            if zh { "未设置" } else { "Unset" }.to_string()
        };
        let hint = if active {
            h.warning.as_deref().unwrap_or(if zh {
                "退格清空，Esc 取消"
            } else {
                "Backspace clears, Esc cancels"
            })
        } else {
            ""
        };
        let style = if active {
            palette.primary_pill()
        } else {
            palette.secondary_pill()
        };
        let control = crate::ui::apply_press_feel(
            el().key(binding.id.clone())
                .role("button")
                .label(format!("{title} {name} {value}"))
                .focusable(true)
                .focus_on_press()
                .disabled(h.pending)
                .min_w(68.0)
                .h(30.0)
                .px(12.0)
                .radius(8.0)
                .center()
                .fill(style.bg)
                .hover_fill(if active { style.bg } else { palette.active_tint_bg() })
                .child(label(&value, 13.0, 600.0, style.fg)),
        )
        .on_press(move |state: &mut State, tx: &mut Tx| {
            if let Some(s) = state {
                s.hotkeys.begin(index);
                if s.hotkeys.recording.is_some() {
                    tx.focus(s.hotkeys.bindings[index].id.clone(), true);
                } else {
                    tx.blur();
                }
            }
        })
        .on_focus_change(move |state: &mut State, focused, _| {
            if !focused
                && let Some(s) = state
                && s.hotkeys.recording == Some(index)
            {
                s.hotkeys.cancel();
            }
        })
        .on_physical_input(move |state: &mut State, event, tx| {
            state
                .as_mut()
                .is_some_and(|s| s.hotkeys.record(index, event, tx, zh))
        });
        rows.push(setting_row(name, hint, control, palette));
    }
    if !global {
        rows.push(setting_row(
            if zh {
                "关闭最上层窗口或面板"
            } else {
                "Dismiss topmost panel"
            },
            "",
            label("Esc", 13.0, 600.0, palette.muted).px(20.0),
            palette,
        ));
    }
    setting_card(title, rows, palette)
}

fn appearance(s: &Session, strings: &Strings, palette: Palette, right_w: f32) -> El {
    let zh = strings.zh;
    // 强调色色点
    let mut preset_row = row().gap(8.0).items_center();
    for preset in AccentPreset::ALL {
        let active = s.accent_preset == preset;
        let dot_rgb = s.preset_color(preset, palette.is_dark);
        preset_row = preset_row.child(
            el().key(format!("accent-{preset:?}"))
                .role("button")
                .label(preset.label(zh).to_owned())
                .focusable(true)
                .size(26.0, 26.0)
                .radius(13.0)
                .fill(Color::srgb(dot_rgb))
                .border(
                    if active { 2.5 } else { 1.0 },
                    if active {
                        Color::srgb(palette.text)
                    } else {
                        Color::srgba_u8(255, 255, 255, 60)
                    },
                )
                .on_press(move |state: &mut State| {
                    if let Some(s) = state {
                        s.accent_preset = preset;
                    }
                }),
        );
    }

    // 布局模式切换
    let layout_tabs = segmented_tabs(
        "seg-layout",
        s.layout_mode,
        [
            ("lay-def", LayoutMode::Default),
            ("lay-full", LayoutMode::SidebarFull),
            ("lay-flt", LayoutMode::Floating),
        ]
        .map(|(key, value)| (key, value, value.label(zh))),
        false,
        palette,
        |state: &mut State, value| {
            if let Some(s) = state {
                s.layout_mode = value;
            }
        },
    );
    let theme_tabs = segmented_tabs(
        "seg-theme",
        s.theme,
        [
            ("theme-system", ThemeMode::System),
            ("theme-light", ThemeMode::Light),
            ("theme-dark", ThemeMode::Dark),
        ]
        .map(|(key, value)| (key, value, value.label(zh))),
        false,
        palette,
        |state: &mut State, value| {
            if let Some(s) = state {
                s.theme = value;
            }
        },
    );

    col()
        .w(right_w)
        .gap(16.0)
        .child(setting_card(
            if zh {
                "主题与语言"
            } else {
                "Theme & Language"
            },
            vec![
                setting_row(
                    if zh {
                        "外观模式"
                    } else {
                        "Appearance Mode"
                    },
                    if zh {
                        "默认跟随系统深浅色自动切换"
                    } else {
                        "Follows system appearance by default"
                    },
                    theme_tabs,
                    palette,
                ),
                setting_row(
                    if zh { "界面语言" } else { "Language" },
                    if zh {
                        "简体中文 / English"
                    } else {
                        "Simplified Chinese / English"
                    },
                    pill_btn(
                        "toggle-locale",
                        None,
                        strings.lang_toggle,
                        32.0,
                        12.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.locale = s.locale.toggle();
                            }
                        },
                    )
                    .min_w(80.0),
                    palette,
                ),
                setting_row(
                    if zh {
                        "动态呼吸背景"
                    } else {
                        "Dynamic Background"
                    },
                    if zh {
                        "全屏播放页开启封面主色柔和呼吸动画"
                    } else {
                        "Enable ambient cover breathing in fullscreen player"
                    },
                    switch_btn(
                        "toggle-motion",
                        s.motion_enabled,
                        strings.motion_on,
                        palette,
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.motion_enabled = !s.motion_enabled;
                            }
                        },
                    ),
                    palette,
                ),
            ],
            palette,
        ))
        .child(setting_card(
            if zh {
                "配色与布局"
            } else {
                "Accent & Layout"
            },
            vec![
                setting_row(
                    if zh {
                        "主题强调色"
                    } else {
                        "Accent Color"
                    },
                    if zh {
                        "默认霁蓝，可选其他颜色或跟随封面"
                    } else {
                        "Cerulean by default, or match the cover"
                    },
                    preset_row,
                    palette,
                ),
                setting_row(
                    if zh {
                        "窗口布局模式"
                    } else {
                        "Layout Mode"
                    },
                    if zh {
                        "默认全宽底栏 / 通高侧栏 / 悬浮圆角 Dock"
                    } else {
                        "Default / Full sidebar / Floating dock"
                    },
                    layout_tabs,
                    palette,
                ),
            ],
            palette,
        ))
}

fn general(s: &Session, zh: bool, palette: Palette, right_w: f32) -> El {
    let close_tabs = segmented_tabs(
        "seg-close",
        s.close_behavior,
        [
            ("close-pref-ask", CloseBehavior::Ask),
            ("close-pref-bg", CloseBehavior::Background),
            ("close-pref-quit", CloseBehavior::Quit),
        ]
        .map(|(key, value)| (key, value, value.label(zh))),
        false,
        palette,
        |state: &mut State, value| {
            if let Some(s) = state {
                s.set_close_behavior(value);
            }
        },
    );
    col().w(right_w).gap(16.0).child(setting_card(
                if zh { "关闭与后台托盘" } else { "Close & Background Tray" },
                vec![
                    setting_row(
                        if zh { "关闭窗口或退出时" } else { "When closing or quitting" },
                        if zh {
                            "默认每次询问；保留后台时将最小化至系统菜单栏托盘"
                        } else {
                            "Ask every time by default, or minimize to menu bar tray"
                        },
                        close_tabs,
                        palette,
                    ),
                    setting_row(
                        if zh { "后台轻量模式" } else { "Lightweight Background Mode" },
                        if zh {
                            "后台期间暂停高频画面与呼吸动画，释放 GPU 表面与非当前封面缓存，仅维持音频与托盘"
                        } else {
                            "Pauses UI animations, releases GPU surfaces and extra cover caches while keeping audio & tray active"
                        },
                        badge(
                            if zh { "已启用" } else { "Active" },
                            palette.accent_soft(0.16),
                            palette.accent_fg,
                            None,
                        ),
                        palette,
                    ),
                ],
                palette,
            ))
}

fn services(s: &Session, zh: bool, palette: Palette, right_w: f32) -> El {
    let acct_desc = if let Some(p) = s.pages.user_profile() {
        let lv = s
            .pages
            .user_level
            .map(|l| format!(" · Lv.{l}"))
            .unwrap_or_default();
        format!("{} (UID {}){lv}", p.nickname, p.user_id)
    } else if s.pages.legacy_import_available {
        "未登录 · 已检测到旧版 SPlayer-Tauri 账号可一键导入".to_string()
    } else {
        "未登录网易云账号".to_string()
    };
    let sync_desc = if let Some(err) = &s.pages.sync_error {
        format!("{}（{err}）", s.pages.sync_status)
    } else if !s.pages.sync_status.is_empty() {
        s.pages.sync_status.clone()
    } else if cfg!(any(target_os = "ios", target_os = "android")) {
        "凭据保存在此设备的应用私有数据目录中，并受平台沙盒保护".to_string()
    } else {
        "凭据独立保存于 Rplayer 数据目录（0600 权限），不修改旧版 SPlayer.app".to_string()
    };
    let import_legacy = pill_btn(
        "srv-import-legacy",
        Some(&icons::REFRESH),
        if zh { "旧版导入" } else { "Import Legacy" },
        32.0,
        12.0,
        palette.primary_pill(),
        |state: &mut State| {
            if let Some(s) = state {
                s.send_account_cmd(AccountCmd::ImportLegacy);
            }
        },
    );
    let login = pill_btn(
        "srv-open-login",
        Some(&icons::USER),
        if s.pages.is_logged_in() {
            if zh { "账号管理" } else { "Account" }
        } else {
            if zh { "扫码 / Cookie" } else { "Sign in" }
        },
        32.0,
        12.0,
        palette.secondary_pill(),
        |state: &mut State| {
            if let Some(s) = state {
                s.modal_kind = Some(ModalKind::Login);
            }
        },
    );
    let mut action_row = row().gap(8.0).child(login);
    if !cfg!(any(target_os = "ios", target_os = "android")) {
        action_row = action_row.child(import_legacy);
    }
    let mut rows = vec![
        setting_row(
            if zh {
                "网易云音乐账号"
            } else {
                "NetEase Cloud Music"
            },
            &acct_desc,
            action_row,
            palette,
        ),
        setting_row(
            if zh {
                "同步状态与安全"
            } else {
                "Sync Status & Privacy"
            },
            &sync_desc,
            if s.pages.is_logged_in() {
                pill_btn(
                    "srv-sync-now",
                    Some(&icons::REFRESH),
                    if zh { "立即同步" } else { "Sync" },
                    32.0,
                    12.0,
                    palette.secondary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.send_account_cmd(AccountCmd::SyncAll);
                        }
                    },
                )
            } else {
                badge(
                    if s.pages.legacy_import_available {
                        "可导入"
                    } else {
                        "未登录"
                    },
                    Color::srgb(palette.surface_alt),
                    palette.muted,
                    None,
                )
            },
            palette,
        ),
    ];
    if s.pages.is_logged_in() {
        rows.push(setting_row(
            if zh { "退出登录" } else { "Sign Out" },
            if zh {
                "仅清空 Rplayer 保存的凭据与缓存，不影响旧版 SPlayer.app"
            } else {
                "Clears Rplayer credentials only."
            },
            pill_btn(
                "srv-logout",
                Some(&icons::TRASH),
                if zh { "退出" } else { "Logout" },
                32.0,
                12.0,
                PillStyle {
                    bg: Color::srgb(palette.surface_alt),
                    fg: palette.danger,
                    border: None,
                },
                |state: &mut State| {
                    if let Some(s) = state {
                        s.send_account_cmd(AccountCmd::Logout);
                    }
                },
            ),
            palette,
        ));
    }
    col().w(right_w).gap(16.0).child(setting_card(
        if zh {
            "在线音乐服务"
        } else {
            "Online Music Services"
        },
        rows,
        palette,
    ))
}

fn about_backdrop(cache: &rune::ImageCache, is_dark: bool) -> rune::Image {
    static LIGHT: OnceLock<Arc<[u8]>> = OnceLock::new();
    static DARK: OnceLock<Arc<[u8]>> = OnceLock::new();
    let bytes = if is_dark {
        DARK.get_or_init(|| {
            Arc::from(include_bytes!("../assets/about-watercolor-dark.webp").as_slice())
        })
    } else {
        LIGHT.get_or_init(|| {
            Arc::from(include_bytes!("../assets/about-watercolor-light.webp").as_slice())
        })
    };
    cache.load(Arc::clone(bytes))
}

fn about_url_btn(
    key: &'static str,
    ic: Option<&'static rune::Icon>,
    title: &str,
    url: &'static str,
    style: PillStyle,
) -> El {
    pill_btn(key, ic, title, 32.0, 12.0, style, move |_: &mut State, tx: &mut Tx| {
        let _ = tx.open_url(url);
    })
}

fn about(s: &Session, zh: bool, palette: Palette, right_w: f32) -> El {
    let tr = |zh_text: &'static str, en_text: &'static str| if zh { zh_text } else { en_text };

    let bg_img = about_backdrop(&s.img_cache, palette.is_dark);
    let badge_bg = if palette.is_dark {
        Color::srgba_u8(35, 35, 33, 214)
    } else {
        Color::srgba_u8(250, 249, 246, 224)
    };
    let badge_border = Color::srgba_u8(
        if palette.is_dark { 240 } else { 35 },
        if palette.is_dark { 237 } else { 35 },
        if palette.is_dark { 230 } else { 33 },
        if palette.is_dark { 36 } else { 28 },
    );

    let hero = el()
        .key("about-hero")
        .w_full()
        .h(206.0)
        .radius(14.0)
        .continuous_corners()
        .clip_rounded(14.0)
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(bg_img.pixels(), rune::SurfaceFit::Fill),
        )
        .child(
            col()
                .w_full()
                .h_full()
                .center()
                .gap(8.0)
                .px(20.0)
                .child(
                    el().size(64.0, 64.0)
                        .radius(16.0)
                        .continuous_corners()
                        .fill(badge_bg)
                        .border(1.0, badge_border)
                        .shadow(4.0, 14.0, Color::srgba_u8(0, 0, 0, if palette.is_dark { 82 } else { 24 }))
                        .center()
                        .child(crate::brand::Mark::Symbol.view(palette)),
                )
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(label("Rplayer", 20.0, 700.0, palette.text))
                        .child(badge(
                            concat!("v", env!("CARGO_PKG_VERSION")),
                            palette.accent_soft(0.18),
                            palette.accent_fg,
                            None,
                        )),
                )
                .child(
                    label(
                        tr(
                            "原生跨平台 Rust + Rune 音乐播放器 · 本地无损与云端曲库",
                            "Native Rust + Rune music player for local & cloud libraries",
                        ),
                        13.0,
                        400.0,
                        palette.muted,
                    )
                    .wrap(),
                ),
        );

    let (update_desc, download_info): (String, Option<updater::ReleaseInfo>) =
        match &s.updater.status {
        UpdateStatus::Checking => (
            tr("正在检查新版本…", "Checking for updates…").into(),
            None,
        ),
        UpdateStatus::Latest => (
            tr("当前已是最新版本", "You're up to date").into(),
            None,
        ),
        UpdateStatus::Available(info) => {
            let kind = if info.is_prerelease {
                tr("发现 Beta 测试版", "Beta update available")
            } else {
                tr("发现新版本", "Update available")
            };
            (format!("{kind} {}", info.tag), Some(info.clone()))
        }
        UpdateStatus::Downloading {
            info,
            downloaded,
            total,
        } => {
            let mib = *downloaded as f64 / 1_048_576.0;
            let progress = total
                .filter(|&size| size > 0)
                .map(|size| format!("{}% · {mib:.1} MiB", downloaded.saturating_mul(100) / size))
                .unwrap_or_else(|| format!("{mib:.1} MiB"));
            (
                format!(
                    "{} {} · {progress}",
                    tr("正在下载更新", "Downloading update"),
                    info.tag
                ),
                None,
            )
        }
        UpdateStatus::Ready { info, .. } if cfg!(target_os = "android") => (
            format!("{} · {}", info.tag, tr(
                "校验通过。若系统要求授权，请允许此来源安装后返回，再点安装更新。",
                "Verified. If prompted, allow installs from this source, then return and tap Install again.",
            )),
            Some(info.clone()),
        ),
        UpdateStatus::Ready { info, .. } => (
            format!(
                "{} {}",
                tr("更新已下载并通过校验", "Update downloaded and verified"),
                info.tag
            ),
            Some(info.clone()),
        ),
        UpdateStatus::Installing { info } => (
            format!(
                "{} {}",
                tr("正在退出并安装更新", "Closing to install update"),
                info.tag
            ),
            None,
        ),
        UpdateStatus::Error(err) => (
            format!("{}: {err}", tr("更新失败", "Update failed")),
            None,
        ),
        UpdateStatus::Idle if updater::UpdateState::supported() => (
            tr(
                "通过 GitHub Releases 检测更新，并支持校验后应用内安装",
                "Checks GitHub Releases and installs verified updates in the app",
            )
            .into(),
            None,
        ),
        UpdateStatus::Idle => (
            tr(
                "当前平台请在官网或发布页查看新版本",
                "Visit the website or releases page for updates",
            )
            .into(),
            None,
        ),
        };

    let check_btn = if let Some(info) = download_info {
        let ready = matches!(s.updater.status, UpdateStatus::Ready { .. });
        let text = if ready && cfg!(target_os = "android") {
            tr("安装更新", "Install")
        } else if ready {
            tr("重启并更新", "Restart and Update")
        } else {
            tr("下载更新", "Download Update")
        };
        pill_btn(
            "about-check-updates",
            Some(&icons::DOWNLOAD),
            text,
            32.0,
            12.0,
            palette.primary_pill(),
            move |state: &mut State, tx: &mut Tx| {
                let Some(s) = state else { return };
                if matches!(s.updater.status, UpdateStatus::Available(_)) {
                    s.updater
                        .start_download(info.clone(), s.include_beta_updates, s.wake.clone());
                } else if ready {
                    match s.updater.start_install() {
                        Ok(()) if s.updater.installing => tx.quit(),
                        Ok(()) => {}
                        Err(err) => s.updater.status = UpdateStatus::Error(err),
                    }
                }
            },
        )
    } else {
        let text = if s.updater.checking {
            tr("检查中…", "Checking…")
        } else if s.updater.downloading {
            tr("下载中…", "Downloading…")
        } else if s.updater.installing {
            tr("正在安装…", "Installing…")
        } else {
            tr("检查更新", "Check for Updates")
        };
        pill_btn(
            "about-check-updates",
            Some(&icons::REFRESH),
            text,
            32.0,
            12.0,
            palette.secondary_pill(),
            |state: &mut State| {
                if let Some(s) = state
                    && !s.updater.checking
                    && !s.updater.downloading
                    && !s.updater.installing
                {
                    s.updater
                        .start_check(s.include_beta_updates, true, s.wake.clone());
                }
            },
        )
    };

    let mut update_rows = vec![setting_row(
        &format!("{} v{}", tr("版本", "Version"), env!("CARGO_PKG_VERSION")),
        &update_desc,
        check_btn,
        palette,
    )];
    // 参照 Rclash：自动检测失败时提供对应通道的 GitHub Releases 兜底入口。
    if matches!(s.updater.status, UpdateStatus::Error(_)) {
        let fallback_url = if s.include_beta_updates {
            updater::RELEASES_URL
        } else {
            updater::LATEST_RELEASE_URL
        };
        update_rows.push(setting_row(
            "GitHub Releases",
            tr(
                "网络受限时可直接前往发布页下载",
                "Open the releases page to download manually",
            ),
            about_url_btn(
                "about-update-fallback",
                Some(&icons::DOWNLOAD),
                tr("前往下载", "Download"),
                fallback_url,
                palette.secondary_pill(),
            ),
            palette,
        ));
    }
    update_rows.push(setting_row(
        tr("接收 Beta 测试版更新", "Receive Beta Updates"),
        tr(
            "提前体验新功能，包含预发布测试版本",
            "Get early access to prerelease builds before stable release",
        ),
        switch_btn(
            "include_beta_updates",
            s.include_beta_updates,
            tr("接收 Beta 测试版更新", "Receive Beta Updates"),
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.set_include_beta_updates(!s.include_beta_updates);
                }
            },
        ),
        palette,
    ));
    let updates_card = setting_card(
        tr("软件更新", "Software Updates"),
        update_rows,
        palette,
    );

    let site_url = updater::website_url(zh);
    let resources_card = setting_card(
        tr("官网与帮助", "Website & Resources"),
        vec![
            setting_row(
                tr("官方网站", "Official Website"),
                "2716190547.github.io/Rplayer",
                about_url_btn(
                    "about-open-website",
                    Some(&icons::GLOBE),
                    tr("访问官网", "Visit Website"),
                    site_url,
                    palette.secondary_pill(),
                ),
                palette,
            ),
            setting_row(
                tr("发行说明与下载", "Releases & Downloads"),
                "github.com/2716190547/Rplayer/releases",
                about_url_btn(
                    "about-open-releases",
                    Some(&icons::DOWNLOAD),
                    tr("发布页", "Releases"),
                    updater::RELEASES_URL,
                    palette.secondary_pill(),
                ),
                palette,
            ),
            setting_row(
                tr("使用引导", "Getting Started"),
                tr("重新查看初次使用说明与核心功能。", "Review the first-run guide."),
                pill_btn(
                    "about-open-guide",
                    Some(&icons::SPARKLES),
                    tr("打开", "Open"),
                    32.0,
                    12.0,
                    palette.secondary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.pages.onboarding_step = 0;
                            s.pages.navigate(PageId::Onboarding);
                        }
                    },
                ),
                palette,
            ),
        ],
        palette,
    );

    let oss_card = setting_card(
        tr("开源与致谢", "Open Source & Credits"),
        vec![
            setting_row(
                tr("源代码", "Source Code"),
                tr(
                    "github.com/2716190547/Rplayer · 演进自 SPlayer-Tauri，参考 SPlayer-Next（@imsyy）",
                    "github.com/2716190547/Rplayer · Evolved from SPlayer-Tauri, inspired by SPlayer-Next (@imsyy)",
                ),
                about_url_btn(
                    "about-open-github",
                    Some(&icons::ARROW_UP_RIGHT),
                    "GitHub",
                    updater::REPO_URL,
                    palette.secondary_pill(),
                ),
                palette,
            ),
            setting_row(
                tr("运行环境", "Platform"),
                std::env::consts::ARCH,
                keycap(std::env::consts::OS, palette),
                palette,
            ),
            setting_row(
                tr("开源许可", "License"),
                tr(
                    "完整保留原始版权与修改说明，修改与分发须同样采用 AGPL-3.0。",
                    "Preserves original notices; modifications and redistribution require AGPL-3.0.",
                ),
                about_url_btn(
                    "about-open-license",
                    None,
                    "AGPL-3.0",
                    updater::LICENSE_URL,
                    palette.tinted_pill(),
                ),
                palette,
            ),
            setting_row(
                tr("核心依赖", "Dependencies"),
                "Rune (MIT) · roxmltree (MIT / Apache-2.0) · Lucide (ISC) · OpenCC",
                keycap("Rust", palette),
                palette,
            ),
        ],
        palette,
    );

    col()
        .w(right_w)
        .gap(16.0)
        .child(hero)
        .child(updates_card)
        .child(resources_card)
        .child(oss_card)
}

#[cfg(all(
    test,
    not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
))]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn narrow_settings_reach_every_category_without_horizontal_scrolling() {
        use crate::ui::Locale;
        for (width, locale) in [
            (320.0, Locale::EnUs),
            (390.0, Locale::ZhCn),
            (390.0, Locale::EnUs),
            (560.0, Locale::ZhCn),
        ] {
            let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
            s.pages.navigate(PageId::Settings);
            s.locale = locale;
            s.motion_enabled = false;
            let mut rt = rune::Runtime::new(
                Some(s),
                crate::view,
                (width, 820.0),
                rune::Env::new(false, 2.0),
            );
            rt.frame(0.0);
            if rune::popup_menu_supported() {
                assert!(rt.presented("settings-strip").is_none());
                let [x, _, w, _] = rt.presented("settings-picker").unwrap().0;
                assert!(x >= 0.0 && x + w <= width);
                rt.click("settings-picker");
                rt.frame(0.016);
                let menu = rt.popup_menu().unwrap();
                assert_eq!(menu.selected_id(), Some("set-tab-Appearance"));
                for tab in SettingsTab::ALL {
                    let item = menu.find(&tab_key(tab)).unwrap();
                    assert_eq!(item.title(), tab.label(locale.is_zh()));
                }
                rt.resolve_popup(None).unwrap();
                assert_eq!(rt.state.as_ref().unwrap().pages.settings_tab, SettingsTab::Appearance);
                rt.click("settings-picker");
                rt.frame(0.016);
                rt.resolve_popup(Some("set-tab-About")).unwrap();
            } else {
                let [left, top, w, h] = rt.presented("settings-strip").unwrap().0;
                assert!(left >= 0.0 && left + w <= width);
                for tab in SettingsTab::ALL {
                    let key = tab_key(tab);
                    let [x, y, tw, th] = rt.presented(&key).unwrap().0;
                    assert!(x >= left && x + tw <= left + w, "{key} @ {width}");
                    assert!(y >= top && y + th <= top + h, "{key} @ {width}");
                }
                rt.click("set-tab-About");
            }
            assert_eq!(rt.state.as_ref().unwrap().pages.settings_tab, SettingsTab::About);
        }
    }

    #[test]
    fn partial_preferences_preserve_defaults_and_delay_the_first_line() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.apply_preferences(&serde_json::json!({
            "lyric_offset_ms": -500,
            "show_translation": false,
            "shortcuts": false,
            "close_behavior": "background"
        }));
        s.lines = splayer_core::lyrics::parse("[00:00.00]开始");
        assert_eq!(s.lyric_index_at(499), None);
        assert_eq!(s.lyric_index_at(500), Some(0));
        assert!(
            s.record_history
                && s.bar_lyrics
                && !s.show_translation
                && !s.shortcuts
                && !s.include_beta_updates
        );
        assert_eq!(s.close_behavior, CloseBehavior::Background);
    }

    #[test]
    fn about_tab_opens_localized_website_and_toggles_beta_updates() {
        let mut s = Session::open("missing.wav".into(), Arc::new(|| {}));
        s.pages.navigate(PageId::Settings);
        s.pages.settings_tab = SettingsTab::About;
        s.include_beta_updates = false;
        let mut rt = rune::Runtime::new(
            Some(s),
            crate::view,
            (1240.0, 820.0),
            rune::Env::new(false, 2.0),
        );
        rt.frame(0.0);

        assert!(rt.presented("about-hero").is_some());
        assert!(rt.presented("about-open-website").is_some());
        assert!(rt.presented("include_beta_updates").is_some());
        rt.click("about-open-website");
        assert_eq!(rt.take_url_requests(), vec![splayer_core::update::WEBSITE_ZH_CN]);

        rt.update(|state, _| {
            let s = state.as_mut().unwrap();
            s.locale = crate::ui::Locale::EnUs;
        });
        rt.click("about-open-website");
        assert_eq!(rt.take_url_requests(), vec![splayer_core::update::WEBSITE_EN]);

        rt.click("about-open-releases");
        rt.update(|_, tx| tx.scroll_into_view("about-open-github"));
        rt.frame(0.0);
        rt.click("about-open-github");
        rt.update(|_, tx| tx.scroll_into_view("about-open-license"));
        rt.frame(0.0);
        rt.click("about-open-license");
        assert_eq!(
            rt.take_url_requests(),
            vec![
                updater::RELEASES_URL,
                updater::REPO_URL,
                updater::LICENSE_URL
            ]
        );
        rt.update(|_, tx| tx.scroll_into_view("include_beta_updates"));
        rt.frame(0.0);

        // 注入测试版候选后，关闭 Beta 开关必须立即清除候选。
        rt.click("include_beta_updates");
        assert!(rt.state.as_ref().unwrap().include_beta_updates);
        rt.update(|state, _| {
            let s = state.as_mut().unwrap();
            s.updater.status = UpdateStatus::Available(updater::ReleaseInfo {
                tag: "v9.9.9-beta.1".into(),
                version: "9.9.9-beta.1".into(),
                url: format!("{}/tag/v9.9.9-beta.1", updater::RELEASES_URL),
                is_prerelease: true,
                assets: Vec::new(),
            });
        });
        rt.click("about-check-updates");
        assert!(rt.take_url_requests().is_empty());
        assert!(matches!(
            rt.state.as_ref().unwrap().updater.status,
            UpdateStatus::Downloading { .. }
        ));
        rt.click("include_beta_updates");
        let s = rt.state.as_ref().unwrap();
        assert!(!s.include_beta_updates);
        assert_eq!(s.updater.status, UpdateStatus::Idle);

        // 检测失败时兜底链接按 Beta 开关区分 /releases 与 /releases/latest。
        rt.update(|state, _| {
            state.as_mut().unwrap().updater.status = UpdateStatus::Error("timeout".into());
        });
        rt.click("about-update-fallback");
        assert_eq!(rt.take_url_requests(), vec![updater::LATEST_RELEASE_URL]);
        rt.click("include_beta_updates");
        rt.update(|state, _| {
            state.as_mut().unwrap().updater.status = UpdateStatus::Error("timeout".into());
        });
        rt.click("about-update-fallback");
        assert_eq!(rt.take_url_requests(), vec![updater::RELEASES_URL]);

        // 窄屏 360px 下关键入口仍在视口宽度内。
        let mut narrow = Session::open("missing.wav".into(), Arc::new(|| {}));
        narrow.pages.navigate(PageId::Settings);
        narrow.pages.settings_tab = SettingsTab::About;
        let mut narrow_rt = rune::Runtime::new(
            Some(narrow),
            crate::view,
            (360.0, 820.0),
            rune::Env::new(false, 2.0),
        );
        narrow_rt.frame(0.0);
        for key in ["about-hero", "about-check-updates", "include_beta_updates", "about-open-website"] {
            let ([x, _, width, _], _) =
                narrow_rt.presented(key).unwrap_or_else(|| panic!("missing {key}"));
            assert!(x >= 0.0 && x + width <= 360.0, "{key} {x} {width}");
        }
    }
}
