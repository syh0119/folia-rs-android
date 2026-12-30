//! Monet (莫奈) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/monet/`
//! (`mod.rs`, `tuning.rs`, `layout.rs`, `motion.rs`, `card.rs`, `poster.rs`, `ink.rs`,
//! `rail.rs`, `spectrum.rs`, `text.rs`) and `VisualizerMonet.js`.
//!
//! Editorial split poster: typography heading (`artist`, `title`, `album`, vertical gradient rule),
//! depth-3 spring-settled lyric rail with 11%..88% fade mask, soft-edge horizontal word sweep,
//! 7-stop `CHORUS` radial bloom, ERFC card shadows, 280ms `SWAP` translation track,
//! square/rectangular cover-art portrait with hanger pill & gentle sway, and 72-bar / curved-line
//! audio spectrum driven strictly by `AudioFrame` without invented beat shake.

use std::borrow::Cow;
use std::rc::Rc;

use folia_core::{AudioFrame, Line, SubtitleContentMode, Theme, Word};
use folia_lyrics::{graphemes, is_js_space};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::{LyricSong, estimated_words};
use crate::modes::MotionOptions;
use crate::monet_portrait::MonetPortraitDraw;
use crate::quad::QuadInstance;
use crate::upstream_glow::{
    Ease, Transform2D, bg_clear_color, font_style_for, measure_word_css, rgba, theme_for, tween,
};

// ---------------------------------------------------------------------------
// Upstream motion constants (`monet/motion.rs`)
// ---------------------------------------------------------------------------
pub const SCROLL_STIFFNESS: f64 = 142.0;
pub const SCROLL_DAMPING: f64 = 28.0;
pub const SCROLL_MASS: f64 = 0.82;

pub const SCALE_STIFFNESS: f64 = 150.0;
pub const SCALE_DAMPING: f64 = 30.0;
pub const SCALE_MASS: f64 = 0.78;

pub const INTRO_EASE: Ease = Ease::new(0.25, 1.0, 0.5, 1.0);
pub const SWAP_EASE: Ease = Ease::new(0.32, 0.72, 0.0, 1.0);

const RAIL_BACKTRACK_DEPTH: usize = 3;
const SWAP_DURATION: f64 = 0.28;
const CHORUS_FADE_DURATION: f64 = 0.45;
const SPECTRUM_BARS: usize = 72;

