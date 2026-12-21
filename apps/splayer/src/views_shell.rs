//! 桌面三段式外壳：侧边栏、顶栏、三种布局模式的底部播放条、右侧队列抽屉与沉浸式全屏播放页。

use crate::{
    Session, State,
    color::alpha,
    icons, lyrics,
    pages::{CoverLayout, LayoutMode, ModalKind, PageId},
    ui::{
        LayoutClass, Palette, PillStyle, PlayButtonStyle, Strings, ThemeMode, badge, cover_art,
        icon_btn, icon_button_base, icon_el, label, label_color, like_action, motion, pill_btn,
        play_pause_button, seek_bar, sidebar_item, swap_icon, tabular_label, timestamp, volume_bar,
    },
};
use rune::{
    Align, Color, Curve, Easing, El, LoopSpec, Phase, PlayerState, ScrollSpec, Shape, TextStyle,
    Transition, col, el, row, text_input,
};

pub const SIDEBAR_EXPANDED_W: f32 = 228.0;
pub const SIDEBAR_COLLAPSED_W: f32 = 80.0;
pub const HEADER_H: f32 = 56.0;
pub const MOBILE_HEADER_H: f32 = 50.0;
pub const PLAYER_BAR_H: f32 = 76.0;
const MOBILE_PLAYER_BAR_H: f32 = 60.0;
const MOBILE_TAB_BAR_H: f32 = 56.0;
// Rune 的 scroll_margin 同时作用于上下两端。只让内容伸入播放条顶部，短视口也能定位到完整行。
pub const MOBILE_DOCK_OVERLAP: f32 = 24.0;
pub const MOBILE_DOCK_INSET: f32 = 12.0;
pub const MOBILE_DOCK_GAP: f32 = 8.0;
// 包括两栏之间和导航下方的间距，系统安全区由外壳单独扣除。
pub const MOBILE_DOCK_H: f32 = MOBILE_PLAYER_BAR_H + MOBILE_TAB_BAR_H + 2.0 * MOBILE_DOCK_GAP;
pub const QUEUE_DRAWER_W: f32 = 304.0;

pub fn sidebar(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    height: f32,
    collapsed: bool,
    drawer_width: Option<f32>,
    is_tablet: bool,
) -> El {
    let drawer_mode = drawer_width.is_some();
    let width = if let Some(drawer_width) = drawer_width {
        drawer_width
    } else if collapsed {
        SIDEBAR_COLLAPSED_W
    } else {
        SIDEBAR_EXPANDED_W
    };
    let page = s.pages.page;

    // 顶部品牌区：收紧 macOS 红绿灯下方留白，让 Logo 与导航首项紧凑对齐。
    let logo_area = col()
        .w_full()
        .pt(if !drawer_mode && cfg!(target_os = "macos") {
            44.0
        } else {
            12.0
        })
        .pb(6.0)
        .px(if collapsed { 0.0 } else { 14.0 })
        .window_drag()
        .child(
            row()
                .w_full()
                .h(36.0)
                .items_center()
                .justify_between()
                .child(if collapsed {
                    el().w_full().center().child(
                        el().key("sidebar-logo")
                            .role("button")
                            .label(if is_tablet {
                                strings.brand
                            } else if strings.zh {
                                "展开侧栏"
                            } else {
                                "Expand sidebar"
                            })
                            .focusable(true)
                            .size(34.0, 34.0)
                            .radius(10.0)
                            .continuous_corners()
                            .hover_fill(palette.hover_bg())
                            .press_scale(0.93)
                            .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                            .center()
                            .child(crate::brand::Mark::Symbol.view(palette))
                            .on_press(move |state: &mut State| {
                                if let Some(s) = state {
                                    if is_tablet {
                                        s.pages.navigate(PageId::Home);
                                        s.fullscreen = false;
                                    } else {
                                        s.sidebar_collapsed = false;
                                    }
                                }
                            }),
                    )
                } else {
                    row()
                        .key("sidebar-logo")
                        .role("button")
                        .label(strings.brand)
                        .focusable(true)
                        .h(36.0)
                        .items_center()
                        .child(crate::brand::Mark::Horizontal.view(palette))
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.pages.navigate(PageId::Home);
                                s.mobile_drawer_open = false;
                            }
                        })
                })
                .child(if drawer_mode {
                    icon_btn(
                        "close-mobile-drawer",
                        &icons::CLOSE,
                        if strings.zh {
                            "关闭菜单"
                        } else {
                            "Close menu"
                        },
                        28.0,
                        16.0,
                        palette.muted,
                        palette.hover_bg(),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.mobile_drawer_open = false;
                        }
                    })
                } else if collapsed {
                    el()
                } else {
                    icon_btn(
                        "toggle-sidebar",
                        &icons::PANEL_LEFT_CLOSE,
                        if strings.zh {
                            "折叠侧栏"
                        } else {
                            "Collapse sidebar"
                        },
                        28.0,
                        15.0,
                        palette.subtle,
                        palette.hover_bg(),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.sidebar_collapsed = !s.sidebar_collapsed;
                        }
                    })
                }),
        );

    let mut menu = col()
        .w_full()
        .px(if collapsed { 8.0 } else { 10.0 })
        .gap(1.0);

    // 第 1 组：发现与本地曲库
    if !collapsed {
        menu = menu.child(el().px(10.0).pt(3.0).pb(2.0).child(label(
            strings.group_discover,
            10.5,
            600.0,
            palette.subtle,
        )));
    }
    let discover_items: [(&'static str, &'static rune::Icon, &'static str, PageId); 6] = [
        ("nav-home", &icons::HOUSE, strings.nav_home, PageId::Home),
        (
            "nav-library",
            &icons::LIBRARY,
            strings.nav_library,
            PageId::Library,
        ),
        (
            "nav-artists",
            &icons::USERS,
            strings.nav_artists,
            PageId::Artists,
        ),
        (
            "nav-albums",
            &icons::DISC_3,
            strings.nav_albums,
            PageId::Albums,
        ),
        (
            "nav-folders",
            &icons::FOLDER,
            strings.nav_folders,
            PageId::Folders,
        ),
        (
            "nav-stats",
            &icons::BAR_CHART,
            strings.nav_stats,
            PageId::Stats,
        ),
    ];
    for (key, ic, title, target) in discover_items {
        menu = menu.child(
            sidebar_item(key, ic, title, page == target, collapsed, palette, None).on_press(
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.navigate(target);
                        s.fullscreen = false;
                        s.mobile_drawer_open = false;
                    }
                },
            ),
        );
    }

    menu = menu.child(
        el().w_full().px(6.0).py(4.0).child(
            el().w_full()
                .h(1.0)
                .fill(Color::srgb(palette.border_subtle)),
        ),
    );

    // 第 2 组：个人音乐
    if !collapsed {
        menu = menu.child(el().px(10.0).pt(1.0).pb(2.0).child(label(
            strings.group_personal,
            10.5,
            600.0,
            palette.subtle,
        )));
    }
    let liked_count = s.pages.total_liked_count();
    let liked_badge = if !collapsed && liked_count > 0 {
        Some(badge(
            &liked_count.to_string(),
            palette.accent_soft(0.14),
            palette.accent_fg,
            None,
        ))
    } else {
        None
    };
    menu = menu.child(
        sidebar_item(
            "nav-liked",
            &icons::HEART,
            strings.nav_liked,
            page == PageId::Liked,
            collapsed,
            palette,
            liked_badge,
        )
        .on_press(|state: &mut State| {
            if let Some(s) = state {
                s.pages.navigate(PageId::Liked);
                s.fullscreen = false;
                s.mobile_drawer_open = false;
            }
        }),
    );
    let personal_items: [(&'static str, &'static rune::Icon, &'static str, PageId); 6] = [
        (
            "nav-favorites",
            &icons::BOOKMARK,
            strings.nav_favorites,
            PageId::Favorites,
        ),
        (
            "nav-daily",
            &icons::CALENDAR,
            strings.nav_daily,
            PageId::Daily,
        ),
        ("nav-cloud", &icons::CLOUD, strings.nav_cloud, PageId::Cloud),
        (
            "nav-download",
            &icons::DOWNLOAD,
            strings.nav_download,
            PageId::Download,
        ),
        (
            "nav-streaming",
            &icons::RADIO,
            strings.nav_streaming,
            PageId::Streaming,
        ),
        (
            "nav-history",
            &icons::HISTORY,
            strings.nav_history,
            PageId::History,
        ),
    ];
    for (key, ic, title, target) in personal_items {
        let trailing = if target == PageId::Cloud && !collapsed && s.pages.cloud_count > 0 {
            Some(label(
                &s.pages.cloud_count.to_string(),
                11.0,
                500.0,
                palette.subtle,
            ))
        } else {
            None
        };
        menu = menu.child(
            sidebar_item(key, ic, title, page == target, collapsed, palette, trailing).on_press(
                move |state: &mut State| {
                    if let Some(s) = state {
                        s.pages.navigate(target);
                        s.fullscreen = false;
                        s.mobile_drawer_open = false;
                    }
                },
            ),
        );
    }

    // 第 3 组：我的歌单（含 + 新建按钮）
    if !collapsed {
        menu = menu
            .child(
                el().w_full().px(6.0).py(4.0).child(
                    el().w_full()
                        .h(1.0)
                        .fill(Color::srgb(palette.border_subtle)),
                ),
            )
            .child(
                row()
                    .w_full()
                    .px(10.0)
                    .pb(2.0)
                    .items_center()
                    .justify_between()
                    .child(label(strings.group_playlists, 10.5, 600.0, palette.subtle))
                    .child(
                        icon_btn(
                            "sidebar-create-playlist",
                            &icons::PLUS,
                            strings.tr("新建歌单", "Create playlist"),
                            22.0,
                            14.0,
                            palette.muted,
                            palette.hover_bg(),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.new_playlist_input.replace_text("");
                                s.modal_kind = Some(ModalKind::CreatePlaylist);
                            }
                        }),
                    ),
            );
        for pl in s.pages.playlists.iter().take(24) {
            let pl_id = pl.id.clone();
            let active = page == PageId::Collection
                && s.pages.selected_playlist.as_deref() == Some(pl.id.as_str());
            let count = if pl.is_online {
                pl.track_count
            } else {
                pl.track_ids.len()
            };
            menu = menu.child(
                sidebar_item(
                    format!("nav-pl-{}", pl.id),
                    &icons::LIST_MUSIC,
                    &pl.name,
                    active,
                    false,
                    palette,
                    Some(label(&count.to_string(), 11.0, 500.0, palette.subtle)),
                )
                .on_press(move |state: &mut State| {
                    if let Some(s) = state {
                        s.open_playlist(&pl_id);
                        s.mobile_drawer_open = false;
                    }
                }),
            );
        }
    }

    // 底部快捷区：设置 & 首启引导（完成或已登录时自动隐藏引导入口）。
    let show_onboarding = !s.onboarding_completed && !s.pages.is_logged_in();
    let mut footer = col()
        .w_full()
        .px(if collapsed { 8.0 } else { 10.0 })
        .py(6.0)
        .gap(1.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], Color::srgb(palette.border_subtle))
        .child(
            sidebar_item(
                "nav-settings",
                &icons::SETTINGS,
                strings.nav_settings,
                page == PageId::Settings,
                collapsed,
                palette,
                None,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.pages.navigate(PageId::Settings);
                    s.fullscreen = false;
                    s.mobile_drawer_open = false;
                }
            }),
        );
    if show_onboarding {
        footer = footer.child(
            sidebar_item(
                "nav-onboarding",
                &icons::SPARKLES,
                strings.nav_onboarding,
                page == PageId::Onboarding,
                collapsed,
                palette,
                None,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.pages.navigate(PageId::Onboarding);
                    s.fullscreen = false;
                    s.mobile_drawer_open = false;
                }
            }),
        );
    }

    let mut aside = col()
        .key("desktop-sidebar")
        .animated_width(width, motion::REFLOW)
        .hold_landing_width()
        .clip_x()
        .h(height)
        .fill(Color::srgb(palette.panel))
        .child(logo_area)
        .child(
            col()
                .key("sidebar-scroll")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .clip_y()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(20.0)
                .child(menu),
        )
        .child(footer);

    if s.layout_mode == LayoutMode::Floating {
        aside = aside
            .radius(14.0)
            .continuous_corners()
            .border(1.0, Color::srgb(palette.border_subtle))
            .shadow(
                8.0,
                24.0,
                Color::srgba_u8(0, 0, 0, if palette.is_dark { 70 } else { 20 }),
            );
    } else {
        aside = aside.border_sides([0.0, 1.0, 0.0, 0.0], Color::srgb(palette.border_subtle));
    }
    aside
}

