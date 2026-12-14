use std::f32::consts::TAU;

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::layout_sonnet::{push_line, push_ring, QuadInstance};
use crate::lyrics::{DemoSong, LyricLine};

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp01((x - e0) / (e1 - e0).max(1e-5));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn ease_out_cubic(x: f32) -> f32 {
    let t = 1.0 - clamp01(x);
    1.0 - t * t * t
}

#[inline]
fn classic_rand(seed: f32, offset: f32) -> f32 {
    let x = (seed + offset).sin() * 10000.0;
    x - x.floor()
}

fn active_line_idx(song: &DemoSong, t: f32) -> usize {
    if song.lines.is_empty() {
        return 0;
    }
    let mut active = 0usize;
    for (i, l) in song.lines.iter().enumerate() {
        if t >= l.start - 0.12 {
            active = i;
        }
    }
    active
}

fn draw_glyph_centered(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    ch: &str,
    cx: f32,
    cy: f32,
    font_px: f32,
    style: FontStyleKind,
    rot: f32,
    color: [f32; 4],
) {
    if ch.trim().is_empty() || color[3] <= 0.004 {
        return;
    }
    let g = atlas.get_or_rasterize(ch, font_px, style);
    if g.width <= 0.5 || g.height <= 0.5 {
        return;
    }
    let scale = font_px / g.bucket_px;
    let w = g.width * scale;
    let h = g.height * scale;
    let ox = (g.left + g.width * 0.5 - g.advance * 0.5) * scale;
    let oy = (font_px * 0.32) - (g.top - g.height * 0.5) * scale;
    let (sr, cr) = rot.sin_cos();
    let gx = cx + ox * cr - oy * sr;
    let gy = cy + ox * sr + oy * cr;
    quads.push(QuadInstance {
        center: [gx, gy],
        half_size: [w * 0.5, h * 0.5],
        uv_rect: [g.u0, g.v0, g.u1, g.v1],
        color,
        params: [rot, 0.0, 0.0, 0.0],
    });
}

fn measure_line_chars(
    line: &LyricLine,
    font_px: f32,
    style: FontStyleKind,
    atlas: &mut GlyphAtlas,
    spacing_mult: f32,
) -> (Vec<(String, f32, f32, f32, bool)>, f32) {
    // Returns Vec<(ch, start, end, adv, is_keyword)>, total_width
    let mut out = Vec::new();
    let mut total = 0.0_f32;
    for seg in &line.segments {
        for ct in &seg.chars {
            let adv = if ct.ch.trim().is_empty() {
                font_px * 0.34
            } else {
                let g = atlas.get_or_rasterize(&ct.ch, font_px, style);
                g.advance * (font_px / g.bucket_px) * spacing_mult
            };
            out.push((ct.ch.clone(), ct.start, ct.end, adv, seg.is_keyword));
            total += adv;
        }
    }
    (out, total)
}

pub struct ExtraFrameOut {
    pub bloom_threshold: f32,
    pub bloom_knee: f32,
    pub bloom_spread: f32,
    pub bloom_strength: f32,
    pub bloom_tint: [f32; 3],
}

// ============================================================================
// 1. 流光 (Classic) — 100% Verbatim Techuouo520/Folia-rust
//    `styles/glow.rs` + `styles/classic/layout.rs` + `styles/classic/mod.rs`
//    All geometry runs in CSS logical pixels scaled cleanly to physical pixels.
// ============================================================================
fn classic_spring(from: f64, to: f64, elapsed: f64, stiffness: f64, damping: f64) -> f64 {
    if elapsed <= 0.0 {
        return from;
    }
    let w0 = stiffness.sqrt();
    let zeta = damping / (2.0 * w0);
    let delta = from - to;
    if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * w0 * elapsed).exp();
        let cos_t = (wd * elapsed).cos();
        let sin_t = (wd * elapsed).sin();
        to + decay * delta * (cos_t + (zeta * w0 / wd) * sin_t)
    } else {
        let decay = (-w0 * elapsed).exp();
        to + decay * delta * (1.0 + w0 * elapsed)
    }
}

#[derive(Clone, Copy)]
enum ClassicEase {
    Linear,
    Out,
    InOut,
}

fn classic_ease(e: ClassicEase, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    match e {
        ClassicEase::Linear => t,
        ClassicEase::Out => {
            let u = 1.0 - t;
            1.0 - u * u * u
        }
        ClassicEase::InOut => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
            }
        }
    }
}

fn classic_tween(from: f64, to: f64, elapsed: f64, dur: f64, ease: ClassicEase) -> f64 {
    if dur <= 1e-6 {
        return to;
    }
    let k = classic_ease(ease, elapsed / dur);
    from + (to - from) * k
}

fn classic_keyframes(values: &[f64], times: &[f64], elapsed: f64, dur: f64, ease: ClassicEase) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let p = if dur <= 1e-6 { 1.0 } else { (elapsed / dur).clamp(0.0, 1.0) };
    for i in 0..times.len().saturating_sub(1) {
        if p >= times[i] && p <= times[i + 1] {
            let span = (times[i + 1] - times[i]).max(1e-6);
            let k = classic_ease(ease, (p - times[i]) / span);
            return values[i] + (values[i + 1] - values[i]) * k;
        }
    }
    *values.last().unwrap()
}

