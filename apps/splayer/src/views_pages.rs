//! 全部内容页面与功能弹窗视图。

use crate::{
    Session, State,
    account_sync::{AccountCmd, DetailSource, QrState},
    color::alpha,
    icons,
    pages::{
        CatalogRow, CloseBehavior, DownloadTab, FavoriteTab, LikedTab, ModalKind, PageId,
        PlaylistBrief, SearchTab, SettingsTab, StreamingTab, filter_catalog, format_bytes_gb,
        summarize_albums, summarize_artists, summarize_folders,
    },
    playback::ListAction,
    ui::{
        LayoutClass, Palette, PillStyle, SongRowProps, Strings, badge, clamp_modal_width,
        cover_art, cover_card, cover_card_img, empty_state, format_duration_ms, grid_card_w,
        grid_cols, icon_el, label, modal_card, modal_shell, motion, pill_btn, section_header,
        seg_tab, segmented_tabs, song_row, tabular_label, timestamp,
    },
};
use rune::{
    Align, Color, Curve, Easing, El, ScrollSpec, Shape, TextStyle, Transition, Tx, col, el, row,
    text_input,
};

// 长列表只为进入滚动视口的行加载封面。离开页面时 Rune 不保证先发不可见事件。
pub(crate) fn visible_cover(
    s: &Session,
    key: String,
    url: Option<&str>,
    size: f32,
    render: impl FnOnce(String, Option<&rune::Image>) -> El,
) -> El {
    let Some(url) = url else {
        return render(key, None);
    };
    let image = if s.visible_covers.contains(&key) {
        s.image_for(Some(url), size)
    } else {
        None
    };
    let row = render(key.clone(), image.as_ref());
    let unmount_key = key.clone();
    row.on_visible(move |state: &mut State, visible, _| {
        if let Some(s) = state {
            if visible {
                s.visible_covers.insert(key.clone());
            } else {
                s.visible_covers.remove(&key);
            }
        }
    })
    .on_unmount(move |state: &mut State, tx| {
        if let Some(s) = state {
            s.visible_covers.remove(&unmount_key);
        }
        tx.live_only();
    })
}

fn virtual_songs(
    count: usize,
    w: f32,
    palette: Palette,
    get: impl Fn(&Session, usize) -> &CatalogRow + Clone + 'static,
    key: fn(&CatalogRow, usize) -> String,
) -> El {
    let get_key = get.clone();
    col()
        .w_full()
        .gap(2.0)
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            count,
            if w - 18.0 < 460.0 { 56.0 } else { 52.0 },
            move |state: &State, idx| key(get_key(state.as_ref().unwrap(), idx), idx).into(),
            move |state: &State, idx| {
                let s = state.as_ref().unwrap();
                let item = get(s, idx);
                catalog_song_row(s, item, idx, key(item, idx), palette, w - 18.0)
            },
        )
}

fn catalog_song_row(
    s: &Session,
    item: &CatalogRow,
    index: usize,
    key: String,
    palette: Palette,
    w: f32,
) -> El {
    let online = item.online_track.clone();
    let like_track = online.clone();
    let id = item.id.clone();
    let local = online.is_none().then(|| std::rc::Rc::new(item.clone()));
    // 在线列表只捕获共享曲目，触发操作后再构建完整行。
    let get_row = move || match &online {
        Some(track) => crate::pages::catalog_row_from_online(track.clone()),
        None => local.as_deref().unwrap().clone(),
    };
    let menu_row = get_row.clone();
    let active = s.row_active(item, index);
    visible_cover(s, key, item.cover_url.as_deref(), 48.0, |key, image| {
        song_row(
            SongRowProps {
                key,
                index,
                title: &item.title,
                artist: &item.artist,
                album: &item.album,
                format: if active {
                    s.playback.quality.unwrap_or(&item.format)
                } else {
                    &item.format
                },
                duration_ms: item.duration_ms,
                image,
                active,
                playing: s.audio.state == rune::PlayerState::Playing,
                liked: s.pages.is_liked(item),
                zh: s.locale == crate::ui::Locale::ZhCn,
                width: w,
            },
            palette,
            move |state: &mut State| {
                if let Some(s) = state {
                    s.play_row(index, get_row());
                }
            },
            move |state: &mut State| {
                if let Some(s) = state {
                    if let Some(track) = &like_track {
                        s.toggle_online_like(track.clone());
                    } else {
                        s.toggle_local_like(&id);
                    }
                }
            },
        )
        .on_secondary_press(move |state: &mut State, point, _| {
            if let Some(s) = state {
                s.song_menu = Some((menu_row(), point));
            }
        })
    })
}

pub(super) fn song_menu(
    s: &Session,
    item: &CatalogRow,
    point: &rune::PointerPress,
    strings: &Strings,
    palette: Palette,
    w: f32,
    h: f32,
) -> El {
    let pause = s.is_current_row(item) && s.audio.state == rune::PlayerState::Playing;
    let liked = s.pages.is_liked(item);
    let mut menu = col()
        .key("song-menu")
        .role("menu")
        .label(item.title.clone())
        .absolute(
            point.x.clamp(6.0, (w - 194.0).max(6.0)),
            point.y.clamp(6.0, (h - 246.0).max(6.0)),
        )
        .w(188.0)
        .px(6.0)
        .py(6.0)
        .radius(12.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .shadow(6.0, 22.0, Color::srgba_u8(0, 0, 0, 44))
        .modal(true, |state: &mut State| {
            if let Some(s) = state {
                s.song_menu = None;
            }
        });
    for (key, icon, caption) in [
        (
            "song-play",
            if pause {
                &icons::PAUSE_FILLED
            } else {
                &icons::PLAY_FILLED
            },
            if pause { strings.pause } else { strings.play },
        ),
        (
            "song-play-next",
            &icons::SKIP_FORWARD,
            strings.tr("下一首播放", "Play next"),
        ),
        (
            "song-append-queue",
            &icons::LIST_MUSIC,
            strings.tr("追加到队列", "Add to queue"),
        ),
        (
            "song-add-playlist",
            &icons::PLUS,
            strings.tr("加入歌单", "Add to playlist"),
        ),
        (
            "song-like",
            if liked {
                &icons::HEART_FILLED
            } else {
                &icons::HEART
            },
            crate::ui::like_action(strings.zh, liked),
        ),
        (
            "song-copy",
            &icons::COPY,
            strings.tr("复制歌名和歌手", "Copy title and artist"),
        ),
        (
            "song-info",
            &icons::INFO,
            strings.tr("曲目详情", "Track details"),
        ),
    ] {
        menu = menu.child(
            row()
                .key(key)
                .role("menuitem")
                .label(caption)
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(10.0)
                .radius(7.0)
                .items_center()
                .gap(10.0)
                .hover_fill(palette.hover_bg())
                .child(icon_el(icon, 15.0, palette.muted))
                .child(label(caption, 13.0, 500.0, palette.text))
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    let Some(s) = state else { return };
                    let Some((track, _)) = s.song_menu.take() else {
                        return;
                    };
                    match key {
                        "song-play" if s.is_current_row(&track) => s.press(),
                        "song-play" => s.play_catalog_row(track),
                        "song-play-next" => s.play_next_in_queue(track),
                        "song-append-queue" => s.append_to_queue(track),
                        "song-add-playlist" => {
                            s.modal_kind = Some(ModalKind::AddToPlaylist {
                                track_id: track.id.clone(),
                            });
                        }
                        "song-like" => match track.online_track {
                            Some(t) => s.toggle_online_like(t),
                            None => s.toggle_local_like(&track.id),
                        },
                        "song-copy" => tx.copy(format!("{} - {}", track.title, track.artist)),
                        _ => {
                            s.modal = Some((
                                caption.into(),
                                format!(
                                    "{} · {}\n{}\n{} · {}",
                                    track.title,
                                    track.artist,
                                    track.album,
                                    if track.format.is_empty() {
                                        "NET"
                                    } else {
                                        &track.format
                                    },
                                    timestamp(track.duration_ms / 1000)
                                ),
                            ))
                        }
                    }
                }),
        );
    }
    menu
}

pub fn page_content(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    avail_w: f32,
    layout: LayoutClass,
) -> El {
    let pad_x = layout.page_pad_x();
    let w = (avail_w - pad_x * 2.0).clamp(240.0, layout.page_max_w());
    let inner = match s.pages.page {
        PageId::Home | PageId::Player => home_view(s, strings, palette, w),
        PageId::Library => library_view(s, strings, palette, w),
        PageId::OnlineDetail => online_detail(s, strings, palette, w),
        PageId::Artists => artists_view(s, strings, palette, w),
        PageId::Albums => albums_view(s, strings, palette, w),
        PageId::Folders => folders_view(s, strings, palette, w),
        PageId::Stats => stats_view(s, strings, palette, w),
        PageId::Liked => liked_view(s, strings, palette, w),
        PageId::Favorites => favorites_view(s, strings, palette, w),
        PageId::Daily => daily_view(s, strings, palette, w),
        PageId::Cloud => cloud_view(s, strings, palette, w),
        PageId::Download => download_view(s, strings, palette, w),
        PageId::Streaming => streaming_view(s, strings, palette, w),
        PageId::History => history_view(s, strings, palette, w),
        PageId::Playlists | PageId::Collection => collection_view(s, strings, palette, w),
        PageId::Search => search_view(s, strings, palette, w),
        PageId::Queue => queue_page_view(s, strings, palette, w),
        PageId::Settings => crate::settings::settings_view(s, strings, palette, w),
        PageId::Onboarding => onboarding_view(s, strings, palette, w),
    };

    let dock = if layout.is_mobile() {
        crate::views_shell::MOBILE_DOCK_OVERLAP
    } else {
        0.0
    };
    col()
        .key("page-scroll")
        .scroll_margin(dock)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .justify_center()
                .px(pad_x)
                .pt(if layout.is_mobile() { 8.0 } else { 12.0 })
                .pb(if layout.is_mobile() {
                    dock + 12.0
                } else {
                    44.0
                })
                .child(
                    inner
                        .key(format!("page-{:?}", s.pages.page))
                        .w(w)
                        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
                        .transition_motion(
                            Curve::tween(0.18, Easing::EASE_OUT),
                            Curve::tween(0.12, Easing::EASE_IN),
                        ),
                ),
        )
}

