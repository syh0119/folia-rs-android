use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::{DemoSong, LyricLine, ParagraphMood};
use bytemuck::{Pod, Zeroable};
use std::f32::consts::PI;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct QuadInstance {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub uv_rect: [f32; 4], // uv_min.x, uv_min.y, uv_max.x, uv_max.y (or mode >= 2.0)
    pub color: [f32; 4],
    pub params: [f32; 4],  // rot, mode, softness, glow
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentRole {
    Hero,
    SemiHero,
    Support,
}

struct PlacedBox {
    line_idx: usize,
    seg_idx: usize,
    role: SegmentRole,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    font_size: f32,
    vertical: bool,
    rot: f32,
    enter_x: f32,
    enter_y: f32,
    entry_rot: f32,
    z_depth: f32,
    inverse_block: bool,
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn ease_out_expo(x: f32) -> f32 {
    let x = clamp01(x);
    if x >= 1.0 { 1.0 } else { 1.0 - 2.0_f32.powf(-10.0 * x) }
}

#[inline]
fn ease_in_out_cubic(x: f32) -> f32 {
    let x = clamp01(x);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) * 0.5 }
}

#[inline]
fn is_cjk(c: char) -> bool {
    let u = c as u32;
    (0x4E00..=0x9FFF).contains(&u)
        || (0x3040..=0x30FF).contains(&u)
        || (0x3400..=0x4DBF).contains(&u)
        || (0xAC00..=0xD7AF).contains(&u)
}