#[inline]
fn classic_rand64(seed: f64, offset: f64) -> f64 {
    let x = (seed + offset).sin() * 10000.0;
    x - x.floor()
}

#[derive(Clone, Copy)]
enum ClassicJustify {
    Start,
    Center,
    End,
    Around,
    Between,
}

#[derive(Clone, Copy)]
enum ClassicReveal {
    Normal,
    Fast,
    Instant,
}

#[allow(clippy::too_many_arguments)]
pub fn build_classic_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    options: crate::renderer::MotionOptions,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> ExtraFrameOut {
    if song.lines.is_empty() {
        return ExtraFrameOut {
            bloom_threshold: 0.50,
            bloom_knee: 0.30,
            bloom_spread: 0.85,
            bloom_strength: 0.72,
            bloom_tint: [0.98, 0.90, 0.80],
        };
    }

    // Official CSS logical pixel coordinate space (matches upstream iced/web `size`)
    let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
    let lw = (width / scale_factor).max(320.0);
    let lh = (height / scale_factor).max(240.0);
    let t64 = f64::from(t);

    // Official `classic::font_px`: clamp(2.25rem, 6vw, 4.5rem)
    let font_css = (0.06 * lw).clamp(36.0, 72.0) * options.font_scale;
    let line_height_css = font_css * 1.22;
    let padding_css = 32.0f32;
    let max_line_w_css = (lw - padding_css * 2.0).clamp(1.0, 1152.0);
    let left_css = (lw - max_line_w_css) * 0.5;

    // Official `glow::breathing` (period=7.0s, asymmetric 5-keyframe Ease::IN_OUT)
    let chaotic = options.intensity == 2;
    let calm = options.intensity == 0;
    let (distance, period, spread, rot_range) = match options.intensity {
        0 => (10.0, 8.5, 0.0, 0.0),
        2 => (18.0, 5.8, 60.0, 30.0),
        _ => (14.0, 7.0, 20.0, 5.0),
    };
    let b_phase = t64.rem_euclid(period);
    let b_times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let breath_y_css = classic_keyframes(&[0.0, -distance, 0.0, distance * 0.45, 0.0], &b_times, b_phase, period, ClassicEase::InOut);
    let breath_scale = classic_keyframes(&[1.0, 1.01, 1.0, 0.995, 1.0], &b_times, b_phase, period, ClassicEase::InOut);

    // Official `glow::visible_lines`: active line + up to 2 leaving lines
    let source = &song.source.lines;
    let active = folia_lyrics::active_line(source, t64);
    let mut visible: Vec<(usize, f64, f64)> = Vec::new();
    for (li, row) in source.iter().enumerate().rev()
        .filter(|(i,l)| Some(*i) != active && l.start <= t64).take(2) {
            let prev = &song.lines[li];
            let next = source[li+1..].iter().find(|l| l.start > row.start);
            let end = folia_lyrics::RenderHints::of(row).render_end;
            let exit_at = next.map_or(end, |n| end.min(n.start));
            let dur_line = (prev.end - prev.start).max(0.0);
            let (exit_dur, exit_sc, ease) = if dur_line < 0.10 {
                (0.12, 1.02, ClassicEase::Out)
            } else if dur_line < 0.18 {
                (0.16, 1.04, ClassicEase::InOut)
            } else {
                (0.30, 1.10, ClassicEase::Out)
            };
            let el = t64 - exit_at;
            if el >= 0.0 && el < exit_dur {
                let op = classic_tween(1.0, 0.0, el, exit_dur, ease);
                let sc = classic_tween(1.0, exit_sc, el, exit_dur, ease);
                visible.push((li, op, sc));
            }
    }
    if let Some(active) = active {
        let cur = &song.lines[active];
        let el = (t64 - f64::from(cur.start)).max(0.0);
        let dur_line = (cur.end - cur.start).max(0.0);
        let (op, sc) = if dur_line < 0.10 {
            (1.0, 1.0)
        } else if dur_line < 0.18 {
            (classic_tween(0.35, 1.0, el, 0.16, ClassicEase::Out), classic_tween(0.96, 1.0, el, 0.16, ClassicEase::Out))
        } else {
            (classic_tween(0.0, 1.0, el, 0.30, ClassicEase::Out), classic_spring(0.90, 1.0, el, 500.0, 25.0))
        };
        visible.push((active, op, sc));
    }

    let primary = [0.96f32, 0.95, 0.94];
    let accent = [0.99f32, 0.72, 0.46];

    for (idx, line_opacity, line_scale) in visible {
        if line_opacity <= 0.004 {
            continue;
        }
        let line = &song.lines[idx];
        let seed = f64::from(line.start);
        let dur_line = (line.end - line.start).max(0.0);
        let reveal = if dur_line < 0.10 {
            ClassicReveal::Instant
        } else if dur_line < 0.18 {
            ClassicReveal::Fast
        } else {
            ClassicReveal::Normal
        };
        let lookahead = match reveal {
            ClassicReveal::Instant => 0.03,
            ClassicReveal::Fast => 0.08,
            ClassicReveal::Normal => 0.15,
        };

        struct WordItem<'a> {
            text: &'a str,
            start: f64,
            end: f64,
            width_css: f32,
            cfg_x: f64,
            cfg_y: f64,
            cfg_rot: f64,
            cfg_scale: f64,
            passed_rot: f64,
            margin_r_css: f32,
        }

        let raw_segs: Vec<(&str, f64, f64, f32)> = line
            .segments
            .iter()
            .filter_map(|seg| {
                let txt = seg.text.trim();
                if txt.is_empty() {
                    return None;
                }
                let mut w_css = 0.0f32;
                let measure_phys = font_css * scale_factor;
                for ch in txt.chars() {
                    let mut b = [0u8; 4];
                    let s = ch.encode_utf8(&mut b);
                    let g = atlas.get_or_rasterize(s, measure_phys, FontStyleKind::SansBold);
                    w_css += (g.advance * (measure_phys / g.bucket_px)) / scale_factor;
                }
                Some((txt, f64::from(seg.start), f64::from(seg.end), w_css.max(font_css * 0.35)))
            })
            .collect();
        if raw_segs.is_empty() {
            continue;
        }

        // Official `classic::layout::word_configs` (Normal intensity: spread=20, rotate=5, word_spacing=0.7)
        let word_spacing = 0.7f64;
        let scale_of = |ws: f64| if chaotic { 0.8 + classic_rand64(ws, 4.0) * 0.6 } else { 1.1 + classic_rand64(ws, 4.0) * 0.2 };
        let x_of = |ws: f64| (classic_rand64(ws, 1.0) - 0.5) * spread * 2.0;

        let mut words: Vec<WordItem> = Vec::with_capacity(raw_segs.len());
        for (i, &(txt, st, en, w_css)) in raw_segs.iter().enumerate() {
            let ws = seed + i as f64;
            let cfg_scale = scale_of(ws);
            let cfg_x = x_of(ws);
            let cfg_y = (classic_rand64(ws, 2.0) - 0.5) * spread * 2.0;
            let cfg_rot = (classic_rand64(ws, 3.0) - 0.5) * rot_range * 2.0;
            let passed_rot = (classic_rand64(ws, 8.0) - 0.5) * 45.0;

            let (next_w, next_sc, next_x) = match raw_segs.get(i + 1) {
                Some(&(_, _, _, nw)) => (f64::from(nw), scale_of(ws + 1.0) * 1.4, x_of(ws + 1.0)),
                None => (0.0, 1.0, 0.0),
            };
            let overflow = f64::from(w_css) * (cfg_scale * 1.4 - 1.0) * 0.5 + next_w * (next_sc - 1.0) * 0.5;
            let wanted = (overflow + cfg_x - next_x + 0.05 * f64::from(font_css)) * word_spacing;
            let minimum = (if chaotic { 0.08 } else { 0.12 }) * f64::from(font_css) * word_spacing;

            words.push(WordItem {
                text: txt,
                start: st,
                end: en,
                width_css: w_css,
                cfg_x,
                cfg_y,
                cfg_rot,
                cfg_scale,
                passed_rot,
                margin_r_css: wanted.max(minimum) as f32,
            });
        }

        // Official `classic::layout::justify` (5 modes seeded by line.start)
        const JUSTIFIES: [ClassicJustify; 5] = [
            ClassicJustify::Start,
            ClassicJustify::Center,
            ClassicJustify::End,
            ClassicJustify::Around,
            ClassicJustify::Between,
        ];
        let justify = if calm { ClassicJustify::Center } else { JUSTIFIES[(seed % 5.0).floor() as usize % 5] };

        // Official `classic::layout::wrap`
        let mut rows: Vec<std::ops::Range<usize>> = Vec::new();
        let mut r_start = 0usize;
        let mut used = 0.0f32;
        for (i, wd) in words.iter().enumerate() {
            let outer = wd.width_css + wd.margin_r_css;
            if i > r_start && used + outer > max_line_w_css {
                rows.push(r_start..i);
                r_start = i;
                used = 0.0;
            }
            used += outer;
        }
        if r_start < words.len() {
            rows.push(r_start..words.len());
        }

        let total_scale = (line_scale * breath_scale) as f32;
        let block_top_css = lh * 0.5 - (rows.len() as f32 * line_height_css) * 0.5;

        for (ri, range) in rows.into_iter().enumerate() {
            let count = range.len() as f32;
            let content: f32 = words[range.clone()].iter().map(|w| w.width_css + w.margin_r_css).sum();
            let free = (max_line_w_css - content).max(0.0);
            let (mut pen_x_css, gap_css) = match justify {
                ClassicJustify::Start => (left_css, 0.0),
                ClassicJustify::Center => (left_css + free * 0.5, 0.0),
                ClassicJustify::End => (left_css + free, 0.0),
                ClassicJustify::Around => (left_css + free / count * 0.5, free / count),
                ClassicJustify::Between if count > 1.0 => (left_css, free / (count - 1.0)),
                ClassicJustify::Between => (left_css, 0.0),
            };
            let row_y_css = block_top_css + (ri as f32 + 0.5) * line_height_css;

            for wd in &words[range] {
                let at_x_css = pen_x_css + wd.width_css * 0.5;
                pen_x_css += wd.width_css + wd.margin_r_css + gap_css;

                // Official `glow::word_pose`
                let active_at = wd.start - lookahead;
                let passed_at = folia_lyrics::RenderHints::of(&source[idx]).word_active_end(wd.start, wd.end);
                if t64 < active_at {
                    continue;
                }
                let wait_x = wd.cfg_x + wd.cfg_y.sin() * 100.0;
                let wait_y = wd.cfg_y + wd.cfg_x.cos() * 50.0;
                let wait_rot = wd.cfg_rot + 20.0;
                let min_dur = match reveal {
                    ClassicReveal::Instant => 0.08,
                    ClassicReveal::Fast => 0.12,
                    ClassicReveal::Normal => 0.10,
                };
                let dur = (passed_at - wd.start).max(min_dur);

                let eval_glow = |el: f64| -> f64 {
                    match reveal {
                        ClassicReveal::Instant => classic_keyframes(&[0.0, 1.0, 0.0], &[0.0, 0.35, 1.0], el, dur.min(0.12), ClassicEase::Out),
                        ClassicReveal::Fast => classic_keyframes(&[0.0, 1.0, 0.0], &[0.0, 0.4, 1.0], el, dur.clamp(0.12, 0.2), ClassicEase::InOut),
                        ClassicReveal::Normal => classic_keyframes(&[0.0, 1.0, 1.0], &[0.0, 0.9, 1.0], el, dur, ClassicEase::InOut),
                    }
                };
                let eval_active = |el: f64| -> (f64, f64, f64, f64, f64, f64, f64) {
                    (
                        classic_tween(0.0, 1.0, el, 0.10, ClassicEase::Out),
                        classic_spring(0.50, wd.cfg_scale * 1.4, el, 200.0, 20.0),
                        classic_spring(wait_x, wd.cfg_x, el, 200.0, 20.0),
                        classic_spring(wait_y, wd.cfg_y, el, 200.0, 20.0),
                        classic_spring(wait_rot, wd.cfg_rot, el, 200.0, 20.0),
                        classic_tween(0.0, 1.0, el, dur, ClassicEase::Linear),
                        eval_glow(el),
                    )
                };

                let (w_op, w_sc, w_x, w_y, w_rot_deg, w_color, w_glow) = if t64 <= passed_at {
                    eval_active(t64 - active_at)
                } else {
                    let (f_op, f_sc, f_x, f_y, f_rot, f_col, f_glow) = eval_active(passed_at - active_at);
                    let el = t64 - passed_at;
                    let col_dur = match reveal {
                        ClassicReveal::Instant => 0.12,
                        ClassicReveal::Fast => 0.24,
                        ClassicReveal::Normal => 0.80,
                    };
                    (
                        classic_tween(f_op, if chaotic { 0.9 } else { 0.82 }, el, 0.50, ClassicEase::Out),
                        classic_tween(f_sc, wd.cfg_scale, el, 0.50, ClassicEase::Out),
                        classic_tween(f_x, wd.cfg_x, el, 0.50, ClassicEase::Out),
                        classic_tween(f_y, wd.cfg_y, el, 0.50, ClassicEase::Out),
                        classic_tween(f_rot, wd.cfg_rot + wd.passed_rot, el, 5.0, ClassicEase::Linear),
                        classic_tween(f_col, 0.0, el, col_dur, ClassicEase::InOut),
                        classic_tween(f_glow, 0.0, el, 0.30, ClassicEase::Out),
                    )
                };

                let alpha = (w_op * line_opacity) as f32;
                if alpha <= 0.003 {
                    continue;
                }

                // Scale around screen center (`glow::scale_around`) and convert CSS -> physical px
                let cx_css = lw * 0.5 + (at_x_css + w_x as f32 - lw * 0.5) * total_scale;
                let cy_css = lh * 0.5 + (row_y_css + w_y as f32 - lh * 0.5) * total_scale + breath_y_css as f32;
                let final_cx = cx_css * scale_factor;
                let final_cy = cy_css * scale_factor;
                let final_rot = (w_rot_deg as f32).to_radians();
                let final_px = (font_css * (w_sc as f32) * total_scale * scale_factor).clamp(20.0, 260.0);
                let (sr, cr) = final_rot.sin_cos();

                let c_mix = w_color as f32;
                let glow_a = (w_glow * w_op * line_opacity * 0.45) as f32;
                let word_w_phys = wd.width_css * (w_sc as f32) * total_scale * scale_factor;

                // Official `glow::draw_word`: 1.06x accent halo + main primary->accent body
                if glow_a > 0.01 {
                    let halo_px = final_px * 1.06;
                    let halo_col = [accent[0] * 1.45, accent[1] * 1.45, accent[2] * 1.45, glow_a];
                    let mut lx = -word_w_phys * 1.06 * 0.5;
                    for ch in wd.text.chars() {
                        let mut b = [0u8; 4];
                        let s = ch.encode_utf8(&mut b);
                        let g = atlas.get_or_rasterize(s, halo_px, FontStyleKind::SansBold);
                        let adv = g.advance * (halo_px / g.bucket_px);
                        let cx = final_cx + (lx + adv * 0.5) * cr;
                        let cy = final_cy + (lx + adv * 0.5) * sr;
                        lx += adv;
                        draw_glyph_centered(quads, atlas, s, cx, cy, halo_px, FontStyleKind::SansBold, final_rot, halo_col);
                    }
                }

                let hdr = 1.0 + c_mix * 0.28 + (w_glow as f32) * 0.14;
                let body_col = [
                    (primary[0] + (accent[0] - primary[0]) * c_mix) * hdr,
                    (primary[1] + (accent[1] - primary[1]) * c_mix) * hdr,
                    (primary[2] + (accent[2] - primary[2]) * c_mix) * hdr,
                    alpha,
                ];
                let mut local_x = -word_w_phys * 0.5;
                for ch in wd.text.chars() {
                    let mut b = [0u8; 4];
                    let s = ch.encode_utf8(&mut b);
                    let g = atlas.get_or_rasterize(s, final_px, FontStyleKind::SansBold);
                    let adv = g.advance * (final_px / g.bucket_px);
                    let cx = final_cx + (local_x + adv * 0.5) * cr;
                    let cy = final_cy + (local_x + adv * 0.5) * sr;
                    local_x += adv;
                    draw_glyph_centered(quads, atlas, s, cx, cy, final_px, FontStyleKind::SansBold, final_rot, body_col);
                }
            }
        }
    }

    ExtraFrameOut {
        bloom_threshold: 0.48,
        bloom_knee: 0.30,
        bloom_spread: 0.86,
        bloom_strength: 0.72 + audio_power * 0.22,
        bloom_tint: [0.99, 0.88, 0.76],
    }
}

