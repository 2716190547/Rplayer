//! 共享设计令牌（暖纸霁蓝）、文案、响应式断点与高复用度 Rune 组件。

use crate::color::{AccentPreset, alpha, button_ink, lerp_rgb, readable_accent};
use rune::{
    Beat, Color, Curve, Easing, El, Icon, LineCap, Live, Path, Phase, Sequence, Shape, TextStyle,
    Transition, col, el, icon, row, text,
};

/// 临界阻尼形变弹簧（对齐 Rclash / MarkUI 参数），连击打断时保留速度。
#[derive(Debug, Clone, Copy)]
pub struct Morph {
    last_ms: Option<u64>,
    position: f32,
    velocity: f32,
    target: f32,
}

impl Default for Morph {
    fn default() -> Self {
        Self::settled(false)
    }
}

impl Morph {
    const STIFFNESS: f32 = 144.0;
    const DAMPING: f32 = 24.0;
    const EPSILON: f32 = 0.002;

    pub fn settled(active: bool) -> Self {
        let p = f32::from(active);
        Self {
            last_ms: None,
            position: p,
            velocity: 0.0,
            target: p,
        }
    }

    pub fn value(&self) -> f32 {
        self.position.clamp(0.0, 1.0)
    }

    pub fn is_animating(&self) -> bool {
        (self.position - self.target).abs() > Self::EPSILON || self.velocity.abs() > Self::EPSILON
    }

    pub fn step(&mut self, active: bool, now_ms: u64, animate: bool) -> bool {
        let target = f32::from(active);
        let prev = self.position;
        let was_running = self.is_animating();
        if !animate {
            self.last_ms = Some(now_ms);
            self.position = target;
            self.velocity = 0.0;
            self.target = target;
            return (prev - target).abs() > f32::EPSILON || was_running;
        }
        if let Some(last) = self.last_ms.replace(now_ms) {
            let elapsed = now_ms.saturating_sub(last) as f32 / 1000.0;
            // 单帧步长上限防丢帧跳变；长时间遮挡后直接收尾到目标态。
            if elapsed >= 0.75 {
                self.position = target;
                self.velocity = 0.0;
            } else if elapsed > 0.0 {
                let dt = elapsed.min(1.0 / 30.0);
                // 子步积分保持临界阻尼稳定性。
                let sub = 2;
                let h = dt / sub as f32;
                for _ in 0..sub {
                    let accel = Self::STIFFNESS * (target - self.position) - Self::DAMPING * self.velocity;
                    self.velocity += accel * h;
                    self.position += self.velocity * h;
                }
            }
        } else {
            self.position = target;
            self.velocity = 0.0;
        }
        self.target = target;
        if !self.is_animating() {
            self.position = target;
            self.velocity = 0.0;
        }
        (self.position - prev).abs() > 0.0005 || was_running != self.is_animating()
    }
}

/// 播放/暂停按钮双轨弹簧动效：底盘先动，图标滞后跟随，其间显示缓冲外弧。
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayButtonAnim {
    plate: Morph,
    glyph: Morph,
    arc_angle: f32,
    arc_last_ms: Option<u64>,
}

impl PlayButtonAnim {
    pub fn new(playing: bool) -> Self {
        Self {
            plate: Morph::settled(playing),
            glyph: Morph::settled(playing),
            arc_angle: 0.0,
            arc_last_ms: None,
        }
    }

    pub fn roundness(&self) -> f32 {
        self.plate.value()
    }

    pub fn pause(&self) -> f32 {
        self.glyph.value()
    }

    pub fn arc_angle(&self) -> f32 {
        self.arc_angle
    }

    pub fn is_animating(&self) -> bool {
        self.plate.is_animating() || self.glyph.is_animating()
    }

    pub fn loading(&self) -> f32 {
        (self.plate.value() - self.glyph.value()).max(0.0)
    }

    pub fn step(&mut self, playing: bool, buffering: bool, now_ms: u64, animate: bool) -> bool {
        let p_changed = self.plate.step(playing || buffering, now_ms, animate);
        let g_changed = self.glyph.step(playing, now_ms, animate);
        let loading = self.loading();
        let mut arc_changed = false;
        if loading > 0.01 && animate {
            if let Some(last) = self.arc_last_ms.replace(now_ms) {
                let dt = (now_ms.saturating_sub(last) as f32 / 1000.0).min(0.1);
                if dt > 0.0 {
                    // 对齐 MarkUI 1050ms 一圈的缓冲弧旋转速度。
                    self.arc_angle =
                        (self.arc_angle + dt * std::f32::consts::TAU / 1.05).rem_euclid(std::f32::consts::TAU);
                    arc_changed = true;
                }
            } else {
                arc_changed = true;
            }
        } else {
            self.arc_last_ms = None;
        }
        p_changed || g_changed || arc_changed
    }
}

pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct PlayButtonStyle {
    pub size: f32,
    pub icon_size: f32,
    pub bg: u32,
    pub fg: u32,
    pub shadow: (f32, f32, Color),
}