fn hash_u32(seed: u32) -> u32 {
    let mut x = seed ^ 0x9E37_79B9;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

fn hash_f32(seed: u32) -> f32 {
    (hash_u32(seed) & 0x00FF_FFFF) as f32 / 16777216.0
}

fn shot_kind_for(shot_idx: usize, mood: ParagraphMood) -> ShotKind {
    match mood {
        ParagraphMood::Chorus => match shot_idx % 3 {
            0 => ShotKind::TypeImpact,
            1 => ShotKind::FragmentCollage,
            _ => ShotKind::MaskReveal,
        },
        ParagraphMood::Breath => match shot_idx % 2 {
            0 => ShotKind::QuietTableau,
            _ => ShotKind::EditorialColumn,
        },
        ParagraphMood::Outro => match shot_idx % 2 {
            0 => ShotKind::QuietTableau,
            _ => ShotKind::TrackingRibbon,
        },
        ParagraphMood::Verse => match shot_idx % 5 {
            0 => ShotKind::EditorialColumn,
            1 => ShotKind::TrackingRibbon,
            2 => ShotKind::FragmentCollage,
            3 => ShotKind::PosterBlocks,
            _ => ShotKind::MaskReveal,
        },
    }
}

/// Exact sonnetMotion.js m(shotKind, p) time warp
fn sonnet_time_warp(shot: ShotKind, p: f32) -> f32 {
    let i = clamp01(p);
    match shot {
        ShotKind::TrackingRibbon
        | ShotKind::FragmentCollage
        | ShotKind::QuietTableau
        | ShotKind::PosterBlocks => i * 0.55 + ease_in_out_cubic(i) * 0.45,
        _ => {
            if i < 0.18 {
                ease_out_expo(i / 0.18) * 0.22
            } else if i < 0.78 {
                0.22 + (i - 0.18) / 0.60 * 0.56
            } else {
                let o = (i - 0.78) / 0.22;
                0.78 + (1.0 - (1.0 - o) * (1.0 - o)) * 0.22
            }
        }
    }
}

/// Exact sonnetMotion.js h(shotKind, p) camera choreography
fn sonnet_camera_curve(shot: ShotKind, p: f32) -> (f32, f32, f32, f32) {
    let r = clamp01(p);
    let i = sonnet_time_warp(shot, r);
    match shot {
        ShotKind::EditorialColumn => (-0.055 + i * 0.095, 0.025 - i * 0.04, 0.98 + i * 0.07, -0.006 + i * 0.01),
        ShotKind::TypeImpact => (
            -0.035 + i * 0.07,
            0.018 - i * 0.028,
            1.0 + (1.0 - ease_out_expo((r / 0.18).min(1.0))) * 0.22 + i * 0.08,
            -0.01 + i * 0.016,
        ),
        ShotKind::FragmentCollage => (
            -0.045 + i * 0.085,
            0.028 - (i * PI).sin() * 0.055,
            0.97 + i * 0.09,
            -0.014 + i * 0.028,
        ),
        ShotKind::TrackingRibbon => (-0.16 + i * 0.28, 0.05 - i * 0.085, 0.98 + i * 0.07, 0.008 - i * 0.014),
        ShotKind::MaskReveal => (0.035 - i * 0.065, 0.10 - i * 0.135, 0.96 + i * 0.12, -0.006 + i * 0.009),
        ShotKind::PosterBlocks => (-0.012 + i * 0.024, 0.008 - i * 0.016, 0.99 + i * 0.025, -0.0015 + i * 0.003),
        ShotKind::QuietTableau => (-0.022 + i * 0.04, 0.014 - i * 0.025, 1.0 + i * 0.028, -0.002 + i * 0.003),
    }
}

pub fn push_line(
    quads: &mut Vec<QuadInstance>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    color: [f32; 4],
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 0.5 || color[3] <= 0.002 {
        return;
    }
    let rot = dy.atan2(dx);
    let half_t = (thickness * 0.5).max(0.65);
    quads.push(QuadInstance {
        center: [(x0 + x1) * 0.5, (y0 + y1) * 0.5],
        half_size: [len * 0.5 + half_t, half_t + 0.5],
        uv_rect: [0.0; 4],
        color,
        params: [rot, 5.0, 0.0, 0.0],
    });
}

#[allow(clippy::too_many_arguments)]
pub fn push_ring(
    quads: &mut Vec<QuadInstance>,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke_w: f32,
    start_angle: f32,
    sweep_angle: f32,
    dash_freq: f32,
    color: [f32; 4],
) {
    if radius < 1.0 || color[3] <= 0.002 {
        return;
    }
    let ext = radius + stroke_w.max(1.0) + 2.0;
    quads.push(QuadInstance {
        center: [cx, cy],
        half_size: [ext, ext],
        uv_rect: [stroke_w.max(1.0), start_angle, sweep_angle, dash_freq],
        color,
        params: [0.0, 2.0, 0.0, 0.0],
    });
}

fn push_glyph_quad(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    ch: &str,
    font_size: f32,
    cx: f32,
    cy: f32,
    rot: f32,
    scale: f32,
    color: [f32; 4],
    bold: bool,
) {
    if ch.trim().is_empty() || color[3] <= 0.003 {
        return;
    }
    let style = if bold { FontStyleKind::SansBold } else { FontStyleKind::SerifRegular };
    let g = atlas.get_or_rasterize(ch, font_size, style);
    if g.width <= 0.0 || g.height <= 0.0 {
        return;
    }
    let ratio = (font_size / g.bucket_px) * scale;
    let sx = g.width * ratio;
    let sy = g.height * ratio;
    let lx = (g.left + g.width * 0.5 - g.advance * 0.5) * ratio;
    let ly = (-g.top + g.height * 0.5 + font_size * 0.25) * ratio;
    let cos_r = rot.cos();
    let sin_r = rot.sin();
    let gx = cx + lx * cos_r - ly * sin_r;
    let gy = cy + lx * sin_r + ly * cos_r;
    quads.push(QuadInstance {
        center: [gx, gy],
        half_size: [sx * 0.5, sy * 0.5],
        uv_rect: [g.u0, g.v0, g.u1, g.v1],
        color,
        params: [rot, 0.0, 0.0, 0.0],
    });
}

pub struct SonnetFrameOut {
    pub bg_colors: [[f32; 4]; 5],
    pub bg_params: [f32; 4],
    pub post_res: [f32; 4],
    pub post_fx: [f32; 4],
    pub bloom_strength: f32,
    pub bloom_tint: [f32; 3],
}

/// Group consecutive lines into multi-line shots (mirrors VisualizerSonnet.js ce(e))
fn find_shot_range(lines: &[LyricLine], active_idx: usize) -> (usize, usize, usize) {
    let mut shot_idx = 0usize;
    let mut i = 0usize;
    while i < lines.len() {
        let start = i;
        let t0 = lines[start].start;
        let mut end = start + 1;
        while end < lines.len() && (end - start) < 2 && (lines[end].end - t0) <= 6.5 {
            if lines[end].mood != lines[start].mood {
                break;
            }
            end += 1;
        }
        if active_idx >= start && active_idx < end {
            return (start, end, shot_idx);
        }
        i = end;
        shot_idx += 1;
    }
    (active_idx, (active_idx + 1).min(lines.len()), active_idx)
}

pub fn build_sonnet_frame(
    song: &DemoSong,
    t: f32,
    audio_power: f32,
    audio_bass: f32,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> SonnetFrameOut {
    let mut active_idx = 0usize;
    for (i, line) in song.lines.iter().enumerate() {
        if t >= line.start - 0.14 {
            active_idx = i;
        }
    }

    let (shot_start_idx, shot_end_idx, shot_idx) = find_shot_range(&song.lines, active_idx);
    let shot_lines = &song.lines[shot_start_idx..shot_end_idx];
    let mood = shot_lines[0].mood;
    let shot = shot_kind_for(shot_idx, mood);
    let shot_start = shot_lines[0].start;
    let shot_end = shot_lines.last().map(|l| l.end).unwrap_or(shot_start + 3.0);
    let shot_dur = (shot_end - shot_start).max(1.0);
    let shot_prog = clamp01((t - shot_start) / shot_dur);

    // Paragraph/shot transition glitch (mono-glitch tear burst on shot entry)
    let mut glitch_amt = 0.0_f32;
    let enter_dt = t - shot_start;
    if (0.0..0.22).contains(&enter_dt) && shot_idx > 0 {
        let p = 1.0 - enter_dt / 0.22;
        glitch_amt = p * p * 0.48;
    }
    if audio_bass > 0.68 {
        glitch_amt = glitch_amt.max((audio_bass - 0.68) * 0.35);
    }

    // Folia Midnight Default (#09090b / #f4f4f5 / #71717a)
    let primary_ink = [0.957, 0.957, 0.961]; // #f4f4f5
    let secondary_ink = [0.58, 0.60, 0.66];  // #9498a8
    let accent_col = match mood {
        ParagraphMood::Chorus => [1.0, 0.92, 0.88],
        ParagraphMood::Breath => [0.84, 0.92, 1.0],
        ParagraphMood::Outro => [0.90, 0.86, 1.0],
        ParagraphMood::Verse => [0.957, 0.957, 0.961],
    };
    let cyan_ca = [0.10, 0.92, 1.0];
    let red_ca = [1.0, 0.18, 0.36];

    // Layout all segments in the current multi-line shot
    let min_dim = width.min(height);
    let base_font = (min_dim * 0.088).clamp(36.0, 88.0);
    let boxes = layout_shot_boxes(shot_lines, shot_start_idx, shot_idx, shot, width, height, base_font, atlas);

    // Gaussian-weighted camera pivot tracking active segment (sonnetMotion.js p(e, t, 0.35))
    let sigma = 0.35_f32;
    let mut max_log_w = f32::NEG_INFINITY;
    let mut log_weights = Vec::with_capacity(boxes.len());
    for b in &boxes {
        let seg = &song.lines[b.line_idx].segments[b.seg_idx];
        let dist = if t < seg.start {
            seg.start - t
        } else if t > seg.end {
            t - seg.end
        } else {
            0.0
        };
        let lw = -(dist * dist) / (2.0 * sigma * sigma);
        if lw > max_log_w {
            max_log_w = lw;
        }
        log_weights.push(lw);
    }
    let mut sum_w = 0.0_f32;
    let mut focus_x = 0.0_f32;
    let mut focus_y = 0.0_f32;
    for (b, lw) in boxes.iter().zip(log_weights.iter()) {
        let w = (lw - max_log_w).exp();
        focus_x += b.x * w;
        focus_y += b.y * w;
        sum_w += w;
    }
    if sum_w > 1e-5 {
        focus_x /= sum_w;
        focus_y /= sum_w;
    }

    // Exact sonnetMotion camera curve + breathing + beat zoom punch
    let (curve_x, curve_y, curve_scale, curve_rot) = sonnet_camera_curve(shot, shot_prog);
    let seed_phase = hash_f32(shot_idx as u32 * 37 + 11) * PI * 2.0;
    let breath_x = ((t * PI * 2.0 * 0.13 + seed_phase).sin() * 0.65
        + (t * PI * 2.0 * 0.31 + seed_phase * 1.7).sin() * 0.35)
        * width
        * 0.006;
    let breath_y = ((t * PI * 2.0 * 0.11 + seed_phase * 2.3).cos() * 0.65
        + (t * PI * 2.0 * 0.29 + seed_phase * 0.9).sin() * 0.35)
        * height
        * 0.006;
    // Official createSonnetPixiRuntime: without real smartBeat impulse, camera scale is pure smooth curve (no heartbeat pump)
    let cam_zoom_base = match shot {
        ShotKind::PosterBlocks => 1.02,
        ShotKind::QuietTableau => 1.08,
        _ => 1.14,
    };
    let cam_scale = cam_zoom_base * curve_scale;
    let cam_rot = curve_rot + ((t * 0.44 + seed_phase).sin() * 0.004);
    // Smoothly pull stage so active focus stays near center with cinematic camera pan
    let follow = 0.62_f32;
    let cx0 = width * 0.5 + curve_x * width + breath_x - focus_x * follow * cam_scale;
    let cy0 = height * 0.5 + curve_y * height + breath_y - focus_y * follow * cam_scale;

    // 1. Procedural MG wireframe background layer (thin architectural lines, 3D cubes, concentric arcs)
    draw_sonnet_mg_layer(
        quads,
        shot,
        shot_idx,
        t,
        shot_prog,
        audio_bass,
        width * 0.5 + curve_x * width * 0.35,
        height * 0.5 + curve_y * height * 0.35,
        width,
        height,
        primary_ink,
        accent_col,
    );

    // 2. Dual Giant tilted background decoration watermarks (exact sonnetDebug L412-427)
    if !matches!(shot, ShotKind::QuietTableau | ShotKind::PosterBlocks) {
        if let Some(hero) = boxes.iter().find(|b| b.role == SegmentRole::Hero) {
            let seg = &song.lines[hero.line_idx].segments[hero.seg_idx];
            let deco_p = ease_out_expo(clamp01((t - seg.start + 0.12) / 0.45));
            if deco_p > 0.01 {
                let deco_fs = (hero.font_size * 2.4).clamp(115.0, 220.0);
                let deco_x = width * 0.42 + curve_x * width * 0.22;
                let deco_y = height * 0.46 + curve_y * height * 0.22;
                let deco_rot = -0.15 + cam_rot * 0.4;
                let deco_col = [primary_ink[0], primary_ink[1], primary_ink[2], 0.070 * deco_p];
                let mut cur_x = 0.0_f32;
                let mut advs = Vec::new();
                for ch in seg.text.chars() {
                    let mut buf = [0u8; 4];
                    let s_ch = ch.encode_utf8(&mut buf);
                    let g = atlas.get_or_rasterize(s_ch, deco_fs, FontStyleKind::SansBold);
                    let a = g.advance * (deco_fs / g.bucket_px);
                    advs.push((ch.to_string(), a));
                    cur_x += a;
                }
                let mut pen = -cur_x * 0.5;
                for (ch, a) in advs {
                    let lx = pen + a * 0.5;
                    let gx = deco_x + lx * deco_rot.cos();
                    let gy = deco_y + lx * deco_rot.sin();
                    push_glyph_quad(quads, atlas, &ch, deco_fs, gx, gy, deco_rot, 1.0, deco_col, true);
                    pen += a;
                }
            }
            // Secondary counter-tilted decoration watermark at (+0.25w, +0.15h, rot +0.08)
            if boxes.len() > 1 {
                let sec_box = if boxes.last().map(|b| b.role == SegmentRole::Hero).unwrap_or(false) {
                    &boxes[0]
                } else {
                    boxes.last().unwrap()
                };
                let sec_seg = &song.lines[sec_box.line_idx].segments[sec_box.seg_idx];
                let sec_p = ease_out_expo(clamp01((t - sec_seg.start + 0.20) / 0.55));
                if sec_p > 0.01 {
                    let sfs = (hero.font_size * 1.55).clamp(76.0, 145.0);
                    let sx0 = width * 0.68 + curve_x * width * 0.16;
                    let sy0 = height * 0.66 + curve_y * height * 0.16;
                    let srot = 0.08 + cam_rot * 0.35;
                    let scol = [accent_col[0], accent_col[1], accent_col[2], 0.055 * sec_p];
                    let mut total = 0.0_f32;
                    let mut advs = Vec::new();
                    for ch in sec_seg.text.chars() {
                        let mut buf = [0u8; 4];
                        let s_ch = ch.encode_utf8(&mut buf);
                        let g = atlas.get_or_rasterize(s_ch, sfs, FontStyleKind::SansBold);
                        let a = g.advance * (sfs / g.bucket_px);
                        advs.push((ch.to_string(), a));
                        total += a;
                    }
                    let mut pen = -total * 0.5;
                    for (ch, a) in advs {
                        let lx = pen + a * 0.5;
                        push_glyph_quad(quads, atlas, &ch, sfs, sx0 + lx * srot.cos(), sy0 + lx * srot.sin(), srot, 1.0, scol, true);
                        pen += a;
                    }
                }
            }
        }
    }

    // 3. Emit each placed segment with exact createSonnetPixiRuntime per-glyph animation, CA, ghosts, halo, guide
    let cos_cam = cam_rot.cos();
    let sin_cam = cam_rot.sin();
    for b in &boxes {
        let seg = &song.lines[b.line_idx].segments[b.seg_idx];
        let seg_active = t >= seg.start && t <= seg.end + 0.25;
        let seg_enter = clamp01((t - seg.start + 0.04) / 0.28);

        let rx = b.x * cam_scale;
        let ry = b.y * cam_scale;
        let bx = cx0 + rx * cos_cam - ry * sin_cam + curve_x * width * b.z_depth * 1.4;
        let by = cy0 + rx * sin_cam + ry * cos_cam + curve_y * height * b.z_depth * 1.4;
        let brot = b.rot + cam_rot;
        let depth_scale = 1.0 + b.z_depth * 0.35;

        // Poster block accent bar / inverse card
        if b.inverse_block && seg_enter > 0.01 {
            let pop = ease_out_expo(seg_enter);
            quads.push(QuadInstance {
                center: [bx, by],
                half_size: [b.w * cam_scale * 0.56 * pop, b.h * cam_scale * 0.58 * pop],
                uv_rect: [6.0, 0.0, 0.0, 0.0],
                color: [primary_ink[0], primary_ink[1], primary_ink[2], 0.94 * seg_enter],
                params: [brot, 1.0, 0.0, 0.0],
            });
        }

        // Exact sonnetDebug `he()` animated 4-edge corner-gap wireframe `frameDecor` (40% probability)
        let fd_hash = hash_f32((b.line_idx as u32).wrapping_mul(131) ^ (b.seg_idx as u32).wrapping_mul(977) ^ 0x51A7);
        if fd_hash < 0.44 && !b.inverse_block && t >= seg.start - 0.05 {
            let fp = clamp01((t - seg.start) / (seg.end - seg.start).max(0.35));
            let pad = (b.font_size * 0.22).clamp(8.0, 20.0) * cam_scale;
            let hw = b.w * cam_scale * 0.5 + pad;
            let hh = b.h * cam_scale * 0.5 + pad;
            let gap = (hw.min(hh) * 0.34).clamp(6.0, 28.0);
            let fcol = [primary_ink[0], primary_ink[1], primary_ink[2], 0.42 * ease_out_expo((fp * 2.5).min(1.0))];
            let stroke_w = (b.font_size * 0.028).clamp(1.2, 2.2);
            let cr = brot.cos();
            let sr = brot.sin();
            let xf = |lx: f32, ly: f32| (bx + lx * cr - ly * sr, by + lx * sr + ly * cr);
            let edges = [
                ((-hw + gap, -hh), (hw - gap, -hh)),
                ((hw, -hh + gap), (hw, hh - gap)),
                ((hw - gap, hh), (-hw + gap, hh)),
                ((-hw, hh - gap), (-hw, -hh + gap)),
            ];
            for (ei, &(p0, p1)) in edges.iter().enumerate() {
                let ep = ease_out_expo(clamp01((fp - ei as f32 * 0.14) / 0.38));
                if ep > 0.01 {
                    let (ax, ay) = xf(p0.0, p0.1);
                    let (ex, ey) = xf(p0.0 + (p1.0 - p0.0) * ep, p0.1 + (p1.1 - p0.1) * ep);
                    push_line(quads, ax, ay, ex, ey, stroke_w, fcol);
                }
            }
        }

        // Active segment targeting guide (hairline underline + corner brackets)
        if seg_active {
            let gp = clamp01((t - seg.start) / (seg.end - seg.start).max(0.15));
            let ga = (gp * PI).sin() * 0.55;
            let hw = b.w * cam_scale * 0.52;
            let hh = b.h * cam_scale * 0.56;
            let guide_col = [accent_col[0], accent_col[1], accent_col[2], ga];
            push_line(quads, bx - hw, by + hh, bx + hw * (gp * 2.0 - 1.0).clamp(-1.0, 1.0), by + hh, 2.0, guide_col);
            let tick = 10.0;
            push_line(quads, bx - hw, by - hh, bx - hw + tick, by - hh, 1.5, guide_col);
            push_line(quads, bx - hw, by - hh, bx - hw, by - hh + tick, 1.5, guide_col);
            push_line(quads, bx + hw, by + hh, bx + hw - tick, by + hh, 1.5, guide_col);
            push_line(quads, bx + hw, by + hh, bx + hw, by + hh - tick, 1.5, guide_col);
        }

        // Per-glyph kinetic animation (exact createSonnetPixiRuntime L1697-1708)
        let n_chars = seg.chars.len().max(1);
        let bold = b.role != SegmentRole::Support;
        let fs = b.font_size;
        let mut cursor = 0.0_f32;
        let mut advances = Vec::with_capacity(n_chars);
        for ct in &seg.chars {
            let adv = if b.vertical {
                fs * 1.04
            } else {
                let st = if bold { FontStyleKind::SansBold } else { FontStyleKind::SerifRegular };
                let g = atlas.get_or_rasterize(&ct.ch, fs, st);
                g.advance * (fs / g.bucket_px)
            };
            advances.push(adv);
            cursor += adv;
        }

        let mut pen = -cursor * 0.5;
        for (ci, ct) in seg.chars.iter().enumerate() {
            let adv = advances[ci];
            let local_x = if b.vertical { 0.0 } else { pen + adv * 0.5 };
            let local_y = if b.vertical { pen + adv * 0.5 } else { 0.0 };
            pen += adv;

            if t < ct.start - 0.02 {
                continue;
            }
            let settle_dur = (ct.end - ct.start).max(0.14).min(0.32);
            let s = ease_out_expo(clamp01((t - ct.start) / settle_dur));
            let inv_s = 1.0 - s;

            let g_alpha = 0.16 + s * 0.84;
            let g_scale = if b.role == SegmentRole::Hero && shot == ShotKind::TypeImpact {
                (0.52 + s * 0.48) * cam_scale * depth_scale
            } else {
                (0.86 + s * 0.14) * cam_scale * depth_scale
            };

            let lx = local_x * cam_scale + b.enter_x * inv_s;
            let ly = local_y * cam_scale + b.enter_y * inv_s;
            let gx = bx + lx * brot.cos() - ly * brot.sin();
            let gy = by + lx * brot.sin() + ly * brot.cos();
            let grot = brot + b.entry_rot * inv_s;

            // Ghost afterimages flying outward on onset (L1705-1707)
            let ghost_dur = 0.36_f32;
            let ge = (t - ct.start) / ghost_dur;
            if ge > 0.0 && ge < 1.0 && b.role != SegmentRole::Support {
                let ga = if ge <= 0.2 { ge / 0.2 } else { (1.0 - (ge - 0.2) / 0.8).powi(2) } * 0.26;
                let gdist = (1.0 - (1.0 - ge).powi(3)) * fs * 0.42;
                let gcol = [accent_col[0], accent_col[1], accent_col[2], ga];
                push_glyph_quad(quads, atlas, &ct.ch, fs, gx - gdist, gy - gdist * 0.35, grot, g_scale, gcol, bold);
                push_glyph_quad(quads, atlas, &ct.ch, fs, gx + gdist, gy + gdist * 0.35, grot, g_scale, gcol, bold);
            }

            // Per-glyph Chromatic Aberration split (L1702-1703)
            let ca_base = if b.role == SegmentRole::Hero { 7.5 } else { 4.2 };
            let ca_off = ca_base * (1.0 - ease_in_out_cubic(s) * 0.80);
            if ca_off > 0.4 && !b.inverse_block {
                push_glyph_quad(
                    quads, atlas, &ct.ch, fs, gx - ca_off, gy + ca_off * 0.5, grot, g_scale,
                    [cyan_ca[0], cyan_ca[1], cyan_ca[2], g_alpha * 0.46], bold,
                );
                push_glyph_quad(
                    quads, atlas, &ct.ch, fs, gx + ca_off, gy - ca_off * 0.5, grot, g_scale,
                    [red_ca[0], red_ca[1], red_ca[2], g_alpha * 0.46], bold,
                );
            }

            // Per-glyph HDR halo glow (L1699)
            if b.role == SegmentRole::Hero && !b.inverse_block {
                let halo_a = (1.0 - s * 0.32) * 0.24;
                push_glyph_quad(
                    quads, atlas, &ct.ch, fs, gx, gy, grot, g_scale * (1.08 - s * 0.08),
                    [accent_col[0] * 1.4, accent_col[1] * 1.4, accent_col[2] * 1.4, halo_a], bold,
                );
            }

            // Main glyph
            let main_col = if b.inverse_block {
                [0.04, 0.04, 0.05, g_alpha]
            } else if b.role == SegmentRole::Hero {
                [primary_ink[0] * 1.15, primary_ink[1] * 1.15, primary_ink[2] * 1.15, g_alpha]
            } else if b.role == SegmentRole::SemiHero {
                [primary_ink[0], primary_ink[1], primary_ink[2], g_alpha * 0.92]
            } else {
                [secondary_ink[0], secondary_ink[1], secondary_ink[2], g_alpha * 0.85]
            };
            push_glyph_quad(quads, atlas, &ct.ch, fs, gx, gy, grot, g_scale, main_col, bold);
        }
    }

    // 4. Full outer frame (`outerFrameMode: 'full'`) + upcoming subtitle overlay
    let upcoming_text = song.lines.get(shot_end_idx).map(|l| l.full_text.as_str());
    draw_sonnet_outer_frame(quads, atlas, width, height, shot_prog, upcoming_text, primary_ink, accent_col);

    // Midnight Default (#09090b) subtle dark latent palette
    let bg_colors = match mood {
        ParagraphMood::Chorus => [
            [0.032, 0.032, 0.044, 1.0],
            [0.075, 0.045, 0.095, 1.0],
            [0.045, 0.055, 0.115, 1.0],
            [0.095, 0.048, 0.078, 1.0],
            [0.035, 0.035, 0.050, 1.0],
        ],
        ParagraphMood::Breath => [
            [0.026, 0.030, 0.045, 1.0],
            [0.042, 0.068, 0.108, 1.0],
            [0.034, 0.048, 0.082, 1.0],
            [0.052, 0.082, 0.115, 1.0],
            [0.028, 0.032, 0.048, 1.0],
        ],
        ParagraphMood::Outro => [
            [0.028, 0.028, 0.042, 1.0],
            [0.065, 0.048, 0.105, 1.0],
            [0.040, 0.045, 0.085, 1.0],
            [0.055, 0.042, 0.092, 1.0],
            [0.030, 0.030, 0.044, 1.0],
        ],
        ParagraphMood::Verse => [
            [0.030, 0.030, 0.042, 1.0],
            [0.058, 0.052, 0.095, 1.0],
            [0.040, 0.062, 0.098, 1.0],
            [0.072, 0.055, 0.088, 1.0],
            [0.032, 0.032, 0.044, 1.0],
        ],
    };

    // Original Folia sonnetTuning default has postProcessEnabled: false (crisp straight editorial lines,
    // no fisheye barrel distortion or halftone smear; only mono-glitch fires on shot transitions).
    SonnetFrameOut {
        bg_colors,
        bg_params: [0.42 + audio_power * 0.16, 0.30, 0.18, 0.0],
        post_res: [width, height, 0.0, 0.0],
        post_fx: [0.0, 0.24, glitch_amt, (t * 24.0).floor()],
        bloom_strength: 0.24 + audio_power * 0.10,
        bloom_tint: [0.95, 0.96, 1.0],
    }
}

fn layout_shot_boxes(
    shot_lines: &[LyricLine],
    shot_start_idx: usize,
    shot_idx: usize,
    shot: ShotKind,
    width: f32,
    height: f32,
    base_font: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<PlacedBox> {
    let mut out = Vec::new();
    let mut all_segs: Vec<(usize, usize)> = Vec::new();
    for (li, line) in shot_lines.iter().enumerate() {
        for si in 0..line.segments.len() {
            if !line.segments[si].text.trim().is_empty() {
                all_segs.push((shot_start_idx + li, si));
            }
        }
    }
    if all_segs.is_empty() {
        return out;
    }

    // Exact sonnetDebug hero selection & variant indices (T, E, D, O)
    let mut hero_i = 0usize;
    let mut best_score = 0usize;
    let mut char_sum = 0usize;
    for (idx, &(li, si)) in all_segs.iter().enumerate() {
        let seg = &shot_lines[li - shot_start_idx].segments[si];
        char_sum += seg.text.trim().chars().count().max(1);
        let sc = seg.chars.len() + if seg.is_keyword { 4 } else { 0 };
        if sc > best_score {
            best_score = sc;
            hero_i = idx;
        }
    }
    let c_seed = char_sum + all_segs.len() + shot_idx;
    let var_t = c_seed % 5; // editorial-column sub-variant (0..4)
    let var_e = c_seed % 3; // tracking-ribbon sub-variant (0..2)
    let var_d = c_seed % 4; // quiet-tableau sub-variant (0..3)
    let var_o = c_seed % 3; // fragment-collage sub-variant (0..2)

    // Exact createSonnetPixiRuntime baseFontSize: clamp(24, 112, w / max(7, wordCount*2.15) * mult)
    let word_count = all_segs.len().max(1) as f32;
    let kind_mult = match shot {
        ShotKind::TypeImpact => 1.55,
        ShotKind::QuietTableau => 0.82,
        _ => 1.0,
    };
    let eff_base = (width / (word_count * 2.15).max(7.0) * kind_mult)
        .clamp(24.0, 96.0)
        .min(base_font * 1.15);

    let flow_gap = (eff_base * 0.35).clamp(16.0, 40.0);
    let stack_gap = (flow_gap * 1.35).max(24.0);

    // 1. Measure all boxes with exact sonnetDebug role scales
    for (idx, &(li, si)) in all_segs.iter().enumerate() {
        let seg = &shot_lines[li - shot_start_idx].segments[si];
        let role = if idx == hero_i {
            SegmentRole::Hero
        } else if idx + 1 == hero_i || hero_i + 1 == idx {
            SegmentRole::SemiHero
        } else {
            SegmentRole::Support
        };
        let is_cjk_seg = seg.text.chars().any(is_cjk);
        let is_hero_or_semi = role != SegmentRole::Support;
        let (hero_sc, sup_sc, want_vert): (f32, f32, bool) = match shot {
            ShotKind::EditorialColumn => match var_t {
                3 => (3.4, 1.25, false),
                4 => (3.8, 1.20, is_hero_or_semi),
                2 => (3.0, 1.18, false),
                _ => (3.6, 1.18, is_hero_or_semi),
            },
            ShotKind::TypeImpact => (4.4, 1.38, false),
            ShotKind::FragmentCollage => (3.0, 1.28, role == SegmentRole::SemiHero || idx % 4 == 0),
            ShotKind::TrackingRibbon => (3.2, 1.38, false),
            ShotKind::MaskReveal => (3.9, 1.45, is_hero_or_semi),
            ShotKind::PosterBlocks => (3.8, 1.15, false),
            ShotKind::QuietTableau => (2.8, 1.15, is_hero_or_semi && (var_d == 0 || var_d == 1)),
        };
        let scale_mult = match role {
            SegmentRole::Hero => hero_sc,
            SegmentRole::SemiHero => (sup_sc * 1.35).max(hero_sc * 0.72),
            SegmentRole::Support => sup_sc,
        };
        let vertical = want_vert && is_cjk_seg;
        let rot = if want_vert && !is_cjk_seg && seg.chars.len() > 1 { PI * 0.5 } else { 0.0 };
        let mut fs = (eff_base * scale_mult).clamp(24.0, 148.0);
        let bold = role != SegmentRole::Support;

        let mut total_adv = 0.0_f32;
        for ct in &seg.chars {
            total_adv += if vertical {
                fs * 0.92
            } else {
                let st = if bold { FontStyleKind::SansBold } else { FontStyleKind::SerifRegular };
                let g = atlas.get_or_rasterize(&ct.ch, fs, st);
                g.advance * (fs / g.bucket_px)
            };
        }
        let mut w = if vertical { fs * 1.12 } else { total_adv.max(fs) };
        let mut h = if vertical { total_adv.max(fs) } else { fs * 1.18 };
        // Fit individual box inside 82% viewport (exact sonnetDebug L386)
        let fit = (width * 0.82 / w.max(1.0)).min(height * 0.82 / h.max(1.0)).min(1.0);
        fs *= fit;
        w *= fit;
        h *= fit;

        out.push(PlacedBox {
            line_idx: li,
            seg_idx: si,
            role,
            x: 0.0,
            y: 0.0,
            w,
            h,
            font_size: fs,
            vertical,
            rot,
            enter_x: 0.0,
            enter_y: 0.0,
            entry_rot: if idx % 2 == 0 { -1.0 } else { 1.0 } * if role != SegmentRole::Support { 0.055 } else { 0.035 },
            z_depth: match role {
                SegmentRole::Hero => 0.12,
                SegmentRole::SemiHero => 0.0,
                SegmentRole::Support => -0.10,
            },
            inverse_block: shot == ShotKind::PosterBlocks && role == SegmentRole::Hero,
        });
    }

    // 2. Exact sonnetDebug auto-fit loop `N()` over [1.0, 0.92, 0.84, 0.76, 0.68, 0.60, 0.52]
    let orig: Vec<(f32, f32, f32)> = out.iter().map(|b| (b.font_size, b.w, b.h)).collect();
    let lim_x = width * 0.48;
    let lim_y = height * 0.46;
    for &shrink in &[1.0_f32, 0.92, 0.84, 0.76, 0.68, 0.60, 0.52] {
        for (b, &(fs0, w0, h0)) in out.iter_mut().zip(orig.iter()) {
            b.font_size = fs0 * shrink;
            b.w = w0 * shrink;
            b.h = h0 * shrink;
        }
        apply_exact_sonnet_layout(&mut out, hero_i, shot, var_t, var_e, var_d, var_o, width, height, flow_gap, stack_gap, shrink);
        if out.iter().all(|b| b.x.abs() + b.w * 0.5 <= lim_x + 0.5 && b.y.abs() + b.h * 0.5 <= lim_y + 0.5) {
            break;
        }
    }
    if let Some(hero) = out.get_mut(hero_i) {
        hero.enter_x = 0.0;
        hero.enter_y = height * 0.15;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn apply_exact_sonnet_layout(
    boxes: &mut [PlacedBox],
    hero_i: usize,
    shot: ShotKind,
    var_t: usize,
    var_e: usize,
    var_d: usize,
    var_o: usize,
    width: f32,
    height: f32,
    flow_gap: f32,
    stack_gap: f32,
    shrink: f32,
) {
    let n = boxes.len();
    if n == 0 {
        return;
    }
    match shot {
        // Exact `te()` — Quiet Tableau (vertical stack above/below hero with column wrap)
        ShotKind::QuietTableau => {
            let lim_y = height * 0.46;
            boxes[hero_i].x = 0.0;
            boxes[hero_i].y = if var_d == 2 || var_d == 3 { 0.0 } else { -height * 0.10 };
            let col_step = boxes.iter().map(|b| b.w).fold(0.0_f32, f32::max) + stack_gap + if var_d == 3 { 70.0 } else { 0.0 };
            let (hx, hy, hw, hh) = (boxes[hero_i].x, boxes[hero_i].y, boxes[hero_i].w, boxes[hero_i].h);
            let mut col = 0.0_f32;
            let mut f = hy - hh * 0.5 - stack_gap;
            for idx in (0..hero_i).rev() {
                let bh = boxes[idx].h;
                if f - bh < -lim_y { col += 1.0; f = lim_y; }
                let ux = if var_d == 1 { hx - hw * 0.5 + boxes[idx].w * 0.5 } else if var_d == 3 { hx + if idx % 2 == 0 { 35.0 } else { -35.0 } } else { hx };
                boxes[idx].x = ux + col * col_step;
                boxes[idx].y = f - bh * 0.5;
                f -= bh + stack_gap;
                boxes[idx].enter_x = if var_d == 1 { 20.0 } else { 0.0 };
                boxes[idx].enter_y = if var_d == 1 { 0.0 } else { 20.0 };
            }
            col = 0.0;
            f = hy + hh * 0.5 + stack_gap;
            for idx in (hero_i + 1)..n {
                let bh = boxes[idx].h;
                if f + bh > lim_y { col += 1.0; f = -lim_y; }
                let ux = if var_d == 1 { hx - hw * 0.5 + boxes[idx].w * 0.5 } else if var_d == 3 { hx + if idx % 2 == 0 { 35.0 } else { -35.0 } } else { hx };
                boxes[idx].x = ux - col * col_step;
                boxes[idx].y = f + bh * 0.5;
                f += bh + stack_gap;
                boxes[idx].enter_x = if var_d == 1 { -20.0 } else { 0.0 };
                boxes[idx].enter_y = if var_d == 1 { 0.0 } else { -20.0 };
            }
        }
        // Exact `P()` — Tracking Ribbon (horizontal ribbon radiating left/right from hero)
        ShotKind::TrackingRibbon => {
            boxes[hero_i].x = 0.0;
            boxes[hero_i].y = 0.0;
            let (hx, hy, hw, hh) = (boxes[hero_i].x, boxes[hero_i].y, boxes[hero_i].w, boxes[hero_i].h);
            let mut s = hx - hw * 0.5 - flow_gap;
            for idx in (0..hero_i).rev() {
                let (bw, bh) = (boxes[idx].w, boxes[idx].h);
                boxes[idx].x = s - bw * 0.5;
                boxes[idx].y = match var_e {
                    1 => hy + hh * 0.5 - bh * 0.5,
                    2 => hy - hh * 0.5 + bh * 0.5,
                    _ => hy + if idx % 2 == 0 { 10.0 } else { -10.0 },
                };
                s -= bw + flow_gap;
                boxes[idx].enter_x = 30.0;
                boxes[idx].enter_y = 0.0;
            }
            s = hx + hw * 0.5 + flow_gap;
            for idx in (hero_i + 1)..n {
                let (bw, bh) = (boxes[idx].w, boxes[idx].h);
                boxes[idx].x = s + bw * 0.5;
                boxes[idx].y = match var_e {
                    1 => hy + hh * 0.5 - bh * 0.5,
                    2 => hy - hh * 0.5 + bh * 0.5,
                    _ => hy + if idx % 2 == 0 { 10.0 } else { -10.0 },
                };
                s += bw + flow_gap;
                boxes[idx].enter_x = -30.0;
                boxes[idx].enter_y = 0.0;
            }
        }
        // Exact `F()` — Editorial Column (asymmetric magazine column flanked by hero)
        ShotKind::EditorialColumn => {
            if var_t == 0 || var_t == 4 {
                boxes[hero_i].x = -width * 0.15;
                boxes[hero_i].y = 0.0;
                let (hx, hy, hw, hh) = (boxes[hero_i].x, boxes[hero_i].y, boxes[hero_i].w, boxes[hero_i].h);
                let mut e = hy - hh * 0.5 + stack_gap * 0.5;
                for idx in 0..hero_i {
                    let (bw, bh) = (boxes[idx].w, boxes[idx].h);
                    boxes[idx].x = hx + hw * 0.5 + flow_gap + bw * 0.5;
                    boxes[idx].y = e + bh * 0.5;
                    e += bh + stack_gap;
                    boxes[idx].enter_x = -20.0;
                }
                e = hy - hh * 0.5 + stack_gap * 0.5;
                for idx in (hero_i + 1)..n {
                    let (bw, bh) = (boxes[idx].w, boxes[idx].h);
                    boxes[idx].x = hx - hw * 0.5 - flow_gap - bw * 0.5;
                    boxes[idx].y = e + bh * 0.5;
                    e += bh + stack_gap;
                    boxes[idx].enter_x = 20.0;
                }
            } else {
                // Editorial right-aligned vertical cascade (`T === 1`)
                let anchor_x = width * 0.28;
                let lim_y = height * 0.46;
                let col_w = boxes.iter().map(|b| b.w).fold(0.0_f32, f32::max) + stack_gap;
                let mut col = 0.0_f32;
                let mut cur_y = -lim_y;
                for b in boxes.iter_mut() {
                    if cur_y + b.h > lim_y { col += 1.0; cur_y = -lim_y; }
                    b.x = anchor_x - col * col_w - b.w * 0.5;
                    b.y = cur_y + b.h * 0.5;
                    cur_y += b.h + stack_gap;
                    b.enter_x = 20.0;
                }
            }
        }
        // Exact `I()` — Fragment Collage (non-overlapping golden-spiral orbital placement around hero!)
        ShotKind::FragmentCollage => {
            boxes[hero_i].x = 0.0;
            boxes[hero_i].y = 0.0;
            let (hw, hh) = (boxes[hero_i].w, boxes[hero_i].h);
            let base_r = hw.hypot(hh) * 0.5 + stack_gap;
            let mut placed_rects: Vec<(f32, f32, f32, f32)> = vec![(-hw * 0.5, hw * 0.5, -hh * 0.5, hh * 0.5)];
            let mut g_ang = PI * 0.25;
            let mut p_idx = 0usize;
            for idx in 0..n {
                if idx == hero_i { continue; }
                let (bw, bh) = (boxes[idx].w, boxes[idx].h);
                let extra = match var_o {
                    1 => (35.0 + (p_idx as f32 / (n.max(2) - 1) as f32) * 150.0) * shrink,
                    2 => (if p_idx % 2 == 1 { 140.0 } else { 50.0 }) * shrink,
                    _ => (45.0 + ((p_idx * 23) % 90) as f32) * shrink,
                };
                p_idx += 1;
                let mut rad = base_r + extra;
                let mut ang = g_ang;
                let mut found = false;
                for ring in 0..10 {
                    for _ in 0..90 {
                        let cx = ang.cos() * rad;
                        let cy = ang.sin() * rad * 0.65;
                        let cand = (cx - bw * 0.5, cx + bw * 0.5, cy - bh * 0.5, cy + bh * 0.5);
                        let ok = placed_rects.iter().all(|&(l, r, t, b)| {
                            (l - cand.1).max(cand.0 - r).max((t - cand.3).max(cand.2 - b)) >= flow_gap
                        });
                        if ok {
                            placed_rects.push(cand);
                            boxes[idx].x = cx;
                            boxes[idx].y = cy;
                            boxes[idx].enter_x = -ang.cos() * 60.0;
                            boxes[idx].enter_y = -ang.sin() * 60.0;
                            found = true;
                            break;
                        }
                        ang += 0.14;
                    }
                    if found { break; }
                    rad += (36.0 + ring as f32 * 12.0) * shrink;
                }
                g_ang = ang + 0.08;
            }
        }
        // Exact `ne()` — Type Impact / Mask Reveal / Poster Blocks (4-quadrant cross around hero!)
        ShotKind::TypeImpact | ShotKind::MaskReveal | ShotKind::PosterBlocks => {
            boxes[hero_i].x = 0.0;
            boxes[hero_i].y = 0.0;
            let (hx, hy, hw, hh) = (boxes[hero_i].x, boxes[hero_i].y, boxes[hero_i].w, boxes[hero_i].h);
            let s_split = hero_i / 2;
            let rem = n - 1 - hero_i;
            let r_split = (rem + 1) / 2;
            // Left of hero
            let mut c = hx - hw * 0.5 - stack_gap;
            for idx in (s_split..hero_i).rev() {
                let bw = boxes[idx].w;
                boxes[idx].x = c - bw * 0.5;
                boxes[idx].y = hy + if idx % 2 == 0 { 10.0 } else { -10.0 };
                c -= bw + flow_gap;
                boxes[idx].enter_x = -30.0;
            }
            // Above hero
            let mut d = hy - hh * 0.5 - stack_gap;
            for idx in (0..s_split).rev() {
                let bh = boxes[idx].h;
                boxes[idx].x = hx + if idx % 2 == 0 { 15.0 } else { -15.0 };
                boxes[idx].y = d - bh * 0.5;
                d -= bh + stack_gap;
                boxes[idx].enter_y = -30.0;
            }
            // Right of hero
            c = hx + hw * 0.5 + stack_gap;
            for idx in (hero_i + 1)..=(hero_i + r_split).min(n - 1) {
                let bw = boxes[idx].w;
                boxes[idx].x = c + bw * 0.5;
                boxes[idx].y = hy + if idx % 2 == 0 { 10.0 } else { -10.0 };
                c += bw + flow_gap;
                boxes[idx].enter_x = 30.0;
            }
            // Below hero
            d = hy + hh * 0.5 + stack_gap;
            for idx in (hero_i + r_split + 1)..n {
                let bh = boxes[idx].h;
                boxes[idx].x = hx + if idx % 2 == 0 { 15.0 } else { -15.0 };
                boxes[idx].y = d + bh * 0.5;
                d += bh + stack_gap;
                boxes[idx].enter_y = 30.0;
            }
        }
    }
}

fn draw_iso_cube(
    quads: &mut Vec<QuadInstance>,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    col: [f32; 3],
    alpha: f32,
) {
    let l = cx - w * 0.5;
    let r = cx + w * 0.5;
    let t = cy - h * 0.5;
    let b = cy + h * 0.5;
    // Translucent front & depth planes + crisp wireframe edges (mirrors Ke())
    quads.push(QuadInstance {
        center: [cx, cy],
        half_size: [w * 0.5, h * 0.5],
        uv_rect: [6.0, 0.0, 0.0, 0.0],
        color: [col[0], col[1], col[2], alpha * 0.14],
        params: [0.0, 1.0, 0.0, 0.0],
    });
    let wc = [col[0], col[1], col[2], alpha * 0.72];
    let dc = [col[0], col[1], col[2], alpha * 0.45];
    // Front face
    push_line(quads, l, t, r, t, 1.3, wc);
    push_line(quads, r, t, r, b, 1.3, wc);
    push_line(quads, r, b, l, b, 1.3, wc);
    push_line(quads, l, b, l, t, 1.3, wc);
    // Back/extruded face
    push_line(quads, l + dx, t + dy, r + dx, t + dy, 1.1, dc);
    push_line(quads, r + dx, t + dy, r + dx, b + dy, 1.1, dc);
    push_line(quads, l, t, l + dx, t + dy, 1.1, dc);
    push_line(quads, r, t, r + dx, t + dy, 1.1, dc);
    push_line(quads, r, b, r + dx, b + dy, 1.1, dc);
}

fn draw_sonnet_mg_layer(
    quads: &mut Vec<QuadInstance>,
    shot: ShotKind,
    shot_idx: usize,
    t: f32,
    shot_prog: f32,
    audio_bass: f32,
    cx: f32,
    cy: f32,
    width: f32,
    height: f32,
    ink: [f32; 3],
    accent: [f32; 3],
) {
    let min_dim = width.min(height);
    let reveal = ease_out_expo((shot_prog * 2.8).min(1.0));

    // 1. Editorial 6x4 Swiss grid + bold architectural inner frame (createSonnetPixiRuntime L722-745)
    if matches!(shot, ShotKind::EditorialColumn | ShotKind::PosterBlocks | ShotKind::QuietTableau) {
        let grid_col = [ink[0], ink[1], ink[2], 0.10 * reveal];
        for i in 1..=6 {
            let x = width * (i as f32 / 7.0);
            push_line(quads, x, 0.0, x, height, 1.0, grid_col);
        }
        for i in 1..=4 {
            let y = height * (i as f32 / 5.0);
            push_line(quads, 0.0, y, width, y, 1.0, grid_col);
        }
        let fx0 = width * 0.20;
        let fy0 = height * 0.20;
        let fx1 = width * 0.80;
        let fy1 = height * 0.80;
        let fcol = [ink[0], ink[1], ink[2], 0.24 * reveal];
        push_line(quads, fx0, fy0, fx1, fy0, 2.2, fcol);
        push_line(quads, fx1, fy0, fx1, fy1, 2.2, fcol);
        push_line(quads, fx1, fy1, fx0, fy1, 2.2, fcol);
        push_line(quads, fx0, fy1, fx0, fy0, 2.2, fcol);
    }

    // 2. 3D Extruded Isometric Cubes `Ke()` (createSonnetPixiRuntime L697-700)
    if matches!(shot, ShotKind::TypeImpact | ShotKind::FragmentCollage | ShotKind::MaskReveal) {
        let p = min_dim * 0.36;
        let dir = if shot_idx % 2 == 0 { 1.0 } else { -1.0 };
        let pop = 0.82 + 0.18 * reveal + audio_bass * 0.06;
        draw_iso_cube(quads, cx + p * 0.35 * dir, cy + p * 0.05, p * 0.56 * pop, p * 0.64 * pop, p * 0.20 * dir, -p * 0.14, accent, 0.28 * reveal);
        draw_iso_cube(quads, cx - p * 0.72 * dir, cy + p * 0.30, p * 0.26 * pop, p * 0.36 * pop, p * 0.11 * dir, -p * 0.08, ink, 0.22 * reveal);
        draw_iso_cube(quads, cx + p * 0.84 * dir, cy - p * 0.38, p * 0.19 * pop, p * 0.24 * pop, p * 0.08 * dir, -p * 0.06, ink, 0.18 * reveal);
    }

    // 3. Official createSonnetPixiRuntime Sacred Geometry (Flower of Life t===13, Mandala t===12, Lunar Stars t===11)
    let r_base = min_dim * (0.125 + audio_bass * 0.010);
    let ring_rot = t * 0.08;
    match (shot_idx + shot as usize) % 4 {
        0 => {
            // Flower of Life (t === 13): central ring + 6 inner petals + 12 outer tangent rings + double halo + 12 spokes
            let e = r_base * 0.85;
            push_ring(quads, cx, cy, e, 1.5, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.30 * reveal]);
            for n in 0..6 {
                let a = (n as f32 / 6.0) * PI * 2.0 + ring_rot * 0.5;
                push_ring(quads, cx + a.cos() * e, cy + a.sin() * e, e, 1.3, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.18 * reveal]);
            }
            for n in 0..12 {
                let a = (n as f32 / 12.0) * PI * 2.0 + ring_rot * 0.5;
                let rr = if n % 2 == 0 { e * 2.0 } else { e * 1.73205 };
                push_ring(quads, cx + a.cos() * rr, cy + a.sin() * rr, e, 1.0, 0.0, PI * 2.0, 0.0, [accent[0], accent[1], accent[2], 0.10 * reveal]);
            }
            push_ring(quads, cx, cy, e * 3.0, 1.6, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.20 * reveal]);
            push_ring(quads, cx, cy, e * 3.12, 1.0, 0.0, PI * 2.0, 0.0, [accent[0], accent[1], accent[2], 0.09 * reveal]);
            for k in 0..12 {
                let ang = (k as f32 / 12.0) * PI * 2.0 + ring_rot;
                push_line(quads, cx + ang.cos() * e * 0.5, cy + ang.sin() * e * 0.5, cx + ang.cos() * e * 3.0, cy + ang.sin() * e * 3.0, 1.0, [accent[0], accent[1], accent[2], 0.06 * reveal]);
            }
        }
        1 => {
            // Concentric Double Orbit Ring + 12 Radial Spokes + 4-Point Diamond Stars (t === 11)
            push_ring(quads, cx, cy, r_base * 2.35, 2.0, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.22 * reveal]);
            push_ring(quads, cx, cy, r_base * 2.52, 1.2, 0.0, PI * 2.0, 0.0, [accent[0], accent[1], accent[2], 0.12 * reveal]);
            for k in 0..12 {
                let ang = (k as f32 / 12.0) * PI * 2.0 + ring_rot;
                push_line(
                    quads,
                    cx + ang.cos() * r_base * 1.45,
                    cy + ang.sin() * r_base * 1.45,
                    cx + ang.cos() * r_base * 2.35,
                    cy + ang.sin() * r_base * 2.35,
                    1.0,
                    [ink[0], ink[1], ink[2], 0.09 * reveal],
                );
            }
            for &(dx, dy, sr) in &[(-1.25_f32, -1.55_f32, 14.0_f32), (1.55, -0.95, 10.0), (-0.65, 1.55, 17.0)] {
                let sx = cx + dx * r_base;
                let sy = cy + dy * r_base;
                quads.push(QuadInstance {
                    center: [sx, sy],
                    half_size: [sr, sr],
                    uv_rect: [0.0; 4],
                    color: [ink[0], ink[1], ink[2], 0.65 * reveal],
                    params: [ring_rot * 0.4, 4.0, 0.0, 0.0],
                });
            }
        }
        2 => {
            // 12-Petal Mandala + Satellite Orbitals (t === 12)
            let p_rad = r_base * 2.1;
            push_ring(quads, cx, cy, p_rad * 0.14, 2.0, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.45 * reveal]);
            for ring_i in 0..3 {
                let petals = 8 + ring_i * 4;
                let rad = p_rad * (0.95 - ring_i as f32 * 0.22);
                let alpha = (0.34 - ring_i as f32 * 0.08) * reveal;
                for k in 0..petals {
                    let a = (k as f32 / petals as f32) * PI * 2.0 + ring_rot * (if ring_i % 2 == 0 { 1.0 } else { -0.7 });
                    let tip_x = cx + a.cos() * rad;
                    let tip_y = cy + a.sin() * rad;
                    let side_a = a + 0.16;
                    let side_b = a - 0.16;
                    let mid_r = rad * 0.56;
                    push_line(quads, cx, cy, cx + side_a.cos() * mid_r, cy + side_a.sin() * mid_r, 1.0, [ink[0], ink[1], ink[2], alpha]);
                    push_line(quads, cx + side_a.cos() * mid_r, cy + side_a.sin() * mid_r, tip_x, tip_y, 1.0, [ink[0], ink[1], ink[2], alpha]);
                    push_line(quads, cx, cy, cx + side_b.cos() * mid_r, cy + side_b.sin() * mid_r, 1.0, [ink[0], ink[1], ink[2], alpha]);
                    push_line(quads, cx + side_b.cos() * mid_r, cy + side_b.sin() * mid_r, tip_x, tip_y, 1.0, [ink[0], ink[1], ink[2], alpha]);
                }
            }
            push_ring(quads, cx, cy, p_rad * 1.18, 1.2, 0.0, PI * 2.0, 0.0, [accent[0], accent[1], accent[2], 0.20 * reveal]);
        }
        _ => {
            // Astrolabe Counter-Rotating Arcs + Tick Marks
            push_ring(quads, cx, cy, r_base * 2.1, 1.8, ring_rot, ring_rot + PI * 1.35, 0.0, [ink[0], ink[1], ink[2], 0.26 * reveal]);
            push_ring(quads, cx, cy, r_base * 1.65, 1.2, -ring_rot * 1.3, -ring_rot * 1.3 + PI * 1.1, 0.0, [accent[0], accent[1], accent[2], 0.22 * reveal]);
            push_ring(quads, cx, cy, r_base * 2.55, 1.0, 0.0, PI * 2.0, 0.0, [ink[0], ink[1], ink[2], 0.10 * reveal]);
        }
    }

    // 4. Horizontal kinetic tracking streaks
    for i in 0..6 {
        let fi = i as f32;
        let y = height * (0.12 + fi * 0.15);
        let x0 = width * (0.05 + hash_f32((shot_idx * 17 + i) as u32) * 0.72);
        let len = width * (0.05 + hash_f32((shot_idx * 29 + i) as u32) * 0.14);
        let col = [ink[0], ink[1], ink[2], if i % 2 == 0 { 0.11 } else { 0.07 }];
        push_line(quads, x0, y, x0 + len, y, if i % 3 == 0 { 1.6 } else { 1.0 }, col);
    }

    // 5. Audio-reactive Floating Geometric MG Particles (`mgParticleLayer` L756-783): 14 crisp swimming crosses/hollow rings/diamonds
    let pulse = 1.0 + audio_bass * 0.25;
    for pi in 0..14usize {
        let h1 = hash_f32((shot_idx * 53 + pi * 19 + 3) as u32);
        let h2 = hash_f32((shot_idx * 71 + pi * 23 + 7) as u32);
        let h3 = hash_f32((shot_idx * 89 + pi * 31 + 11) as u32);
        let px = width * (0.08 + h1 * 0.84) + (t * 0.25 + h3 * 6.28).sin() * 22.0;
        let py = height * (0.10 + h2 * 0.80) + (t * 0.22 + h1 * 6.28).cos() * 18.0;
        let sz = (6.0 + h3 * 10.0) * pulse;
        let prot = t * (0.35 + h2 * 0.4) * if pi % 2 == 0 { 1.0 } else { -1.0 };
        let pa = (0.12 + 0.10 * ((t * 1.4 + h3 * 6.0).sin() * 0.5 + 0.5)) * reveal;
        let pcol = [ink[0], ink[1], ink[2], pa];
        match pi % 3 {
            0 => {
                // Rotating crosshair plus
                let c = prot.cos() * sz;
                let s = prot.sin() * sz;
                push_line(quads, px - c, py - s, px + c, py + s, 1.3, pcol);
                push_line(quads, px + s, py - c, px - s, py + c, 1.3, pcol);
            }
            1 => {
                // Crisp hollow circle node (kind = 2)
                push_ring(quads, px, py, sz, 1.4, 0.0, PI * 2.0, 0.0, pcol);
            }
            _ => {
                // Crisp rotated diamond outline
                quads.push(QuadInstance {
                    center: [px, py],
                    half_size: [sz * 0.55, sz * 0.55],
                    uv_rect: [0.0, 1.4, 0.0, 0.0],
                    color: pcol,
                    params: [prot + PI * 0.25, 1.0, 0.0, 0.0],
                });
            }
        }
    }
}