// ---------------------------------------------------------------------------
// Upstream tuning (`monet/tuning.rs`)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortraitSource {
    Cover,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortraitStyle {
    Square,
    Rectangular,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioStyle {
    Bar,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonetTuning {
    pub font_scale: f32,
    pub mirror_layout: bool,
    pub keyword_coloring_enabled: bool,
    pub show_description: bool,
    pub description_visibility: Visibility,
    pub portrait_source: PortraitSource,
    pub portrait_style: PortraitStyle,
    pub show_portrait_drag_hanger: bool,
    pub portrait_hanger_visibility: Visibility,
    pub portrait_offset_x: f32,
    pub show_audio_visualization: bool,
    pub audio_style: AudioStyle,
}

impl Default for MonetTuning {
    fn default() -> Self {
        Self {
            font_scale: 1.2,
            mirror_layout: false,
            keyword_coloring_enabled: true,
            show_description: true,
            description_visibility: Visibility::Auto,
            portrait_source: PortraitSource::Cover,
            portrait_style: PortraitStyle::Square,
            show_portrait_drag_hanger: true,
            portrait_hanger_visibility: Visibility::Auto,
            portrait_offset_x: 0.0,
            show_audio_visualization: true,
            audio_style: AudioStyle::Bar,
        }
    }
}

// ---------------------------------------------------------------------------
// Upstream motion math (`monet/motion.rs`)
// ---------------------------------------------------------------------------
pub fn spring_mass(
    from: f64,
    to: f64,
    elapsed: f64,
    stiffness: f64,
    damping: f64,
    mass: f64,
) -> f64 {
    let t = elapsed.max(0.0);
    if t <= 0.0 {
        return from;
    }
    let m = mass.max(0.01);
    let offset = from - to;
    if offset.abs() <= 1e-6 {
        return to;
    }
    let omega_0 = (stiffness / m).sqrt();
    let zeta = damping / (2.0 * (stiffness * m).sqrt());
    let disp = if zeta < 0.9999 {
        let omega_d = omega_0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * omega_0 * t).exp();
        offset * decay * ((omega_d * t).cos() + (zeta * omega_0 / omega_d) * (omega_d * t).sin())
    } else if zeta > 1.0001 {
        let r = (zeta * zeta - 1.0).sqrt();
        let s1 = omega_0 * (-zeta + r);
        let s2 = omega_0 * (-zeta - r);
        let denom = s2 - s1;
        if denom.abs() <= 1e-9 {
            offset * (-omega_0 * t).exp() * (1.0 + omega_0 * t)
        } else {
            let c1 = offset * s2 / denom;
            let c2 = -offset * s1 / denom;
            c1 * (s1 * t).exp() + c2 * (s2 * t).exp()
        }
    } else {
        offset * (-omega_0 * t).exp() * (1.0 + omega_0 * t)
    };
    to + disp
}

#[inline]
pub fn intro(time: f64, delay: f64, duration: f64) -> f64 {
    tween(0.0, 1.0, time - delay, duration, INTRO_EASE)
}

#[inline]
pub fn portrait_sway(time: f64) -> f32 {
    ((time * 0.45).sin() * 0.012 + (time * 0.22).cos() * 0.005) as f32
}

#[inline]
pub fn clamp_font(min_px: f32, vw_coeff: f32, lw: f32, max_px: f32) -> f32 {
    (lw * vw_coeff).clamp(min_px, max_px)
}

#[inline]
pub fn large_screen(lw: f32) -> bool {
    lw >= 1200.0
}

pub fn glow(time: f64, start: f64, end: f64, line_end: f64) -> f64 {
    if time <= start {
        return 0.0;
    }
    // monetLyricMotion.resolveMonetGlow uses a smooth attack and release.
    let rise = (end - start).max(0.001) * 1.18;
    let peak = start + rise;
    let tail = line_end.max(end + 1.05);
    let p = if time <= peak {
        (time - start) / rise
    } else {
        1.0 - (time - peak) / (tail - peak).max(0.18)
    }.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

// ---------------------------------------------------------------------------
// Upstream spectrum math (`monet/spectrum.rs`)
// ---------------------------------------------------------------------------
#[inline]
pub fn energy(audio: &AudioFrame) -> f32 {
    if audio.has_spectrum {
        ((audio.bass * 0.36 + audio.low_mid * 0.28 + audio.mid * 0.22 + audio.vocal * 0.14) / 255.0)
            .clamp(0.0, 1.0)
    } else {
        (audio.power / 255.0).clamp(0.0, 1.0)
    }
}

pub fn sample_spectrum_profile(audio: &AudioFrame, idx: usize, count: usize, time_ms: f64) -> f32 {
    let raw = sample_raw_spectrum_profile(audio, idx, count, time_ms);
    envelope(idx, count) * (0.14 + 0.86 * raw)
}

pub fn sample_raw_spectrum_profile(audio: &AudioFrame, idx: usize, count: usize, time_ms: f64) -> f32 {
    let u = idx as f32 / (count.saturating_sub(1).max(1)) as f32;
    if audio.has_spectrum {
        let bins = &audio.spectrum;
        if !bins.is_empty() {
            // Logarithmic perceptual distribution across bins (ignoring DC + ultrasonic tail).
            let max_bin = (bins.len() - 1).min(96);
            let mapped = (u.powf(1.35) * max_bin as f32).clamp(0.0, max_bin as f32);
            let i0 = mapped.floor() as usize;
            let i1 = (i0 + 1).min(bins.len() - 1);
            let frac = mapped - i0 as f32;
            let bin_v = (f32::from(bins[i0]) * (1.0 - frac) + f32::from(bins[i1]) * frac) / 255.0;
            let band = if u < 0.22 {
                audio.bass / 255.0
            } else if u < 0.48 {
                audio.low_mid / 255.0
            } else if u < 0.74 {
                audio.mid / 255.0
            } else {
                audio.treble / 255.0
            };
            return (bin_v * 0.65 + band * 0.35).clamp(0.0, 1.0);
        }
    }
    wave(u, time_ms, energy(audio))
}

#[inline]
pub fn active_bar_height(raw: f32, max_h: f32) -> f32 {
    (max_h * raw.clamp(0.0, 1.0)).max(2.5)
}

#[inline]
pub fn pulse(audio: &AudioFrame) -> f32 {
    0.85 + 0.15 * energy(audio)
}

#[inline]
pub fn envelope(idx: usize, count: usize) -> f32 {
    let u = idx as f32 / (count.saturating_sub(1).max(1)) as f32;
    let arch = (u * std::f32::consts::PI).sin().powf(0.55);
    0.32 + 0.68 * arch
}

#[inline]
pub fn wave(u: f32, time_ms: f64, power: f32) -> f32 {
    let t = (time_ms * 0.001) as f32;
    let w1 = (u * 9.0 - t * 2.1).sin() * 0.5 + 0.5;
    let w2 = (u * 17.0 + t * 1.4).cos() * 0.5 + 0.5;
    ((0.25 + 0.75 * power) * (w1 * 0.6 + w2 * 0.4)).clamp(0.05, 1.0)
}

// ---------------------------------------------------------------------------
// Upstream layout (`monet/layout.rs`)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    #[inline]
    pub fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }

    #[inline]
    pub fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MonetLayout {
    pub lw: f32,
    pub lh: f32,
    pub shows_portrait: bool,
    pub mirrored: bool,
    pub show_description: bool,
    pub show_hanger: bool,
    pub show_audio: bool,
    pub heading: Rect,
    pub rule: Rect,
    pub rail: Rect,
    pub capsule: Rect,
    pub portrait_frame: Rect,
    pub portrait_inner: Rect,
    pub portrait_radius: f32,
    pub portrait_inner_radius: f32,
    pub hanger: Rect,
    pub audio: Rect,
    pub font_px: f32,
    pub title_px: f32,
    pub artist_px: f32,
    pub album_px: f32,
    pub sub_px: f32,
}

pub fn compute_layout(
    lw: f32,
    lh: f32,
    tuning: MonetTuning,
    font_scale_opt: f32,
    has_description: bool,
) -> MonetLayout {
    let large = large_screen(lw);
    let shows_portrait = lw >= 768.0 && tuning.portrait_source != PortraitSource::None;
    let mirrored = tuning.mirror_layout && shows_portrait;

    let show_description = tuning.show_description
        && match tuning.description_visibility {
            Visibility::Always => true,
            Visibility::Never => false,
            Visibility::Auto => has_description || shows_portrait,
        };
    let show_hanger = tuning.show_portrait_drag_hanger
        && shows_portrait
        && match tuning.portrait_hanger_visibility {
            Visibility::Always => true,
            Visibility::Never => false,
            Visibility::Auto => tuning.portrait_style == PortraitStyle::Rectangular || shows_portrait,
        };
    let show_audio = tuning.show_audio_visualization;

    let pad_x = if large {
        72.0
    } else if shows_portrait {
        44.0
    } else {
        26.0
    };
    let pad_top = if shows_portrait { 40.0 } else { 28.0 };
    let pad_bottom = if shows_portrait { 36.0 } else { 24.0 };

    let font_scale = tuning.font_scale * font_scale_opt;
    let font_px = (clamp_font(20.0, 0.025, lw, 40.0) * font_scale).clamp(16.0, 56.0);
    let title_px = clamp_font(20.0, 0.026, lw, 38.0);
    let artist_px = clamp_font(12.0, 0.012, lw, 16.0);
    let album_px = clamp_font(11.0, 0.011, lw, 14.0);
    let sub_px = (font_px * 0.56).clamp(12.0, 26.0);

    let inner_w = (lw - pad_x * 2.0).max(160.0);
    let inner_h = (lh - pad_top - pad_bottom).max(200.0);

    let audio_h = if show_audio {
        if shows_portrait { 56.0 } else { 44.0 }
    } else {
        0.0
    };
    let capsule_h = if show_description { 28.0 } else { 0.0 };

    let mut capsule = Rect::default();
    let mut portrait_frame = Rect::default();
    let mut portrait_inner = Rect::default();
    let mut portrait_radius = 32.0;
    let mut portrait_inner_radius = 32.0;
    let mut hanger = Rect::default();
    let mut audio = Rect::default();

    let (mut heading, mut rule, mut rail) = if shows_portrait {
        let gap = if large { 56.0 } else { 32.0 };
        let left_w = (inner_w - gap) * 0.56;
        let right_w = (inner_w - gap - left_w).max(160.0);
        let left_x = pad_x;
        let right_x = pad_x + left_w + gap;

        let heading_h = artist_px * 1.4 + title_px * 2.15 + album_px * 1.5 + 14.0;
        let heading = Rect {
            x: left_x + 14.0,
            y: pad_top,
            w: (left_w - 14.0).max(120.0),
            h: heading_h.min(inner_h * 0.34),
        };
        let rule = Rect {
            x: left_x,
            y: pad_top + 4.0,
            w: 2.5,
            h: (heading.h - 8.0).max(32.0),
        };

        let rail_top = heading.y + heading.h + 12.0;
        let rail_bottom = lh - pad_bottom - if show_description { capsule_h + 12.0 } else { 0.0 };
        let rail = Rect {
            x: left_x,
            y: rail_top,
            w: left_w,
            h: (rail_bottom - rail_top).max(120.0),
        };

        if show_description {
            capsule = Rect {
                x: left_x,
                y: lh - pad_bottom - capsule_h,
                w: 176.0_f32.min(left_w),
                h: capsule_h,
            };
        }

        // Right column: portrait centered vertically above audio spectrum
        let avail_right_h = (inner_h - if show_audio { audio_h + 22.0 } else { 0.0 }).max(140.0);
        let (pw, ph) = match tuning.portrait_style {
            PortraitStyle::Square => {
                let side = right_w.min(avail_right_h).clamp(140.0, 420.0);
                portrait_radius = 32.0 * (side / 360.0).clamp(0.65, 1.15);
                portrait_inner_radius = portrait_radius;
                (side, side)
            }
            PortraitStyle::Rectangular => {
                // `rectangular` 0.74 width-to-height ratio (CSS `135.135%`)
                let w = right_w.min(avail_right_h * 0.74).clamp(120.0, 340.0);
                let h = w * 1.351_351_4;
                let s = (w / 280.0).clamp(0.65, 1.15);
                portrait_radius = 34.4 * s;
                portrait_inner_radius = 29.6 * s;
                (w, h)
            }
        };

        let offset_x = tuning.portrait_offset_x.clamp(-150.0, 0.0);
        let px = right_x + (right_w - pw) * 0.5 + offset_x;
        let py = pad_top + (avail_right_h - ph) * 0.5;
        portrait_frame = Rect {
            x: px,
            y: py,
            w: pw,
            h: ph,
        };
        portrait_inner = match tuning.portrait_style {
            PortraitStyle::Square => portrait_frame,
            PortraitStyle::Rectangular => {
                let inset = 7.0;
                Rect {
                    x: px + inset,
                    y: py + inset,
                    w: (pw - inset * 2.0).max(20.0),
                    h: (ph - inset * 2.0).max(20.0),
                }
            }
        };

        if show_hanger {
            let hx = (portrait_frame.x + portrait_frame.w - 32.0 - 12.0).max(portrait_frame.x + 12.0);
            hanger = Rect {
                x: hx,
                y: portrait_frame.y - 12.0,
                w: 12.0,
                h: 56.0,
            };
        }

        if show_audio {
            audio = Rect {
                x: portrait_frame.x,
                y: lh - pad_bottom - audio_h,
                w: portrait_frame.w,
                h: audio_h,
            };
        }
        (heading, rule, rail)
    } else {
        // Compact vertical poster (phone portrait / narrow window < 768 logical px)
        let heading_h = artist_px * 1.4 + title_px * 2.1 + album_px * 1.4 + 12.0;
        let heading = Rect {
            x: pad_x + 12.0,
            y: pad_top,
            w: (inner_w - 12.0).max(120.0),
            h: heading_h.min(inner_h * 0.28),
        };
        let rule = Rect {
            x: pad_x,
            y: pad_top + 4.0,
            w: 2.5,
            h: (heading.h - 8.0).max(28.0),
        };
        let bottom_reserve = if show_audio { audio_h + 14.0 } else { 0.0 }
            + if show_description { capsule_h + 10.0 } else { 0.0 };
        let rail_top = heading.y + heading.h + 10.0;
        let rail = Rect {
            x: pad_x,
            y: rail_top,
            w: inner_w,
            h: (lh - pad_bottom - bottom_reserve - rail_top).max(140.0),
        };
        if show_description {
            capsule = Rect {
                x: pad_x,
                y: rail.y + rail.h + 8.0,
                w: 164.0_f32.min(inner_w),
                h: capsule_h,
            };
        }
        if show_audio {
            audio = Rect {
                x: pad_x,
                y: lh - pad_bottom - audio_h,
                w: inner_w,
                h: audio_h,
            };
        }
        (heading, rule, rail)
    };

    if mirrored {
        let reflect = |r: Rect| -> Rect {
            Rect {
                x: lw - r.x - r.w,
                ..r
            }
        };
        heading = reflect(heading);
        rule = reflect(rule);
        rail = reflect(rail);
        capsule = reflect(capsule);
        portrait_frame = reflect(portrait_frame);
        portrait_inner = reflect(portrait_inner);
        hanger = reflect(hanger);
        audio = reflect(audio);
    }

    MonetLayout {
        lw,
        lh,
        shows_portrait,
        mirrored,
        show_description,
        show_hanger,
        show_audio,
        heading,
        rule,
        rail,
        capsule,
        portrait_frame,
        portrait_inner,
        portrait_radius,
        portrait_inner_radius,
        hanger,
        audio,
        font_px,
        title_px,
        artist_px,
        album_px,
        sub_px,
    }
}

// ---------------------------------------------------------------------------
// Upstream `ink.rs` blur taps & colour mixing
// ---------------------------------------------------------------------------
const BLUR_7_OFFSETS: &[(f32, f32)] = &[
    (0.0, 0.0),
    (0.65, 0.0),
    (0.325, 0.5629),
    (-0.325, 0.5629),
    (-0.65, 0.0),
    (-0.325, -0.5629),
    (0.325, -0.5629),
];

const BLUR_13_OFFSETS: &[(f32, f32)] = &[
    (0.0, 0.0),
    (0.68, 0.0),
    (0.34, 0.5889),
    (-0.34, 0.5889),
    (-0.68, 0.0),
    (-0.34, -0.5889),
    (0.34, -0.5889),
    (1.42, 0.0),
    (0.71, 1.2298),
    (-0.71, 1.2298),
    (-1.42, 0.0),
    (-0.71, -1.2298),
    (0.71, -1.2298),
];

const GLOW_6_OFFSETS: &[(f32, f32)] = &[
    (0.65, 0.0),
    (0.325, 0.5629),
    (-0.325, 0.5629),
    (-0.65, 0.0),
    (-0.325, -0.5629),
    (0.325, -0.5629),
];

#[inline]
pub fn split_alpha(total: f32, taps: usize) -> f32 {
    if taps <= 1 {
        return total;
    }
    1.0 - (1.0 - total.clamp(0.0, 0.999)).powf(1.0 / taps as f32)
}

pub fn blur_offsets(sigma_css: f32) -> &'static [(f32, f32)] {
    if sigma_css < 0.25 {
        &[(0.0, 0.0)]
    } else if sigma_css < 1.5 {
        BLUR_7_OFFSETS
    } else {
        BLUR_13_OFFSETS
    }
}