// ============================================================================
// 2. 雾笺 (Nebbia) — Frosted Rainy Glass + Fireflies + Wiped Luminous Lyrics
// ============================================================================
#[allow(clippy::too_many_arguments)]
pub fn build_nebbia_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> ExtraFrameOut {
    let active = active_line_idx(song, t);
    let line = &song.lines[active];

    // 1. Soft atmospheric corner mist glow (no giant oval pill)
    for &(mx, my, mr) in &[(0.18_f32, 0.22_f32, 0.42_f32), (0.82, 0.78, 0.45)] {
        quads.push(QuadInstance {
            center: [width * mx, height * my],
            half_size: [width * mr, height * mr],
            uv_rect: [0.0; 4],
            color: [0.76, 0.86, 0.96, 0.08],
            params: [0.0, 3.0, 0.95, 0.70],
        });
    }

    // 2. Animated sliding raindrops + vertical condensation trails on the frosted glass
    for ri in 0..42usize {
        let s1 = classic_rand(ri as f32 * 19.3, 1.7);
        let s2 = classic_rand(ri as f32 * 37.1, 4.3);
        let s3 = classic_rand(ri as f32 * 53.9, 9.1);
        let speed = 0.045 + s2 * 0.095;
        let phase = (t * speed + s1).fract();
        let rx = width * (0.04 + s3 * 0.92) + (phase * 14.0 + s1 * TAU).sin() * 5.5;
        let ry = -40.0 + phase * (height + 80.0);
        let drop_r = 2.8 + s2 * 5.2;
        let fade = smoothstep(0.0, 0.08, phase) * (1.0 - smoothstep(0.88, 1.0, phase));

        // Condensation wiped trail behind sliding raindrop
        let trail_len = (45.0 + s2 * 120.0) * fade;
        push_line(
            quads,
            rx,
            ry - trail_len,
            rx,
            ry,
            drop_r * 0.55,
            [0.86, 0.93, 1.0, 0.11 * fade],
        );
        // Glossy raindrop bead
        quads.push(QuadInstance {
            center: [rx, ry],
            half_size: [drop_r * 1.1, drop_r * 1.35],
            uv_rect: [0.0; 4],
            color: [1.18, 1.24, 1.32, 0.42 * fade],
            params: [0.0, 3.0, 0.55, 0.45],
        });
    }

    // 3. Warm drifting fireflies behind the foggy glass (`nebbia/fireflies.wgsl` feel)
    for fi in 0..24usize {
        let f1 = classic_rand(fi as f32 * 11.7, 2.3);
        let f2 = classic_rand(fi as f32 * 29.3, 6.1);
        let f3 = classic_rand(fi as f32 * 41.9, 8.9);
        let fx = width * (0.06 + f1 * 0.88) + (t * (0.28 + f3 * 0.35) + f2 * TAU).sin() * width * 0.045;
        let fy = height * (0.08 + f2 * 0.84) + (t * (0.22 + f1 * 0.30) + f3 * TAU).cos() * height * 0.055;
        let pulse = 0.35 + 0.65 * ((t * (1.1 + f3 * 1.6) + f1 * TAU).sin() * 0.5 + 0.5);
        let r = 8.0 + f2 * 16.0;
        quads.push(QuadInstance {
            center: [fx, fy],
            half_size: [r, r],
            uv_rect: [0.0; 4],
            color: [1.35, 1.12, 0.68, 0.32 * pulse * (0.85 + audio_power * 0.3)],
            params: [0.0, 3.0, 0.82, 0.65],
        });
    }

    // 4. Finger-wiped glowing lyrics on the misty glass (previous soft ghost + active crystal-clear wiped stroke)
    let font_px = (width * 0.056).clamp(44.0, 88.0);
    let max_w = width * 0.78;

    // Previous line fading back into frost above
    if active > 0 {
        let prev = &song.lines[active - 1];
        let age = (t - line.start).max(0.0);
        let pa = (1.0 - smoothstep(0.0, 2.4, age)) * 0.34;
        if pa > 0.01 {
            let p_px = font_px * 0.72;
            let (pchars, pw) = measure_line_chars(prev, p_px, FontStyleKind::SerifRegular, atlas, 1.08);
            let fit = if pw > max_w { max_w / pw } else { 1.0 };
            let mut px = width * 0.5 - pw * fit * 0.5;
            let py = height * 0.36;
            for (ch, _, _, adv, _) in &pchars {
                let s = adv * fit;
                draw_glyph_centered(quads, atlas, ch, px + s * 0.5, py, p_px * fit, FontStyleKind::SerifRegular, 0.0, [0.85, 0.90, 0.96, pa]);
                px += s;
            }
        }
    }

    // Active line: wiped clear character-by-character with luminous dew halo
    let (chars, raw_w) = measure_line_chars(line, font_px, FontStyleKind::SerifBold, atlas, 1.10);
    let fit = if raw_w > max_w { max_w / raw_w } else { 1.0 };
    let mut pen_x = width * 0.5 - raw_w * fit * 0.5;
    let cy = height * 0.52;

    for (ci, (ch, c_start, c_end, adv, _is_kw)) in chars.iter().enumerate() {
        let step = adv * fit;
        let cx = pen_x + step * 0.5;
        pen_x += step;
        if ch.trim().is_empty() {
            continue;
        }
        let wiped = smoothstep(*c_start - 0.06, (*c_end).max(*c_start + 0.18), t);
        if wiped <= 0.01 {
            // Barely visible frosted silhouette before finger wipes it
            draw_glyph_centered(quads, atlas, ch, cx, cy, font_px * fit, FontStyleKind::SerifRegular, 0.0, [0.80, 0.88, 0.96, 0.18]);
            continue;
        }
        let drift_y = (t * 0.85 + ci as f32 * 0.7).sin() * 3.0;
        // Soft dew glow halo around freshly wiped character
        let hr = font_px * fit * (0.95 + (1.0 - wiped) * 0.35);
        quads.push(QuadInstance {
            center: [cx, cy + drift_y],
            half_size: [hr, hr],
            uv_rect: [0.0; 4],
            color: [0.95, 1.08, 1.24, 0.20 * wiped],
            params: [0.0, 3.0, 0.90, 0.65],
        });
        let hdr = 1.0 + wiped * 0.35;
        draw_glyph_centered(
            quads,
            atlas,
            ch,
            cx,
            cy + drift_y,
            font_px * fit,
            FontStyleKind::SerifBold,
            0.0,
            [0.95 * hdr, 0.98 * hdr, 1.0 * hdr, 0.25 + 0.75 * wiped],
        );
    }

    // Subtle window mullion hairline frame
    let pad = width.min(height) * 0.045;
    let fc = [0.88, 0.94, 1.0, 0.14];
    push_line(quads, pad, pad, width - pad, pad, 1.0, fc);
    push_line(quads, pad, height - pad, width - pad, height - pad, 1.0, fc);
    push_line(quads, pad, pad, pad, height - pad, 1.0, fc);
    push_line(quads, width - pad, pad, width - pad, height - pad, 1.0, fc);

    ExtraFrameOut {
        bloom_threshold: 0.38,
        bloom_knee: 0.28,
        bloom_spread: 0.92,
        bloom_strength: 1.05 + audio_power * 0.20,
        bloom_tint: [0.88, 0.95, 1.0],
    }
}