pub fn top_header(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    avail_w: f32,
    layout: LayoutClass,
    chrome: rune::ChromeInsets,
) -> El {
    let mobile = layout.is_mobile();
    let avail_w = avail_w - chrome.trailing;
    let can_back = !s.pages.back_stack.is_empty();
    let can_fwd = !s.pages.forward_stack.is_empty();
    let show_forward = !mobile && avail_w >= 680.0;
    let show_account_name = !mobile && avail_w >= 760.0;
    let left_inset = if mobile { 12.0 + chrome.leading } else { 12.0 };
    let mobile_back_w = if mobile && can_back { 34.0 } else { 0.0 };
    let search_w = if mobile {
        (avail_w - left_inset - 12.0 - mobile_back_w - 82.0).clamp(112.0, 320.0)
    } else {
        (avail_w - 360.0).clamp(140.0, 290.0)
    };

    #[cfg(target_arch = "wasm32")]
    let search_w = (search_w - 86.0).max(76.0);
    let search_field = text_input(&s.search_input, TextStyle::new(13.0, 400.0))
        .key("header-search-input")
        .single_line()
        .h(34.0)
        .grow(1.0)
        .align_y(Align::Center)
        .color(Color::srgb(palette.text))
        .placeholder(
            if search_w < 240.0 {
                strings.nav_search
            } else {
                strings.search_placeholder
            },
            Color::srgb(palette.subtle),
        )
        .on_edit(|state: &mut State| {
            // on_edit 需要返回 &mut TextEdit，安全访问 Session。
            &mut state.as_mut().expect("session ready").search_input
        })
        .on_input_change(|state: &mut State, _| {
            if let Some(s) = state {
                s.pages.search_query = s.search_input.text.to_string();
                if !s.pages.search_query.trim().is_empty() && s.pages.page != PageId::Search {
                    s.pages.navigate(PageId::Search);
                }
            }
        })
        .on_submit(|state: &mut State, _| {
            if let Some(s) = state {
                let q = s.search_input.text.trim().to_string();
                s.pages.search_query = q.clone();
                if !q.is_empty() {
                    s.pages.search_history.retain(|h| h != &q);
                    s.pages.search_history.insert(0, q);
                    s.pages.search_history.truncate(8);
                }
                s.pages.navigate(PageId::Search);
            }
        });

    let mut search_box = row()
        .w(search_w)
        .h(34.0)
        .px(if mobile { 10.0 } else { 12.0 })
        .gap(6.0)
        .radius(17.0)
        .items_center()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .child(icon_el(&icons::SEARCH, 15.0, palette.subtle))
        .child(search_field);

    if !s.search_input.text.is_empty() {
        search_box = search_box.child(
            icon_btn(
                "clear-header-search",
                &icons::CLOSE,
                strings.tr("清空搜索", "Clear search"),
                22.0,
                13.0,
                palette.muted,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.search_input.replace_text("");
                    s.pages.search_query.clear();
                }
            }),
        );
    }

    let mut left_group = row().gap(if mobile { 4.0 } else { 8.0 }).items_center();
    if !mobile || can_back {
        left_group = left_group.child(
            icon_btn(
                "nav-back",
                &icons::CHEVRON_LEFT,
                strings.tr("后退", "Back"),
                if mobile { 30.0 } else { 32.0 },
                16.0,
                if can_back {
                    palette.text
                } else {
                    palette.subtle
                },
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.pages.go_back();
                }
            }),
        );
    }
    if show_forward {
        left_group = left_group.child(
            icon_btn(
                "nav-forward",
                &icons::CHEVRON_RIGHT,
                strings.tr("前进", "Forward"),
                32.0,
                16.0,
                if can_fwd {
                    palette.text
                } else {
                    palette.subtle
                },
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.pages.go_forward();
                }
            }),
        );
    }
    left_group = left_group.child(search_box);

    let mut right_group = row().gap(if mobile { 4.0 } else { 6.0 }).items_center();
    #[cfg(all(target_arch = "wasm32", feature = "legacy-vue"))]
    {
        right_group = right_group.child(pill_btn(
            "return-vue",
            None,
            if strings.zh {
                "返回 Vue 版"
            } else {
                "Vue version"
            },
            30.0,
            9.0,
            PillStyle {
                bg: Color::srgb(palette.surface_alt),
                fg: palette.accent_fg,
                border: None,
            },
            |_: &mut State| crate::web::return_to_vue(),
        ));
    }
    let (theme_key, theme_icon) = match s.theme {
        ThemeMode::System => ("theme-ic-system", &icons::MONITOR),
        ThemeMode::Light => ("theme-ic-sun", &icons::SUN),
        ThemeMode::Dark => ("theme-ic-moon", &icons::MOON),
    };
    right_group = right_group
        .child(
            icon_button_base("header-theme", s.theme.toggle_hint(strings.zh))
                .size(32.0, 32.0)
                .radius(16.0)
                .center()
                .hover_fill(palette.hover_bg())
                .press_scale(0.92)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(swap_icon(theme_key, theme_icon, 16.0, palette.muted, false))
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.theme = s.theme.next();
                    }
                }),
        )
        .child(if let Some(profile) = s.pages.user_profile() {
            let avatar_img = s.image_for(profile.avatar_url.as_deref(), 48.0);
            if show_account_name {
                row()
                    .key("header-account")
                    .role("button")
                    .label(profile.nickname.clone())
                    .focusable(true)
                    .h(32.0)
                    .pl(4.0)
                    .pr(10.0)
                    .gap(7.0)
                    .radius(16.0)
                    .items_center()
                    .press_scale(0.96)
                    .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                    .fill(Color::srgb(palette.surface))
                    .border(1.0, Color::srgb(palette.border_subtle))
                    .hover_fill(Color::srgb(palette.surface_alt))
                    .child(cover_art(
                        24.0,
                        12.0,
                        avatar_img.as_ref(),
                        palette.accent_fg,
                        true,
                    ))
                    .child(
                        label(&profile.nickname, 12.0, 550.0, palette.text)
                            .max_w(160.0)
                            .max_lines(1),
                    )
                    .child(if s.pages.is_syncing {
                        el().key("header-sync-spin")
                            .size(14.0, 14.0)
                            .center()
                            .looping(LoopSpec::rotation(1.1).essential(true))
                            .child(icon_el(&icons::REFRESH, 12.0, palette.accent_fg))
                    } else {
                        el()
                    })
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.modal_kind = Some(ModalKind::Login);
                        }
                    })
            } else {
                el().key("header-account")
                    .role("button")
                    .label(profile.nickname.clone())
                    .focusable(true)
                    .size(32.0, 32.0)
                    .radius(16.0)
                    .center()
                    .press_scale(0.94)
                    .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                    .child(cover_art(
                        26.0,
                        13.0,
                        avatar_img.as_ref(),
                        palette.accent_fg,
                        true,
                    ))
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.modal_kind = Some(ModalKind::Login);
                        }
                    })
            }
        } else {
            icon_btn(
                "header-account",
                &icons::USER,
                strings.tr("账户", "Account"),
                32.0,
                16.0,
                palette.muted,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = Some(ModalKind::Login);
                }
            })
        });

    row()
        .w_full()
        .h(if mobile { MOBILE_HEADER_H } else { HEADER_H })
        .pl(left_inset)
        .pr(chrome.trailing + 12.0)
        .gap(if mobile { 6.0 } else { 10.0 })
        .items_center()
        .justify_between()
        .window_drag()
        .child(left_group)
        .child(right_group)
}

