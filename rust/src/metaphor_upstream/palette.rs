//! Metaphor tuning defaults (`Mo` in `main-DmkUcOks.js`), palette builder (`zn`/`Rn`),
//! and keyword color matcher (`keywordTints` in `createMetaphorRuntime.js`).

use folia_core::{word_color_ranges, Rgb, Theme};

/// Upstream `Mo` defaults (`main-DmkUcOks.js`) + runtime `seeThrough`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetaphorTuning {
    pub cut_pace: f32,
    pub camera_motion: f32,
    pub flow: f32,
    pub blobs: f32,
    pub halftone: f32,
    pub grain: f32,
    pub negative: bool,
    pub flip: bool,
    pub keyword_colors: bool,
    pub transitions: bool,
    pub see_through: bool,
}

impl Default for MetaphorTuning {
    fn default() -> Self {
        Self {
            cut_pace: 1.0,
            camera_motion: 1.0,
            flow: 1.0,
            blobs: 1.0,
            halftone: 1.0,
            grain: 1.0,
            negative: true,
            flip: false,
            keyword_colors: false,
            transitions: true,
            see_through: false,
        }
    }
}

/// Upstream `Q` fallback palette.
const DEFAULT_PAPER: [f32; 3] = [0.06, 0.06, 0.07];
const DEFAULT_INK: [f32; 3] = [0.95, 0.94, 0.9];
const DEFAULT_ACCENT: [f32; 3] = [0.9, 0.3, 0.2];
const DEFAULT_TONE: [f32; 3] = [0.5, 0.5, 0.52];

#[inline]
fn rgb_to_f32(c: Rgb) -> [f32; 3] {
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
    ]
}

/// Upstream `Pn(e)` relative luminance.
#[inline]
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Upstream `Fn(e, t, n)`.
#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Upstream `In(e, t)`.
#[inline]
fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Upstream `Ln(e, t, n, r)`.
fn nudge_away(color: [f32; 3], paper: [f32; 3], ink: [f32; 3], min_dist: f32) -> [f32; 3] {
    let mut cur = color;
    let mut step = 0.2_f32;
    while dist3(cur, paper) < min_dist && step <= 0.7 + 1e-5 {
        cur = mix3(color, ink, step);
        step += 0.1;
    }
    cur
}

pub fn hex_to_rgb01(hex: &str) -> Option<[f32; 3]> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetaphorPalette {
    pub paper: [f32; 3],
    pub ink: [f32; 3],
    pub accent: [f32; 3],
    pub tone: [f32; 3],
}

impl MetaphorPalette {
    /// Upstream `zn(theme, flip)`.
    pub fn build(theme: &Theme, flip: bool) -> Self {
        let bg_raw = rgb_to_f32(theme.background);
        let fg_raw = rgb_to_f32(theme.primary);
        let sec_raw = rgb_to_f32(theme.secondary);
        let acc_raw = rgb_to_f32(theme.accent);

        let mut paper = if bg_raw == [0.0, 0.0, 0.0] {
            // Host Rgb default might still be valid black; keep Theme color directly
            bg_raw
        } else {
            bg_raw
        };
        let mut ink = fg_raw;
        if (lum(ink) - lum(paper)).abs() < 0.18 {
            ink = if lum(paper) > 0.5 {
                [0.08, 0.08, 0.09]
            } else {
                DEFAULT_INK
            };
        }
        if flip {
            std::mem::swap(&mut paper, &mut ink);
        }
        let tone = nudge_away(
            if sec_raw == [0.0, 0.0, 0.0] && lum(paper) < 0.02 {
                DEFAULT_TONE
            } else {
                sec_raw
            },
            paper,
            ink,
            0.22,
        );
        let mut accent = nudge_away(
            if acc_raw == [0.0, 0.0, 0.0] && lum(paper) < 0.02 {
                DEFAULT_ACCENT
            } else {
                acc_raw
            },
            paper,
            ink,
            0.25,
        );
        if dist3(accent, ink) < 0.25 {
            accent = mix3(paper, ink, 0.42);
        }
        let _ = DEFAULT_PAPER;
        Self {
            paper,
            ink,
            accent,
            tone,
        }
    }

    /// Upstream `Rn(hex, palette)`.
    pub fn resolve_word_tint(&self, tint: Option<[f32; 3]>) -> [f32; 3] {
        match tint {
            Some(rgb) => nudge_away(rgb, self.paper, self.ink, 0.25),
            None => self.accent,
        }
    }
}

/// Match upstream `keywordTints(tokens)` using `folia_core::resolve_word_colors` + `word_color_ranges`.
pub fn resolve_token_tints(
    tokens: &[(String, bool)], // (text, is_space)
    theme: &Theme,
    keyword_colors: bool,
) -> Vec<Option<[f32; 3]>> {
    let mut out = vec![None; tokens.len()];
    let resolved = if keyword_colors {
        theme.word_colors.as_slice()
    } else {
        &[]
    };
    if resolved.is_empty() {
        return out;
    }
    let full_text: String = tokens.iter().map(|(s, _)| s.as_str()).collect();
    let ranges = word_color_ranges(&full_text, &resolved);
    if ranges.is_empty() {
        return out;
    }
    let mut offset = 0usize;
    for (idx, (text, is_space)) in tokens.iter().enumerate() {
        let len = text.len();
        let end = offset + len;
        if !*is_space {
            if let Some(found) = ranges
                .iter()
                .find(|wc| offset < wc.range.end && wc.range.start < end)
            {
                out[idx] = Some(rgb_to_f32(found.color));
            }
        }
        offset = end;
    }
    out
}
