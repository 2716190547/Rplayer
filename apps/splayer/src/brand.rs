//! 仅应用内标识的中页跟随强调色，保留原稿两侧与字标的墨色。
use crate::{color::contrast, ui::Palette};
use rune::{El, Pixels, el};
use std::cell::RefCell;

#[derive(Clone, Copy)]
pub enum Mark {
    Symbol,
    Horizontal,
    Stacked,
}

impl Mark {
    fn pixels(self, palette: Palette) -> Pixels {
        // 连续切歌可能产生任意多种封面色，每种形状仅保留上次使用的位图。
        thread_local! {
            static CACHE: RefCell<[Option<(bool, u32, Pixels)>; 3]> = const { RefCell::new([None, None, None]) };
        }
        let dark = palette.is_dark;
        CACHE.with_borrow_mut(|cache| {
            let slot = &mut cache[self as usize];
            if let Some((was_dark, color, pixels)) = slot
                && (*was_dark, *color) == (dark, palette.accent)
            {
                return pixels.clone();
            }
            let (svg, size): (&str, u32) = match (self, dark) {
                (Self::Symbol, false) => {
                    (include_str!("../../../assets/brand/symbol-color.svg"), 102)
                }
                (Self::Symbol, true) => (
                    include_str!("../../../assets/brand/symbol-dark-color.svg"),
                    102,
                ),
                (Self::Horizontal, false) => (
                    include_str!("../../../assets/brand/lockup-horizontal-color.svg"),
                    336,
                ),
                (Self::Horizontal, true) => (
                    include_str!("../../../assets/brand/lockup-horizontal-dark.svg"),
                    336,
                ),
                (Self::Stacked, false) => (
                    include_str!("../../../assets/brand/lockup-stacked-color.svg"),
                    288,
                ),
                (Self::Stacked, true) => (
                    include_str!("../../../assets/brand/derived/lockup-stacked-dark.svg"),
                    288,
                ),
            };
            let accent = if contrast(palette.accent, palette.panel) >= 3.0
                && contrast(palette.accent, palette.surface) >= 3.0
            {
                palette.accent
            } else {
                palette.accent_fg
            };
            let leaf = if dark { "#729BD1" } else { "#3D6599" };
            let tinted = svg.replacen(leaf, &format!("#{accent:06X}"), 1);
            let (w, h, rgba) =
                rune::image::svg_rgba(tinted.as_bytes(), size).expect("内置品牌 SVG 无效");
            let pixels = Pixels::from_rgba(w, h, rgba);
            *slot = Some((dark, palette.accent, pixels.clone()));
            pixels
        })
    }

    pub fn view(self, palette: Palette) -> El {
        let (w, h) = match self {
            Self::Symbol => (34.0, 34.0),
            Self::Horizontal => (112.0, 112.0 * 256.0 / 840.0),
            Self::Stacked => (96.0, 96.0),
        };
        el().size(w, h).pixels(&self.pixels(palette))
    }
}

#[test]
fn marks_tint_only_the_leaf_and_reuse_the_current_bitmap() {
    use crate::{color::AccentPreset, ui::ThemeMode};
    use std::sync::Arc;
    for dark in [false, true] {
        let default = Palette::for_mode(ThemeMode::System, dark, None);
        let ink = if dark {
            [240, 237, 230, 255]
        } else {
            [35, 35, 33, 255]
        };
        for mark in [Mark::Symbol, Mark::Horizontal, Mark::Stacked] {
            let (w, h, base) = mark.pixels(default).to_rgba().unwrap();
            let ratio = if matches!(mark, Mark::Horizontal) {
                840.0 / 256.0
            } else {
                1.0
            };
            assert!((w as f32 / h as f32 - ratio).abs() < 0.04, "{w}x{h}");
            let blue = if dark {
                [114, 155, 209, 255]
            } else {
                [61, 101, 153, 255]
            };
            assert!(base.as_chunks::<4>().0.contains(&blue));
            assert!(base.as_chunks::<4>().0.contains(&ink));
            for accent in [
                AccentPreset::Crimson.rgb(dark, None),
                0x009777,
                default.panel,
                default.accent,
            ] {
                let p = Palette::for_mode(ThemeMode::System, dark, Some(accent));
                let pixels = mark.pixels(p);
                assert!(Arc::ptr_eq(&pixels.source, &mark.pixels(p).source));
                let (_, _, tinted) = pixels.to_rgba().unwrap();
                for (before, after) in base
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(tinted.as_chunks::<4>().0)
                {
                    assert_eq!(before[3], after[3]);
                    if *before == ink {
                        assert_eq!(*after, ink);
                    }
                    if *before == blue {
                        let rgb = u32::from_be_bytes([0, after[0], after[1], after[2]]);
                        assert_eq!(
                            rgb,
                            if accent == default.panel {
                                p.accent_fg
                            } else {
                                accent
                            }
                        );
                        assert!(contrast(rgb, p.panel) >= 3.0);
                    }
                }
            }
        }
    }
}
