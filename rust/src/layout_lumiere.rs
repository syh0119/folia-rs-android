use std::f32::consts::{PI, TAU};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::layout_sonnet::{push_line, push_ring, QuadInstance};
use crate::lyrics::{DemoSong, LyricLine, ParagraphMood};

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LumiereBgUniforms {
    pub beam_a: [[f32; 4]; 8],
    pub beam_b: [[f32; 4]; 8],
    pub beam_c: [[f32; 4]; 8],
    pub beam_d: [[f32; 4]; 8],
    pub beam_e: [[f32; 4]; 8],
    pub beam_f: [[f32; 4]; 8],
    pub frame: [f32; 4],
    pub fog_a: [f32; 4],
    pub fog_b: [f32; 4],
    pub fog_color: [f32; 4],
    pub glare: [f32; 4],
    pub glare_b: [f32; 4],
    pub glare_color: [f32; 4],
    pub dark: [f32; 4],
    pub caustic: [f32; 4],
    pub caustic_floor: [f32; 4],
    pub caustic_b: [f32; 4],
    pub wave: [f32; 4],
    pub wave_b: [f32; 4],
    pub shield: [f32; 4],
    pub shield_b: [f32; 4],
    pub camera: [f32; 4],
}

#[derive(Clone, Copy)]
struct MoteSeed {
    bx: f32,
    by: f32,
    depth: f32,
    size: f32,
    phase_a: f32,
    phase_b: f32,
    freq_a: f32,
    freq_b: f32,
    twinkle_phase: f32,
    twinkle_freq: f32,
    is_bokeh: bool,
    is_star: bool,
}

pub struct LumiereParticles {
    motes: Vec<MoteSeed>,
}

fn hash_f32(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed as f32) / (u32::MAX as f32)
}

impl LumiereParticles {
    pub fn new() -> Self {
        let mut s = 0x5A17_9C31_u32;
        let mut motes = Vec::with_capacity(216);
        // 200 fine floating dust motes
        for _ in 0..200 {
            let depth = hash_f32(&mut s);
            motes.push(MoteSeed {
                bx: hash_f32(&mut s) * 2.4 - 0.2,
                by: hash_f32(&mut s) * 1.2 - 0.1,
                depth,
                size: 0.0044 + 0.0082 * depth * depth,
                phase_a: hash_f32(&mut s) * TAU,
                phase_b: hash_f32(&mut s) * TAU,
                freq_a: 0.55 + hash_f32(&mut s) * 0.85,
                freq_b: 0.50 + hash_f32(&mut s) * 0.90,
                twinkle_phase: hash_f32(&mut s) * TAU,
                twinkle_freq: 0.8 + hash_f32(&mut s) * 2.0,
                is_bokeh: false,
                is_star: hash_f32(&mut s) < 0.20,
            });
        }
        // 18 soft foreground bokeh & star sparkles
        for i in 0..18 {
            let depth = 0.5 + 0.5 * hash_f32(&mut s);
            motes.push(MoteSeed {
                bx: hash_f32(&mut s) * 2.2 - 0.1,
                by: hash_f32(&mut s) * 1.1 - 0.05,
                depth,
                size: 0.028 + 0.058 * depth,
                phase_a: hash_f32(&mut s) * TAU,
                phase_b: hash_f32(&mut s) * TAU,
                freq_a: 0.35 + hash_f32(&mut s) * 0.55,
                freq_b: 0.30 + hash_f32(&mut s) * 0.55,
                twinkle_phase: hash_f32(&mut s) * TAU,
                twinkle_freq: 0.4 + hash_f32(&mut s) * 1.1,
                is_bokeh: true,
                is_star: i % 3 == 0,
            });
        }
        Self { motes }
    }
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn wrap_range(v: f32, min_v: f32, max_v: f32) -> f32 {
    let span = max_v - min_v;
    min_v + ((v - min_v).rem_euclid(span))
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0).max(1e-5));
    t * t * (3.0 - 2.0 * t)
}

fn is_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        let u = c as u32;
        (0x3040..=0x30FF).contains(&u) || (0x4E00..=0x9FFF).contains(&u) || (0xAC00..=0xD7AF).contains(&u)
    })
}

fn is_function_word(text: &str) -> bool {
    matches!(
        text.trim().to_lowercase().as_str(),
        "的" | "了" | "在" | "是" | "の" | "が" | "を" | "に" | "で" | "と" | "a" | "an" | "the" | "of" | "in" | "and"
    )
}

fn eval_cpu_beam_light(u: &LumiereBgUniforms, px: f32, py: f32) -> f32 {
    // Exact Techuouo520/Folia-rust `beams.rs` beam_sample + compress(1 - exp(-sum))
    let count = (u.frame[3] + 0.5) as usize;
    let mut total = 0.0_f32;
    for i in 0..count.min(8) {
        let a = u.beam_a[i];
        let b = u.beam_b[i];
        let c = u.beam_c[i];
        let d = u.beam_d[i];
        let f = u.beam_f[i];
        let dx = px - a[0];
        let dy = py - a[1];
        let along = dx * a[2] + dy * a[3];
        if along <= 0.0 {
            continue;
        }
        let perp = dx * -a[3] + dy * a[2];
        let half_w = (b[0] + along * b[1]).abs() + 1e-4;
        let s = perp.abs() / half_w;
        if s >= 1.0 {
            continue;
        }
        let edge = smoothstep(1.0, 1.0 - b[2].max(0.02), s);
        let core = 1.0 - d[3] + d[3] * (1.0 - s * s);
        let falloff = (-along / b[3].max(0.001)).exp();
        let reach = if f[1] > 0.0 {
            1.0 - smoothstep(f[1] - 0.04_f32.max(half_w * 2.5), f[1], along)
        } else {
            1.0
        };
        let start = smoothstep(0.0, b[0].abs() * 2.0 + 0.01, along);
        total += edge * core * falloff * reach * start * c[0];
    }
    1.0 - (-total.max(0.0)).exp()
}

fn eval_lumiere_camera(t: f32, line: &LyricLine, width: f32, height: f32) -> [f32; 4] {
    // Exact Techuouo520/Folia-rust `field.rs` camera() continuous drift + push + subtle roll
    let span = (line.end - line.start).max(1.0);
    let linear = ((t - line.start) / span).clamp(0.0, 1.0);
    let progress = (1.0 - (linear * PI).cos()) * 0.5;
    let float_x = ((t * 0.21 + 0.4).sin() * 0.6 + (t * 0.53 + 1.9).sin() * 0.4) * 0.006;
    let float_y = ((t * 0.17 + 1.1).cos() * 0.6 + (t * 0.47 + 0.3).sin() * 0.4) * 0.006;
    let cam_x = width * (0.5 + float_x);
    let cam_y = height * (0.5 - 0.006 * progress + float_y);
    let cam_scale = (1.0 + 0.035 * progress) * (1.0 + 0.008 * (t * 0.31 + 0.7).sin());
    let cam_rot = 0.004 * (t * 0.13 + 2.1).sin();
    [cam_x, cam_y, cam_scale, cam_rot]
}

fn apply_camera_to_quads(quads: &mut [QuadInstance], cam: [f32; 4], width: f32, height: f32) {
    let pivot_x = width * 0.5;
    let pivot_y = height * 0.5;
    let (sin_r, cos_r) = cam[3].sin_cos();
    let scale = cam[2].max(1e-3);
    for q in quads.iter_mut() {
        let dx = (q.center[0] - pivot_x) * scale;
        let dy = (q.center[1] - pivot_y) * scale;
        q.center[0] = cam[0] + dx * cos_r - dy * sin_r;
        q.center[1] = cam[1] + dx * sin_r + dy * cos_r;
        q.half_size[0] *= scale;
        q.half_size[1] *= scale;
        q.params[0] += cam[3];
    }
}

