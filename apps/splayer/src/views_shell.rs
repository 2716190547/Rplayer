//! 桌面三段式外壳：侧边栏、顶栏、三种布局模式的底部播放条、右侧队列抽屉与沉浸式全屏播放页。

use crate::{
    Session, State,
    color::alpha,
    icons, lyrics,
    pages::{CoverLayout, LayoutMode, ModalKind, PageId, RepeatMode},
    ui::{
        LayoutClass, Palette, PillStyle, Strings, ThemeMode, badge, cover_art, icon_btn,
        icon_button_base, icon_el, label, label_color, like_action, motion, pill_btn, seek_bar,
        sidebar_item, swap_icon, tabular_label, timestamp, volume_bar,
    },
};
use rune::{
    Align, Color, Curve, Easing, El, LoopSpec, Phase, PlayerState, ScrollSpec, Shape, TextStyle,
    Transition, col, el, row, text_input,
};

pub const SIDEBAR_EXPANDED_W: f32 = 228.0;
pub const SIDEBAR_COLLAPSED_W: f32 = 80.0;
pub const HEADER_H: f32 = 50.0;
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
    let left_inset = if mobile { 12.0 + chrome.leading } else { 18.0 };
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
        .pr(chrome.trailing + if mobile { 12.0 } else { 18.0 })
        .gap(if mobile { 6.0 } else { 10.0 })
        .items_center()
        .justify_between()
        .window_drag()
        .child(left_group)
        .child(right_group)
}

