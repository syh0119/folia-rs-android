// Verbatim port of official Folia `sonnetMotion-MCBrbW9P.js`.

use std::f32::consts::{PI, TAU};

#[inline]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn cubic_bezier_sample(a: f32, b: f32, t: f32) -> f32 {
    let r = 1.0 - t;
    3.0 * r * r * t * a + 3.0 * r * t * t * b + t * t * t
}

pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let s = clamp01(x);
    if s == 0.0 || s == 1.0 {
        return s;
    }
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut u = s;
    for _ in 0..12 {
        if cubic_bezier_sample(x1, x2, u) < s {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) * 0.5;
    }
    cubic_bezier_sample(y1, y2, u)
}

/// Official `r(e) = cubicBezier(0.65, 0, 0.35, 1, e)`
#[inline]
pub fn ease_in_out_sonnet(t: f32) -> f32 {
    cubic_bezier(0.65, 0.0, 0.35, 1.0, t)
}

/// Official `a(e) = e === 1 ? 1 : 1 - 2^(-10*e)`
#[inline]
pub fn ease_out_expo(t: f32) -> f32 {
    let t = clamp01(t);
    if t >= 1.0 { 1.0 } else { 1.0 - 2.0_f32.powf(-10.0 * t) }
}

/// Official `o(e)` elastic overshoot
#[inline]
pub fn ease_out_elastic(t: f32) -> f32 {
    let t = clamp01(t);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let period = 0.3_f32;
    2.0_f32.powf(-10.0 * t) * ((t - period / 4.0) * TAU / period).sin() + 1.0
}

/// Official `c(start, end, t)` glyph settle progress
#[inline]
pub fn glyph_settle(start: f32, end: f32, t: f32) -> f32 {
    ease_out_expo(clamp01((t - start) / (end - start).max(0.08)))
}

/// Official `b(t, start, dur=1.2)` reveal-done blend
#[inline]
pub fn reveal_blend(t: f32, start: f32, dur: f32) -> f32 {
    if dur <= 0.0 {
        return if t >= start { 1.0 } else { 0.0 };
    }
    ease_in_out_sonnet(clamp01((t - start) / dur))
}

/// Official `u(role, dir, rot, fontSize, rand01)` normal offset for support segments
pub fn support_normal_offset(is_support: bool, vertical_dir: bool, rot: f32, font_size: f32, r01: f32) -> (f32, f32) {
    if !is_support {
        return (0.0, 0.0);
    }
    let a = (clamp01(r01) * 2.0 - 1.0) * font_size * 0.3;
    let o = rot + if vertical_dir { 0.0 } else { PI * 0.5 };
    (o.cos() * a, o.sin() * a)
}

/// Deterministic FNV-1a 32-bit hash matching Folia's `hashString` (`l` / `r` / `o`).
pub fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    // JS charCodeAt indexes UTF-16 code units, including both surrogates for non-BMP text.
    for unit in s.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16777619);
    }
    h
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotKind {
    EditorialColumn,
    TypeImpact,
    FragmentCollage,
    TrackingRibbon,
    MaskReveal,
    PosterBlocks,
    QuietTableau,
}

