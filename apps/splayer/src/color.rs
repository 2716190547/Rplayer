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
    // 对有一定饱和度的像素加权，避免大面积白底/黑底冲淡封面的特征色。
    let mut w_sum_r: f64 = 0.0;
    let mut w_sum_g: f64 = 0.0;
    let mut w_sum_b: f64 = 0.0;
    let mut w_total: f64 = 0.0;

    let mut i = 0;
    while i < pixel_count {
        let off = i * 4;
        let a = rgba[off + 3];
        if a > 32 {
            let (r, g, b) = (rgba[off], rgba[off + 1], rgba[off + 2]);
            sum_r += u64::from(r);
            sum_g += u64::from(g);
            sum_b += u64::from(b);
            count += 1;

            let max = r.max(g).max(b) as f64;
            let min = r.min(g).min(b) as f64;
            let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
            let lum = (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64) / 255.0;
            let mid_weight = 1.0 - (lum - 0.5).abs() * 1.4;
            let weight = (0.05 + sat * sat * 2.5) * mid_weight.max(0.15);
            w_sum_r += r as f64 * weight;
            w_sum_g += g as f64 * weight;
            w_sum_b += b as f64 * weight;
            w_total += weight;
        }
        i += stride;
    }

    if count == 0 {
        return CoverPalette::default();
    }

    let (r, g, b) = if w_total > 0.05 {
        (
            (w_sum_r / w_total).round().clamp(0.0, 255.0) as u8,
            (w_sum_g / w_total).round().clamp(0.0, 255.0) as u8,
            (w_sum_b / w_total).round().clamp(0.0, 255.0) as u8,
        )
    } else {
        (
            (sum_r / count) as u8,
            (sum_g / count) as u8,
            (sum_b / count) as u8,
        )
    };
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

/// 生成低分辨率高斯近似模糊封面底图，供全屏播放页零每帧开销地渲染氛围背景。
pub fn build_blurred_cover_backdrop(width: u32, height: u32, rgba: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if rgba.len() < expected {
        return None;
    }
    const OUT_W: usize = 64;
    const OUT_H: usize = 64;
    const RADIUS: usize = 7;

    // 1. 下采样到 64×64（按区域平均，避免硬锯齿和噪点），同时轻微提饱和。
    let mut buf = vec![[0.0_f32; 3]; OUT_W * OUT_H];
    let src_w = width as usize;
    let src_h = height as usize;
    for oy in 0..OUT_H {
        let y0 = oy * src_h / OUT_H;
        let y1 = ((oy + 1) * src_h / OUT_H).max(y0 + 1).min(src_h);
        for ox in 0..OUT_W {
            let x0 = ox * src_w / OUT_W;
            let x1 = ((ox + 1) * src_w / OUT_W).max(x0 + 1).min(src_w);
            let mut sr = 0.0_f32;
            let mut sg = 0.0_f32;
            let mut sb = 0.0_f32;
            let mut cnt = 0.0_f32;
            for sy in y0..y1 {
                let row_off = sy * src_w;
                for sx in x0..x1 {
                    let off = (row_off + sx) * 4;
                    let a = rgba[off + 3] as f32 / 255.0;
                    if a > 0.05 {
                        sr += rgba[off] as f32 * a;
                        sg += rgba[off + 1] as f32 * a;
                        sb += rgba[off + 2] as f32 * a;
                        cnt += a;
                    }
                }
            }
            if cnt > 0.0 {
                let mut r = sr / cnt;
                let mut g = sg / cnt;
                let mut b = sb / cnt;
                // 对齐老版模糊背景 saturate(1.2) 的氛围质感，同时轻微压住高光防刺眼。
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let sat = 1.28_f32;
                r = (lum + (r - lum) * sat).clamp(0.0, 255.0);
                g = (lum + (g - lum) * sat).clamp(0.0, 255.0);
                b = (lum + (b - lum) * sat).clamp(0.0, 255.0);
                // 压低过亮封面亮度，保留色相供白字歌词叠加。
                let scale = if lum > 170.0 {
                    0.56
                } else if lum > 110.0 {
                    0.72
                } else {
                    0.88
                };
                buf[oy * OUT_W + ox] = [r * scale, g * scale, b * scale];
            } else {
                buf[oy * OUT_W + ox] = [18.0, 22.0, 30.0];
            }
        }
    }

    // 2. 三遍可分离盒式模糊（边缘钳制），近似大半径高斯模糊且无黑边。
    let mut tmp = vec![[0.0_f32; 3]; OUT_W * OUT_H];
    let inv = 1.0 / (RADIUS * 2 + 1) as f32;
    for _ in 0..3 {
        for y in 0..OUT_H {
            let row = y * OUT_W;
            for x in 0..OUT_W {
                let mut acc = [0.0_f32; 3];
                for d in -(RADIUS as isize)..=(RADIUS as isize) {
                    let sx = (x as isize + d).clamp(0, OUT_W as isize - 1) as usize;
                    let p = buf[row + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                tmp[row + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
        for x in 0..OUT_W {
            for y in 0..OUT_H {
                let mut acc = [0.0_f32; 3];
                for d in -(RADIUS as isize)..=(RADIUS as isize) {
                    let sy = (y as isize + d).clamp(0, OUT_H as isize - 1) as usize;
                    let p = tmp[sy * OUT_W + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                buf[y * OUT_W + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            }
        }
    }

    let mut out = Vec::with_capacity(OUT_W * OUT_H * 4);
    for p in buf {
        out.push(p[0].round().clamp(0.0, 255.0) as u8);
        out.push(p[1].round().clamp(0.0, 255.0) as u8);
        out.push(p[2].round().clamp(0.0, 255.0) as u8);
        out.push(255);
    }
    Some((OUT_W as u32, OUT_H as u32, out))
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

    #[test]
    fn blurred_backdrop_smooths_edges_and_rejects_invalid_buffers() {
        assert!(build_blurred_cover_backdrop(0, 4, &[]).is_none());
        assert!(build_blurred_cover_backdrop(4, 4, &[0u8; 8]).is_none());

        // 左半暖红、右半青绿，模糊后中线附近应产生平滑过渡。
        let mut src = Vec::with_capacity(16 * 16 * 4);
        for _y in 0..16 {
            for x in 0..16 {
                if x < 8 {
                    src.extend_from_slice(&[220, 70, 50, 255]);
                } else {
                    src.extend_from_slice(&[40, 180, 160, 255]);
                }
            }
        }
        let (bw, bh, out) = build_blurred_cover_backdrop(16, 16, &src).unwrap();
        assert_eq!((bw, bh), (64, 64));
        assert_eq!(out.len(), 64 * 64 * 4);
        let left_r = out[(32 * 64 + 4) * 4];
        let mid_r = out[(32 * 64 + 32) * 4];
        let right_r = out[(32 * 64 + 59) * 4];
        assert!(left_r > mid_r && mid_r > right_r);
    }
}
