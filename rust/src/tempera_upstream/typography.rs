//! Tempera typography layout (`Gt`, `Kt`, `Zt`, `Xt`), glyph kinetic reveal (`de`),
//! background fragments & watermarks (`nn`, `rn`), outro credits poster (`kn`),
//! and transition wipe/blur geometry (`Fn`, `Vr`, `Wr`).

use std::f32::consts::TAU;

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::upstream_glow::measure_word_css;

use super::geom::{
    Segment2D, circle_poly, hatch_spec, line_marks, rect_poly,
};
use super::hash::{
    clamp01, ease_back_g, ease_cubic_inout, ease_in_out_h, ease_out_m, hash_str, lerp, seeded_f32,
};
use super::palette::TemperaPalette;
use super::program::{Paragraph, ProgramSegment, Shot, TextAlign, TransitionKind};
use super::scenes::{SceneBuilder, TriVertex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterStyle {
    Slide,
    FromLeft,
    FromRight,
    FromAbove,
    FromBelow,
    Swing,
    Stamp,
}

const ENTER_STYLES: [EnterStyle; 7] = [
    EnterStyle::Slide,
    EnterStyle::FromLeft,
    EnterStyle::FromRight,
    EnterStyle::FromAbove,
    EnterStyle::FromBelow,
    EnterStyle::Swing,
    EnterStyle::Stamp,
];

#[derive(Clone, Debug)]
pub struct GlyphPlacement {
    pub ch: String,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub font_size: f32,
    pub depth: f32,
    pub keyword_color: Option<[f32; 4]>,
    pub start_time: f32,
    pub end_time: f32,
    pub settle_time: f32,
    pub release_time: f32,
    pub enter_x: f32,
    pub enter_y: f32,
    pub enter_rot: f32,
    pub enter_scale: f32,
    pub enter_style: EnterStyle,
    pub tracking_x: f32,
    pub tracking_y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphPose {
    pub visible: bool,
    pub alpha: f32,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub echo_x: f32,
    pub echo_y: f32,
    pub echo_alpha: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphEmit {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    pub rot: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct TransitionFrame {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
    pub alpha: f32,
    pub blur: f32,
    pub wipe: f32,
    pub wipe_angle: f32,
}

impl Default for TransitionFrame {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            alpha: 1.0,
            blur: 0.0,
            wipe: 0.0,
            wipe_angle: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CameraState {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
}

#[inline]
fn rotate_pt(x: f32, y: f32, cx: f32, cy: f32, ang: f32) -> (f32, f32) {
    if ang.abs() < 1e-6 {
        return (x, y);
    }
    let (sn, cs) = ang.sin_cos();
    let dx = x - cx;
    let dy = y - cy;
    (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
}

pub fn build_shot_glyphs(
    shot: &Shot,
    para: &Paragraph,
    width: f32,
    height: f32,
    lyrics_font_scale: f32,
    settle_stretch: f32,
    seed: u32,
    keyword_palette_color: [f32; 4],
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
) -> (Vec<GlyphPlacement>, f32) {
    let mut line_groups: Vec<Vec<&ProgramSegment>> = Vec::with_capacity(shot.slices.len());
    for sl in &shot.slices {
        if let Some(pl) = para.lines.iter().find(|l| l.source_index == sl.line_index) {
            let segs: Vec<&ProgramSegment> = pl.segments[sl.segment_start..sl.segment_end]
                .iter()
                .filter(|s| !s.text.trim().is_empty())
                .collect();
            if !segs.is_empty() {
                line_groups.push(segs);
            }
        }
    }
    if line_groups.is_empty() {
        return (Vec::new(), shot.start_time);
    }

    let max_chars = line_groups
        .iter()
        .map(|segs| segs.iter().map(|s| s.graphemes.len()).sum::<usize>())
        .max()
        .unwrap_or(0)
        .max(3) as f32;
    let base_font = (width / (max_chars * 1.05).max(5.0) * 1.5).clamp(34.0, 150.0) * lyrics_font_scale;

    let reg = shot.kind.spec().region;
    let r_cx = reg.cx * width;
    let r_cy = reg.cy * height;
    let r_w = reg.w * width;
    let r_h = reg.h * height;

    struct MeasuredWord<'a> {
        line_idx: usize,
        seg_idx: usize,
        scale: f32,
        leading_gap: f32,
        width: f32,
        glyphs: Vec<(&'a str, f32, f32, f32, f32)>,
    }

    struct LaidRow<'a> {
        words: Vec<MeasuredWord<'a>>,
        width: f32,
        height: f32,
    }

    let mut p = (base_font * reg.font_scale).max(14.0);
    let mut rows: Vec<LaidRow<'_>> = Vec::new();
    let mut total_h = 0.0_f32;

    for _iter in 0..4 {
        let mut all_words: Vec<MeasuredWord<'_>> = Vec::new();
        for (li, segs) in line_groups.iter().enumerate() {
            let max_g = segs
                .iter()
                .map(|s| if s.is_word_like { s.graphemes.len() } else { 0 })
                .max()
                .unwrap_or(0);
            let hero_cands: Vec<usize> = segs
                .iter()
                .enumerate()
                .filter_map(|(si, s)| {
                    let c = if s.is_word_like { s.graphemes.len() } else { 0 };
                    if c > 0 && c + 1 >= max_g { Some(si) } else { None }
                })
                .collect();
            let hero_idx = if hero_cands.is_empty() {
                None
            } else {
                let hi = (seeded_f32(seed, li as i32, 101) * hero_cands.len() as f32).floor() as usize
                    % hero_cands.len();
                Some(hero_cands[hi])
            };

            let mut prev_end_off: Option<usize> = None;
            for (si, seg) in segs.iter().enumerate() {
                let w_scale = if Some(si) == hero_idx {
                    1.34 + seeded_f32(seed, li as i32 * 31 + si as i32, 103) * 0.26
                } else {
                    0.7 + seeded_f32(seed, li as i32 * 31 + si as i32, 107) * 0.16
                };
                let font_s = p * w_scale;
                let char_ws: Vec<f32> = seg
                    .graphemes
                    .iter()
                    .map(|(ch, _, _)| {
                        if ch.trim().is_empty() {
                            font_s * 0.3
                        } else {
                            measure_word_css(atlas, ch, font_s, 1.0, style).max(font_s * 0.08)
                        }
                    })
                    .collect();
                let sum_cw: f32 = char_ws.iter().sum();
                let word_w = measure_word_css(atlas, seg.text.trim_end(), font_s, 1.0, style)
                    .max(font_s * 0.08);
                let ratio = if sum_cw > 0.0 { word_w / sum_cw } else { 1.0 };

                let mut off = 0.0_f32;
                let mut gs = Vec::with_capacity(seg.graphemes.len());
                for (gi, (ch, st, en)) in seg.graphemes.iter().enumerate() {
                    let gw = char_ws[gi] * ratio;
                    gs.push((ch.as_str(), *st, *en, off, gw));
                    off += gw;
                }
                let gap = match prev_end_off {
                    None => 0.0,
                    Some(pe) if seg.start_offset > pe => p * 0.26,
                    Some(_) => p * 0.035,
                };
                prev_end_off = Some(seg.end_offset);

                all_words.push(MeasuredWord {
                    line_idx: li,
                    seg_idx: si,
                    scale: w_scale,
                    leading_gap: gap,
                    width: off,
                    glyphs: gs,
                });
            }
        }

        // Fold words into wrapped rows (`Kt`)
        rows.clear();
        let mut cur_words: Vec<MeasuredWord<'_>> = Vec::new();
        let mut cur_w = 0.0_f32;
        for w in all_words {
            let line_diff = cur_words.first().is_some_and(|cw| cw.line_idx != w.line_idx);
            let add_w = if cur_words.is_empty() { w.width } else { w.width + w.leading_gap };
            let row_lim = r_w * (0.72 + seeded_f32(seed, rows.len() as i32, 109) * 0.28);
            if line_diff || (!cur_words.is_empty() && cur_w + add_w > row_lim) {
                rows.push(LaidRow {
                    words: std::mem::take(&mut cur_words),
                    width: cur_w,
                    height: 0.0,
                });
                cur_w = w.width;
                cur_words.push(w);
            } else {
                cur_w += add_w;
                cur_words.push(w);
            }
        }
        if !cur_words.is_empty() {
            rows.push(LaidRow {
                words: cur_words,
                width: cur_w,
                height: 0.0,
            });
        }

        total_h = 0.0;
        let mut widest = 1.0_f32;
        for (ri, row) in rows.iter_mut().enumerate() {
            let max_sc = row.words.iter().map(|w| w.scale).fold(0.7_f32, f32::max);
            row.height = p * max_sc * (1.02 + seeded_f32(seed, ri as i32, 113) * 0.1);
            total_h += row.height;
            widest = widest.max(row.width);
        }
        let fit_h = if total_h > r_h { r_h / total_h } else { 1.0 };
        let fit_w = if widest > r_w { r_w / widest } else { 1.0 };
        let fit = fit_h.min(fit_w).min(1.0);
        if fit >= 0.999 {
            break;
        }
        p *= fit;
    }

    let spec = shot.kind.spec();
    let enter_vec_x = spec.enter_x * p;
    let enter_vec_y = spec.enter_y * p;
    let enter_ang = enter_vec_y.atan2(enter_vec_x);
    let enter_len = enter_vec_x.hypot(enter_vec_y);

    let mut placements: Vec<GlyphPlacement> = Vec::new();
    let mut cursor_y = r_cy - total_h * 0.5;

    for (ri, row) in rows.iter().enumerate() {
        let row_cy = cursor_y + row.height * 0.5;
        cursor_y += row.height;
        let jitter_x = (seeded_f32(seed, ri as i32, 127) - 0.5) * r_w * 0.06;
        let row_rot = (seeded_f32(seed, ri as i32, 131) - 0.5) * 0.06;
        let row_x0 = match reg.align {
            TextAlign::Center => r_cx - row.width * 0.5 + jitter_x,
            TextAlign::Left => r_cx - r_w * 0.5 + jitter_x.abs() * 0.6,
            TextAlign::Right => r_cx + r_w * 0.5 - row.width - jitter_x.abs() * 0.6,
        };
        let row_cx = row_x0 + row.width * 0.5;
        let mut cursor_x = row_x0;

        for (wi, w) in row.words.iter().enumerate() {
            let word_tag = (ri * 37 + wi) as i32;
            let e_style_idx = (seeded_f32(seed, word_tag, 193) * ENTER_STYLES.len() as f32).floor() as usize
                % ENTER_STYLES.len();
            let enter_style = ENTER_STYLES[e_style_idx];
            let word_rot = (seeded_f32(seed, word_tag, 137) - 0.5) * 0.07;
            let word_dy = (seeded_f32(seed, word_tag, 139) - 0.5) * p * 0.09;

            let wx0 = cursor_x + if wi == 0 { 0.0 } else { w.leading_gap };
            cursor_x = wx0 + w.width;
            let w_cx = wx0 + w.width * 0.5;
            let w_cy = row_cy + word_dy;
            let font_sz = p * w.scale;

            let seg_kw = line_groups
                .get(w.line_idx)
                .and_then(|s| s.get(w.seg_idx))
                .is_some_and(|s| s.is_keyword);
            let kw_color = if seg_kw { Some(keyword_palette_color) } else { None };

            for (gi, &(ch, st, en, g_off, g_w)) in w.glyphs.iter().enumerate() {
                if ch.trim().is_empty() {
                    continue;
                }
                let p0 = rotate_pt(wx0 + g_off + g_w * 0.5, w_cy, w_cx, w_cy, word_rot);
                let p1 = rotate_pt(p0.0, p0.1, row_cx, row_cy, row_rot);
                let p2 = rotate_pt(p1.0, p1.1, r_cx, r_cy, reg.rotation);

                let g_tag = word_tag * 53 + gi as i32;
                let ang_off = (seeded_f32(seed, g_tag, 149) - 0.5) * 1.7;
                let dist = enter_len * (0.55 + seeded_f32(seed, g_tag, 151) * 1.05);
                let dir_ang = enter_ang + ang_off;

                placements.push(GlyphPlacement {
                    ch: ch.to_owned(),
                    x: p2.0,
                    y: p2.1,
                    rotation: reg.rotation + row_rot + word_rot,
                    font_size: font_sz,
                    depth: font_sz,
                    keyword_color: kw_color,
                    start_time: st,
                    end_time: en,
                    settle_time: en,
                    release_time: en,
                    enter_x: dir_ang.cos() * dist,
                    enter_y: dir_ang.sin() * dist,
                    enter_rot: (seeded_f32(seed, g_tag, 157) - 0.5) * 0.7,
                    enter_scale: 0.6 + seeded_f32(seed, g_tag, 163) * 0.3,
                    enter_style,
                    tracking_x: 0.0,
                    tracking_y: 0.0,
                });
            }
        }
    }

    if placements.is_empty() {
        return (placements, shot.start_time);
    }

    // `Xt`: compute settle times, release times & outward tracking vectors, and normalized depth.
    let stretch = settle_stretch.clamp(0.0, 1.0);
    let max_end = placements.iter().map(|g| g.end_time).fold(0.0_f32, f32::max);
    let mean_x = placements.iter().map(|g| g.x).sum::<f32>() / placements.len() as f32;
    let mean_y = placements.iter().map(|g| g.y).sum::<f32>() / placements.len() as f32;
    let max_font = placements.iter().map(|g| g.depth).fold(0.0_f32, f32::max);
    let mut reveal_done = shot.start_time;

    for gp in &mut placements {
        let extra = (max_end - gp.start_time - 0.34).max(0.0);
        gp.settle_time = gp.start_time + 0.34 + extra * stretch;
        gp.release_time = gp.end_time.max(gp.settle_time) + 0.5;
        gp.tracking_x = gp.x - mean_x;
        gp.tracking_y = gp.y - mean_y;
        gp.depth = if max_font > 0.0 {
            ((gp.depth / max_font - 0.4) / 0.6).clamp(0.0, 1.0)
        } else {
            1.0
        };
        reveal_done = reveal_done.max(gp.settle_time);
    }

    (placements, reveal_done)
}

/// Evaluate per-glyph enter/settle/pulse/release state (`de` + `ae` in `createTemperaPixiRuntime.js`).
pub fn eval_glyph_pose(g: &GlyphPlacement, time: f32, motion_scale: f32) -> GlyphPose {
    let settle_dur = (g.settle_time - g.start_time).max(0.08);
    let settle_p = clamp01((time - g.start_time) / settle_dur);
    let a = 1.0 - ease_out_m(settle_p);
    let back = ease_back_g(settle_p);
    let sc = g.enter_scale + (1.0 - g.enter_scale) * back;

    let dir_enter = |vx: f32, vy: f32, rot_mul: f32| {
        let dist = g.enter_x.hypot(g.enter_y);
        let vn = vx.hypot(vy).max(1e-5);
        (
            (vx / vn) * dist * a,
            (vy / vn) * dist * a,
            g.enter_rot * rot_mul * a,
            sc,
            sc,
            a,
        )
    };

    let (ox, oy, orot, sx_base, sy_base, echo) = match g.enter_style {
        EnterStyle::FromLeft => dir_enter(-1.0, 0.12, 0.4),
        EnterStyle::FromRight => dir_enter(1.0, -0.12, 0.4),
        EnterStyle::FromAbove => dir_enter(0.12, -1.0, 0.4),
        EnterStyle::FromBelow => dir_enter(-0.12, 1.0, 0.4),
        EnterStyle::Swing => (
            g.enter_x * 0.6 * a,
            g.enter_y * 0.6 * a,
            (g.enter_rot + if g.enter_rot >= 0.0 { 1.0 } else { -1.0 } * 0.95) * a,
            sc,
            sc,
            a * 0.8,
        ),
        EnterStyle::Stamp => (
            0.0,
            0.0,
            g.enter_rot * 0.6 * a,
            1.0 + a * 0.7,
            1.0 + a * 0.7,
            0.0,
        ),
        EnterStyle::Slide => (g.enter_x * a, g.enter_y * a, g.enter_rot * a, sc, sc, a),
    };

    let vis_p = clamp01((time - g.start_time) / settle_dur.min(1.35));
    let alpha = ease_in_out_h(clamp01(vis_p * 2.4));

    let word_dur = g.end_time - g.start_time;
    let attack_dur = (word_dur * 0.5).min(0.12).max(0.02);
    let pulse = if word_dur <= 0.0 {
        0.0
    } else {
        ease_in_out_h(clamp01((time - g.start_time) / attack_dur))
            * (1.0 - ease_in_out_h(clamp01((time - g.end_time) / 0.26)))
    };

    let f_t = g.end_time.max(g.settle_time);
    let d_clamped = clamp01(motion_scale);
    let track_p = ease_in_out_h(clamp01((time - f_t) / (g.release_time - f_t).max(0.001)))
        * d_clamped
        * 0.055;
    let bump = pulse * 0.05 * d_clamped;

    GlyphPose {
        visible: time >= g.start_time,
        alpha,
        x: ox * motion_scale + g.tracking_x * track_p,
        y: oy * motion_scale + g.tracking_y * track_p,
        rotation: g.rotation + orot * motion_scale,
        scale_x: sx_base + (1.0 - sx_base) * (1.0 - d_clamped) + bump,
        scale_y: sy_base + (1.0 - sy_base) * (1.0 - d_clamped) + bump,
        echo_x: ox * motion_scale,
        echo_y: oy * motion_scale,
        echo_alpha: echo * (1.0 - ease_out_m(vis_p)) * 0.5 * d_clamped,
    }
}

pub fn eval_camera(shot: &Shot, time: f32) -> CameraState {
    let dur = (shot.end_time - shot.start_time).max(0.001);
    let t = (time - shot.start_time) / dur;
    let u = clamp01(t);
    let blend = u * 0.5 + ease_cubic_inout(u) * 0.5 + (t - 1.0).max(0.0) * 0.35;
    CameraState {
        x: lerp(shot.camera.x, shot.camera_end.x, blend),
        y: lerp(shot.camera.y, shot.camera_end.y, blend),
        scale: lerp(shot.camera.zoom, shot.camera_end.zoom, blend),
        rotation: lerp(shot.camera.rotation, shot.camera_end.rotation, blend),
    }
}

pub fn eval_camera_breath(time: f32, phase: f32) -> CameraState {
    let n = time * TAU;
    CameraState {
        x: ((n * 0.13 + phase).sin() * 0.65 + (n * 0.31 + phase * 1.7).sin() * 0.35) * 0.006,
        y: ((n * 0.11 + phase * 2.3).cos() * 0.65 + (n * 0.29 + phase * 0.9).sin() * 0.35) * 0.006,
        scale: (n * 0.09 + phase * 1.3).sin() * 0.002,
        rotation: (n * 0.07 + phase * 2.9).sin() * 0.0015,
    }
}

pub fn eval_transition(kind: TransitionKind, is_exit: bool, norm_t: f32, angle: f32) -> TransitionFrame {
    let i = clamp01(norm_t);
    let a = ease_in_out_h(i);
    let (ca, sa) = (angle.cos(), angle.sin());
    match kind {
        TransitionKind::BlockWipe => TransitionFrame {
            wipe: if is_exit { a } else { 1.0 + a },
            wipe_angle: angle,
            ..Default::default()
        },
        TransitionKind::CameraPan => {
            let amp = 0.5;
            let shift = if is_exit { a * amp } else { -(1.0 - a) * amp };
            let alpha = if is_exit {
                1.0 - clamp01((i - 0.72) / 0.28)
            } else {
                clamp01(i / 0.3)
            };
            TransitionFrame {
                x: ca * shift,
                y: sa * shift,
                scale: 1.0 + (if is_exit { a } else { 1.0 - a }) * 0.03,
                alpha,
                wipe_angle: angle,
                ..Default::default()
            }
        }
        TransitionKind::ShapeCarry => {
            let shift = (if is_exit { a } else { a - 1.0 }) * 0.09;
            let b = if is_exit { a } else { 1.0 - a };
            TransitionFrame {
                x: ca * shift,
                y: sa * shift,
                scale: 1.0 + b * 0.07,
                alpha: if is_exit {
                    1.0 - clamp01((i - 0.55) / 0.45)
                } else {
                    clamp01(i / 0.45)
                },
                blur: b * 6.0,
                wipe_angle: angle,
                ..Default::default()
            }
        }
    }
}

/// Draw block-wipe hexagonal chevron curtain (`Fn.drawWipe`).
pub fn emit_wipe_curtain(
    wipe: f32,
    angle: f32,
    width: f32,
    height: f32,
    color: [f32; 4],
    out: &mut Vec<TriVertex>,
) {
    if wipe <= 0.001 || wipe >= 1.999 {
        return;
    }
    let diag = width.hypot(height);
    let notch = diag * 0.08;
    let span = diag + notch * 2.0;
    let left = -diag * 0.5 - notch;
    let right = left + span;
    let hy = diag * 0.5;
    let hex = vec![
        [left, -hy],
        [right, -hy],
        [right + notch, 0.0],
        [right, hy],
        [left, hy],
        [left + notch, 0.0],
    ];
    let tris = super::geom::triangulate_with_holes(&hex, &[]);
    let u = (wipe - 1.0) * span;
    let (sn, cs) = angle.sin_cos();
    let cx = width * 0.5 + cs * u;
    let cy = height * 0.5 + sn * u;
    for pt in tris {
        out.push(TriVertex {
            x: cx + pt[0] * cs - pt[1] * sn,
            y: cy + pt[0] * sn + pt[1] * cs,
            color,
        });
    }
}

/// Emit corner registration marks (`Fn.draw`).
pub fn emit_corner_marks(
    width: f32,
    height: f32,
    color: [f32; 4],
    out: &mut Vec<TriVertex>,
) {
    let mx = (width * 0.045).max(28.0);
    let my = (height * 0.045).max(28.0);
    let mut tris = Vec::new();
    super::geom::append_segment_triangles(
        &mut tris,
        &[
            Segment2D { x1: mx, y1: my + 14.0, x2: mx, y2: my },
            Segment2D { x1: mx, y1: my, x2: mx + 14.0, y2: my },
            Segment2D { x1: width - mx - 14.0, y1: height - my, x2: width - mx, y2: height - my },
            Segment2D { x1: width - mx, y1: height - my, x2: width - mx, y2: height - my - 14.0 },
        ],
        1.5,
    );
    let mut c = color;
    c[3] = 0.5;
    for pt in tris {
        out.push(TriVertex { x: pt[0], y: pt[1], color: c });
    }
}

/// Outro credits poster (`vr` + `kn` in `createTemperaPixiRuntime.js`).
#[derive(Clone, Copy, Debug)]
pub struct CreditsTiming {
    pub active: bool,
    pub lyric_alpha: f32,
    pub poster_alpha: f32,
    pub poster_offset_y: f32,
    pub poster_scale: f32,
}

pub fn eval_credits_timing(time: f32, last_end: f32) -> CreditsTiming {
    let lyric_alpha = 1.0 - ease_in_out_h(clamp01((time - last_end - 0.1) / 0.9));
    let poster_alpha = ease_in_out_h(clamp01((time - last_end - 0.9) / 1.1));
    CreditsTiming {
        active: time > last_end + 0.35,
        lyric_alpha,
        poster_alpha,
        poster_offset_y: (1.0 - poster_alpha) * 0.06,
        poster_scale: 0.96 + poster_alpha * 0.04,
    }
}

pub fn emit_credits_scene(
    title: &str,
    artist: &str,
    width: f32,
    height: f32,
    elapsed_since_end: f32,
    show_decor: bool,
    lyrics_font_scale: f32,
    palette: &TemperaPalette,
    atlas: &mut GlyphAtlas,
    style: FontStyleKind,
    sub_style: FontStyleKind,
    out_tris: &mut Vec<TriVertex>,
    out_glyphs: &mut Vec<GlyphEmit>,
    timing: CreditsTiming,
) {
    if !timing.active || timing.poster_alpha <= 0.002 {
        return;
    }
    let key = format!("{title}|{artist}");
    let seed = hash_str(&key);
    let diag = width.hypot(height);
    let pad = diag * 0.25;
    let cx = width * 0.5;
    let cy = height * 0.5 + timing.poster_offset_y * height;
    let drift = 1.0 - (-elapsed_since_end.max(0.0) / 7.0).exp();
    let base_a = timing.poster_alpha;

    let dummy_decor = super::program::DecorSpec {
        motif: super::program::MotifKind::Doodle,
        hatch_angle: 0.0,
        cross_count: 1,
        scribble_seed: seed,
        fragments: Vec::new(),
        watermark: None,
    };
    let mut b = SceneBuilder::new(width, height, seed, 0.0, show_decor, palette, &dummy_decor);
    let side = if seeded_f32(seed, 1, 229) > 0.5 { 1.0 } else { -1.0 };

    b.add_poly(&rect_poly(-cx - pad, -cy - pad, width + pad * 2.0, height + pad * 2.0), palette.tone1, base_a, true, super::scenes::NodeOpts::new());

    let tones = [palette.tone2, palette.tone3, palette.tone4];
    let base_ang = seeded_f32(seed, 4, 241) * TAU;
    let hatch_idx = (seeded_f32(seed, 5, 251) * 3.0).floor() as usize % 3;
    for t_i in 0..3 {
        let ang = base_ang + (t_i as f32 * TAU) / 3.0 + (seeded_f32(seed, t_i, 257) - 0.5) * 0.7;
        let dist = diag * (0.58 + seeded_f32(seed, t_i, 263) * 0.14);
        let rad = dist + diag * (0.06 + seeded_f32(seed, t_i, 269) * 0.1);
        let poly = circle_poly(0.0, 0.0, rad, 72);
        let px = ang.cos() * dist;
        let py = ang.sin() * dist;
        let delay = 0.08 + t_i as f32 * 0.16;
        let p_in = ease_out_m(clamp01((elapsed_since_end - delay) / 1.1));
        let alpha_i = base_a * p_in;
        let sx = px + ang.cos() * diag * 0.16 * (1.0 - p_in) - ang.cos() * diag * 0.024 * drift;
        let sy = py + ang.sin() * diag * 0.16 * (1.0 - p_in) - ang.sin() * diag * 0.024 * drift;
        let off_poly: Vec<[f32; 2]> = poly.iter().map(|pt| [pt[0] + sx, pt[1] + sy]).collect();
        b.add_poly(&off_poly, tones[t_i as usize], alpha_i, true, super::scenes::NodeOpts::new());
        if t_i as usize == hatch_idx {
            b.add_hatch(&off_poly, hatch_spec(seed, 271, 1.0), palette.paper, 0.28 * alpha_i, super::scenes::NodeOpts::new());
        }
        b.add_stroke_poly(&off_poly, palette.ink, 2.4, 0.8 * alpha_i, super::scenes::NodeOpts::new());
    }

    if show_decor {
        let mx = cx * 0.66 * side;
        let my = (height * 0.5) * 0.62;
        let cm = line_marks(seed, 71, mx - width * 0.1, my, 5, width * 0.05, 8.0, 0.0);
        let p_in = ease_out_m(clamp01((elapsed_since_end - 0.62) / 1.1));
        b.add_cross_marks(&cm, palette.tone4, 2.0, 0.8 * base_a * p_in, super::scenes::NodeOpts::new());
        let box_r = rect_poly(-mx - 19.0, -my - 19.0, 38.0, 38.0);
        b.add_hatch(&box_r, hatch_spec(seed, 67, 1.0), palette.tone4, 0.7 * base_a * p_in, super::scenes::NodeOpts::new());
        b.add_stroke_poly(&box_r, palette.tone4, 1.2, 0.6 * base_a * p_in, super::scenes::NodeOpts::new());
    }

    // Transform local centered poster vertices into screen coords.
    for node in &b.nodes {
        let gx = cx + node.anim.base_x * timing.poster_scale;
        let gy = cy + node.anim.base_y * timing.poster_scale;
        for tv in &node.tris {
            out_tris.push(TriVertex {
                x: gx + tv.x * timing.poster_scale,
                y: gy + tv.y * timing.poster_scale,
                color: [tv.color[0], tv.color[1], tv.color[2], tv.color[3] * node.anim.base_alpha],
            });
        }
    }

    // Title + Artist text
    let p_text = ease_out_m(clamp01((elapsed_since_end - 0.78) / 1.1));
    if p_text > 0.01 {
        let title_str = if title.trim().is_empty() { "♪" } else { title.trim() };
        let j_px = (width.min(height) * 0.085 * lyrics_font_scale).max(26.0) * timing.poster_scale;
        let y_off = diag * 0.03 * (1.0 - p_text);
        let sub_str = artist.trim();
        let title_y = cy + y_off + if !sub_str.is_empty() { -j_px * 0.35 } else { 0.0 };
        emit_centered_line_glyphs(
            title_str,
            cx,
            title_y,
            j_px,
            style,
            atlas,
            [palette.ink[0], palette.ink[1], palette.ink[2], base_a * p_text],
            out_glyphs,
        );
        if !sub_str.is_empty() {
            let sub_px = (j_px * 0.34).max(14.0);
            emit_centered_line_glyphs(
                sub_str,
                cx,
                cy + y_off + j_px * 0.55,
                sub_px,
                sub_style,
                atlas,
                [palette.ink[0], palette.ink[1], palette.ink[2], base_a * p_text * 0.75],
                out_glyphs,
            );
        }
    }
}

pub fn emit_centered_line_glyphs(
    text: &str,
    cx: f32,
    cy: f32,
    font_px: f32,
    style: FontStyleKind,
    atlas: &mut GlyphAtlas,
    color: [f32; 4],
    out: &mut Vec<GlyphEmit>,
) {
    if text.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    let eff_px = font_px.clamp(8.0, 280.0);
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut total_w = 0.0_f32;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, eff_px, style);
        let adv = g.advance * (font_px / g.bucket_px);
        glyphs.push((g, adv));
        total_w += adv;
    }
    let mut cursor = -total_w * 0.5;
    for (g, adv) in glyphs {
        let lx = cursor + adv * 0.5;
        cursor += adv;
        if g.width <= 0.5 || g.height <= 0.5 {
            continue;
        }
        let unit = font_px / g.bucket_px;
        let ox = (g.left + g.width * 0.5 - g.advance * 0.5) * unit;
        let oy = (font_px * 0.32) - (g.top - g.height * 0.5) * unit;
        out.push(GlyphEmit {
            center: [cx + lx + ox, cy + oy],
            half_size: [g.width * unit * 0.5, g.height * unit * 0.5],
            uv_rect: [g.u0, g.v0, g.u1, g.v1],
            color,
            rot: 0.0,
        });
    }
}