/// 绘制 Rclash/MarkUI 风格播放/暂停按钮：底盘圆角方↔圆旋转形变 + 三角↔双杠变形 + 缓冲外弧。
pub fn play_pause_button<S: 'static>(
    key: &'static str,
    label_text: &'static str,
    style: PlayButtonStyle,
    anim: PlayButtonAnim,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let PlayButtonStyle {
        size,
        icon_size,
        bg: bg_color,
        fg: fg_color,
        shadow,
    } = style;
    let roundness = anim.roundness();
    let pause = anim.pause();
    let loading = anim.loading();
    let arc_angle = anim.arc_angle();
    let square_r = size * 0.30;
    let glyph_t = smoothstep(0.10, 0.90, pause);
    let bg = Color::srgb(bg_color);
    let fg = Color::srgb(fg_color);

    let shape_canvas = rune::canvas_with(move |dims, _| {
        let w = dims[0];
        let h = dims[1];
        let cx = w * 0.5;
        let cy = h * 0.5;
        let half = size * 0.5;
        let r = square_r + (half - square_r) * roundness;
        let edge = half - r;
        let tan = edge + 0.552_284_8 * r;
        let turn = roundness * roundness * (2.0 - roundness) * std::f32::consts::FRAC_PI_2;
        let ang = roundness * std::f32::consts::PI;
        let pulse = 1.0 - 0.095 * ang.sin() - 0.022 * (2.0 * ang).sin();
        let (sin_t, cos_t) = turn.sin_cos();
        let xf = |x: f32, y: f32| -> [f32; 2] {
            let sx = x * pulse;
            let sy = y * pulse;
            [cx + sx * cos_t - sy * sin_t, cy + sx * sin_t + sy * cos_t]
        };

        let mut plate = Path::new().move_to(xf(-edge, -half));
        for (rx, ry) in [(1.0_f32, 0.0_f32), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
            let rot = |a: f32, b: f32| xf(a * rx - b * ry, a * ry + b * rx);
            plate = plate
                .line_to(rot(edge, -half))
                .cubic_to(rot(tan, -half), rot(half, -tan), rot(half, -edge));
        }
        plate = plate.close();

        // 播放三角形沿中线拆成对称左右两半，平滑开合为暂停双杠。
        let unit = icon_size / 28.0;
        let mix = |a: f32, b: f32| unit * (a + (b - a) * glyph_t - 14.0);
        let p = |x: f32, y: f32, u: f32, v: f32| [cx + mix(x, u), cy + mix(y, v)];
        let mirror = |pt: [f32; 2]| [pt[0], 2.0 * cy - pt[1]];
        let join = 3.5 + (14.0 - 9.4) * (12.0 - 3.5) / (24.5 - 9.4);
        let left = [
            p(6.0, 5.4, 4.0, 5.0),
            p(6.0, 1.6, 4.0, 3.0),
            p(9.4, 3.5, 6.0, 3.0),
            p(14.0, join, 9.0, 3.0),
            p(14.0, join, 11.0, 3.0),
            p(14.0, join, 11.0, 5.0),
        ];
        let right = [
            p(14.0, join, 17.0, 5.0),
            p(14.0, join, 17.0, 3.0),
            p(14.0, join, 19.0, 3.0),
            p(24.5, 12.0, 22.0, 3.0),
            p(26.0, 13.0, 24.0, 3.0),
            p(26.0, 14.0, 24.0, 5.0),
        ];
        let mut glyph = Path::new();
        for [a, ab, b, c, cd, d] in [left, right] {
            glyph = glyph
                .move_to(a)
                .quad_to(ab, b)
                .line_to(c)
                .quad_to(cd, d)
                .line_to(mirror(d))
                .quad_to(mirror(cd), mirror(c))
                .line_to(mirror(b))
                .quad_to(mirror(ab), mirror(a))
                .close();
        }

        let mut shape = Shape::new().fill_path(&plate, bg).fill_path(&glyph, fg);
        if loading > 0.01 {
            let arc_r = size * (22.0 / 64.0);
            let arc = Path::arc(
                [cx, cy],
                arc_r,
                arc_angle,
                arc_angle + std::f32::consts::PI * 1.5,
            );
            shape = shape.stroke_path(
                &arc,
                (size / 26.0).max(1.8),
                LineCap::Round,
                alpha(fg_color, loading),
            );
        }
        shape
    })
    .size(size, size);

    let radius = square_r + (size * 0.5 - square_r) * roundness;
    icon_button_base(key, label_text)
        .size(size, size)
        .radius(radius)
        .center()
        .hover_scale(1.04)
        .press_scale(0.93)
        .press_motion(Curve::tween(0.07, Easing::EASE_OUT), motion::POP)
        .shadow(shadow.0, shadow.1, shadow.2)
        .child(shape_canvas)
        .on_press(on_press)
}

/// 统一动效弹簧令牌（对齐 Rune motion tokens，避免零散手写参数）。
pub mod motion {
    use rune::Spring;
    pub const SNAP: Spring = Spring::new(0.22, 0.0);
    pub const SETTLE: Spring = Spring::new(0.28, 0.0);
    pub const REFLOW: Spring = Spring::new(0.34, 0.0);
    pub const POP: Spring = Spring::new(0.24, 0.14);
}