/// 首页：克制的开放式唱片编辑布局（无 KPI 仪表框、无彩虹快捷磁贴、无卡片嵌套）。
fn home_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let liked_count = s.pages.total_liked_count();
    let profile = s.pages.user_profile();

    // 1. 简洁页头：仅呈现页面标题、真实状态和单一主操作。
    let header_title = if zh { "现在就听" } else { "Listen Now" };
    let header_sub = if let Some(p) = profile {
        let lv = s
            .pages
            .user_level
            .map(|l| format!(" · Lv.{l}"))
            .unwrap_or_default();
        if s.pages.is_syncing {
            if zh {
                format!("{}{} · 正在同步", p.nickname, lv)
            } else {
                format!("{}{} · Syncing", p.nickname, lv)
            }
        } else {
            format!("{}{}", p.nickname, lv)
        }
    } else if s.pages.legacy_import_available {
        if zh {
            "检测到旧版 SPlayer 账号，可一键导入".to_string()
        } else {
            "Legacy SPlayer account detected".to_string()
        }
    } else if zh {
        "本地与云端音乐库".to_string()
    } else {
        "Local & cloud library".to_string()
    };
    let header_action = if profile.is_some() {
        el()
    } else if s.pages.legacy_import_available {
        pill_btn(
            "home-import-btn",
            Some(&icons::REFRESH),
            if zh { "导入账号" } else { "Import" },
            30.0,
            14.0,
            palette.primary_pill(),
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = Some(ModalKind::Login);
                }
            },
        )
    } else {
        el()
    };
    let page_head = row()
        .w_full()
        .items_end()
        .justify_between()
        .gap(16.0)
        .pb(14.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], Color::srgb(palette.border_subtle))
        .child(
            col()
                .gap(4.0)
                .grow(1.0)
                .min_w(0.0)
                .child(label(header_title, 28.0, 700.0, palette.text).max_lines(1))
                .child(label(&header_sub, 12.5, 400.0, palette.muted).max_lines(1)),
        )
        .child(header_action);

    // 2. 开放式精选焦点区：直接铺在画布上，无重边框/渐变盒子包装。
    //    若已加载每日推荐且用户尚未切歌，优先展示真实日推首曲而非本地测试音。
    let hero_source = if !s.pages.daily_songs.is_empty() {
        &s.pages.daily_songs
    } else {
        &s.pages.library
    };
    let use_daily_lead = s.active_online_track.is_none() && !s.pages.daily_songs.is_empty();
    let featured_row = if use_daily_lead {
        s.pages.daily_songs.first()
    } else {
        None
    };
    let hero_title = featured_row
        .as_ref()
        .map(|r| r.title.as_str())
        .unwrap_or_else(|| s.current_title());
    let hero_artist = featured_row
        .as_ref()
        .map(|r| r.artist.as_str())
        .unwrap_or_else(|| s.current_artist());
    let hero_album = featured_row
        .as_ref()
        .map(|r| r.album.as_str())
        .unwrap_or_else(|| s.current_album());
    let hero_img = featured_row
        .as_ref()
        .and_then(|r| s.image_for(r.cover_url.as_deref(), 256.0))
        .or_else(|| s.current_cover());
    let hero_play_item = featured_row.cloned();
    let hero_meta = if hero_album.is_empty() || hero_album == hero_artist {
        hero_artist.to_string()
    } else {
        format!("{hero_artist} · {hero_album}")
    };

    let hero_list_start = usize::from(use_daily_lead && hero_source.len() > 1);
    let hero_preview_end = (hero_list_start + 4).min(hero_source.len());
    let mut hero_queue = col().w_full().min_w(0.0);
    for (pos, idx) in (hero_list_start..hero_preview_end).enumerate() {
        let item = hero_source[idx].clone();
        let id = item.id.clone();
        let row_img = s.image_for(item.cover_url.as_deref(), 48.0);
        let mut line_item = row()
            .key(format!("hero-track-{id}"))
            .role("button")
            .label(item.title.clone())
            .focusable(true)
            .w_full()
            .h(48.0)
            .px(8.0)
            .gap(12.0)
            .radius(8.0)
            .items_center()
            .justify_between()
            .press_scale(0.99)
            .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
            .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.18, Easing::EASE_OUT),
                Curve::tween(0.10, Easing::EASE_IN),
            )
            .enter_delay(0.025 * pos as f32)
            .hover_fill(palette.hover_bg())
            .child(
                row()
                    .gap(10.0)
                    .items_center()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(cover_art(
                        34.0,
                        6.0,
                        row_img.as_ref(),
                        palette.accent_fg,
                        false,
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(1.0)
                            .child(label(&item.title, 13.0, 550.0, palette.text).max_lines(1))
                            .child(label(&item.artist, 11.5, 400.0, palette.muted).max_lines(1)),
                    ),
            )
            .child(tabular_label(
                &format_duration_ms(item.duration_ms),
                11.5,
                450.0,
                palette.subtle,
            ))
            .on_press(move |state: &mut State| {
                if let Some(s) = state {
                    s.play_catalog_row(item.clone());
                }
            });
        if pos > 0 {
            line_item =
                line_item.border_sides([1.0, 0.0, 0.0, 0.0], Color::srgb(palette.border_subtle));
        }
        hero_queue = hero_queue.child(line_item);
    }

    let hero_split = w >= 760.0;
    let hero_cover_sz = if w >= 760.0 {
        152.0
    } else if w >= 500.0 {
        120.0
    } else {
        96.0
    };
    let hero_right_w = (w * 0.46 - 32.0).max(240.0);
    let hero = row()
        .w_full()
        .gap(32.0)
        .items_center()
        .child(
            row()
                .gap(if w < 500.0 { 14.0 } else { 22.0 })
                .items_center()
                .w(if hero_split { w * 0.54 } else { w })
                .child(
                    el().key("hero-cover-btn")
                        .role("button")
                        .label(hero_title.to_owned())
                        .help(strings.fullscreen_enter)
                        .focusable(true)
                        .hover_scale(1.02)
                        .press_scale(0.97)
                        .press_motion(Curve::tween(0.09, Easing::EASE_OUT), motion::SNAP)
                        .shadow(
                            10.0,
                            28.0,
                            Color::srgba_u8(0, 0, 0, if palette.is_dark { 72 } else { 32 }),
                        )
                        .radius(14.0)
                        .continuous_corners()
                        .child(cover_art(
                            hero_cover_sz,
                            14.0,
                            hero_img.as_ref(),
                            palette.accent_fg,
                            false,
                        ))
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.fullscreen = true;
                            }
                        }),
                )
                .child(
                    col()
                        .gap(if w < 500.0 { 5.0 } else { 8.0 })
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            label(
                                hero_title,
                                if w < 500.0 { 18.0 } else { 22.0 },
                                700.0,
                                palette.text,
                            )
                            .max_lines(2),
                        )
                        .child(
                            label(
                                &hero_meta,
                                if w < 500.0 { 12.0 } else { 13.0 },
                                400.0,
                                palette.muted,
                            )
                            .max_lines(1),
                        )
                        .child(
                            row()
                                .gap(8.0)
                                .pt(if w < 500.0 { 6.0 } else { 10.0 })
                                .child(pill_btn(
                                    "hero-play",
                                    Some(&icons::PLAY_FILLED),
                                    if zh { "播放" } else { "Play" },
                                    34.0,
                                    if w < 500.0 { 14.0 } else { 18.0 },
                                    palette.primary_pill(),
                                    move |state: &mut State| {
                                        if let Some(s) = state {
                                            if let Some(item) = hero_play_item.clone() {
                                                s.play_catalog_row(item);
                                            } else {
                                                s.press();
                                            }
                                        }
                                    },
                                ))
                                .child(pill_btn(
                                    "hero-open-full",
                                    Some(&icons::MAXIMIZE),
                                    if zh { "全屏歌词" } else { "Lyrics" },
                                    34.0,
                                    if w < 500.0 { 11.0 } else { 14.0 },
                                    palette.secondary_pill(),
                                    |state: &mut State| {
                                        if let Some(s) = state {
                                            s.fullscreen = true;
                                        }
                                    },
                                )),
                        ),
                ),
        )
        .child(if hero_split {
            hero_queue.w(hero_right_w)
        } else {
            el()
        });

    // 3. 克制的单色快捷入口条（取代彩虹图标大卡片网格）。
    let quick_pill =
        |key: &'static str, ic: &'static rune::Icon, title: String, on_press: fn(&mut State)| {
            row()
                .key(key)
                .role("button")
                .label(title.clone())
                .focusable(true)
                .h(38.0)
                .px(14.0)
                .gap(8.0)
                .radius(10.0)
                .continuous_corners()
                .items_center()
                .press_scale(0.96)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .fill(Color::srgb(palette.surface_alt))
                .hover_brightness(1.05)
                .child(icon_el(ic, 15.0, palette.muted))
                .child(label(&title, 13.0, 500.0, palette.text).max_lines(1))
                .on_press(on_press)
        };
    let liked_label = if liked_count > 0 {
        if zh {
            format!("我喜欢的 · {liked_count}")
        } else {
            format!("Liked · {liked_count}")
        }
    } else {
        strings.nav_liked.to_string()
    };
    let cloud_label = if s.pages.cloud_count > 0 {
        if zh {
            format!("云盘 · {}", s.pages.cloud_count)
        } else {
            format!("Cloud · {}", s.pages.cloud_count)
        }
    } else {
        strings.nav_cloud.to_string()
    };
    let qa_daily = quick_pill(
        "qa-daily",
        &icons::CALENDAR,
        strings.nav_daily.to_string(),
        |state| {
            if let Some(s) = state {
                s.pages.navigate(PageId::Daily);
            }
        },
    );
    let qa_liked = quick_pill("qa-liked", &icons::HEART, liked_label, |state| {
        if let Some(s) = state {
            s.pages.navigate(PageId::Liked);
        }
    });
    let qa_cloud = quick_pill("qa-cloud", &icons::CLOUD, cloud_label, |state| {
        if let Some(s) = state {
            s.pages.navigate(PageId::Cloud);
        }
    });
    let qa_lucky = quick_pill(
        "qa-lucky",
        &icons::SHUFFLE,
        if zh { "随机播放" } else { "Shuffle" }.to_string(),
        |state| {
            if let Some(s) = state {
                s.shuffle_home();
            }
        },
    );
    let quick_row = if w >= 560.0 {
        row()
            .w_full()
            .gap(10.0)
            .child(qa_daily)
            .child(qa_liked)
            .child(qa_cloud)
            .child(qa_lucky)
    } else {
        let half_w = grid_card_w(w, 2, 10.0);
        col()
            .w_full()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(qa_daily.w(half_w))
                    .child(qa_liked.w(half_w)),
            )
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .child(qa_cloud.w(half_w))
                    .child(qa_lucky.w(half_w)),
            )
    };

    // 4. 最近聆听（按曲目 ID 去重，开放轻量行布局，按断点 3/2/1 列自适应）。
    let mut recent_unique: Vec<&crate::pages::CatalogRow> = Vec::new();
    let recent_source = if !s.pages.history.is_empty() {
        &s.pages.history
    } else {
        &s.pages.library
    };
    for item in recent_source {
        if !recent_unique.iter().any(|r| r.id == item.id) {
            recent_unique.push(item);
            if recent_unique.len() >= 3 {
                break;
            }
        }
    }
    let listen_cols = if w >= 740.0 {
        3
    } else if w >= 480.0 {
        2
    } else {
        1
    }
    .min(recent_unique.len().max(1));
    let card_w = grid_card_w(w, listen_cols, 14.0);
    let mut listen_grid = col().w_full().gap(8.0);
    for chunk in recent_unique.chunks(listen_cols) {
        let mut r = row().w_full().gap(14.0);
        for (idx, item) in chunk.iter().enumerate() {
            let row_item = (*item).clone();
            let row_img = s.image_for(item.cover_url.as_deref(), 48.0);
            r = r.child(
                row()
                    .key(format!("home-recent-{}-{idx}", item.id))
                    .role("button")
                    .label(item.title.clone())
                    .focusable(true)
                    .w(card_w)
                    .h(64.0)
                    .px(8.0)
                    .gap(12.0)
                    .radius(10.0)
                    .continuous_corners()
                    .items_center()
                    .press_scale(0.98)
                    .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                    .hover_fill(palette.hover_bg())
                    .child(cover_art(
                        48.0,
                        8.0,
                        row_img.as_ref(),
                        palette.accent_fg,
                        false,
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(label(&item.title, 13.5, 550.0, palette.text).max_lines(1))
                            .child(label(&item.artist, 12.0, 400.0, palette.muted).max_lines(1)),
                    )
                    .on_press(move |state: &mut State| {
                        if let Some(s) = state {
                            s.play_catalog_row(row_item.clone());
                        }
                    }),
            );
        }
        listen_grid = listen_grid.child(r);
    }

    // 5. 精选歌单（宽屏 4 列 / 窄屏 2x2 自适应）。
    let pl_cols = if w >= 720.0 { 4 } else { 2 };
    let pl_gap = if w >= 720.0 { 20.0 } else { 14.0 };
    let pl_card_w = grid_card_w(w, pl_cols, pl_gap).min(240.0);
    let mut pl_cards = Vec::new();
    for pl in s.pages.playlists.iter().take(4) {
        let pl_id = pl.id.clone();
        let pl_img = s.image_for(pl.cover_url.as_deref(), 256.0);
        let count = if pl.is_online {
            pl.track_count
        } else {
            pl.track_ids.len()
        };
        pl_cards.push(
            cover_card_img(
                format!("home-pl-{}", pl.id),
                &pl.name,
                &if zh {
                    format!("{count} 首")
                } else if count == 1 {
                    "1 track".into()
                } else {
                    format!("{count} tracks")
                },
                pl_img.as_ref(),
                false,
                pl_card_w,
                palette,
            )
            .on_press(move |state: &mut State| {
                if let Some(s) = state {
                    s.open_playlist(&pl_id);
                }
            }),
        );
    }
    let mut pl_row = col().w_full().gap(pl_gap);
    for chunk in pl_cards.chunks(pl_cols) {
        let mut r = row().w_full().gap(pl_gap);
        for card in chunk {
            r = r.child(card.clone());
        }
        pl_row = pl_row.child(r);
    }

    // 6. 收藏歌手（圆形）+ 收藏专辑（宽屏 4 列 / 窄屏 2x2 自适应）。
    let mut discover_cards = Vec::new();
    if !s.pages.sub_artists.is_empty() || !s.pages.sub_albums.is_empty() {
        for artist in s.pages.sub_artists.iter().take(2) {
            let img = s.image_for(artist.cover_url.as_deref(), 256.0);
            discover_cards.push(
                cover_card_img(
                    format!("home-sub-artist-{}", artist.id),
                    &artist.name,
                    &format!("{} 张专辑", artist.album_count),
                    img.as_ref(),
                    true,
                    pl_card_w,
                    palette,
                )
                .on_press(open_saved(
                    DetailSource::Artist,
                    &artist.id,
                    &artist.name,
                    &artist.cover_url,
                )),
            );
        }
        for album in s.pages.sub_albums.iter().take(2) {
            let img = s.image_for(album.cover_url.as_deref(), 256.0);
            discover_cards.push(
                cover_card_img(
                    format!("home-sub-album-{}", album.id),
                    &album.name,
                    if zh { "已收藏专辑" } else { "Saved Album" },
                    img.as_ref(),
                    false,
                    pl_card_w,
                    palette,
                )
                .on_press(open_saved(
                    DetailSource::Album,
                    &album.id,
                    &album.name,
                    &album.cover_url,
                )),
            );
        }
    } else {
        let artists = summarize_artists(&s.pages.library);
        let albums = summarize_albums(&s.pages.library);
        for artist in artists.iter().take(2) {
            let name = artist.name.clone();
            discover_cards.push(cover_card(
                format!("home-artist-{name}"),
                &artist.name,
                &format!("{} 首", artist.track_count),
                true,
                pl_card_w,
                palette,
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.selected_artist = Some(name.clone());
                        s.pages.navigate(PageId::Artists);
                    }
                },
            ));
        }
        for album in albums.iter().take(2) {
            let name = album.name.clone();
            discover_cards.push(cover_card(
                format!("home-album-{name}"),
                &album.name,
                &album.artist,
                false,
                pl_card_w,
                palette,
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.selected_album = Some(name.clone());
                        s.pages.navigate(PageId::Albums);
                    }
                },
            ));
        }
    }
    let mut discover_row = col().w_full().gap(pl_gap);
    for chunk in discover_cards.chunks(pl_cols) {
        let mut r = row().w_full().gap(pl_gap);
        for card in chunk {
            r = r.child(card.clone());
        }
        discover_row = discover_row.child(r);
    }

    col()
        .w_full()
        .gap(32.0)
        .child(
            col()
                .w_full()
                .gap(22.0)
                .child(page_head)
                .child(hero)
                .child(quick_row),
        )
        .child(
            col()
                .w_full()
                .gap(12.0)
                .child(section_header(
                    if zh {
                        "继续聆听"
                    } else {
                        "Continue Listening"
                    },
                    None,
                    Some(pill_btn(
                        "home-goto-lib",
                        None,
                        if zh { "曲库" } else { "Library" },
                        28.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgb(palette.surface_alt),
                            fg: palette.muted,
                            border: None,
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.navigate(PageId::Library);
                            }
                        },
                    )),
                    palette,
                ))
                .child(listen_grid),
        )
        .child(
            col()
                .w_full()
                .gap(14.0)
                .child(section_header(
                    if zh { "精选歌单" } else { "Playlists" },
                    None,
                    Some(pill_btn(
                        "home-new-pl",
                        Some(&icons::PLUS),
                        if zh { "新建" } else { "New" },
                        28.0,
                        12.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.new_playlist_input.replace_text("");
                                s.modal_kind = Some(ModalKind::CreatePlaylist);
                            }
                        },
                    )),
                    palette,
                ))
                .child(pl_row),
        )
        .child(
            col()
                .w_full()
                .gap(14.0)
                .child(section_header(
                    if zh {
                        "歌手与专辑"
                    } else {
                        "Artists & Albums"
                    },
                    None,
                    None,
                    palette,
                ))
                .child(discover_row),
        )
}

/// 音乐库：表格式 + 虚拟窗口切片（万首曲库常数节点渲染）。
fn library_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let total = s.pages.library.len();
    let total_ms: u64 = s.pages.library.iter().map(|r| r.duration_ms).sum();
    let header = if w < 600.0 {
        col()
    } else {
        row().items_center().justify_between()
    }
    .w_full()
    .gap(12.0)
    .child(
        col()
            .gap(4.0)
            .child(label(strings.nav_library, 26.0, 700.0, palette.text))
            .child(label(
                &format!("{} 首曲目 · 总时长 {}", total, format_duration_ms(total_ms)),
                12.5,
                400.0,
                palette.muted,
            )),
    )
    .child(
        row()
            .gap(8.0)
            .flex_wrap()
            .child(pill_btn(
                "lib-play-all",
                Some(&icons::PLAY_FILLED),
                strings.play_all,
                34.0,
                16.0,
                palette.primary_pill(),
                |state: &mut State| {
                    if let Some(s) = state
                        && !s.pages.library.is_empty()
                    {
                        s.play_list(ListAction::All);
                    }
                },
            ))
            .child(pill_btn(
                "lib-sort",
                Some(&icons::SLIDERS),
                s.pages.sort_order.label(zh),
                34.0,
                12.0,
                PillStyle {
                    bg: Color::srgb(palette.surface),
                    fg: palette.text,
                    border: Some(Color::srgb(palette.border_subtle)),
                },
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.cycle_library_sort();
                    }
                },
            ))
            .child(pill_btn(
                "lib-toggle-demo",
                Some(&icons::ZAP),
                if s.pages.demo_loaded {
                    strings.reset_local
                } else {
                    strings.load_demo_10k
                },
                34.0,
                12.0,
                PillStyle {
                    bg: Color::srgb(palette.surface),
                    fg: palette.muted,
                    border: Some(Color::srgb(palette.border_subtle)),
                },
                |state: &mut State| {
                    if let Some(s) = state {
                        if s.pages.demo_loaded {
                            s.pages.replace_library(
                                crate::pages::default_local_catalog(&s.path),
                                false,
                            );
                        } else {
                            crate::load_demo_library(s, 10_000);
                        }
                    }
                },
            )),
    );

    let compact_tbl = w < 460.0;
    let table_head = row()
        .w_full()
        .h(34.0)
        .px(if compact_tbl { 8.0 } else { 12.0 })
        .gap(if compact_tbl { 9.0 } else { 12.0 })
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], Color::srgb(palette.border_subtle))
        .child(
            el().w(if compact_tbl { 20.0 } else { 26.0 })
                .center()
                .child(label("#", 11.5, 600.0, palette.subtle)),
        )
        .child(el().w(36.0))
        .child(el().grow(1.0).child(label(
            if zh {
                "标题 / 歌手"
            } else {
                "Title / Artist"
            },
            11.5,
            600.0,
            palette.subtle,
        )))
        .child(if w >= 560.0 {
            el().w((w * 0.24).clamp(110.0, 210.0)).child(label(
                if zh { "专辑" } else { "Album" },
                11.5,
                600.0,
                palette.subtle,
            ))
        } else {
            el()
        })
        .child(if w >= 460.0 {
            el().w(48.0).child(label(
                if zh { "格式" } else { "Fmt" },
                11.5,
                600.0,
                palette.subtle,
            ))
        } else {
            el()
        })
        .child(
            el().w(if compact_tbl { 38.0 } else { 44.0 }).child(
                row()
                    .w_full()
                    .justify_end()
                    .child(icon_el(&icons::CLOCK, 13.0, palette.subtle)),
            ),
        )
        .child(el().w(36.0));

    let mut table = col()
        .w_full()
        .pt(6.0)
        .pr(6.0)
        .pb(6.0)
        .pl(6.0)
        .gap(2.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(table_head);

    if total == 0 {
        table = table.child(empty_state(
            &icons::FOLDER_OPEN,
            if zh {
                "曲库为空"
            } else {
                "Library is empty"
            },
            if zh {
                "点击右上角载入示例或添加本地音乐目录"
            } else {
                "Load demo samples or add local music folders"
            },
            None,
            palette,
        ));
    } else {
        table = table.child(
            col()
                .key("library-rows")
                .w_full()
                .gap(2.0)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    total,
                    if compact_tbl { 56.0 } else { 52.0 },
                    |state: &State, idx| {
                        let pages = &state.as_ref().expect("曲库已初始化").pages;
                        format!("lib-row-{}", pages.library_row(idx).id).into()
                    },
                    move |state: &State, idx| {
                        let s = state.as_ref().expect("曲库已初始化");
                        let item = s.pages.library_row(idx);
                        catalog_song_row(
                            s,
                            item,
                            idx,
                            format!("lib-row-{}", item.id),
                            palette,
                            w - 18.0,
                        )
                    },
                )
                .virtual_rows_version((s.pages.demo_loaded, s.pages.sort_order as u8)),
        );
    }

    col().w_full().gap(18.0).child(header).child(table)
}

