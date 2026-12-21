//! 动态取色、主题强调色预设与流体背景插值。优先采样小尺寸封面，关闭动效时退回静态背景。

use rune::Color;

pub const DEFAULT_PRIMARY: u32 = 0x3d6599;
pub const DARK_PRIMARY: u32 = 0x729bd1;

pub fn contrast(a: u32, b: u32) -> f32 {
    fn luminance(rgb: u32) -> f32 {
        let linear = |shift: u32| {
            let c = ((rgb >> shift) & 255) as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    }
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// 优先用暖纸和暖炭。中等亮度的封面色可能需要纯黑或纯白才能达到 4.5。
pub fn button_ink(bg: u32) -> u32 {
    [0xfaf9f6, 0x1b1b1a, 0x000000, 0xffffff]
        .into_iter()
        .find(|&fg| contrast(fg, bg) >= 4.5)
        .unwrap_or(0xffffff)
}

/// 只调整作为文字或图形的前景，保留按钮、色点和氛围背景的原色。
pub fn readable_accent(accent: u32, bg: u32, dark: bool) -> u32 {
    let end = if dark { 0xffffff } else { 0 };
    for step in 0..20 {
        let fg = lerp_rgb(accent, end, step as f32 / 20.0);
        if contrast(fg, bg) >= 4.5 {
            return fg;
        }
    }
    end
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccentPreset {
    #[default]
    Cerulean,
    Terracotta,
    Crimson,
    Indigo,
    Teal,
    Cover,
}

impl AccentPreset {
    pub const ALL: [Self; 6] = [
        Self::Cerulean,
        Self::Terracotta,
        Self::Crimson,
        Self::Indigo,
        Self::Teal,
        Self::Cover,
    ];

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Cerulean, true) => "霁蓝",
            (Self::Cerulean, false) => "Cerulean",
            (Self::Terracotta, true) => "陶土橙",
            (Self::Terracotta, false) => "Terracotta",
            (Self::Crimson, true) => "绯红",
            (Self::Crimson, false) => "Crimson",
            (Self::Indigo, true) => "靛蓝",
            (Self::Indigo, false) => "Indigo",
            (Self::Teal, true) => "翡翠",
            (Self::Teal, false) => "Teal",
            (Self::Cover, true) => "跟随封面",
            (Self::Cover, false) => "Cover",
        }
    }

    pub fn rgb(self, dark: bool, cover: Option<u32>) -> u32 {
        match self {
            Self::Cerulean => {
                if dark {
                    DARK_PRIMARY
                } else {
                    DEFAULT_PRIMARY
                }
            }
            Self::Terracotta => 0xd97757,
            Self::Crimson => 0xe11d48,
            Self::Indigo => 0x6366f1,
            Self::Teal => 0x0d9488,
            Self::Cover => cover.unwrap_or_else(|| Self::Cerulean.rgb(dark, None)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverPalette {
    pub accent: u32,
    pub bg_primary: u32,
    pub bg_secondary: u32,
}

impl Default for CoverPalette {
    fn default() -> Self {
        Self {
            accent: DEFAULT_PRIMARY,
            bg_primary: 0x141a23,
            bg_secondary: 0x1e3047,
        }
    }
}

/// 生成带透明度的 sRGB 颜色，避免各视图重复拆位。
pub fn alpha(rgb: u32, a: f32) -> Color {
    let r = ((rgb >> 16) & 0xff) as u8;
    let g = ((rgb >> 8) & 0xff) as u8;
    let b = (rgb & 0xff) as u8;
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::srgba_u8(r, g, b, a)
}

/// 从 RGBA8 像素缓冲区按步长采样主色，避免在主线程遍历全部像素。
pub fn extract_palette_rgba(rgba: &[u8]) -> CoverPalette {
    if rgba.len() < 4 {
        return CoverPalette::default();
    }
    let pixel_count = rgba.len() / 4;
    let stride = (pixel_count / 256).max(1);
    let mut sum_r: u64 = 0;
    let mut sum_g: u64 = 0;
    let mut sum_b: u64 = 0;
    let mut count: u64 = 0;

    let mut i = 0;
    while i < pixel_count {
        let off = i * 4;
        let a = rgba[off + 3];
        if a > 32 {
            sum_r += u64::from(rgba[off]);
            sum_g += u64::from(rgba[off + 1]);
            sum_b += u64::from(rgba[off + 2]);
            count += 1;
        }
        i += stride;
    }

    if count == 0 {
        return CoverPalette::default();
    }

    let r = (sum_r / count) as u8;
    let g = (sum_g / count) as u8;
    let b = (sum_b / count) as u8;
    let pack =
        |r: u8, g: u8, b: u8| -> u32 { (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b) };
    let darken = |v: u8, num: u16, den: u16| -> u8 { ((u16::from(v) * num) / den).min(255) as u8 };
    let brighten = |v: u8| -> u8 { v.saturating_add((255 - v) / 3) };

    CoverPalette {
        accent: pack(brighten(r), brighten(g), brighten(b)),
        bg_primary: pack(darken(r, 18, 100), darken(g, 18, 100), darken(b, 20, 100)),
        bg_secondary: pack(darken(r, 32, 100), darken(g, 32, 100), darken(b, 36, 100)),
    }
}

/// 在两种背景色之间线性插值，用于在开启流体动效时驱动柔和呼吸背景。
pub fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let blend = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

/// 根据当前时间与动效开关计算背景底色；关闭动效时返回静态主背景色。
pub fn background_color(palette: CoverPalette, elapsed_ms: u64, motion_enabled: bool) -> u32 {
    if !motion_enabled {
        return palette.bg_primary;
    }
    let phase = ((elapsed_ms as f64 / 6000.0) * std::f64::consts::TAU).sin() * 0.5 + 0.5;
    lerp_rgb(palette.bg_primary, palette.bg_secondary, phase as f32)
}

/// 按渐变最亮端校验半透明译文，浅色封面只压暗背景，保留原始取色。
pub fn player_colors(palette: CoverPalette, elapsed_ms: u64, motion: bool) -> (u32, u32, u32) {
    let base = background_color(palette, elapsed_ms, motion);
    let glow = if motion { 0.24 } else { 0.14 };
    // 动效期间沿用两个端点所需的同一遮罩，防止跨越阈值时闪烁。
    let needs_shade = |bg| {
        let peak = lerp_rgb(bg, palette.accent, glow);
        contrast(lerp_rgb(peak, 0xd4d4dc, 0.66), peak) < 4.5
    };
    let shade = if needs_shade(palette.bg_primary) || (motion && needs_shade(palette.bg_secondary))
    {
        0.55
    } else {
        0.0
    };
    let peak = lerp_rgb(lerp_rgb(base, palette.accent, glow), 0, shade);
    let fg = readable_accent(palette.accent, peak, true);
    (lerp_rgb(base, 0, shade), peak, fg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitles_remain_legible_over_bright_covers() {
        for rgb in [
            [255, 255, 255, 255],
            [0, 0, 0, 255],
            [255, 255, 0, 255],
            [20, 240, 220, 255],
        ] {
            let palette = extract_palette_rgba(&rgb);
            for motion in [true, false] {
                for time in [0, 1500, 3000, 4500] {
                    let (base, peak, fg) = player_colors(palette, time, motion);
                    for bg in [base, peak] {
                        assert!(contrast(fg, bg) >= 4.5);
                        assert!(contrast(lerp_rgb(bg, 0xd4d4dc, 0.66), bg) >= 4.5);
                    }
                }
            }
        }
    }

    #[test]
    fn extracts_dominant_color_and_respects_motion_toggle() {
        let mut cyan = Vec::with_capacity(64 * 4);
        for _ in 0..64 {
            cyan.extend_from_slice(&[64, 200, 190, 255]);
        }
        let palette = extract_palette_rgba(&cyan);
        assert_ne!(palette.bg_primary, palette.bg_secondary);
        assert_eq!(background_color(palette, 0, false), palette.bg_primary);
        assert_eq!(background_color(palette, 1500, false), palette.bg_primary);
        let animated = background_color(palette, 1500, true);
        assert_ne!(animated, palette.bg_primary);
    }
}