/// 为切换图标包裹轻量弹性缩放淡入淡出（点赞、播放/暂停、主题、循环模式）。
pub fn swap_icon(
    key: impl Into<String>,
    ic: &'static Icon,
    size: f32,
    color: u32,
    pop: bool,
) -> El {
    let mut wrap = el().key(key.into()).size(size, size).center().transition(
        Transition::scale(if pop { 0.62 } else { 0.78 }).combined(Transition::opacity()),
    );
    if pop {
        wrap = wrap.transition_motion(motion::POP, Curve::tween(0.10, Easing::EASE_IN));
    } else {
        wrap = wrap.transition_motion(
            Curve::tween(0.16, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_IN),
        );
    }
    wrap.child(icon_el(ic, size, color))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    /// 根据系统外观解析当前是否为深色模式。
    pub fn resolve_is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Dark => true,
            Self::Light => false,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn toggle_hint(self, zh: bool) -> String {
        let current = self.label(zh);
        let next = self.next().label(zh);
        if zh {
            format!("当前主题为{current}，点击切换到{next}")
        } else {
            format!("Current theme is {current}. Switch to {next}")
        }
    }

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::System, true) => "跟随系统",
            (Self::System, false) => "System",
            (Self::Light, true) => "浅色",
            (Self::Light, false) => "Light",
            (Self::Dark, true) => "深色",
            (Self::Dark, false) => "Dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub is_dark: bool,
    pub bg: u32,
    pub panel: u32,
    pub surface: u32,
    pub surface_alt: u32,
    pub text: u32,
    pub muted: u32,
    pub subtle: u32,
    pub accent: u32,
    pub accent_ink: u32,
    pub accent_fg: u32,
    pub border: u32,
    pub border_subtle: u32,
    pub danger: u32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode, system_dark: bool, accent_override: Option<u32>) -> Self {
        let is_dark = mode.resolve_is_dark(system_dark);
        let accent = accent_override.unwrap_or_else(|| AccentPreset::default().rgb(is_dark, None));
        let accent_ink = button_ink(accent);
        // 选中行和徽章叠加至多 16% 的强调色。以较低对比度的表面为准。
        let panel = if is_dark { 0x161615 } else { 0xf3f2ee };
        let surface_alt = if is_dark { 0x31302d } else { 0xe3e1da };
        let tinted = lerp_rgb(if is_dark { 0x232321 } else { panel }, accent, 0.16);
        let end = if is_dark { 0xffffff } else { 0 };
        let base = if crate::color::contrast(tinted, end) < crate::color::contrast(surface_alt, end)
        {
            tinted
        } else {
            surface_alt
        };
        let accent_fg = readable_accent(accent, base, is_dark);
        if is_dark {
            Self {
                is_dark: true,
                bg: 0x1b1b1a,
                panel,
                surface: 0x232321,
                surface_alt,
                text: 0xf0ede6,
                muted: 0xb8b5ac,
                subtle: 0xaca89e,
                accent,
                accent_ink,
                accent_fg,
                border: 0x31302d,
                border_subtle: 0x2a2926,
                danger: 0xff8888,
            }
        } else {
            Self {
                is_dark: false,
                bg: 0xfaf9f6,
                panel,
                surface: 0xffffff,
                surface_alt,
                text: 0x232321,
                muted: 0x5d5a53,
                subtle: 0x64615a,
                accent,
                accent_ink,
                accent_fg,
                border: 0xdfdcd3,
                border_subtle: 0xe3e1da,
                danger: 0xb32626,
            }
        }
    }

    pub fn accent_soft(&self, a: f32) -> Color {
        alpha(self.accent, a)
    }

    pub fn hover_bg(&self) -> Color {
        if self.is_dark {
            Color::srgba_u8(255, 255, 255, 14)
        } else {
            Color::srgba_u8(0, 0, 0, 10)
        }
    }

    pub fn active_row_bg(&self) -> Color {
        if self.is_dark {
            Color::srgba_u8(255, 255, 255, 20)
        } else {
            Color::srgba_u8(0, 0, 0, 14)
        }
    }

    pub fn active_tint_bg(&self) -> Color {
        self.accent_soft(if self.is_dark { 0.14 } else { 0.10 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    #[default]
    ZhCn,
    EnUs,
}

impl Locale {
    pub fn toggle(self) -> Self {
        match self {
            Self::ZhCn => Self::EnUs,
            Self::EnUs => Self::ZhCn,
        }
    }

    pub fn is_zh(self) -> bool {
        self == Self::ZhCn
    }
}

pub struct Strings {
    pub zh: bool,
    pub brand: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub replay: &'static str,
    pub retry: &'static str,
    pub loading: &'static str,
    pub timeline_label: &'static str,
    pub no_lyrics: &'static str,
    pub error_title: &'static str,
    pub error_hint: &'static str,
    pub local_file: &'static str,
    pub nav_home: &'static str,
    pub nav_player: &'static str,
    pub nav_library: &'static str,
    pub nav_artists: &'static str,
    pub nav_albums: &'static str,
    pub nav_folders: &'static str,
    pub nav_stats: &'static str,
    pub nav_liked: &'static str,
    pub nav_favorites: &'static str,
    pub nav_daily: &'static str,
    pub nav_cloud: &'static str,
    pub nav_download: &'static str,
    pub nav_streaming: &'static str,
    pub nav_search: &'static str,
    pub nav_playlists: &'static str,
    pub nav_queue: &'static str,
    pub nav_history: &'static str,
    pub nav_settings: &'static str,
    pub nav_onboarding: &'static str,
    pub group_discover: &'static str,
    pub group_personal: &'static str,
    pub group_playlists: &'static str,
    pub search_placeholder: &'static str,
    pub fullscreen_enter: &'static str,
    pub fullscreen_exit: &'static str,
    pub lang_toggle: &'static str,
    pub motion_on: &'static str,
    pub motion_off: &'static str,
    pub close: &'static str,
    pub empty_queue: &'static str,
    pub empty_history: &'static str,
    pub play_all: &'static str,
    pub add_to_queue: &'static str,
    pub load_demo_10k: &'static str,
    pub reset_local: &'static str,
}

impl Strings {
    pub fn tr(&self, zh: &'static str, en: &'static str) -> &'static str {
        if self.zh { zh } else { en }
    }

    pub const fn for_locale(locale: Locale) -> Self {
        match locale {
            Locale::ZhCn => Self {
                zh: true,
                brand: "Rplayer",
                play: "播放",
                pause: "暂停",
                replay: "重播",
                retry: "重试",
                loading: "加载中",
                timeline_label: "播放进度",
                no_lyrics: "暂无逐字歌词",
                error_title: "无法播放",
                error_hint: "请检查文件路径和音频格式后重试",
                local_file: "本地音频",
                nav_home: "首页",
                nav_player: "播放器",
                nav_library: "音乐库",
                nav_artists: "歌手",
                nav_albums: "专辑",
                nav_folders: "文件夹",
                nav_stats: "统计",
                nav_liked: "我喜欢的",
                nav_favorites: "我的收藏",
                nav_daily: "每日推荐",
                nav_cloud: "我的云盘",
                nav_download: "下载管理",
                nav_streaming: "媒体源",
                nav_search: "搜索",
                nav_playlists: "歌单",
                nav_queue: "播放队列",
                nav_history: "播放历史",
                nav_settings: "设置",
                nav_onboarding: "引导",
                group_discover: "发现与曲库",
                group_personal: "个人音乐",
                group_playlists: "我的歌单",
                search_placeholder: "搜索歌曲、歌手、专辑...",
                fullscreen_enter: "展开全屏播放器",
                fullscreen_exit: "收起",
                lang_toggle: "EN",
                motion_on: "动效：开",
                motion_off: "动效：关",
                close: "关闭",
                empty_queue: "播放队列为空",
                empty_history: "暂无播放历史",
                play_all: "播放全部",
                add_to_queue: "加入队列",
                load_demo_10k: "载入万首样本",
                reset_local: "恢复本地样本",
            },
            Locale::EnUs => Self {
                zh: false,
                brand: "Rplayer",
                play: "Play",
                pause: "Pause",
                replay: "Replay",
                retry: "Retry",
                loading: "Loading",
                timeline_label: "Playback progress",
                no_lyrics: "No synced lyrics",
                error_title: "Playback error",
                error_hint: "Check the file path and audio format, then retry",
                local_file: "Local audio",
                nav_home: "Home",
                nav_player: "Player",
                nav_library: "Library",
                nav_artists: "Artists",
                nav_albums: "Albums",
                nav_folders: "Folders",
                nav_stats: "Stats",
                nav_liked: "Liked",
                nav_favorites: "Favorites",
                nav_daily: "Daily",
                nav_cloud: "Cloud",
                nav_download: "Downloads",
                nav_streaming: "Streaming",
                nav_search: "Search",
                nav_playlists: "Playlists",
                nav_queue: "Queue",
                nav_history: "History",
                nav_settings: "Settings",
                nav_onboarding: "Welcome",
                group_discover: "DISCOVER & LIBRARY",
                group_personal: "YOUR MUSIC",
                group_playlists: "PLAYLISTS",
                search_placeholder: "Search tracks, artists, albums...",
                fullscreen_enter: "Open full player",
                fullscreen_exit: "Collapse",
                lang_toggle: "中",
                motion_on: "Motion: On",
                motion_off: "Motion: Off",
                close: "Close",
                empty_queue: "Queue is empty",
                empty_history: "No play history yet",
                play_all: "Play all",
                add_to_queue: "Add to queue",
                load_demo_10k: "Load 10k demo",
                reset_local: "Local samples",
            },
        }
    }
}

/// 统一响应式断点（对齐旧版 `max-width: 768px` 与桌面分栏阈值，同时为移动端与窄窗口做准备）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutClass {
    /// 移动端 / 超窄窗口（< 768px）
    Compact,
    /// 平板 / 窄桌面（768px..1024px）
    Tablet,
    /// 标准桌面（1024px..1440px）
    Desktop,
    /// 宽屏桌面（>= 1440px）
    Wide,
}