fn open_saved(
    source: fn(u64) -> DetailSource,
    id: &str,
    name: &str,
    cover: &Option<String>,
) -> impl Fn(&mut State) + use<> {
    let id = id.parse::<u64>().ok().filter(|v| *v > 0).map(source);
    let name = name.to_owned();
    let cover = cover.clone();
    move |state| {
        if let Some(s) = state {
            if let Some(source) = id {
                s.open_detail(source, &name, cover.clone());
            } else {
                s.modal = Some((
                    name.clone(),
                    if s.locale.is_zh() {
                        "无效的网易云编号"
                    } else {
                        "Invalid NetEase ID"
                    }
                    .into(),
                ));
            }
        }
    }
}

fn online_detail(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let Some(detail) = &s.detail else { return el() };
    let artist = matches!(detail.request.source, DetailSource::Artist(_));
    let img = s.image_for(detail.cover.as_deref(), 128.0);
    let mut content = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .gap(16.0)
            .items_center()
            .pb(12.0)
            .child(cover_art(
                76.0,
                if artist { 38.0 } else { 10.0 },
                img.as_ref(),
                palette.accent_fg,
                artist,
            ))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(label(&detail.name, 22.0, 700.0, palette.text).max_lines(2))
                    .child(label(
                        if artist {
                            strings.tr("歌手 · 热门歌曲", "Artist · Popular songs")
                        } else {
                            strings.tr("专辑 · 曲目", "Album · Tracks")
                        },
                        13.0,
                        500.0,
                        palette.muted,
                    ))
                    .child(if !detail.tracks.is_empty() {
                        row().gap(8.0).pt(4.0).child(pill_btn(
                            "detail-play-all",
                            Some(&icons::PLAY_FILLED),
                            strings.play_all,
                            32.0,
                            14.0,
                            palette.primary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.play_list(ListAction::All);
                                }
                            },
                        ))
                        .child(pill_btn(
                            "detail-shuffle",
                            Some(&icons::SHUFFLE),
                            strings.tr("随机播放", "Shuffle"),
                            32.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.play_list(ListAction::Shuffle);
                                }
                            },
                        ))
                    } else {
                        el()
                    }),
            ),
    );
    for (i, track) in detail.tracks.iter().enumerate() {
        content = content.child(catalog_song_row(
            s,
            track,
            i,
            format!("detail-track-{}", track.id),
            palette,
            w,
        ));
    }
    if detail.pending {
        content = content.child(label(strings.loading, 13.0, 500.0, palette.muted));
    } else if detail.more {
        if detail.failed {
            content = content.child(
                label(
                    strings.tr(
                        "加载失败，请检查网络后重试",
                        "Could not load songs. Check your connection.",
                    ),
                    13.0,
                    500.0,
                    palette.danger,
                )
                .wrap(),
            );
        }
        content = content.child(pill_btn(
            "detail-more",
            None,
            if detail.failed {
                strings.retry
            } else {
                strings.tr("加载更多", "Load more")
            },
            32.0,
            14.0,
            palette.secondary_pill(),
            |state: &mut State| {
                if let Some(s) = state {
                    s.load_detail();
                }
            },
        ));
    } else if detail.tracks.is_empty() {
        content = content.child(label(
            strings.tr("暂无歌曲", "No songs"),
            13.0,
            500.0,
            palette.muted,
        ));
    }
    content
}

fn artists_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let artists = summarize_artists(&s.pages.library);
    let cols = grid_cols(w, 160.0, 14.0, 2, 5);
    let card_w = grid_card_w(w, cols, 14.0);

    let mut grid = col().w_full().gap(14.0);
    for chunk in artists.chunks(cols) {
        let mut r = row().w_full().gap(14.0);
        for a in chunk {
            let name = a.name.clone();
            r = r.child(cover_card(
                format!("artist-card-{name}"),
                &a.name,
                &format!("{} 首曲目", a.track_count),
                true,
                card_w,
                palette,
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_query = name.clone();
                        s.search_input.replace_text(&name);
                        s.pages.navigate(PageId::Search);
                    }
                },
            ));
        }
        grid = grid.child(r);
    }

    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_artists,
            Some(&format!("{} 位歌手", artists.len())),
            Some(badge(
                if zh { "本地归档" } else { "LOCAL" },
                Color::srgb(palette.surface_alt),
                palette.muted,
                None,
            )),
            palette,
        ))
        .child(grid)
}

fn albums_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let albums = summarize_albums(&s.pages.library);
    let cols = grid_cols(w, 168.0, 14.0, 2, 5);
    let card_w = grid_card_w(w, cols, 14.0);

    let mut grid = col().w_full().gap(14.0);
    for chunk in albums.chunks(cols) {
        let mut r = row().w_full().gap(14.0);
        for a in chunk {
            let name = a.name.clone();
            r = r.child(cover_card(
                format!("album-card-{name}"),
                &a.name,
                &format!("{} · {} 首", a.artist, a.track_count),
                false,
                card_w,
                palette,
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_query = name.clone();
                        s.search_input.replace_text(&name);
                        s.pages.navigate(PageId::Search);
                    }
                },
            ));
        }
        grid = grid.child(r);
    }

    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_albums,
            Some(&format!("{} 张专辑", albums.len())),
            None,
            palette,
        ))
        .child(grid)
}

fn folders_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let folders = summarize_folders(&s.pages.library);
    let selected = s
        .pages
        .selected_folder
        .as_deref()
        .or_else(|| folders.first().map(|(k, _)| k.as_str()))
        .unwrap_or("fixtures/p0-01");

    let split = w >= 680.0;
    let tree_w = if split { 224.0 } else { w };
    let right_w = if split {
        (w - tree_w - 16.0).max(240.0)
    } else {
        w
    };
    let mut tree = col()
        .w(tree_w)
        .pt(12.0)
        .pr(10.0)
        .pb(12.0)
        .pl(10.0)
        .gap(4.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(el().px(10.0).pb(6.0).child(label(
            if zh { "音乐目录" } else { "Folders" },
            12.0,
            600.0,
            palette.subtle,
        )))
        .child(
            row()
                .w_full()
                .px(6.0)
                .pb(6.0)
                .gap(6.0)
                .flex_wrap()
                .child(
                    el().key("folder-add-scan")
                        .role("button")
                        .label(strings.tr("添加目录", "Add folder"))
                        .focusable(true)
                        .h(28.0)
                        .px(10.0)
                        .radius(14.0)
                        .center()
                        .fill(Color::srgb(palette.accent))
                        .child(label(
                            strings.tr("添加目录", "Add folder"),
                            11.5,
                            600.0,
                            palette.accent_ink,
                        ))
                        .on_press(|state: &mut State, tx: &mut Tx| {
                            if state.is_none() {
                                return;
                            }
                            let opts = rune::FileDialogOptions::new();
                            tx.open_folder(opts, |state: &mut State, result, _| {
                                if let Some(s) = state
                                    && let Ok(Some(path)) = result
                                {
                                    s.start_local_scan(
                                        Some(path.to_string_lossy().into_owned()),
                                        None,
                                    );
                                }
                            });
                        }),
                )
                .child(if s.pages.local_scanning {
                    pill_btn(
                        "folder-cancel-scan",
                        None,
                        strings.tr("取消", "Cancel"),
                        28.0,
                        10.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.cancel_local_scan();
                            }
                        },
                    )
                } else {
                    pill_btn(
                        "folder-rescan",
                        Some(&icons::REFRESH),
                        strings.tr("重扫", "Rescan"),
                        28.0,
                        10.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.start_local_scan(None, None);
                            }
                        },
                    )
                }),
        );
    if !s.pages.local_scan_progress.is_empty() {
        tree = tree.child(
            el().px(10.0).pb(6.0).child(
                label(&s.pages.local_scan_progress, 11.0, 400.0, palette.muted)
                    .w_full()
                    .max_lines(2),
            ),
        );
    }
    for (folder, count) in &folders {
        let active = folder == selected;
        let f_clone = folder.clone();
        tree = tree.child(
            row()
                .key(format!("folder-item-{folder}"))
                .role("button")
                .label(folder.clone())
                .focusable(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .gap(8.0)
                .radius(8.0)
                .items_center()
                .justify_between()
                .fill(if active {
                    palette.active_row_bg()
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if active {
                    palette.active_row_bg()
                } else {
                    palette.hover_bg()
                })
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(icon_el(
                            if active {
                                &icons::FOLDER_OPEN
                            } else {
                                &icons::FOLDER
                            },
                            15.0,
                            if active {
                                palette.accent_fg
                            } else {
                                palette.muted
                            },
                        ))
                        .child(
                            label(
                                folder,
                                12.5,
                                if active { 600.0 } else { 500.0 },
                                if active {
                                    palette.accent_fg
                                } else {
                                    palette.text
                                },
                            )
                            .max_lines(1),
                        ),
                )
                .child(label(&count.to_string(), 11.5, 500.0, palette.subtle))
                .on_press(move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.selected_folder = Some(f_clone.clone());
                    }
                }),
        );
    }

    let matched: Vec<_> = s
        .pages
        .library
        .iter()
        .filter(|r| r.folder == selected)
        .take(20)
        .collect();
    let folder_name = selected.to_string();
    let mut right = col()
        .w(right_w)
        .pt(14.0)
        .pr(14.0)
        .pb(14.0)
        .pl(14.0)
        .gap(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    col()
                        .gap(2.0)
                        .child(label(selected, 16.0, 600.0, palette.text))
                        .child(label(
                            &format!("{} 首曲目", matched.len()),
                            12.0,
                            400.0,
                            palette.muted,
                        )),
                )
                .child(pill_btn(
                    "folder-save-pl",
                    Some(&icons::PLUS),
                    if zh { "存为歌单" } else { "Save playlist" },
                    30.0,
                    12.0,
                    PillStyle {
                        bg: palette.accent_soft(0.14),
                        fg: palette.accent_fg,
                        border: None,
                    },
                    move |state: &mut State| {
                        if let Some(s) = state {
                            let ids: Vec<String> = s
                                .pages
                                .library
                                .iter()
                                .filter(|r| r.folder == folder_name)
                                .map(|r| r.id.clone())
                                .collect();
                            let id = format!("folder-pl-{}", s.pages.playlists.len() + 1);
                            s.pages.playlists.push(PlaylistBrief {
                                id: id.clone(),
                                name: folder_name.clone(),
                                description: "由本地目录生成的歌单".to_string(),
                                track_count: ids.len(),
                                track_ids: ids,
                                tracks: Vec::new(),
                                is_online: false,
                                cover_url: None,
                                subscribed: false,
                                owner: Some("本地".to_string()),
                                tracks_loaded: true,
                                accent: palette.accent_fg,
                            });
                            s.pages.selected_playlist = Some(id);
                            s.pages.navigate(PageId::Collection);
                        }
                    },
                )),
        );

    for (idx, item) in matched.iter().enumerate() {
        right = right.child(catalog_song_row(
            s,
            item,
            idx,
            format!("fld-row-{}", item.id),
            palette,
            right_w - 28.0,
        ));
    }

    let body = if split {
        row().w_full().gap(16.0).child(tree).child(right)
    } else {
        col().w_full().gap(14.0).child(tree).child(right)
    };
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_folders,
            Some(if zh {
                "按文件系统目录浏览"
            } else {
                "Browse by folder"
            }),
            None,
            palette,
        ))
        .child(body)
}

