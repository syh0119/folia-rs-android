//! Tempera palette builder & tuning matching upstream `main-DmkUcOks.js` (`hh`)
//! and `visualizerModes-Btrxds7I.js`.

use folia_core::{Rgb, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Duo,
    Mono,
    Gradient,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemperaTuning {
    pub camera_intensity: f32,
    pub glyph_motion: f32,
    pub whole_line_lyrics: bool,
    pub glyph_settle_stretch: f32,
    pub depth_of_field: f32,
    pub depth_pan: f32,
    pub glyph_depth: f32,
    pub color_mode: ColorMode,
    pub show_blocks: bool,
    pub show_decor: bool,
    pub show_corner_marks: bool,
    pub text_inversion: bool,
    pub enable_transitions: bool,
    pub post_process_enabled: bool,
    pub post_process_grain: f32,
    pub post_process_contrast: f32,
    pub post_process_rgb_shift: f32,
    pub post_process_vignette: f32,
    pub post_process_lens_distortion: f32,
}

impl Default for TemperaTuning {
    fn default() -> Self {
        Self {
            camera_intensity: 1.0,
            glyph_motion: 1.0,
            whole_line_lyrics: false,
            glyph_settle_stretch: 0.5,
            depth_of_field: 1.0,
            depth_pan: 1.0,
            glyph_depth: 1.0,
            color_mode: ColorMode::Duo,
            show_blocks: true,
            show_decor: true,
            show_corner_marks: true,
            text_inversion: true,
            enable_transitions: true,
            post_process_enabled: true,
            post_process_grain: 0.2,
            post_process_contrast: 0.0,
            post_process_rgb_shift: 0.0,
            post_process_vignette: 0.85,
            post_process_lens_distortion: 0.3,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TemperaPalette {
    pub paper: [f32; 4],
    pub ink: [f32; 4],
    pub accent: [f32; 4],
    pub line: [f32; 4],
    pub shadow: [f32; 4],
    pub tone1: [f32; 4],
    pub tone2: [f32; 4],
    pub tone3: [f32; 4],
    pub tone4: [f32; 4],
    pub gradient: Option<[[f32; 4]; 4]>,
    pub text_gradient: Option<[[f32; 4]; 4]>,
    pub paper_lum: f32,
    pub ink_lum: f32,
}

#[inline]
fn rgb_to_rgba(c: Rgb, a: f32) -> [f32; 4] {
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        a,
    ]
}

#[inline]
fn mix_c(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        1.0,
    ]
}

#[inline]
fn lum255(c: [f32; 4]) -> f32 {
    (c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722) * 255.0
}

#[inline]
pub fn lum01(c: [f32; 4]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// Upstream `sh(bg, fg)`: guarantee at least 96 luminance contrast on 0..255 scale.
fn ensure_ink(bg: [f32; 4], fg: [f32; 4]) -> [f32; 4] {
    if (lum255(fg) - lum255(bg)).abs() >= 96.0 {
        return fg;
    }
    let fallback = if lum255(bg) < 128.0 {
        [0xf4 as f32 / 255.0, 0xf4 as f32 / 255.0, 0xf2 as f32 / 255.0, 1.0]
    } else {
        [0x14 as f32 / 255.0, 0x14 as f32 / 255.0, 0x14 as f32 / 255.0, 1.0]
    };
    let blended = mix_c(fallback, fg, 0.14);
    if (lum255(blended) - lum255(bg)).abs() >= 96.0 {
        blended
    } else {
        fallback
    }
}

/// Upstream `ch(tinted, target)`: match luminance of `tinted` to `target`.
fn match_lum(tinted: [f32; 4], target: [f32; 4]) -> [f32; 4] {
    let r = lum255(tinted);
    let i = lum255(target);
    if r <= 0.5 {
        return target;
    }
    let scale = i / r;
    let out = [
        (tinted[0] * scale).min(1.0),
        (tinted[1] * scale).min(1.0),
        (tinted[2] * scale).min(1.0),
        1.0,
    ];
    if (lum255(out) - i).abs() > 1.5 {
        target
    } else {
        out
    }
}

const TONE_STOPS: [f32; 4] = [0.12, 0.30, 0.52, 0.72];

pub fn build_palette(theme: &Theme, tuning: &TemperaTuning, cover_colors: &[[f32; 4]]) -> TemperaPalette {
    let bg_raw = rgb_to_rgba(theme.background, 1.0);
    let prim_raw = rgb_to_rgba(theme.primary, 1.0);
    let sec_raw = rgb_to_rgba(theme.secondary, 1.0);
    let acc_raw = rgb_to_rgba(theme.accent, 1.0);

    match tuning.color_mode {
        ColorMode::Mono => {
            let l_bg = (lum01(bg_raw)).clamp(0.0, 1.0);
            let mut l_ink = (lum01(prim_raw)).clamp(0.0, 1.0);
            if (l_ink - l_bg).abs() * 255.0 < 96.0 {
                l_ink = if l_bg < 0.5 { 0xf2 as f32 / 255.0 } else { 0x14 as f32 / 255.0 };
            }
            let paper = [l_bg, l_bg, l_bg, 1.0];
            let ink = [l_ink, l_ink, l_ink, 1.0];
            let tone1 = mix_c(paper, ink, TONE_STOPS[0]);
            let tone2 = mix_c(paper, ink, TONE_STOPS[1]);
            let tone3 = mix_c(paper, ink, TONE_STOPS[2]);
            let tone4 = mix_c(paper, ink, TONE_STOPS[3]);
            let mut line = mix_c(paper, ink, 0.55);
            line[3] = 0.55;
            let mut shadow = mix_c(paper, ink, 0.75);
            shadow[3] = 0.35;
            TemperaPalette {
                paper,
                ink,
                accent: mix_c(paper, ink, 0.85),
                line,
                shadow,
                tone1,
                tone2,
                tone3,
                tone4,
                gradient: None,
                text_gradient: None,
                paper_lum: lum01(paper),
                ink_lum: lum01(ink),
            }
        }
        ColorMode::Gradient => {
            let paper = bg_raw;
            let ink = ensure_ink(paper, prim_raw);
            let fallback_stops = [acc_raw, sec_raw, prim_raw, ink];
            let mut ramp_src = [acc_raw; 4];
            for idx in 0..4 {
                if cover_colors.len() >= 2 {
                    let c = cover_colors[idx.min(cover_colors.len() - 1)];
                    ramp_src[idx] = mix_c(c, fallback_stops[idx], 0.32);
                } else {
                    ramp_src[idx] = fallback_stops[idx];
                }
            }
            let mut sorted = ramp_src;
            sorted.sort_by(|a, b| lum01(*a).total_cmp(&lum01(*b)));
            if lum01(ink) < lum01(paper) {
                sorted.reverse();
            }
            let mut grad = [[0.0_f32; 4]; 4];
            for r in 0..4 {
                let base = mix_c(paper, ink, TONE_STOPS[r]);
                grad[r] = match_lum(mix_c(base, sorted[r], 0.78), base);
            }
            let mut tgrad = [[0.0_f32; 4]; 4];
            let paper_l = lum255(paper);
            for r in 0..4 {
                let mut cand = ramp_src[r];
                if (lum255(cand) - paper_l).abs() < 88.0 {
                    let target = if paper_l < 128.0 { [1.0, 1.0, 1.0, 1.0] } else { [0.06, 0.06, 0.06, 1.0] };
                    for step in 1..=5 {
                        let attempt = mix_c(cand, target, step as f32 * 0.16);
                        if (lum255(attempt) - paper_l).abs() >= 88.0 {
                            cand = attempt;
                            break;
                        }
                    }
                    if (lum255(cand) - paper_l).abs() < 88.0 {
                        cand = mix_c(cand, target, 0.8);
                    }
                }
                tgrad[r] = cand;
            }
            let mut line = mix_c(paper, ink, 0.6);
            line[3] = 0.5;
            let mut shadow = mix_c(paper, ink, 0.8);
            shadow[3] = 0.32;
            TemperaPalette {
                paper,
                ink,
                accent: acc_raw,
                line,
                shadow,
                tone1: grad[0],
                tone2: grad[1],
                tone3: grad[2],
                tone4: grad[3],
                gradient: Some(grad),
                text_gradient: Some(tgrad),
                paper_lum: lum01(paper),
                ink_lum: lum01(ink),
            }
        }
        ColorMode::Duo => {
            let paper = bg_raw;
            let ink = ensure_ink(paper, prim_raw);
            let tone_at = |idx: usize, tint: Option<[f32; 4]>| {
                let base = mix_c(paper, ink, TONE_STOPS[idx]);
                match tint {
                    Some(t) => match_lum(mix_c(base, t, 0.30), base),
                    None => base,
                }
            };
            let tone1 = tone_at(0, Some(acc_raw));
            let tone2 = tone_at(1, Some(sec_raw));
            let tone3 = tone_at(2, Some(acc_raw));
            let tone4 = tone_at(3, None);
            let mut line = mix_c(paper, ink, 0.6);
            line[3] = 0.5;
            let mut shadow = mix_c(paper, ink, 0.8);
            shadow[3] = 0.32;
            TemperaPalette {
                paper,
                ink,
                accent: acc_raw,
                line,
                shadow,
                tone1,
                tone2,
                tone3,
                tone4,
                gradient: None,
                text_gradient: None,
                paper_lum: lum01(paper),
                ink_lum: lum01(ink),
            }
        }
    }
}