impl LayoutClass {
    pub const COMPACT_MAX: f32 = 768.0;
    pub const TABLET_MAX: f32 = 1024.0;
    pub const DESKTOP_MAX: f32 = 1440.0;

    pub fn from_viewport(usable_width: f32) -> Self {
        if usable_width < Self::COMPACT_MAX {
            Self::Compact
        } else if usable_width < Self::TABLET_MAX {
            Self::Tablet
        } else if usable_width < Self::DESKTOP_MAX {
            Self::Desktop
        } else {
            Self::Wide
        }
    }

    pub fn is_mobile(self) -> bool {
        self == Self::Compact
    }

    pub fn is_tablet(self) -> bool {
        self == Self::Tablet
    }

    pub fn page_pad_x(self) -> f32 {
        match self {
            Self::Compact => 14.0,
            Self::Tablet => 20.0,
            Self::Desktop => 28.0,
            Self::Wide => 32.0,
        }
    }

    pub fn page_max_w(self) -> f32 {
        match self {
            Self::Wide => 1320.0,
            _ => 1220.0,
        }
    }
}

/// 等价于旧版 `CoverList.vue` 的 auto-fill 列数计算。
pub fn grid_cols(
    content_w: f32,
    min_card_w: f32,
    gap: f32,
    min_cols: usize,
    max_cols: usize,
) -> usize {
    if content_w <= 0.0 {
        return min_cols.max(1);
    }
    let raw = ((content_w + gap) / (min_card_w + gap)).floor() as usize;
    raw.clamp(min_cols.max(1), max_cols.max(min_cols.max(1)))
}

/// 根据容器宽度、列数与间距计算均分卡片宽度。
pub fn grid_card_w(content_w: f32, cols: usize, gap: f32) -> f32 {
    let c = cols.max(1) as f32;
    ((content_w - gap * (c - 1.0)) / c).max(96.0)
}

/// 保证弹窗宽度不会溢出窄视口。
pub fn clamp_modal_width(viewport_w: f32, preferred: f32) -> f32 {
    preferred.min((viewport_w - 32.0).max(260.0))
}

pub fn label(value: &str, size: f32, weight: f32, rgb: u32) -> El {
    text(value.to_owned())
        .font(TextStyle::new(size, weight))
        .color(Color::srgb(rgb))
}

/// 等宽数字标签，避免播放器时间与列表序号在跳动时发生宽度抖动。
pub fn tabular_label(value: &str, size: f32, weight: f32, rgb: u32) -> El {
    text(value.to_owned())
        .font(TextStyle::new(size, weight))
        .font_features([(*b"tnum", 1)])
        .color(Color::srgb(rgb))
}

pub fn label_color(value: &str, size: f32, weight: f32, color: Color) -> El {
    text(value.to_owned())
        .font(TextStyle::new(size, weight))
        .color(color)
}

/// 统一按压微反馈曲线：按下迅速跟手，松开干净回弹。
pub fn apply_press_feel(el_node: El) -> El {
    el_node
        .press_scale(0.95)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
}

/// 播放中三柱等化律动指示器（基于 Rune 原生共享时钟，零视图重建开销）。
pub fn playing_eq_bars(color: u32, playing: bool) -> El {
    const BAR_A: [Beat; 3] = [
        Beat::new(0.0).scale(1.0).opacity(0.95),
        Beat::new(0.32)
            .scale(0.45)
            .opacity(0.75)
            .easing(Easing::EASE_IN_OUT),
        Beat::new(0.64)
            .scale(1.0)
            .opacity(0.95)
            .easing(Easing::EASE_IN_OUT),
    ];
    const BAR_B: [Beat; 3] = [
        Beat::new(0.0).scale(0.55).opacity(0.8),
        Beat::new(0.28)
            .scale(1.0)
            .opacity(1.0)
            .easing(Easing::EASE_IN_OUT),
        Beat::new(0.58)
            .scale(0.55)
            .opacity(0.8)
            .easing(Easing::EASE_IN_OUT),
    ];
    const BAR_C: [Beat; 3] = [
        Beat::new(0.0).scale(0.85).opacity(0.9),
        Beat::new(0.36)
            .scale(0.38)
            .opacity(0.72)
            .easing(Easing::EASE_IN_OUT),
        Beat::new(0.72)
            .scale(0.85)
            .opacity(0.9)
            .easing(Easing::EASE_IN_OUT),
    ];
    let make_bar = |h: f32, frames: &'static [Beat], resting: f32| {
        let mut bar = el()
            .w(2.5)
            .h(h)
            .origin(0.5, 1.0)
            .radius(1.25)
            .fill(Color::srgb(color));
        if playing {
            bar = bar.sequence(Sequence::new(frames).repeating());
        } else {
            bar = bar.scale_xy(1.0, resting);
        }
        bar
    };
    row()
        .h(14.0)
        .gap(2.0)
        .items_end()
        .justify_center()
        .child(make_bar(12.0, &BAR_A, 0.45))
        .child(make_bar(14.0, &BAR_B, 0.7))
        .child(make_bar(10.0, &BAR_C, 0.5))
}

pub fn icon_el(ic: &'static Icon, size: f32, color: u32) -> El {
    icon(ic, size).color(Color::srgb(color))
}