// ============================================================================
// 3. 群唱 (Cappella) — Official Alternating Left/Right Glass Chat Bubbles + Avatars
// ============================================================================
#[allow(clippy::too_many_arguments)]
pub fn build_cappella_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> ExtraFrameOut {
    const SIDES: [bool; 5] = [false, false, true, false, true]; // Official `sideSequence: ['left','left','right','left','right']`
    let active = active_line_idx(song, t);
    let base_px = (width * 0.032).clamp(28.0, 52.0);
    let max_bubble_w = width * 0.62;
    let row_gap = base_px * 3.15;
    let margin_x = width * 0.08;
    let avatar_r = base_px * 0.72;

    let active_enter = ease_out_cubic(clamp01((t - song.lines[active].start) / 0.28));
    let low = active.saturating_sub(3);
    let high = (active + 1).min(song.lines.len().saturating_sub(1));

    for idx in low..=high {
        let line = &song.lines[idx];
        let is_active = idx == active;
        let is_right = SIDES[idx % SIDES.len()];
        let rel = idx as f32 - active as f32;
        let enter_offset = if is_active { (1.0 - active_enter) * 18.0 } else { 0.0 };
        let cy = height * 0.56 + rel * row_gap + enter_offset;

        let scale = if is_active {
            0.992 + 0.078 * active_enter
        } else if idx < active {
            0.94
        } else {
            0.90
        };
        let alpha = if is_active {
            0.45 + 0.55 * active_enter
        } else if idx < active {
            (0.84 - (active - idx) as f32 * 0.18).max(0.22)
        } else {
            0.22
        };

        let font_px = base_px * scale;
        let style = if is_active { FontStyleKind::SansBold } else { FontStyleKind::SerifRegular };
        let (chars, raw_w) = measure_line_chars(line, font_px, style, atlas, 1.04);
        let fit = if raw_w > max_bubble_w { max_bubble_w / raw_w } else { 1.0 };
        let text_w = raw_w * fit;
        let pad_x = base_px * if is_active { 0.72 } else { 0.58 };
        let pad_y = base_px * if is_active { 0.55 } else { 0.44 };
        let bub_w = (text_w + pad_x * 2.0).max(base_px * 3.2);
        let bub_h = (font_px * 1.25 + pad_y * 2.0).max(base_px * 1.9);

        let (av_x, bub_cx) = if is_right {
            let ax = width - margin_x - avatar_r;
            let bx = ax - avatar_r - 18.0 - bub_w * 0.5;
            (ax, bx)
        } else {
            let ax = margin_x + avatar_r;
            let bx = ax + avatar_r + 18.0 + bub_w * 0.5;
            (ax, bx)
        };

        // Speaker Avatar circle + active pulse ring
        let av_col = if is_right {
            [0.95, 0.68, 0.52, alpha * 0.92]
        } else {
            [0.54, 0.76, 0.98, alpha * 0.92]
        };
        quads.push(QuadInstance {
            center: [av_x, cy],
            half_size: [avatar_r, avatar_r],
            uv_rect: [0.0; 4],
            color: av_col,
            params: [0.0, 3.0, 0.12, 0.15],
        });
        if is_active {
            push_ring(
                quads,
                av_x,
                cy,
                avatar_r * (1.22 + audio_power * 0.16),
                2.0,
                0.0,
                TAU,
                0.0,
                [av_col[0] * 1.25, av_col[1] * 1.25, av_col[2] * 1.25, 0.65 * active_enter],
            );
        }

        // Active bubble outer ambient glow
        if is_active {
            let glow_col = if is_right {
                [1.15, 0.78, 0.58, 0.24 * active_enter]
            } else {
                [0.65, 0.85, 1.15, 0.18 * active_enter]
            };
            quads.push(QuadInstance {
                center: [bub_cx, cy],
                half_size: [bub_w * 0.58, bub_h * 0.80],
                uv_rect: [0.0; 4],
                color: glow_col,
                params: [0.0, 3.0, 0.85, 0.55],
            });
        }

        // Translucent frosted glass chat bubble pill (kind = 5.0 rounded capsule, no harsh square box lines)
        let body_col = if is_right {
            [0.26, 0.17, 0.20, (if is_active { 0.72 } else { 0.40 }) * alpha]
        } else {
            [0.14, 0.18, 0.26, (if is_active { 0.72 } else { 0.40 }) * alpha]
        };
        quads.push(QuadInstance {
            center: [bub_cx, cy],
            half_size: [bub_w * 0.5, bub_h * 0.5],
            uv_rect: [0.0; 4],
            color: body_col,
            params: [0.0, 5.0, 0.0, 0.0],
        });

        // Word-by-word highlighted lyrics inside chat bubble
        let mut pen_x = bub_cx - text_w * 0.5;
        for (ch, c_start, c_end, adv, _is_kw) in &chars {
            let step = adv * fit;
            let gx = pen_x + step * 0.5;
            pen_x += step;
            let sung = if is_active {
                smoothstep(*c_start - 0.03, (*c_end).max(*c_start + 0.12), t)
            } else {
                1.0
            };
            let hdr = if is_active { 1.0 + sung * 0.25 } else { 0.92 };
            let col = [
                0.96 * hdr,
                0.97 * hdr,
                1.0 * hdr,
                (if is_active { 0.45 + 0.55 * sung } else { 0.85 }) * alpha,
            ];
            draw_glyph_centered(quads, atlas, ch, gx, cy, font_px * fit, style, 0.0, col);
        }
    }

    ExtraFrameOut {
        bloom_threshold: 0.52,
        bloom_knee: 0.30,
        bloom_spread: 0.82,
        bloom_strength: 0.72 + audio_power * 0.18,
        bloom_tint: [0.95, 0.96, 1.0],
    }
}