/// 统计仪表盘：5 列 KPI + 矢量热力图/24h折线图/编码圆环图 + 3 列 Top 榜。
fn stats_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let tracks = s.pages.library.len();
    let albums = summarize_albums(&s.pages.library).len();
    let artists = summarize_artists(&s.pages.library).len();
    let total_min = s.pages.library.iter().map(|r| r.duration_ms).sum::<u64>() / 60_000;
    let lossless = s
        .pages
        .library
        .iter()
        .filter(|r| r.format == "WAV" || r.format == "FLAC")
        .count();
    let lossless_pct = (lossless * 100).checked_div(tracks).unwrap_or(0);

    let kpi_split = w >= 760.0;
    let kpi_w = if kpi_split {
        ((w - 48.0) / 5.0).max(110.0)
    } else {
        grid_card_w(w, 2, 12.0)
    };
    let kpi_card =
        |ic: &'static rune::Icon, val: String, caption: &'static str, tint: u32, cw: f32| {
            col()
                .w(cw)
                .pt(14.0)
                .pr(14.0)
                .pb(14.0)
                .pl(14.0)
                .gap(8.0)
                .radius(14.0)
                .continuous_corners()
                .fill(Color::srgb(palette.surface))
                .border(1.0, Color::srgb(palette.border_subtle))
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(label(caption, 12.0, 500.0, palette.muted))
                        .child(icon_el(ic, 16.0, tint)),
                )
                .child(label(&val, 22.0, 700.0, palette.text))
        };
    let kpi_row = if kpi_split {
        row()
            .w_full()
            .gap(12.0)
            .child(kpi_card(
                &icons::MUSIC,
                format!("{tracks}"),
                if zh { "歌曲总数" } else { "Tracks" },
                palette.accent_fg,
                kpi_w,
            ))
            .child(kpi_card(
                &icons::DISC_3,
                format!("{albums}"),
                if zh { "专辑数" } else { "Albums" },
                0x6366f1,
                kpi_w,
            ))
            .child(kpi_card(
                &icons::USERS,
                format!("{artists}"),
                if zh { "歌手数" } else { "Artists" },
                0x14b8a6,
                kpi_w,
            ))
            .child(kpi_card(
                &icons::CLOCK,
                format!("{total_min}m"),
                if zh { "总时长" } else { "Duration" },
                0xf59e0b,
                kpi_w,
            ))
            .child(kpi_card(
                &icons::HEADPHONES,
                format!("{lossless_pct}%"),
                if zh { "无损占比" } else { "Lossless" },
                0xe11d48,
                kpi_w,
            ))
    } else {
        col()
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(kpi_card(
                        &icons::MUSIC,
                        format!("{tracks}"),
                        if zh { "歌曲总数" } else { "Tracks" },
                        palette.accent_fg,
                        kpi_w,
                    ))
                    .child(kpi_card(
                        &icons::DISC_3,
                        format!("{albums}"),
                        if zh { "专辑数" } else { "Albums" },
                        0x6366f1,
                        kpi_w,
                    )),
            )
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .child(kpi_card(
                        &icons::USERS,
                        format!("{artists}"),
                        if zh { "歌手数" } else { "Artists" },
                        0x14b8a6,
                        kpi_w,
                    ))
                    .child(kpi_card(
                        &icons::CLOCK,
                        format!("{total_min}m"),
                        if zh { "总时长" } else { "Duration" },
                        0xf59e0b,
                        kpi_w,
                    )),
            )
            .child(kpi_card(
                &icons::HEADPHONES,
                format!("{lossless_pct}%"),
                if zh { "无损占比" } else { "Lossless" },
                0xe11d48,
                w,
            ))
    };

    // 三栏矢量图表卡片（窄屏自动纵向堆叠）
    let charts_split = w >= 820.0;
    let chart_gap = 14.0;
    let c1_w = if charts_split {
        ((w - chart_gap * 2.0) * 0.34).max(200.0)
    } else {
        w
    };
    let c2_w = if charts_split {
        ((w - chart_gap * 2.0) * 0.38).max(220.0)
    } else {
        w
    };
    let c3_w = if charts_split {
        (w - chart_gap * 2.0 - c1_w - c2_w).max(180.0)
    } else {
        w
    };
    let accent = palette.accent_fg;
    let border_col = palette.border_subtle;

    let summary = crate::local_state::summarize_stats(
        &s.pages.stats_records,
        &s.pages.library,
        crate::local_state::now_unix_secs(),
    );
    let max_heat = summary.heatmap_91d.iter().copied().max().unwrap_or(0);
    let heatmap_data = summary.heatmap_91d;
    let heatmap_card = col()
        .w(c1_w)
        .pt(14.0)
        .pr(14.0)
        .pb(14.0)
        .pl(14.0)
        .gap(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(label(
            if zh {
                "近 90 天聆听热力图"
            } else {
                "90-Day Heatmap"
            },
            14.0,
            600.0,
            palette.text,
        ))
        .child(if max_heat == 0 {
            el().w_full().h(128.0).center().child(label(
                strings.tr("暂无播放记录", "No playback stats yet"),
                12.5,
                400.0,
                palette.muted,
            ))
        } else {
            el().w_full()
                .h(128.0)
                .child(rune::canvas_with(move |size, _| {
                    let mut sh = Shape::new();
                    let cols = 13usize;
                    let rows = 7usize;
                    let gap = 4.0;
                    let cell = ((size[0] - gap * (cols as f32 - 1.0)) / cols as f32)
                        .min((size[1] - gap * (rows as f32 - 1.0)) / rows as f32)
                        .max(6.0);
                    for c in 0..cols {
                        for r in 0..rows {
                            let idx = (c * rows + r).min(90);
                            let count = heatmap_data[idx];
                            let col_fill = if count == 0 {
                                alpha(border_col, 0.85)
                            } else {
                                let v = count as f32 / max_heat as f32;
                                alpha(accent, 0.25 + v * 0.75)
                            };
                            sh = sh.rounded_rect(
                                [c as f32 * (cell + gap), r as f32 * (cell + gap), cell, cell],
                                3.0,
                                col_fill,
                            );
                        }
                    }
                    sh
                }))
        });

    let hourly_data = summary.hourly_24;
    let max_hour = hourly_data.iter().copied().max().unwrap_or(0);
    let peak_idx = summary.peak_hour;
    let curve_card = col()
        .w(c2_w)
        .pt(14.0)
        .pr(14.0)
        .pb(14.0)
        .pl(14.0)
        .gap(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(
            row()
                .w_full()
                .justify_between()
                .child(label(
                    if zh {
                        "24 小时播放时段"
                    } else {
                        "24h Activity"
                    },
                    14.0,
                    600.0,
                    palette.text,
                ))
                .child(label(
                    &peak_idx.map_or_else(
                        || strings.tr("暂无高峰", "No peak").to_string(),
                        |h| {
                            if zh {
                                format!("高峰 {h:02}:00")
                            } else {
                                format!("Peak {h:02}:00")
                            }
                        },
                    ),
                    11.5,
                    500.0,
                    palette.accent_fg,
                )),
        )
        .child(if max_hour == 0 {
            el().w_full().h(128.0).center().child(label(
                strings.tr("暂无播放记录", "No playback stats yet"),
                12.5,
                400.0,
                palette.muted,
            ))
        } else {
            el().w_full()
                .h(128.0)
                .child(rune::canvas_with(move |size, _| {
                    let mut sh = Shape::new();
                    let gap = 4.0;
                    let bw = ((size[0] - gap * 23.0) / 24.0).max(2.0);
                    for (i, &count) in hourly_data.iter().enumerate() {
                        let v = count as f32 / max_hour as f32;
                        let bh = if count == 0 {
                            3.0
                        } else {
                            (v * (size[1] - 12.0)).max(6.0)
                        };
                        let fill = if count == 0 {
                            alpha(border_col, 0.7)
                        } else if Some(i) == peak_idx {
                            Color::srgb(accent)
                        } else {
                            alpha(accent, 0.25 + v * 0.5)
                        };
                        sh = sh.rounded_rect(
                            [i as f32 * (bw + gap), size[1] - bh, bw, bh],
                            bw * 0.45,
                            fill,
                        );
                    }
                    sh
                }))
        });

    let fmt_total: usize = summary.formats.iter().map(|(_, c)| *c).sum();
    let ring_colors = [accent, 0x6366f1, 0x14b8a6, 0xf59e0b];
    let ring_segs: Vec<(f32, u32)> = summary
        .formats
        .iter()
        .take(4)
        .enumerate()
        .map(|(i, (_, c))| {
            let ratio = if fmt_total > 0 {
                *c as f32 / fmt_total as f32
            } else {
                0.0
            };
            (ratio, ring_colors[i % ring_colors.len()])
        })
        .collect();
    let mut fmt_legend = col().gap(6.0);
    if summary.formats.is_empty() {
        fmt_legend = fmt_legend.child(label(
            strings.tr("暂无曲库数据", "No tracks"),
            12.0,
            400.0,
            palette.muted,
        ));
    } else {
        for (i, (fmt, count)) in summary.formats.iter().take(4).enumerate() {
            let pct = (*count * 100).checked_div(fmt_total).unwrap_or(0);
            fmt_legend = fmt_legend.child(label(
                &format!("{fmt}  {pct}%"),
                12.0,
                if i == 0 { 600.0 } else { 500.0 },
                if i == 0 { palette.text } else { palette.muted },
            ));
        }
    }
    let donut_card = col()
        .w(c3_w)
        .pt(14.0)
        .pr(14.0)
        .pb(14.0)
        .pl(14.0)
        .gap(12.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(label(
            if zh { "编码构成" } else { "Format Mix" },
            14.0,
            600.0,
            palette.text,
        ))
        .child(
            row()
                .w_full()
                .h(128.0)
                .gap(14.0)
                .items_center()
                .child(
                    el().size(96.0, 96.0)
                        .child(rune::canvas_with(move |size, _| {
                            let cx = size[0] * 0.5;
                            let cy = size[1] * 0.5;
                            let r = size[0].min(size[1]) * 0.42;
                            let ring = |start: f32, end: f32| -> Vec<[f32; 2]> {
                                let steps = 20;
                                (0..=steps)
                                    .map(|k| {
                                        let a = start + (end - start) * (k as f32 / steps as f32);
                                        [cx + a.cos() * r, cy + a.sin() * r]
                                    })
                                    .collect()
                            };
                            let tau = std::f32::consts::TAU;
                            if ring_segs.is_empty() {
                                return Shape::new().stroke(
                                    ring(-1.57, -1.57 + tau),
                                    11.0,
                                    alpha(border_col, 0.8),
                                );
                            }
                            let mut sh = Shape::new();
                            let mut start = -1.57;
                            for (ratio, color) in &ring_segs {
                                let span = (tau * ratio).max(0.05);
                                sh = sh.stroke(
                                    ring(start, (start + span).min(-1.57 + tau)),
                                    11.0,
                                    Color::srgb(*color),
                                );
                                start += span;
                            }
                            sh
                        })),
                )
                .child(fmt_legend),
        );

    // Top 榜单（严格按真实播放记录聚合，无记录显示空态）
    let tops_split = w >= 700.0;
    let top_w = if tops_split {
        ((w - 28.0) / 3.0).max(180.0)
    } else {
        w
    };
    let build_top = |title: &'static str, items: &[crate::local_state::RankedStat]| {
        let mut card = col()
            .w(top_w)
            .pt(14.0)
            .pr(14.0)
            .pb(14.0)
            .pl(14.0)
            .gap(8.0)
            .radius(14.0)
            .continuous_corners()
            .fill(Color::srgb(palette.surface))
            .border(1.0, Color::srgb(palette.border_subtle))
            .child(label(title, 13.0, 600.0, palette.text));
        if items.is_empty() {
            card = card.child(label(
                strings.tr("暂无播放记录", "No records yet"),
                12.0,
                400.0,
                palette.muted,
            ));
        } else {
            for (i, item) in items.iter().enumerate() {
                card = card.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .justify_between()
                        .child(
                            row()
                                .gap(8.0)
                                .min_w(0.0)
                                .grow(1.0)
                                .items_center()
                                .child(tabular_label(
                                    &format!("{}", i + 1),
                                    13.0,
                                    700.0,
                                    if i == 0 {
                                        palette.accent_fg
                                    } else {
                                        palette.subtle
                                    },
                                ))
                                .child(label(&item.name, 12.5, 500.0, palette.text).max_lines(1)),
                        )
                        .child(tabular_label(
                            &format!("{}次", item.plays),
                            11.5,
                            400.0,
                            palette.muted,
                        )),
                );
            }
        }
        card
    };
    let top_songs = build_top(
        if zh { "TOP 歌曲" } else { "TOP TRACKS" },
        &summary.top_tracks,
    );
    let top_albums = build_top(
        if zh { "TOP 专辑" } else { "TOP ALBUMS" },
        &summary.top_albums,
    );
    let top_artists = build_top(
        if zh { "TOP 歌手" } else { "TOP ARTISTS" },
        &summary.top_artists,
    );

    let charts_block = if charts_split {
        row()
            .w_full()
            .gap(chart_gap)
            .child(heatmap_card)
            .child(curve_card)
            .child(donut_card)
    } else {
        col()
            .w_full()
            .gap(chart_gap)
            .child(heatmap_card)
            .child(curve_card)
            .child(donut_card)
    };
    let tops_block = if tops_split {
        row()
            .w_full()
            .gap(14.0)
            .child(top_songs)
            .child(top_albums)
            .child(top_artists)
    } else {
        col()
            .w_full()
            .gap(14.0)
            .child(top_songs)
            .child(top_albums)
            .child(top_artists)
    };
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_stats,
            Some(if zh {
                "聆听行为与曲库健康概览（示例热力数据）"
            } else {
                "Listening & library overview"
            }),
            None,
            palette,
        ))
        .child(kpi_row)
        .child(charts_block)
        .child(tops_block)
}

fn liked_subtitle(shown: usize, total: usize, zh: bool) -> String {
    match (zh, shown < total) {
        (true, true) => format!("已显示 {shown} 首，共 {total} 首"),
        (false, true) => format!("Showing {shown} of {total}"),
        (true, false) => format!("{shown} 首收藏"),
        (false, false) if shown == 1 => "1 track".into(),
        (false, false) => format!("{shown} tracks"),
    }
}

fn list_buttons(
    strings: &Strings,
    palette: Palette,
    liked: bool,
    compact: bool,
    enabled: bool,
) -> El {
    let mut buttons = row().gap(8.0);
    for random in [false, true] {
        let title = if random {
            strings.tr("随机播放", "Shuffle")
        } else {
            strings.play_all
        };
        let key = match (liked, random) {
            (true, true) => "liked-shuffle",
            (true, false) => "liked-play-all",
            (false, true) => "col-shuffle",
            (false, false) => "col-play-all",
        };
        buttons = buttons.child(
            pill_btn(
                key,
                Some(if random {
                    &icons::SHUFFLE
                } else {
                    &icons::PLAY_FILLED
                }),
                if compact { "" } else { title },
                34.0,
                if compact { 9.0 } else { 14.0 },
                if random {
                    palette.secondary_pill()
                } else {
                    palette.primary_pill()
                },
                move |state: &mut State| {
                    if enabled && let Some(s) = state {
                        s.play_list(if random {
                            ListAction::Shuffle
                        } else {
                            ListAction::All
                        });
                    }
                },
            )
            .label(title)
            .help(title)
            .disabled(!enabled)
            .opacity(if enabled { 1.0 } else { 0.45 }),
        );
    }
    buttons
}

fn list_status(s: &Session, id: &str, shown: usize, total: usize, strings: &Strings) -> String {
    match s.playlist_loads.get(id) {
        Some(Ok((loaded, count))) => format!(
            "{} {loaded}/{}",
            strings.tr("正在加载", "Loading"),
            (*count).max(total)
        ),
        Some(Err(())) => format!(
            "{} · {}",
            liked_subtitle(shown, total, strings.zh),
            strings.tr("加载失败，请重试", "Load failed, retry")
        ),
        None => liked_subtitle(shown, total, strings.zh),
    }
}

fn liked_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let tabs = segmented_tabs(
        vec![
            seg_tab(
                "liked-local",
                "seg-liked",
                if zh { "本地红心" } else { "Local" },
                s.pages.liked_tab == LikedTab::Local,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.liked_tab = LikedTab::Local;
                    }
                },
            ),
            seg_tab(
                "liked-online",
                "seg-liked",
                if zh { "在线红心" } else { "Online" },
                s.pages.liked_tab == LikedTab::Online,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.liked_tab = LikedTab::Online;
                    }
                },
            ),
        ],
        palette,
    );

    let subtitle;
    let ready;
    let online = s.pages.liked_tab == LikedTab::Online;
    let liked_id = s
        .pages
        .playlists
        .iter()
        .find(|p| p.is_online)
        .map(|pl| pl.id.as_str())
        .unwrap_or("");
    let load = s.playlist_loads.get(liked_id);
    let body = if s.pages.liked_tab == LikedTab::Online {
        let logged_in = s.pages.is_logged_in();
        let shown = s.pages.online_liked_tracks.len();
        ready = logged_in && shown > 0 && shown == s.pages.online_liked_ids.len() && load.is_none();
        subtitle = logged_in
            .then(|| list_status(s, liked_id, shown, s.pages.online_liked_ids.len(), strings));
        if !logged_in
            && (s.account.is_none() || cfg!(any(target_os = "ios", target_os = "android")))
        {
            empty_state(
                &icons::GLOBE,
                strings.tr("在线红心", "Online likes"),
                strings.tr(
                    "当前平台暂不支持账号同步",
                    "Account sync is unavailable on this platform.",
                ),
                None,
                palette,
            )
        } else if !logged_in {
            let cta = row()
                .gap(10.0)
                .child(pill_btn(
                    "liked-import-legacy",
                    Some(&icons::REFRESH),
                    if zh {
                        "从旧版 SPlayer 导入"
                    } else {
                        "Import Legacy"
                    },
                    34.0,
                    16.0,
                    palette.primary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.send_account_cmd(AccountCmd::ImportLegacy);
                        }
                    },
                ))
                .child(pill_btn(
                    "liked-open-login",
                    Some(&icons::USER),
                    if zh { "扫码登录" } else { "Sign in" },
                    34.0,
                    16.0,
                    palette.secondary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.modal_kind = Some(ModalKind::Login);
                            s.start_qr();
                        }
                    },
                ));
            empty_state(
                &icons::GLOBE,
                if zh {
                    "尚未登录在线账号"
                } else {
                    "Not signed in"
                },
                if zh {
                    "使用网易云音乐 App 扫码、Cookie 或导入旧版账号来同步红心"
                } else {
                    "Sign in via QR code, Cookie or legacy import to sync likes."
                },
                Some(cta),
                palette,
            )
        } else if s.pages.online_liked_tracks.is_empty() {
            empty_state(
                &icons::HEART,
                if s.pages.is_syncing {
                    if zh {
                        "正在同步我喜欢的音乐…"
                    } else {
                        "Syncing liked tracks…"
                    }
                } else if zh {
                    "暂无在线红心曲目详情"
                } else {
                    "No online liked tracks loaded"
                },
                if zh {
                    "点击下方按钮立即向网易云刷新喜欢歌单"
                } else {
                    "Click sync to fetch your liked playlist."
                },
                Some(pill_btn(
                    "liked-sync-now",
                    Some(&icons::REFRESH),
                    if zh { "立即同步" } else { "Sync Now" },
                    34.0,
                    16.0,
                    palette.primary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.send_account_cmd(AccountCmd::SyncAll);
                        }
                    },
                )),
                palette,
            )
        } else {
            col()
                .w_full()
                .px(8.0)
                .py(8.0)
                .radius(14.0)
                .continuous_corners()
                .fill(Color::srgb(palette.surface))
                .border(1.0, Color::srgb(palette.border_subtle))
                .child(
                    virtual_songs(
                        shown,
                        w,
                        palette,
                        |s, i| &s.pages.online_liked_tracks[i],
                        |item, i| format!("oliked-row-{}-{i}", item.id),
                    )
                    .key("online-liked-rows"),
                )
        }
    } else {
        let items = std::rc::Rc::new(s.pages.local_liked_indices());
        ready = !items.is_empty();
        subtitle = Some(liked_subtitle(items.len(), items.len(), zh));
        if items.is_empty() {
            empty_state(
                &icons::HEART,
                if zh {
                    "还没有红心歌曲"
                } else {
                    "No liked tracks yet"
                },
                if zh {
                    "在播放条点击红心按钮即可收藏"
                } else {
                    "Tap the heart button on the player bar"
                },
                None,
                palette,
            )
        } else {
            let mut card = col()
                .w_full()
                .pt(8.0)
                .pr(8.0)
                .pb(8.0)
                .pl(8.0)
                .gap(2.0)
                .radius(14.0)
                .continuous_corners()
                .fill(Color::srgb(palette.surface))
                .border(1.0, Color::srgb(palette.border_subtle));
            card = card.child(
                virtual_songs(
                    items.len(),
                    w,
                    palette,
                    move |s, i| &s.pages.library[items[i]],
                    |item, _| format!("liked-row-{}", item.id),
                )
                .key("local-liked-rows"),
            );
            card
        }
    };

    let header = if w < 480.0 {
        col()
            .gap(8.0)
            .child(section_header(
                strings.nav_liked,
                subtitle.as_deref(),
                None,
                palette,
            ))
            .child(tabs)
    } else {
        section_header(strings.nav_liked, subtitle.as_deref(), Some(tabs), palette)
    };
    let mut actions = row()
        .gap(8.0)
        .child(list_buttons(strings, palette, true, w < 330.0, ready));
    if online
        && (matches!(load, Some(Err(())))
            || (load.is_none()
                && s.pages.online_liked_tracks.len() < s.pages.online_liked_ids.len()))
    {
        let id = liked_id.to_owned();
        actions = actions.child(pill_btn(
            "liked-retry",
            Some(&icons::REFRESH),
            strings.tr("重试", "Retry"),
            34.0,
            12.0,
            palette.secondary_pill(),
            move |state: &mut State| {
                if let Some(s) = state {
                    s.send_account_cmd(if id.is_empty() {
                        AccountCmd::SyncAll
                    } else {
                        AccountCmd::LoadPlaylistDetail(id.clone())
                    });
                }
            },
        ));
    }
    col().w_full().gap(12.0).child(header).child(actions).child(
        body.key(format!("liked-body-{:?}", s.pages.liked_tab))
            .transition(Transition::offset(0.0, 6.0).combined(Transition::opacity()))
            .transition_motion(
                Curve::tween(0.16, Easing::EASE_OUT),
                Curve::tween(0.10, Easing::EASE_IN),
            ),
    )
}