fn dock_card(key: &'static str, width: f32, height: f32, palette: Palette) -> El {
    // 底部悬浮栏采用全圆角胶囊，去掉 continuous_corners 以与内部圆形按钮和选中胶囊保持同心。
    col()
        .key(key)
        .size(width, height)
        .radius(height * 0.5)
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle))
        .shadow(
            6.0,
            18.0,
            Color::srgba_u8(0, 0, 0, if palette.is_dark { 96 } else { 26 }),
        )
}

/// 移动端底部四栏导航，点击「更多」唤起完整侧滑菜单。
pub fn mobile_tab_bar(s: &Session, strings: &Strings, palette: Palette, width: f32) -> El {
    let selected = match s.pages.page {
        _ if s.mobile_drawer_open => 3,
        PageId::Home => 0,
        PageId::Liked => 1,
        PageId::Library | PageId::Artists | PageId::Albums | PageId::Folders => 2,
        _ => 3,
    };
    let items = [
        (
            "tab-home",
            &icons::HOUSE,
            &icons::HOUSE_FILLED,
            strings.nav_home,
            Some(PageId::Home),
        ),
        (
            "tab-liked",
            &icons::HEART,
            &icons::HEART_FILLED,
            strings.tr("喜欢", "Liked"),
            Some(PageId::Liked),
        ),
        (
            "tab-library",
            &icons::LIBRARY,
            &icons::LIBRARY_FILLED,
            strings.tr("曲库", "Library"),
            Some(PageId::Library),
        ),
        (
            "tab-more",
            &icons::MENU,
            &icons::MENU_FILLED,
            strings.tr("更多", "More"),
            None,
        ),
    ];
    let tab_inset = 5.0;
    let tab_w = ((width - 2.0 * tab_inset) / items.len() as f32).max(1.0);
    let mut tabs = row().px(tab_inset);
    for (index, (key, ic, ic_active, title, page)) in items.into_iter().enumerate() {
        let active = selected == index;
        let fg = if active {
            palette.accent_fg
        } else {
            palette.muted
        };
        tabs = tabs.child(
            col()
                .key(key)
                .role("tab")
                .checked(active)
                .label(title)
                .focusable(true)
                .size(tab_w, MOBILE_TAB_BAR_H)
                .gap(3.0)
                .items_center()
                .justify_center()
                .press_scale(0.94)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(swap_icon(
                    if active {
                        format!("{key}-on")
                    } else {
                        format!("{key}-off")
                    },
                    if active { ic_active } else { ic },
                    20.0,
                    fg,
                    false,
                ))
                .child(label(title, 10.5, if active { 650.0 } else { 500.0 }, fg))
                .on_press(move |state: &mut State| {
                    let Some(s) = state else { return };
                    if let Some(page) = page {
                        s.pages.navigate(page);
                        s.fullscreen = false;
                        s.mobile_drawer_open = false;
                    } else {
                        s.mobile_drawer_open = !s.mobile_drawer_open;
                    }
                }),
        );
    }

    let pill_h = MOBILE_TAB_BAR_H - 2.0 * tab_inset;
    dock_card("mobile-tab-bar", width, MOBILE_TAB_BAR_H, palette)
        .child(
            el().key("mobile-tab-pill")
                .absolute(tab_inset, tab_inset)
                .offset(selected as f32 * tab_w, 0.0)
                .offset_motion(motion::SNAP)
                .size(tab_w, pill_h)
                .radius(pill_h * 0.5)
                .fill(palette.active_tint_bg()),
        )
        .child(tabs)
}

// 所有布局都按实际轨道宽度换算预览和提交位置，切换布局时保持已播放比例。
fn timeline(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    width: f32,
    height: f32,
    track: f32,
) -> El {
    let previous = s.bar_width.replace(width);
    if previous > 0.0 && previous != width {
        s.progress.set(s.progress.get() * width / previous);
    }
    seek_bar(
        width,
        height,
        track,
        &s.progress,
        strings.timeline_label,
        palette,
        move |state: &mut State, x, phase, cancelled| {
            let Some(s) = state else { return };
            let ms = ((x / width).clamp(0.0, 1.0) * s.audio.duration_ms as f32).round() as u64;
            if phase == Phase::Up || cancelled {
                s.preview = None;
                if !cancelled {
                    s.audio.seek(ms);
                }
            } else {
                s.preview = Some(ms);
            }
        },
    )
}

fn bar_lyric(s: &Session) -> Option<String> {
    if !s.bar_lyrics || s.audio.state != PlayerState::Playing {
        return None;
    }
    s.lines
        .get(s.line?)
        .map(lyrics::Line::text)
        .filter(|text| !text.is_empty())
}

/// 移动端悬浮迷你播放条（对齐旧版 `PlayerBar.vue` `isMobile` 布局：顶部细进度条 + 封面/歌名 + 喜欢/播放/下一曲/队列）。
pub fn mobile_player_bar(s: &Session, strings: &Strings, palette: Palette, width: f32) -> El {
    // 大圆角胶囊顶边直线段位于 [r, width - r]（r = height / 2），进度条收进直线段避免溢出圆弧。
    let cap_r = MOBILE_PLAYER_BAR_H * 0.5;
    let progress_w = (width - MOBILE_PLAYER_BAR_H).max(1.0);
    let progress_el = timeline(s, strings, palette, progress_w, 10.0, 3.0);

    let title = &s.playback_title(strings);
    let playing = s.audio.state == PlayerState::Playing;
    let lyric = bar_lyric(s);
    let artist = lyric.as_deref().unwrap_or_else(|| s.current_artist());
    let is_liked = s.current_track_liked();

    dock_card("mobile-player-bar", width, MOBILE_PLAYER_BAR_H, palette)
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pl(11.0)
                .pr(14.0)
                .gap(8.0)
                .items_center()
                .justify_between()
                .child(
                    row()
                        .key("mobile-bar-open-full")
                        .role("button")
                        .label(strings.fullscreen_enter)
                        .help(strings.fullscreen_enter)
                        .focusable(true)
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(10.0)
                        .items_center()
                        .child(cover_art(
                            38.0,
                            19.0,
                            s.current_cover().as_ref(),
                            palette.accent_fg,
                            false,
                        ))
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(1.0)
                                .child(label(title, 13.0, 600.0, palette.text).max_lines(1))
                                .child(label(artist, 11.0, 400.0, palette.muted).max_lines(1)),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.fullscreen = true;
                                s.mobile_drawer_open = false;
                            }
                        }),
                )
                .child(
                    row()
                        .gap(2.0)
                        .items_center()
                        .child(
                            icon_button_base("bar-like", like_action(strings.zh, is_liked))
                                .size(32.0, 32.0)
                                .radius(16.0)
                                .center()
                                .press_scale(0.88)
                                .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                                .child(swap_icon(
                                    if is_liked {
                                        "mob-like-on"
                                    } else {
                                        "mob-like-off"
                                    },
                                    if is_liked {
                                        &icons::HEART_FILLED
                                    } else {
                                        &icons::HEART
                                    },
                                    16.0,
                                    if is_liked {
                                        palette.accent_fg
                                    } else {
                                        palette.muted
                                    },
                                    is_liked,
                                ))
                                .on_press(|state: &mut State| {
                                    if let Some(s) = state {
                                        s.toggle_current_like();
                                    }
                                }),
                        )
                        .child(
                            icon_button_base(
                                "play",
                                if playing { strings.pause } else { strings.play },
                            )
                            .size(36.0, 36.0)
                            .radius(18.0)
                            .center()
                            .fill(Color::srgb(palette.accent))
                            .press_scale(0.92)
                            .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                            .child(swap_icon(
                                if playing {
                                    "mob-ic-pause"
                                } else {
                                    "mob-ic-play"
                                },
                                if playing {
                                    &icons::PAUSE_FILLED
                                } else {
                                    &icons::PLAY_FILLED
                                },
                                16.0,
                                palette.accent_ink,
                                false,
                            ))
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.press();
                                }
                            }),
                        )
                        .child(
                            icon_btn(
                                "bar-next",
                                &icons::SKIP_FORWARD,
                                strings.tr("下一曲", "Next track"),
                                32.0,
                                16.0,
                                palette.text,
                                palette.hover_bg(),
                            )
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.next_track();
                                }
                            }),
                        )
                        .child(
                            icon_btn(
                                "bar-queue-toggle",
                                if s.queue_open {
                                    &icons::LIST_MUSIC_FILLED
                                } else {
                                    &icons::LIST_MUSIC
                                },
                                strings.nav_queue,
                                32.0,
                                16.0,
                                if s.queue_open {
                                    palette.accent_fg
                                } else {
                                    palette.muted
                                },
                                palette.hover_bg(),
                            )
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.queue_open = !s.queue_open;
                                    s.mobile_drawer_open = false;
                                }
                            }),
                        ),
                ),
        )
        .child(el().absolute(cap_r, -2.5).child(progress_el))
}