#[allow(clippy::too_many_arguments)]
fn make_beam(
    aspect: f32,
    ox_norm: f32,
    oy_norm: f32,
    angle: f32,
    half_width: f32,
    spread: f32,
    softness: f32,
    length: f32,
    intensity: f32,
    streaks: f32,
    streak_freq: f32,
    streak_phase: f32,
    color: [f32; 3],
    core: f32,
    gobo_pattern: f32,
    gobo_freq: f32,
    gobo_duty: f32,
    gobo_phase: f32,
    spectrum: f32,
    reach: f32,
) -> [[f32; 4]; 6] {
    [
        [ox_norm * aspect, oy_norm, angle.cos(), angle.sin()],
        [half_width, spread.tan(), softness, length],
        [intensity, streaks, streak_freq, streak_phase],
        [color[0], color[1], color[2], core],
        [gobo_pattern, gobo_freq, gobo_duty, gobo_phase],
        [spectrum, reach, 0.0, 0.0],
    ]
}

fn push_lumiere_glyph(
    out: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    ch: &str,
    cx: f32,
    cy: f32,
    base_hero_px: f32,
    glyph_scale: f32,
    style: FontStyleKind,
    rot: f32,
    color: [f32; 4],
) {
    if ch.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    // Always rasterize at invariant base_hero_px and apply smooth GPU quad scaling (matches Pixi glyph.scale)
    let g = atlas.get_or_rasterize(ch, base_hero_px, style);
    if g.width <= 0.5 || g.height <= 0.5 {
        return;
    }
    let font_px = (base_hero_px * glyph_scale).clamp(12.0, 140.0);
    let px_scale = font_px / g.bucket_px;
    let w = g.width * px_scale;
    let h = g.height * px_scale;
    let offset_x = (g.left + g.width * 0.5 - g.advance * 0.5) * px_scale;
    let offset_y = (font_px * 0.32) - (g.top - g.height * 0.5) * px_scale;
    let c = rot.cos();
    let s = rot.sin();
    let gx = cx + offset_x * c - offset_y * s;
    let gy = cy + offset_x * s + offset_y * c;

    out.push(QuadInstance {
        center: [gx, gy],
        half_size: [w * 0.5, h * 0.5],
        uv_rect: [g.u0, g.v0, g.u1, g.v1],
        color,
        params: [rot, 0.0, 0.0, 0.0],
    });
}