fn favorites_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let tabs = segmented_tabs(
        vec![
            seg_tab(
                "fav-pl",
                "seg-fav",
                strings.nav_playlists,
                s.pages.favorite_tab == FavoriteTab::Playlists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.favorite_tab = FavoriteTab::Playlists;
                    }
                },
            ),
            seg_tab(
                "fav-al",
                "seg-fav",
                strings.nav_albums,
                s.pages.favorite_tab == FavoriteTab::Albums,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.favorite_tab = FavoriteTab::Albums;
                    }
                },
            ),
            seg_tab(
                "fav-ar",
                "seg-fav",
                strings.nav_artists,
                s.pages.favorite_tab == FavoriteTab::Artists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.favorite_tab = FavoriteTab::Artists;
                    }
                },
            ),
        ],
        palette,
    );
    let cols = grid_cols(w, 140.0, 14.0, 2, 4);
    let card_w = grid_card_w(w, cols, 14.0);
    let mut grid = col().w_full().gap(14.0);
    match s.pages.favorite_tab {
        FavoriteTab::Playlists => {
            for chunk in s.pages.playlists.chunks(cols) {
                let mut r = row().w_full().gap(14.0);
                for pl in chunk {
                    let id = pl.id.clone();
                    let count = if pl.is_online {
                        pl.track_count
                    } else {
                        pl.track_ids.len()
                    };
                    let key = format!("fav-card-{id}");
                    r = r.child(visible_cover(
                        s,
                        key,
                        pl.cover_url.as_deref(),
                        256.0,
                        |key, img| {
                            cover_card_img(
                                key,
                                &pl.name,
                                &if zh {
                                    format!("{count} 首")
                                } else if count == 1 {
                                    "1 track".into()
                                } else {
                                    format!("{count} tracks")
                                },
                                img,
                                false,
                                card_w,
                                palette,
                            )
                            .on_press(move |state: &mut State| {
                                if let Some(s) = state {
                                    s.open_playlist(&id);
                                }
                            })
                        },
                    ));
                }
                grid = grid.child(r);
            }
        }
        FavoriteTab::Albums => {
            if !s.pages.sub_albums.is_empty() {
                for chunk in s.pages.sub_albums.chunks(cols) {
                    let mut r = row().w_full().gap(14.0);
                    for a in chunk {
                        let key = format!("fav-sub-alb-{}", a.id);
                        r = r.child(visible_cover(
                            s,
                            key,
                            a.cover_url.as_deref(),
                            256.0,
                            |key, img| {
                                cover_card_img(
                                    key,
                                    &a.name,
                                    if zh { "网易云收藏" } else { "Saved" },
                                    img,
                                    false,
                                    card_w,
                                    palette,
                                )
                                .on_press(open_saved(
                                    DetailSource::Album,
                                    &a.id,
                                    &a.name,
                                    &a.cover_url,
                                ))
                            },
                        ));
                    }
                    grid = grid.child(r);
                }
            } else {
                let mut r = row().w_full().gap(14.0);
                for a in summarize_albums(&s.pages.library).iter().take(cols) {
                    r = r.child(cover_card(
                        format!("fav-alb-{}", a.name),
                        &a.name,
                        &a.artist,
                        false,
                        card_w,
                        palette,
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.navigate(PageId::Albums);
                            }
                        },
                    ));
                }
                grid = grid.child(r);
            }
        }
        FavoriteTab::Artists => {
            if !s.pages.sub_artists.is_empty() {
                for chunk in s.pages.sub_artists.chunks(cols) {
                    let mut r = row().w_full().gap(14.0);
                    for a in chunk {
                        let key = format!("fav-sub-art-{}", a.id);
                        r = r.child(visible_cover(
                            s,
                            key,
                            a.cover_url.as_deref(),
                            256.0,
                            |key, img| {
                                cover_card_img(
                                    key,
                                    &a.name,
                                    &format!("{} 张专辑", a.album_count),
                                    img,
                                    true,
                                    card_w,
                                    palette,
                                )
                                .on_press(open_saved(
                                    DetailSource::Artist,
                                    &a.id,
                                    &a.name,
                                    &a.cover_url,
                                ))
                            },
                        ));
                    }
                    grid = grid.child(r);
                }
            } else {
                let mut r = row().w_full().gap(14.0);
                for a in summarize_artists(&s.pages.library).iter().take(cols) {
                    r = r.child(cover_card(
                        format!("fav-art-{}", a.name),
                        &a.name,
                        &format!("{} 首", a.track_count),
                        true,
                        card_w,
                        palette,
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.navigate(PageId::Artists);
                            }
                        },
                    ));
                }
                grid = grid.child(r);
            }
        }
    }

    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_favorites,
            Some(if zh {
                "歌单 / 专辑 / 歌手"
            } else {
                "Playlists / Albums / Artists"
            }),
            Some(tabs),
            palette,
        ))
        .child(
            grid.key(format!("fav-body-{:?}", s.pages.favorite_tab))
                .transition(Transition::offset(0.0, 6.0).combined(Transition::opacity()))
                .transition_motion(
                    Curve::tween(0.16, Easing::EASE_OUT),
                    Curve::tween(0.10, Easing::EASE_IN),
                ),
        )
}

fn daily_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let dates = ["今日推荐", "12月18日", "12月17日"];
    let mut tabs = Vec::new();
    for (i, d) in dates.iter().enumerate() {
        tabs.push(seg_tab(
            format!("daily-tab-{i}"),
            "seg-daily",
            d,
            s.pages.daily_archive_index == i,
            palette,
            move |state: &mut State| {
                if let Some(s) = state {
                    s.pages.daily_archive_index = i;
                }
            },
        ));
    }

    let narrow_hero = w < 520.0;
    let hero = row()
        .w_full()
        .pb(20.0)
        .gap(if narrow_hero { 14.0 } else { 22.0 })
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], Color::srgb(palette.border_subtle))
        .child(
            col()
                .size(
                    if narrow_hero { 78.0 } else { 104.0 },
                    if narrow_hero { 78.0 } else { 104.0 },
                )
                .radius(16.0)
                .continuous_corners()
                .center()
                .fill(Color::srgb(palette.accent))
                .child(label(
                    "12 月",
                    if narrow_hero { 11.0 } else { 12.5 },
                    600.0,
                    palette.accent_ink,
                ))
                .child(tabular_label(
                    "19",
                    if narrow_hero { 30.0 } else { 40.0 },
                    700.0,
                    palette.accent_ink,
                )),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(label(
                    strings.nav_daily,
                    if narrow_hero { 20.0 } else { 24.0 },
                    700.0,
                    palette.text,
                ))
                .child(label(
                    if !s.pages.daily_songs.is_empty() {
                        if zh {
                            "根据你的网易云听歌偏好每日生成的 30 首推荐"
                        } else {
                            "30 personalized daily picks from your NetEase account."
                        }
                    } else if zh {
                        "根据你的本地播放频率与声学偏好整理的今日精选（离线回退）"
                    } else {
                        "Daily picks based on local listening history."
                    },
                    13.0,
                    400.0,
                    palette.muted,
                ))
                .child(
                    row()
                        .gap(10.0)
                        .pt(6.0)
                        .child(pill_btn(
                            "daily-play-all",
                            Some(&icons::PLAY_FILLED),
                            strings.play_all,
                            34.0,
                            16.0,
                            palette.primary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.play_list(ListAction::All);
                                }
                            },
                        ))
                        .child(pill_btn(
                            "daily-shuffle",
                            Some(&icons::SHUFFLE),
                            strings.tr("随机播放", "Shuffle"),
                            34.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.play_list(ListAction::Shuffle);
                                }
                            },
                        ))
                        .child(if s.pages.is_logged_in() {
                            pill_btn(
                                "daily-refresh",
                                Some(&icons::REFRESH),
                                if zh { "刷新日推" } else { "Refresh" },
                                34.0,
                                14.0,
                                palette.secondary_pill(),
                                |state: &mut State| {
                                    if let Some(s) = state {
                                        s.send_account_cmd(AccountCmd::SyncAll);
                                    }
                                },
                            )
                        } else {
                            segmented_tabs(tabs, palette)
                        }),
                ),
        );

    let mut list = col()
        .w_full()
        .pt(8.0)
        .pr(8.0)
        .pb(8.0)
        .pl(8.0)
        .gap(2.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle));
    let daily_source = if !s.pages.daily_songs.is_empty() {
        &s.pages.daily_songs
    } else {
        &s.pages.library
    };
    let daily_shown = daily_source.len().min(s.pages.daily_limit);
    for (idx, item) in daily_source.iter().take(daily_shown).enumerate() {
        list = list.child(catalog_song_row(
            s,
            item,
            idx,
            format!("daily-row-{}-{idx}", item.id),
            palette,
            w - 18.0,
        ));
    }
    if daily_shown < daily_source.len() {
        list = list.child(
            row()
                .w_full()
                .py(10.0)
                .gap(10.0)
                .center()
                .child(label(
                    &format!("已显示 {daily_shown} / {} 首", daily_source.len()),
                    12.0,
                    400.0,
                    palette.muted,
                ))
                .child(pill_btn(
                    "daily-load-more",
                    None,
                    strings.tr("加载更多", "Load more"),
                    30.0,
                    14.0,
                    palette.secondary_pill(),
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.pages.daily_limit = s.pages.daily_limit.saturating_add(50);
                        }
                    },
                )),
        );
    }

    col().w_full().gap(18.0).child(hero).child(list)
}

fn cloud_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let used = s.pages.cloud_size_bytes;
    let max_sz = s.pages.cloud_max_size_bytes.max(1);
    let ratio = (used as f64 / max_sz as f64).clamp(0.0, 1.0) as f32;
    let bar_w = (w - 36.0).max(160.0);
    let storage_text = if s.pages.cloud_max_size_bytes > 0 {
        let total = s.pages.cloud_count.max(s.pages.cloud_tracks.len());
        format!(
            "{} / {}  ·  已同步 {} / {} 首",
            format_bytes_gb(used),
            format_bytes_gb(s.pages.cloud_max_size_bytes),
            s.pages.cloud_tracks.len(),
            total
        )
    } else {
        "0.0 GB / 60.0 GB".to_string()
    };
    let bar = col()
        .w_full()
        .pt(16.0)
        .pr(18.0)
        .pb(16.0)
        .pl(18.0)
        .gap(10.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(
            row()
                .w_full()
                .justify_between()
                .child(label(
                    if zh { "云盘容量" } else { "Cloud Storage" },
                    14.0,
                    600.0,
                    palette.text,
                ))
                .child(label(&storage_text, 12.5, 500.0, palette.muted)),
        )
        .child(
            el().w(bar_w)
                .h(6.0)
                .radius(3.0)
                .fill(Color::srgb(palette.surface_alt))
                .child(
                    el().key("cloud-usage-fill")
                        .absolute(0.0, 0.0)
                        .animated_width(
                            (bar_w * ratio).max(if used > 0 { 8.0 } else { 0.0 }),
                            motion::REFLOW,
                        )
                        .h(6.0)
                        .radius(3.0)
                        .fill(Color::srgb(palette.accent_fg)),
                ),
        );

    let body = if !s.pages.is_logged_in() {
        empty_state(
            &icons::CLOUD,
            if zh {
                "登录以访问云盘曲目"
            } else {
                "Sign in to access cloud drive"
            },
            if zh {
                "可从旧版 SPlayer 导入凭据，立即同步云盘歌曲"
            } else {
                "Import credentials to sync cloud tracks."
            },
            Some(pill_btn(
                "cloud-login",
                Some(&icons::USER),
                if zh {
                    "登录 / 导入账号"
                } else {
                    "Sign in / Import"
                },
                34.0,
                16.0,
                palette.primary_pill(),
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = Some(ModalKind::Login);
                    }
                },
            )),
            palette,
        )
    } else if s.pages.cloud_tracks.is_empty() {
        empty_state(
            &icons::CLOUD,
            if s.pages.is_syncing {
                if zh {
                    "正在同步云盘曲目…"
                } else {
                    "Syncing cloud tracks…"
                }
            } else if zh {
                "云盘中暂无曲目"
            } else {
                "No cloud tracks"
            },
            if zh {
                "点击右上角刷新按钮重新获取云盘列表"
            } else {
                "Click refresh to reload."
            },
            None,
            palette,
        )
    } else {
        let mut card = col()
            .w_full()
            .pt(8.0)
            .pr(8.0)
            .pb(8.0)
            .pl(8.0)
            .gap(2.0)
            .radius(14.0)
            .continuous_corners()
            .fill(Color::srgb(palette.surface))
            .border(1.0, Color::srgb(palette.border_subtle))
            .child(
                row()
                    .w_full()
                    .px(8.0)
                    .pb(6.0)
                    .gap(8.0)
                    .items_center()
                    .justify_between()
                    .child(
                        row()
                            .gap(8.0)
                            .child(pill_btn(
                                "cloud-play-all",
                                Some(&icons::PLAY_FILLED),
                                strings.play_all,
                                30.0,
                                12.0,
                                palette.primary_pill(),
                                |state: &mut State| {
                                    if let Some(s) = state {
                                        s.play_list(ListAction::All);
                                    }
                                },
                            ))
                            .child(pill_btn(
                                "cloud-shuffle",
                                Some(&icons::SHUFFLE),
                                strings.tr("随机播放", "Shuffle"),
                                30.0,
                                12.0,
                                palette.secondary_pill(),
                                |state: &mut State| {
                                    if let Some(s) = state {
                                        s.play_list(ListAction::Shuffle);
                                    }
                                },
                            )),
                    )
                    .child(label(
                        &format!(
                            "显示 {} / {} 首",
                            s.pages.cloud_tracks.len().min(s.pages.cloud_limit),
                            s.pages.cloud_tracks.len()
                        ),
                        12.0,
                        400.0,
                        palette.muted,
                    )),
            );
        let cloud_shown = s.pages.cloud_tracks.len().min(s.pages.cloud_limit);
        for (idx, item) in s.pages.cloud_tracks.iter().take(cloud_shown).enumerate() {
            card = card.child(catalog_song_row(
                s,
                item,
                idx,
                format!("cloud-row-{}-{idx}", item.id),
                palette,
                w - 18.0,
            ));
        }
        if cloud_shown < s.pages.cloud_tracks.len() {
            card = card.child(
                row()
                    .w_full()
                    .py(10.0)
                    .gap(10.0)
                    .center()
                    .child(label(
                        &format!("还有 {} 首未展开", s.pages.cloud_tracks.len() - cloud_shown),
                        12.0,
                        400.0,
                        palette.muted,
                    ))
                    .child(pill_btn(
                        "cloud-load-more",
                        None,
                        strings.tr("加载更多", "Load more"),
                        30.0,
                        14.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.cloud_limit = s.pages.cloud_limit.saturating_add(120);
                            }
                        },
                    )),
            );
        }
        card
    };

    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_cloud,
            Some(if zh {
                "网易云音乐云盘"
            } else {
                "Cloud Drive"
            }),
            s.pages.is_logged_in().then(|| {
                pill_btn(
                    "cloud-refresh",
                    Some(&icons::REFRESH),
                    if zh { "刷新" } else { "Refresh" },
                    30.0,
                    12.0,
                    PillStyle {
                        bg: Color::srgb(palette.surface),
                        fg: palette.muted,
                        border: Some(Color::srgb(palette.border_subtle)),
                    },
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.send_account_cmd(AccountCmd::SyncAll);
                        }
                    },
                )
            }),
            palette,
        ))
        .child(bar)
        .child(body)
}