pub fn timestamp(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn format_duration_ms(ms: u64) -> String {
    timestamp(ms / 1000)
}

pub fn icon_button_base(key: impl Into<String>, action: impl Into<String>) -> El {
    let action = action.into();
    el().key(key.into())
        .role("button")
        .label(action.clone())
        .help(action)
        .focusable(true)
}

/// 圆形/方圆角图标按钮，带柔和悬停与轻快按压回弹反馈。
pub fn icon_btn(
    key: impl Into<String>,
    ic: &'static Icon,
    aria: impl Into<String>,
    size: f32,
    icon_size: f32,
    fg: u32,
    hover_bg: Color,
) -> El {
    apply_press_feel(
        icon_button_base(key, aria)
            .size(size, size)
            .radius(size * 0.5)
            .center()
            .hover_fill(hover_bg)
            .child(icon_el(ic, icon_size, fg)),
    )
}

pub struct PillStyle {
    pub bg: Color,
    pub fg: u32,
    pub border: Option<Color>,
}

impl Palette {
    pub fn primary_pill(self) -> PillStyle {
        PillStyle {
            bg: Color::srgb(self.accent),
            fg: self.accent_ink,
            border: None,
        }
    }

    pub fn secondary_pill(self) -> PillStyle {
        PillStyle {
            bg: Color::srgb(self.surface_alt),
            fg: self.text,
            border: None,
        }
    }
}

/// 胶囊动作按钮（带可选左侧图标）。
pub fn pill_btn<S: 'static>(
    key: impl Into<String>,
    ic: Option<&'static Icon>,
    title: &str,
    height: f32,
    px: f32,
    PillStyle { bg, fg, border }: PillStyle,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let mut r = row()
        .key(key.into())
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .h(height)
        .px(px)
        .gap(6.0)
        .radius(height * 0.5)
        .items_center()
        .justify_center()
        .fill(bg)
        .hover_brightness(1.06);
    if let Some(bc) = border {
        r = r.border(1.0, bc);
    }
    if let Some(ic) = ic {
        r = r.child(icon_el(ic, 14.0, fg));
    }
    apply_press_feel(r.child(label(title, 13.0, 500.0, fg))).on_press(on_press)
}

pub fn action_button<S: 'static>(
    key: &'static str,
    title: &str,
    width: f32,
    height: f32,
    bg: u32,
    fg: u32,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    apply_press_feel(
        el().key(key)
            .role("button")
            .label(title.to_owned())
            .focusable(true)
            .size(width, height)
            .radius(height * 0.5)
            .center()
            .fill(Color::srgb(bg))
            .hover_brightness(1.06)
            .child(label(title, 13.0, 600.0, fg)),
    )
    .on_press(on_press)
}

pub fn nav_pill<S: 'static>(
    key: &'static str,
    title: &str,
    active: bool,
    palette: Palette,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let (bg, fg) = if active {
        (Color::srgb(palette.accent), palette.accent_ink)
    } else {
        (Color::srgb(palette.surface_alt), palette.muted)
    };
    apply_press_feel(
        el().key(key)
            .role("tab")
            .label(title.to_owned())
            .focusable(true)
            .px(12.0)
            .py(6.0)
            .radius(14.0)
            .fill(bg)
            .hover_brightness(1.05)
            .child(label(title, 12.5, if active { 600.0 } else { 500.0 }, fg)),
    )
    .on_press(on_press)
}

/// 精致小徽章（用于来源 LOCAL / 格式 WAV / 音质 SQ / 数量角标）。
pub fn badge(text_val: &str, bg: Color, fg: u32, border: Option<Color>) -> El {
    let mut b = row()
        .h(20.0)
        .px(7.0)
        .radius(6.0)
        .items_center()
        .fill(bg)
        .child(label(text_val, 10.5, 600.0, fg));
    if let Some(bc) = border {
        b = b.border(1.0, bc);
    }
    b
}

/// 侧边栏菜单项：使用共享元素滑动底色胶囊代替单侧竖条，切换页面时自然平滑过渡。
pub fn sidebar_item(
    key: impl Into<String>,
    ic: &'static Icon,
    title: &str,
    active: bool,
    collapsed: bool,
    palette: Palette,
    trailing: Option<El>,
) -> El {
    let fg = if active {
        palette.accent_fg
    } else {
        palette.muted
    };
    let text_fg = if active { palette.text } else { palette.muted };
    let mut item = row()
        .key(key.into())
        .role("tab")
        .label(title.to_owned())
        .focusable(true)
        .h(32.0)
        .w_full()
        .px(if collapsed { 0.0 } else { 10.0 })
        .gap(9.0)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .justify_between()
        .press_scale(0.98)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
        .hover_fill(if active {
            Color::TRANSPARENT
        } else {
            palette.hover_bg()
        });
    if active {
        item = item.child(
            el().key("sidebar-active-bg")
                .matched("sidebar-active-pill")
                .matched_in_place()
                .matched_motion(motion::SNAP)
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(8.0)
                .continuous_corners()
                .fill(palette.active_row_bg()),
        );
    }
    if collapsed {
        item.justify_center().child(icon_el(ic, 17.0, fg))
    } else {
        let left = row()
            .gap(9.0)
            .items_center()
            .grow(1.0)
            .min_w(0.0)
            .child(icon_el(ic, 15.5, fg))
            .child(label(title, 13.0, if active { 600.0 } else { 500.0 }, text_fg).max_lines(1));
        if let Some(t) = trailing {
            item = item.child(left).child(t);
        } else {
            item = item.child(left);
        }
        item
    }
}

/// 区块标题行（上方留白大于下方，强化节奏与扫描效率）。
pub fn section_header(
    title: &str,
    subtitle: Option<&str>,
    trailing: Option<El>,
    palette: Palette,
) -> El {
    let mut left = row().gap(10.0).items_center();
    left = left.child(label(title, 18.0, 650.0, palette.text));
    if let Some(sub) = subtitle {
        left = left.child(label(sub, 12.5, 400.0, palette.subtle));
    }
    let mut r = row().w_full().items_center().justify_between().child(left);
    if let Some(t) = trailing {
        r = r.child(t);
    }
    r
}