impl ShotKind {
    pub const ALL: [ShotKind; 7] = [
        ShotKind::EditorialColumn,
        ShotKind::TypeImpact,
        ShotKind::FragmentCollage,
        ShotKind::TrackingRibbon,
        ShotKind::MaskReveal,
        ShotKind::PosterBlocks,
        ShotKind::QuietTableau,
    ];
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CameraPose {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
}

/// Official `m(shotKind, p)` time warp
pub fn shot_time_warp(kind: ShotKind, p: f32) -> f32 {
    let i = clamp01(p);
    match kind {
        ShotKind::TrackingRibbon
        | ShotKind::FragmentCollage
        | ShotKind::QuietTableau
        | ShotKind::PosterBlocks => i * 0.55 + ease_in_out_sonnet(i) * 0.45,
        _ => {
            if i < 0.18 {
                ease_out_expo(i / 0.18) * 0.22
            } else if i < 0.78 {
                0.22 + (i - 0.18) / 0.6 * 0.56
            } else {
                let o = (i - 0.78) / 0.22;
                0.78 + (1.0 - (1.0 - o) * (1.0 - o)) * 0.22
            }
        }
    }
}

/// Official `h(shotKind, p)` shot camera trajectory
pub fn shot_camera_motion(kind: ShotKind, p: f32) -> CameraPose {
    let r = clamp01(p);
    let i = shot_time_warp(kind, r);
    match kind {
        ShotKind::EditorialColumn => CameraPose {
            x: -0.055 + i * 0.095,
            y: 0.025 - i * 0.04,
            scale: 0.98 + i * 0.07,
            rotation: -0.006 + i * 0.01,
        },
        ShotKind::TypeImpact => CameraPose {
            x: -0.035 + i * 0.07,
            y: 0.018 - i * 0.028,
            scale: 1.0 + (1.0 - ease_out_expo((r / 0.18).min(1.0))) * 0.22 + i * 0.08,
            rotation: -0.01 + i * 0.016,
        },
        ShotKind::FragmentCollage => CameraPose {
            x: -0.045 + i * 0.085,
            y: 0.028 - (i * PI).sin() * 0.055,
            scale: 0.97 + i * 0.09,
            rotation: -0.014 + i * 0.028,
        },
        ShotKind::TrackingRibbon => CameraPose {
            x: -0.16 + i * 0.28,
            y: 0.05 - i * 0.085,
            scale: 0.98 + i * 0.07,
            rotation: 0.008 - i * 0.014,
        },
        ShotKind::MaskReveal => CameraPose {
            x: 0.035 - i * 0.065,
            y: 0.1 - i * 0.135,
            scale: 0.96 + i * 0.12,
            rotation: -0.006 + i * 0.009,
        },
        ShotKind::PosterBlocks => CameraPose {
            x: -0.012 + i * 0.024,
            y: 0.008 - i * 0.016,
            scale: 0.99 + i * 0.025,
            rotation: -0.0015 + i * 0.003,
        },
        ShotKind::QuietTableau => CameraPose {
            x: -0.022 + i * 0.04,
            y: 0.014 - i * 0.025,
            scale: 1.0 + i * 0.028,
            rotation: -0.002 + i * 0.003,
        },
    }
}

/// Official `y(t, phase)` subtle dual-frequency camera breath
pub fn camera_breath(t: f32, phase: f32) -> CameraPose {
    let n = t * TAU;
    CameraPose {
        x: ((n * 0.13 + phase).sin() * 0.65 + (n * 0.31 + phase * 1.7).sin() * 0.35) * 0.006,
        y: ((n * 0.11 + phase * 2.3).cos() * 0.65 + (n * 0.29 + phase * 0.9).sin() * 0.35) * 0.006,
        scale: (n * 0.09 + phase * 1.3).sin() * 0.002,
        rotation: (n * 0.07 + phase * 2.9).sin() * 0.0015,
    }
}

/// Official `p(ranges, t, sigma=0.35)` Gaussian softmax weights for segment tracking
pub fn focus_weights(ranges: &[(f32, f32)], t: f32, sigma: f32) -> Vec<f32> {
    if ranges.is_empty() {
        return Vec::new();
    }
    let s = sigma.max(0.001);
    let mut scores = Vec::with_capacity(ranges.len());
    let mut max_s = f32::NEG_INFINITY;
    for &(a, b) in ranges {
        let lo = a.min(b);
        let hi = a.max(b);
        let d = if t < lo { lo - t } else if t > hi { t - hi } else { 0.0 };
        let sc = -(d * d) / (2.0 * s * s);
        if sc > max_s {
            max_s = sc;
        }
        scores.push(sc);
    }
    let mut sum = 0.0f32;
    for sc in &mut scores {
        *sc = (*sc - max_s).exp();
        sum += *sc;
    }
    if sum > 1e-6 {
        for sc in &mut scores {
            *sc /= sum;
        }
    }
    scores
}

/// Official `f(t, tMin, tMax, evalFn, window=0.12, maxJump=96)` 5-tap Gaussian pivot smoothing
pub fn smooth_focus_point<F>(t: f32, t_min: f32, t_max: f32, eval: F, window: f32, max_jump: f32) -> (f32, f32)
where
    F: Fn(f32) -> (f32, f32),
{
    let lo = t_min.min(t_max);
    let hi = t_min.max(t_max);
    let win = window.max(0.0);
    if win == 0.0 || (hi - lo).abs() < 1e-6 {
        return eval(t.clamp(lo, hi));
    }
    const TAPS: [(f32, f32); 5] = [(-1.0, 1.0), (-0.5, 4.0), (0.0, 6.0), (0.5, 4.0), (1.0, 1.0)];
    let mut pts = [(0.0f32, 0.0f32); 5];
    for (idx, &(off, _)) in TAPS.iter().enumerate() {
        pts[idx] = eval((t + off * win).clamp(lo, hi));
    }
    let center = pts[2];
    let max_d2 = max_jump.max(0.0).powi(2);
    let mut px = 0.0f32;
    let mut py = 0.0f32;
    let mut wsum = 0.0f32;
    for (idx, &(_, w)) in TAPS.iter().enumerate() {
        let dx = pts[idx].0 - center.0;
        let dy = pts[idx].1 - center.1;
        if dx * dx + dy * dy <= max_d2 {
            px += pts[idx].0 * w;
            py += pts[idx].1 * w;
            wsum += w;
        }
    }
    if wsum > 1e-6 { (px / wsum, py / wsum) } else { center }
}