fn download_view(s: &Session, strings: &Strings, palette: Palette, _w: f32) -> El {
    let zh = strings.zh;
    let tabs = segmented_tabs(
        vec![
            seg_tab(
                "dl-all",
                "seg-dl",
                if zh { "全部" } else { "All" },
                s.pages.download_tab == DownloadTab::All,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.download_tab = DownloadTab::All;
                    }
                },
            ),
            seg_tab(
                "dl-active",
                "seg-dl",
                if zh { "下载中" } else { "Active" },
                s.pages.download_tab == DownloadTab::Active,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.download_tab = DownloadTab::Active;
                    }
                },
            ),
            seg_tab(
                "dl-failed",
                "seg-dl",
                if zh { "异常" } else { "Failed" },
                s.pages.download_tab == DownloadTab::Failed,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.download_tab = DownloadTab::Failed;
                    }
                },
            ),
            seg_tab(
                "dl-done",
                "seg-dl",
                if zh { "已完成" } else { "Done" },
                s.pages.download_tab == DownloadTab::Done,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.download_tab = DownloadTab::Done;
                    }
                },
            ),
        ],
        palette,
    );
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_download,
            None,
            Some(tabs),
            palette,
        ))
        .child(empty_state(
            &icons::DOWNLOAD,
            if zh {
                "当前没有下载任务"
            } else {
                "No downloads"
            },
            if zh {
                "可在设置的「下载」中保存当前歌词。在线音频下载暂不可用。"
            } else {
                "Save lyrics in Settings → Downloads. Audio downloads are unavailable."
            },
            None,
            palette,
        ))
}

fn streaming_view(s: &Session, strings: &Strings, palette: Palette, _w: f32) -> El {
    let zh = strings.zh;
    let tabs = segmented_tabs(
        vec![
            seg_tab(
                "st-songs",
                "seg-stream",
                if zh { "歌曲" } else { "Songs" },
                s.pages.streaming_tab == StreamingTab::Songs,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.streaming_tab = StreamingTab::Songs;
                    }
                },
            ),
            seg_tab(
                "st-albums",
                "seg-stream",
                strings.nav_albums,
                s.pages.streaming_tab == StreamingTab::Albums,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.streaming_tab = StreamingTab::Albums;
                    }
                },
            ),
            seg_tab(
                "st-artists",
                "seg-stream",
                strings.nav_artists,
                s.pages.streaming_tab == StreamingTab::Artists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.streaming_tab = StreamingTab::Artists;
                    }
                },
            ),
            seg_tab(
                "st-playlists",
                "seg-stream",
                strings.nav_playlists,
                s.pages.streaming_tab == StreamingTab::Playlists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.streaming_tab = StreamingTab::Playlists;
                    }
                },
            ),
        ],
        palette,
    );
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_streaming,
            Some("Navidrome / Subsonic / Jellyfin"),
            Some(tabs),
            palette,
        ))
        .child(empty_state(
            &icons::RADIO,
            if zh {
                "暂不支持连接第三方服务器"
            } else {
                "Streaming servers are unavailable"
            },
            if zh {
                "可在媒体源中查看当前可用的音乐来源。"
            } else {
                "View available music sources in Settings."
            },
            Some(pill_btn(
                "st-open-settings",
                Some(&icons::SETTINGS),
                if zh {
                    "查看媒体源"
                } else {
                    "Open Settings"
                },
                34.0,
                16.0,
                palette.primary_pill(),
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.settings_tab = SettingsTab::MediaSource;
                        s.pages.navigate(PageId::Settings);
                    }
                },
            )),
            palette,
        ))
}

fn history_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let body = if s.pages.history.is_empty() {
        empty_state(
            &icons::HISTORY,
            strings.empty_history,
            if zh {
                "播放或切换曲目后会自动记录在这里"
            } else {
                "Tracks you play will appear here."
            },
            None,
            palette,
        )
    } else {
        let mut card = col()
            .w_full()
            .pt(8.0)
            .pr(8.0)
            .pb(8.0)
            .pl(8.0)
            .gap(2.0)
            .radius(14.0)
            .continuous_corners()
            .fill(Color::srgb(palette.surface))
            .border(1.0, Color::srgb(palette.border_subtle));
        for (idx, item) in s.pages.history.iter().take(100).enumerate() {
            card = card.child(catalog_song_row(
                s,
                item,
                idx,
                format!("hist-row-{}-{idx}", item.id),
                palette,
                w - 18.0,
            ));
        }
        card
    };

    let total_hist = s.pages.history_total.max(s.pages.history.len());
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_history,
            Some(&format!("共 {total_hist} 条记录")),
            Some(
                row()
                    .gap(8.0)
                    .child(if !s.pages.history.is_empty() {
                        pill_btn(
                            "history-play-all",
                            Some(&icons::PLAY_FILLED),
                            strings.play_all,
                            30.0,
                            12.0,
                            palette.primary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.play_list(ListAction::All);
                                }
                            },
                        )
                    } else {
                        el()
                    })
                    .child(pill_btn(
                        "history-clear",
                        Some(&icons::TRASH),
                        if zh { "清空历史" } else { "Clear" },
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgb(palette.surface),
                            fg: palette.muted,
                            border: Some(Color::srgb(palette.border_subtle)),
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.history.clear();
                                s.pages.history_total = 0;
                            }
                        },
                    )),
            ),
            palette,
        ))
        .child(body)
}

fn collection_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let pl = s.selected_playlist();
    let Some(pl) = pl else {
        return empty_state(
            &icons::LIST_MUSIC,
            if zh { "暂无歌单" } else { "No playlists" },
            "",
            None,
            palette,
        );
    };
    let pl_id_del = pl.id.clone();
    let pl_id_refresh = pl.id.clone();
    let pl_img = s.image_for(pl.cover_url.as_deref(), 256.0);
    let badge_text = if pl.is_online {
        if pl.subscribed {
            if zh { "收藏歌单" } else { "SUBSCRIBED" }
        } else if zh {
            "网易云歌单"
        } else {
            "NETEASE PLAYLIST"
        }
    } else if zh {
        "本地歌单"
    } else {
        "LOCAL PLAYLIST"
    };

    let local = std::rc::Rc::new(if pl.is_online {
        Vec::new()
    } else {
        s.pages.local_playlist_indices(pl)
    });
    let count = if pl.is_online {
        pl.tracks.len()
    } else {
        local.len()
    };
    let load = s.playlist_loads.get(&pl.id);
    let ready = count > 0 && (!pl.is_online || (pl.tracks_loaded && load.is_none()));
    let total = if pl.is_online {
        pl.track_count
    } else {
        pl.track_ids.len()
    };
    let status = if load.is_none() && count == total {
        format!("{count} {}", strings.tr("首", "tracks"))
    } else {
        list_status(s, &pl.id, count, total, strings)
    };
    let narrow_hero = w < 520.0;
    let hero_sz = if narrow_hero { 96.0 } else { 144.0 };
    let hero = row()
        .w_full()
        .pb(20.0)
        .gap(if narrow_hero { 14.0 } else { 24.0 })
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], Color::srgb(palette.border_subtle))
        .child(
            cover_art(hero_sz, 14.0, pl_img.as_ref(), palette.accent_fg, false).shadow(
                8.0,
                22.0,
                Color::srgba_u8(0, 0, 0, if palette.is_dark { 64 } else { 26 }),
            ),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(
                    label(
                        &pl.name,
                        if narrow_hero { 20.0 } else { 26.0 },
                        700.0,
                        palette.text,
                    )
                    .max_lines(2),
                )
                .child(
                    label(
                        &format!("{status} · {badge_text} · {}", pl.description),
                        12.5,
                        400.0,
                        palette.muted,
                    )
                    .max_lines(2),
                )
                .child(
                    row()
                        .gap(10.0)
                        .pt(4.0)
                        .flex_wrap()
                        .child(list_buttons(strings, palette, false, w < 540.0, ready))
                        .child(if pl.is_online {
                            pill_btn(
                                "col-refresh",
                                Some(&icons::REFRESH),
                                if matches!(load, Some(Err(()))) {
                                    strings.tr("重试", "Retry")
                                } else if narrow_hero {
                                    ""
                                } else {
                                    strings.tr("刷新曲目", "Refresh")
                                },
                                34.0,
                                12.0,
                                palette.secondary_pill(),
                                move |state: &mut State| {
                                    if let Some(s) = state {
                                        s.send_account_cmd(AccountCmd::LoadPlaylistDetail(
                                            pl_id_refresh.clone(),
                                        ));
                                    }
                                },
                            )
                            .label(strings.tr("刷新曲目", "Refresh"))
                            .help(strings.tr("刷新曲目", "Refresh"))
                        } else if s.pages.playlists.iter().filter(|p| !p.is_online).count() > 1 {
                            pill_btn(
                                "col-delete",
                                Some(&icons::TRASH),
                                if narrow_hero {
                                    ""
                                } else {
                                    strings.tr("删除歌单", "Delete")
                                },
                                34.0,
                                12.0,
                                PillStyle {
                                    bg: Color::srgb(palette.surface_alt),
                                    fg: palette.danger,
                                    border: None,
                                },
                                move |state: &mut State| {
                                    if let Some(s) = state {
                                        s.pages.playlists.retain(|p| p.id != pl_id_del);
                                        s.pages.selected_playlist =
                                            s.pages.playlists.first().map(|p| p.id.clone());
                                    }
                                },
                            )
                            .label(strings.tr("删除歌单", "Delete"))
                            .help(strings.tr("删除歌单", "Delete"))
                        } else {
                            el()
                        }),
                ),
        );

    let mut list = col()
        .w_full()
        .pt(8.0)
        .pr(8.0)
        .pb(8.0)
        .pl(8.0)
        .gap(2.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle));
    if count > 0 {
        let online = pl.is_online;
        list = list.child(
            virtual_songs(
                count,
                w,
                palette,
                move |s, i| {
                    if online {
                        &s.selected_playlist().unwrap().tracks[i]
                    } else {
                        &s.pages.library[local[i]]
                    }
                },
                |item, i| format!("col-row-{}-{i}", item.id),
            )
            .key(format!("col-rows-{}", pl.id)),
        );
    }
    if count == 0 {
        list = list.child(empty_state(
            &icons::MUSIC,
            if matches!(load, Some(Err(()))) {
                strings.tr("歌单加载失败", "Could not load playlist")
            } else if pl.is_online && !pl.tracks_loaded {
                if zh {
                    "正在加载歌单曲目…"
                } else {
                    "Loading playlist tracks…"
                }
            } else if zh {
                "歌单里还没有歌曲"
            } else {
                "Empty playlist"
            },
            if matches!(load, Some(Err(()))) {
                strings.tr("点击上方重试", "Use Retry above")
            } else if pl.is_online && !pl.tracks_loaded {
                if zh {
                    "正在从网易云拉取歌单详情，请稍候"
                } else {
                    "Fetching tracks from NetEase."
                }
            } else if zh {
                "点击底部播放条的「+」按钮可将当前曲目加入此歌单"
            } else {
                "Use the + button on the player bar to add tracks."
            },
            None,
            palette,
        ));
    }

    col().w_full().gap(18.0).child(hero).child(list)
}

fn search_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = strings.zh;
    let query = s.pages.search_query.trim();
    let results = if query == s.pages.online_search_query {
        s.pages.online_search_results.as_slice()
    } else {
        &[]
    };
    let matches = filter_catalog(&s.pages.library, query);
    let tabs = segmented_tabs(
        vec![
            seg_tab(
                "sr-all",
                "seg-search",
                if zh { "全部" } else { "All" },
                s.pages.search_tab == SearchTab::All,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_tab = SearchTab::All;
                    }
                },
            ),
            seg_tab(
                "sr-songs",
                "seg-search",
                if zh { "歌曲" } else { "Songs" },
                s.pages.search_tab == SearchTab::Songs,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_tab = SearchTab::Songs;
                    }
                },
            ),
            seg_tab(
                "sr-alb",
                "seg-search",
                strings.nav_albums,
                s.pages.search_tab == SearchTab::Albums,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_tab = SearchTab::Albums;
                    }
                },
            ),
            seg_tab(
                "sr-art",
                "seg-search",
                strings.nav_artists,
                s.pages.search_tab == SearchTab::Artists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_tab = SearchTab::Artists;
                    }
                },
            ),
            seg_tab(
                "sr-pl",
                "seg-search",
                strings.nav_playlists,
                s.pages.search_tab == SearchTab::Playlists,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.search_tab = SearchTab::Playlists;
                    }
                },
            ),
        ],
        palette,
    );

    let mut history_row = row().w(w).h(28.0).scroll_x().gap(8.0).items_center();
    history_row = history_row.child(label(
        if zh { "最近搜索" } else { "Recent" },
        12.0,
        500.0,
        palette.subtle,
    ));
    for h in s.pages.search_history.iter().take(6) {
        let q = h.clone();
        history_row = history_row.child(pill_btn(
            format!("sr-hist-{q}"),
            None,
            h,
            26.0,
            10.0,
            PillStyle {
                bg: Color::srgb(palette.surface),
                fg: palette.muted,
                border: Some(Color::srgb(palette.border_subtle)),
            },
            move |state: &mut State| {
                if let Some(s) = state {
                    s.pages.search_query = q.clone();
                    s.search_input.replace_text(&q);
                }
            },
        ));
    }

    let mut list = col()
        .w_full()
        .pt(8.0)
        .pr(8.0)
        .pb(8.0)
        .pl(8.0)
        .gap(2.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle));
    if matches.is_empty() && results.is_empty() {
        list = list.child(empty_state(
            &icons::SEARCH,
            if zh {
                "未找到匹配曲目"
            } else {
                "No results"
            },
            if zh {
                "试试其他关键词，或点击「搜索网易云」获取在线曲目"
            } else {
                "Try another keyword or search NetEase."
            },
            None,
            palette,
        ));
    } else {
        for (idx, item) in matches.iter().take(s.pages.search_local_limit).enumerate() {
            list = list.child(catalog_song_row(
                s,
                item,
                idx,
                format!("search-row-{}", item.id),
                palette,
                w - 18.0,
            ));
        }
        if matches.len() > s.pages.search_local_limit {
            list = list.child(
                row()
                    .w_full()
                    .py(8.0)
                    .gap(10.0)
                    .center()
                    .child(label(
                        &format!(
                            "本地已显示 {} / {} 首",
                            s.pages.search_local_limit,
                            matches.len()
                        ),
                        12.0,
                        400.0,
                        palette.muted,
                    ))
                    .child(pill_btn(
                        "search-local-more",
                        None,
                        strings.tr("加载更多", "Load more"),
                        28.0,
                        12.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.search_local_limit =
                                    s.pages.search_local_limit.saturating_add(50);
                            }
                        },
                    )),
            );
        }
        for (idx, item) in results.iter().take(s.pages.search_online_limit).enumerate() {
            list = list.child(catalog_song_row(
                s,
                item,
                matches.len() + idx,
                format!("search-ol-{}-{idx}", item.id),
                palette,
                w - 18.0,
            ));
        }
        if results.len() > s.pages.search_online_limit {
            list = list.child(
                row()
                    .w_full()
                    .py(8.0)
                    .gap(10.0)
                    .center()
                    .child(label(
                        &format!(
                            "在线已显示 {} / {} 首",
                            s.pages.search_online_limit,
                            results.len()
                        ),
                        12.0,
                        400.0,
                        palette.muted,
                    ))
                    .child(pill_btn(
                        "search-online-more",
                        None,
                        strings.tr("加载更多", "Load more"),
                        28.0,
                        12.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.search_online_limit =
                                    s.pages.search_online_limit.saturating_add(50);
                            }
                        },
                    )),
            );
        }
    }

    let online_btn = if !query.is_empty() && s.account.is_some() {
        let q = query.to_string();
        Some(pill_btn(
            "search-online-btn",
            Some(&icons::GLOBE),
            if zh {
                "搜索网易云"
            } else {
                "Search NetEase"
            },
            30.0,
            12.0,
            palette.primary_pill(),
            move |state: &mut State| {
                if let Some(s) = state {
                    s.send_account_cmd(AccountCmd::SearchOnline(q.clone()));
                }
            },
        ))
    } else {
        None
    };

    let count = if zh {
        format!("本地 {} · 在线 {}", matches.len(), results.len())
    } else {
        format!("Local {} · Online {}", matches.len(), results.len())
    };
    let heading = if w < 760.0 {
        col()
            .w_full()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(label(&count, 13.0, 500.0, palette.muted))
                    .child(online_btn.unwrap_or_else(el)),
            )
            .child(row().w(w).h(34.0).key("search-tabs").scroll_x().child(tabs))
    } else {
        section_header(
            &if query.is_empty() {
                strings.nav_search.to_string()
            } else {
                format!("「{query}」搜索结果")
            },
            Some(&count),
            Some(
                row()
                    .gap(10.0)
                    .items_center()
                    .child(tabs)
                    .child(online_btn.unwrap_or_else(el)),
            ),
            palette,
        )
    };
    col()
        .w_full()
        .gap(16.0)
        .child(heading)
        .child(history_row)
        .child(list)
}