/// 封面容器：优先渲染真实缓存图片，缺失时以半透明主题色轻衬图标，底色随所在行变化。
pub fn cover_art(
    size: f32,
    radius: f32,
    image: Option<&rune::Image>,
    accent: u32,
    circular: bool,
) -> El {
    let r = if circular { size * 0.5 } else { radius };
    let box_el = el()
        .size(size, size)
        .radius(r)
        .continuous_corners()
        .clip_rounded(r);
    // 失败时也由当前元素持有句柄，避免每次重绘都重发同一请求。
    let box_el = if let Some(img) = image {
        let with_image = box_el.pixels(img.pixels());
        if img.error().is_none() {
            return with_image;
        }
        with_image
    } else {
        box_el
    };
    let glyph_size = (size * 0.30).clamp(13.0, 42.0);
    box_el.fill(alpha(accent, 0.095)).center().child(
        icon(
            if circular {
                &crate::icons::USER
            } else if size >= 96.0 {
                &crate::icons::DISC_3
            } else {
                &crate::icons::MUSIC_2
            },
            glyph_size,
        )
        .color(alpha(accent, 0.66)),
    )
}

/// 开放画布式歌单/专辑/歌手卡片：无冗余外框，悬停时仅封面轻盈微缩放。
pub fn cover_card<S: 'static>(
    key: impl Into<String>,
    title: &str,
    subtitle: &str,
    circular: bool,
    width: f32,
    palette: Palette,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    cover_card_img(key, title, subtitle, None, circular, width, palette).on_press(on_press)
}

pub fn cover_card_img(
    key: impl Into<String>,
    title: &str,
    subtitle: &str,
    image: Option<&rune::Image>,
    circular: bool,
    width: f32,
    palette: Palette,
) -> El {
    let radius = if circular { width * 0.5 } else { 10.0 };
    let art = el()
        .size(width, width)
        .radius(radius)
        .continuous_corners()
        .clip_rounded(radius)
        .shadow(
            4.0,
            14.0,
            Color::srgba_u8(0, 0, 0, if palette.is_dark { 52 } else { 22 }),
        )
        .child(
            cover_art(width, radius, image, palette.accent_fg, circular)
                .group_scale(1.04)
                .group_motion(
                    Curve::tween(0.22, Easing::EASE_OUT),
                    Curve::tween(0.26, Easing::EASE_OUT),
                ),
        );
    let title_align = if circular {
        col().w(width).gap(2.0).items_center()
    } else {
        col().w(width).gap(2.0)
    };
    col()
        .key(key.into())
        .role("button")
        .label(format!("{title} - {subtitle}"))
        .focusable(true)
        .hover_group()
        .press_scale(0.98)
        .press_motion(Curve::tween(0.09, Easing::EASE_OUT), motion::SNAP)
        .w(width)
        .gap(9.0)
        .items_center()
        .child(art)
        .child(
            title_align
                .child(
                    label(title, 13.0, 550.0, palette.text)
                        .w(width)
                        .max_lines(1),
                )
                .child(
                    label(subtitle, 11.5, 400.0, palette.muted)
                        .w(width)
                        .max_lines(1),
                ),
        )
}

pub fn like_action(zh: bool, liked: bool) -> &'static str {
    match (zh, liked) {
        (true, true) => "取消喜欢",
        (true, false) => "喜欢",
        (false, true) => "Unlike",
        (false, false) => "Like",
    }
}

pub struct SongRowProps<'a> {
    pub key: String,
    pub index: usize,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub format: &'a str,
    pub duration_ms: u64,
    pub image: Option<&'a rune::Image>,
    pub active: bool,
    pub playing: bool,
    pub liked: bool,
    pub zh: bool,
    pub width: f32,
}

/// 播放区和行尾红心是并列按钮，避免点击红心时同时触发播放。
pub fn song_row<S: 'static>(
    props: SongRowProps<'_>,
    palette: Palette,
    on_press: impl Fn(&mut S) + 'static,
    on_like: impl Fn(&mut S) + 'static,
) -> El {
    let bg = if props.active {
        palette.active_row_bg()
    } else {
        Color::TRANSPARENT
    };
    let title_color = if props.active {
        palette.accent_fg
    } else {
        palette.text
    };
    let compact_row = props.width < 460.0;
    let gap = if compact_row { 9.0 } else { 12.0 };
    let mut r = row()
        .role("button")
        .label(format!("{} - {}", props.title, props.artist))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pl(if compact_row { 8.0 } else { 12.0 })
        .gap(gap)
        .items_center()
        .press_scale(0.992)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP);

    // 序号 / 律动等化指示
    let idx_w = if compact_row { 20.0 } else { 26.0 };
    let indicator = if props.active {
        playing_eq_bars(palette.accent_fg, props.playing)
    } else {
        tabular_label(
            &format!("{:02}", props.index + 1),
            if compact_row { 11.0 } else { 12.0 },
            500.0,
            palette.subtle,
        )
    };
    let action_icon = if props.active && props.playing {
        &crate::icons::PAUSE_FILLED
    } else {
        &crate::icons::PLAY_FILLED
    };
    let idx_cell = el()
        .size(idx_w, 26.0)
        .center()
        .child(indicator.group_opacity(1.0, 0.0))
        .child(
            el().key(format!("{}-play-icon", props.key))
                .absolute(0.0, 0.0)
                .size(idx_w, 26.0)
                .center()
                .group_opacity(0.0, 1.0)
                .child(icon_el(action_icon, 17.0, palette.accent_fg)),
        );
    r = r
        .child(idx_cell)
        .child(cover_art(36.0, 7.0, props.image, palette.accent_fg, false))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .clip_rounded(0.0)
                .gap(2.0)
                .child(
                    label(
                        props.title,
                        13.5,
                        if props.active { 600.0 } else { 500.0 },
                        title_color,
                    )
                    .w_full()
                    .max_lines(1),
                )
                .child(
                    label(props.artist, 11.5, 400.0, palette.muted)
                        .w_full()
                        .max_lines(1),
                ),
        );

    if props.width >= 560.0 {
        let album_w = (props.width * 0.24).clamp(110.0, 210.0);
        r = r.child(
            el().w(album_w).clip_rounded(0.0).child(
                label(props.album, 12.5, 400.0, palette.muted)
                    .w(album_w)
                    .max_lines(1),
            ),
        );
    }

    if props.width >= 460.0 && !props.format.is_empty() {
        r = r.child(badge(
            props.format,
            Color::srgb(palette.surface_alt),
            palette.muted,
            Some(Color::srgb(palette.border_subtle)),
        ));
    }

    let action = like_action(props.zh, props.liked);
    let heart = icon_btn(
        format!("{}-like", props.key),
        if props.liked {
            &crate::icons::HEART_FILLED
        } else {
            &crate::icons::HEART
        },
        format!("{action} · {}", props.title),
        36.0,
        16.0,
        if props.liked {
            palette.accent_fg
        } else {
            palette.muted
        },
        palette.accent_soft(0.12),
    )
    .on_press(on_like);
    let play = r
        .child(el().w(if compact_row { 38.0 } else { 44.0 }).child(
            row().w_full().justify_end().child(tabular_label(
                &timestamp(props.duration_ms / 1000),
                if compact_row { 11.0 } else { 12.0 },
                500.0,
                palette.subtle,
            )),
        ))
        .on_press(on_press);

    row()
        .key(props.key)
        .hover_group()
        .w(props.width)
        .h(if compact_row { 56.0 } else { 52.0 })
        .pr(if compact_row { 4.0 } else { 8.0 })
        .gap(gap)
        .radius(8.0)
        .continuous_corners()
        .items_center()
        .fill(bg)
        .hover_fill(if props.active { bg } else { palette.hover_bg() })
        .child(play)
        .child(heart)
}