// ---------------------------------------------------------------------------
// Upstream `rail.rs` tokenization, wrapping & depth-3 spring backtracking
// ---------------------------------------------------------------------------
#[derive(Debug, Clone)]
pub struct PlacedToken {
    pub text: String,
    /// Text between authored words has a layout width but no sweep or glow.
    pub timing: Option<(f64, f64)>,
    sweep: Vec<SweepStep>,
    pub width_em: f32,
    pub space: bool,
    pub keyword: bool,
}

#[derive(Debug, Clone)]
struct SweepStep {
    start: f64,
    end: f64,
    /// Cumulative fraction of the word's measured advance.
    right: f32,
}

// Interpolate within a grapheme, holding the previous edge in syllable gaps.
fn fill_fraction(time: f64, start: f64, end: f64, steps: &[SweepStep]) -> f32 {
    if time <= start {
        return 0.;
    }
    if time >= end {
        return 1.;
    }
    if steps.is_empty() {
        return ((time - start) / (end - start).max(0.001)) as f32;
    }
    let mut left = 0.;
    for step in steps {
        if time < step.start {
            return left;
        }
        if time <= step.end {
            let u = ((time - step.start) / (step.end - step.start).max(0.001)) as f32;
            return left + (step.right - left) * u;
        }
        left = step.right;
    }
    left
}

#[derive(Debug, Clone)]
pub struct WrappedRow {
    pub tokens: Vec<usize>,
    pub width_px: f32,
}

#[derive(Debug, Clone)]
pub struct CachedLine {
    render_end: f64,
    pub tokens: Vec<PlacedToken>,
    pub active_rows: Vec<WrappedRow>,
    pub inactive_rows: Vec<WrappedRow>,
    pub translation_rows: Vec<String>,
    pub active_height: f32,
    pub inactive_height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineToneKind {
    Passed,
    Active,
    Waiting,
}

#[derive(Debug, Clone, Copy)]
pub struct LineTone {
    pub kind: LineToneKind,
    pub opacity: f64,
    pub scale: f64,
    pub blur: f64,
    pub z: i32,
}

pub fn tone_for(offset: isize) -> LineTone {
    match offset {
        0 => LineTone {
            kind: LineToneKind::Active,
            opacity: 1.0,
            scale: 1.0,
            blur: 0.0,
            z: 3,
        },
        -1 => LineTone {
            kind: LineToneKind::Passed,
            opacity: 0.42,
            scale: 0.88,
            blur: 1.5,
            z: 1,
        },
        1 => LineTone {
            kind: LineToneKind::Waiting,
            opacity: 0.48,
            scale: 0.90,
            blur: 1.2,
            z: 1,
        },
        d if d < -1 => LineTone {
            kind: LineToneKind::Passed,
            opacity: 0.18,
            scale: 0.82,
            blur: 3.0,
            z: 0,
        },
        _ => LineTone {
            kind: LineToneKind::Waiting,
            opacity: 0.22,
            scale: 0.84,
            blur: 2.6,
            z: 0,
        },
    }
}

pub fn auto_anchor(lines: &[Line], time: f64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let mut best = None;
    for (i, line) in lines.iter().enumerate() {
        if time >= line.start {
            best = Some(i);
        } else {
            break;
        }
    }
    Some(best.unwrap_or(0))
}

fn is_cjk_cluster(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{4e00}'..='\u{9fff}').contains(&c)
            || ('\u{3040}'..='\u{30ff}').contains(&c)
            || ('\u{ac00}'..='\u{d7af}').contains(&c)
    })
}

fn lyric_tokens(text: &str) -> Vec<&str> {
    let ranges = graphemes(text);
    if ranges.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut run_start: Option<usize> = None;
    let mut run_space = false;

    for r in ranges {
        let g = &text[r.clone()];
        let is_space = g.chars().all(is_js_space);
        let is_split = is_cjk_cluster(g);
        if is_split {
            if let Some(s) = run_start.take() {
                out.push(&text[s..r.start]);
            }
            out.push(g);
        } else if let Some(s) = run_start {
            if is_space != run_space {
                out.push(&text[s..r.start]);
                run_start = Some(r.start);
                run_space = is_space;
            }
        } else {
            run_start = Some(r.start);
            run_space = is_space;
        }
    }
    if let Some(s) = run_start {
        out.push(&text[s..]);
    }
    out
}

fn is_keyword_token(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let char_count = trimmed.chars().count();
    let has_cjk = trimmed
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c) || ('\u{3040}'..='\u{30ff}').contains(&c));
    if has_cjk {
        char_count >= 2
    } else {
        let lower = trimmed.to_ascii_lowercase();
        char_count >= 5
            && !matches!(
                lower.as_str(),
                "there" | "their" | "where" | "which" | "would" | "could" | "should" | "about"
            )
    }
}

/// See resolveMonetSweepWords in monetLyricsModel.ts. A single unsyllabified
/// word covering a whole line must still let the sweep wrap onto the next row.
fn sweep_words(song: &LyricSong, index: usize) -> Cow<'_, [Word]> {
    let line = &song.source.lines[index];
    if !song.has_authored_words(index) {
        return Cow::Owned(estimated_words(&line.text, line.start, song.render_end(index)));
    }
    if let [word] = line.words.as_slice()
        && word.text.trim_matches(is_js_space) == line.text.trim_matches(is_js_space)
        && !song.source_timing.get(index)
            .and_then(|row| row.syllables.first())
            .is_some_and(|syllables| !syllables.is_empty())
    {
        let mut parts = estimated_words(&word.text, word.start, word.end);
        if parts.len() > 1 && let Some(last) = parts.last() && last.end > word.start {
            let scale = (word.end - word.start) / (last.end - word.start);
            for part in &mut parts {
                part.start = word.start + (part.start - word.start) * scale;
                part.end = word.start + (part.end - word.start) * scale;
            }
            return Cow::Owned(parts);
        }
    }
    Cow::Borrowed(&line.words)
}

fn build_tokens(
    song: &LyricSong,
    index: usize,
    atlas: &mut GlyphAtlas,
    font_px: f32,
    scale_factor: f32,
    style: FontStyleKind,
    keyword_enabled: bool,
) -> Vec<PlacedToken> {
    let full_text = &song.source.lines[index].text;
    let words = sweep_words(song, index);
    let mut out = Vec::with_capacity(words.len());
    let mut push = |text: &str, timing: Option<(f64, f64)>, syllables: &[(f64, f64)]| {
        let space = text.chars().all(is_js_space);
        let mut sweep = Vec::new();
        let mut measure = |s| measure_word_css(atlas, s, font_px, scale_factor, style);
        let width = if let Some((start, end)) = timing
            && (text.chars().nth(1).is_some() || !syllables.is_empty())
        {
            let parts = graphemes(text);
            let count = parts.len();
            let step = (end - start).max(0.) / count.max(1) as f64;
            let mut width = 0.;
            for (i, part) in parts.into_iter().enumerate() {
                width += measure(&text[part]);
                let (a, b) = if syllables.is_empty() {
                    (start + i as f64 * step, start + (i + 1) as f64 * step)
                } else if let Some(&pair) = syllables.get(i) {
                    pair
                } else {
                    continue;
                };
                sweep.push(SweepStep { start: a.max(start), end: b.max(a).max(start), right: width });
            }
            for point in &mut sweep {
                point.right /= width.max(f32::EPSILON);
            }
            width
        } else {
            measure(text)
        };
        let w_css = width.max(font_px * 0.18);
        let keyword = timing.is_some() && keyword_enabled && !space && is_keyword_token(text);
        out.push(PlacedToken {
            text: text.to_owned(),
            timing,
            sweep,
            width_em: w_css / font_px.max(1.0),
            space,
            keyword,
        });
    };

    // buildMonetDisplayTokens matches forward from the previous word in fullText.
    // Timed phrases are atomic. Static gaps may wrap like ordinary inline text.
    let mut rest = full_text.as_str();
    let details = song.source_timing.get(index).filter(|_| matches!(words, Cow::Borrowed(_)));
    for (i, word) in words.iter().enumerate().filter(|(_, w)| !w.text.is_empty()) {
        let Some((gap, tail)) = rest.split_once(word.text.as_str()) else {
            continue;
        };
        for part in lyric_tokens(gap) {
            push(part, None, &[]);
        }
        let syllables = details.and_then(|row| row.syllables.get(i)).map_or(&[][..], Vec::as_slice);
        push(&word.text, Some((word.start, word.end)), syllables);
        rest = tail;
    }
    for part in lyric_tokens(rest) {
        push(part, None, &[]);
    }
    out
}