fn queue_page_view(s: &Session, strings: &Strings, palette: Palette, w: f32) -> El {
    let mut card = col()
        .w_full()
        .pt(8.0)
        .pr(8.0)
        .pb(8.0)
        .pl(8.0)
        .gap(2.0)
        .radius(14.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle));
    card = card.child(
        virtual_songs(
            s.hub.queue.len(),
            w,
            palette,
            |s, i| s.hub.queue.get(i).unwrap(),
            |_, i| format!("queue-row-{i}"),
        )
        .key("queue-rows"),
    );
    col()
        .w_full()
        .gap(18.0)
        .child(section_header(
            strings.nav_queue,
            Some(&format!("{} 首待播", s.hub.queue.len())),
            None,
            palette,
        ))
        .child(card)
}

fn onboarding_view(s: &Session, _strings: &Strings, palette: Palette, w: f32) -> El {
    let zh = s.locale == crate::ui::Locale::ZhCn;
    let steps = if zh {
        [
            ("欢迎使用 Rplayer", "从本地曲库开始听歌，或先试播内置样本。"),
            (
                "使用协议",
                "Rplayer 独立运行，保留原有 SPlayer.app 的曲库与账号数据。",
            ),
            (
                "外观偏好",
                "默认跟随系统外观，使用霁蓝。你可以在设置中更换强调色。",
            ),
            ("本地曲库", "内置两首离线样本，播放时可查看逐字歌词。"),
            ("媒体源", "Navidrome、Subsonic 和 Jellyfin 暂未开放。"),
            (
                "快捷键",
                "按左右方向键快退或快进 5 秒，拖动进度条可预览歌词。",
            ),
        ]
    } else {
        [
            (
                "Welcome to Rplayer",
                "Play your library or try a built-in sample.",
            ),
            (
                "Terms of use",
                "Rplayer keeps your SPlayer library and account data separate.",
            ),
            (
                "Appearance",
                "Rplayer follows your system and uses Cerulean. Change the accent in Settings.",
            ),
            (
                "Local library",
                "Try the two offline samples with synchronized lyrics.",
            ),
            (
                "Media sources",
                "Navidrome, Subsonic and Jellyfin are not available yet.",
            ),
            (
                "Shortcuts",
                "Use the arrow keys to seek 5 seconds or drag to preview lyrics.",
            ),
        ]
    };
    let idx = s.pages.onboarding_step.min(steps.len() - 1);
    let (title, desc) = steps[idx];
    let pct = (idx + 1) as f32 / steps.len() as f32;
    let card_w = w.min(560.0);
    let card_pad = if card_w < 420.0 { 20.0 } else { 28.0 };
    let bar_full_w = (card_w - card_pad * 2.0).max(160.0);

    col().w_full().center().py(8.0).child(
        col()
            .w(card_w)
            .pt(card_pad)
            .pr(card_pad)
            .pb(card_pad)
            .pl(card_pad)
            .gap(14.0)
            .radius(18.0)
            .continuous_corners()
            .fill(Color::srgb(palette.surface))
            .shadow(
                12.0,
                32.0,
                Color::srgba_u8(0, 0, 0, if palette.is_dark { 80 } else { 22 }),
            )
            .child(
                col()
                    .w_full()
                    .gap(10.0)
                    .child(
                        el().w_full()
                            .h(4.0)
                            .radius(2.0)
                            .fill(Color::srgb(palette.surface_alt))
                            .child(
                                el().key("ob-progress-fill")
                                    .absolute(0.0, 0.0)
                                    .animated_width(bar_full_w * pct, motion::REFLOW)
                                    .h(4.0)
                                    .radius(2.0)
                                    .fill(Color::srgb(palette.accent_fg)),
                            ),
                    )
                    .child(row().w_full().justify_end().child(tabular_label(
                        &format!("{} / {}", idx + 1, steps.len()),
                        12.0,
                        500.0,
                        palette.subtle,
                    ))),
            )
            .child(
                col()
                    .key(format!("ob-step-{idx}"))
                    .gap(10.0)
                    .child(if idx == 0 {
                        el().w_full()
                            .center()
                            .child(crate::brand::Mark::Stacked.view(palette))
                    } else {
                        el()
                    })
                    .transition(Transition::offset(14.0, 0.0).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::tween(0.20, Easing::EASE_OUT),
                        Curve::tween(0.12, Easing::EASE_IN),
                    )
                    .child(label(title, 24.0, 700.0, palette.text))
                    .child(label(desc, 14.0, 400.0, palette.muted).wrap()),
            )
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(pill_btn(
                        "ob-prev",
                        None,
                        if zh { "上一步" } else { "Back" },
                        36.0,
                        18.0,
                        PillStyle {
                            bg: Color::srgb(palette.surface_alt),
                            fg: if idx == 0 {
                                palette.subtle
                            } else {
                                palette.text
                            },
                            border: None,
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.pages.onboarding_step = s.pages.onboarding_step.saturating_sub(1);
                            }
                        },
                    ))
                    .child(pill_btn(
                        "ob-next",
                        None,
                        match (zh, idx + 1 == steps.len()) {
                            (true, true) => "进入首页",
                            (true, false) => "下一步",
                            (false, true) => "Home",
                            (false, false) => "Next",
                        },
                        36.0,
                        20.0,
                        palette.primary_pill(),
                        move |state: &mut State| {
                            if let Some(s) = state {
                                if s.pages.onboarding_step + 1 < 6 {
                                    s.pages.onboarding_step += 1;
                                } else {
                                    s.pages.onboarding_step = 0;
                                    s.complete_onboarding();
                                    s.pages.navigate(PageId::Home);
                                }
                            }
                        },
                    )),
            ),
    )
}

const PLAYLIST_TARGET_H: f32 = 56.0;

fn playlist_target(
    s: &Session,
    pl: &PlaylistBrief,
    track_id: &str,
    liked: bool,
    palette: Palette,
) -> El {
    let strings = Strings::for_locale(s.locale);
    let readonly = pl.is_online && pl.subscribed;
    let kind = if readonly {
        strings.tr("只读", "Read only")
    } else if liked {
        strings.tr("红心", "Liked")
    } else if pl.is_online {
        strings.tr("在线", "Online")
    } else {
        strings.tr("本地", "Local")
    };
    let count = pl.track_count.max(pl.track_ids.len());
    let subtitle = format!("{count} {} · {kind}", strings.tr("首", "songs"));
    let image = s.image_for(pl.cover_url.as_deref(), 40.0);
    let item = row()
        .key(format!("add-pl-{}", pl.id))
        .w_full()
        .h(PLAYLIST_TARGET_H)
        .px(8.0)
        .gap(12.0)
        .radius(10.0)
        .items_center()
        .child(cover_art(40.0, 7.0, image.as_ref(), palette.accent_fg, false))
        .child(
            col()
                .min_w(0.0)
                .grow(1.0)
                .gap(3.0)
                .child(label(&pl.name, 14.0, 550.0, palette.text).max_lines(1))
                .child(label(&subtitle, 11.5, 400.0, palette.muted).max_lines(1)),
        );
    if readonly {
        return item.opacity(0.6);
    }
    let pl_id = pl.id.clone();
    let tid = track_id.to_owned();
    item.role("button")
        .label(pl.name.clone())
        .focusable(true)
        .hover_fill(palette.hover_bg())
        .child(icon_el(&icons::PLUS, 16.0, palette.muted))
        .on_press(move |state: &mut State| {
            if let Some(s) = state {
                s.add_track_to_playlist(&pl_id, &tid);
                s.modal_kind = None;
            }
        })
}