/// 底部播放条（完整支持 default / sidebar-full / floating 三种布局）。
pub fn player_bar(s: &Session, strings: &Strings, palette: Palette, available_w: f32) -> El {
    let floating = s.layout_mode == LayoutMode::Floating;
    let bar_w = if floating {
        (available_w - 40.0).clamp(320.0, 920.0)
    } else {
        available_w
    };
    let title = &s.playback_title(strings);
    let artist = s.current_artist();
    let is_liked = s.current_track_liked();
    let playing = s.audio.state == PlayerState::Playing;
    let current_lyric = bar_lyric(s);
    let subline = current_lyric.as_deref().unwrap_or(artist);

    let progress_w = if floating {
        (bar_w - 64.0).max(120.0)
    } else {
        bar_w
    };
    let progress_el = timeline(
        s,
        strings,
        palette,
        progress_w,
        12.0,
        if floating { 3.0 } else { 2.0 },
    );

    // 左侧：封面 + 歌名/歌词 + 红心 + 加入歌单（窄桌面收敛辅助按钮防挤压）
    let show_add_pl = bar_w >= 760.0;
    let show_eq = bar_w >= 780.0;
    let show_time = bar_w >= 700.0;
    let show_speed = bar_w >= 860.0;
    let show_vol_slider = bar_w >= 920.0;
    let side_budget = ((bar_w - if show_eq { 300.0 } else { 252.0 }) * 0.48).clamp(132.0, 320.0);
    let left_w = side_budget;
    let mut left = row()
        .key("bar-left")
        .w(left_w)
        .gap(10.0)
        .items_center()
        .child(
            icon_button_base("bar-open-full", strings.fullscreen_enter)
                .size(46.0, 46.0)
                .radius(8.0)
                .hover_group()
                .hover_scale(1.04)
                .press_scale(0.95)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(cover_art(
                    46.0,
                    8.0,
                    s.current_cover().as_ref(),
                    palette.accent_fg,
                    false,
                ))
                .child(
                    el().key("bar-cover-hint")
                        .absolute(0.0, 0.0)
                        .size(46.0, 46.0)
                        .radius(8.0)
                        .continuous_corners()
                        .center()
                        .fill(alpha(0, 0.58))
                        .group_opacity(0.0, 1.0)
                        .child(icon_el(&icons::MAXIMIZE, 21.0, 0xffffff)),
                )
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.fullscreen = true;
                    }
                }),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(label(title, 13.5, 600.0, palette.text).max_lines(1))
                .child(label(subline, 11.5, 400.0, palette.muted).max_lines(1)),
        )
        .child(
            icon_button_base("bar-like", like_action(strings.zh, is_liked))
                .size(30.0, 30.0)
                .radius(15.0)
                .center()
                .hover_fill(palette.hover_bg())
                .press_scale(0.88)
                .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                .child(swap_icon(
                    if is_liked {
                        "bar-like-on"
                    } else {
                        "bar-like-off"
                    },
                    if is_liked {
                        &icons::HEART_FILLED
                    } else {
                        &icons::HEART
                    },
                    16.0,
                    if is_liked {
                        palette.accent_fg
                    } else {
                        palette.muted
                    },
                    is_liked,
                ))
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.toggle_current_like();
                    }
                }),
        );
    if show_add_pl {
        left = left.child(
            icon_btn(
                "bar-add-pl",
                &icons::PLUS,
                strings.tr("加入歌单", "Add to playlist"),
                28.0,
                15.0,
                palette.muted,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    let id = s.current_track_id().to_string();
                    s.modal_kind = Some(ModalKind::AddToPlaylist { track_id: id });
                }
            }),
        );
    }

    // 中间：5 键播放控制
    let repeat = s.hub.queue.repeat_one;
    let (mode_icon, mode_label) = if repeat {
        (&icons::REPEAT_1, strings.tr("单曲循环", "Repeat one"))
    } else {
        (&icons::REPEAT, strings.tr("列表循环", "Repeat all"))
    };
    let center = row()
        .key("bar-center")
        .gap(12.0)
        .items_center()
        .justify_center()
        .child(
            icon_button_base("bar-mode", mode_label)
                .size(36.0, 36.0)
                .radius(18.0)
                .center()
                .hover_fill(palette.hover_bg())
                .press_scale(0.90)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(swap_icon(
                    format!("bar-mode-{repeat}"),
                    mode_icon,
                    16.5,
                    if !repeat {
                        palette.muted
                    } else {
                        palette.accent_fg
                    },
                    false,
                ))
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.toggle_repeat();
                    }
                }),
        )
        .child(
            icon_btn(
                "bar-prev",
                &icons::SKIP_BACK,
                strings.tr("上一曲", "Previous track"),
                38.0,
                19.5,
                palette.text,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.prev_track();
                }
            }),
        )
        .child(play_pause_button(
            "play",
            if playing { strings.pause } else { strings.play },
            PlayButtonStyle {
                size: 46.0,
                icon_size: 20.0,
                bg: palette.accent,
                fg: palette.accent_ink,
                shadow: (
                    2.0,
                    10.0,
                    Color::srgba_u8(0, 0, 0, if palette.is_dark { 64 } else { 24 }),
                ),
            },
            s.play_morph,
            |state: &mut State| {
                if let Some(s) = state {
                    s.press();
                }
            },
        ))
        .child(
            icon_btn(
                "bar-next",
                &icons::SKIP_FORWARD,
                strings.tr("下一曲", "Next track"),
                38.0,
                19.5,
                palette.text,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.next_track();
                }
            }),
        )
        .child(
            icon_btn(
                "bar-shuffle",
                &icons::SHUFFLE,
                strings.tr("随机播放", "Shuffle"),
                36.0,
                16.5,
                if s.hub.queue.is_shuffled() {
                    palette.accent_fg
                } else {
                    palette.muted
                },
                palette.hover_bg(),
            )
            .help(strings.tr("随机播放", "Shuffle"))
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.toggle_shuffle();
                }
            }),
        )
        .child(if show_eq {
            icon_btn(
                "bar-eq",
                &icons::SLIDERS,
                strings.tr("均衡器", "Equalizer"),
                36.0,
                16.5,
                if s.eq_enabled {
                    palette.accent_fg
                } else {
                    palette.muted
                },
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.modal_kind = Some(ModalKind::Equalizer);
                }
            })
        } else {
            el()
        });

    // 右侧：时间戳 + 倍速 + 音量 + 队列抽屉
    let right_w = side_budget;
    let dur_s = s.audio.duration_ms / 1000;
    let time_str = if s.show_remaining {
        format!(
            "-{} / {}",
            timestamp(dur_s.saturating_sub(s.second)),
            timestamp(dur_s)
        )
    } else {
        format!("{} / {}", timestamp(s.second), timestamp(dur_s))
    };
    let vol_icon = if s.muted || s.volume <= 0.001 {
        &icons::VOLUME_X
    } else if s.volume < 0.5 {
        &icons::VOLUME_1
    } else {
        &icons::VOLUME_2
    };
    let mut right = row()
        .key("bar-right")
        .w(right_w)
        .gap(6.0)
        .items_center()
        .justify_end();
    if show_time {
        right = right.child(
            icon_button_base(
                "bar-time-toggle",
                if s.show_remaining {
                    strings.tr("显示已播时间", "Show elapsed time")
                } else {
                    strings.tr("显示剩余时间", "Show remaining time")
                },
            )
            .px(6.0)
            .py(4.0)
            .radius(6.0)
            .hover_fill(palette.hover_bg())
            .child(tabular_label(&time_str, 11.5, 500.0, palette.muted))
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.show_remaining = !s.show_remaining;
                }
            }),
        );
    }
    right = right
        .child(if show_speed {
            icon_button_base("bar-speed", strings.tr("播放速度", "Playback speed"))
                .child(badge(
                    &format!("{:.2}x", s.playback_rate),
                    if (s.playback_rate - 1.0).abs() > 0.01 {
                        palette.accent_soft(0.16)
                    } else {
                        Color::srgb(palette.surface_alt)
                    },
                    if (s.playback_rate - 1.0).abs() > 0.01 {
                        palette.accent_fg
                    } else {
                        palette.muted
                    },
                    None,
                ))
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.modal_kind = Some(ModalKind::Speed);
                    }
                })
        } else {
            el()
        })
        .child(
            icon_button_base(
                "bar-mute",
                if s.muted {
                    strings.tr("取消静音", "Unmute")
                } else {
                    strings.tr("静音", "Mute")
                },
            )
            .size(28.0, 28.0)
            .radius(14.0)
            .center()
            .hover_fill(palette.hover_bg())
            .press_scale(0.90)
            .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
            .child(swap_icon(
                if s.muted || s.volume <= 0.001 {
                    "vol-ic-x"
                } else if s.volume < 0.5 {
                    "vol-ic-1"
                } else {
                    "vol-ic-2"
                },
                vol_icon,
                15.0,
                palette.muted,
                false,
            ))
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.toggle_mute();
                }
            }),
        )
        .child(if show_vol_slider {
            volume_bar(
                74.0,
                if s.muted { 0.0 } else { s.volume },
                strings.tr("音量", "Volume"),
                palette,
                |state: &mut State, v| {
                    if let Some(s) = state {
                        s.set_volume(v);
                    }
                },
            )
        } else {
            el()
        })
        .child(
            icon_btn(
                "bar-queue-toggle",
                &icons::LIST_MUSIC,
                strings.nav_queue,
                32.0,
                16.0,
                if s.queue_open {
                    palette.accent_fg
                } else {
                    palette.muted
                },
                if s.queue_open {
                    palette.accent_soft(0.14)
                } else {
                    palette.hover_bg()
                },
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.queue_open = !s.queue_open;
                }
            }),
        );

    let inner = row()
        .w_full()
        .h(PLAYER_BAR_H - if floating { 14.0 } else { 8.0 })
        .px(16.0)
        .items_center()
        .justify_between()
        .child(left)
        .child(center)
        .child(right);

    if floating {
        col()
            .key("player-bar-floating")
            .w(bar_w)
            .radius(24.0)
            .continuous_corners()
            .clip_rounded(24.0)
            .fill(alpha(palette.panel, 0.94))
            .border(1.0, Color::srgb(palette.border))
            .shadow(
                14.0,
                34.0,
                Color::srgba_u8(0, 0, 0, if palette.is_dark { 100 } else { 32 }),
            )
            .child(inner)
            .child(row().w_full().justify_center().pb(4.0).child(progress_el))
    } else {
        col()
            .key("player-bar-docked")
            .w(bar_w)
            .h(PLAYER_BAR_H)
            .fill(Color::srgb(palette.panel))
            .child(
                el().key("bar-progress-wrap")
                    .w_full()
                    .mt(-5.0)
                    .child(progress_el),
            )
            .child(inner.key("bar-inner"))
    }
}

