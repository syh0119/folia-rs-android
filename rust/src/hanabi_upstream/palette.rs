//! Hanabi palette presets, color-mode resolution (`theme` / `vivid` / `mixed`),
//! contrast guards, sky gradient stops, and tuning defaults (`Ma`).

use folia_core::{Rgb, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Theme,
    Vivid,
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderQuality {
    Full,
    Balanced,
    Low,
}

impl RenderQuality {
    pub fn glow_scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Balanced => 0.7,
            Self::Low => 0.5,
        }
    }

    pub fn ambient_scale(self) -> f32 {
        match self {
            Self::Full | Self::Balanced => 1.0,
            Self::Low => 0.6,
        }
    }
}

/// Exact `Ma` defaults from `main-DmkUcOks.js`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HanabiTuning {
    pub color_mode: ColorMode,
    pub spark_amount: f32,
    pub ornament_amount: f32,
    pub text_motion: f32,
    pub block_opacity: f32,
    pub rise_speed: f32,
    pub spin: f32,
    pub ambient: f32,
    pub glow: f32,
    pub bloom: f32,
    pub chorus_bloom: f32,
    pub launches: bool,
    pub overlay_frame: bool,
    pub text_only: bool,
    pub sky: f32,
    pub collage: f32,
    pub render_quality: RenderQuality,
}