// ============================================================================
// 4. 镜台 (Diorama) — 3D Cylindrical Perspective Stage + Mirror Floor Reflection
// ============================================================================
#[allow(clippy::too_many_arguments)]
pub fn build_diorama_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> ExtraFrameOut {
    let active = active_line_idx(song, t);
    let horizon_y = height * 0.62;
    let base_px = (width * 0.052).clamp(42.0, 82.0);
    let max_w = width * 0.76;

    // 1. Perspective Mirror Stage Floor Grid + Luminous Horizon Line
    push_line(
        quads,
        width * 0.04,
        horizon_y,
        width * 0.96,
        horizon_y,
        1.6,
        [1.15, 1.18, 1.28, 0.38],
    );
    // Concentric foreshortened perspective stage ellipses on the mirror floor
    for ring_i in 1..=5 {
        let frac = ring_i as f32 / 5.0;
        let rx = width * (0.14 + frac * 0.36);
        let ry = height * (0.025 + frac * 0.115);
        let cy = horizon_y + height * 0.03 + frac * height * 0.10;
        let alpha = (0.20 - frac * 0.03) * (0.85 + audio_power * 0.25);
        let segs = 36;
        for s in 0..segs {
            let a0 = (s as f32 / segs as f32) * TAU + t * 0.05;
            let a1 = ((s + 1) as f32 / segs as f32) * TAU + t * 0.05;
            push_line(
                quads,
                width * 0.5 + a0.cos() * rx,
                cy + a0.sin() * ry,
                width * 0.5 + a1.cos() * rx,
                cy + a1.sin() * ry,
                1.0,
                [0.86, 0.92, 1.0, alpha],
            );
        }
    }

    // 2. 3D Cylindrical Stage Lyrics (`[sin(theta)*R, y, cos(theta)*R]`) + Mirror Reflection below horizon!
    let cam_orbit = (t * 0.22).sin() * 0.16;
    let low = active.saturating_sub(2);
    let high = (active + 2).min(song.lines.len().saturating_sub(1));

    for idx in low..=high {
        let line = &song.lines[idx];
        let is_active = idx == active;
        let rel = idx as f32 - active as f32;
        let theta = rel * 0.42 + cam_orbit;
        let depth = 1.0 + (1.0 - theta.cos()) * 0.85 + rel.abs() * 0.22;
        let persp = (1.0 / depth).clamp(0.45, 1.15);

        let stage_x = width * 0.5 + theta.sin() * width * 0.24;
        let stage_y = horizon_y - base_px * (1.25 - rel * 0.85) * persp;
        let font_px = base_px * persp * if is_active { 1.08 } else { 0.82 };
        let line_alpha = if is_active { 1.0 } else { (0.48 * persp).clamp(0.14, 0.45) };

        let style = if is_active { FontStyleKind::SerifBold } else { FontStyleKind::SerifRegular };
        let (chars, raw_w) = measure_line_chars(line, font_px, style, atlas, 1.06);
        let fit = if raw_w > max_w * persp { (max_w * persp) / raw_w } else { 1.0 };
        let total_w = raw_w * fit;
        let mut pen_x = stage_x - total_w * 0.5;

        // Overhead spotlight cone onto active 3D stage line
        if is_active {
            quads.push(QuadInstance {
                center: [stage_x, stage_y],
                half_size: [total_w * 0.62, font_px * 1.4],
                uv_rect: [0.0; 4],
                color: [1.10, 1.05, 0.95, 0.10 * (0.85 + audio_power * 0.3)],
                params: [0.0, 3.0, 0.90, 0.65],
            });
        }

        for (ci, (ch, c_start, c_end, adv, is_kw)) in chars.iter().enumerate() {
            let step = adv * fit;
            let gx = pen_x + step * 0.5;
            pen_x += step;
            if ch.trim().is_empty() {
                continue;
            }
            let sung = if is_active {
                smoothstep(*c_start - 0.04, (*c_end).max(*c_start + 0.14), t)
            } else if idx < active {
                1.0
            } else {
                0.0
            };

            let hdr = if is_active { 1.0 + sung * if *is_kw { 0.50 } else { 0.30 } } else { 0.95 };
            let col = if is_active && *is_kw && sung > 0.2 {
                [1.0 * hdr, 0.88 * hdr, 0.66 * hdr, (0.38 + 0.62 * sung) * line_alpha]
            } else {
                [0.95 * hdr, 0.97 * hdr, 1.0 * hdr, (if is_active { 0.38 + 0.62 * sung } else { 0.85 }) * line_alpha]
            };

            // Main upright 3D lyric character
            draw_glyph_centered(quads, atlas, ch, gx, stage_y, font_px * fit, style, 0.0, col);

            // Mirror-stage floor reflection beneath horizon (softly faded + gentle water shimmer!)
            if is_active || rel.abs() <= 1.0 {
                let refl_y = horizon_y + (horizon_y - stage_y) * 0.58;
                let shimmer_x = (t * 2.4 + ci as f32 * 0.9).sin() * 2.8;
                let refl_alpha = col[3] * if is_active { 0.26 } else { 0.10 };
                let g = atlas.get_or_rasterize(ch, font_px * fit, style);
                if g.width > 0.5 && g.height > 0.5 && refl_alpha > 0.008 {
                    let sc = (font_px * fit) / g.bucket_px;
                    // Flip UV vertically (v1 -> v0) for genuine mirror reflection!
                    quads.push(QuadInstance {
                        center: [gx + shimmer_x, refl_y],
                        half_size: [g.width * sc * 0.5, g.height * sc * 0.38],
                        uv_rect: [g.u0, g.v1, g.u1, g.v0],
                        color: [col[0] * 0.85, col[1] * 0.90, col[2] * 1.05, refl_alpha],
                        params: [0.0, 0.0, 0.0, 0.0],
                    });
                }
            }
        }
    }

    ExtraFrameOut {
        bloom_threshold: 0.42,
        bloom_knee: 0.30,
        bloom_spread: 0.88,
        bloom_strength: 0.95 + audio_power * 0.22,
        bloom_tint: [0.92, 0.95, 1.0],
    }
}