/// 右侧可展开播放队列抽屉。
pub fn queue_drawer(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    height: f32,
    drawer_w: f32,
    caption_w: f32,
) -> El {
    let mut list = col().w_full().px(10.0).py(8.0).gap(4.0);
    if s.hub.queue.is_empty() {
        list = list.child(el().py(40.0).center().child(label(
            strings.empty_queue,
            13.0,
            400.0,
            palette.muted,
        )));
    } else {
        list = list.child(
            col()
                .w_full()
                .gap(4.0)
                .growth(rune::GrowthSpec::default())
                .virtual_rows(
                    s.hub.queue.len(),
                    56.0,
                    |_: &State, idx| format!("drawer-q-{idx}").into(),
                    move |state: &State, idx| {
                        let s = state.as_ref().unwrap();
                        let item = s.hub.queue.get(idx).unwrap();
                        let active = s.hub.queue.current_index() == Some(idx);
                        let title = &item.title;
                        let artist = &item.artist;
                        crate::views_pages::visible_cover(
                            s,
                            format!("drawer-q-{idx}"),
                            item.cover_url.as_deref(),
                            36.0,
                            |_, image| {
                                row()
                                    .key(format!("drawer-q-{idx}"))
                                    .role("button")
                                    .label(title.to_owned())
                                    .focusable(true)
                                    .w_full()
                                    .h(56.0)
                                    .px(10.0)
                                    .gap(10.0)
                                    .radius(10.0)
                                    .continuous_corners()
                                    .items_center()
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
                                    .child(if active {
                                        el().absolute(0.0, 14.0)
                                            .size(3.0, 28.0)
                                            .radius(1.5)
                                            .fill(Color::srgb(palette.accent_fg))
                                    } else {
                                        el()
                                    })
                                    .child(cover_art(36.0, 7.0, image, palette.accent_fg, false))
                                    .child(
                                        col()
                                            .grow(1.0)
                                            .min_w(0.0)
                                            .gap(2.0)
                                            .child(
                                                label(
                                                    title,
                                                    13.0,
                                                    if active { 600.0 } else { 500.0 },
                                                    if active {
                                                        palette.accent_fg
                                                    } else {
                                                        palette.text
                                                    },
                                                )
                                                .max_lines(1),
                                            )
                                            .child(
                                                label(artist, 11.5, 400.0, palette.muted)
                                                    .max_lines(1),
                                            ),
                                    )
                                    .on_press(move |state: &mut State| {
                                        if let Some(s) = state {
                                            s.select_position(idx);
                                        }
                                    })
                            },
                        )
                    },
                ),
        );
    }

    col()
        .w(drawer_w)
        .h(height)
        .fill(Color::srgb(palette.panel))
        .border_sides([0.0, 0.0, 0.0, 1.0], Color::srgb(palette.border_subtle))
        .shadow(
            -8.0,
            24.0,
            Color::srgba_u8(0, 0, 0, if palette.is_dark { 65 } else { 20 }),
        )
        .child(
            row()
                .w_full()
                .h(52.0)
                .pl(16.0)
                .pr(16.0 + caption_w)
                .items_center()
                .justify_between()
                .border_sides([0.0, 0.0, 1.0, 0.0], Color::srgb(palette.border_subtle))
                .child(
                    row()
                        .gap(8.0)
                        .min_w(0.0)
                        .items_center()
                        .child(label(strings.nav_queue, 15.0, 600.0, palette.text))
                        .child(if drawer_w - caption_w >= 190.0 {
                            badge(
                                &s.hub.queue.len().to_string(),
                                Color::srgb(palette.surface_alt),
                                palette.muted,
                                None,
                            )
                        } else {
                            el()
                        }),
                )
                .child(
                    icon_btn(
                        "close-queue-drawer",
                        &icons::CLOSE,
                        strings.tr("关闭队列", "Close queue"),
                        28.0,
                        15.0,
                        palette.muted,
                        palette.hover_bg(),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.queue_open = false;
                        }
                    }),
                ),
        )
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(20.0)
                .child(list),
        )
}

fn comments_panel(
    s: &Session,
    panel: &crate::CommentPanel,
    strings: &Strings,
    palette: Palette,
    w: f32,
    h: f32,
) -> El {
    let mut list = col().w_full().px(16.0).py(16.0).gap(16.0);
    let muted = 0xbebec9;
    let title = strings.tr("评论", "Comments");
    let hint = |msg: &str| label(msg, 13.0, 450.0, muted).w_full().wrap();
    if s.active_online_track.is_none() {
        list = list.child(
            hint(strings.tr(
                "本地歌曲暂无在线评论",
                "Comments are only available for online tracks.",
            ))
            .key("comments-local"),
        );
    } else if let Some(page) = &panel.page {
        for (key, name, items) in [
            ("hot", strings.tr("精彩评论", "Popular"), &page.hot),
            ("latest", strings.tr("最新评论", "Latest"), &page.latest),
        ] {
            if items.is_empty() {
                continue;
            }
            list = list.child(label(name, 14.0, 650.0, 0xffffff).key(format!("comments-{key}")));
            for c in items {
                let author = if c.author.is_empty() {
                    strings.tr("匿名听众", "Anonymous")
                } else {
                    &c.author
                };
                let date = c
                    .time_ms
                    .and_then(chrono::DateTime::from_timestamp_millis)
                    .and_then(|t| t.checked_add_signed(chrono::Duration::hours(8)))
                    .map(|t| t.format("%Y-%m-%d").to_string())
                    .unwrap_or_default();
                let avatar = crate::views_pages::visible_cover(
                    s,
                    format!("comment-avatar-{key}-{}", c.id),
                    c.avatar.as_deref(),
                    32.0,
                    |key, img| cover_art(32.0, 16.0, img, palette.accent_fg, true).key(key),
                );
                list = list.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .key(format!("comment-{key}-{}", c.id))
                        .child(avatar)
                        .child(
                            col()
                                .w(w - 74.0)
                                .gap(5.0)
                                .child(
                                    row()
                                        .w_full()
                                        .items_center()
                                        .gap(8.0)
                                        .child(
                                            label(author, 13.0, 600.0, 0xf6f6fc)
                                                .min_w(0.0)
                                                .grow(1.0)
                                                .max_lines(1),
                                        )
                                        .child(label(&date, 11.0, 400.0, muted)),
                                )
                                .child(label(&c.content, 14.0, 400.0, 0xf4f4f6).w_full().wrap())
                                .child(label(
                                    &format!("{} {}", strings.tr("赞", "Likes"), c.likes),
                                    11.5,
                                    500.0,
                                    muted,
                                )),
                        ),
                );
            }
        }
        if page.hot.is_empty() && page.latest.is_empty() && page.next_offset.is_none() {
            list =
                list.child(hint(strings.tr("还没有评论", "No comments yet")).key("comments-empty"));
        }
    }
    if panel.pending.is_some() {
        list = list
            .child(hint(strings.tr("正在加载评论…", "Loading comments…")).key("comments-loading"));
    } else if panel.failed || panel.page.as_ref().is_some_and(|p| p.next_offset.is_some()) {
        if panel.failed {
            list = list.child(hint(strings.tr(
                "评论加载失败，请检查网络",
                "Could not load comments. Check your connection.",
            )));
        }
        list = list.child(pill_btn(
            "comments-more",
            None,
            if panel.failed {
                strings.tr("重试", "Retry")
            } else {
                strings.tr("加载更多", "Load more")
            },
            34.0,
            16.0,
            PillStyle {
                bg: Color::srgba_u8(255, 255, 255, 28),
                fg: 0xffffff,
                border: None,
            },
            |state: &mut State| {
                if let Some(s) = state {
                    s.load_comments();
                }
            },
        ));
    }
    let heading = panel
        .page
        .as_ref()
        .and_then(|p| p.total)
        .map_or_else(|| title.to_owned(), |n| format!("{title} · {n}"));
    col()
        .key("comments-panel")
        .w(w)
        .h(h)
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(Color::srgba_u8(0, 0, 0, 105))
        .child(
            row()
                .w_full()
                .px(16.0)
                .h(46.0)
                .justify_between()
                .items_center()
                .child(label(&heading, 16.0, 650.0, 0xffffff))
                .child(
                    icon_btn(
                        "comments-close",
                        &icons::CLOSE,
                        strings.close,
                        28.0,
                        16.0,
                        muted,
                        palette.hover_bg(),
                    )
                    .on_press(|state: &mut State| {
                        if let Some(s) = state {
                            s.close_comments();
                        }
                    }),
                ),
        )
        .child(
            col()
                .key(format!("comments-scroll-{}", s.current_track_id()))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(10.0)
                .child(list),
        )
}

