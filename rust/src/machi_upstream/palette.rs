//! 1:1 palette, seed hashing, time-of-day/weather dynamics, beat engine & camera/DoF math
//! ported from upstream `createMachiRuntime.js`, `main.js`, and `visualizerSeedHash-B_9OLhx6.js`.

use std::collections::HashMap;

use folia_core::{AudioFrame, Rgb, Theme, WordColor};
use glam::{Vec2, Vec3, Vec4};

use crate::lyrics::{LyricSong, LyricLine, ParagraphMood};
use crate::modes::MotionOptions;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MachiScene {
    Auto,
    Konbini,
    Station,
    Kowloon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResolvedScene {
    Konbini,
    Station,
    Kowloon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOfDay {
    Auto,
    Day,
    Dusk,
    Night,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Auto,
    Clear,
    Rain,
    Snow,
    Fog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMode {
    Center,
    Lyrics,
    Manual,
}

/// Exact defaults from `yo` in upstream `main.js`.
#[derive(Clone, Copy, Debug)]
pub struct MachiTuning {
    pub scene: MachiScene,
    pub time_of_day: TimeOfDay,
    pub weather: WeatherKind,
    pub motion: bool,
    pub motion_speed: f32,
    pub aperture: f32,
    pub dof: f32,
    pub dof_range: f32,
    pub tilt_shift: f32,
    pub focus: FocusMode,
    pub focus_offset: f32,
    pub simulated_beat: bool,
}

impl Default for MachiTuning {
    fn default() -> Self {
        Self {
            scene: MachiScene::Auto,
            time_of_day: TimeOfDay::Auto,
            weather: WeatherKind::Auto,
            motion: false,
            motion_speed: 1.0,
            aperture: 8.0,
            dof: 1.0,
            dof_range: 1.0,
            tilt_shift: 0.3,
            focus: FocusMode::Center,
            focus_offset: 0.0,
            simulated_beat: true,
        }
    }
}

/// Upstream `visualizerSeedHash-B_9OLhx6.js`: FNV-1a over UTF-16 code units.
pub fn hash_seed(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for unit in s.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

pub fn hash_pair(a: u32, b: u32) -> u32 {
    (a ^ b).wrapping_mul(2654435761)
}

/// Upstream `u(seed, idx, salt)`.
pub fn seeded_unit(seed: u32, idx: i32, salt: u32) -> f32 {
    let a = seed.wrapping_add((idx.wrapping_add(1) as u32).wrapping_mul(97));
    hash_pair(a, salt) as f32 / 4294967296.0
}

/// Upstream `f(seed)` Mulberry32 PRNG.
#[derive(Clone, Copy, Debug)]
pub struct SeedRng {
    state: u32,
}

impl SeedRng {
    pub fn from_str(seed: &str) -> Self {
        Self {
            state: hash_seed(seed),
        }
    }

    pub fn from_u32(seed: u32) -> Self {
        Self { state: seed }
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_add(1831565813);
        let mut t = self.state ^ (self.state >> 15);
        t = t.wrapping_mul(1 | self.state);
        let mut u = t ^ (t >> 7);
        // visualizerSeedHash.ts adds the product to t before XOR.
        u = t.wrapping_add(u.wrapping_mul(61 | t)) ^ t;
        u ^ (u >> 14)
    }

    pub fn next_f32(&mut self) -> f32 {
        self.next_u32() as f32 / 4294967296.0
    }

    pub(super) fn next_unit(&mut self) -> f64 {
        self.next_u32() as f64 / 4294967296.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

pub fn pick_seed_index(seed: &str, key: &str, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    (hash_seed(&format!("{seed}:{key}")) as usize) % len
}

pub fn resolve_scene(tuning: &MachiTuning, seed: &str) -> ResolvedScene {
    match tuning.scene {
        MachiScene::Konbini => ResolvedScene::Konbini,
        MachiScene::Station => ResolvedScene::Station,
        MachiScene::Kowloon => ResolvedScene::Kowloon,
        MachiScene::Auto => {
            let idx = (hash_seed(&format!("machi-scene:{seed}")) as usize) % 3;
            match idx {
                0 => ResolvedScene::Konbini,
                1 => ResolvedScene::Station,
                _ => ResolvedScene::Kowloon,
            }
        }
    }
}

// ============================================================================
// Color math (sRGB <-> Linear, HSL, Contrast >= 4.5)
// ============================================================================

pub fn srgb_to_linear_chan(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn hex_to_srgb(hex: &str) -> [f32; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(255);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(255);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(255);
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).unwrap_or(15) * 17;
        let g = u8::from_str_radix(&s[1..2], 16).unwrap_or(15) * 17;
        let b = u8::from_str_radix(&s[2..3], 16).unwrap_or(15) * 17;
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
    } else {
        [1.0, 1.0, 1.0]
    }
}

pub fn rgb_to_srgb(c: Rgb) -> [f32; 3] {
    [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0]
}

pub fn srgb_to_linear(rgb: [f32; 3]) -> [f32; 3] {
    [
        srgb_to_linear_chan(rgb[0]),
        srgb_to_linear_chan(rgb[1]),
        srgb_to_linear_chan(rgb[2]),
    ]
}

pub fn hex_to_linear(hex: &str) -> [f32; 3] {
    srgb_to_linear(hex_to_srgb(hex))
}

pub fn srgb_to_u8(rgb: [f32; 3]) -> [u8; 3] {
    [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Hsl {
    pub h: f32, // 0..360
    pub s: f32, // 0..1
    pub l: f32, // 0..1
}

pub fn srgb_to_hsl(rgb: [f32; 3]) -> Hsl {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return Hsl { h: 0.0, s: 0.0, l };
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    Hsl {
        h: ((h % 360.0) + 360.0) % 360.0,
        s: s.clamp(0.0, 1.0),
        l: l.clamp(0.0, 1.0),
    }
}

pub fn hsl_to_srgb(hsl: Hsl) -> [f32; 3] {
    let h = ((hsl.h % 360.0) + 360.0) % 360.0;
    let s = hsl.s.clamp(0.0, 1.0);
    let l = hsl.l.clamp(0.0, 1.0);
    if s < 1e-5 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        t = ((t % 1.0) + 1.0) % 1.0;
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [
        hue2rgb(h / 360.0 + 1.0 / 3.0),
        hue2rgb(h / 360.0),
        hue2rgb(h / 360.0 - 1.0 / 3.0),
    ]
}

pub fn rel_luminance(srgb: [f32; 3]) -> f32 {
    let l = srgb_to_linear(srgb);
    0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
}

pub fn contrast_ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn hue_dist(a: f32, b: f32) -> f32 {
    let d = ((a - b).rem_euclid(360.0)).abs();
    d.min(360.0 - d)
}

pub fn mix_srgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn mix_linear(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn mul_linear(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(super) fn ensure_contrast(fg: [f32; 3], bg: [f32; 3], min_ratio: f32) -> [f32; 3] {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    let bg_l = rel_luminance(bg);
    let hsl = srgb_to_hsl(fg);
    let target_l = if bg_l > 0.5 { 0.04 } else { 0.96 };
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut best = fg;
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let cand = hsl_to_srgb(Hsl {
            h: hsl.h,
            s: hsl.s,
            l: hsl.l + (target_l - hsl.l) * mid,
        });
        if contrast_ratio(cand, bg) >= min_ratio {
            best = cand;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    best
}

pub(super) fn saturate_brand(c: [f32; 3], min_s: f32, min_l: f32, max_l: f32) -> [f32; 3] {
    let hsl = srgb_to_hsl(c);
    hsl_to_srgb(Hsl {
        h: hsl.h,
        s: hsl.s.max(min_s),
        l: hsl.l.clamp(min_l, max_l),
    })
}

fn is_vivid(c: [f32; 3]) -> bool {
    let hsl = srgb_to_hsl(c);
    hsl.s >= 0.22 && hsl.l > 0.08 && hsl.l < 0.94
}

fn shift_hue_toward(base: [f32; 3], target: [f32; 3], amt: f32) -> [f32; 3] {
    if amt <= 0.0 {
        return base;
    }
    let a = srgb_to_hsl(base);
    let b = srgb_to_hsl(target);
    let d = hue_dist(a.h, b.h);
    let fwd = ((a.h + d).rem_euclid(360.0) - b.h.rem_euclid(360.0)).abs() < 0.5;
    let dir = if fwd { 1.0 } else { -1.0 };
    hsl_to_srgb(Hsl {
        h: (a.h + dir * d * amt).rem_euclid(360.0),
        s: a.s,
        l: a.l,
    })
}

fn tint_by_bg(base_hex: &str, bg: [f32; 3]) -> [f32; 3] {
    let base = hex_to_srgb(base_hex);
    let bg_hsl = srgb_to_hsl(bg);
    if bg_hsl.s < 0.08 {
        base
    } else {
        shift_hue_toward(base, bg, (bg_hsl.s * 0.45).min(0.25))
    }
}

/// Brand fallback palettes `Pi`.
const BRAND_FALLBACKS: [[&str; 3]; 5] = [
    ["#f0781e", "#f4f1ea", "#1f9a52"],
    ["#2f6fd6", "#f4f1ea", "#58b8ea"],
    ["#1d9a63", "#f4f1ea", "#2d6cc0"],
    ["#e2402f", "#f4f1ea", "#f2b520"],
    ["#7a4fd0", "#f4f1ea", "#f07fae"],
];

/// Product fallback palettes `Fi`.
const PRODUCT_FALLBACKS: [&str; 8] = [
    "#e85d4a", "#f2c14e", "#4fa3d8", "#7ccf7a",
    "#f08cc0", "#f4f1ea", "#9b7be0", "#ff9d4d",
];

#[derive(Clone, Debug)]
pub struct MachiPalette {
    /// Linear-space RGB colors keyed by role name (`skyTop`, `asphalt`, `brand0`, ...).
    pub lin: HashMap<&'static str, [f32; 3]>,
    /// sRGB [0..1] copies for CPU 2D Canvas painting.
    pub brand_srgb: [[f32; 3]; 3],
    pub sign_base_srgb: [f32; 3],
    pub sign_text_srgb: [f32; 3],
    pub board_base_srgb: [f32; 3],
    pub board_unlit_srgb: [f32; 3],
    pub board_lit_srgb: [f32; 3],
    pub board_is_light: bool,
    pub neon_srgb: [f32; 3],
    pub bike_srgb: [f32; 3],
    pub umbrella_srgb: [f32; 3],
    pub word_colors: Vec<WordColor>,
}

impl MachiPalette {
    pub fn build(theme: &Theme, seed: &str, scene: ResolvedScene) -> Self {
        let bg = rgb_to_srgb(theme.background);
        let board_is_light = rel_luminance(bg) > 0.4;
        let accent = rgb_to_srgb(theme.accent);
        let primary = rgb_to_srgb(theme.primary);
        let secondary = rgb_to_srgb(theme.secondary);
        let wc: Vec<WordColor> = theme.word_colors.clone();

        let mut vivid_pool: Vec<[f32; 3]> = Vec::new();
        if is_vivid(accent) {
            vivid_pool.push(accent);
        }
        for w in &wc {
            let c = hex_to_srgb(&w.color);
            if is_vivid(c) {
                vivid_pool.push(c);
            }
        }
        if is_vivid(primary) {
            vivid_pool.push(primary);
        }
        if is_vivid(secondary) {
            vivid_pool.push(secondary);
        }

        let brand_srgb: [[f32; 3]; 3] = if vivid_pool.is_empty() {
            let pick = BRAND_FALLBACKS[pick_seed_index(seed, "brand", BRAND_FALLBACKS.len())];
            [
                hex_to_srgb(pick[0]),
                hex_to_srgb(pick[1]),
                hex_to_srgb(pick[2]),
            ]
        } else {
            let b0 = saturate_brand(vivid_pool[0], 0.58, 0.42, 0.62);
            let h0 = srgb_to_hsl(b0).h;
            let b2 = vivid_pool
                .iter()
                .skip(1)
                .find(|&&c| hue_dist(srgb_to_hsl(c).h, h0) >= 40.0)
                .map(|&c| saturate_brand(c, 0.58, 0.42, 0.62))
                .unwrap_or_else(|| {
                    let mut h = srgb_to_hsl(b0);
                    h.h = (h.h + 150.0).rem_euclid(360.0);
                    hsl_to_srgb(h)
                });
            [b0, hex_to_srgb("#f4f1ea"), b2]
        };

        let r_col = if is_vivid(accent) { accent } else { brand_srgb[0] };
        let (board_base_srgb, board_unlit_srgb, board_lit_srgb) = if board_is_light {
            let base = hex_to_srgb("#f3eee4");
            let lit = ensure_contrast(saturate_brand(r_col, 0.62, 0.30, 0.46), base, 4.5);
            (base, hex_to_srgb("#9aa0ab"), lit)
        } else {
            let base = mix_srgb(
                hex_to_srgb("#0f1420"),
                saturate_brand(r_col, 0.58, 0.42, 0.62),
                0.12,
            );
            let lit_src = if is_vivid(accent) || is_vivid(brand_srgb[0]) {
                saturate_brand(r_col, 0.62, 0.64, 0.74)
            } else {
                hex_to_srgb("#ffc861")
            };
            let lit = ensure_contrast(lit_src, base, 4.5);
            (base, hex_to_srgb("#6c7384"), lit)
        };

        let f_col = if is_vivid(accent) { accent } else { brand_srgb[0] };
        let int_light_base = mix_srgb(
            hex_to_srgb("#ffc887"),
            saturate_brand(f_col, 0.58, 0.42, 0.62),
            0.16,
        );
        let mut int_hsl = srgb_to_hsl(int_light_base);
        int_hsl.l = int_hsl.l.max(0.72);
        let interior_light_srgb = hsl_to_srgb(int_hsl);

        let sign_base_srgb = brand_srgb[1];
        let dark_text = hex_to_srgb("#1b1f27");
        let sign_text_srgb = if contrast_ratio(dark_text, sign_base_srgb) >= 4.5 {
            dark_text
        } else {
            [1.0, 1.0, 1.0]
        };

        let led_srgb = saturate_brand(f_col, 0.85, 0.58, 0.66);
        let neon_srgb = saturate_brand(f_col, 0.75, 0.60, 0.70);
        let vb_hsl = srgb_to_hsl(brand_srgb[2]);
        let vending_body_srgb = hsl_to_srgb(Hsl {
            h: vb_hsl.h,
            s: vb_hsl.s.clamp(0.35, 0.62),
            l: 0.42,
        });
        let vending_accent_srgb = saturate_brand(brand_srgb[0], 0.60, 0.48, 0.60);

        let mut lin: HashMap<&'static str, [f32; 3]> = HashMap::new();
        macro_rules! set_srgb {
            ($k:expr, $c:expr) => {
                lin.insert($k, srgb_to_linear($c));
            };
        }
        macro_rules! set_hex {
            ($k:expr, $hex:expr) => {
                lin.insert($k, hex_to_linear($hex));
            };
        }

        set_srgb!("skyTop", tint_by_bg("#0e1524", bg));
        let sky_bottom_srgb = tint_by_bg("#26324a", bg);
        set_srgb!("skyBottom", sky_bottom_srgb);
        set_srgb!("fog", sky_bottom_srgb);
        set_srgb!("hemiSky", tint_by_bg("#3a4b6c", bg));
        set_hex!("hemiGround", "#141923");
        set_hex!("moon", "#9cb3dc");
        set_srgb!("skyTopDusk", tint_by_bg("#2c2f5c", bg));
        set_hex!("skyBottomDusk", "#e58a62");
        set_hex!("hemiSkyDusk", "#8b79a6");
        set_hex!("hemiGroundDusk", "#30262a");
        set_hex!("moonDusk", "#ffae78");
        set_srgb!("skyTopDay", tint_by_bg("#4d8bd4", bg));
        set_hex!("skyBottomDay", "#cde4f2");
        set_hex!("hemiSkyDay", "#bcd6ee");
        set_hex!("hemiGroundDay", "#5f5b52");
        set_hex!("moonDay", "#fff0da");

        set_srgb!("asphalt", tint_by_bg("#2a303c", bg));
        set_hex!("roadPaint", "#c9d1dc");
        set_srgb!("concrete", tint_by_bg("#4b5363", bg));
        set_hex!("curb", "#5f6878");
        set_hex!("plinthTop", "#20242c");
        set_hex!("plinthMid", "#3d3a36");
        set_hex!("plinthLow", "#2b2622");
        set_hex!("plinthTrim", "#15171c");
        set_hex!("glass", "#9cc3e6");
        set_hex!("metal", "#8a94a1");
        set_hex!("darkMetal", "#383e49");
        set_hex!("pole", "#979ca4");
        set_hex!("rubber", "#1c1f26");
        set_hex!("wire", "#11141a");
        set_hex!("caution", "#e7b42e");
        set_hex!("stopRed", "#c7302b");
        set_srgb!("interiorLight", interior_light_srgb);
        set_hex!("streetLight", "#ffe4b8");
        set_hex!("vendingLight", "#d4ebff");
        set_srgb!("brand0", brand_srgb[0]);
        set_srgb!("brand1", brand_srgb[1]);
        set_srgb!("brand2", brand_srgb[2]);
        set_srgb!("signBase", sign_base_srgb);
        set_srgb!("signText", sign_text_srgb);
        set_srgb!("boardBase", board_base_srgb);
        set_srgb!("boardUnlit", board_unlit_srgb);
        set_srgb!("boardLit", board_lit_srgb);
        set_srgb!("led", led_srgb);
        set_srgb!("neon", neon_srgb);
        set_srgb!("vendingBody", vending_body_srgb);
        set_srgb!("vendingAccent", vending_accent_srgb);
        set_hex!("white", "#ffffff");

        // Products (0..7)
        let mut wc_prods: Vec<[f32; 3]> = wc
            .iter()
            .map(|w| hex_to_srgb(&w.color))
            .filter(|&c| is_vivid(c))
            .map(|c| saturate_brand(c, 0.45, 0.45, 0.70))
            .collect();
        let prod_len = wc_prods.len();
        wc_prods.push(brand_srgb[0]);
        wc_prods.push(brand_srgb[2]);
        for phex in PRODUCT_FALLBACKS {
            wc_prods.push(hex_to_srgb(phex));
        }
        let p_off = pick_seed_index(seed, "products", PRODUCT_FALLBACKS.len());
        let prod_keys = [
            "product0", "product1", "product2", "product3",
            "product4", "product5", "product6", "product7",
        ];
        for (i, pk) in prod_keys.iter().enumerate() {
            let idx = if i < prod_len + 2 {
                i
            } else {
                prod_len + 2 + ((i + p_off) % PRODUCT_FALLBACKS.len())
            };
            set_srgb!(*pk, wc_prods[idx % wc_prods.len()]);
        }

        // Scene-specific art palettes (`js`, `ul`, `lu`)
        const BIKES: [&str; 6] = ["#c8423a", "#2f6db0", "#e7c64a", "#3f8f5a", "#e9e6dc", "#2a2d34"];
        const UMBRELLAS: [&str; 5] = ["#e8ecf2", "#2f6db0", "#d24d6e", "#3e4655", "#f0b23e"];
        let bike_srgb = hex_to_srgb(BIKES[pick_seed_index(seed, "bike", BIKES.len())]);
        let umbrella_srgb = hex_to_srgb(UMBRELLAS[pick_seed_index(seed, "umbrella", UMBRELLAS.len())]);

        // Konbini
        set_hex!("wall", "#cfc9bd");
        set_hex!("trim", "#7f8898");
        set_hex!("roof", "#3a404d");
        set_hex!("frame", "#272c35");
        set_hex!("interiorFloor", "#d6d0c3");
        set_hex!("interiorWall", "#ece6d9");
        set_hex!("shelf", "#c6ccd4");
        set_hex!("counter", "#e6dfcf");
        set_hex!("fridgeBody", "#d3d8de");
        set_hex!("acUnit", "#d4d6d0");
        set_hex!("mirrorPole", "#e5702a");
        set_srgb!(
            "spillLight",
            mix_srgb(hex_to_srgb("#ffcf92"), interior_light_srgb, 0.5)
        );
        set_srgb!("bike", bike_srgb);
        set_srgb!("umbrella", umbrella_srgb);

        // Kowloon
        if scene == ResolvedScene::Kowloon {
            use super::scene_kowloon::blocks::{FABRICS, LAMPS};
            for (role, color) in LAMPS.into_iter().chain(FABRICS).chain(super::scene_kowloon::BOTTLES) {
                lin.insert(role, hex_to_linear(color));
            }
        }
        set_hex!("wallA", "#6b6660");
        set_hex!("wallB", "#7a6e62");
        set_hex!("wallC", "#5d666e");
        set_hex!("wallD", "#857a6b");
        set_hex!("wallE", "#6e6a73");
        set_hex!("slab", "#4c4a47");
        set_hex!("stain", "#3f3a36");
        set_hex!("windowFrame", "#383c43");
        set_hex!("windowDark", "#1c222b");
        set_hex!("cage", "#5a6068");
        set_hex!("rust", "#7a4a33");
        set_hex!("ac", "#c6c4bb");
        set_hex!("acGrille", "#55595e");
        set_hex!("pipe", "#666a70");
        set_hex!("bamboo", "#b9a06a");
        set_hex!("plant", "#4f8a46");
        set_hex!("roofTar", "#3a393b");
        set_hex!("tank", "#557282");
        set_hex!("antenna", "#2b2f35");
        set_hex!("shutter", "#8d9095");
        set_hex!("shutterDark", "#62656a");
        set_hex!("drain", "#1d2026");
        set_hex!("barFrame", "#25222a");
        set_hex!("barFloor", "#2a2426");
        set_hex!("barWall", "#2d2533");
        if scene == ResolvedScene::Kowloon {
            set_hex!("counter", "#3b2620");
        }
        set_hex!("counterTop", "#6b4a3a");
        set_hex!("chrome", "#aab1b9");
        set_hex!("stool", "#c2384a");
        set_hex!("jukebox", "#8a2f3c");
        set_hex!("signBox", "#1d1a22");
        set_hex!("screenFrame", "#26282d");
        set_hex!("stallGreen", "#2e6a55");
        set_hex!("tarpRed", "#c8423a");
        set_hex!("tarpWhite", "#efe9df");
        set_hex!("table", "#d9d3c5");
        set_hex!("plastic", "#d23a3a");
        set_hex!("stoolBlue", "#2f6fc0");
        set_hex!("crate", "#8a6a45");
        set_hex!("crateBlue", "#2f6fb0");
        set_hex!("scooterA", "#c43c3c");
        set_hex!("scooterB", "#e3dfd2");
        set_hex!("bag", "#22282a");
        set_hex!("gas", "#c9452f");
        set_hex!("holoBase", "#2b2f36");
        set_hex!("neonPink", "#ff4fb0");
        set_hex!("neonCyan", "#3fe8ff");
        set_hex!("neonAmber", "#ffb547");
        set_hex!("shopGlow", "#d6ecff");
        set_hex!("cafeLight", "#ffd2a0");
        set_hex!("cityGlow", "#5a4688");
        set_hex!("pharmacy", "#c9ffe0");
        set_hex!("tube", "#c8f4ff");
        set_hex!("lampCool", "#e2f2ff");
        set_srgb!("barBack", saturate_brand(brand_srgb[0], 0.70, 0.55, 0.66));
        set_srgb!(
            "barLight",
            mix_srgb(hex_to_srgb("#ff9fd0"), interior_light_srgb, 0.45)
        );
        set_srgb!("holo", mix_srgb(hex_to_srgb("#62f2ff"), led_srgb, 0.30));

        // Station
        const CAR_COLORS: [&str; 7] = [
            "#e8eaee", "#aeb5bf", "#25292f", "#22385f", "#b8322e", "#2f5a48", "#d8cdb4",
        ];
        const TAXI_LIVERIES: [[&str; 2]; 4] = [
            ["#f1c232", "#2b2f36"],
            ["#2a2d33", "#e8a23a"],
            ["#e9ecef", "#2f8a4f"],
            ["#2f6fb0", "#f1f1ec"],
        ];
        let mut st_rng = SeedRng::from_str(&format!("station:{seed}"));
        let st_livery_pick = (st_rng.next_f32() * 6.0) as usize;
        let _ = st_livery_pick;
        let c0 = (st_rng.next_f32() * CAR_COLORS.len() as f32) as usize % CAR_COLORS.len();
        let c1 = (st_rng.next_f32() * CAR_COLORS.len() as f32) as usize % CAR_COLORS.len();
        let c2 = (st_rng.next_f32() * CAR_COLORS.len() as f32) as usize % CAR_COLORS.len();
        let cp = (st_rng.next_f32() * CAR_COLORS.len() as f32) as usize % CAR_COLORS.len();
        let ck = ((st_rng.next_f32() * CAR_COLORS.len() as f32) as usize
            + pick_seed_index(seed, "kei", 2))
            % CAR_COLORS.len();
        let tl = (st_rng.next_f32() * TAXI_LIVERIES.len() as f32) as usize % TAXI_LIVERIES.len();
        set_hex!("canopyFascia", "#f3f1eb");
        set_hex!("canopyTop", "#aeb4bc");
        set_hex!("canopyUnder", "#d4d7dd");
        set_hex!("canopyColumn", "#e5e3dd");
        set_hex!("canopyLight", "#eef4ff");
        set_hex!("pumpBody", "#ecebe6");
        set_hex!("truckBox", "#e9ecef");
        set_hex!("carGlass", "#1b2230");
        set_hex!("motelBack", "#1b333d");
        set_hex!("motelPole", "#bdb6a8");
        set_hex!("marker", "#ffae42");
        set_srgb!("truckCab", saturate_brand(brand_srgb[2], 0.50, 0.38, 0.50));
        set_hex!("taxiBody", TAXI_LIVERIES[tl][0]);
        set_hex!("taxiTrim", TAXI_LIVERIES[tl][1]);
        set_hex!("car0", CAR_COLORS[c0]);
        set_hex!("car1", CAR_COLORS[c1]);
        set_hex!("car2", CAR_COLORS[c2]);
        set_hex!("carPump", CAR_COLORS[cp]);
        set_hex!("carKei", CAR_COLORS[ck]);

        Self {
            lin,
            brand_srgb,
            sign_base_srgb,
            sign_text_srgb,
            board_base_srgb,
            board_unlit_srgb,
            board_lit_srgb,
            board_is_light,
            neon_srgb,
            bike_srgb,
            umbrella_srgb,
            word_colors: wc,
        }
    }

    pub fn get(&self, key: &str) -> [f32; 3] {
        self.lin
            .get(key)
            .copied()
            .unwrap_or_else(|| self.lin["concrete"])
    }
}

/// Gloss tiers `Nn` + `zn(role)`.
pub fn role_gloss(role: &str) -> [f32; 2] {
    if role.starts_with("car")
        || role.starts_with("taxiBody")
        || role.starts_with("truckCab")
        || role.starts_with("truckBox")
        || role.starts_with("vendingBody")
        || role.starts_with("pumpBody")
        || role.starts_with("fridgeBody")
        || role == "jukebox"
        || role == "bike"
        || role.starts_with("scooter")
        || role.starts_with("stool")
    {
        [0.30, 0.65] // paint
    } else if role.contains("glass") || role.contains("Glass") || role == "windowDark" {
        [0.45, 0.80] // glass
    } else if role == "chrome" || role == "mirrorPole" {
        [0.50, 0.85] // chrome
    } else if role == "metal"
        || role == "darkMetal"
        || role == "pole"
        || role == "motelPole"
        || role == "antenna"
        || role == "tank"
        || role == "canopyColumn"
        || role.starts_with("ac")
        || role == "pipe"
        || role == "wire"
        || role == "signBox"
        || role == "screenFrame"
        || role == "cage"
        || role == "drain"
    {
        [0.16, 0.42] // metal
    } else if role == "asphalt"
        || role == "roadPaint"
        || role == "curb"
        || role == "roofTar"
        || role == "roof"
        || role == "canopyTop"
        || role == "slab"
    {
        [0.03, 0.85] // ground
    } else {
        [0.0, 0.16] // matte
    }
}

// ============================================================================
// Environment & Weather (`Sn`, `Tn`, `Mn`, `An`, `Qi`)
// ============================================================================

#[derive(Clone, Copy, Debug)]
pub struct EnvironmentState {
    pub daylight: f32,
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
    pub wetness: f32,
    pub snow_cover: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct EnvironmentLook {
    pub warmth: f32,
    pub overcast: f32,
    pub artificial: f32,
    pub street_lamps: f32,
    pub sun_intensity: f32,
    pub hemi_intensity: f32,
    pub bloom: f32,
    pub streaks: f32,
    pub clouds: f32,
    pub stars: f32,
    pub mist: f32,
    pub haze: f32,
}

pub fn resolve_weather_kind(w: WeatherKind, seed: &str) -> WeatherKind {
    if w != WeatherKind::Auto {
        return w;
    }
    let mut r = seeded_unit(hash_seed(&format!("machi-weather:{seed}")), 0, 61);
    for (kind, prob) in [
        (WeatherKind::Rain, 0.35f32),
        (WeatherKind::Clear, 0.30),
        (WeatherKind::Fog, 0.20),
        (WeatherKind::Snow, 0.15),
    ] {
        if r < prob {
            return kind;
        }
        r -= prob;
    }
    WeatherKind::Rain
}

pub fn resolve_daylight(tod: TimeOfDay, opt_daylight: bool, seed: &str) -> f32 {
    match tod {
        TimeOfDay::Night => 0.0,
        TimeOfDay::Dusk => 0.45,
        TimeOfDay::Day => 1.0,
        TimeOfDay::Auto => {
            if opt_daylight {
                1.0
            } else {
                // Deterministic fallback matching night/dusk ambiance when wall-clock isn't used
                let v = seeded_unit(hash_seed(&format!("machi-tod:{seed}")), 0, 17);
                if v < 0.72 { 0.0 } else { 0.45 }
            }
        }
    }
}

pub fn target_environment(
    tuning: &MachiTuning,
    opts: MotionOptions,
    seed: &str,
) -> EnvironmentState {
    let daylight = resolve_daylight(tuning.time_of_day, opts.daylight, seed);
    let wk = resolve_weather_kind(tuning.weather, seed);
    let rain = if wk == WeatherKind::Rain { 1.0 } else { 0.0 };
    let snow = if wk == WeatherKind::Snow { 1.0 } else { 0.0 };
    let fog = if wk == WeatherKind::Fog { 1.0 } else { 0.0 };
    let wetness = if rain > 0.5 {
        1.0
    } else if fog > 0.5 {
        0.35
    } else {
        0.0
    };
    EnvironmentState {
        daylight,
        rain,
        snow,
        fog,
        wetness,
        snow_cover: if snow > 0.5 { 1.0 } else { 0.0 },
    }
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn eval_look(e: &EnvironmentState) -> EnvironmentLook {
    let d = e.daylight;
    let dusk_c = 0.45f32;
    let warmth = (1.0 - (d - dusk_c).abs() / 0.38).max(0.0);
    let overcast = (e.rain.max(e.fog).max(e.snow * 0.8)).min(1.0);
    let inv = 1.0 - d;
    EnvironmentLook {
        warmth,
        overcast,
        artificial: 0.55 + 0.45 * smoothstep(0.85, 0.2, d),
        street_lamps: smoothstep(0.62, 0.3, d),
        sun_intensity: (1.35 + 1.65 * d) * (1.0 - 0.55 * overcast * d) * (1.0 - 0.25 * e.fog),
        hemi_intensity: 2.1 + 0.35 * d + 0.25 * overcast * d,
        bloom: 0.12 + 0.38 * inv,
        streaks: 0.55 * inv * inv,
        clouds: 0.18 + 0.82 * overcast,
        stars: inv * (1.0 - overcast) * smoothstep(0.35, 0.05, d),
        mist: 0.16 * (1.0 - 0.4 * d) + 0.1 * e.rain + 0.45 * e.fog + 0.06 * e.snow,
        haze: 0.42 * e.fog + 0.08 * e.snow,
    }
}

/// Apply time-of-day & overcast blend (`applyEnvironmentColors` in `MachiRuntime`).
pub fn eval_derived_sky(pal: &MachiPalette, env: &EnvironmentState, look: &EnvironmentLook) -> [[f32; 3]; 5] {
    let dusk_c = 0.45f32;
    let d = env.daylight;
    let names: [(&str, &str, &str); 5] = [
        ("skyTop", "skyTopDusk", "skyTopDay"),
        ("skyBottom", "skyBottomDusk", "skyBottomDay"),
        ("hemiSky", "hemiSkyDusk", "hemiSkyDay"),
        ("hemiGround", "hemiGroundDusk", "hemiGroundDay"),
        ("moon", "moonDusk", "moonDay"),
    ];
    let mut out = [[0.0f32; 3]; 5];
    for (idx, (k_night, k_dusk, k_day)) in names.iter().enumerate() {
        let mut r = if d <= dusk_c {
            mix_linear(pal.get(k_night), pal.get(k_dusk), d / dusk_c)
        } else {
            mix_linear(pal.get(k_dusk), pal.get(k_day), (d - dusk_c) / (1.0 - dusk_c))
        };
        let lum = r[0] * 0.2126 + r[1] * 0.7152 + r[2] * 0.0722;
        let gray_scale = if *k_night == "moon" { 1.0 } else { 0.9 + 0.35 * d };
        let gray = [lum * gray_scale, lum * gray_scale, lum * gray_scale];
        r = mix_linear(r, gray, look.overcast * if *k_night == "moon" { 0.45 } else { 0.7 });
        if *k_night == "hemiGround" {
            let snow_g = mul_linear([0.55, 0.60, 0.70], 0.35 + 0.65 * d);
            r = mix_linear(r, snow_g, env.snow_cover * 0.5);
        }
        out[idx] = r;
    }
    out
}

/// Sun/Moon direction from `Yi`.
pub fn eval_sun_dir(daylight: f32) -> Vec3 {
    let night = Vec3::new(-6.5, 14.0, -5.0).normalize();
    let dusk = Vec3::new(-11.0, 5.5, 6.0).normalize();
    let day = Vec3::new(-6.0, 16.0, 8.0).normalize();
    let d = daylight.clamp(0.0, 1.0);
    let dusk_c = 0.45;
    if d <= dusk_c {
        night.lerp(dusk, d / dusk_c).normalize()
    } else {
        dusk.lerp(day, (d - dusk_c) / (1.0 - dusk_c)).normalize()
    }
}

/// Upstream `hn(time, seed, rate=1)` neon flicker curve.
pub fn eval_flicker(time: f32, seed: &str, rate: f32) -> f32 {
    let r = 6.5 / rate.max(0.3);
    let idx = (time / r).floor() as i32;
    let h = hash_seed(&format!("flicker:{seed}"));
    if seeded_unit(h, idx, 81) > 0.42 {
        return 1.0;
    }
    let off = seeded_unit(h, idx, 122) * (r - 0.6);
    let s = time - idx as f32 * r - off;
    if s < 0.0 || s > 0.46 {
        return 1.0;
    }
    for &(a, b, v) in &[(0.0f32, 0.07f32, 0.5f32), (0.15, 0.2, 0.68), (0.32, 0.36, 0.8)] {
        if s >= a && s <= b {
            return v;
        }
    }
    1.0
}

pub fn is_chorus_line(line: &LyricLine) -> bool {
    line.mood == ParagraphMood::Chorus
}

pub fn collect_lightning_times(lines: &[LyricLine]) -> Vec<f32> {
    let mut out = Vec::new();
    for i in 0..lines.len() {
        let prev = if i > 0 { is_chorus_line(&lines[i - 1]) } else { false };
        if is_chorus_line(&lines[i]) && !prev {
            out.push(lines[i].start);
        }
    }
    out
}

/// Upstream `vn(lightningTimes, t)`.
pub fn eval_lightning(times: &[f32], t: f32) -> f32 {
    let mut dt = f32::INFINITY;
    for &lt in times.iter().rev() {
        if lt <= t {
            dt = t - lt;
            break;
        }
    }
    if dt > 1.2 {
        return 0.0;
    }
    let g = |center: f32, width: f32, amp: f32| -> f32 {
        amp * (-((dt - center).powi(2)) / (width * width)).exp()
    };
    (g(0.04, 0.05, 1.0) + g(0.24, 0.06, 0.7) + 0.25 * (-dt * 3.5).exp()).min(1.0)
}

/// Upstream `k` constants & BeatState.
#[derive(Clone, Debug)]
pub struct BeatState {
    pub neon_groups: [f32; 3],
    pub neon: f32,
    pub warm: f32,
    pub bloom: f32,
    pub thump: f32,
    pub swell_at: [f32; 4],
    pub swell_amp: [f32; 4],
    pub kick_ages: [f32; 4],
    pub kick_amps: [f32; 4],
}

impl Default for BeatState {
    fn default() -> Self {
        Self {
            neon_groups: [1.0; 3],
            neon: 1.0,
            warm: 1.0,
            bloom: 1.0,
            thump: 0.0,
            swell_at: [0.5; 4],
            swell_amp: [0.0; 4],
            kick_ages: [-1.0; 4],
            kick_amps: [0.0; 4],
        }
    }
}

impl BeatState {
    pub fn group(&self, idx: usize) -> f32 {
        self.neon_groups[idx % 3]
    }
    pub fn lightbox(&self, idx: usize) -> f32 {
        1.0 + 0.3 * (self.group(idx) - 1.0)
    }
}

fn pulse_curve(age: f32, attack: f32, fall: f32) -> f32 {
    if age < 0.0 || age >= attack + fall {
        return 0.0;
    }
    if age < attack {
        let u = age / attack;
        u * u * (3.0 - 2.0 * u)
    } else {
        let u = (age - attack) / fall;
        1.0 - u * u * (3.0 - 2.0 * u)
    }
}

/// Live audio beat onset detector + steady beat fallback matching upstream `Rt`, `Jt`, `Gt`, `Kt`.
#[derive(Clone, Debug, Default)]
pub struct MachiBeatEngine {
    pub prev_bass: f32,
    pub last_hit_t: f32,
    pub hits: Vec<(f32, f32, f32, f32, f32)>, // (t, strength, low, mid, high)
    pub smoothed_power: f32,
}

impl MachiBeatEngine {
    pub fn reset(&mut self) {
        self.prev_bass = 0.0;
        self.last_hit_t = -10.0;
        self.hits.clear();
        self.smoothed_power = 0.0;
    }

    pub fn step(
        &mut self,
        t: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        wetness: f32,
        simulated_beat: bool,
    ) -> (f32, BeatState) {
        if paused {
            return (self.smoothed_power, BeatState::default());
        }
        let bass = (audio.bass / 255.0).clamp(0.0, 1.0);
        let low_mid = (audio.low_mid / 255.0).clamp(0.0, 1.0);
        let mid = (audio.mid / 255.0).clamp(0.0, 1.0);
        let vocal = (audio.vocal / 255.0).clamp(0.0, 1.0);
        let treble = (audio.treble / 255.0).clamp(0.0, 1.0);
        let target_pow = if audio.has_spectrum {
            (bass * 0.36 + low_mid * 0.28 + mid * 0.22 + vocal * 0.14).clamp(0.0, 1.0)
        } else {
            (audio.power / 255.0).clamp(0.0, 1.0)
        };
        let tau = if target_pow > self.smoothed_power { 0.06 } else { 0.25 };
        if dt > 0.0 {
            let k = 1.0 - (-dt / tau).exp();
            self.smoothed_power += (target_pow - self.smoothed_power) * k;
        }

        // Detect real audio kick/snare peaks for live hit buffer
        let flux = (bass - self.prev_bass).max(0.0);
        self.prev_bass = bass;
        let strength = (bass * 0.65 + flux * 1.4).clamp(0.0, 1.0);
        if bass > 0.36 && flux > 0.06 && (t - self.last_hit_t).abs() >= 0.33 {
            self.last_hit_t = t;
            self.hits.push((
                t,
                strength,
                bass,
                mid,
                treble,
            ));
            if self.hits.len() > 32 {
                self.hits.remove(0);
            }
        }
        // Purge hits older than 3s or in future (after seek-back)
        self.hits.retain(|&(ht, _, _, _, _)| ht <= t && t - ht < 3.0);

        let mut beat = BeatState::default();
        if !self.hits.is_empty() {
            // Evaluate live onset buffer (`Lt` + `Gt` + `Kt`)
            let max_span = (0.4f32 + 1.5).max(0.6 + 2.2);
            let mut groups = [0.0f32; 3];
            let mut warm_peak = 0.0f32;
            for (idx, &(ht, st, low, mid, high)) in self.hits.iter().enumerate() {
                let age = t - ht;
                if age < 0.0 || age >= max_span {
                    continue;
                }
                let downbeat = idx % 4 == 0;
                let tone_s = (0.4 + 0.9 * (mid + high)).max(0.0);
                let l = st * tone_s * (if downbeat { 1.2 } else { 1.0 }) * pulse_curve(age, 0.4, 1.5);
                let g = idx % 3;
                groups[g] = groups[g].max(l);
                if downbeat {
                    let w = st * (0.4 + 1.8 * low).max(0.0) * pulse_curve(age, 0.6, 2.2);
                    warm_peak = warm_peak.max(w);
                }
            }
            let avg = (groups[0] + groups[1] + groups[2]) / 3.0;
            for i in 0..3 {
                beat.neon_groups[i] = (1.0 + (0.2 * groups[i] + 0.2 * (groups[i] - avg))).max(0.0);
            }
            beat.neon = 1.0 + 0.2 * avg;
            beat.warm = 1.0 + 0.08 * warm_peak;
            beat.bloom = 1.0 + 0.1 * avg;

            // Ripple rings (`Gt`) + Screen swell (`Kt`)
            let mut thump = 0.0f32;
            let mut r_idx = 0usize;
            for &(ht, st, _, _, _) in self.hits.iter().rev() {
                let age = t - ht;
                if age >= 0.0 && age < 1.3 && r_idx < 4 {
                    beat.kick_ages[r_idx] = age;
                    beat.kick_amps[r_idx] = st;
                    thump = thump.max(0.55 * st * (-age / 0.14).exp());
                    r_idx += 1;
                }
            }
            beat.thump = thump * (1.0 - smoothstep(0.1, 0.6, wetness));

            let mut s_idx = 0usize;
            for (k_i, &(ht, st, _, _, _)) in self.hits.iter().enumerate().rev() {
                let age = t - ht;
                if age >= 0.0 && age < 1.4 && s_idx < 4 {
                    beat.swell_at[s_idx] = 0.15 + 0.7 * ((k_i as f32 * 0.618034).fract());
                    beat.swell_amp[s_idx] = st * pulse_curve(age, 0.25, 1.15);
                    s_idx += 1;
                }
            }
        } else if simulated_beat && t >= 0.0 {
            // Upstream `Rt` + `Jt` steady beat fallback (period 0.75s, beatsPerBar 4, neon 0.8, screen 0.6)
            let period = 0.75f32;
            let span = (0.4f32 + 1.5).max(0.6 + 2.2);
            let cur_beat = (t / period).floor() as i32;
            let mut groups = [0.0f32; 3];
            let mut warm_peak = 0.0f32;
            for b in (0..=cur_beat).rev() {
                let age = t - b as f32 * period;
                if age >= span {
                    break;
                }
                let downbeat = b.rem_euclid(4) == 0;
                let l = (if downbeat { 1.2 } else { 1.0 }) * pulse_curve(age, 0.4, 1.5);
                let g = (b as usize) % 3;
                groups[g] = groups[g].max(l);
                if downbeat {
                    warm_peak = warm_peak.max(pulse_curve(age, 0.6, 2.2));
                }
            }
            let avg = (groups[0] + groups[1] + groups[2]) / 3.0;
            let scale = 0.8f32;
            for i in 0..3 {
                beat.neon_groups[i] =
                    (1.0 + scale * (0.2 * groups[i] + 0.2 * (groups[i] - avg))).max(0.0);
            }
            beat.neon = 1.0 + scale * 0.2 * avg;
            beat.warm = 1.0 + scale * 0.08 * warm_peak;
            beat.bloom = 1.0 + scale * 0.1 * avg;

            // `Jt` screen swell on odd half-beats
            let c = period * 2.0;
            let u_start = ((t - period) / c).floor() as i32;
            let mut l_idx = 0usize;
            for u in (0..=u_start).rev() {
                if l_idx >= 4 {
                    break;
                }
                let age = t - (u as f32 * c + period);
                if age >= 0.25 + 1.15 {
                    break;
                }
                beat.swell_at[l_idx] = 0.15 + 0.7 * ((u as f32 * 0.618034).fract());
                beat.swell_amp[l_idx] = 0.6 * pulse_curve(age, 0.25, 1.15);
                l_idx += 1;
            }
        }

        (self.smoothed_power, beat)
    }
}

/// Depth of Field & Tilt-Shift math (`Wr(tuning, zoomRatio)` + `Lr(max(cocPx, tiltPx))`).
#[derive(Clone, Copy, Debug)]
pub struct LensParams {
    pub focus_depth: f32,
    pub focus_band: f32,
    pub focus_falloff: f32,
    pub coc_radius_px: f32,
    pub tilt_radius_px: f32,
    pub bokeh_level: usize,
    pub bokeh_level_coc: f32,
    pub bokeh_taps: u32,
    pub bokeh_scale: f32,
    pub dof_active: bool,
}

pub fn eval_lens_params(
    tuning: &MachiTuning,
    zoom_ratio: f32,
    height_px: f32,
    focus_depth: f32,
) -> LensParams {
    let n = 8.0 / tuning.aperture.max(0.5);
    let r = tuning.dof_range / zoom_ratio.max(0.001);
    let focus_band = (3.4 * r) / n;
    let focus_falloff = (7.5 * r) / n.sqrt();
    let base_ur = 0.012f32;
    let coc_px = (base_ur * tuning.dof * n).max(0.0) * height_px;
    let tilt_px = (base_ur * tuning.dof.max(1.0) * tuning.tilt_shift).max(0.0) * height_px;
    let dof_active = coc_px > 0.5 || tilt_px > 0.5;
    let max_r = coc_px.max(tilt_px);

    // Lr(max_r)
    let mut level = 0usize;
    let mut lc = max_r * 0.5;
    while lc > 8.0 && level < 4 {
        level += 1;
        lc *= 0.5;
    }
    let taps = ((std::f32::consts::PI * lc * lc) * 0.25).ceil().clamp(12.0, 48.0) as u32;
    let scale = 2.0f32.powi((level + 1) as i32);

    LensParams {
        focus_depth,
        focus_band,
        focus_falloff,
        coc_radius_px: if dof_active { coc_px } else { 0.0 },
        tilt_radius_px: if dof_active { tilt_px } else { 0.0 },
        bokeh_level: level,
        bokeh_level_coc: lc.max(1.0),
        bokeh_taps: taps,
        bokeh_scale: scale,
        dof_active,
    }
}

/// Active board target (`dn` in `createMachiRuntime.js`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardTarget {
    Card,
    Line(usize),
}

pub fn resolve_board_target(lines: &[LyricLine], t: f32, show_text: bool) -> BoardTarget {
    if !show_text {
        return BoardTarget::Card;
    }
    let mut found: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.start <= t + 0.12 {
            found = Some(i);
        } else {
            break;
        }
    }
    let Some(idx) = found else {
        return BoardTarget::Card;
    };
    let line = &lines[idx];
    if line.full_text.trim().is_empty() {
        return BoardTarget::Card;
    }
    let end = line.end.max(line.start + 1.5);
    let next_start = lines.get(idx + 1).map(|l| l.start);
    if t > end + 2.6 && next_start.is_none_or(|ns| ns - 0.12 > t) {
        BoardTarget::Card
    } else {
        BoardTarget::Line(idx)
    }
}

/// Shared ticker string `yn`.
pub fn format_ticker_text(target: BoardTarget, lines: &[LyricLine], song: &LyricSong, fallback: &str) -> String {
    let song_title = song.source.title.as_deref().unwrap_or("");
    let song_artist = song.source.artist.as_deref().unwrap_or("");
    let title = if song_title.is_empty() { fallback } else { song_title };
    match target {
        BoardTarget::Card => {
            if song_artist.is_empty() {
                format!("♪ {title}   ◆   OPEN 24H   ◆   ")
            } else {
                format!("♪ {title} — {song_artist}   ◆   OPEN 24H   ◆   ")
            }
        }
        BoardTarget::Line(idx) => {
            let next = lines
                .get(idx + 1..)
                .and_then(|s| s.iter().find(|l| !l.full_text.trim().is_empty()));
            let tr = song
                .source
                .lines
                .get(idx)
                .and_then(|l| l.translation.as_deref())
                .filter(|s| !s.trim().is_empty());
            let mut parts = Vec::new();
            if let Some(n) = next {
                parts.push(format!("NEXT ▸ {}", n.full_text.trim()));
            }
            if let Some(t) = tr {
                parts.push(format!("◆ {}", t.trim()));
            }
            if parts.is_empty() {
                format!("♪ {title}   ◆   ")
            } else {
                format!("{}   ", parts.join("   "))
            }
        }
    }
}

/// Check `Vec4` helper
#[allow(dead_code)]
pub fn vec4_from_slice(a: [f32; 4]) -> Vec4 {
    Vec4::from(a)
}

#[allow(dead_code)]
pub fn vec2_from_slice(a: [f32; 2]) -> Vec2 {
    Vec2::from(a)
}

#[allow(dead_code)]
pub fn vec3_from_slice(a: [f32; 3]) -> Vec3 {
    Vec3::from(a)
}


#[test]
fn visualizer_seed_hash_and_mulberry32_match_utf16_reference() {
    // Integer outputs of createVisualizerRng(key) * 2^32, before f32 rounding.
    let key = "夜航🌠";
    assert_eq!(hash_seed(key), 3_889_339_287);
    let mut rng = SeedRng::from_str(key);
    assert_eq!(
        std::array::from_fn(|_| rng.next_u32()),
        [92_491_162, 1_876_135_137, 1_516_840_443, 212_848_577, 1_777_434_367],
    );
}