/// 精致进度条：保留 `key("timeline")` 和 `live_width(progress)`，悬停时浮现柔和滑块指示。
pub fn seek_bar<S: 'static>(
    width: f32,
    height: f32,
    track_h: f32,
    progress: &Live<f32>,
    aria_label: &str,
    palette: Palette,
    on_drag: impl Fn(&mut S, f32, Phase, bool) + 'static,
) -> El {
    let y = (height - track_h) * 0.5;
    let thumb_size = (track_h + 7.0).clamp(10.0, 13.0);
    el().key("timeline")
        .role("slider")
        .label(aria_label.to_owned())
        .help(aria_label)
        .hover_group()
        .size(width, height)
        .child(
            el().absolute(0.0, y)
                .size(width, track_h)
                .radius(track_h * 0.5)
                .fill(Color::srgba_u8(
                    if palette.is_dark { 255 } else { 0 },
                    if palette.is_dark { 255 } else { 0 },
                    if palette.is_dark { 255 } else { 0 },
                    if palette.is_dark { 36 } else { 26 },
                )),
        )
        .child(
            row()
                .absolute(0.0, y)
                .h(track_h)
                .live_width(progress)
                .items_center()
                .justify_end()
                .radius(track_h * 0.5)
                .fill(Color::srgb(palette.accent_fg))
                .child(
                    el().size(thumb_size, thumb_size)
                        .mr(-thumb_size * 0.5)
                        .radius(thumb_size * 0.5)
                        .fill(Color::srgb(if palette.is_dark {
                            0xfafafa
                        } else {
                            palette.accent_fg
                        }))
                        .shadow(1.0, 4.0, Color::srgba_u8(0, 0, 0, 56))
                        .group_opacity(0.0, 1.0)
                        .group_scale(1.15)
                        .group_motion(
                            Curve::tween(0.14, Easing::EASE_OUT),
                            Curve::tween(0.16, Easing::EASE_OUT),
                        ),
                ),
        )
        .on_drag(move |state: &mut S, drag, _| {
            on_drag(state, drag.x, drag.phase, drag.cancelled());
        })
}

/// 音量滑块（悬停时滑块圆点轻柔放大）。
pub fn volume_bar<S: 'static>(
    width: f32,
    volume: f32,
    action: &str,
    palette: Palette,
    on_drag: impl Fn(&mut S, f32) + 'static,
) -> El {
    let v = volume.clamp(0.0, 1.0);
    el().key("volume-bar")
        .role("slider")
        .label(action.to_owned())
        .help(action)
        .hover_group()
        .size(width, 24.0)
        .child(
            el().absolute(0.0, 10.0)
                .size(width, 4.0)
                .radius(2.0)
                .fill(Color::srgb(palette.border)),
        )
        .child(
            el().absolute(0.0, 10.0)
                .size((width * v).max(0.0), 4.0)
                .radius(2.0)
                .fill(Color::srgb(palette.accent_fg)),
        )
        .child(
            el().absolute((width * v - 5.0).clamp(0.0, (width - 10.0).max(0.0)), 7.0)
                .size(10.0, 10.0)
                .radius(5.0)
                .fill(Color::srgb(if palette.is_dark {
                    0xffffff
                } else {
                    palette.accent_fg
                }))
                .shadow(1.0, 4.0, Color::srgba_u8(0, 0, 0, 52))
                .group_scale(1.22)
                .group_motion(
                    Curve::tween(0.14, Easing::EASE_OUT),
                    Curve::tween(0.16, Easing::EASE_OUT),
                ),
        )
        .on_drag(move |state: &mut S, drag, _| {
            on_drag(state, (drag.x / width).clamp(0.0, 1.0));
        })
}

/// 分段切换标签条（单一柔和底色，避免冗余边框叠加）。
pub fn segmented_tabs(children: Vec<El>, palette: Palette) -> El {
    let mut r = row()
        .h(34.0)
        .px(3.0)
        .gap(2.0)
        .radius(10.0)
        .continuous_corners()
        .items_center()
        .fill(Color::srgb(palette.surface_alt));
    for c in children {
        r = r.child(c);
    }
    r
}

pub fn seg_tab<S: 'static>(
    key: impl Into<String>,
    group: &'static str,
    title: &str,
    active: bool,
    palette: Palette,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let mut tab = el()
        .key(key.into())
        .role("tab")
        .label(title.to_owned())
        .focusable(true)
        .h(26.0)
        .px(12.0)
        .radius(7.0)
        .continuous_corners()
        .center()
        .press_scale(0.96)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP);
    if active {
        tab = tab.child(
            el().key(format!("{group}-active-pill"))
                .matched(group)
                .matched_in_place()
                .matched_motion(motion::SNAP)
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(7.0)
                .continuous_corners()
                .fill(Color::srgb(palette.surface))
                .shadow(
                    1.0,
                    3.0,
                    Color::srgba_u8(0, 0, 0, if palette.is_dark { 36 } else { 18 }),
                ),
        );
    }
    tab.child(label(
        title,
        12.5,
        if active { 600.0 } else { 500.0 },
        if active { palette.text } else { palette.muted },
    ))
    .on_press(on_press)
}

/// 设置项分组卡片。
pub fn setting_card(title: &str, rows: Vec<El>, palette: Palette) -> El {
    let mut card = col()
        .w_full()
        .radius(12.0)
        .continuous_corners()
        .fill(Color::srgb(palette.surface))
        .border(1.0, Color::srgb(palette.border_subtle));
    for (idx, item) in rows.into_iter().enumerate() {
        let wrapped = if idx > 0 {
            item.border_sides([1.0, 0.0, 0.0, 0.0], Color::srgb(palette.border_subtle))
        } else {
            item
        };
        card = card.child(wrapped);
    }
    col()
        .w_full()
        .gap(8.0)
        .child(label(title, 13.0, 600.0, palette.muted))
        .child(card)
}