fn full_player_backdrop(
    s: &Session,
    w: f32,
    h: f32,
    bg_base: u32,
    bg_glow: u32,
    playing: bool,
    portrait: bool,
) -> El {
    let mut layer = el()
        .key("full-backdrop")
        .absolute(0.0, 0.0)
        .size(w, h)
        .clip_rounded(0.0);
    if let Some(backdrop) = &s.cover_backdrop {
        let zoom = if playing && s.motion_enabled {
            1.18
        } else {
            1.12
        };
        let glow_center = if portrait { [0.5, 0.30] } else { [0.28, 0.38] };
        layer = layer
            .child(
                el().key("full-backdrop-img")
                    .absolute(0.0, 0.0)
                    .size(w, h)
                    .scale(zoom)
                    .scale_motion(Curve::tween(0.9, Easing::EASE_OUT))
                    .pixels_fit(backdrop.pixels(), rune::SurfaceFit::Fill),
            )
            .child(
                el().absolute(0.0, 0.0)
                    .size(w, h)
                    .fill(Color::srgba_u8(8, 10, 14, 92))
                    .radial_gradient(
                        glow_center,
                        w.max(h) * 0.78,
                        [
                            (0.0, Color::srgba_u8(8, 10, 14, 18)),
                            (0.58, Color::srgba_u8(8, 10, 14, 86)),
                            (1.0, Color::srgba_u8(6, 7, 11, 152)),
                        ],
                    ),
            );
    } else {
        let center = if portrait { [0.5, 0.28] } else { [0.28, 0.36] };
        layer = layer.fill(Color::srgb(bg_base)).radial_gradient(
            center,
            w.max(300.0) * if portrait { 1.0 } else { 0.68 },
            [
                (0.0, Color::srgb(bg_glow)),
                (0.55, alpha(bg_base, 0.35)),
                (1.0, alpha(0x09090d, 0.90)),
            ],
        );
    }
    layer
}