fn draw_sonnet_outer_frame(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    width: f32,
    height: f32,
    _shot_prog: f32,
    upcoming_text: Option<&str>,
    ink: [f32; 3],
    _accent: [f32; 3],
) {
    // Exact original createSonnetPixiRuntime `Xt()` outer frame (L1777-1816)
    let sx = (width * 0.05).max(30.0);
    let sy = (height * 0.05).max(30.0);
    // Top-left 30x4 solid bar + 104px vertical hairline
    quads.push(QuadInstance {
        center: [sx + 15.0, sy + 2.0],
        half_size: [15.0, 2.0],
        uv_rect: [0.0; 4],
        color: [ink[0], ink[1], ink[2], 0.72],
        params: [0.0, 1.0, 0.0, 0.0],
    });
    push_line(quads, sx, sy + 16.0, sx, sy + 120.0, 1.2, [ink[0], ink[1], ink[2], 0.42]);
    // Bottom-right 4x16 solid bar + 140px horiz + 150px vert hairlines
    quads.push(QuadInstance {
        center: [width - sx - 2.0, height - sy - 8.0],
        half_size: [2.0, 8.0],
        uv_rect: [0.0; 4],
        color: [ink[0], ink[1], ink[2], 0.72],
        params: [0.0, 1.0, 0.0, 0.0],
    });
    push_line(quads, width - sx - 160.0, height - sy, width - sx - 20.0, height - sy, 1.2, [ink[0], ink[1], ink[2], 0.42]);
    push_line(quads, width - sx, height - sy - 180.0, width - sx, height - sy - 30.0, 1.2, [ink[0], ink[1], ink[2], 0.42]);
    // Top-right 12px crosshair
    let crx = width - sx;
    let cry = sy + 20.0;
    push_line(quads, crx - 6.0, cry, crx + 6.0, cry, 1.2, [ink[0], ink[1], ink[2], 0.72]);
    push_line(quads, crx, cry - 6.0, crx, cry + 6.0, 1.2, [ink[0], ink[1], ink[2], 0.72]);
    // Bottom-left 8px solid diamond
    quads.push(QuadInstance {
        center: [sx, height - sy],
        half_size: [4.0, 4.0],
        uv_rect: [0.0; 4],
        color: [ink[0], ink[1], ink[2], 0.65],
        params: [PI * 0.25, 1.0, 0.0, 0.0],
    });

    // Original `outerFrameMode: 'full'` vertical rotated `[ THEME ] MIDNIGHT DEFAULT` (L1485-1495)
    let tag = "[ THEME ] MIDNIGHT DEFAULT";
    let tag_fs = 14.0;
    let tag_col = [ink[0], ink[1], ink[2], 0.22];
    let mut ty = height - sy - 24.0;
    for ch in tag.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, tag_fs, FontStyleKind::SansBold);
        let adv = (g.advance * (tag_fs / g.bucket_px)).max(tag_fs * 0.42) + 4.0;
        if !ch.is_whitespace() {
            push_glyph_quad(quads, atlas, s, tag_fs, 22.0, ty - adv * 0.5, -PI * 0.5, 1.0, tag_col, true);
        }
        ty -= adv;
    }

    // Top-right subtle editorial stamp (L1498-1505)
    let stamp = "SONNET // KINETIC TYPOGRAPHY";
    let st_fs = 13.0;
    let st_col = [ink[0], ink[1], ink[2], 0.26];
    let mut sx_pen = width - sx - 18.0;
    for ch in stamp.chars().rev() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, st_fs, FontStyleKind::SerifRegular);
        let adv = (g.advance * (st_fs / g.bucket_px)).max(st_fs * 0.4) + 1.5;
        if !ch.is_whitespace() {
            push_glyph_quad(quads, atlas, s, st_fs, sx_pen - adv * 0.5, sy + 6.0, 0.0, 1.0, st_col, false);
        }
        sx_pen -= adv;
    }

    // Subtle bottom upcoming lyric subtitle overlay (`VisualizerSubtitleOverlay`)
    if let Some(up) = upcoming_text {
        let trimmed = up.trim();
        if !trimmed.is_empty() {
            let sub_fs = 18.0;
            let mut total = 0.0_f32;
            let mut advs = Vec::new();
            for ch in trimmed.chars().take(36) {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                let g = atlas.get_or_rasterize(s, sub_fs, FontStyleKind::SerifRegular);
                let a = g.advance * (sub_fs / g.bucket_px) * 1.05;
                advs.push((ch.to_string(), a));
                total += a;
            }
            let mut px = width * 0.5 - total * 0.5;
            let py = height - 30.0;
            for (ch, a) in advs {
                if !ch.trim().is_empty() {
                    push_glyph_quad(quads, atlas, &ch, sub_fs, px + a * 0.5, py, 0.0, 1.0, [ink[0], ink[1], ink[2], 0.28], false);
                }
                px += a;
            }
        }
    }
}