fn wrap_tokens(
    tokens: &[PlacedToken],
    font_px: f32,
    max_width_px: f32,
    max_rows: usize,
) -> Vec<WrappedRow> {
    if tokens.is_empty() || max_rows == 0 {
        return Vec::new();
    }
    let limit = max_width_px.max(font_px * 2.0);
    let mut rows: Vec<WrappedRow> = Vec::new();
    let mut cur_indices: Vec<usize> = Vec::new();
    let mut cur_w = 0.0_f32;

    for (idx, tok) in tokens.iter().enumerate() {
        let tok_w = tok.width_em * font_px;
        if tok.space && cur_indices.is_empty() {
            continue;
        }
        if !cur_indices.is_empty() && cur_w + tok_w > limit && rows.len() + 1 < max_rows {
            // Drop trailing whitespace on wrapped row.
            while let Some(&last) = cur_indices.last() {
                if tokens[last].space {
                    cur_w -= tokens[last].width_em * font_px;
                    cur_indices.pop();
                } else {
                    break;
                }
            }
            rows.push(WrappedRow {
                tokens: std::mem::take(&mut cur_indices),
                width_px: cur_w.max(0.0),
            });
            cur_w = 0.0;
            if tok.space {
                continue;
            }
        }
        cur_indices.push(idx);
        cur_w += tok_w;
    }

    if !cur_indices.is_empty() {
        while let Some(&last) = cur_indices.last() {
            if tokens[last].space {
                cur_w -= tokens[last].width_em * font_px;
                cur_indices.pop();
            } else {
                break;
            }
        }
        if !cur_indices.is_empty() {
            rows.push(WrappedRow {
                tokens: cur_indices,
                width_px: cur_w.max(0.0),
            });
        }
    }
    rows
}

fn wrap_plain_text(
    atlas: &mut GlyphAtlas,
    text: &str,
    font_px: f32,
    scale_factor: f32,
    style: FontStyleKind,
    max_width_px: f32,
    max_rows: usize,
) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_rows == 0 {
        return Vec::new();
    }
    let tokens = lyric_tokens(trimmed);
    let mut rows = Vec::new();
    let mut cur = String::new();
    for tok in tokens {
        if cur.is_empty() && tok.chars().all(is_js_space) {
            continue;
        }
        let mut candidate = cur.clone();
        candidate.push_str(tok);
        let w = measure_word_css(atlas, &candidate, font_px, scale_factor, style);
        if !cur.is_empty() && w > max_width_px && rows.len() + 1 < max_rows {
            rows.push(cur.trim_end().to_owned());
            cur.clear();
            if tok.chars().all(is_js_space) {
                continue;
            }
        }
        cur.push_str(tok);
    }
    if !cur.trim().is_empty() {
        rows.push(cur.trim_end().to_owned());
    }
    rows
}

#[derive(Clone)]
struct LineVisual {
    y: f64,
    scale: f64,
    opacity: f64,
    blur: f64,
    tone: LineTone,
}

fn target_centers_for_anchor(
    lines: &[CachedLine],
    anchor: usize,
    rail_y: f32,
    rail_h: f32,
    font_px: f32,
) -> Vec<f64> {
    let mut ys = vec![0.0_f64; lines.len()];
    if lines.is_empty() {
        return ys;
    }
    let anchor = anchor.min(lines.len() - 1);
    let anchor_center = f64::from(rail_y) + f64::from(rail_h) * 0.46;
    ys[anchor] = anchor_center;

    let gap_active = f64::from((font_px * 0.49).max(18.0));
    let gap_inactive = f64::from((font_px * 0.38).max(14.0));

    let height_of = |idx: usize| -> f64 {
        let tone = tone_for(idx as isize - anchor as isize);
        let base_h = if idx == anchor {
            lines[idx].active_height
        } else {
            lines[idx].inactive_height
        };
        f64::from(base_h) * tone.scale
    };

    // Walk backward from anchor.
    for i in (0..anchor).rev() {
        let next = i + 1;
        let gap = if next == anchor { gap_active } else { gap_inactive };
        ys[i] = ys[next] - (height_of(next) + height_of(i)) * 0.5 - gap;
    }
    // Walk forward from anchor.
    for i in (anchor + 1)..lines.len() {
        let prev = i - 1;
        let gap = if prev == anchor { gap_active } else { gap_inactive };
        ys[i] = ys[prev] + (height_of(prev) + height_of(i)) * 0.5 + gap;
    }
    ys
}

fn compute_rail_visuals(
    raw_lines: &[Line],
    cached: &[CachedLine],
    layout: &MonetLayout,
    time: f64,
) -> (usize, Vec<LineVisual>, f64) {
    let n = raw_lines.len();
    if n == 0 {
        return (0, Vec::new(), 0.0);
    }

    // Build chronological sequence of anchor changes up to `time`.
    let mut active_now = 0_usize;
    let mut changes: Vec<(f64, usize)> = Vec::new();
    for (idx, line) in raw_lines.iter().enumerate() {
        if line.start <= time {
            if idx == 0 || line.start > raw_lines[0].start {
                changes.push((line.start.max(0.0), idx));
            }
            active_now = idx;
        } else {
            break;
        }
    }
    if changes.is_empty() {
        changes.push((0.0, 0));
    }

    let start_slice = changes.len().saturating_sub(RAIL_BACKTRACK_DEPTH);
    let steps = &changes[start_slice..];
    let init_anchor = if start_slice > 0 {
        changes[start_slice - 1].1
    } else {
        0
    };

    let init_centers =
        target_centers_for_anchor(cached, init_anchor, layout.rail.y, layout.rail.h, layout.font_px);

    let mut cur_y = init_centers;
    let mut cur_scale: Vec<f64> = (0..n)
        .map(|i| tone_for(i as isize - init_anchor as isize).scale)
        .collect();
    let mut cur_opacity: Vec<f64> = (0..n)
        .map(|i| tone_for(i as isize - init_anchor as isize).opacity)
        .collect();
    let mut cur_blur: Vec<f64> = (0..n)
        .map(|i| tone_for(i as isize - init_anchor as isize).blur)
        .collect();

    for (si, &(step_time, step_anchor)) in steps.iter().enumerate() {
        let next_time = steps.get(si + 1).map_or(time, |next| next.0);
        let elapsed = (next_time - step_time).max(0.0);
        let tgt_centers =
            target_centers_for_anchor(cached, step_anchor, layout.rail.y, layout.rail.h, layout.font_px);

        for i in 0..n {
            let t = tone_for(i as isize - step_anchor as isize);
            cur_y[i] = spring_mass(
                cur_y[i],
                tgt_centers[i],
                elapsed,
                SCROLL_STIFFNESS,
                SCROLL_DAMPING,
                SCROLL_MASS,
            );
            cur_scale[i] = spring_mass(
                cur_scale[i],
                t.scale,
                elapsed,
                SCALE_STIFFNESS,
                SCALE_DAMPING,
                SCALE_MASS,
            );
            cur_opacity[i] = spring_mass(
                cur_opacity[i],
                t.opacity,
                elapsed,
                SCALE_STIFFNESS,
                SCALE_DAMPING,
                SCALE_MASS,
            );
            cur_blur[i] = spring_mass(
                cur_blur[i],
                t.blur,
                elapsed,
                SCALE_STIFFNESS,
                SCALE_DAMPING,
                SCALE_MASS,
            );
        }
    }

    let last_change = steps.last().map_or(0.0, |s| s.0);
    let visuals = (0..n)
        .map(|i| LineVisual {
            y: cur_y[i],
            scale: cur_scale[i],
            opacity: cur_opacity[i],
            blur: cur_blur[i],
            tone: tone_for(i as isize - active_now as isize),
        })
        .collect();
    (active_now, visuals, last_change)
}

// ---------------------------------------------------------------------------
// Cache & GPU emission
// ---------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Eq)]
struct MonetLayoutKey {
    revision: u64,
    lw_bits: u32,
    lh_bits: u32,
    font_scale_bits: u32,
    serif: bool,
    bold: bool,
    translation: bool,
    mirror_layout: bool,
    keyword_coloring: bool,
    portrait_style: u8,
    atlas_epoch: u64,
}

pub struct MonetPreparedLayout {
    pub layout: MonetLayout,
    pub cached_lines: Vec<CachedLine>,
    pub title_rows: Vec<String>,
}