/// 沉浸式全屏播放页（宽屏双栏 / 移动端与窄屏竖版单栏封面↔歌词切换）。
pub fn full_player(
    s: &Session,
    strings: &Strings,
    palette: Palette,
    w: f32,
    h: f32,
    safe: [f32; 4],
    chrome: rune::ChromeInsets,
) -> El {
    let [safe_top, safe_right, safe_bottom, safe_left] = safe;
    let playing = s.audio.state == PlayerState::Playing;
    let title = s.current_title();
    let artist = s.current_artist();
    let album = s.current_album();
    let is_liked = s.current_track_liked();
    let (bg_base, bg_glow, cover_fg) =
        crate::color::player_colors(s.cover_palette, s.elapsed_ms, s.motion_enabled);
    // 沉浸页始终使用深色背景，队列也需要对应的文字和选中态。
    let palette = Palette::for_mode(crate::ui::ThemeMode::Dark, true, Some(palette.accent));
    let portrait = w - safe_left - safe_right < 820.0 || h - safe_top - safe_bottom < 500.0;

    // 移动端 / 窄屏竖版沉浸播放器（对齐旧版 `FullPlayer/index.vue` 单列视图）。
    let comments_title = strings.tr("评论", "Comments");
    let toggle_comments = |state: &mut State| {
        if let Some(s) = state {
            s.toggle_comments();
        }
    };
    if portrait {
        let usable_w = (w - safe_left - safe_right).max(260.0);
        let usable_h = (h - safe_top - safe_bottom).max(1.0);
        let cover_side = (usable_w - 64.0)
            .min(usable_h * 0.38)
            .min(usable_h - 310.0)
            .clamp(44.0, 300.0);
        let bar_w = (usable_w - 40.0).max(220.0);
        let dur_s = s.audio.duration_ms / 1000;

        let showing_lyrics = s.full_mobile_lyrics && s.comments.is_none() && !s.queue_open;
        let mob_top = row()
            .w_full()
            .h(52.0)
            .pl(12.0 + chrome.leading)
            .pr(12.0 + chrome.trailing)
            .window_drag()
            .items_center()
            .justify_between()
            .child(
                icon_btn(
                    "exit-fullscreen",
                    &icons::CHEVRON_DOWN,
                    strings.fullscreen_exit,
                    38.0,
                    22.0,
                    0xf4f4f6,
                    Color::srgba_u8(255, 255, 255, 22),
                )
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.close_comments();
                        s.fullscreen = false;
                        s.queue_open = false;
                    }
                }),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .px(8.0)
                    .items_center()
                    .child(label(title, 13.5, 600.0, 0xfafafa).max_lines(1))
                    .child(label(artist, 11.5, 400.0, 0xd4d4dc).max_lines(1)),
            )
            .child(
                row()
                    .gap(2.0)
                    .items_center()
                    .child(
                        icon_btn(
                            "full-mobile-toggle",
                            if showing_lyrics {
                                &icons::DISC_3
                            } else {
                                &icons::LIST
                            },
                            if showing_lyrics {
                                strings.tr("显示封面", "Show cover")
                            } else {
                                strings.tr("显示歌词", "Show lyrics")
                            },
                            36.0,
                            18.0,
                            0xf4f4f6,
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(move |state: &mut State| {
                            if let Some(s) = state {
                                s.full_mobile_lyrics = !showing_lyrics;
                                s.queue_open = false;
                                s.close_comments();
                            }
                        }),
                    )
                    .child(
                        icon_btn(
                            "full-comments-btn",
                            &icons::MESSAGE_CIRCLE,
                            comments_title,
                            36.0,
                            18.0,
                            if s.comments.is_some() {
                                cover_fg
                            } else {
                                0xf4f4f6
                            },
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(toggle_comments),
                    )
                    .child(
                        icon_btn(
                            "full-queue-btn",
                            &icons::LIST_MUSIC,
                            strings.nav_queue,
                            36.0,
                            18.0,
                            if s.queue_open { cover_fg } else { 0xf4f4f6 },
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.toggle_queue();
                            }
                        }),
                    ),
            );

        let body_h = (usable_h - 216.0).max(1.0);
        let mob_body = if let Some(panel) = &s.comments {
            comments_panel(s, panel, strings, palette, usable_w - 24.0, body_h)
        } else if s.queue_open {
            col()
                .w(usable_w - 24.0)
                .h(body_h)
                .radius(18.0)
                .continuous_corners()
                .fill(Color::srgba_u8(0, 0, 0, 88))
                .border(1.0, Color::srgba_u8(255, 255, 255, 22))
                .child(queue_drawer(
                    s,
                    strings,
                    palette,
                    body_h,
                    usable_w - 24.0,
                    0.0,
                ))
        } else if s.full_mobile_lyrics {
            full_lyrics_panel(s, strings, usable_w - 32.0, body_h)
        } else {
            col()
                .w_full()
                .h(body_h)
                .gap(22.0)
                .center()
                .child(
                    el().key("full-cover-wrap")
                        .scale(if playing { 1.0 } else { 0.94 })
                        .scale_motion(motion::SETTLE)
                        .shadow(14.0, 38.0, Color::srgba_u8(0, 0, 0, 118))
                        .radius(22.0)
                        .continuous_corners()
                        .child(cover_art(
                            cover_side,
                            22.0,
                            s.current_cover().as_ref(),
                            palette.accent_fg,
                            false,
                        )),
                )
                .child(
                    col()
                        .w(usable_w - 48.0)
                        .gap(6.0)
                        .items_center()
                        .child(
                            label(&s.playback_title(strings), 22.0, 700.0, 0xfafafa).max_lines(2),
                        )
                        .child(
                            label(&format!("{artist} · {album}"), 13.0, 500.0, 0xd4d4dc)
                                .max_lines(1),
                        ),
                )
        };

        let mob_controls = col()
            .w_full()
            .px(20.0)
            .pb(18.0)
            .gap(12.0)
            .center()
            .child(
                col()
                    .w(bar_w)
                    .gap(4.0)
                    .child(timeline(
                        s,
                        strings,
                        Palette {
                            accent_fg: cover_fg,
                            ..palette
                        },
                        bar_w,
                        18.0,
                        4.0,
                    ))
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .child(tabular_label(&timestamp(s.second), 11.5, 500.0, 0xd4d4dc))
                            .child(tabular_label(&timestamp(dur_s), 11.5, 500.0, 0xd4d4dc)),
                    ),
            )
            .child(
                row()
                    .gap(16.0)
                    .items_center()
                    .child(
                        icon_button_base("full-like", like_action(strings.zh, is_liked))
                            .size(38.0, 38.0)
                            .radius(19.0)
                            .center()
                            .press_scale(0.88)
                            .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                            .child(swap_icon(
                                if is_liked {
                                    "full-mob-like-on"
                                } else {
                                    "full-mob-like-off"
                                },
                                if is_liked {
                                    &icons::HEART_FILLED
                                } else {
                                    &icons::HEART
                                },
                                18.0,
                                if is_liked { cover_fg } else { 0xe4e4e7 },
                                is_liked,
                            ))
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.toggle_current_like();
                                }
                            }),
                    )
                    .child(
                        icon_btn(
                            "full-prev",
                            &icons::SKIP_BACK,
                            strings.tr("上一曲", "Previous track"),
                            42.0,
                            22.0,
                            0xf4f4f6,
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.prev_track();
                            }
                        }),
                    )
                    .child(play_pause_button(
                        "play",
                        if playing { strings.pause } else { strings.play },
                        PlayButtonStyle {
                            size: 58.0,
                            icon_size: 24.0,
                            bg: 0xffffff,
                            fg: 0x121216,
                            shadow: (6.0, 20.0, Color::srgba_u8(0, 0, 0, 88)),
                        },
                        s.play_morph,
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.press();
                            }
                        },
                    ))
                    .child(
                        icon_btn(
                            "full-next",
                            &icons::SKIP_FORWARD,
                            strings.tr("下一曲", "Next track"),
                            42.0,
                            22.0,
                            0xf4f4f6,
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.next_track();
                            }
                        }),
                    )
                    .child(
                        icon_btn(
                            "toggle-motion",
                            &icons::ACTIVITY,
                            if s.motion_enabled {
                                strings.motion_on
                            } else {
                                strings.motion_off
                            },
                            38.0,
                            18.0,
                            if s.motion_enabled { cover_fg } else { 0xd4d4dc },
                            Color::srgba_u8(255, 255, 255, 22),
                        )
                        .on_press(|state: &mut State| {
                            if let Some(s) = state {
                                s.motion_enabled = !s.motion_enabled;
                            }
                        }),
                    ),
            );

        return col()
            .w(w)
            .h(h)
            .pt(safe_top)
            .pr(safe_right)
            .pb(safe_bottom)
            .pl(safe_left)
            .fill(Color::srgb(bg_base))
            .child(full_player_backdrop(
                s, w, h, bg_base, bg_glow, playing, true,
            ))
            .child(mob_top)
            .child(el().grow(1.0).min_h(0.0).w_full().center().child(mob_body))
            .child(mob_controls);
    }

    // 画布本身也需要明确宽度，否则按默认尺寸绘制，只占左下角。
    // 压低振幅、线宽和不透明度，并对两侧和播放键下方做渐隐，退为柔和氛围衬底。
    let elapsed_s = s.elapsed_ms as f32 / 1000.0;
    let spectrum = rune::canvas_with(move |size, _| {
        let mut shape = Shape::new();
        let bars = (size[0] / 6.0).round().clamp(48.0, 320.0) as usize;
        let step = size[0] / bars as f32;
        for i in 0..bars {
            let x = (i as f32 + 0.5) * step;
            let norm = (x / size[0]).clamp(0.0, 1.0);
            let edge_fade = (norm / 0.14).min((1.0 - norm) / 0.14).clamp(0.0, 1.0);
            let dist = (2.0 * norm - 1.0).abs();
            let center_dip = 0.24 + 0.76 * dist;
            let alpha_u8 = (22.0 * edge_fade * center_dip).round().clamp(0.0, 22.0) as u8;
            if alpha_u8 == 0 {
                continue;
            }
            let a = (elapsed_s * 3.2 + x * 0.040).sin();
            let b = (elapsed_s * 5.4 - x * 0.091).cos();
            let bh = 2.0 + (0.50 + a * 0.28 + b * 0.22) * (6.0 + 11.0 * dist);
            shape = shape.rounded_rect(
                [x - 1.0, size[1] - bh, 2.0, bh],
                1.0,
                Color::srgba_u8(255, 255, 255, alpha_u8),
            );
        }
        shape
    })
    .key("full-spectrum")
    .absolute(0.0, h - 34.0)
    .size(w, 34.0)
    .opacity(if playing && s.motion_enabled {
        1.0
    } else {
        0.0
    })
    .opacity_motion(Curve::tween(0.32, Easing::EASE_OUT));

    let tool = |key: &'static str, icon: &'static rune::Icon, help: &'static str, active: bool| {
        icon_btn(
            key,
            icon,
            help,
            38.0,
            18.5,
            if active { cover_fg } else { 0xe4e4e7 },
            Color::srgba_u8(255, 255, 255, 24),
        )
    };
    let top_bar = row()
        .w_full()
        .h(56.0)
        .pl(20.0 + chrome.leading)
        .pr(20.0 + chrome.trailing)
        .items_center()
        .justify_end()
        .window_drag()
        .child(
            tool(
                "exit-fullscreen",
                &icons::CHEVRON_DOWN,
                strings.fullscreen_exit,
                false,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.close_comments();
                    s.fullscreen = false;
                }
            }),
        );
    let appearance = row()
        .gap(6.0)
        .items_center()
        .child(
            tool(
                "toggle-motion",
                &icons::ACTIVITY,
                if s.motion_enabled {
                    strings.tr("关闭动效", "Disable motion")
                } else {
                    strings.tr("开启动效", "Enable motion")
                },
                s.motion_enabled,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.motion_enabled = !s.motion_enabled;
                }
            }),
        )
        .child(
            tool(
                "toggle-cover-layout",
                &icons::LAYOUT_GRID,
                if s.cover_layout == CoverLayout::Centered {
                    strings.tr("放大封面", "Enlarge cover")
                } else {
                    strings.tr("居中封面", "Center cover")
                },
                s.cover_layout == CoverLayout::Fullscreen,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.cover_layout = s.cover_layout.toggle();
                }
            }),
        );
    let panels = row()
        .gap(6.0)
        .items_center()
        .child(
            tool(
                "full-comments-btn",
                &icons::MESSAGE_CIRCLE,
                comments_title,
                s.comments.is_some(),
            )
            .on_press(toggle_comments),
        )
        .child(
            tool(
                "full-queue-btn",
                &icons::LIST_MUSIC,
                strings.nav_queue,
                s.queue_open,
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.toggle_queue();
                }
            }),
        );

    // 左侧封面与元数据（播放时还原尺寸，暂停时轻柔微收）
    let side = (w * 0.28).clamp(210.0, 340.0).min(h - 304.0);
    let cover_el = el()
        .key("full-cover-wrap")
        .scale(if playing { 1.0 } else { 0.94 })
        .scale_motion(motion::SETTLE)
        .shadow(16.0, 44.0, Color::srgba_u8(0, 0, 0, 118))
        .radius(22.0)
        .continuous_corners()
        .child(cover_art(
            if s.cover_layout == CoverLayout::Fullscreen {
                (side * 1.12).min(h - 286.0)
            } else {
                side
            },
            22.0,
            s.current_cover().as_ref(),
            palette.accent_fg,
            false,
        ));
    let meta_block = col()
        .w(side.max(280.0))
        .gap(8.0)
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(badge(
                    s.playback_badge(strings)
                        .unwrap_or(if s.active_online_track.is_some() {
                            "NETEASE"
                        } else {
                            "LOCAL"
                        }),
                    Color::srgba_u8(255, 255, 255, 28),
                    0xf4f4f6,
                    None,
                ))
                .child({
                    let quality = if s.active_online_track.is_some() {
                        s.playback.quality.map(str::to_owned)
                    } else {
                        s.path
                            .extension()
                            .map(|ext| ext.to_string_lossy().to_uppercase())
                    };
                    quality.map_or_else(el, |q| {
                        badge(&q, Color::srgba_u8(255, 255, 255, 28), 0xf4f4f6, None)
                    })
                })
                .child(if s.lyric_offset_ms != 0 {
                    badge(
                        &format!("{:+.1}s", s.lyric_offset_ms as f32 / 1000.0),
                        Color::srgba_u8(255, 255, 255, 24),
                        0xf4f4f6,
                        None,
                    )
                } else {
                    el()
                }),
        )
        .child(label(title, 26.0, 700.0, 0xfafafa).max_lines(2))
        .child(label(&format!("{artist} · {album}"), 14.0, 500.0, 0xd4d4dc).max_lines(1));

    let left_col = col()
        .w((w * 0.44).max(300.0))
        .gap(22.0)
        .center()
        .child(cover_el)
        .child(meta_block);

    // 右侧互斥展示评论、队列或逐字滚动歌词。
    let right_w = (w * 0.50).clamp(320.0, 560.0);
    let right_col = if let Some(panel) = &s.comments {
        comments_panel(s, panel, strings, palette, right_w, (h - 210.0).max(240.0))
    } else if s.queue_open {
        col()
            .w(right_w)
            .h((h - 210.0).max(240.0))
            .radius(18.0)
            .continuous_corners()
            .fill(Color::srgba_u8(0, 0, 0, 88))
            .border(1.0, Color::srgba_u8(255, 255, 255, 24))
            .child(queue_drawer(
                s,
                strings,
                palette,
                (h - 210.0).max(240.0),
                right_w,
                0.0,
            ))
    } else {
        full_lyrics_panel(s, strings, right_w, (h - 220.0).max(220.0))
    };

    // 底部控制条
    let row_w = (w * 0.48).clamp(300.0, 560.0);
    // 进度填充、拖动定位都使用扣除两侧时间标签后的净宽。
    let bar_w = row_w - 96.0;
    let dur_s = s.audio.duration_ms / 1000;
    let bottom_bar = col()
        .w_full()
        .pb(24.0)
        .px(28.0)
        .gap(10.0)
        .center()
        .child(
            row()
                .w(row_w)
                .gap(12.0)
                .items_center()
                .child(tabular_label(&timestamp(s.second), 12.0, 500.0, 0xd4d4dc))
                .child(timeline(
                    s,
                    strings,
                    Palette {
                        accent_fg: cover_fg,
                        ..palette
                    },
                    bar_w,
                    18.0,
                    4.0,
                ))
                .child(tabular_label(&timestamp(dur_s), 12.0, 500.0, 0xd4d4dc)),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(appearance)
                .child(
                    row()
                        .gap(18.0)
                        .items_center()
                        .child(
                            icon_button_base("full-like", like_action(strings.zh, is_liked))
                                .size(38.0, 38.0)
                                .radius(19.0)
                                .center()
                                .hover_fill(Color::srgba_u8(255, 255, 255, 26))
                                .press_scale(0.88)
                                .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                                .child(swap_icon(
                                    if is_liked {
                                        "full-like-on"
                                    } else {
                                        "full-like-off"
                                    },
                                    if is_liked {
                                        &icons::HEART_FILLED
                                    } else {
                                        &icons::HEART
                                    },
                                    18.0,
                                    if is_liked { cover_fg } else { 0xe4e4e7 },
                                    is_liked,
                                ))
                                .on_press(|state: &mut State| {
                                    if let Some(s) = state {
                                        s.toggle_current_like();
                                    }
                                }),
                        )
                        .child(
                            icon_btn(
                                "full-prev",
                                &icons::SKIP_BACK,
                                strings.tr("上一曲", "Previous track"),
                                40.0,
                                20.0,
                                0xf4f4f6,
                                Color::srgba_u8(255, 255, 255, 26),
                            )
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.prev_track();
                                }
                            }),
                        )
                        .child(play_pause_button(
                            "play",
                            if playing { strings.pause } else { strings.play },
                            PlayButtonStyle {
                                size: 54.0,
                                icon_size: 22.0,
                                bg: 0xffffff,
                                fg: 0x121216,
                                shadow: (6.0, 20.0, Color::srgba_u8(0, 0, 0, 88)),
                            },
                            s.play_morph,
                            |state: &mut State| {
                                if let Some(s) = state {
                                    s.press();
                                }
                            },
                        ))
                        .child(
                            icon_btn(
                                "full-next",
                                &icons::SKIP_FORWARD,
                                strings.tr("下一曲", "Next track"),
                                40.0,
                                20.0,
                                0xf4f4f6,
                                Color::srgba_u8(255, 255, 255, 26),
                            )
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.next_track();
                                }
                            }),
                        )
                        .child(
                            icon_btn(
                                "full-info",
                                &icons::INFO,
                                strings.tr("曲目详情", "Track details"),
                                38.0,
                                18.0,
                                0xe4e4e7,
                                Color::srgba_u8(255, 255, 255, 26),
                            )
                            .on_press(|state: &mut State| {
                                if let Some(s) = state {
                                    s.modal_kind = Some(ModalKind::TrackInfo);
                                }
                            }),
                        ),
                )
                .child(panels),
        );

    col()
        .w(w)
        .h(h)
        .fill(Color::srgb(bg_base))
        .pt(safe_top)
        .pr(safe_right)
        .pb(safe_bottom)
        .pl(safe_left)
        .child(full_player_backdrop(
            s, w, h, bg_base, bg_glow, playing, false,
        ))
        .child(spectrum)
        .child(top_bar)
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .px(32.0)
                .gap(32.0)
                .items_center()
                .justify_center()
                .child(left_col)
                .child(right_col),
        )
        .child(bottom_bar)
}