impl Default for HanabiTuning {
    fn default() -> Self {
        Self {
            color_mode: ColorMode::Mixed,
            spark_amount: 1.0,
            ornament_amount: 1.0,
            text_motion: 1.0,
            block_opacity: 1.0,
            rise_speed: 1.0,
            spin: 1.0,
            ambient: 1.0,
            glow: 1.0,
            bloom: 0.8,
            chorus_bloom: 1.3,
            launches: true,
            overlay_frame: true,
            text_only: false,
            sky: 0.85,
            collage: 1.0,
            render_quality: RenderQuality::Full,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteId {
    Night,
    Festival,
    Pastel,
    Mono,
    Gold,
    Neon,
    Sakura,
    Kawaii,
    Ocean,
}

#[derive(Clone, Debug)]
pub struct HanabiPalette {
    pub ink: u32,
    pub paper: u32,
    pub blocks: Vec<u32>,
    pub sparks: Vec<u32>,
    pub accent: u32,
    pub glow: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct InkTints {
    pub ink: u32,
    pub sung: u32,
    pub flash: u32,
    pub back: u32,
}

pub const KAWAII_STICKER_RING: [u32; 6] = [
    16_757_713, 12_120_806, 16_773_544, 14_140_671, 16_763_304, 11_066_623,
];
pub const POP_ICON_RING: [u32; 5] = [16_736_162, 4_174_591, 16_753_434, 10_185_727, 3_066_272];
pub const DARK_INK: u32 = 2_826_045; // 0x2b1f3d (`Ve`)
pub const PATCH_DARK_BG: u32 = 1_906_744; // 0x1d1838 (`Ft`)
pub const LIGHT_INK: u32 = 16_777_215; // 0xffffff (`He`)
pub const WARM_GOLD_BASE: u32 = 16_762_720; // 0xffc760 (`At` / `re`)
pub const SKY_CLEAR_HEX: u32 = 0x0b0d24; // `Gi`

const VE_THRESHOLD: f32 = 0.2;

pub fn rgb_u32_to_unit(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 0xff) as f32 / 255.0,
        ((c >> 8) & 0xff) as f32 / 255.0,
        (c & 0xff) as f32 / 255.0,
    ]
}

pub fn rgb_u32_to_rgba(c: u32, alpha: f32) -> [f32; 4] {
    let [r, g, b] = rgb_u32_to_unit(c);
    [r, g, b, alpha.clamp(0.0, 1.0)]
}

pub fn unit_to_rgb_u32(rgb: [f32; 3]) -> u32 {
    let conv = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (conv(rgb[0]) << 16) | (conv(rgb[1]) << 8) | conv(rgb[2])
}

pub fn mix_u32(a: u32, b: u32, t: f32) -> u32 {
    let r = t.clamp(0.0, 1.0);
    if r <= 0.0 {
        return a;
    }
    if r >= 1.0 {
        return b;
    }
    let ra = ((a >> 16) & 0xff) as f32;
    let ga = ((a >> 8) & 0xff) as f32;
    let ba = (a & 0xff) as f32;
    let rb = ((b >> 16) & 0xff) as f32;
    let gb = ((b >> 8) & 0xff) as f32;
    let bb = (b & 0xff) as f32;
    let rr = (ra + (rb - ra) * r).round().clamp(0.0, 255.0) as u32;
    let gg = (ga + (gb - ga) * r).round().clamp(0.0, 255.0) as u32;
    let bb = (ba + (bb - ba) * r).round().clamp(0.0, 255.0) as u32;
    (rr << 16) | (gg << 8) | bb
}

pub fn darken_u32(c: u32, t: f32) -> u32 {
    let k = (1.0 - t).clamp(0.0, 1.0);
    let r = (((c >> 16) & 0xff) as f32 * k).round() as u32;
    let g = (((c >> 8) & 0xff) as f32 * k).round() as u32;
    let b = ((c & 0xff) as f32 * k).round() as u32;
    (r << 16) | (g << 8) | b
}

pub fn lighten_u32(c: u32, t: f32) -> u32 {
    mix_u32(c, LIGHT_INK, t)
}

pub fn parse_hex_color(s: &str) -> Option<[f32; 3]> {
    let raw = s.trim();
    if let Some(hex) = raw.strip_prefix('#') {
        if hex.len() == 6 {
            let v = u32::from_str_radix(hex, 16).ok()?;
            return Some(rgb_u32_to_unit(v));
        }
        if hex.len() == 3 {
            let b = hex.as_bytes();
            let dup = |ch: u8| -> Option<u32> {
                let n = (ch as char).to_digit(16)?;
                Some(n * 17)
            };
            let r = dup(b[0])? as f32 / 255.0;
            let g = dup(b[1])? as f32 / 255.0;
            let bl = dup(b[2])? as f32 / 255.0;
            return Some([r, g, bl]);
        }
    }
    None
}

pub fn theme_rgb_u32(s: &str, fallback: u32) -> u32 {
    parse_hex_color(s).map(unit_to_rgb_u32).unwrap_or(fallback)
}

pub fn theme_arr_u32(rgb: Rgb) -> u32 {
    ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | (rgb.b as u32)
}

fn rgb_to_hsl(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return [0.0, 0.0, l];
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    [h, s, l]
}

fn hsl_to_rgb(hsl: [f32; 3]) -> [f32; 3] {
    let [h, s, l] = hsl;
    if s <= 0.0 {
        return [l, l, l];
    }
    let r = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let i = 2.0 * l - r;
    let hue = |e: f32| {
        let t = if e < 0.0 {
            e + 1.0
        } else if e > 1.0 {
            e - 1.0
        } else {
            e
        };
        if t < 1.0 / 6.0 {
            i + (r - i) * 6.0 * t
        } else if t < 0.5 {
            r
        } else if t < 2.0 / 3.0 {
            i + (r - i) * (2.0 / 3.0 - t) * 6.0
        } else {
            i
        }
    };
    [hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0)]
}

fn hue_lerp(a: f32, b: f32, t: f32) -> f32 {
    let mut r = b - a;
    if r > 0.5 {
        r -= 1.0;
    }
    if r < -0.5 {
        r += 1.0;
    }
    (a + r * t + 1.0).rem_euclid(1.0)
}

fn boost_color(c: u32, min_sat: f32, min_l: f32, max_l: f32) -> u32 {
    let [h, s, l] = rgb_to_hsl(rgb_u32_to_unit(c));
    let ns = if s < 0.05 { s } else { s.max(min_sat) };
    let nl = l.clamp(min_l, max_l);
    unit_to_rgb_u32(hsl_to_rgb([h, ns, nl]))
}

#[inline]
fn srgb_lin(c: f32) -> f32 {
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn rel_luminance(c: u32) -> f32 {
    let [r, g, b] = rgb_u32_to_unit(c);
    0.2126 * srgb_lin(r) + 0.7152 * srgb_lin(g) + 0.0722 * srgb_lin(b)
}

pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn ensure_block_contrast(block: u32, ink: u32) -> u32 {
    if contrast_ratio(block, ink) >= 3.2 {
        return block;
    }
    let [h, s, l] = rgb_to_hsl(rgb_u32_to_unit(block));
    let ink_light = rel_luminance(ink) > 0.5;
    for step in 1..=20 {
        let nl = (if ink_light {
            l - step as f32 * 0.04
        } else {
            l + step as f32 * 0.04
        })
        .clamp(0.0, 1.0);
        let cand = unit_to_rgb_u32(hsl_to_rgb([h, s, nl]));
        if contrast_ratio(cand, ink) >= 3.2 {
            return cand;
        }
    }
    if ink_light { 0 } else { LIGHT_INK }
}

pub fn ensure_min_contrast(fg: u32, bg: u32, target: f32) -> u32 {
    if contrast_ratio(fg, bg) >= target {
        return fg;
    }
    let [h, s, l] = rgb_to_hsl(rgb_u32_to_unit(fg));
    let dirs = if rel_luminance(bg) > 0.18 { [-1.0f32, 1.0] } else { [1.0, -1.0] };
    for step in 1..=25 {
        for &d in &dirs {
            let nl = (l + d * step as f32 * 0.04).clamp(0.0, 1.0);
            let cand = unit_to_rgb_u32(hsl_to_rgb([h, s, nl]));
            if contrast_ratio(cand, bg) >= target {
                return cand;
            }
        }
    }
    if contrast_ratio(0, bg) >= contrast_ratio(LIGHT_INK, bg) {
        0
    } else {
        LIGHT_INK
    }
}

pub fn fallback_bg_for_paper(paper: u32) -> u32 {
    if rel_luminance(paper) > 0.5 {
        724_260
    } else {
        15_986_665
    }
}

pub fn resolve_ink_tints(pal: &HanabiPalette, preferred_ink: u32, on_bg: u32) -> InkTints {
    let ink = ensure_min_contrast(preferred_ink, on_bg, 3.0);
    let mut cands = Vec::with_capacity(2 + pal.sparks.len());
    cands.push(pal.accent);
    cands.extend_from_slice(&pal.sparks);
    cands.push(pal.glow);
    let sung = cands
        .into_iter()
        .find(|&c| contrast_ratio(c, on_bg) >= 3.0 && contrast_ratio(c, ink) >= 1.3)
        .unwrap_or_else(|| ensure_min_contrast(pal.accent, on_bg, 3.0));
    let flash = ensure_min_contrast(pal.glow, on_bg, 2.0);
    let back = ensure_min_contrast(pal.sparks.first().copied().unwrap_or(pal.accent), on_bg, 2.0);
    InkTints {
        ink,
        sung,
        flash,
        back,
    }
}

struct PalettePreset {
    blocks: &'static [u32],
    sparks: &'static [u32],
    accent: u32,
    glow: u32,
}

fn preset_data(id: PaletteId) -> PalettePreset {
    match id {
        PaletteId::Night => PalettePreset {
            blocks: &[1_911_674, 14_036_852, 5_979_332],
            sparks: &[16_765_286, 16_740_261, 8_118_258, 16_777_215, 12_033_279],
            accent: 16_765_286,
            glow: 16_769_955,
        },
        PaletteId::Festival => PalettePreset {
            blocks: &[15_073_331, 1_986_722, 14_239_759],
            sparks: &[16_763_930, 16_724_821, 3_983_615, 7_208_858, 16_777_215],
            accent: 16_761_856,
            glow: 16_753_226,
        },
        PaletteId::Pastel => PalettePreset {
            blocks: &[16_752_320, 9_427_199, 16_773_258],
            sparks: &[16_762_081, 11_069_695, 16_774_576, 13_942_783],
            accent: 16_744_370,
            glow: 16_773_366,
        },
        PaletteId::Mono => PalettePreset {
            blocks: &[16_052_714, 13_222_835],
            sparks: &[16_777_215, 15_262_416, 16_774_102],
            accent: 16_777_215,
            glow: 16_775_142,
        },
        PaletteId::Gold => PalettePreset {
            blocks: &[15_904_798, 16_767_344, 16_773_577],
            sparks: &[16_765_806, 16_756_283, 16_773_569, 16_747_069],
            accent: 16_763_210,
            glow: 16_764_784,
        },
        PaletteId::Neon => PalettePreset {
            blocks: &[16_722_902, 58_879, 8_006_911],
            sparks: &[16_722_902, 61_695, 12_123_935, 16_777_215, 9_399_295],
            accent: 61_695,
            glow: 16_739_312,
        },
        PaletteId::Sakura => PalettePreset {
            blocks: &[16_736_158, 16_774_392, 16_758_994],
            sparks: &[16_758_741, 16_777_215, 16_740_270, 16_769_260],
            accent: 16_732_051,
            glow: 16_766_696,
        },
        PaletteId::Kawaii => PalettePreset {
            blocks: &[16_744_118, 8_378_623, 16_769_126],
            sparks: &[16_757_721, 10_547_455, 16_774_048, 14_268_671, 16_777_215],
            accent: 16_736_162,
            glow: 16_765_416,
        },
        PaletteId::Ocean => PalettePreset {
            blocks: &[679_167, 49_848, 15_398_655],
            sparks: &[6_087_167, 2_883_541, 16_777_215, 5_080_831],
            accent: 6_087_167,
            glow: 11_071_743,
        },
    }
}

fn theme_derived_palette(theme: &Theme) -> (Vec<u32>, Vec<u32>, u32, u32) {
    let primary = theme_arr_u32(theme.primary);
    let accent = theme_arr_u32(theme.accent);
    let secondary = theme_arr_u32(theme.secondary);
    let spark = |c: u32| boost_color(c, 0.6, 0.58, 0.8);
    (
        vec![
            boost_color(accent, 0.55, 0.3, 0.7),
            boost_color(primary, 0.45, 0.25, 0.75),
            boost_color(secondary, 0.5, 0.3, 0.7),
        ],
        vec![spark(accent), spark(primary), spark(secondary), LIGHT_INK],
        spark(accent),
        boost_color(accent, 0.5, 0.75, 0.88),
    )
}

/// Exact `Qe(id, theme, colorMode)` from `createHanabiPixiRuntime.js` L1216.
pub fn build_palette(id: PaletteId, theme: &Theme, mode: ColorMode, dark_sky: bool) -> HanabiPalette {
    let preset = preset_data(id);
    let bg_u32 = if dark_sky {
        SKY_CLEAR_HEX
    } else {
        theme_arr_u32(theme.background)
    };

    let (blocks_raw, sparks_raw, accent, glow) = match mode {
        ColorMode::Theme => theme_derived_palette(theme),
        ColorMode::Mixed => {
            let accent_u32 = theme_arr_u32(theme.accent);
            let accent_hsl = rgb_to_hsl(rgb_u32_to_unit(accent_u32));
            if accent_hsl[1] < VE_THRESHOLD {
                (
                    preset.blocks.to_vec(),
                    preset.sparks.to_vec(),
                    preset.accent,
                    preset.glow,
                )
            } else {
                let derived = theme_derived_palette(theme);
                let shift = |c: u32| {
                    let [h, s, l] = rgb_to_hsl(rgb_u32_to_unit(c));
                    if s < 0.05 {
                        c
                    } else {
                        unit_to_rgb_u32(hsl_to_rgb([hue_lerp(h, accent_hsl[0], 0.4), s, l]))
                    }
                };
                let mut blks = vec![derived.0[0]];
                blks.extend(preset.blocks.iter().skip(1).map(|&c| shift(c)));
                let mut spks = vec![derived.1[0]];
                spks.extend(preset.sparks.iter().skip(1).map(|&c| shift(c)));
                (blks, spks, derived.2, shift(preset.glow))
            }
        }
        ColorMode::Vivid => (
            preset.blocks.to_vec(),
            preset.sparks.to_vec(),
            preset.accent,
            preset.glow,
        ),
    };

    let paper = if rel_luminance(bg_u32) > 0.4 {
        DARK_INK
    } else {
        LIGHT_INK
    };
    let min_contrast_for = |candidate: u32| -> f32 {
        blocks_raw
            .iter()
            .map(|&b| contrast_ratio(b, candidate))
            .fold(f32::INFINITY, f32::min)
    };
    let ink = if min_contrast_for(DARK_INK) >= min_contrast_for(LIGHT_INK) {
        DARK_INK
    } else {
        LIGHT_INK
    };

    let blocks = blocks_raw
        .into_iter()
        .map(|b| ensure_block_contrast(b, ink))
        .collect();

    HanabiPalette {
        ink,
        paper,
        blocks,
        sparks: sparks_raw,
        accent,
        glow,
    }
}

/// 4-stop vertical gradient matching `Di` / `Oi` (`createHanabiPixiRuntime.js` L8678).
pub fn sky_gradient_stops(theme: &Theme) -> [([f32; 3], f32); 4] {
    let accent_u32 = theme_arr_u32(theme.accent);
    let [h, sat, _] = rgb_to_hsl(rgb_u32_to_unit(accent_u32));
    let shift = |base: f32| {
        if sat < 0.2 {
            base
        } else {
            let mut r = h - base;
            if r > 0.5 {
                r -= 1.0;
            }
            if r < -0.5 {
                r += 1.0;
            }
            (base + r * 0.3).rem_euclid(1.0)
        }
    };
    [
        (hsl_to_rgb([shift(0.66), 0.62, 0.06]), 0.0),
        (hsl_to_rgb([shift(0.70), 0.50, 0.11]), 0.45),
        (hsl_to_rgb([shift(0.80), 0.48, 0.19]), 0.82),
        (hsl_to_rgb([shift(0.90), 0.55, 0.27]), 1.0),
    ]
}