/// 统一渲染功能弹窗层（所有弹窗宽度自动钳制至当前视口安全范围内）。
pub fn render_modal(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<El> {
    if let Some((title, body)) = &s.modal {
        return Some(modal_card(
            title,
            body,
            strings.close,
            viewport_w,
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal = None;
                }
            },
        ));
    }
    let kind = s.modal_kind.as_ref()?;
    let el_modal = match kind {
        ModalKind::Trial => modal_shell(
            strings.tr("仅可试听", "Preview only"),
            clamp_modal_width(viewport_w, 380.0),
            col()
                .gap(18.0)
                .child(label(s.current_title(), 15.0, 500.0, palette.text).max_lines(2))
                .child(
                    row()
                        .gap(12.0)
                        .child(pill_btn(
                            "trial-play",
                            Some(&icons::PLAY_FILLED),
                            strings.tr("试听", "Preview"),
                            34.0,
                            14.0,
                            palette.primary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.accept_trial();
                                }
                            },
                        ))
                        .child(pill_btn(
                            "trial-next",
                            Some(&icons::SKIP_FORWARD),
                            strings.tr("下一首", "Next"),
                            34.0,
                            14.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.next_track();
                                }
                            },
                        )),
                ),
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.stop_playback();
                }
            },
        ),
        ModalKind::Alert { title, body } => modal_card(
            title,
            body,
            strings.close,
            viewport_w,
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = None;
                }
            },
        ),
        ModalKind::ClearQueueConfirm => modal_shell(
            strings.tr("清空播放队列", "Clear queue"),
            clamp_modal_width(viewport_w, 380.0),
            col()
                .w_full()
                .gap(16.0)
                .child(
                    label(
                        strings.tr(
                            "确定要清空当前播放队列并停止播放吗？",
                            "Clear the current queue and stop playback?",
                        ),
                        13.5,
                        400.0,
                        palette.muted,
                    )
                    .w_full()
                    .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .justify_end()
                        .child(pill_btn(
                            "clear-queue-cancel",
                            None,
                            strings.tr("取消", "Cancel"),
                            34.0,
                            16.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.modal_kind = None;
                                }
                            },
                        ))
                        .child(pill_btn(
                            "clear-queue-confirm",
                            None,
                            strings.tr("清空", "Clear"),
                            34.0,
                            16.0,
                            PillStyle {
                                bg: Color::srgb(palette.danger),
                                fg: 0xffffff,
                                border: None,
                            },
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.clear_queue();
                                    s.modal_kind = None;
                                }
                            },
                        )),
                ),
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = None;
                }
            },
        ),
        ModalKind::CloseConfirm { from_quit } => {
            let zh = strings.zh;
            let title = if *from_quit {
                if zh { "退出 Rplayer" } else { "Quit Rplayer" }
            } else if zh {
                "关闭窗口"
            } else {
                "Close Window"
            };
            let body = match (zh, s.tray.is_some()) {
                (true, true) => {
                    "关窗后继续播放音乐？点击菜单栏中的三页播放图标，即可恢复 Rplayer。"
                }
                (false, true) => {
                    "Keep playing after closing the window? Click the Rplayer icon in the menu bar to reopen it."
                }
                (true, false) => "关窗后继续播放音乐？重新打开 Rplayer 即可恢复窗口。",
                (false, false) => {
                    "Keep playing after closing the window? Open Rplayer again to restore it."
                }
            };
            let remember_row = row()
                .key("close-confirm-remember")
                .role("button")
                .label(if zh {
                    "记住我的选择"
                } else {
                    "Remember my choice"
                })
                .focusable(true)
                .gap(8.0)
                .items_center()
                .py(2.0)
                .child(
                    el().size(16.0, 16.0)
                        .radius(5.0)
                        .continuous_corners()
                        .fill(if s.close_remember {
                            Color::srgb(palette.accent)
                        } else {
                            Color::srgb(palette.bg)
                        })
                        .border(
                            1.0,
                            Color::srgb(if s.close_remember {
                                palette.accent_fg
                            } else {
                                palette.muted
                            }),
                        )
                        .center()
                        .child(if s.close_remember {
                            icon_el(&icons::CHECK, 11.0, palette.accent_ink)
                        } else {
                            el()
                        }),
                )
                .child(
                    label(
                        if zh {
                            "记住我的选择（可随时在设置 → 常规中修改）"
                        } else {
                            "Remember my choice (changeable in Settings → General)"
                        },
                        12.5,
                        450.0,
                        palette.muted,
                    )
                    .wrap(),
                )
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.close_remember = !s.close_remember;
                    }
                });
            let bg_btn = row()
                .key("close-confirm-background")
                .role("button")
                .label(if zh {
                    "保留后台运行"
                } else {
                    "Keep in Background"
                })
                .focusable(true)
                .h(36.0)
                .px(16.0)
                .gap(6.0)
                .radius(18.0)
                .items_center()
                .justify_center()
                .fill(Color::srgb(palette.accent))
                .hover_fill(Color::srgb(crate::color::lerp_rgb(
                    palette.accent,
                    if palette.accent_ink < 0x808080 {
                        0xffffff
                    } else {
                        0
                    },
                    0.08,
                )))
                .press_scale(0.96)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(icon_el(&icons::DISC_3, 14.0, palette.accent_ink))
                .child(label(
                    if zh {
                        "保留后台运行"
                    } else {
                        "Keep in Background"
                    },
                    13.0,
                    600.0,
                    palette.accent_ink,
                ))
                .on_press(|state: &mut State, tx: &mut Tx| {
                    if let Some(s) = state {
                        if s.close_remember {
                            s.set_close_behavior(CloseBehavior::Background);
                        }
                        s.enter_background_mode(tx);
                    }
                });
            let quit_btn = row()
                .key("close-confirm-quit")
                .role("button")
                .label(if zh { "彻底退出" } else { "Quit" })
                .focusable(true)
                .h(36.0)
                .px(14.0)
                .radius(18.0)
                .items_center()
                .justify_center()
                .fill(Color::srgb(palette.surface_alt))
                .hover_fill(Color::srgb(palette.bg))
                .border(1.0, Color::srgb(palette.border_subtle))
                .press_scale(0.96)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(label(
                    if zh { "彻底退出" } else { "Quit" },
                    13.0,
                    550.0,
                    palette.text,
                ))
                .on_press(|state: &mut State, tx: &mut Tx| {
                    if let Some(s) = state {
                        if s.close_remember {
                            s.set_close_behavior(CloseBehavior::Quit);
                        }
                        s.quit_app(tx);
                    }
                });
            let cancel_btn = row()
                .key("close-confirm-cancel")
                .role("button")
                .label(if zh { "取消" } else { "Cancel" })
                .focusable(true)
                .h(36.0)
                .px(14.0)
                .radius(18.0)
                .items_center()
                .justify_center()
                .fill(Color::TRANSPARENT)
                .hover_fill(palette.hover_bg())
                .press_scale(0.96)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(label(
                    if zh { "取消" } else { "Cancel" },
                    13.0,
                    500.0,
                    palette.muted,
                ))
                .on_press(|state: &mut State, tx: &mut Tx| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                        s.close_remember = false;
                        tx.cancel_quit();
                    }
                });
            modal_shell(
                title,
                clamp_modal_width(viewport_w, 432.0),
                col()
                    .w_full()
                    .gap(16.0)
                    .child(label(body, 13.5, 400.0, palette.muted).w_full().wrap())
                    .child(remember_row)
                    .child(
                        row()
                            .w_full()
                            .justify_end()
                            .gap(8.0)
                            .child(cancel_btn)
                            .child(quit_btn)
                            .child(bg_btn),
                    ),
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                        s.close_remember = false;
                    }
                },
            )
        }
        ModalKind::CreatePlaylist => {
            let input = text_input(&s.new_playlist_input, TextStyle::new(14.0, 400.0))
                .key("new-playlist-input")
                .single_line()
                .h(38.0)
                .w_full()
                .px(12.0)
                .align_y(Align::Center)
                .color(Color::srgb(palette.text))
                .placeholder("输入歌单名称...", Color::srgb(palette.subtle))
                .on_edit(|state: &mut State| {
                    &mut state.as_mut().expect("session ready").new_playlist_input
                });
            modal_shell(
                "新建本地歌单",
                clamp_modal_width(viewport_w, 400.0),
                col()
                    .w_full()
                    .gap(16.0)
                    .child(
                        el().w_full()
                            .h(40.0)
                            .radius(10.0)
                            .fill(Color::srgb(palette.bg))
                            .border(1.0, Color::srgb(palette.border))
                            .child(input),
                    )
                    .child(
                        row()
                            .w_full()
                            .justify_end()
                            .gap(10.0)
                            .child(pill_btn(
                                "pl-create-cancel",
                                None,
                                "取消",
                                34.0,
                                16.0,
                                palette.secondary_pill(),
                                |state: &mut State| {
                                    if let Some(s) = state {
                                        s.modal_kind = None;
                                    }
                                },
                            ))
                            .child(pill_btn(
                                "pl-create-ok",
                                Some(&icons::PLUS),
                                "创建",
                                34.0,
                                18.0,
                                palette.primary_pill(),
                                move |state: &mut State| {
                                    if let Some(s) = state {
                                        let name = s.new_playlist_input.text.trim().to_string();
                                        if !name.is_empty() {
                                            let id = format!("pl-{}", s.pages.playlists.len() + 1);
                                            s.pages.playlists.push(PlaylistBrief {
                                                id: id.clone(),
                                                name,
                                                description: "自定义本地歌单".to_string(),
                                                track_count: 0,
                                                track_ids: Vec::new(),
                                                tracks: Vec::new(),
                                                is_online: false,
                                                cover_url: None,
                                                subscribed: false,
                                                owner: Some("本地".to_string()),
                                                tracks_loaded: true,
                                                accent: palette.accent_fg,
                                            });
                                            s.pages.selected_playlist = Some(id);
                                            crate::local_state::save_local_playlists(
                                                &s.pages.playlists,
                                            );
                                            s.pages.navigate(PageId::Collection);
                                        }
                                        s.modal_kind = None;
                                    }
                                },
                            )),
                    ),
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
        ModalKind::AddToPlaylist { track_id } => {
            let palette = if s.fullscreen {
                Palette::for_mode(crate::ui::ThemeMode::Dark, true, Some(palette.accent))
            } else {
                palette
            };
            let count = s.pages.playlists.len();
            let list = if count == 0 {
                label(strings.tr("暂无歌单", "No playlists yet"), 14.0, 400.0, palette.muted)
            } else {
                // 标题和关闭按钮固定在滚动区外，短窗口也保留上下边距。
                let height = (count.min(8) as f32 * PLAYLIST_TARGET_H)
                    .min((viewport_h - 120.0).max(1.0));
                let track_id = track_id.clone();
                let liked = s.pages.playlists.iter().position(|p| p.is_online && !p.subscribed);
                col()
                    .key("add-playlist-scroll")
                    .w_full()
                    .h(height)
                    .scroll(ScrollSpec { stick_bottom: false })
                    .scroll_edge_fade(12.0)
                    .child(
                        col()
                            .w_full()
                            .growth(rune::GrowthSpec::default())
                            .virtual_rows(
                                count,
                                PLAYLIST_TARGET_H,
                                |state: &State, i| {
                                    let pl = &state.as_ref().unwrap().pages.playlists[i];
                                    format!("add-pl-{}", pl.id).into()
                                },
                                move |state: &State, i| {
                                    let s = state.as_ref().unwrap();
                                    let pl = &s.pages.playlists[i];
                                    playlist_target(s, pl, &track_id, liked == Some(i), palette)
                                },
                            ),
                    )
            };
            modal_shell(
                strings.tr("添加到歌单", "Add to playlist"),
                clamp_modal_width(viewport_w, 400.0),
                list,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
        ModalKind::Equalizer => {
            modal_card(
                "10 段均衡器",
                "当前音频引擎暂不支持实时 DSP 均衡器与音调调节，暂不可用。已隐藏假生效状态，避免误导。",
                strings.close,
                viewport_w,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
        ModalKind::Speed => {
            let rates = [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0];
            let mut r = row().w_full().gap(8.0).justify_center();
            for rate in rates {
                let active = (s.playback_rate - rate).abs() < 0.01;
                r = r.child(pill_btn(
                    format!("rate-{rate}"),
                    None,
                    &format!("{rate:.2}x"),
                    34.0,
                    12.0,
                    if active {
                        palette.primary_pill()
                    } else {
                        palette.secondary_pill()
                    },
                    move |state: &mut State| {
                        if let Some(s) = state {
                            s.set_playback_rate(rate);
                        }
                    },
                ));
            }
            modal_shell(
                "播放倍速",
                clamp_modal_width(viewport_w, 420.0),
                col()
                    .w_full()
                    .gap(16.0)
                    .child(label(
                        &format!("当前倍速：{:.2}x（实时同步音频与歌词）", s.playback_rate),
                        13.5,
                        600.0,
                        palette.text,
                    ))
                    .child(r),
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
        ModalKind::SleepTimer => {
            let mins = [10u32, 20, 30, 45, 60, 90];
            let mut r = row().w_full().gap(8.0).justify_center();
            for m in mins {
                let active = s.sleep_timer_min == Some(m);
                r = r.child(pill_btn(
                    format!("sleep-{m}"),
                    None,
                    &format!("{m}m"),
                    34.0,
                    12.0,
                    if active {
                        palette.primary_pill()
                    } else {
                        palette.secondary_pill()
                    },
                    move |state: &mut State| {
                        if let Some(s) = state {
                            s.set_sleep_timer(Some(m));
                        }
                    },
                ));
            }
            let status_text = s.sleep_deadline_ms.map_or_else(
                || "未开启定时关闭".to_string(),
                |deadline| {
                    let remain_s = deadline.saturating_sub(s.playback.now) / 1000;
                    format!("将在 {} 分 {:02} 秒后停止播放", remain_s / 60, remain_s % 60)
                },
            );
            modal_shell(
                "定时关闭",
                clamp_modal_width(viewport_w, 420.0),
                col()
                    .w_full()
                    .gap(14.0)
                    .child(label(&status_text, 13.0, 500.0, palette.muted))
                    .child(r)
                    .child(row().w_full().justify_end().child(pill_btn(
                        "sleep-clear",
                        None,
                        "关闭定时",
                        32.0,
                        14.0,
                        palette.secondary_pill(),
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.set_sleep_timer(None);
                                s.modal_kind = None;
                            }
                        },
                    ))),
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
        ModalKind::AbLoop => modal_card(
            "AB 循环（待补）",
            "A–B 片段循环与音调调节为待补能力，暂未接入当前播放管线。",
            strings.close,
            viewport_w,
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = None;
                }
            },
        ),
        ModalKind::Login if cfg!(any(target_os = "ios", target_os = "android")) => modal_card(
            strings.tr("网易云音乐", "NetEase Music"),
            strings.tr(
                "移动端暂不支持登录。可在搜索页查找在线歌曲，播放时查看评论。",
                "Sign-in is unavailable. Search for online tracks to play them and read comments.",
            ),
            strings.close,
            viewport_w,
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = None;
                }
            },
        ),
        ModalKind::Login if s.account.is_none() => modal_card(
            if strings.zh {
                "离线播放"
            } else {
                "Offline playback"
            },
            if strings.zh {
                "当前平台尚未连接账号服务，可在音乐库播放本地样本。"
            } else {
                "Account services are unavailable on this platform. Try the offline library."
            },
            strings.close,
            viewport_w,
            palette,
            |state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = None;
                }
            },
        ),
        ModalKind::Login => {
            if let Some(profile) = s.pages.user_profile() {
                let avatar_img = s.image_for(profile.avatar_url.as_deref(), 48.0);
                let lv_text = s
                    .pages
                    .user_level
                    .map(|l| format!("Lv.{l}"))
                    .unwrap_or_else(|| "已登录".to_string());
                let stat_chip = |val: String, cap: &'static str| {
                    col()
                        .grow(1.0)
                        .py(10.0)
                        .gap(2.0)
                        .items_center()
                        .radius(10.0)
                        .fill(Color::srgb(palette.bg))
                        .border(1.0, Color::srgb(palette.border_subtle))
                        .child(label(&val, 16.0, 700.0, palette.text))
                        .child(label(cap, 11.0, 400.0, palette.muted))
                };
                let status_line = if let Some(err) = &s.pages.sync_error {
                    label(err, 11.5, 400.0, palette.danger).max_lines(2)
                } else if !s.pages.sync_status.is_empty() {
                    label(&s.pages.sync_status, 11.5, 400.0, palette.muted).max_lines(2)
                } else {
                    label(
                        "凭据保存于本地 0600 文件，不上传第三方",
                        11.5,
                        400.0,
                        palette.subtle,
                    )
                };
                modal_shell(
                    "网易云账号",
                    clamp_modal_width(viewport_w, 420.0),
                    col()
                        .w_full()
                        .gap(16.0)
                        .child(
                            row()
                                .w_full()
                                .gap(14.0)
                                .items_center()
                                .child(cover_art(
                                    60.0,
                                    30.0,
                                    avatar_img.as_ref(),
                                    palette.accent_fg,
                                    true,
                                ))
                                .child(
                                    col()
                                        .grow(1.0)
                                        .min_w(0.0)
                                        .gap(4.0)
                                        .child(
                                            row()
                                                .gap(8.0)
                                                .items_center()
                                                .child(label(
                                                    &profile.nickname,
                                                    18.0,
                                                    700.0,
                                                    palette.text,
                                                ))
                                                .child(badge(
                                                    &lv_text,
                                                    palette.accent_soft(0.16),
                                                    palette.accent_fg,
                                                    None,
                                                )),
                                        )
                                        .child(label(
                                            &format!("UID {}", profile.user_id),
                                            12.0,
                                            400.0,
                                            palette.muted,
                                        )),
                                ),
                        )
                        .child(
                            row()
                                .w_full()
                                .gap(8.0)
                                .child(stat_chip(
                                    s.pages
                                        .playlists
                                        .iter()
                                        .filter(|p| p.is_online)
                                        .count()
                                        .to_string(),
                                    "歌单",
                                ))
                                .child(stat_chip(
                                    s.pages.online_liked_ids.len().to_string(),
                                    "红心",
                                ))
                                .child(stat_chip(s.pages.cloud_count.to_string(), "云盘"))
                                .child(stat_chip(
                                    s.pages.history_total.max(s.pages.history.len()).to_string(),
                                    "历史",
                                )),
                        )
                        .child(status_line)
                        .child(
                            row()
                                .w_full()
                                .gap(8.0)
                                .justify_end()
                                .child(pill_btn(
                                    "acct-sync-now",
                                    Some(&icons::REFRESH),
                                    if s.pages.is_syncing {
                                        "同步中…"
                                    } else {
                                        "立即同步"
                                    },
                                    34.0,
                                    14.0,
                                    palette.primary_pill(),
                                    |state: &mut State| {
                                        if let Some(s) = state {
                                            s.send_account_cmd(AccountCmd::SyncAll);
                                        }
                                    },
                                ))
                                .child(pill_btn(
                                    "acct-reimport-legacy",
                                    None,
                                    "从旧版导入",
                                    34.0,
                                    12.0,
                                    palette.secondary_pill(),
                                    |state: &mut State| {
                                        if let Some(s) = state {
                                            s.send_account_cmd(AccountCmd::ImportLegacy);
                                        }
                                    },
                                ))
                                .child(pill_btn(
                                    "acct-logout",
                                    Some(&icons::TRASH),
                                    "退出",
                                    34.0,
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
                                )),
                        ),
                    palette,
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.modal_kind = None;
                        }
                    },
                )
            } else if let Some(qr) = &s.qr {
                let text = match qr {
                    QrState::Loading => strings.tr("正在获取二维码…", "Getting QR code…"),
                    QrState::Waiting(_) => {
                        strings.tr("请用网易云音乐 App 扫码", "Scan with the NetEase Music app")
                    }
                    QrState::Confirming => {
                        strings.tr("已扫码，请在手机上确认", "Confirm on your phone")
                    }
                    QrState::Verifying => strings.tr("正在验证登录…", "Verifying sign-in…"),
                    QrState::Expired => strings.tr(
                        "二维码已过期，请刷新",
                        "QR code expired. Refresh to try again.",
                    ),
                    QrState::Failed => strings.tr(
                        "扫码登录失败，请检查网络后重试",
                        "Sign-in failed. Check your connection and retry.",
                    ),
                    QrState::SaveFailed => strings.tr(
                        "无法保存登录凭据，请检查目录权限后重试",
                        "Cannot save sign-in. Check storage permissions.",
                    ),
                };
                let code = match qr {
                    QrState::Waiting(pixels) => {
                        el().key("login-qr-code").size(208.0, 208.0).pixels(pixels)
                    }
                    _ => icon_el(&icons::USER, 48.0, palette.muted),
                };
                modal_shell(
                    strings.tr("扫码登录", "QR sign-in"),
                    clamp_modal_width(viewport_w, 390.0),
                    col()
                        .w_full()
                        .items_center()
                        .gap(14.0)
                        .child(el().size(208.0, 208.0).center().child(code))
                        .child(
                            label(text, 13.0, 500.0, palette.text)
                                .wrap()
                                .key("login-qr-status"),
                        )
                        .child(
                            row()
                                .gap(10.0)
                                .child(pill_btn(
                                    "login-methods",
                                    None,
                                    strings.tr("其他方式", "Other methods"),
                                    34.0,
                                    14.0,
                                    palette.secondary_pill(),
                                    |state: &mut State| {
                                        if let Some(s) = state {
                                            s.cancel_qr();
                                        }
                                    },
                                ))
                                .child(pill_btn(
                                    "login-qr-refresh",
                                    Some(&icons::REFRESH),
                                    if matches!(qr, QrState::Failed | QrState::SaveFailed) {
                                        strings.tr("重试", "Retry")
                                    } else {
                                        strings.tr("刷新", "Refresh")
                                    },
                                    34.0,
                                    14.0,
                                    palette.primary_pill(),
                                    |state: &mut State| {
                                        if let Some(s) = state {
                                            s.start_qr();
                                        }
                                    },
                                )),
                        ),
                    palette,
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.cancel_qr();
                            s.modal_kind = None;
                        }
                    },
                )
            } else {
                let cookie_field = text_input(&s.cookie_input, TextStyle::new(12.5, 400.0))
                    .key("login-cookie-input")
                    .single_line()
                    .h(38.0)
                    .w_full()
                    .px(12.0)
                    .align_y(Align::Center)
                    .color(Color::srgb(palette.text))
                    .placeholder(
                        "粘贴包含 MUSIC_U= 的网易云 Cookie…",
                        Color::srgb(palette.subtle),
                    )
                    .on_edit(|state: &mut State| {
                        &mut state.as_mut().expect("session ready").cookie_input
                    });
                let hint = if let Some(err) = &s.pages.sync_error {
                    label(err, 12.0, 400.0, palette.danger).max_lines(2)
                } else if !s.pages.sync_status.is_empty() {
                    label(&s.pages.sync_status, 12.0, 400.0, palette.muted).max_lines(2)
                } else if s.pages.legacy_import_available {
                    label(
                        "已检测到旧版 SPlayer-Tauri 存储，点击下方即可只读导入凭据与听歌历史",
                        12.0,
                        400.0,
                        palette.muted,
                    )
                } else {
                    label(
                        "粘贴完整 Cookie 或从旧版客户端导入登录态。",
                        12.0,
                        400.0,
                        palette.muted,
                    )
                };
                modal_shell(
                    "网易云账号登录",
                    clamp_modal_width(viewport_w, 430.0),
                    col()
                        .w_full()
                        .gap(14.0)
                        .child(pill_btn(
                            "login-qr",
                            Some(&icons::USER),
                            strings.tr("使用网易云音乐 App 扫码登录", "Scan with NetEase Music"),
                            38.0,
                            16.0,
                            palette.primary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.start_qr();
                                }
                            },
                        ))
                        .child(pill_btn(
                            "login-import-legacy",
                            Some(&icons::REFRESH),
                            "一键从旧版 SPlayer 导入",
                            38.0,
                            18.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.send_account_cmd(AccountCmd::ImportLegacy);
                                }
                            },
                        ))
                        .child(
                            el().w_full()
                                .h(40.0)
                                .radius(10.0)
                                .fill(Color::srgb(palette.bg))
                                .border(1.0, Color::srgb(palette.border))
                                .child(cookie_field),
                        )
                        .child(hint)
                        .child(row().w_full().justify_end().gap(10.0).child(pill_btn(
                            "login-cookie-submit",
                            Some(&icons::USER),
                            "使用 Cookie 登录",
                            34.0,
                            16.0,
                            palette.secondary_pill(),
                            |state: &mut State| {
                                if let Some(s) = state {
                                    let raw = s.cookie_input.text.trim().to_string();
                                    s.cookie_input = rune::TextEdit::new("");
                                    s.send_account_cmd(AccountCmd::ImportCookie(raw));
                                }
                            },
                        ))),
                    palette,
                    |state: &mut State| {
                        if let Some(s) = state {
                            s.cookie_input = rune::TextEdit::new("");
                            s.modal_kind = None;
                        }
                    },
                )
            }
        }
        ModalKind::TrackInfo => {
            let info = format!(
                "标题：{}\n歌手：{}\n专辑：{}\n时长：{}\n路径：{}\n歌词行数：{}",
                s.current_title(),
                s.current_artist(),
                s.current_album(),
                timestamp(s.audio.duration_ms / 1000),
                s.path.display(),
                s.lines.len()
            );
            modal_card(
                "曲目详情",
                &info,
                strings.close,
                viewport_w,
                palette,
                |state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = None;
                    }
                },
            )
        }
    };
    Some(el_modal)
}