pub struct LumiereFrameOut {
    pub bg_uniforms: LumiereBgUniforms,
    pub bloom_strength: f32,
    pub bloom_threshold: f32,
    pub bloom_knee: f32,
    pub bloom_spread: f32,
    pub bloom_tint: [f32; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LumiereTypoMode {
    Horizontal,
    Vertical,
    Crossed,
}

#[allow(clippy::too_many_arguments)]
pub fn build_lumiere_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    audio_bass: f32,
    audio_treble: f32,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    particles: &LumiereParticles,
    quads: &mut Vec<QuadInstance>,
) -> LumiereFrameOut {
    let aspect = width / height.max(1.0);

    let mut active_idx = 0usize;
    for (i, line) in song.lines.iter().enumerate() {
        if t >= line.start - 0.22 {
            active_idx = i;
        }
    }
    let line = &song.lines[active_idx];

    // Warm gold / moonlight beam color palette matched to mood
    let warm_gold = [1.0, 0.84, 0.58];
    let cool_moon = [0.76, 0.88, 1.0];
    let amber_glow = [1.0, 0.72, 0.40];

    let mut bg = LumiereBgUniforms {
        beam_a: [[0.0; 4]; 8],
        beam_b: [[0.0; 4]; 8],
        beam_c: [[0.0; 4]; 8],
        beam_d: [[0.0; 4]; 8],
        beam_e: [[0.0; 4]; 8],
        beam_f: [[0.0; 4]; 8],
        frame: [width, height, t, 0.0],
        fog_a: [0.95, 0.30, 2.2, 0.38],
        fog_b: [0.012, -0.015, 0.028, 5.0],
        fog_color: [warm_gold[0], warm_gold[1], warm_gold[2], 0.0],
        glare: [0.5 * aspect, 0.02, 0.16, 0.85 + audio_power * 0.25],
        glare_b: [0.65, 0.0, 0.0, 0.0],
        glare_color: [warm_gold[0], warm_gold[1], warm_gold[2], 0.0],
        dark: [0.015, 0.018, 0.028, 1.0],
        caustic: [2.2, 0.35, 0.45, 0.0],
        caustic_floor: [0.5 * aspect, 0.84, 0.45 * aspect, 0.14],
        caustic_b: [0.0, 0.0, 0.0, 0.0],
        wave: [0.0; 4],
        wave_b: [0.0; 4],
        shield: [0.5 * aspect, 0.5, 0.35 * aspect, 0.28],
        shield_b: [0.45, 0.0, 0.0, 0.0],
        camera: eval_lumiere_camera(t, line, width, height),
    };

    let mut set_beam = |idx: usize, b: [[f32; 4]; 6]| {
        if idx < 8 {
            bg.beam_a[idx] = b[0];
            bg.beam_b[idx] = b[1];
            bg.beam_c[idx] = b[2];
            bg.beam_d[idx] = b[3];
            bg.beam_e[idx] = b[4];
            bg.beam_f[idx] = b[5];
        }
    };

    let sway_a = (t * TAU / 12.0).sin() * 0.06;
    let sway_b = (t * TAU / 9.5 + 1.2).sin() * 0.05;

    match line.mood {
        ParagraphMood::Breath => {
            // Original `caustic-pool` (池底): zenith shaft + shimmering water caustics + pool floor glow
            bg.frame[3] = 3.0;
            bg.fog_a = [0.85, 0.28, 2.2, 0.42];
            bg.caustic = [2.2, 0.38, 0.78, 1.0];
            bg.caustic_floor = [0.5 * aspect, 0.82, 0.42 * aspect, 0.14];
            bg.caustic_b = [0.68, 0.0, 0.0, 0.0];
            set_beam(0, make_beam(aspect, 0.50, -0.08, PI * 0.5 + sway_a, 0.10, 0.22, 0.78, 1.40, 0.95 + audio_bass * 0.2, 0.32, 4.5, t * 0.04, warm_gold, 0.42, 0.0, 0.0, 0.0, 0.0, 0.18, 0.0));
            set_beam(1, make_beam(aspect, 0.50, -0.08, PI * 0.5 + sway_a * 0.5, 0.18, 0.38, 0.95, 0.95, 0.32, 0.65, 14.0, -t * 0.03, cool_moon, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0));
            set_beam(2, make_beam(aspect, 0.20, -0.04, 1.08 + sway_b, 0.06, 0.10, 0.65, 1.20, 0.48, 0.35, 6.0, 0.0, warm_gold, 0.3, 1.0, 9.0, 0.52, t * 0.02, 0.0, 0.0));
        }
        ParagraphMood::Verse => {
            // Original `botany-canopy` (林冠): 3 dappled foliage gobo sunbeams + optical double-slit wave interference
            bg.frame[3] = 4.0;
            bg.fog_a = [1.10, 0.26, 2.1, 0.55];
            bg.fog_b = [0.008, -0.012, 0.028, 5.0];
            bg.fog_color = [0.92, 0.90, 0.82, 0.0];
            bg.glare = [0.25 * aspect, -0.02, 0.16, 0.90 + audio_power * 0.25];
            bg.glare_color = [0.98, 0.90, 0.72, 0.0];
            bg.wave = [2.0, 4.2, 1.1, 0.22];
            bg.wave_b = [0.50 * aspect, 0.48, 0.55, 0.18];
            bg.shield = [0.50 * aspect, 0.50, 0.38 * aspect, 0.26];
            bg.shield_b = [0.72, 0.0, 0.0, 0.0];
            for k in 0..3 {
                let bx = 0.25 + (k as f32) * 0.23;
                let ang = 1.45 + (k as f32) * 0.10 + (t * TAU / (6.0 + k as f32) + k as f32 * 0.3).sin() * 0.03;
                let col = if k == 1 { warm_gold } else { [0.92, 0.88, 0.74] };
                set_beam(k, make_beam(aspect, bx, -0.05, ang, 0.08, 0.08, 0.60, 1.35, 0.92 + audio_bass * 0.22, 0.50, 6.0, t * 0.04, col, 0.45, 4.0, 9.0, 0.50, t * 0.14, if k == 2 { 0.28 } else { 0.0 }, 0.0));
            }
            set_beam(3, make_beam(aspect, 0.50, -0.10, PI * 0.5, 0.16, 0.30, 0.95, 0.90, 0.26, 0.50, 12.0, 0.0, cool_moon, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0));
        }
        ParagraphMood::Chorus => {
            // Original `astral-eclipse` (日食): 6 radial corona beams + eclipse streak glare + caustic shimmer + Newton ring wave
            bg.frame[3] = 6.0;
            bg.fog_a = [0.95, 0.22, 2.4, 0.90];
            bg.fog_b = [0.004, -0.010, 0.024, 5.0];
            bg.fog_color = [amber_glow[0], amber_glow[1], amber_glow[2], 0.0];
            let ec_x = 0.50;
            let ec_y = 0.34;
            let ec_r = 0.13;
            bg.glare = [ec_x * aspect + ec_r * (-0.8_f32).cos(), ec_y + ec_r * (-0.8_f32).sin(), 0.075, 1.35 + audio_power * 0.45];
            bg.glare_b = [0.92, 0.0, 0.0, 0.0];
            bg.glare_color = [1.0, 0.88, 0.64, 0.0];
            bg.caustic = [2.6, 0.52, 0.65, 1.0];
            bg.caustic_floor = [0.50 * aspect, 0.84, 0.45 * aspect, 0.12];
            bg.caustic_b = [0.42, 0.0, 0.0, 0.0];
            bg.wave = [1.0, 3.6, 1.4, 0.20];
            bg.wave_b = [ec_x * aspect, ec_y, 0.46, 0.12];
            bg.shield = [0.50 * aspect, 0.54, 0.40 * aspect, 0.28];
            bg.shield_b = [0.68, 0.0, 0.0, 0.0];
            for k in 0..6 {
                let c = (k as f32 / 6.0) * TAU + 0.3 + (t * TAU / (9.0 + k as f32) + k as f32 / 6.0).sin() * 0.04;
                let ox = ec_x + c.cos() * ec_r / aspect;
                let oy = ec_y + c.sin() * ec_r;
                let col = if k % 2 == 0 { warm_gold } else { [1.0, 0.78, 0.52] };
                let inten = 0.78 * (1.0 + audio_bass * 0.35);
                set_beam(k, make_beam(aspect, ox, oy, c, 0.04, 0.14, 0.80, 0.48, inten, 0.70, 12.0, t * 0.05 + k as f32, col, 0.35, 0.0, 0.0, 0.0, 0.0, if k % 3 == 0 { 0.42 } else { 0.12 }, 0.0));
            }
        }
        ParagraphMood::Outro => {
            // Original `astral-nebula` (星云): twin wide prism-dispersed spectrum beams + dense warped fog
            bg.frame[3] = 2.0;
            bg.fog_a = [1.35, 0.26, 1.6, 1.45];
            bg.fog_b = [0.006, 0.002, 0.048, 5.0];
            bg.fog_color = [cool_moon[0], cool_moon[1], cool_moon[2], 0.0];
            bg.glare = [0.50 * aspect, 0.45, 0.09, 0.82];
            bg.glare_b = [0.35, 0.0, 0.0, 0.0];
            bg.glare_color = [0.96, 0.90, 0.82, 0.0];
            let s1 = (t * TAU / 20.0).sin() * 0.20;
            let s2 = (t * TAU / 23.0 + 0.5).sin() * 0.20;
            set_beam(0, make_beam(aspect, 0.40, 0.45, -0.60 + s1, 0.10, 0.55, 1.0, 0.85, 0.62, 0.60, 3.0, 0.0, warm_gold, 0.20, 0.0, 0.0, 0.0, 0.0, 0.72, 0.0));
            set_beam(1, make_beam(aspect, 0.60, 0.45, 2.40 + s2, 0.10, 0.55, 1.0, 0.85, 0.52, 0.60, 3.0, 0.0, cool_moon, 0.20, 0.0, 0.0, 0.0, 0.0, 0.72, 0.0));
        }
    }

    // 0. Twinkling starfield + subtle diagonal falling meteor streaks (original Lumiere starfall)
    for si in 0..48usize {
        let sx = (((si as f32 * 0.6180339).fract()) * width).clamp(4.0, width - 4.0);
        let sy = (((si as f32 * 0.3819660 + 0.17).fract()) * height * 0.78).clamp(4.0, height - 4.0);
        let tw = 0.35 + 0.65 * (t * (1.2 + (si % 5) as f32 * 0.45) + si as f32 * 1.7).sin().abs();
        let sr = 1.4 + (si % 3) as f32 * 0.7;
        quads.push(QuadInstance {
            center: [sx, sy],
            half_size: [sr, sr],
            uv_rect: [0.0; 4],
            color: [1.15, 1.12, 1.05, 0.42 * tw],
            params: [0.0, 3.0, 0.0, 0.0],
        });
    }
    for mi in 0..6usize {
        let period = 3.2 + (mi as f32) * 0.75;
        let phase = (t / period + mi as f32 * 0.29).fract();
        if phase < 0.28 {
            let p = phase / 0.28;
            let fade = (p * PI).sin();
            let mx = width * (0.18 + (mi as f32 * 0.15) - p * 0.22);
            let my = height * (0.04 + (mi as f32 * 0.07) + p * 0.36);
            quads.push(QuadInstance {
                center: [mx, my],
                half_size: [48.0 * fade, 1.2],
                uv_rect: [0.0; 4],
                color: [1.35, 1.22, 0.98, 0.55 * fade],
                params: [2.25, 3.0, 0.0, 0.0],
            });
        }
    }

    // 1. Render subtle architectural line-art behind text (zenith arc + spokes + border frame ticks)
    draw_lumiere_line_art(quads, width, height, t, line, audio_treble);

    // 2. Render dust motes illuminated dynamically by the light beams
    let swirl_freq = TAU / 12.0;
    for m in &particles.motes {
        let speed = 0.45 + m.depth * 0.9;
        let swirl = 0.032 * (0.5 + m.depth);
        let px = wrap_range(m.bx + 0.012 * speed * t + swirl * (t * swirl_freq * m.freq_a + m.phase_a).sin(), -0.08, aspect + 0.08);
        let py = wrap_range(m.by - 0.014 * speed * t + swirl * (t * swirl_freq * m.freq_b + m.phase_b).cos(), -0.08, 1.08);

        let beam_l = eval_cpu_beam_light(&bg, px, py);
        let twinkle = 0.55 + 0.45 * (t * m.twinkle_freq * TAU + m.twinkle_phase).sin();
        let ambient = if m.is_bokeh { 0.14 } else { 0.09 };
        let alpha = ((beam_l * 1.18 + ambient) * twinkle * (0.80 + audio_power * 0.35)).min(1.0);
        if alpha <= 0.01 {
            continue;
        }

        let sx = px * height;
        let sy = py * height;
        let r_px = m.size * height * (1.0 + if m.is_bokeh { audio_bass * 0.14 } else { 0.0 });
        let hdr_boost = if beam_l > 0.35 { 1.60 } else { 1.08 };
        let col = if m.is_bokeh {
            [warm_gold[0] * hdr_boost, warm_gold[1] * hdr_boost, warm_gold[2] * hdr_boost, alpha * 0.48]
        } else {
            [1.0 * hdr_boost, 0.94 * hdr_boost, 0.80 * hdr_boost, alpha * 0.92]
        };

        if m.is_star && beam_l > 0.25 {
            quads.push(QuadInstance {
                center: [sx, sy],
                half_size: [r_px * 2.8, r_px * 2.8],
                uv_rect: [0.0; 4],
                color: [col[0], col[1], col[2], alpha * 0.75],
                params: [t * 0.3 + m.twinkle_phase, 4.0, 0.0, 0.0],
            });
        } else {
            quads.push(QuadInstance {
                center: [sx, sy],
                half_size: [r_px, r_px],
                uv_rect: [0.0; 4],
                color: col,
                params: [0.0, 3.0, if m.is_bokeh { 0.65 } else { 0.45 }, if m.is_bokeh { 0.8 } else { 0.1 }],
            });
        }
    }

    // 3. Verbatim createLumierePixiRuntime multi-line 5-slot window, cubic-Bezier glyph flight (Kn/Gn) & trails (O)
    let stage_quad_start = 0usize;
    render_lumiere_stage(song, t, width, height, &bg, warm_gold, atlas, quads);
    // Apply Techuouo520/Folia-rust unified cinematic camera transform to the stage quads so light field + decor + glyphs drift as one optical frame
    apply_camera_to_quads(&mut quads[stage_quad_start..], bg.camera, width, height);

    let bloom_strength = match line.mood {
        ParagraphMood::Chorus => 1.28 + audio_power * 0.24,
        ParagraphMood::Verse => 1.08 + audio_power * 0.18,
        _ => 0.96 + audio_power * 0.16,
    };

    LumiereFrameOut {
        bg_uniforms: bg,
        bloom_strength,
        bloom_threshold: 0.34,
        bloom_knee: 0.28,
        bloom_spread: 0.90,
        bloom_tint: [1.0, 0.94, 0.80],
    }
}

#[derive(Clone, Copy)]
struct LumSlot {
    dx: f32,
    dy: f32,
    scale: f32,
    alpha: f32,
    orient: f32, // 0.0 = horizontal, 1.0 = vertical
    rot: f32,
}

#[derive(Clone, Copy)]
struct GlyphFlight {
    c1x: f32,
    c1y: f32,
    c2x: f32,
    c2y: f32,
    delay: f32,
    duration: f32,
    spin: f32,
    wobble: f32,
    scatter_x: f32,
    scatter_y: f32,
    drift_dx: f32,
    drift_dy: f32,
    drift_speed: f32,
    drift_spin: f32,
    phase: f32,
}

#[inline]
fn lum_or(u: f32) -> f32 {
    (1.0 - (PI * clamp01(u)).cos()) * 0.5
}

#[inline]
fn lum_ar(u: f32) -> f32 {
    let t = clamp01(u);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) * 0.5 }
}