fn full_lyrics_panel(s: &Session, strings: &Strings, width: f32, height: f32) -> El {
    let actions = row()
        .gap(6.0)
        .items_center()
        .child(pill_btn(
            "lyric-offset-minus",
            None,
            "-0.5s",
            26.0,
            10.0,
            PillStyle {
                bg: Color::srgba_u8(255, 255, 255, 18),
                fg: 0xe4e4e7,
                border: None,
            },
            |state: &mut State| {
                if let Some(s) = state {
                    s.set_lyric_offset(s.lyric_offset_ms - 500);
                }
            },
        ))
        .child(pill_btn(
            "lyric-offset-reset",
            None,
            &format!("{:+.1}s", s.lyric_offset_ms as f32 / 1000.0),
            26.0,
            10.0,
            PillStyle {
                bg: Color::srgba_u8(255, 255, 255, 14),
                fg: 0xc4c4ce,
                border: None,
            },
            |state: &mut State| {
                if let Some(s) = state {
                    s.set_lyric_offset(0);
                }
            },
        ))
        .child(pill_btn(
            "lyric-offset-plus",
            None,
            "+0.5s",
            26.0,
            10.0,
            PillStyle {
                bg: Color::srgba_u8(255, 255, 255, 18),
                fg: 0xe4e4e7,
                border: None,
            },
            |state: &mut State| {
                if let Some(s) = state {
                    s.set_lyric_offset(s.lyric_offset_ms + 500);
                }
            },
        ));

    if s.lines.is_empty() {
        return col()
            .w(width)
            .h(height)
            .center()
            .gap(12.0)
            .child(icon_el(&icons::MUSIC, 34.0, 0x8e8e98))
            .child(label(strings.no_lyrics, 20.0, 600.0, 0xd4d4dc))
            .child(actions);
    }

    // 每行以同一字号排版，缩放以左侧为原点，切行时不会重新断行。
    // 对齐老版 SPlayer：同色系纯白已唱 + 半透明白未唱，避免无关主色硬切。
    let cur = s.line.unwrap_or(0);
    let font = (width * 0.062).clamp(24.0, 32.0);
    let viewport = (height - 38.0).max(1.0);
    let translated = s.show_translation && s.lines.iter().any(|l| !l.translated_lyric.is_empty());
    let step = font * 2.55 + if translated { 24.0 } else { 0.0 };
    let center = ((viewport - step) * 0.38).max(0.0);
    let radius = (viewport / step).ceil() as usize;
    let mut stack = el()
        .key("lyrics-viewport")
        .size(width, viewport)
        .clip_rounded(0.0)
        .mask_fade_y(0.16, 0.18);
    let slide = Curve::tween(0.46, Easing::cubic(0.24, 0.08, 0.16, 1.0));
    const UNHEARD_A: u8 = 88;
    for idx in cur.saturating_sub(radius)..(cur + radius + 1).min(s.lines.len()) {
        let line = &s.lines[idx];
        let text = line.text();
        let dist = idx.abs_diff(cur);
        let word_sweep = s.line == Some(idx) && s.lyric_progress > 0.0;
        let mut main = if word_sweep {
            label_color(&text, font, 700.0, Color::srgba_u8(255, 255, 255, UNHEARD_A))
                .w_full()
                .max_lines(2)
        } else {
            label(&text, font, 700.0, 0xffffff).w_full().max_lines(2)
        };
        if word_sweep {
            // 按 UTF-8 字符边界做柔边亮度扫光：已唱纯白，当前字与下一字平滑衰减至半透明白。
            let mut chars = text.char_indices().skip(s.lyric_progress as usize);
            let end = chars.next().map_or(text.len(), |(i, _)| i);
            let frac = s.lyric_progress.fract();
            let mut spans = Vec::with_capacity(3);
            if end > 0 {
                spans.push(rune::Span::new(0, end).color(Color::srgba_u8(255, 255, 255, 255)));
            }
            if end < text.len() {
                let next = chars.next().map_or(text.len(), |(i, _)| i);
                let cur_a = (UNHEARD_A as f32 + (255.0 - UNHEARD_A as f32) * frac).round() as u8;
                spans.push(rune::Span::new(end, next).color(Color::srgba_u8(255, 255, 255, cur_a)));
                if next < text.len() && frac > 0.35 {
                    let after = chars.next().map_or(text.len(), |(i, _)| i);
                    let lead = ((frac - 0.35) / 0.65).clamp(0.0, 1.0) * 0.45;
                    let next_a =
                        (UNHEARD_A as f32 + (255.0 - UNHEARD_A as f32) * lead).round() as u8;
                    spans.push(
                        rune::Span::new(next, after).color(Color::srgba_u8(255, 255, 255, next_a)),
                    );
                }
            }
            main = main.spans(spans);
        }
        let mut block = col()
            .key(format!("lyric-line-{idx}"))
            .absolute(12.0, center)
            .size(width - 24.0, step)
            .offset(0.0, (idx as f32 - cur as f32) * step)
            .offset_motion(slide)
            .justify_center()
            .gap(5.0)
            .origin(0.0, 0.5)
            .scale(if dist == 0 { 1.0 } else { 0.88 })
            .scale_motion(slide)
            .opacity(match dist {
                0 => 1.0,
                1 => 0.34,
                2 => 0.22,
                _ => 0.14,
            })
            .opacity_motion(Curve::tween(0.32, Easing::EASE_OUT))
            .transition(Transition::opacity())
            .transition_motion(
                Curve::tween(0.24, Easing::EASE_OUT),
                Curve::tween(0.13, Easing::EASE_OUT),
            )
            .child(main);
        if translated && !line.translated_lyric.is_empty() {
            block = block.child(
                label_color(
                    &line.translated_lyric,
                    15.0,
                    400.0,
                    Color::srgba_u8(255, 255, 255, 148),
                )
                .w_full()
                .max_lines(1),
            );
        }
        stack = stack.child(block);
    }
    col()
        .w(width)
        .h(height)
        .justify_between()
        .child(stack)
        .child(row().w_full().justify_end().child(actions))
}