pub struct MonetFrameOut {
    pub clear_rgb: [f64; 3],
    pub portrait: Option<MonetPortraitDraw>,
    pub portrait_overlay_idx: u32,
    pub before_rail_count: u32,
    pub rail_end_count: u32,
    pub total_count: u32,
    pub rail_clip_phys: [f32; 4],
}

#[derive(Default)]
pub struct MonetCache {
    pub tuning: MonetTuning,
    key: Option<MonetLayoutKey>,
    prepared: Option<Rc<MonetPreparedLayout>>,
    pub builds: u64,
    pub hits: u64,
}

impl MonetCache {
    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        audio: &AudioFrame,
        options: MotionOptions,
        width: f32,
        height: f32,
        atlas: &mut GlyphAtlas,
        quads: &mut Vec<QuadInstance>,
    ) -> MonetFrameOut {
        quads.clear();
        let bg_rgb = bg_clear_color(options.daylight);
        if width <= 0.0 || height <= 0.0 {
            return MonetFrameOut {
                clear_rgb: bg_rgb,
                portrait: None,
                portrait_overlay_idx: 0,
                before_rail_count: 0,
                rail_end_count: 0,
                total_count: 0,
                rail_clip_phys: [-1.0e6, 1.0e6, 0.0, 0.0],
            };
        }

        let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
        let lw = (width / scale_factor).max(320.0);
        let lh = (height / scale_factor).max(240.0);
        let prepared = self.ensure_prepared(song, options, lw, lh, scale_factor, atlas);
        let layout = prepared.layout;

        let time = f64::from(t).max(0.0);
        let time_ms = time * 1000.0;
        let theme = theme_for(options.daylight);

        let main_style = font_style_for(options, true);
        let sub_style = font_style_for(options, false);

        // 1. Heading (`artist`, `rule`, `title`, `album`)
        let title_shadow_a = 0.28_f32;
        draw_heading(
            quads,
            atlas,
            &theme,
            song,
            &prepared.title_rows,
            &layout,
            scale_factor,
            time,
            main_style,
            sub_style,
            title_shadow_a,
        );

        // 2. Portrait shadow + border + underlying `primary@0.08` plate (portrait image renders next!)
        let mut portrait_draw = None;
        if layout.shows_portrait {
            let intro_p = intro(time, 0.25, 1.6) as f32;
            let sway_rad = portrait_sway(time) * options.motion;
            let p_rect = layout.portrait_frame;
            let p_cx = p_rect.cx() * scale_factor;
            let p_cy = p_rect.cy() * scale_factor;

            if intro_p > 0.004 {
                // Soft analytical ERFC shadow behind portrait card (`0 22px 48px bg@0.32`).
                emit_erfc_shadow(
                    quads,
                    p_rect.cx(),
                    p_rect.cy() + 18.0,
                    p_rect.w,
                    p_rect.h,
                    layout.portrait_radius,
                    24.0,
                    scale_factor,
                    sway_rad,
                    rgba(theme.background, 0.32 * intro_p),
                );
                // Outer card plate / border in rectangular mode or backing tint in square mode.
                let outer_tint = if self.tuning.portrait_style == PortraitStyle::Rectangular {
                    rgba(theme.primary, 0.14 * intro_p)
                } else {
                    rgba(theme.primary, 0.08 * intro_p)
                };
                quads.push(QuadInstance {
                    center: [p_cx, p_cy],
                    half_size: [
                        p_rect.w * 0.5 * scale_factor,
                        p_rect.h * 0.5 * scale_factor,
                    ],
                    uv_rect: [0.0, 0.0, layout.portrait_radius * scale_factor, 0.0],
                    color: outer_tint,
                    params: [sway_rad, 3.0, 0.0, 0.0],
                });

                let inner = layout.portrait_inner;
                portrait_draw = Some(MonetPortraitDraw {
                    center_px: [inner.cx() * scale_factor, inner.cy() * scale_factor],
                    half_size_px: [
                        inner.w * 0.5 * scale_factor,
                        inner.h * 0.5 * scale_factor,
                    ],
                    radius_px: layout.portrait_inner_radius * scale_factor,
                    angle_rad: sway_rad,
                    opacity: intro_p,
                    fallback_color: rgba(theme.primary, 0.08),
                });
            }
        }
        let portrait_overlay_idx = quads.len() as u32;

        // 3. Portrait hanger overlay (`12x56` capsule at `frame.x + frame.w - 32 - 12, frame.y - 12`)
        if layout.show_hanger {
            let intro_p = intro(time, 0.25, 1.6) as f32;
            if intro_p > 0.004 {
                let h = layout.hanger;
                quads.push(QuadInstance {
                    center: [h.cx() * scale_factor, h.cy() * scale_factor],
                    half_size: [h.w * 0.5 * scale_factor, h.h * 0.5 * scale_factor],
                    uv_rect: [0.0, 0.0, h.w * 0.5 * scale_factor, 0.0],
                    color: rgba(theme.primary, 0.22 * intro_p),
                    params: [0.0, 3.0, 0.0, 0.0],
                });
            }
        }
        let before_rail_count = quads.len() as u32;

        // 4. Rail (clipped with 11%..88% vertical fade mask)
        let lines = &song.source.lines;
        let (anchor, visuals, last_change) =
            compute_rail_visuals(lines, &prepared.cached_lines, &layout, time);
        if !lines.is_empty() && !visuals.is_empty() {
            draw_rail(
                quads,
                atlas,
                &theme,
                lines,
                &prepared.cached_lines,
                &layout,
                anchor,
                &visuals,
                last_change,
                time,
                scale_factor,
                main_style,
                sub_style,
                options,
            );
        }
        let rail_end_count = quads.len() as u32;

        // 5. Description capsule & Audio spectrum (after rail, unclipped)
        if layout.show_description {
            let cap_p = intro(time, 0.95, 1.0) as f32;
            if cap_p > 0.004 {
                let cap = layout.capsule;
                let r = cap.h * 0.5 * scale_factor;
                quads.push(QuadInstance {
                    center: [cap.cx() * scale_factor, cap.cy() * scale_factor],
                    half_size: [cap.w * 0.5 * scale_factor, cap.h * 0.5 * scale_factor],
                    uv_rect: [0.0, 0.0, r, 0.0],
                    color: rgba(theme.primary, 0.08 * cap_p),
                    params: [0.0, 3.0, 0.0, 0.0],
                });
                let is_chorus = lines.get(anchor).is_some_and(|l| l.is_chorus);
                let label = if is_chorus { "CHORUS · MONET" } else { "LYRICS · MONET" };
                emit_aligned_text(
                    quads,
                    atlas,
                    label,
                    cap.cx(),
                    cap.cy(),
                    11.0,
                    sub_style,
                    scale_factor,
                    rgba(theme.primary, 0.74 * cap_p),
                    0.5,
                    0.0,
                );
            }
        }

        if layout.show_audio {
            draw_audio_spectrum(
                quads,
                &theme,
                &layout,
                self.tuning.audio_style,
                audio,
                time,
                time_ms,
                scale_factor,
            );
        }

        let rail_clip_phys = [
            layout.rail.y * scale_factor,
            (layout.rail.y + layout.rail.h) * scale_factor,
            layout.rail.h * 0.11 * scale_factor,
            layout.rail.h * 0.12 * scale_factor,
        ];

        MonetFrameOut {
            clear_rgb: bg_rgb,
            portrait: portrait_draw,
            portrait_overlay_idx,
            before_rail_count,
            rail_end_count,
            total_count: quads.len() as u32,
            rail_clip_phys,
        }
    }

    fn ensure_prepared(
        &mut self,
        song: &LyricSong,
        options: MotionOptions,
        lw: f32,
        lh: f32,
        scale_factor: f32,
        atlas: &mut GlyphAtlas,
    ) -> Rc<MonetPreparedLayout> {
        let style_tag = match self.tuning.portrait_style {
            PortraitStyle::Square => 0,
            PortraitStyle::Rectangular => 1,
        };
        let key = MonetLayoutKey {
            revision: song.revision,
            lw_bits: lw.to_bits(),
            lh_bits: lh.to_bits(),
            font_scale_bits: (self.tuning.font_scale * options.font_scale).to_bits(),
            serif: options.serif,
            bold: options.bold,
            translation: options.translation,
            mirror_layout: self.tuning.mirror_layout,
            keyword_coloring: self.tuning.keyword_coloring_enabled,
            portrait_style: style_tag,
            atlas_epoch: atlas.epoch,
        };
        if self.key == Some(key) {
            if let Some(ref p) = self.prepared {
                self.hits += 1;
                return p.clone();
            }
        }

        self.builds += 1;
        let has_desc = song
            .source
            .artist
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let layout = compute_layout(lw, lh, self.tuning, options.font_scale, has_desc);
        let main_style = font_style_for(options, true);
        let sub_style = font_style_for(options, false);

        let title_text = song
            .source
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Monet Poster");
        let title_rows = wrap_plain_text(
            atlas,
            title_text,
            layout.title_px,
            scale_factor,
            main_style,
            layout.heading.w,
            2,
        );

        let active_line_h = layout.font_px * 1.24;
        let inactive_line_h = layout.font_px * 1.18;
        let sub_line_h = layout.sub_px * 1.28;

        let mut cached_lines = Vec::with_capacity(song.source.lines.len());
        for (index, line) in song.source.lines.iter().enumerate() {
            let tokens = build_tokens(
                song,
                index,
                atlas,
                layout.font_px,
                scale_factor,
                main_style,
                self.tuning.keyword_coloring_enabled,
            );
            let active_rows = wrap_tokens(&tokens, layout.font_px, layout.rail.w, 14);
            let inactive_rows = wrap_tokens(&tokens, layout.font_px, layout.rail.w, 2);
            let translation_rows = if options.translation {
                SubtitleContentMode::Translation
                    .single(line)
                    .map(|tr| {
                        wrap_plain_text(
                            atlas,
                            tr,
                            layout.sub_px,
                            scale_factor,
                            sub_style,
                            layout.rail.w,
                            2,
                        )
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            let active_text_h = (active_rows.len().max(1) as f32) * active_line_h;
            let trans_h = if translation_rows.is_empty() {
                0.0
            } else {
                8.0 + (translation_rows.len() as f32) * sub_line_h
            };
            let active_height = active_text_h + trans_h;
            let inactive_height = (inactive_rows.len().max(1) as f32) * inactive_line_h;

            cached_lines.push(CachedLine {
                render_end: song.render_end(index),
                tokens,
                active_rows,
                inactive_rows,
                translation_rows,
                active_height,
                inactive_height,
            });
        }

        let built = Rc::new(MonetPreparedLayout {
            layout,
            cached_lines,
            title_rows,
        });
        self.key = Some(MonetLayoutKey {
            atlas_epoch: atlas.epoch,
            ..key
        });
        self.prepared = Some(built.clone());
        built
    }
}

// ---------------------------------------------------------------------------
// Heading, Rail, Shadow, Spectrum drawing
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn draw_heading(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &Theme,
    song: &LyricSong,
    title_rows: &[String],
    layout: &MonetLayout,
    scale_factor: f32,
    time: f64,
    main_style: FontStyleKind,
    sub_style: FontStyleKind,
    title_shadow_a: f32,
) {
    let align_x = if layout.mirrored {
        layout.heading.x + layout.heading.w
    } else {
        layout.heading.x
    };
    let anchor = if layout.mirrored { 1.0 } else { 0.0 };

    // Vertical gradient rule (`0.72 -> 0.0`, delay 0.5, duration 1.5).
    let rule_p = intro(time, 0.5, 1.5) as f32;
    if rule_p > 0.004 {
        let r = layout.rule;
        quads.push(QuadInstance {
            center: [r.cx() * scale_factor, r.cy() * scale_factor],
            half_size: [r.w * 0.5 * scale_factor, r.h * 0.5 * scale_factor],
            uv_rect: [0.72, 0.0, 1.25 * scale_factor, 0.0],
            color: rgba(theme.primary, rule_p),
            params: [0.0, 9.0, 0.0, 0.0],
        });
    }

    let mut cursor_y = layout.heading.y;

    // Artist italic (delay 0.15, duration 1.2)
    let artist_p = intro(time, 0.15, 1.2) as f32;
    let artist = song
        .source
        .artist
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Folia Ensemble");
    if artist_p > 0.004 {
        let y_off = (1.0 - artist_p) * 6.0;
        emit_aligned_text(
            quads,
            atlas,
            artist,
            align_x,
            cursor_y + layout.artist_px * 0.65 + y_off,
            layout.artist_px,
            sub_style,
            scale_factor,
            rgba(theme.secondary, 0.86 * artist_p),
            anchor,
            0.22,
        );
    }
    cursor_y += layout.artist_px * 1.45;

    // Title rows <= 2 with `0 14px 36px bg@0.28` shadow (delay 0.3, duration 1.3)
    let title_p = intro(time, 0.3, 1.3) as f32;
    if title_p > 0.004 {
        let y_off = (1.0 - title_p) * 8.0;
        let row_h = layout.title_px * 1.12;
        for (ri, row) in title_rows.iter().enumerate() {
            let cy = cursor_y + (ri as f32 + 0.5) * row_h + y_off;
            let row_w = measure_word_css(atlas, row, layout.title_px, scale_factor, main_style);
            let shadow_cx = if layout.mirrored {
                align_x - row_w * 0.5
            } else {
                align_x + row_w * 0.5
            };
            emit_erfc_shadow(
                quads,
                shadow_cx,
                cy + 8.0,
                row_w + 14.0,
                layout.title_px * 1.05,
                layout.title_px * 0.45,
                16.0,
                scale_factor,
                0.0,
                rgba(theme.background, title_shadow_a * title_p),
            );
            emit_aligned_text(
                quads,
                atlas,
                row,
                align_x,
                cy,
                layout.title_px,
                main_style,
                scale_factor,
                rgba(theme.primary, 0.96 * title_p),
                anchor,
                0.0,
            );
        }
        cursor_y += title_rows.len().max(1) as f32 * row_h + 6.0;
    }

    // Album / edition uppercase (delay 0.3, duration 1.3)
    if title_p > 0.004 {
        let album_label = "MONET EDITION";
        emit_aligned_text(
            quads,
            atlas,
            album_label,
            align_x,
            cursor_y + layout.album_px * 0.65,
            layout.album_px,
            sub_style,
            scale_factor,
            rgba(theme.secondary, 0.56 * title_p),
            anchor,
            0.0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rail(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &Theme,
    raw_lines: &[Line],
    cached_lines: &[CachedLine],
    layout: &MonetLayout,
    anchor: usize,
    visuals: &[LineVisual],
    last_change: f64,
    time: f64,
    scale_factor: f32,
    main_style: FontStyleKind,
    sub_style: FontStyleKind,
    options: MotionOptions,
) {
    // Draw ±2 entries around anchor (painter's order: z = 0, then 1, then active z = 3).
    let lo = anchor.saturating_sub(2);
    let hi = (anchor + 2).min(raw_lines.len().saturating_sub(1));
    let mut order: Vec<usize> = (lo..=hi).collect();
    order.sort_by_key(|&i| visuals[i].tone.z);

    let swap_elapsed = (time - last_change).max(0.0);
    let swap_p = tween(0.0, 1.0, swap_elapsed, SWAP_DURATION, SWAP_EASE) as f32;

    for idx in order {
        let line = &raw_lines[idx];
        let cache = &cached_lines[idx];
        let vis = &visuals[idx];
        let is_active = idx == anchor;

        let alpha = vis.opacity as f32;
        if alpha <= 0.004 {
            continue;
        }
        let scale = vis.scale as f32;
        let line_y = vis.y as f32;

        // Visible culling against rail bounds (+ margin for smooth fade).
        if line_y + 180.0 < layout.rail.y || line_y - 180.0 > layout.rail.y + layout.rail.h {
            continue;
        }

        let eff_font_px = layout.font_px * scale;
        let row_h = eff_font_px * if is_active { 1.24 } else { 1.18 };
        let rows = if is_active {
            &cache.active_rows
        } else {
            &cache.inactive_rows
        };

        let trans_h = if is_active && options.translation && !cache.translation_rows.is_empty() {
            8.0 + cache.translation_rows.len() as f32 * (layout.sub_px * 1.28)
        } else {
            0.0
        };
        let main_block_h = rows.len().max(1) as f32 * row_h;
        let total_block_h = main_block_h + trans_h;
        let start_y = line_y - total_block_h * 0.5;
        let base_x = if layout.mirrored {
            layout.rail.x + layout.rail.w
        } else {
            layout.rail.x
        };

        if is_active {
            let line_w_max = rows
                .iter()
                .map(|r| r.width_px * scale)
                .fold(0.0_f32, f32::max)
                .max(eff_font_px * 2.0);
            let center_x = if layout.mirrored {
                base_x - line_w_max * 0.5
            } else {
                base_x + line_w_max * 0.5
            };

            // 7-stop `CHORUS` radial glow (`kind == 10`, `uv_rect.w = 1.0`, 450ms fade, grow 1.02/0.96).
            if line.is_chorus {
                let chorus_p = tween(0.0, 1.0, swap_elapsed, CHORUS_FADE_DURATION, Ease::OUT) as f32;
                if chorus_p > 0.004 {
                    let grow = 0.96 + 0.06 * chorus_p;
                    let glow_hw = (line_w_max * 0.65).max(110.0) * grow * scale_factor;
                    let glow_hh = (main_block_h * 0.95).max(52.0) * grow * scale_factor;
                    quads.push(QuadInstance {
                        center: [center_x * scale_factor, (start_y + main_block_h * 0.5) * scale_factor],
                        half_size: [glow_hw, glow_hh],
                        uv_rect: [0.0, 0.0, 0.0, 1.0],
                        color: rgba(theme.accent, 0.42 * alpha * chorus_p),
                        params: [0.0, 10.0, 0.0, 0.0],
                    });
                }
            }

            // Active lyric ERFC card shadow (`0 14px 34px bg@0.22`).
            emit_erfc_shadow(
                quads,
                center_x,
                start_y + main_block_h * 0.5 + 10.0,
                line_w_max + 22.0,
                main_block_h + 6.0,
                eff_font_px * 0.5,
                16.0,
                scale_factor,
                0.0,
                rgba(theme.background, 0.22 * alpha),
            );
        }

        let blur_sigma = vis.blur.max(0.0) as f32;
        let offsets = if is_active {
            &[(0.0_f32, 0.0_f32)] as &[(f32, f32)]
        } else {
            blur_offsets(blur_sigma)
        };
        let tap_alpha = if offsets.len() <= 1 {
            alpha
        } else {
            split_alpha(alpha, offsets.len())
        };

        for (ri, row) in rows.iter().enumerate() {
            let row_cy = start_y + (ri as f32 + 0.5) * row_h;
            let mut cursor_x = if layout.mirrored {
                base_x - row.width_px * scale
            } else {
                base_x
            };

            for &ti in &row.tokens {
                let tok = &cache.tokens[ti];
                let tok_w = tok.width_em * eff_font_px;
                let cx = cursor_x + tok_w * 0.5;
                cursor_x += tok_w;

                if tok.space || tok.text.trim().is_empty() {
                    continue;
                }

                let token_base_rgb = if tok.keyword {
                    theme.primary.mix(theme.accent, 0.45)
                } else {
                    theme.primary
                };
                let token_hi_rgb = if tok.keyword {
                    theme.accent
                } else {
                    theme.primary.mix(theme.accent, 0.72)
                };

                if is_active && let Some((start, end)) = tok.timing {
                    let progress = fill_fraction(time, start, end, &tok.sweep);
                    let word_glow = glow(time, start, end, cache.render_end) as f32;
                    let glow_mult = if line.is_chorus { 1.0 } else { 0.88 };
                    let glow_rad_em = if line.is_chorus { 0.45 } else { 0.28 };
                    let glow_alpha = word_glow * glow_mult * 0.42 * alpha;

                    // 1) Active word soft halo (`0.28/0.45em * 0.88/1.0`)
                    if glow_alpha > 0.008 && options.ca > 0.01 {
                        let spread = eff_font_px * glow_rad_em;
                        let halo_col = rgba(token_hi_rgb, glow_alpha / GLOW_6_OFFSETS.len() as f32);
                        let tf = Transform2D::IDENTITY.translate(cx, row_cy);
                        for &(ox, oy) in GLOW_6_OFFSETS {
                            emit_word_exact(
                                quads,
                                atlas,
                                &tok.text,
                                eff_font_px,
                                main_style,
                                tf.translate(ox * spread * 0.35, oy * spread * 0.35),
                                scale_factor,
                                halo_col,
                                0.0,
                                0.0,
                                0.0,
                            );
                        }
                    }

                    // 2) Unsung base layer (`primary @ 0.42`)
                    let tf = Transform2D::IDENTITY.translate(cx, row_cy);
                    if progress < 0.999 {
                        emit_word_exact(
                            quads,
                            atlas,
                            &tok.text,
                            eff_font_px,
                            main_style,
                            tf,
                            scale_factor,
                            rgba(token_base_rgb, 0.42 * alpha),
                            0.0,
                            0.0,
                            0.0,
                        );
                    }

                    // 3) Horizontal 5-stop soft-front sweep (`kind == 8`, `soft = clamp(px*0.45, 6, 16)`)
                    if progress > 0.001 {
                        if progress >= 0.999 {
                            emit_word_exact(
                                quads,
                                atlas,
                                &tok.text,
                                eff_font_px,
                                main_style,
                                tf,
                                scale_factor,
                                rgba(token_hi_rgb, alpha),
                                0.0,
                                0.0,
                                0.0,
                            );
                        } else {
                            let soft_px = (eff_font_px * 0.45).clamp(6.0, 16.0);
                            let soft_01 = soft_px / tok_w.max(1.0);
                            let front_01 = (progress + soft_01 * progress).min(1.0 + soft_01);
                            let solid_01 = (front_01 - soft_01).max(0.0);
                            emit_word_exact(
                                quads,
                                atlas,
                                &tok.text,
                                eff_font_px,
                                main_style,
                                tf,
                                scale_factor,
                                rgba(token_hi_rgb, alpha),
                                8.0,
                                solid_01,
                                front_01,
                            );
                        }
                    }
                } else {
                    // Static text stays in the line's base color even after a word has passed.
                    // Active lines have a single tap, inactive lines use the blur stack.
                    let ink_rgb = if tok.timing.is_some() && vis.tone.kind == LineToneKind::Passed {
                        token_base_rgb.mix(theme.accent, 0.25)
                    } else {
                        token_base_rgb
                    };
                    let col = rgba(ink_rgb, if is_active { 0.34 * tap_alpha } else { tap_alpha });
                    for &(ox, oy) in offsets {
                        let tf = Transform2D::IDENTITY.translate(cx + ox * blur_sigma, row_cy + oy * blur_sigma);
                        emit_word_exact(
                            quads,
                            atlas,
                            &tok.text,
                            eff_font_px,
                            main_style,
                            tf,
                            scale_factor,
                            col,
                            0.0,
                            0.0,
                            0.0,
                        );
                    }
                }
            }
        }

        // Translation track below active line (`280ms` `SWAP` up `8px`, `alpha = 0.68`, <= 2 rows)
        if is_active && options.translation && !cache.translation_rows.is_empty() {
            let trans_alpha = 0.68 * alpha * swap_p;
            if trans_alpha > 0.004 {
                let y_enter = (1.0 - swap_p) * 8.0;
                let sub_row_h = layout.sub_px * 1.28;
                let trans_top = start_y + main_block_h + 6.0 + y_enter;
                let anchor = if layout.mirrored { 1.0 } else { 0.0 };
                for (ti, trow) in cache.translation_rows.iter().enumerate() {
                    emit_aligned_text(
                        quads,
                        atlas,
                        trow,
                        base_x,
                        trans_top + (ti as f32 + 0.5) * sub_row_h,
                        layout.sub_px,
                        sub_style,
                        scale_factor,
                        rgba(theme.secondary, trans_alpha),
                        anchor,
                        0.0,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_spectrum(
    quads: &mut Vec<QuadInstance>,
    theme: &Theme,
    layout: &MonetLayout,
    style: AudioStyle,
    audio: &AudioFrame,
    time: f64,
    time_ms: f64,
    scale_factor: f32,
) {
    let intro_p = intro(time, 0.8, 1.2) as f32;
    if intro_p <= 0.004 {
        return;
    }

    let area = layout.audio;
    let pulse_scale = pulse(audio);
    let max_h = area.h * 0.92 * intro_p * pulse_scale;

    match style {
        AudioStyle::Bar => {
            let count = SPECTRUM_BARS;
            let step = area.w / count as f32;
            let bar_w = (step * 0.54).max(1.5);
            let radius = (bar_w * 0.5 * scale_factor).max(1.0);
            let base_y = area.y + area.h;

            for i in 0..count {
                let raw = sample_spectrum_profile(audio, i, count, time_ms);
                let h = active_bar_height(raw, max_h);
                let x = area.x + (i as f32 + 0.5) * step;
                let cy = base_y - h * 0.5;
                let col_mix = theme.primary.mix(theme.accent, (0.2 + raw * 0.7).clamp(0.0, 1.0));
                let a = (0.32 + 0.58 * raw) * intro_p;
                quads.push(QuadInstance {
                    center: [x * scale_factor, cy * scale_factor],
                    half_size: [bar_w * 0.5 * scale_factor, h * 0.5 * scale_factor],
                    uv_rect: [0.0, 0.0, radius, 0.0],
                    color: rgba(col_mix, a),
                    params: [0.0, 3.0, 0.0, 0.0],
                });
            }
        }
        AudioStyle::Line => {
            let count = 48_usize;
            let step = area.w / (count - 1).max(1) as f32;
            let base_y = area.y + area.h;
            let mut prev: Option<(f32, f32)> = None;
            for i in 0..count {
                let raw = sample_spectrum_profile(audio, i, count, time_ms);
                let h = active_bar_height(raw, max_h);
                let x = area.x + i as f32 * step;
                let y = base_y - h;
                // Under-curve vertical gradient fill bar (`0.24 -> 0.0`).
                if i + 1 < count {
                    let seg_w = step + 0.5;
                    quads.push(QuadInstance {
                        center: [(x + seg_w * 0.5) * scale_factor, (base_y - h * 0.5) * scale_factor],
                        half_size: [seg_w * 0.5 * scale_factor, h * 0.5 * scale_factor],
                        uv_rect: [0.24, 0.0, 0.0, 0.0],
                        color: rgba(theme.accent, intro_p),
                        params: [0.0, 9.0, 0.0, 0.0],
                    });
                }
                if let Some((px, py)) = prev {
                    let dx = (x - px) * scale_factor;
                    let dy = (y - py) * scale_factor;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    quads.push(QuadInstance {
                        center: [(px + x) * 0.5 * scale_factor, (py + y) * 0.5 * scale_factor],
                        half_size: [len * 0.5, 1.25 * scale_factor],
                        uv_rect: [0.0, 0.0, 0.0, 0.0],
                        color: rgba(theme.accent, 0.85 * intro_p),
                        params: [dy.atan2(dx), 1.0, 0.0, 0.0],
                    });
                }
                prev = Some((x, y));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_erfc_shadow(
    quads: &mut Vec<QuadInstance>,
    cx_css: f32,
    cy_css: f32,
    w_css: f32,
    h_css: f32,
    corner_radius_css: f32,
    sigma_css: f32,
    scale_factor: f32,
    rot_rad: f32,
    color: [f32; 4],
) {
    if color[3] <= 0.002 {
        return;
    }
    let sigma = (sigma_css * scale_factor).max(1.0);
    let pad = sigma * 2.5;
    let hw = w_css * 0.5 * scale_factor;
    let hh = h_css * 0.5 * scale_factor;
    let radius = (corner_radius_css * scale_factor).min(hw).min(hh);
    quads.push(QuadInstance {
        center: [cx_css * scale_factor, cy_css * scale_factor],
        half_size: [hw + pad, hh + pad],
        uv_rect: [radius, sigma, pad, 0.0],
        color,
        params: [rot_rad, 10.0, 0.0, 0.0],
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_aligned_text(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    anchor_x_css: f32,
    cy_css: f32,
    font_px: f32,
    style: FontStyleKind,
    scale_factor: f32,
    color: [f32; 4],
    anchor: f32,
    shear: f32,
) {
    if text.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    let total_w = measure_word_css(atlas, text, font_px, scale_factor, style);
    let cx = anchor_x_css + (0.5 - anchor) * total_w;
    let tf = Transform2D::IDENTITY.translate(cx, cy_css);
    emit_word_exact(
        quads,
        atlas,
        text,
        font_px,
        style,
        tf,
        scale_factor,
        color,
        0.0,
        0.0,
        shear,
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_word_exact(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    font_css: f32,
    style: FontStyleKind,
    word_tf: Transform2D,
    scale_factor: f32,
    color: [f32; 4],
    kind: f32,
    param_z: f32,
    param_w: f32,
) {
    if text.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    let eff_px_phys = (font_css * word_tf.scale * scale_factor).clamp(8.0, 320.0);
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut total_w_css = 0.0_f32;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, eff_px_phys, style);
        let adv_css = g.advance * (font_css / g.bucket_px);
        glyphs.push((g, adv_css));
        total_w_css += adv_css;
    }

    let is_sweep = (kind - 8.0).abs() < 0.25;
    let shear = if is_sweep { 0.0 } else { param_w };
    let mut local_x = -total_w_css * 0.5;
    for (g, adv_css) in glyphs {
        let cx_local = local_x + adv_css * 0.5;
        let glyph_left_u = (local_x + total_w_css * 0.5) / total_w_css.max(1.0);
        let glyph_right_u = (local_x + adv_css + total_w_css * 0.5) / total_w_css.max(1.0);
        local_x += adv_css;
        if g.width <= 0.5 || g.height <= 0.5 {
            continue;
        }
        let unit_css = font_css / g.bucket_px;
        let ox = (g.left + g.width * 0.5 - g.advance * 0.5) * unit_css;
        let oy = (font_css * 0.32) - (g.top - g.height * 0.5) * unit_css;
        let sheared_x = cx_local + ox - oy * shear;
        let (px_css, py_css) = word_tf.apply_point(sheared_x, oy);
        let unit_phys = unit_css * word_tf.scale * scale_factor;

        let (pz, pw) = if is_sweep {
            let span = (glyph_right_u - glyph_left_u).max(0.001);
            let local_solid = ((param_z - glyph_left_u) / span).clamp(0.0, 2.0);
            let local_front = ((param_w - glyph_left_u) / span).clamp(0.0, 2.0);
            (local_solid, local_front)
        } else {
            (param_z, param_w)
        };

        quads.push(QuadInstance {
            center: [px_css * scale_factor, py_css * scale_factor],
            half_size: [g.width * unit_phys * 0.5, g.height * unit_phys * 0.5],
            uv_rect: [g.u0, g.v0, g.u1, g.v1],
            color,
            params: [word_tf.rot, kind, pz, pw],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::build_song_from_lrc;

    #[test]
    fn rail_keeps_static_gaps_and_ordered_phrase_times_after_rotation() {
        let song = build_song_from_lrc(
            r#"{"lines":[{"t":0,"d":5000,"x":"“Go,  Go — 未唱的星空！”","tr":"重来",
                "w":[{"t":250,"d":500,"x":"Go"},{"t":750,"d":100,"x":"missing"},
                     {"t":1000,"d":750,"x":"Go"},{"t":2000,"d":2000,"x":"星空"}]}]}"#,
            6000,
        ).unwrap();
        let mut cache = MonetCache::default();
        let mut atlas = GlyphAtlas::for_migrated_styles();
        for (width, height) in [(960., 540.), (540., 960.)] {
            let opts = MotionOptions { translation: false, ..Default::default() };
            let prepared = cache.ensure_prepared(&song, opts, width, height, 1., &mut atlas);
            let line = &prepared.cached_lines[0];
            let tokens = &line.tokens;
            let text: String = tokens.iter().map(|t| t.text.as_str()).collect();
            assert_eq!(text, song.source.lines[0].text);
            let sung: Vec<_> = tokens.iter().filter_map(|t| t.timing.map(|s| (t.text.as_str(), s))).collect();
            assert_eq!(sung, [("Go", (0.25, 0.75)), ("Go", (1., 1.75)), ("星空", (2., 4.))]);
            assert!(tokens.iter().filter(|t| t.timing.is_none()).all(|t| !t.keyword));
            let space = |s: &str| tokens.iter().find(|t| t.text == s).unwrap();
            assert!(space("  ").space && space("  ").width_em > space(" ").width_em);
            for rows in [&line.active_rows, &line.inactive_rows] {
                let visible: String = rows.iter().flat_map(|r| &r.tokens)
                    .map(|&i| tokens[i].text.as_str()).collect();
                assert_eq!(visible.replace(' ', ""), text.replace(' ', ""));
            }
            assert!(line.translation_rows.is_empty());
            let translated = cache.ensure_prepared(&song, MotionOptions { translation: true, ..opts },
                width, height, 1., &mut atlas);
            assert_eq!(translated.cached_lines[0].translation_rows.concat(), "重来");
            assert!(translated.cached_lines[0].active_height > line.active_height);
        }
    }

    #[test]
    fn sweep_follows_syllable_gaps_and_glow_releases_at_render_end() {
        let song = build_song_from_lrc(
            r#"{"lines":[{"t":0,"d":4000,"x":"Wi","w":[
                {"x":"Wi","t":1000,"d":2000,"syllables":[
                    {"x":"W","t":1000,"d":200},{"x":"i","t":2000,"d":1000}]}]}]}"#,
            5000,
        ).unwrap();
        let mut cache = MonetCache::default();
        let mut atlas = GlyphAtlas::for_migrated_styles();
        let p = cache.ensure_prepared(&song, MotionOptions::default(), 960., 540., 1., &mut atlas);
        let steps = &p.cached_lines[0].tokens[0].sweep;
        assert_eq!(steps.len(), 2);
        let fraction = |t| fill_fraction(t, 1., 3., steps);
        assert!(steps[0].right > 0. && steps[0].right < 1.);
        assert!((fraction(1.1) - steps[0].right * 0.5).abs() < 1e-6);
        assert_eq!(fraction(1.5), steps[0].right);
        assert!((fraction(2.5) - (steps[0].right + 1.) * 0.5).abs() < 1e-6);
        assert_eq!(fraction(3.), 1.);
        assert!((glow(1.59, 1., 2., 5.) - 0.5).abs() < 1e-9);
        assert!((glow(3.59, 1., 2., 5.) - 0.5).abs() < 1e-9);
        assert_eq!(glow(5., 1., 2., 5.), 0.);
    }

    #[test]
    fn line_only_and_single_word_use_different_sweep_windows() {
        let mut song = build_song_from_lrc(
            r#"{"lines":[
                {"t":1000,"d":5000,"x":"a  longer","renderHints":{"renderEndTime":4}},
                {"t":6000,"d":5000,"x":"a  longer","w":[{"x":"a  longer","t":6500,"d":3000}]},
                {"t":11000,"d":3000,"x":"星光","w":[{"x":"星光","t":11500,"d":2000,
                    "syllables":[{"x":"星","t":11500,"d":200},{"x":"光","t":11700,"d":1800}]}]}
            ]}"#,
            15000,
        ).unwrap();
        // JSON line-only input has synthetic words for older styles. The rail
        // should treat it exactly like an empty word list from a lyric parser.
        for empty in [false, true] {
            if empty {
                song.source.lines[0].words.clear();
            }
            let words = sweep_words(&song, 0);
            assert_eq!(words.len(), 2);
            assert_eq!(words[0].start, 1.0);
            assert!((words[0].end - (1.0 + 2.7 * 1.15 / 3.05)).abs() < 1e-9);
            assert!((words[1].end - 3.7).abs() < 1e-9);
        }
        let words = sweep_words(&song, 1);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].start, 6.5);
        assert!((words[0].end - (6.5 + 3.0 * 1.15 / 3.05)).abs() < 1e-9);
        assert!((words[1].end - 9.5).abs() < 1e-9);
        let words = sweep_words(&song, 2);
        assert_eq!(words.len(), 1);
        assert_eq!((words[0].text.as_str(), words[0].start, words[0].end), ("星光", 11.5, 13.5));
    }
}