pub fn setting_row(title: &str, desc: &str, control: El, palette: Palette) -> El {
    let mut text = col()
        .grow(1.0)
        .min_w(122.0)
        .gap(3.0)
        .child(label(title, 13.5, 500.0, palette.text).wrap());
    if !desc.is_empty() {
        text = text.child(label(desc, 12.0, 400.0, palette.muted).wrap());
    }
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .flex_wrap()
        .items_center()
        .justify_between()
        .child(text)
        .child(control)
}

/// 切换开关组件：圆点通过共享元素弹簧平滑滑移。
pub fn switch_btn<S: 'static>(
    key: &'static str,
    on: bool,
    aria: &str,
    palette: Palette,
    on_press: impl Fn(&mut S) + 'static,
) -> El {
    let thumb_id = format!("switch-thumb-{key}");
    el().key(key)
        .role("switch")
        .checked(on)
        .label(aria.to_owned())
        .focusable(true)
        .press_scale(0.95)
        .press_motion(Curve::tween(0.08, Easing::EASE_OUT), motion::SNAP)
        .size(44.0, 24.0)
        .radius(12.0)
        .fill(Color::srgb(if on { palette.accent } else { palette.muted }))
        .child(
            el().key(thumb_id.clone())
                .matched(thumb_id)
                .matched_in_place()
                .matched_motion(motion::POP)
                .absolute(if on { 22.0 } else { 2.0 }, 2.0)
                .size(20.0, 20.0)
                .radius(10.0)
                .fill(Color::srgb(if on {
                    palette.accent_ink
                } else {
                    palette.surface
                }))
                .shadow(1.0, 3.0, Color::srgba_u8(0, 0, 0, 42)),
        )
        .on_press(on_press)
}

/// 精致空态块。
pub fn empty_state(
    ic: &'static Icon,
    title: &str,
    desc: &str,
    action: Option<El>,
    palette: Palette,
) -> El {
    let mut c = col()
        .w_full()
        .py(48.0)
        .gap(12.0)
        .center()
        .child(
            el().size(56.0, 56.0)
                .radius(28.0)
                .center()
                .fill(palette.accent_soft(0.12))
                .child(icon_el(ic, 24.0, palette.accent_fg)),
        )
        .child(label(title, 15.5, 600.0, palette.text))
        .child(label(desc, 12.5, 400.0, palette.muted));
    if let Some(btn) = action {
        c = c.child(btn);
    }
    c
}

/// 统一弹窗外框（柔光暗罩淡入 + 卡片轻缩放浮现）。
pub fn modal_shell<S: 'static>(
    title: &str,
    width: f32,
    body: El,
    palette: Palette,
    on_close: impl Fn(&mut S) + 'static,
) -> El {
    el().key("modal-backdrop")
        .role("dialog")
        .label(title.to_owned())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(Color::srgba_u8(
            0,
            0,
            0,
            if palette.is_dark { 142 } else { 96 },
        ))
        .transition(Transition::opacity())
        .transition_motion(
            Curve::tween(0.16, Easing::EASE_OUT),
            Curve::tween(0.12, Easing::EASE_IN),
        )
        .child(
            col()
                .key("modal-card")
                .w(width)
                .pt(18.0)
                .pr(20.0)
                .pb(20.0)
                .pl(20.0)
                .gap(16.0)
                .radius(16.0)
                .continuous_corners()
                .fill(Color::srgb(palette.surface))
                .shadow(
                    20.0,
                    48.0,
                    Color::srgba_u8(0, 0, 0, if palette.is_dark { 112 } else { 42 }),
                )
                .transition(
                    Transition::scale(0.96)
                        .combined(Transition::offset(0.0, 10.0))
                        .combined(Transition::opacity()),
                )
                .transition_motion(
                    Curve::tween(0.20, Easing::EASE_OUT),
                    Curve::tween(0.13, Easing::EASE_IN),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(label(title, 16.5, 600.0, palette.text))
                        .child(
                            icon_btn(
                                "modal-close",
                                &crate::icons::CLOSE,
                                "关闭",
                                30.0,
                                16.0,
                                palette.muted,
                                palette.hover_bg(),
                            )
                            .on_press(on_close),
                        ),
                )
                .child(body),
        )
}

pub fn modal_card<S: 'static>(
    title: &str,
    body_text: &str,
    close_label: &str,
    viewport_w: f32,
    palette: Palette,
    on_close: impl Fn(&mut S) + 'static,
) -> El {
    let close = std::rc::Rc::new(on_close);
    let close_footer = close.clone();
    modal_shell(
        title,
        clamp_modal_width(viewport_w, 380.0),
        col()
            .w_full()
            .gap(16.0)
            .child(label(body_text, 13.5, 400.0, palette.muted).w_full().wrap())
            .child(row().w_full().justify_end().child(action_button(
                "modal-confirm-close",
                close_label,
                88.0,
                34.0,
                palette.accent,
                palette.accent_ink,
                move |s: &mut S| close_footer(s),
            ))),
        palette,
        move |s: &mut S| close(s),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_button_anim_morphs_shows_buffering_arc_and_snaps_when_reduced() {
        let mut anim = PlayButtonAnim::new(false);
        assert_eq!(anim.roundness(), 0.0);
        assert_eq!(anim.pause(), 0.0);
        assert_eq!(anim.loading(), 0.0);

        // 开始缓冲：底盘先转向圆，图标保持播放态，外弧渐现。
        anim.step(false, true, 0, true);
        anim.step(false, true, 160, true);
        assert!(anim.roundness() > anim.pause());
        assert!(anim.loading() > 0.05);
        assert!(anim.arc_angle() > 0.0);

        // 播放就绪后连跑直到稳态。
        for t in (180..=2000).step_by(20) {
            anim.step(true, false, t, true);
        }
        assert!((anim.roundness() - 1.0).abs() < 0.01);
        assert!((anim.pause() - 1.0).abs() < 0.01);
        assert!(anim.loading() < 0.01);

        // 关闭动效时立即落位。
        anim.step(false, false, 2020, false);
        assert_eq!(anim.roundness(), 0.0);
        assert_eq!(anim.pause(), 0.0);
        assert!(!anim.is_animating());
    }
}
