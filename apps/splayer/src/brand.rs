//! 品牌图形仅随外观变化，独立于用户强调色与封面取色。
use rune::{El, Pixels, el};
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub enum Mark {
    Symbol,
    Horizontal,
    Stacked,
}

impl Mark {
    fn pixels(self, dark: bool) -> &'static Pixels {
        // 每种形状只缓存浅、深两份。按 3× 像素密度栅格化，避免切换页面时反复解析路径。
        static CACHE: [[OnceLock<Pixels>; 2]; 3] = [const { [const { OnceLock::new() }; 2] }; 3];
        CACHE[self as usize][dark as usize].get_or_init(|| {
            let (svg, size): (&[u8], u32) = match (self, dark) {
                (Self::Symbol, false) => (
                    include_bytes!("../../../assets/brand/symbol-color.svg"),
                    102,
                ),
                (Self::Symbol, true) => (
                    include_bytes!("../../../assets/brand/symbol-dark-color.svg"),
                    102,
                ),
                (Self::Horizontal, false) => (
                    include_bytes!("../../../assets/brand/lockup-horizontal-color.svg"),
                    336,
                ),
                (Self::Horizontal, true) => (
                    include_bytes!("../../../assets/brand/lockup-horizontal-dark.svg"),
                    336,
                ),
                (Self::Stacked, false) => (
                    include_bytes!("../../../assets/brand/lockup-stacked-color.svg"),
                    288,
                ),
                (Self::Stacked, true) => (
                    include_bytes!("../../../assets/brand/derived/lockup-stacked-dark.svg"),
                    288,
                ),
            };
            let (w, h, rgba) = rune::image::svg_rgba(svg, size).expect("内置品牌 SVG 无效");
            Pixels::from_rgba(w, h, rgba)
        })
    }

    pub fn view(self, dark: bool) -> El {
        let (w, h) = match self {
            Self::Symbol => (34.0, 34.0),
            Self::Horizontal => (112.0, 112.0 * 256.0 / 840.0),
            Self::Stacked => (96.0, 96.0),
        };
        el().size(w, h).pixels(self.pixels(dark))
    }
}

#[test]
fn marks_preserve_aspect_ratio_and_center_blue() {
    for dark in [false, true] {
        for mark in [Mark::Symbol, Mark::Horizontal, Mark::Stacked] {
            let pixels = mark.pixels(dark);
            let (w, h, rgba) = pixels.to_rgba().unwrap();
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
            assert!(rgba.as_chunks::<4>().0.contains(&blue));
            assert!(std::ptr::eq(pixels, mark.pixels(dark)));
        }
    }
}