#[inline]
fn lum_ir(u: f32) -> f32 {
    let t = clamp01(u);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Exact createLumierePixiRuntime `mr()` polar crossed slot placement
fn lum_slot_for(line_idx: usize, rel: i32, typo_mode: LumiereTypoMode, w: f32, h: f32) -> LumSlot {
    let clamped = rel.clamp(-2, 2);
    if clamped == 0 {
        let orient = if typo_mode == LumiereTypoMode::Vertical { 1.0 } else { 0.0 };
        return LumSlot { dx: 0.0, dy: 0.0, scale: 1.0, alpha: 1.0, orient, rot: 0.0 };
    }
    if typo_mode != LumiereTypoMode::Crossed {
        let vertical = typo_mode == LumiereTypoMode::Vertical;
        let orient = if vertical { 1.0 } else { 0.0 };
        let prev = clamped < 0;
        let far = clamped.abs() > 1;
        let m = if prev { -1.0 } else { 1.0 };
        let scale = if far { if vertical { 0.48 } else { 0.44 } } else if vertical { 0.58 } else { 0.52 };
        let alpha = if far { 0.0 } else if prev { 0.85 } else { 0.72 };
        let dist = h * if far { 0.42 } else { 0.24 };
        return if vertical {
            LumSlot { dx: -m * dist, dy: m * h * if far { 0.07 } else { 0.03 }, scale, alpha, orient, rot: 0.0 }
        } else {
            LumSlot { dx: m * w * if far { 0.24 } else { 0.16 }, dy: m * dist, scale, alpha, orient, rot: 0.0 }
        };
    }

    // Exact `mr()` polar crossed placements for prev (-1/-2) & next (+1/+2)
    let is_prev = clamped < 0;
    let is_far = clamped.abs() > 1;
    let mut seed = ((line_idx as u32).wrapping_mul(73856093) ^ if is_prev { 0x1A2B_3C4D } else { 0x5E6F_7A8B }) | 1;
    let r1 = hash_f32(&mut seed);
    let r2 = hash_f32(&mut seed);
    let r3 = hash_f32(&mut seed);
    let r4 = hash_f32(&mut seed);
    let r5 = hash_f32(&mut seed);
    let r6 = hash_f32(&mut seed);
    let ang = if is_prev { PI * (1.12 + r1 * 0.76) } else { PI * (0.12 + r1 * 0.76) };
    let rx = w * (0.24 + r2 * 0.22);
    let ry = h * (0.28 + r3 * 0.18);
    let orient = if r4 < 0.5 { 1.0 } else { 0.0 };
    let base_scale = 0.50 + r5 * 0.20;
    let rot = (r6 - 0.5) * if orient > 0.5 { 0.30 } else { 0.70 };
    let base_alpha = if is_prev { 0.88 } else { 0.78 };
    let dx = ang.cos() * rx;
    let dy = ang.sin() * ry;
    if is_far {
        LumSlot { dx: dx * 1.45, dy: dy * 1.45, scale: base_scale * 0.85, alpha: 0.0, orient, rot }
    } else {
        LumSlot { dx, dy, scale: base_scale, alpha: base_alpha, orient, rot }
    }
}

fn lum_xn_offset(rel: i32) -> f32 {
    match rel.clamp(-2, 2) {
        -2 => 0.0,
        -1 => 0.15,
        0 => 0.30,
        1 => 0.50,
        _ => 0.60,
    }
}

fn lum_typo_mode_for(mood: ParagraphMood, line_idx: usize) -> LumiereTypoMode {
    match mood {
        ParagraphMood::Breath => LumiereTypoMode::Horizontal,
        ParagraphMood::Outro => LumiereTypoMode::Vertical,
        ParagraphMood::Verse | ParagraphMood::Chorus => {
            if line_idx % 4 == 3 { LumiereTypoMode::Horizontal } else { LumiereTypoMode::Crossed }
        }
    }
}

fn make_glyph_flight(line_idx: usize, gi: usize, hero_px: f32) -> GlyphFlight {
    let mut s = ((line_idx as u32).wrapping_mul(2654435761) ^ (gi as u32).wrapping_mul(2246822519) ^ 0x9E37_79B9) | 1;
    let l = hash_f32(&mut s) * TAU;
    let side = if hash_f32(&mut s) < 0.5 { 0.5 } else { 1.5 };
    let u = l + PI * side + (hash_f32(&mut s) - 0.5) * 0.8;
    let d1 = hero_px * (1.6 + hash_f32(&mut s) * 3.2);
    let d2 = hero_px * (1.0 + hash_f32(&mut s) * 2.6);
    let duration = 0.45 + hash_f32(&mut s) * 0.40;
    let delay = hash_f32(&mut s) * (1.0 - duration);
    let spin = (hash_f32(&mut s) - 0.5) * 2.4;
    let wobble = hash_f32(&mut s) * TAU;
    let drift_ang = -PI * 0.5 + (hash_f32(&mut s) - 0.5) * 2.2;
    let scat_ang = hash_f32(&mut s) * TAU;
    let scat_r = 0.6 + hash_f32(&mut s) * 1.4;
    GlyphFlight {
        c1x: l.cos() * d1,
        c1y: l.sin() * d1,
        c2x: u.cos() * d2,
        c2y: u.sin() * d2,
        delay,
        duration,
        spin,
        wobble,
        scatter_x: scat_ang.cos() * scat_r,
        scatter_y: scat_ang.sin() * scat_r,
        drift_dx: drift_ang.cos(),
        drift_dy: drift_ang.sin(),
        drift_speed: 0.6 + hash_f32(&mut s) * 0.9,
        drift_spin: (hash_f32(&mut s) - 0.5) * 2.0,
        phase: hash_f32(&mut s) * TAU,
    }
}

/// Exact createLumierePixiRuntime `Kn()` cubic Bezier flight curve
#[inline]
fn eval_bezier_flight(f: &GlyphFlight, from: (f32, f32), to: (f32, f32), r: f32) -> (f32, f32) {
    let i = 1.0 - r;
    let a = i * i * i;
    let b = 3.0 * i * i * r;
    let c = 3.0 * i * r * r;
    let d = r * r * r;
    (
        a * from.0 + b * (from.0 + f.c1x) + c * (to.0 + f.c2x) + d * to.0,
        a * from.1 + b * (from.1 + f.c1y) + c * (to.1 + f.c2y) + d * to.1,
    )
}

#[derive(Clone, Copy)]
struct LumLineState {
    x: f32,
    y: f32,
    scale: f32,
    rot: f32,
    alpha: f32,
    from_orient: f32,
    to_orient: f32,
    phase: f32,
    fly: bool,
    slide_start: f32,
}

fn eval_lum_line_state(song: &DemoSong, line_idx: usize, t: f32, width: f32, height: f32) -> LumLineState {
    const JN: f32 = 1.2;
    const YN: f32 = 1.5;

    let mut current: i32 = -1;
    for (idx, l) in song.lines.iter().enumerate() {
        if l.start - JN <= t {
            current = idx as i32;
        }
    }
    let cur_idx = current.max(0) as usize;
    let prev_idx = cur_idx.saturating_sub(1);
    let mode_prev = lum_typo_mode_for(song.lines[prev_idx].mood, prev_idx);
    let mode_cur = lum_typo_mode_for(song.lines[cur_idx].mood, cur_idx);

    let rel_prev = line_idx as i32 - prev_idx as i32;
    let rel_cur = line_idx as i32 - cur_idx as i32;
    let s_prev = lum_slot_for(line_idx, rel_prev, mode_prev, width, height);
    let s_cur = lum_slot_for(line_idx, rel_cur, mode_cur, width, height);

    let slide_start = song.lines[cur_idx].start - JN + lum_xn_offset(rel_cur);
    let u = if cur_idx == 0 {
        1.0
    } else {
        clamp01((t - slide_start) / YN)
    };
    let f = lum_or(u);
    let alpha_ease = if s_cur.alpha < s_prev.alpha {
        lum_ar(u / 0.6)
    } else if s_cur.alpha > s_prev.alpha {
        lum_ar((u - 0.4) / 0.6)
    } else {
        f
    };

    // Exact official createLumierePixiRuntime L2139-2141: Qn = 0.03 * height (NOT width!)
    let mut ms = (line_idx as u32).wrapping_mul(19349663) | 1;
    let motion_phase = hash_f32(&mut ms) * TAU;
    let breath_x = (t * 0.52 + motion_phase).sin() * 0.015 * height;
    let breath_y = (t * 0.41 + motion_phase * 1.3).cos() * 0.010 * height;

    let dx = lerp(s_prev.dx, s_cur.dx, f);
    let dy = lerp(s_prev.dy, s_cur.dy, f);
    let scale = lerp(s_prev.scale, s_cur.scale, f) * (1.0 + 0.012 * (t * 0.43 + motion_phase).sin());
    let rot = lerp(s_prev.rot, s_cur.rot, f) + 0.015 * (t * 0.23 + motion_phase * 0.7).sin();
    let alpha = clamp01(lerp(s_prev.alpha, s_cur.alpha, alpha_ease));
    let fly = u > 0.0 && u < 1.0 && (mode_cur == LumiereTypoMode::Crossed || (s_prev.orient - s_cur.orient).abs() > 0.1);

    LumLineState {
        x: width * 0.5 + dx + breath_x,
        y: height * 0.5 + dy + breath_y,
        scale,
        rot,
        alpha,
        from_orient: s_prev.orient,
        to_orient: s_cur.orient,
        phase: u,
        fly,
        slide_start,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_lumiere_stage(
    song: &DemoSong,
    t: f32,
    width: f32,
    height: f32,
    bg: &LumiereBgUniforms,
    warm_gold: [f32; 3],
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) {
    const JN: f32 = 1.2;
    const QN_TRAIL: f32 = 0.45;
    let mut current: i32 = 0;
    for (idx, l) in song.lines.iter().enumerate() {
        if l.start - JN <= t {
            current = idx as i32;
        }
    }
    let low = (current - 2).max(0) as usize;
    let high = (current + 2).min(song.lines.len().saturating_sub(1) as i32) as usize;
    let hero_px = (width.min(height) * 0.088).clamp(38.0, 82.0);
    let max_h_width = width * 0.80;
    let max_v_height = height * 0.76;

    for line_idx in low..=high {
        let line = &song.lines[line_idx];
        let st = eval_lum_line_state(song, line_idx, t, width, height);
        if st.alpha <= 0.005 {
            continue;
        }

        // Flatten all non-empty glyphs with timing & keyword flag
        struct LumChar<'a> {
            ch: &'a str,
            start: f32,
            end: f32,
            is_keyword: bool,
            upright: bool,
            style: FontStyleKind,
            h_pos: (f32, f32),
            v_pos: (f32, f32),
            flight: GlyphFlight,
        }

        let mut chars: Vec<LumChar> = Vec::new();
        for seg in &line.segments {
            let st_kind = if seg.is_keyword {
                FontStyleKind::SerifBold
            } else if is_cjk(&seg.text) {
                FontStyleKind::SerifRegular
            } else {
                FontStyleKind::SansBold
            };
            for ct in &seg.chars {
                let up = ct.ch.chars().any(|c| (c as u32) >= 0x3000);
                chars.push(LumChar {
                    ch: &ct.ch,
                    start: ct.start,
                    end: ct.end,
                    is_keyword: seg.is_keyword,
                    upright: up,
                    style: st_kind,
                    h_pos: (0.0, 0.0),
                    v_pos: (0.0, 0.0),
                    flight: make_glyph_flight(line_idx, chars.len(), hero_px),
                });
            }
        }
        if chars.is_empty() {
            continue;
        }

        // Compute clean horizontal flow (orient = 0) & vertical flow (orient = 1)
        let mut h_advs = Vec::with_capacity(chars.len());
        let mut h_total = 0.0_f32;
        for c in &chars {
            let g = atlas.get_or_rasterize(c.ch, hero_px, c.style);
            let a = if c.ch.trim().is_empty() {
                hero_px * 0.34
            } else {
                g.advance * (hero_px / g.bucket_px) * 1.06
            };
            h_advs.push(a);
            h_total += a;
        }
        let h_fit = if h_total > max_h_width { max_h_width / h_total } else { 1.0 };
        let mut pen = -h_total * 0.5 * h_fit;
        for (c, &adv) in chars.iter_mut().zip(h_advs.iter()) {
            let a = adv * h_fit;
            c.h_pos = (pen + a * 0.5, 0.0);
            pen += a;
        }

        let v_step = hero_px * 1.04;
        let v_total = chars.len() as f32 * v_step;
        let v_fit = if v_total > max_v_height { max_v_height / v_total } else { 1.0 };
        let mut v_pen = -v_total * 0.5 * v_fit;
        for c in &mut chars {
            let step = v_step * v_fit;
            c.v_pos = (0.0, v_pen + step * 0.5);
            v_pen += step;
        }

        // Helper to evaluate a glyph's world position, rotation, scale, flying intensity at arbitrary time `tt`
        let eval_glyph = |c: &LumChar, ls: &LumLineState, tt: f32| -> (f32, f32, f32, f32, f32) {
            let from_p = if ls.from_orient >= 0.5 { c.v_pos } else { c.h_pos };
            let to_p = if ls.to_orient >= 0.5 { c.v_pos } else { c.h_pos };
            let (mut lx, mut ly, orient, flying) = if ls.fly {
                let r = lum_ar((ls.phase - c.flight.delay) / c.flight.duration);
                let (bx, by) = eval_bezier_flight(&c.flight, from_p, to_p, r);
                (bx, by, lerp(ls.from_orient, ls.to_orient, r), (PI * r).sin())
            } else {
                let ease = lum_or(ls.phase);
                (
                    lerp(from_p.0, to_p.0, ease),
                    lerp(from_p.1, to_p.1, ease),
                    lerp(ls.from_orient, ls.to_orient, ease),
                    0.0,
                )
            };

            // Gather scatter-in (`ir((t - (start - 1.2 - 1.6)) / 1.8)`)
            let gather = lum_ir((tt - (line.start - 2.8)) / 1.8);
            let scat = (1.0 - gather) * (1.0 - gather) * 0.35;
            lx += c.flight.scatter_x * hero_px * scat;
            ly += c.flight.scatter_y * hero_px * scat;

            // Gentle post-sing drift (`pr`)
            let post_dt = (tt - c.start - 0.5).max(0.0);
            let drift = (0.015 * post_dt.powf(1.35)).min(0.45) * c.flight.drift_speed;
            lx += c.flight.drift_dx * hero_px * drift;
            ly += c.flight.drift_dy * hero_px * drift;

            // Subtle living micro-float (official d.strength ~0.2 -> l * 0.010)
            let mf = hero_px * 0.010;
            lx += (tt * 0.9 + c.flight.phase).sin() * mf;
            ly += (tt * 1.13 + c.flight.phase * 1.7).cos() * mf;

            let cos_l = ls.rot.cos();
            let sin_l = ls.rot.sin();
            let wx = ls.x + (lx * cos_l - ly * sin_l) * ls.scale;
            let wy = ls.y + (lx * sin_l + ly * cos_l) * ls.scale;
            let v_rot = if c.upright { 0.0 } else { PI * 0.5 };
            let g_rot = ls.rot + v_rot * orient + c.flight.spin * flying + c.flight.drift_spin * drift * 0.18;
            let g_scale = ls.scale * lerp(h_fit, v_fit, orient) * (1.0 - 0.28 * flying);
            (wx, wy, g_rot, g_scale, flying)
        };

        // 1. Emit glowing cubic-Bezier motion trails (`O()`) for flying glyphs!
        if st.fly && t <= st.slide_start + 1.5 + QN_TRAIL {
            let t0 = (t - QN_TRAIL).max(st.slide_start);
            if t - t0 > 0.02 {
                const TRAIL_STEPS: usize = 8;
                let mut sample_states = [st; TRAIL_STEPS + 1];
                let mut sample_times = [t; TRAIL_STEPS + 1];
                for k in 0..=TRAIL_STEPS {
                    let tt = t0 + (t - t0) * (k as f32 / TRAIL_STEPS as f32);
                    sample_times[k] = tt;
                    sample_states[k] = eval_lum_line_state(song, line_idx, tt, width, height);
                }
                for c in &chars {
                    if c.ch.trim().is_empty() {
                        continue;
                    }
                    let mut prev_pt: Option<(f32, f32)> = None;
                    for k in 0..=TRAIL_STEPS {
                        let (wx, wy, _, _, fl) = eval_glyph(c, &sample_states[k], sample_times[k]);
                        let wob = (k as f32 * 0.9 + c.flight.wobble + sample_times[k] * 6.0).sin() * hero_px * 0.018;
                        let pt = (wx + wob, wy - wob * 0.6);
                        if let Some(p0) = prev_pt {
                            let seg_frac = k as f32 / TRAIL_STEPS as f32;
                            let ta = st.alpha * 0.42 * seg_frac * fl.max(0.25);
                            push_line(quads, p0.0, p0.1, pt.0, pt.1, 1.4, [warm_gold[0] * 1.3, warm_gold[1] * 1.25, warm_gold[2] * 1.15, ta]);
                        }
                        prev_pt = Some(pt);
                    }
                }
            }
        }

        // 2. Per-Line Tracking Radial Spotlight (`p.spot`, createLumierePixiRuntime L2316-2320)
        let is_active_line = line_idx == current as usize;
        if is_active_line && st.alpha > 0.05 {
            let mut spot_x = st.x;
            let mut spot_y = st.y;
            let mut found = false;
            for c in &chars {
                if !c.ch.trim().is_empty() && t >= c.start && t <= c.end + 0.25 {
                    let (wx, wy, _, _, _) = eval_glyph(c, &st, t);
                    spot_x = wx;
                    spot_y = wy;
                    found = true;
                    break;
                }
            }
            if !found {
                if let Some(last) = chars.last() {
                    let (wx, wy, _, _, _) = eval_glyph(last, &st, t);
                    spot_x = lerp(st.x, wx, clamp01((t - line.start) / (line.end - line.start).max(0.5)));
                    spot_y = wy;
                }
            }
            let sr = hero_px * 3.0;
            quads.push(QuadInstance {
                center: [spot_x, spot_y],
                half_size: [sr * 1.45, sr * 0.95],
                uv_rect: [0.0; 4],
                color: [warm_gold[0] * 1.05, warm_gold[1] * 0.98, warm_gold[2] * 0.85, 0.09 * st.alpha],
                params: [0.0, 3.0, 0.92, 0.65],
            });
        }

        // 3. Emit each glyph with sung illumination, beam tint, halo glow & 4-point starburst flash!
        for c in &chars {
            if c.ch.trim().is_empty() {
                continue;
            }
            let (wx, wy, g_rot, g_scale, _flying) = eval_glyph(c, &st, t);
            let px = (hero_px * g_scale).clamp(14.0, 120.0);
            let beam_l = eval_cpu_beam_light(bg, wx / height.max(1.0), wy / height.max(1.0));

            let sung = if is_active_line {
                clamp01((t - c.start) / (c.end - c.start).max(0.12))
            } else if line_idx < current as usize {
                1.0
            } else {
                0.0
            };

            let lit_a = if is_active_line {
                lerp(0.34, 1.0, sung) * st.alpha
            } else {
                st.alpha * (0.52 + beam_l * 0.35).min(0.90)
            };

            // Soft luminous halo behind sung active glyphs
            if is_active_line && sung > 0.02 {
                let halo_r = px * (0.68 + sung * 0.22);
                quads.push(QuadInstance {
                    center: [wx, wy],
                    half_size: [halo_r, halo_r],
                    uv_rect: [0.0; 4],
                    color: [warm_gold[0] * 1.15, warm_gold[1] * 1.08, warm_gold[2] * 0.92, 0.16 * sung * st.alpha],
                    params: [0.0, 3.0, 0.85, 0.60],
                });
            }

            // Exact Techuouo520/Folia-rust `decor.wgsl` 6-part Cross-Star Light Burst on glyph onset
            if is_active_line {
                let age = t - c.start;
                if age >= 0.0 && age <= 0.60 {
                    let length = px * 2.4;
                    let env = clamp01(age / 0.03) * (-(age - 0.03).max(0.0) / 0.16).exp();
                    let spread = 1.0 + age * 2.0;
                    let sy_v = wy - length * 0.20;
                    let sy_h = wy - length * 0.42;
                    let core_rgb = [
                        lerp(warm_gold[0], 1.0, 0.75) * 1.45,
                        lerp(warm_gold[1], 1.0, 0.75) * 1.45,
                        lerp(warm_gold[2], 1.0, 0.75) * 1.45,
                    ];
                    let glow_rgb = [warm_gold[0] * 1.35, warm_gold[1] * 1.25, warm_gold[2] * 1.05];

                    // Part 0 & 1: Vertical beam glow + crisp core
                    let vert = length * (1.0 - 2.0_f32.powf(-10.0 * clamp01(age / 0.08)));
                    if env * st.alpha > 0.01 {
                        quads.push(QuadInstance {
                            center: [wx, sy_v],
                            half_size: [length * 0.10 * spread * 0.5, vert * 0.5],
                            uv_rect: [0.0; 4],
                            color: [glow_rgb[0], glow_rgb[1], glow_rgb[2], 0.55 * env * st.alpha],
                            params: [0.0, 3.0, 0.75, 0.5],
                        });
                        quads.push(QuadInstance {
                            center: [wx, sy_v],
                            half_size: [length * 0.02 * spread * 0.5, vert * 0.5],
                            uv_rect: [0.0; 4],
                            color: [core_rgb[0], core_rgb[1], core_rgb[2], 0.92 * env * st.alpha],
                            params: [0.0, 3.0, 0.55, 0.2],
                        });
                    }

                    // Part 2 & 3: Horizontal cross-flare glow + core (0.02s delayed)
                    let h_gate = clamp01((age - 0.02) / 0.03);
                    if h_gate * env * st.alpha > 0.01 {
                        let horiz = length * 0.62 * (1.0 - 2.0_f32.powf(-10.0 * clamp01((age - 0.02) / 0.10)));
                        quads.push(QuadInstance {
                            center: [wx, sy_h],
                            half_size: [horiz * 0.5, length * 0.09 * spread * 0.5],
                            uv_rect: [0.0; 4],
                            color: [glow_rgb[0], glow_rgb[1], glow_rgb[2], 0.50 * env * h_gate * st.alpha],
                            params: [0.0, 3.0, 0.75, 0.5],
                        });
                        quads.push(QuadInstance {
                            center: [wx, sy_h],
                            half_size: [horiz * 0.5, length * 0.018 * spread * 0.5],
                            uv_rect: [0.0; 4],
                            color: [core_rgb[0], core_rgb[1], core_rgb[2], 0.90 * env * h_gate * st.alpha],
                            params: [0.0, 3.0, 0.55, 0.2],
                        });
                    }

                    // Part 4: Central flash `exp(-age / 0.07)`
                    let flash_a = (-age / 0.07).exp() * st.alpha;
                    if flash_a > 0.015 {
                        let flash_half = length * (0.35 + age * 0.8) * 0.5;
                        quads.push(QuadInstance {
                            center: [wx, sy_h],
                            half_size: [flash_half, flash_half],
                            uv_rect: [0.0; 4],
                            color: [core_rgb[0], core_rgb[1], core_rgb[2], flash_a * 0.85],
                            params: [0.0, 4.0, 0.0, 0.0],
                        });
                    }

                    // Part 5: Expanding cubic-ease hollow ring
                    let ring_p = 1.0 - (1.0 - clamp01(age / 0.40)).powi(3);
                    let ring_a = 0.35 * (1.0 - ring_p) * clamp01(age / 0.03) * st.alpha;
                    if ring_a > 0.01 {
                        let ring_r = length * 0.45 * ring_p;
                        push_ring(
                            quads,
                            wx,
                            sy_h,
                            ring_r,
                            1.4,
                            0.0,
                            TAU,
                            0.0,
                            [glow_rgb[0], glow_rgb[1], glow_rgb[2], ring_a],
                        );
                    }
                }
            }

            // Main glyph color: cool frosted white unsung -> warm HDR gold/ivory lit
            let hdr = if is_active_line && sung > 0.1 {
                lerp(1.0, if c.is_keyword { 1.48 } else { 1.28 }, sung)
            } else {
                1.0 + beam_l * 0.22
            };
            let col = if c.is_keyword && sung > 0.1 {
                [warm_gold[0] * hdr, warm_gold[1] * hdr, warm_gold[2] * hdr, lit_a]
            } else {
                [lerp(0.86, 1.0, sung) * hdr, lerp(0.90, 0.97, sung) * hdr, lerp(0.98, 0.90, sung) * hdr, lit_a]
            };

            push_lumiere_glyph(quads, atlas, c.ch, wx, wy, hero_px, g_scale, c.style, g_rot, col);
        }
    }
}


fn draw_lumiere_line_art(
    quads: &mut Vec<QuadInstance>,
    w: f32,
    h: f32,
    t: f32,
    line: &LyricLine,
    audio_treble: f32,
) {
    let reveal = smoothstep(line.start - 0.15, line.start + 0.85, t);
    let gold = [1.0, 0.88, 0.65];
    let cool = [0.78, 0.88, 1.0];
    let cmin = w.min(h);

    // 1. Scene-specific animated vector lineArt matching VisualizerLumiere presets
    match line.mood {
        ParagraphMood::Chorus => {
            // `astral-eclipse` (日食): crisp hollow eclipse corona ring (`kind = 2`) + orbital arc + constellation graph
            let ex = w * 0.50;
            let ey = h * 0.34;
            let er = h * 0.13;
            push_ring(quads, ex, ey, er, 2.2, 0.0, TAU, 0.0, [gold[0] * 1.35, gold[1] * 1.22, gold[2] * 1.0, 0.56 * reveal]);
            push_ring(quads, ex, ey, er * 1.85, 1.3, 0.0, TAU * reveal, 0.0, [gold[0], gold[1], gold[2], 0.22 * reveal]);
            // Tilted orbital arc + radial solar ticks
            for k in 0..24 {
                let a = (k as f32 / 24.0) * TAU + t * 0.08;
                let r0 = er * 1.06;
                let r1 = er * if k % 3 == 0 { 1.42 + audio_treble * 0.15 } else { 1.22 };
                push_line(
                    quads,
                    ex + a.cos() * r0,
                    ey + a.sin() * r0,
                    ex + a.cos() * r1,
                    ey + a.sin() * r1,
                    if k % 3 == 0 { 1.5 } else { 1.0 },
                    [gold[0], gold[1], gold[2], 0.28 * reveal],
                );
            }
            // Star constellation nodes & connecting hairlines
            let nodes = [
                (w * 0.16, h * 0.22), (w * 0.24, h * 0.32), (w * 0.19, h * 0.44),
                (w * 0.78, h * 0.20), (w * 0.85, h * 0.31), (w * 0.76, h * 0.42),
            ];
            for &(nx, ny) in &nodes {
                quads.push(QuadInstance {
                    center: [nx, ny],
                    half_size: [5.5, 5.5],
                    uv_rect: [0.0; 4],
                    color: [1.4, 1.32, 1.15, 0.72 * reveal],
                    params: [t * 0.4, 4.0, 0.0, 0.0],
                });
            }
            push_line(quads, nodes[0].0, nodes[0].1, nodes[1].0, nodes[1].1, 1.0, [gold[0], gold[1], gold[2], 0.22 * reveal]);
            push_line(quads, nodes[1].0, nodes[1].1, nodes[2].0, nodes[2].1, 1.0, [gold[0], gold[1], gold[2], 0.22 * reveal]);
            push_line(quads, nodes[3].0, nodes[3].1, nodes[4].0, nodes[4].1, 1.0, [gold[0], gold[1], gold[2], 0.22 * reveal]);
            push_line(quads, nodes[4].0, nodes[4].1, nodes[5].0, nodes[5].1, 1.0, [gold[0], gold[1], gold[2], 0.22 * reveal]);
        }
        ParagraphMood::Verse => {
            // `botany-canopy` (林冠): zenith botanical arcs + sweeping branch stems + canopy rain streaks
            let cx = w * 0.5;
            let cy = h * 0.03;
            let r = h * 0.42;
            quads.push(QuadInstance {
                center: [cx, cy],
                half_size: [r, r],
                uv_rect: [1.5, 0.04 * PI, 0.92 * PI * reveal, 0.0],
                color: [gold[0], gold[1], gold[2], 0.26 * reveal],
                params: [0.0, 2.0, 0.0, 0.0],
            });
            quads.push(QuadInstance {
                center: [cx, cy],
                half_size: [r * 0.64, r * 0.64],
                uv_rect: [1.1, 0.08 * PI, 0.84 * PI * reveal, 0.0],
                color: [gold[0], gold[1], gold[2], 0.16 * reveal],
                params: [0.0, 2.0, 0.0, 0.0],
            });
            // Organic curved botanical stems on left & right flanks + glowing pollen rings
            for side in [-1.0_f32, 1.0_f32] {
                let mut prev = (if side < 0.0 { w * 0.08 } else { w * 0.92 }, h * 0.92);
                for step in 1..=8 {
                    let sf = step as f32 / 8.0 * reveal;
                    let nx = prev.0 - side * w * 0.018 * (1.0 + (sf * 3.0 + t * 0.5).sin() * 0.4);
                    let ny = h * (0.92 - sf * 0.58);
                    push_line(quads, prev.0, prev.1, nx, ny, 1.3, [gold[0], gold[1], gold[2], 0.20 * reveal]);
                    if step % 2 == 0 {
                        push_ring(quads, nx, ny, 5.5, 1.2, 0.0, TAU, 0.0, [gold[0] * 1.2, gold[1] * 1.1, gold[2], 0.32 * reveal]);
                    }
                    prev = (nx, ny);
                }
            }
            // Subtle diagonal canopy light-rain streaks (`starfall: { rain: 90 }`)
            for ri in 0..18usize {
                let ph = (t * 0.42 + ri as f32 * 0.17).fract();
                let rx = w * ((ri as f32 * 0.618).fract()) - ph * w * 0.06;
                let ry = ph * h;
                let ra = (ph * PI).sin() * 0.22;
                push_line(quads, rx, ry, rx - 8.0, ry + 36.0, 1.0, [gold[0], gold[1], gold[2], ra]);
            }
        }
        ParagraphMood::Breath => {
            // `caustic-pool` (池底): elliptical pool floor contour + concentric expanding water ripples
            let px = w * 0.50;
            let py = h * 0.80;
            for k in 0..4 {
                let rp = (t * 0.18 + k as f32 * 0.25).fract();
                let rx = w * (0.12 + rp * 0.34);
                let ry = h * (0.04 + rp * 0.12);
                let ra = (1.0 - rp) * 0.26 * reveal;
                let segs = 28;
                for s in 0..segs {
                    let a0 = (s as f32 / segs as f32) * TAU;
                    let a1 = ((s + 1) as f32 / segs as f32) * TAU;
                    push_line(
                        quads,
                        px + a0.cos() * rx,
                        py + a0.sin() * ry,
                        px + a1.cos() * rx,
                        py + a1.sin() * ry,
                        1.1,
                        [cool[0], cool[1], cool[2], ra],
                    );
                }
            }
        }
        ParagraphMood::Outro => {
            // `lattice-rose` / `astral-nebula`: crisp hollow rose-window concentric mandala + 12 mullions
            let rx = w * 0.50;
            let ry = h * 0.18;
            let rr = h * 0.22;
            push_ring(quads, rx, ry, rr, 1.8, 0.0, TAU, 0.0, [gold[0], gold[1], gold[2], 0.28 * reveal]);
            push_ring(quads, rx, ry, rr * 0.55, 1.3, 0.0, TAU, 0.0, [cool[0], cool[1], cool[2], 0.22 * reveal]);
            for k in 0..12 {
                let a = (k as f32 / 12.0) * TAU + t * 0.04;
                push_line(quads, rx, ry, rx + a.cos() * rr, ry + a.sin() * rr, 1.0, [gold[0], gold[1], gold[2], 0.18 * reveal]);
            }
        }
    }

    // 2. Exact createLumierePixiRuntime Optical Viewfinder Overlay Frame (`Ai()`, L2917-2954)
    let pad_x = w * 0.055;
    let pad_y = h * 0.085;
    let arm = cmin * 0.045;
    let stroke = (cmin / 600.0).clamp(1.2, 2.2);
    let fcol = [gold[0], gold[1], gold[2], 0.44];
    // 4 corner L-brackets
    for &(cx, cy, sx, sy) in &[
        (pad_x, pad_y, 1.0, 1.0),
        (w - pad_x, pad_y, -1.0, 1.0),
        (w - pad_x, h - pad_y, -1.0, -1.0),
        (pad_x, h - pad_y, 1.0, -1.0),
    ] {
        push_line(quads, cx, cy, cx + sx * arm, cy, stroke, fcol);
        push_line(quads, cx, cy, cx, cy + sy * arm, stroke, fcol);
    }
    // Left & right mid-edge target reticles (circle m*0.6 + horizontal/vertical crosshair)
    let m_ret = cmin * 0.012;
    let rcol = [gold[0], gold[1], gold[2], 0.36];
    for &rx in &[pad_x, w - pad_x] {
        let ry = h * 0.5;
        push_ring(quads, rx, ry, m_ret * 0.60, stroke, 0.0, TAU, 0.0, rcol);
        push_line(quads, rx - m_ret, ry, rx + m_ret, ry, stroke, rcol);
        push_line(quads, rx, ry - m_ret, rx, ry + m_ret, stroke, rcol);
    }
    // Top-center symmetric 4+4 graduation ticks
    let tcol = [gold[0], gold[1], gold[2], 0.28];
    for &side in &[-1.0_f32, 1.0_f32] {
        for ti in 0..4 {
            let x0 = w * 0.5 + side * (cmin * 0.10 + ti as f32 * cmin * 0.018);
            push_line(quads, x0, pad_y, x0 + side * cmin * 0.009, pad_y, stroke, tcol);
        }
    }

    // 3. `flare-cut` subtle anamorphic flare sweep on line/scene entrance
    let enter_age = t - line.start;
    if enter_age >= 0.0 && enter_age < 0.65 {
        let fp = enter_age / 0.65;
        let fa = (1.0 - fp).powi(2) * 0.24;
        quads.push(QuadInstance {
            center: [w * 0.5, h * 0.5],
            half_size: [w * (0.28 + fp * 0.25), 3.0],
            uv_rect: [0.0; 4],
            color: [1.5, 1.35, 1.05, fa],
            params: [0.0, 3.0, 0.8, 0.5],
        });
    }
}