fn dock_card(key: &'static str, width: f32, height: f32, palette: Palette) -> El {
    col()
        .key(key)
        .size(width, height)
        .radius(20.0)
        .continuous_corners()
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
            strings.nav_home,
            Some(PageId::Home),
        ),
        (
            "tab-liked",
            &icons::HEART,
            strings.tr("喜欢", "Liked"),
            Some(PageId::Liked),
        ),
        (
            "tab-library",
            &icons::LIBRARY,
            strings.tr("曲库", "Library"),
            Some(PageId::Library),
        ),
        ("tab-more", &icons::MENU, strings.tr("更多", "More"), None),
    ];
    let tab_w = ((width - 8.0) / items.len() as f32).max(1.0);
    let mut tabs = row().px(4.0);
    for (index, (key, ic, title, page)) in items.into_iter().enumerate() {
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
                .child(icon_el(ic, 20.0, fg))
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

    dock_card("mobile-tab-bar", width, MOBILE_TAB_BAR_H, palette)
        .child(
            el().key("mobile-tab-pill")
                .absolute(4.0, 5.0)
                .offset(selected as f32 * tab_w, 0.0)
                .offset_motion(motion::SNAP)
                .size(tab_w, MOBILE_TAB_BAR_H - 10.0)
                .radius((MOBILE_TAB_BAR_H - 10.0) / 2.0)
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
    let progress_w = (width - 16.0).max(1.0);
    let progress_el = timeline(s, strings, palette, progress_w, 12.0, 3.0);

    let title = s.current_title();
    let playing = s.audio.state == PlayerState::Playing;
    let lyric = bar_lyric(s);
    let artist = lyric.as_deref().unwrap_or_else(|| s.current_artist());
    let is_liked = s.current_track_liked();

    dock_card("mobile-player-bar", width, MOBILE_PLAYER_BAR_H, palette)
        .px(8.0)
        .child(el().w_full().mt(-2.0).child(progress_el))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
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
                            8.0,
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
                                &icons::LIST_MUSIC,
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
}

/// 底部播放条（完整支持 default / sidebar-full / floating 三种布局）。
pub fn player_bar(s: &Session, strings: &Strings, palette: Palette, available_w: f32) -> El {
    let floating = s.layout_mode == LayoutMode::Floating;
    let bar_w = if floating {
        (available_w - 40.0).clamp(320.0, 920.0)
    } else {
        available_w
    };
    let title = s.current_title();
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
    let side_budget = ((bar_w - 220.0) * 0.48).clamp(132.0, 320.0);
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
    let mode_icon = match s.repeat_mode {
        RepeatMode::List => &icons::REPEAT,
        RepeatMode::One => &icons::REPEAT_1,
        RepeatMode::Shuffle => &icons::SHUFFLE,
    };
    let play_icon = if playing {
        &icons::PAUSE_FILLED
    } else {
        &icons::PLAY_FILLED
    };
    let center = row()
        .key("bar-center")
        .gap(10.0)
        .items_center()
        .justify_center()
        .child(
            icon_button_base("bar-mode", s.repeat_mode.label(strings.zh))
                .size(32.0, 32.0)
                .radius(16.0)
                .center()
                .hover_fill(palette.hover_bg())
                .press_scale(0.90)
                .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
                .child(swap_icon(
                    format!("bar-mode-{:?}", s.repeat_mode),
                    mode_icon,
                    15.0,
                    if s.repeat_mode == RepeatMode::List {
                        palette.muted
                    } else {
                        palette.accent_fg
                    },
                    false,
                ))
                .on_press(|state: &mut State| {
                    if let Some(s) = state {
                        s.repeat_mode = s.repeat_mode.next();
                    }
                }),
        )
        .child(
            icon_btn(
                "bar-prev",
                &icons::SKIP_BACK,
                strings.tr("上一曲", "Previous track"),
                34.0,
                17.0,
                palette.text,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.prev_track();
                }
            }),
        )
        .child(
            icon_button_base("play", if playing { strings.pause } else { strings.play })
                .size(40.0, 40.0)
                .radius(20.0)
                .center()
                .fill(Color::srgb(palette.accent))
                .hover_scale(1.05)
                .press_scale(0.92)
                .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                .shadow(
                    2.0,
                    8.0,
                    Color::srgba_u8(0, 0, 0, if palette.is_dark { 64 } else { 24 }),
                )
                .child(swap_icon(
                    if playing {
                        "bar-ic-pause"
                    } else {
                        "bar-ic-play"
                    },
                    play_icon,
                    17.0,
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
                34.0,
                17.0,
                palette.text,
                palette.hover_bg(),
            )
            .on_press(|state: &mut State| {
                if let Some(s) = state {
                    s.next_track();
                }
            }),
        )
        .child(if show_eq {
            icon_btn(
                "bar-eq",
                &icons::SLIDERS,
                strings.tr("均衡器", "Equalizer"),
                32.0,
                15.0,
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
        let cur_idx = s.hub.queue.current_index();
        for idx in 0..s.hub.queue.len() {
            let Some(tid) = s.hub.queue.get(idx) else {
                continue;
            };
            let active = cur_idx == Some(idx);
            let meta = s.pages.library.iter().find(|r| r.id == *tid);
            let title = meta.map(|m| m.title.as_str()).unwrap_or(tid.as_str());
            let artist = meta
                .map(|m| m.artist.as_str())
                .unwrap_or(strings.local_file);
            let tid_owned = tid.clone();
            list = list.child(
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
                    .child(cover_art(36.0, 7.0, None, palette.accent_fg, false))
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
                            .child(label(artist, 11.5, 400.0, palette.muted).max_lines(1)),
                    )
                    .on_press(move |state: &mut State| {
                        if let Some(s) = state {
                            s.play_track_id(&tid_owned);
                        }
                    }),
            );
        }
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
            full_lyrics_panel(s, strings, cover_fg, usable_w - 32.0, body_h)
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
                        .child(label(title, 22.0, 700.0, 0xfafafa).max_lines(2))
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
                    .child(
                        icon_button_base(
                            "play",
                            if playing { strings.pause } else { strings.play },
                        )
                        .size(58.0, 58.0)
                        .radius(29.0)
                        .center()
                        .fill(Color::srgb(0xffffff))
                        .press_scale(0.92)
                        .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                        .shadow(6.0, 20.0, Color::srgba_u8(0, 0, 0, 88))
                        .child(swap_icon(
                            if playing {
                                "full-mob-pause"
                            } else {
                                "full-mob-play"
                            },
                            if playing {
                                &icons::PAUSE_FILLED
                            } else {
                                &icons::PLAY_FILLED
                            },
                            24.0,
                            0x121216,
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
            .radial_gradient(
                [0.5, 0.28],
                usable_w.max(300.0),
                [
                    (0.0, Color::srgb(bg_glow)),
                    (0.55, alpha(bg_base, 0.38)),
                    (1.0, alpha(0x09090d, 0.94)),
                ],
            )
            .child(mob_top)
            .child(el().grow(1.0).min_h(0.0).w_full().center().child(mob_body))
            .child(mob_controls);
    }

    // 底部镜像矢量频谱（纯 Shape 实时渲染，零额外位图分配）
    let elapsed_s = s.elapsed_ms as f32 / 1000.0;
    let spectrum = el()
        .absolute(0.0, h - 86.0)
        .size(w, 86.0)
        .opacity(if playing { 0.42 } else { 0.16 })
        .child(rune::canvas_with(move |size, _| {
            let mut shape = Shape::new();
            let bars = 48usize;
            let gap = 4.0;
            let bar_w = ((size[0] - gap * (bars as f32 - 1.0)) / bars as f32).max(2.0);
            let center = bars as f32 * 0.5;
            for i in 0..bars {
                let dist = ((i as f32 - center).abs() / center).clamp(0.0, 1.0);
                let env = (1.0 - dist * 0.72).max(0.15);
                let wave = if playing {
                    let a = (elapsed_s * 3.8 + i as f32 * 0.42).sin() * 0.5 + 0.5;
                    let b = (elapsed_s * 6.3 - i as f32 * 0.27).cos() * 0.5 + 0.5;
                    (a * 0.65 + b * 0.35) * env
                } else {
                    0.18 * env
                };
                let bh = (6.0 + wave * (size[1] - 18.0)).min(size[1] - 4.0);
                let x = i as f32 * (bar_w + gap);
                shape = shape.rounded_rect(
                    [x, size[1] - bh, bar_w, bh],
                    bar_w * 0.45,
                    Color::srgba_u8(255, 255, 255, 110),
                );
            }
            shape
        }));

    // 顶栏
    let top_bar = row()
        .w_full()
        .h(56.0)
        .pl(20.0 + chrome.leading)
        .pr(20.0 + chrome.trailing)
        .items_center()
        .justify_between()
        .window_drag()
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    pill_btn(
                        "toggle-motion",
                        Some(&icons::ACTIVITY),
                        if s.motion_enabled {
                            strings.motion_on
                        } else {
                            strings.motion_off
                        },
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgba_u8(255, 255, 255, 22),
                            fg: 0xf4f4f6,
                            border: Some(Color::srgba_u8(255, 255, 255, 36)),
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.motion_enabled = !s.motion_enabled;
                            }
                        },
                    )
                    .help(if s.motion_enabled {
                        strings.tr("关闭动效", "Disable motion")
                    } else {
                        strings.tr("开启动效", "Enable motion")
                    }),
                )
                .child(
                    pill_btn(
                        "toggle-cover-layout",
                        Some(&icons::LAYOUT_GRID),
                        if s.cover_layout == CoverLayout::Centered {
                            strings.tr("居中封面", "Centered cover")
                        } else {
                            strings.tr("铺满封面", "Fill cover")
                        },
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgba_u8(255, 255, 255, 20),
                            fg: 0xf4f4f6,
                            border: Some(Color::srgba_u8(255, 255, 255, 30)),
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.cover_layout = s.cover_layout.toggle();
                            }
                        },
                    )
                    .help(strings.tr("切换封面布局", "Change cover layout")),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    pill_btn(
                        "full-comments-btn",
                        Some(&icons::MESSAGE_CIRCLE),
                        comments_title,
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgba_u8(
                                255,
                                255,
                                255,
                                if s.comments.is_some() { 45 } else { 20 },
                            ),
                            fg: 0xf4f4f6,
                            border: None,
                        },
                        toggle_comments,
                    )
                    .help(comments_title),
                )
                .child(
                    pill_btn(
                        "full-queue-btn",
                        Some(&icons::LIST_MUSIC),
                        strings.nav_queue,
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgba_u8(255, 255, 255, if s.queue_open { 45 } else { 20 }),
                            fg: 0xf4f4f6,
                            border: None,
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.toggle_queue();
                            }
                        },
                    )
                    .help(strings.nav_queue),
                )
                .child(
                    pill_btn(
                        "exit-fullscreen",
                        Some(&icons::MINIMIZE),
                        strings.fullscreen_exit,
                        30.0,
                        12.0,
                        PillStyle {
                            bg: Color::srgba_u8(255, 255, 255, 26),
                            fg: 0xf4f4f6,
                            border: None,
                        },
                        |state: &mut State| {
                            if let Some(s) = state {
                                s.close_comments();
                                s.fullscreen = false;
                            }
                        },
                    )
                    .help(strings.fullscreen_exit),
                ),
        );

    // 左侧封面与元数据（播放时还原尺寸，暂停时轻柔微收）
    let side = (w * 0.28).clamp(210.0, 340.0);
    let cover_el = el()
        .key("full-cover-wrap")
        .scale(if playing { 1.0 } else { 0.94 })
        .scale_motion(motion::SETTLE)
        .shadow(16.0, 44.0, Color::srgba_u8(0, 0, 0, 118))
        .radius(22.0)
        .continuous_corners()
        .child(cover_art(
            if s.cover_layout == CoverLayout::Fullscreen {
                (side * 1.12).min(h - 240.0)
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
                    if s.active_online_track.is_some() {
                        "NETEASE"
                    } else {
                        "LOCAL"
                    },
                    Color::srgba_u8(255, 255, 255, 28),
                    0xf4f4f6,
                    None,
                ))
                .child(badge(
                    &s.active_online_track
                        .as_ref()
                        .map(|t| t.format.clone())
                        .unwrap_or_else(|| {
                            s.path
                                .extension()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_uppercase()
                        }),
                    Color::srgba_u8(255, 255, 255, 28),
                    0xf4f4f6,
                    None,
                ))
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
        full_lyrics_panel(s, strings, cover_fg, right_w, (h - 220.0).max(220.0))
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
                .child(
                    icon_button_base("play", if playing { strings.pause } else { strings.play })
                        .size(54.0, 54.0)
                        .radius(27.0)
                        .center()
                        .fill(Color::srgb(0xffffff))
                        .hover_scale(1.05)
                        .press_scale(0.92)
                        .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
                        .shadow(6.0, 20.0, Color::srgba_u8(0, 0, 0, 88))
                        .child(swap_icon(
                            if playing {
                                "full-ic-pause"
                            } else {
                                "full-ic-play"
                            },
                            if playing {
                                &icons::PAUSE_FILLED
                            } else {
                                &icons::PLAY_FILLED
                            },
                            22.0,
                            0x121216,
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
        );

    col()
        .w(w)
        .h(h)
        .fill(Color::srgb(bg_base))
        .radial_gradient(
            [0.28, 0.36],
            (w * 0.65).max(300.0),
            [
                (0.0, Color::srgb(bg_glow)),
                (0.55, alpha(bg_base, 0.35)),
                (1.0, alpha(0x09090d, 0.92)),
            ],
        )
        .pt(safe_top)
        .pr(safe_right)
        .pb(safe_bottom)
        .pl(safe_left)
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

fn full_lyrics_panel(s: &Session, strings: &Strings, cover_fg: u32, width: f32, height: f32) -> El {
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

    let cur = s.line.unwrap_or(0);
    let start = cur.saturating_sub(2);
    let end = (cur + 4).min(s.lines.len());
    let mut stack = col().w(width - 24.0).gap(18.0);
    for idx in start..end {
        let line = &s.lines[idx];
        let text_val = line.text();
        if idx == cur && s.line.is_some() {
            let ink = label(&text_val, 34.0, 700.0, cover_fg)
                .w(width - 24.0)
                .absolute(0.0, 0.0);
            let mask = el()
                .absolute(0.0, 0.0)
                .h(48.0)
                .live_width(&s.fill)
                .clip_x()
                .child(ink);
            let mut active_block = col().w_full().gap(6.0).child(
                el().size(width - 24.0, 48.0)
                    .child(label_color(
                        &text_val,
                        34.0,
                        700.0,
                        Color::srgba_u8(255, 255, 255, 195),
                    ))
                    .child(mask),
            );
            if s.show_translation && !line.translated_lyric.is_empty() {
                active_block = active_block.child(label_color(
                    &line.translated_lyric,
                    16.0,
                    400.0,
                    Color::srgba_u8(230, 230, 236, 175),
                ));
            }
            stack = stack.child(
                active_block
                    .key(format!("lyric-line-{idx}"))
                    .scale(1.0)
                    .scale_motion(motion::SETTLE)
                    .opacity_motion(Curve::tween(0.22, Easing::EASE_OUT))
                    .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
                    .transition_motion(
                        Curve::tween(0.20, Easing::EASE_OUT),
                        Curve::tween(0.14, Easing::EASE_IN),
                    ),
            );
        } else {
            let dist = idx.abs_diff(cur) as f32;
            let op = (0.82 - dist * 0.06).clamp(0.66, 0.76);
            stack = stack.child(
                col()
                    .key(format!("lyric-line-{idx}"))
                    .w_full()
                    .gap(3.0)
                    .scale(0.97)
                    .scale_motion(motion::SETTLE)
                    .opacity(op)
                    .opacity_motion(Curve::tween(0.22, Easing::EASE_OUT))
                    .child(label(&text_val, 22.0, 600.0, 0xf4f4f6).max_lines(2))
                    .child(if s.show_translation && !line.translated_lyric.is_empty() {
                        label(&line.translated_lyric, 13.0, 400.0, 0xd4d4dc).max_lines(1)
                    } else {
                        el()
                    }),
            );
        }
    }

    col()
        .w(width)
        .h(height)
        .justify_between()
        .child(el().grow(1.0).min_h(0.0).w_full().center().child(stack))
        .child(row().w_full().justify_end().child(actions))
}
