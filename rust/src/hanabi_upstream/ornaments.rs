//! Hanabi 20 decorative ornament renderers (`ti`), 11 scrapbook collage renderers (`Oe`),
//! and overlay editorial frame (`Bi`: `花火` seal badge + vertical `HANABI` + spark dots + corner bracket).
//! Ported 1:1 from `createHanabiPixiRuntime.js`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use crate::fonts::{FontStyleKind, GlyphAtlas};

use super::fireworks::SpriteInstance;
use super::geom::{
    TriVertex, Xform2D, push_circle, push_fan_poly, push_polyline, push_rect, push_ring_stroke,
    push_round_rect,
};
use super::hash::{
    SeedRng, cheb_smooth, clamp01, ease_out_back, ease_out_cubic, fract_pos, lerp, pseudo_noise,
    smooth5, stepped_bounce, wrap_mod,
};
use super::palette::{DARK_INK, HanabiPalette, LIGHT_INK, PATCH_DARK_BG, KAWAII_STICKER_RING, rgb_u32_to_rgba};
use super::program::{
    CollageItem, OrnamentColor, OrnamentKind, OrnamentPlacement, OrnamentSpec, PatchPattern,
    StickerShape, StripStyle, TapePattern,
};
use super::textures::SpriteId;
use super::typography::{GlyphAnchor, HanabiGlyphInstance, emit_centered_text_glyphs};

pub struct OrnamentCtx<'a> {
    pub spec: OrnamentSpec,
    pub seed: String,
    pub start: f32,
    pub end: f32,
    pub exit_at: f32,
    pub exit_duration: f32,
    pub size: f32,
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub width: f32,
    pub height: f32,
    pub vertical: bool,
    pub amount: f32,
    pub palette: HanabiPalette,
    pub enter_anchors: Vec<GlyphAnchor>,
    pub settled_anchors: Vec<GlyphAnchor>,
    pub _phantom: std::marker::PhantomData<&'a ()>,
}

fn pick_orn_color(pal: &HanabiPalette, kind: OrnamentColor, idx: usize) -> u32 {
    let pick = |arr: &[u32]| {
        if arr.is_empty() {
            pal.accent
        } else {
            arr[idx % arr.len()]
        }
    };
    match kind {
        OrnamentColor::Spark => pick(&pal.sparks),
        OrnamentColor::Block => pick(&pal.blocks),
        OrnamentColor::Paper => pal.paper,
        OrnamentColor::Glow => pal.glow,
        OrnamentColor::Accent => pal.accent,
    }
}

#[derive(Clone, Copy, Debug)]
struct Site {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    angle: f32,
    glyph: isize,
    start: f32,
    hollow: bool,
}

fn build_sites(ctx: &OrnamentCtx<'_>, single: bool, glyphs_cap: usize) -> Vec<Site> {
    let nb: Vec<(usize, &GlyphAnchor)> = ctx
        .settled_anchors
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.blank)
        .collect();
    let v = nb
        .iter()
        .map(|(_, a)| a.size)
        .fold(0.0f32, |acc, s| if acc == 0.0 { s } else { acc })
        .max(12.0);
    let d_pad = v * 0.35;
    let mk = |x: f32, y: f32, w: f32, h: f32, angle: f32, glyph: isize, start: f32, hollow: bool| Site {
        x,
        y,
        w,
        h,
        angle,
        glyph,
        start,
        hollow,
    };
    match ctx.spec.placement {
        OrnamentPlacement::Behind => vec![mk(ctx.cx, ctx.cy, ctx.hw, ctx.hh, -FRAC_PI_2, -1, ctx.start, false)],
        OrnamentPlacement::Around => vec![mk(ctx.cx, ctx.cy, ctx.hw + d_pad, ctx.hh + d_pad, -FRAC_PI_2, -1, ctx.start, !single)],
        OrnamentPlacement::Corners => [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .into_iter()
            .enumerate()
            .map(|(n, (sx, sy))| {
                mk(
                    ctx.cx + sx * (ctx.hw + d_pad * 0.6),
                    ctx.cy + sy * (ctx.hh + d_pad * 0.6),
                    v * 0.6,
                    v * 0.6,
                    sy.atan2(sx),
                    -1,
                    ctx.start + n as f32 * 0.07,
                    false,
                )
            })
            .collect(),
        OrnamentPlacement::LineStart => {
            if ctx.vertical {
                vec![mk(ctx.cx, ctx.cy - ctx.hh - d_pad, v * 0.7, v * 0.7, -FRAC_PI_2, -1, ctx.start, false)]
            } else {
                vec![mk(ctx.cx - ctx.hw - d_pad, ctx.cy, v * 0.7, v * 0.7, PI, -1, ctx.start, false)]
            }
        }
        OrnamentPlacement::LineEnd => {
            if ctx.vertical {
                vec![mk(ctx.cx, ctx.cy + ctx.hh + d_pad, v * 0.7, v * 0.7, FRAC_PI_2, -1, ctx.start, false)]
            } else {
                vec![mk(ctx.cx + ctx.hw + d_pad, ctx.cy, v * 0.7, v * 0.7, 0.0, -1, ctx.start, false)]
            }
        }
        OrnamentPlacement::Screen => vec![mk(0.0, 0.0, ctx.width * 0.55, ctx.height * 0.55, -FRAC_PI_2, -1, ctx.start, false)],
        OrnamentPlacement::Glyphs => {
            if nb.is_empty() {
                vec![mk(ctx.cx, ctx.cy, ctx.hw, ctx.hh, -FRAC_PI_2, -1, ctx.start, false)]
            } else {
                let cap = glyphs_cap.clamp(1, nb.len());
                (0..cap)
                    .map(|n| {
                        let pick = (((n as f32 + 0.5) * nb.len() as f32) / cap as f32).floor() as usize;
                        let (gi, a) = nb[pick];
                        mk(a.x, a.y, a.size * 0.55, a.size * 0.55, -FRAC_PI_2, gi as isize, ctx.start.max(a.sung_at), false)
                    })
                    .collect()
            }
        }
    }
}

fn site_pos(site: &Site, anchors: &[GlyphAnchor]) -> (f32, f32, f32, f32) {
    if site.glyph >= 0
        && let Some(a) = anchors.get(site.glyph as usize)
    {
        return (a.x, a.y, a.alpha, a.size);
    }
    (site.x, site.y, 1.0, site.w.max(site.h))
}

fn scatter_in_site(site: &Site, rng: &mut SeedRng, median_sz: f32) -> (f32, f32) {
    if !site.hollow {
        return ((rng.next_f32() * 2.0 - 1.0) * site.w, (rng.next_f32() * 2.0 - 1.0) * site.h);
    }
    let tw = site.w + median_sz * 1.3;
    let th = site.h + median_sz * 1.0;
    for _ in 0..12 {
        let rx = (rng.next_f32() * 2.0 - 1.0) * tw;
        let ry = (rng.next_f32() * 2.0 - 1.0) * th;
        if rx.abs() > site.w || ry.abs() > site.h {
            return (rx, ry);
        }
    }
    let ang = rng.next_f32() * TAU;
    (ang.cos() * tw, ang.sin() * th)
}

fn eval_line_tracks(ctx: &OrnamentCtx<'_>, len: f32, span_entire: bool) -> Vec<(f32, f32, f32, f32, f32, f32)> {
    let r = ctx.size * 0.35;
    let mk_dir = |s: f32| {
        if ctx.vertical {
            (ctx.cx, ctx.cy + s * (ctx.hh + r), 0.0, s, len, ctx.start)
        } else {
            (ctx.cx + s * (ctx.hw + r), ctx.cy, s, 0.0, len, ctx.start)
        }
    };
    match ctx.spec.placement {
        OrnamentPlacement::LineStart => vec![mk_dir(-1.0)],
        OrnamentPlacement::LineEnd => vec![mk_dir(1.0)],
        OrnamentPlacement::Corners => [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .into_iter()
            .enumerate()
            .map(|(c, (sx, sy))| {
                (
                    ctx.cx + sx * (ctx.hw + r * 0.5),
                    ctx.cy + sy * (ctx.hh + r * 0.5),
                    sx * std::f32::consts::FRAC_1_SQRT_2,
                    sy * std::f32::consts::FRAC_1_SQRT_2,
                    len * 0.6,
                    ctx.start + c as f32 * 0.06,
                )
            })
            .collect(),
        OrnamentPlacement::Screen => {
            let tw = ctx.width * 0.55;
            let th = ctx.height * 0.55;
            if ctx.vertical {
                vec![
                    (ctx.cx - ctx.hw - r * 2.0, -th, 0.0, 1.0, th * 2.0, ctx.start),
                    (ctx.cx + ctx.hw + r * 2.0, th, 0.0, -1.0, th * 2.0, ctx.start + 0.1),
                ]
            } else {
                vec![
                    (-tw, ctx.cy - ctx.hh - r * 2.0, 1.0, 0.0, tw * 2.0, ctx.start),
                    (tw, ctx.cy + ctx.hh + r * 2.0, -1.0, 0.0, tw * 2.0, ctx.start + 0.1),
                ]
            }
        }
        _ => {
            if span_entire {
                if ctx.vertical {
                    vec![(ctx.cx + ctx.hw + r, ctx.cy - ctx.hh - len * 0.5, 0.0, 1.0, ctx.hh * 2.0 + len, ctx.start)]
                } else {
                    vec![(ctx.cx - ctx.hw - len * 0.5, ctx.cy + ctx.hh + r, 1.0, 0.0, ctx.hw * 2.0 + len, ctx.start)]
                }
            } else {
                vec![mk_dir(-1.0), mk_dir(1.0)]
            }
        }
    }
}

pub fn emit_ornament(
    ctx: &OrnamentCtx<'_>,
    t: f32,
    ox: f32,
    oy: f32,
    anchors: &[GlyphAnchor],
    alpha_mul: f32,
    atlas: &mut GlyphAtlas,
    tris_out: &mut Vec<TriVertex>,
    sprites_out: &mut Vec<SpriteInstance>,
    glyphs_out: &mut Vec<HanabiGlyphInstance>,
) {
    if ctx.amount <= 0.0 || alpha_mul <= 0.002 {
        return;
    }
    let first_sung = ctx.settled_anchors.iter().filter(|a| !a.blank).map(|a| a.sung_at).fold(f32::INFINITY, f32::min);
    let active_t = ctx.start.min(first_sung) - 0.05;
    if t < active_t || t > ctx.end {
        return;
    }

    let mut rng = SeedRng::from_seed(&ctx.seed);
    let scale_amt = ctx.amount * (0.35 + 0.9 * clamp01(ctx.spec.density));
    let count = |base: f32, min_v: usize| -> usize {
        if scale_amt <= 0.0 { 0 } else { (base * scale_amt).round().max(min_v as f32) as usize }
    };
    let exit_p = |delay: f32| -> f32 {
        clamp01((t - ctx.exit_at - delay) / (ctx.exit_duration.max(0.05) - delay).max(0.05))
    };
    let last_sung = {
        let mut ls = -1e9f32;
        for a in &ctx.settled_anchors {
            if !a.blank && a.sung_at <= t {
                ls = ls.max(a.sung_at);
            }
        }
        ls
    };
    let median_sz = {
        let mut v: Vec<f32> = ctx.settled_anchors.iter().filter(|a| !a.blank).map(|a| a.size).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v.get(v.len() / 2).copied().unwrap_or((ctx.hw.min(ctx.hh) * 0.8).max(ctx.width.min(ctx.height) * 0.06).max(12.0))
    };

    let glyph_radius = |site: &Site| -> f32 {
        match ctx.spec.placement {
            OrnamentPlacement::Behind => site.w.hypot(site.h) * 0.8,
            OrnamentPlacement::Around => site.w.hypot(site.h) * 0.95,
            OrnamentPlacement::Screen => site.w.min(site.h) * 0.75,
            _ => site.w.max(ctx.size * 0.5) * 1.3,
        }
    };

    let is_glyphs = ctx.spec.placement == OrnamentPlacement::Glyphs;

    match ctx.spec.kind {
        OrnamentKind::Ring => {
            let n = if is_glyphs { 1 } else { count(2.4, 1).min(3) };
            let r_w = (ctx.size * 0.055).max(1.5);
            let sites = build_sites(ctx, true, 8);
            for (si, site) in sites.iter().enumerate() {
                let rad = glyph_radius(site) * if is_glyphs { 1.3 } else { 1.0 };
                let (sx, sy, sa, _) = site_pos(site, anchors);
                let dt = t - site.start;
                for ri in 0..n {
                    let s_dt = dt - ri as f32 * 0.09;
                    let ex = exit_p(ri as f32 * 0.05);
                    if s_dt < 0.0 || ex >= 1.0 {
                        continue;
                    }
                    let (mut sc, mut al) = if is_glyphs {
                        let e = clamp01(s_dt / 0.8);
                        (0.3 + 1.1 * ease_out_cubic(e), (1.0 - e).powf(1.5))
                    } else {
                        let s_v = lerp(0.2, 1.0, ease_out_back(s_dt / 0.55, 2.4))
                            * (1.0 + 0.025 * (TAU * (t * 0.5 + ri as f32 / 3.0)).sin())
                            * (1.0 - (ex * ex));
                        (s_v, clamp01(s_dt / 0.08) * (1.0 - ex))
                    };
                    al *= sa * alpha_mul;
                    if al > 0.005 && sc > 0.001 {
                        let rr = rad * (1.0 + 0.14 * ri as f32) * sc.max(0.001);
                        let sw = r_w * if ri == 0 { 1.6 } else { 0.8 };
                        let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si + ri), al);
                        let xf = Xform2D { tx: ox + sx, ty: oy + sy, rot: 0.0, sx: 1.0, sy: 1.0 };
                        push_ring_stroke(tris_out, &xf, 0.0, 0.0, rr, rr, sw, 0.0, TAU, 36, col);
                    }
                    let _ = &mut sc;
                }
                if !is_glyphs {
                    let p_dt = fract_pos((dt - 0.6) / 1.8);
                    let ex = exit_p(0.0);
                    if dt > 0.6 && ex < 1.0 {
                        let sc = 1.0 + 0.55 * cheb_smooth(p_dt);
                        let al = 0.55 * (1.0 - p_dt).powi(2) * (1.0 - ex) * sa * alpha_mul;
                        let xf = Xform2D { tx: ox + sx, ty: oy + sy, rot: 0.0, sx: sc, sy: sc };
                        let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si + 1), al);
                        push_ring_stroke(tris_out, &xf, 0.0, 0.0, rad, rad, r_w * 0.6, 0.0, TAU, 32, col);
                    }
                }
            }
        }
        OrnamentKind::Spokes => {
            let radial = matches!(ctx.spec.placement, OrnamentPlacement::Behind | OrnamentPlacement::Around | OrnamentPlacement::Screen);
            let r_pad = ctx.size * 0.45;
            let o_clock = (t * 12.0).floor() as i32;
            let ex = exit_p(0.0);
            for (si, site) in build_sites(ctx, true, 6).iter().enumerate() {
                let n = if is_glyphs { 8 } else { count(if radial { 28.0 } else { 10.0 }, 6) };
                let (sx, sy, sa, _) = site_pos(site, anchors);
                let dt = t - site.start;
                for ci in 0..n {
                    let ang = (TAU * ci as f32) / n as f32 + (rng.next_f32() - 0.5) * (TAU / n as f32) * 0.7;
                    let c_a = ang.cos();
                    let s_a = ang.sin();
                    let inner = if radial {
                        1.0 / ((c_a / (site.w + r_pad)).powi(2) + (s_a / (site.h + r_pad)).powi(2)).sqrt().max(1e-4)
                    } else {
                        site.w * 1.1
                    };
                    let length_b = ctx.size * if is_glyphs { 0.5 + rng.next_f32() * 0.5 } else { 0.7 + rng.next_f32() * 1.7 };
                    let thick_b = (ctx.size * (0.035 + rng.next_f32() * 0.05)).max(1.2);
                    let delay = (ci % 6) as f32 * 0.015;
                    let salt = (si * 97 + ci) as f32;
                    let r_dt = dt - delay;
                    if r_dt < 0.0 || ex >= 1.0 {
                        continue;
                    }
                    let c = ease_out_cubic(clamp01(r_dt / 0.25));
                    let l = 0.72 + 0.45 * pseudo_noise(o_clock as f32, salt);
                    let mut u = length_b * c * l * (1.0 - ex);
                    let mut d = ctx.size * 2.5 * smooth5(ex);
                    let mut f = (0.55 + 0.45 * pseudo_noise((o_clock + 7) as f32, salt)) * sa;
                    if is_glyphs {
                        let k = clamp01((r_dt - 0.3) / 0.35);
                        d += ctx.size * 0.8 * cheb_smooth(k);
                        u *= 1.0 - k;
                        f *= 1.0 - k;
                    }
                    if u > 0.5 && f > 0.01 {
                        let mid_r = inner + d + u * 0.5;
                        sprites_out.push(SpriteInstance::from_id(
                            SpriteId::Streak,
                            ox + sx + c_a * mid_r,
                            oy + sy + s_a * mid_r,
                            thick_b * (1.0 - ex * 0.5),
                            u,
                            ang + FRAC_PI_2,
                            pick_orn_color(&ctx.palette, ctx.spec.color, si + ci),
                            f * alpha_mul,
                        ));
                    }
                }
            }
        }
        OrnamentKind::Sparkle => {
            let site_list = build_sites(ctx, false, 1);
            let n = count(14.0, 3);
            let triggers: Vec<(f32, isize)> = if !ctx.settled_anchors.is_empty() {
                let nb: Vec<(usize, &GlyphAnchor)> = ctx.settled_anchors.iter().enumerate().filter(|(_, a)| !a.blank).collect();
                let pick_n = n.min(nb.len().max(1));
                (0..pick_n)
                    .map(|r| {
                        if nb.is_empty() {
                            (ctx.start, -1)
                        } else {
                            let idx = (((r as f32 + 0.5) * nb.len() as f32) / pick_n as f32).floor() as usize;
                            let (gi, a) = nb[idx];
                            (ctx.start.max(a.sung_at), gi as isize)
                        }
                    })
                    .collect()
            } else {
                let span = (ctx.exit_at - ctx.start).max(0.5);
                (0..n).map(|r| (ctx.start + (span * r as f32) / n.max(1) as f32, -1)).collect()
            };
            for (i, (trig_at, gi)) in triggers.into_iter().enumerate() {
                let side = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                let l_site = &site_list[i % site_list.len()];
                let (u, d) = scatter_in_site(l_site, &mut rng, median_sz);
                let ox_r = if is_glyphs { side * 0.48 } else { u };
                let oy_r = if is_glyphs { -0.45 - rng.next_f32() * 0.1 } else { d };
                let sz = ctx.size * (0.55 + rng.next_f32() * 0.35);
                let spin = (rng.next_f32() - 0.5) * 1.2;

                let s = t - trig_at;
                let ex = exit_p((i % 6) as f32 * 0.03);
                if s < 0.0 || ex >= 1.0 {
                    continue;
                }
                let (px, py, al_a) = if is_glyphs && gi >= 0 {
                    let a = &anchors[gi as usize];
                    (a.x + ox_r * a.size, a.y + oy_r * a.size, a.alpha)
                } else {
                    let (ax, ay, aa, _) = site_pos(l_site, anchors);
                    (ax + ox_r, ay + oy_r, aa)
                };
                let g_v = 1.0 - (-8.0 * s).exp() * (s * 3.2 * TAU).cos();
                let _v = clamp01((s - 0.45) / 0.35);
                let v_pulse = 0.32 + 0.1 * (t * 5.0 + i as f32 * 1.7).sin();
                let y = lerp(1.25 * g_v, v_pulse, cheb_smooth(_v)) * (1.0 - smooth5(ex));
                let b_sz = sz * y.max(0.0);
                if b_sz > 0.5 {
                    sprites_out.push(SpriteInstance::from_id(
                        SpriteId::Star4,
                        ox + px,
                        oy + py,
                        b_sz,
                        b_sz,
                        -FRAC_PI_4 * (1.0 - cheb_smooth(s / 0.3)) + spin * s + ex * 3.0,
                        pick_orn_color(&ctx.palette, ctx.spec.color, i),
                        al_a * (1.0 - ex) * alpha_mul,
                    ));
                }
                for (delay_sat, ddx, ddy, fscale, spr, c_off) in [
                    (0.08, side * 0.55, 0.35, 0.45, SpriteId::Star4, 1usize),
                    (0.15, -side * 0.40, -0.50, 0.16, SpriteId::Dot, 2usize),
                ] {
                    let os = s - delay_sat;
                    let c = clamp01(os / 0.5);
                    if os >= 0.0 && c < 1.0 {
                        let f_sz = sz * fscale * (PI * c).sin();
                        sprites_out.push(SpriteInstance::from_id(
                            spr,
                            ox + px + ddx * sz,
                            oy + py + ddy * sz,
                            f_sz,
                            f_sz,
                            0.0,
                            pick_orn_color(&ctx.palette, ctx.spec.color, i + c_off),
                            al_a * alpha_mul,
                        ));
                    }
                }
            }
        }
        OrnamentKind::Orbit => {
            let radial = matches!(ctx.spec.placement, OrnamentPlacement::Behind | OrnamentPlacement::Around | OrnamentPlacement::Screen);
            let rot_orb = -0.18f32;
            let (so, co) = rot_orb.sin_cos();
            let ex = exit_p(0.0);
            for (si, site) in build_sites(ctx, true, 4).iter().enumerate() {
                let (sx, sy, sa, _) = site_pos(site, anchors);
                let dt = t - site.start;
                let rx_b = if radial { site.w + ctx.size * 0.5 } else { site.w * 1.5 };
                let ry_b = if radial { site.h + ctx.size * 0.6 } else { site.h * 0.8 };
                let tr_a = if radial { count(4.0, 2).clamp(2, 6) } else { 2 };
                let c_dots = if radial { 5usize } else { 3 };
                let rings = [
                    (0.55f32, 1.0f32, tr_a, 0.0f32),
                    (-0.85, 1.2, (tr_a.saturating_sub(1)).max(1), 0.12),
                ];
                for (ri, &(omega, reach, trains, dly)) in rings.iter().enumerate() {
                    let a_dt = dt - dly;
                    if a_dt >= 0.0 && ex < 1.0 {
                        let sc = (ease_out_back(clamp01(a_dt / 0.5), 1.8) * (1.0 + 1.2 * smooth5(ex))).max(0.001);
                        let al = 0.3 * clamp01(a_dt / 0.1) * (1.0 - ex) * sa * alpha_mul;
                        let xf = Xform2D { tx: ox + sx, ty: oy + sy, rot: rot_orb, sx: sc, sy: sc };
                        let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si + ri), al);
                        push_ring_stroke(tris_out, &xf, 0.0, 0.0, rx_b * reach, ry_b * reach, (ctx.size * 0.02).max(1.0), 0.0, TAU, 36, col);
                    }
                    let total_d = trains * c_dots;
                    for s_i in 0..total_d {
                        let l = s_i / c_dots;
                        let u = s_i % c_dots;
                        let is_head = u == 0;
                        let theta = (TAU * l as f32) / trains as f32 + ri as f32 * 0.5 - omega.signum() * u as f32 * 0.11;
                        let d_delay = l as f32 * 0.06 + u as f32 * 0.03 + dly;
                        let c_dt = dt - d_delay;
                        let d_ex = exit_p((s_i % 8) as f32 * 0.02);
                        if c_dt < 0.0 || d_ex >= 1.0 {
                            continue;
                        }
                        let u_sc = (1.0 - (-5.5 * c_dt).exp() * (c_dt * 1.6 * TAU).cos()) * (1.0 + 1.2 * smooth5(d_ex));
                        let ang = theta + omega * t - omega.signum() * 2.2 * (1.0 - cheb_smooth(c_dt / 0.9));
                        let f = ang.cos() * rx_b * reach * u_sc;
                        let p = ang.sin() * ry_b * reach * u_sc;
                        let m = 0.5 + 0.5 * ang.sin();
                        let d_sz = ctx.size * if is_head { 0.34 } else { 0.14 * (1.0 - u as f32 / (c_dots + 1) as f32) } * (0.65 + 0.35 * m);
                        let al = clamp01(c_dt / 0.05) * (0.45 + 0.55 * m) * (1.0 - d_ex) * sa * alpha_mul;
                        sprites_out.push(SpriteInstance::from_id(
                            if is_head { SpriteId::Star4 } else { SpriteId::Dot },
                            ox + sx + f * co - p * so,
                            oy + sy + f * so + p * co,
                            d_sz, d_sz, ang,
                            pick_orn_color(&ctx.palette, ctx.spec.color, si + ri + l),
                            al,
                        ));
                    }
                }
            }
        }
        OrnamentKind::Chevrons => {
            let sites = build_sites(ctx, true, 6);
            let cols: Vec<(usize, f32, f32, f32, f32)> = match ctx.spec.placement {
                OrnamentPlacement::Around => {
                    let s = &sites[0];
                    vec![(0, -(s.w + ctx.size * 0.8), 1.0, 1.0, s.start), (0, s.w + ctx.size * 0.8, 1.0, 1.0, s.start)]
                }
                OrnamentPlacement::Screen => vec![
                    (0, -0.4 * ctx.width, 1.2, 0.7, ctx.start),
                    (0, -0.2 * ctx.width, 1.2, 0.7, ctx.start),
                    (0, 0.2 * ctx.width, 1.2, 0.7, ctx.start),
                    (0, 0.4 * ctx.width, 1.2, 0.7, ctx.start),
                ],
                OrnamentPlacement::Behind => vec![(0, 0.0, 2.2, 0.35, ctx.start)],
                _ => sites
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (i, 0.0, if is_glyphs { 0.6 } else { 1.0 }, 1.0, s.start))
                    .collect(),
            };
            let cnt = count(4.0, 2).clamp(2, 6);
            let step_h = ctx.size * 0.42;
            for (r_idx, (si, dx, c_scale, c_alpha, s_t)) in cols.into_iter().enumerate() {
                let (sx, sy, sa, l_sz) = site_pos(&sites[si], anchors);
                let f = step_h * c_scale;
                let p = cnt as f32 * f;
                for j in 0..cnt {
                    let d = t - s_t - j as f32 * 0.05;
                    let r_ex = exit_p(0.0);
                    if d < 0.0 || r_ex >= 1.0 || (is_glyphs && d > 1.6) {
                        continue;
                    }
                    let m = stepped_bounce(d * 3.2, 0.4) * f * 0.5 + r_ex * r_ex * f * 6.0;
                    let h = wrap_mod(j as f32 * f - m, p);
                    let g_frac = h / p;
                    let fade = (PI * clamp01(g_frac)).sin();
                    let v = ease_out_back(clamp01(d / 0.3), 2.4);
                    let base_y = if is_glyphs { sy - l_sz * 0.8 - p * 0.5 } else { sy - p * 0.5 };
                    let mut al = fade * c_alpha * (1.0 - r_ex) * sa * alpha_mul;
                    if is_glyphs {
                        al *= 1.0 - clamp01((d - 1.0) / 0.6);
                    }
                    let sc = (ctx.size * 0.06 * c_scale * v).max(0.001);
                    let xf = Xform2D { tx: ox + sx + dx, ty: oy + base_y + h, rot: 0.0, sx: sc, sy: sc };
                    let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, r_idx + j), al);
                    push_polyline(tris_out, &xf, &[[-5.0, 3.0], [0.0, -2.0], [5.0, 3.0]], 2.4, false, col);
                }
            }
        }
        OrnamentKind::Brackets => {
            let bw = (ctx.size * 0.08).max(2.0);
            let r_len = ctx.size * 0.4;
            let corners = [(-1.0f32, -1.0f32, 0.0f32), (1.0, -1.0, FRAC_PI_2), (1.0, 1.0, PI), (-1.0, 1.0, PI * 1.5)];
            if is_glyphs && !ctx.settled_anchors.is_empty() {
                let b_len = ctx.size * 0.28;
                let mut sorted: Vec<(usize, &GlyphAnchor)> = ctx.settled_anchors.iter().enumerate().filter(|(_, a)| !a.blank).collect();
                sorted.sort_by(|a, b| a.1.sung_at.total_cmp(&b.1.sung_at));
                let mut cur_i: isize = -1;
                for (pos, (_, a)) in sorted.iter().enumerate() {
                    if a.sung_at <= t {
                        cur_i = pos as isize;
                    }
                }
                let u = exit_p(0.0);
                if cur_i >= 0 && t >= ctx.start && u < 1.0 {
                    let ci = cur_i as usize;
                    let m = sorted[ci];
                    let h = sorted[ci.saturating_sub(1)];
                    let gm = &anchors[m.0];
                    let gh = &anchors[h.0];
                    let v = if ci == 0 { 1.0 } else { ease_out_back(clamp01((t - m.1.sung_at) / 0.2), 1.8) };
                    let y = lerp(gh.x, gm.x, v);
                    let b = lerp(gh.y, gm.y, v);
                    let x = lerp(gh.size, gm.size, v) * 0.62;
                    let s = 1.0 + 0.35 * (-(t - m.1.sung_at) / 0.08).exp();
                    for (idx, &(sx, sy, rot)) in corners.iter().enumerate() {
                        let xf = Xform2D {
                            tx: ox + y + sx * x * s * (1.0 + u),
                            ty: oy + b + sy * x * s * (1.0 + u),
                            rot,
                            sx: 1.0,
                            sy: 1.0,
                        };
                        let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, idx), (1.0 - u) * gm.alpha * alpha_mul);
                        push_polyline(tris_out, &xf, &[[b_len, 0.0], [0.0, 0.0], [0.0, b_len]], bw, false, col);
                    }
                }
            } else {
                let (mut o, mut s, mut cx, mut cy) = (ctx.hw + r_len, ctx.hh + r_len * 0.7, ctx.cx, ctx.cy);
                if ctx.spec.placement == OrnamentPlacement::Screen {
                    o = ctx.width * 0.42;
                    s = ctx.height * 0.38;
                    cx = 0.0;
                    cy = 0.0;
                }
                let mut legs = Vec::new();
                let (w_arm, h_arm) = match ctx.spec.placement {
                    OrnamentPlacement::LineStart => {
                        legs.push(corners[0]);
                        (if ctx.vertical { o * 1.2 } else { ctx.size * 0.55 }, if ctx.vertical { ctx.size * 0.55 } else { s * 1.2 })
                    }
                    OrnamentPlacement::LineEnd => {
                        legs.push(corners[2]);
                        (if ctx.vertical { o * 1.2 } else { ctx.size * 0.55 }, if ctx.vertical { ctx.size * 0.55 } else { s * 1.2 })
                    }
                    OrnamentPlacement::Behind | OrnamentPlacement::Around => {
                        legs.push(corners[0]);
                        legs.push(corners[2]);
                        (if ctx.vertical { o * 1.2 } else { ctx.size * 0.55 }, if ctx.vertical { ctx.size * 0.55 } else { s * 1.2 })
                    }
                    _ => {
                        legs.extend_from_slice(&corners);
                        let arm = (o * 0.35).min(ctx.size * 0.9);
                        (arm, arm)
                    }
                };
                let n = (-(t - last_sung) / 0.12).exp();
                for (i, &(sx, sy, rot)) in legs.iter().enumerate() {
                    let a = t - ctx.start - i as f32 * 0.06;
                    let u = exit_p(i as f32 * 0.04);
                    if a < 0.0 || u >= 1.0 {
                        continue;
                    }
                    let mut d = (1.0 - ease_out_back(clamp01(a / 0.45), 2.6)) * ctx.size * 1.4;
                    d += ctx.size * 0.06 * (TAU * t * 0.7).sin() - ctx.size * 0.15 * n + smooth5(u) * ctx.size * 2.0;
                    let flk = if a < 0.12 && ((a * 40.0).floor() as i32) % 2 != 0 { 0.25 } else { 1.0 };
                    let (lx, ly) = if i % 2 == 1 && legs.len() == 4 { (h_arm, w_arm) } else { (w_arm, h_arm) };
                    let xf = Xform2D { tx: ox + cx + sx * (o + d), ty: oy + cy + sy * (s + d), rot, sx: 1.0, sy: 1.0 };
                    let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, i), flk * (1.0 - u) * alpha_mul);
                    push_polyline(tris_out, &xf, &[[lx, 0.0], [0.0, 0.0], [0.0, ly]], bw, false, col);
                }
            }
        }
        OrnamentKind::Cross => {
            let sites = build_sites(ctx, false, 8);
            let total = if is_glyphs { sites.len() * 2 } else { count(12.0, 4) };
            for a in 0..total {
                let s = &sites[a % sites.len()];
                let (ux, uy) = if is_glyphs {
                    ((rng.next_f32() - 0.5) * s.w * 3.0, -s.h * (0.9 + rng.next_f32() * 0.6))
                } else {
                    scatter_in_site(s, &mut rng, median_sz)
                };
                let sz_k = (ctx.size * (0.18 + rng.next_f32() * 0.22)) / 10.0;
                let delay = if is_glyphs { if a >= sites.len() { 0.08 } else { 0.0 } } else { a as f32 * 0.06 };
                let off_r = rng.next_f32();
                let rise = ctx.size * (0.1 + rng.next_f32() * 0.2);

                let dt = t - s.start - delay;
                let ex = exit_p((a % 8) as f32 * 0.03);
                if dt < 0.0 || ex >= 1.0 || (is_glyphs && dt > 1.4) {
                    continue;
                }
                let (px, py, aa, _) = site_pos(s, anchors);
                let mut l = ease_out_back(clamp01(dt / 0.3), 3.0) * (1.0 - smooth5(ex));
                let mut u = aa * (1.0 - ex);
                if is_glyphs {
                    let fade = clamp01((dt - 0.6) / 0.8);
                    l *= 1.0 - fade;
                    u *= 1.0 - fade;
                }
                if l <= 0.01 {
                    continue;
                }
                let sc = (sz_k * l).max(0.001);
                let rot = fract_pos(dt / 1.2 + off_r) * FRAC_PI_2 + ex * 4.0;
                let xf = Xform2D {
                    tx: ox + px + ux,
                    ty: oy + py + uy - rise * (t * 0.8 + off_r * TAU).sin(),
                    rot,
                    sx: sc,
                    sy: sc,
                };
                let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, a), u * alpha_mul);
                push_rect(tris_out, &xf, -5.0, -1.4, 10.0, 2.8, col);
                push_rect(tris_out, &xf, -1.4, -5.0, 2.8, 10.0, col);
            }
        }
        OrnamentKind::Zigzag => {
            let tracks = eval_line_tracks(ctx, ctx.size * (2.6 + rng.next_f32() * 1.4), false);
            let i_amp = ctx.size * 0.18;
            let bw = (ctx.size * 0.06).max(1.5);
            let s = exit_p(0.0);
            let l_shift = if (t * 6.0).floor() as i32 % 2 == 0 { 0.0 } else { 0.5 };
            let u_mul = if (t * 3.0).floor() as i32 % 3 == 0 { 1.3 } else { 1.0 };
            for (tx, ty, dx, dy, len, st) in tracks {
                let dt = t - st;
                if dt < 0.0 || s >= 1.0 {
                    continue;
                }
                let d_steps = (len / (ctx.size * 0.34)).round().max(3.0) as usize;
                let f = cheb_smooth(dt / 0.5);
                let p = smooth5(s);
                if f <= p {
                    continue;
                }
                let segs = d_steps * 2;
                let mut pts1 = Vec::with_capacity(segs + 1);
                let mut pts2 = Vec::with_capacity(segs + 1);
                let nx = -dy;
                let ny = dx;
                for u in 0..=segs {
                    let frac = lerp(p, f, u as f32 / segs as f32);
                    let dist = frac * len;
                    let sgn = if ((frac * d_steps as f32 + l_shift) * 2.0).round() as i32 % 2 == 0 { 1.0 } else { -1.0 };
                    let h = sgn * i_amp * u_mul * (frac * 6.0).min(1.0);
                    pts1.push([ox + tx + dx * dist + nx * h, oy + ty + dy * dist + ny * h]);
                    pts2.push([ox + tx - dy * i_amp * 1.8 + dx * lerp(p, f * 0.8, u as f32 / segs as f32) * len + nx * h * 0.6,
                               oy + ty + dx * i_amp * 1.8 + dy * lerp(p, f * 0.8, u as f32 / segs as f32) * len + ny * h * 0.6]);
                }
                let xf = Xform2D::identity();
                push_polyline(tris_out, &xf, &pts1, bw, false, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 0), (1.0 - s) * alpha_mul));
                push_polyline(tris_out, &xf, &pts2, bw * 0.5, false, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 1), 0.6 * (1.0 - s) * alpha_mul));
            }
        }
        OrnamentKind::Wave => {
            let tracks = eval_line_tracks(ctx, ctx.size * 4.0, true);
            let n = count(2.4, 2).min(3).max(2);
            let a = exit_p(0.0);
            let o_beat = 1.0 + 0.6 * (-(t - last_sung) / 0.25).exp();
            let wave_len = ctx.size * 1.6;
            for s_idx in 0..n {
                let amp = ctx.size * (0.22 - s_idx as f32 * 0.05);
                let speed = 0.6 + s_idx as f32 * 0.25;
                let width = (ctx.size * (0.06 - s_idx as f32 * 0.015)).max(1.2);
                let phase = s_idx as f32 * 1.9;
                let al = (1.0 - a) * if s_idx == 0 { 1.0 } else { 0.65 } * alpha_mul;
                let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, s_idx), al);
                for &(tx, ty, dx, dy, len, st) in &tracks {
                    let dt = t - st - s_idx as f32 * 0.08;
                    if dt < 0.0 || a >= 1.0 {
                        continue;
                    }
                    let u = cheb_smooth(dt / 0.7);
                    let d = smooth5(a);
                    if u <= d {
                        continue;
                    }
                    let steps = (len / (ctx.size * 0.12)).round().clamp(16.0, 140.0) as usize;
                    let p_cyc = len / wave_len;
                    let nx = -dy;
                    let ny = dx;
                    let mut pts = Vec::with_capacity(steps + 1);
                    for k in 0..=steps {
                        let frac = lerp(d, u, k as f32 / steps as f32);
                        let dist = frac * len;
                        let off = ((frac * p_cyc - t * speed) * TAU + phase).sin() * amp * o_beat * (PI * frac).sin();
                        pts.push([ox + tx + dx * dist + nx * off, oy + ty + dy * dist + ny * off]);
                    }
                    push_polyline(tris_out, &Xform2D::identity(), &pts, width, false, col);
                }
            }
        }
        OrnamentKind::Halftone => {
            let n = match ctx.spec.placement {
                OrnamentPlacement::Glyphs => 25,
                OrnamentPlacement::Corners => 36,
                _ => count(170.0, 40),
            };
            let sites = build_sites(ctx, true, 6);
            let a_ex = exit_p(0.0);
            for (si, site) in sites.iter().enumerate() {
                let (mut aw, mut ah) = (site.w, site.h);
                match ctx.spec.placement {
                    OrnamentPlacement::Around => {
                        aw = aw * 1.2 + ctx.size * 0.4;
                        ah = ah * 1.35 + ctx.size * 0.6;
                    }
                    OrnamentPlacement::Behind => {
                        aw = aw * 1.15 + ctx.size * 0.3;
                        ah = ah * 1.6 + ctx.size * 0.4;
                    }
                    OrnamentPlacement::Glyphs => {
                        aw *= 1.4;
                        ah *= 1.4;
                    }
                    _ => {}
                }
                let spacing = (ctx.size * 0.18).max(((4.0 * aw * ah) / n.min(260) as f32).sqrt());
                let cols = ((2.0 * aw) / spacing).round().max(2.0) as usize;
                let rows = ((2.0 * ah) / spacing).round().max(2.0) as usize;
                let dir_a = (rng.next_f32() * 4.0).floor() * FRAC_PI_2 + FRAC_PI_4;
                let (sd, cd) = dir_a.sin_cos();
                let diag = aw.hypot(ah).max(1.0);
                let (sx, sy, sa, _) = site_pos(site, anchors);
                let r_dt = t - site.start;
                let col = pick_orn_color(&ctx.palette, ctx.spec.color, si);
                for ri in 0..rows {
                    for ci in 0..cols {
                        let ddx = (ci as f32 - (cols - 1) as f32 * 0.5) * spacing + if ri % 2 == 0 { 0.0 } else { spacing * 0.5 };
                        let ddy = (ri as f32 - (rows - 1) as f32 * 0.5) * spacing;
                        let proj = clamp01(0.5 + ((ddx * cd + ddy * sd) / (2.0 * diag)) * 1.4);
                        let dt_n = r_dt - proj * 0.55;
                        let s = a_ex * 1.6 - (1.0 - proj) * 0.6;
                        let c = ease_out_back(clamp01(dt_n / 0.22), 2.5) * (1.0 - clamp01(s / 0.4));
                        let l = 0.22 * (TAU * (proj * 1.5 - t * 0.4)).sin();
                        let u = clamp01(1.0 - proj * 0.9 + l);
                        let d_sz = spacing * 0.92 * u * c;
                        if d_sz > 0.4 && dt_n > 0.0 {
                            sprites_out.push(SpriteInstance::from_id(
                                SpriteId::Dot, ox + sx + ddx, oy + sy + ddy, d_sz, d_sz, 0.0, col, 0.75 * sa * alpha_mul,
                            ));
                        }
                    }
                }
            }
        }
        OrnamentKind::Confetti => {
            let sites = build_sites(ctx, false, 6);
            let n = count(26.0, 8);
            let o_ex = exit_p(0.0);
            for r in 0..n {
                let s = &sites[r % sites.len()];
                let x0 = (rng.next_f32() * 2.0 - 1.0) * (s.w + ctx.size);
                let period = 3.0 + rng.next_f32() * 2.5;
                let offset = rng.next_f32();
                let sway = ctx.size * (0.2 + rng.next_f32() * 0.35);
                let sway_freq = 0.4 + rng.next_f32() * 0.5;
                let flip = 3.0 + rng.next_f32() * 6.0;
                let spin = (rng.next_f32() - 0.5) * 6.0;
                let sz = ctx.size * (0.2 + rng.next_f32() * 0.14);
                let aspect = if r % 3 == 2 { 1.0 } else { 0.5 + rng.next_f32() * 0.3 };
                let delay = (r % 5) as f32 * 0.02;
                let ang = -FRAC_PI_2 + (rng.next_f32() - 0.5) * 2.4;
                let spd = ctx.size * (3.0 + rng.next_f32() * 4.0);
                let dt = t - s.start - delay;
                if dt < 0.0 || o_ex >= 1.0 {
                    continue;
                }
                let (px, py, sa, _) = site_pos(s, anchors);
                let top = -s.h - ctx.size * 2.0;
                let bot = s.h + ctx.size * 1.5;
                let (u, mut d, f) = if dt < 2.2 {
                    let grav = ctx.size * 1.6;
                    let ex = (-2.6 * dt).exp();
                    let k = (1.0 - ex) / 2.6;
                    (
                        ang.cos() * spd * k + (dt * sway_freq * TAU).sin() * sway * (1.0 - ex),
                        ang.sin() * spd * k + grav * (dt - k),
                        1.0 - clamp01((dt - 1.8) / 0.4),
                    )
                } else {
                    let e = fract_pos((dt - 2.2) / period + offset);
                    (
                        x0 + (dt * sway_freq * TAU).sin() * sway,
                        lerp(top, bot, e),
                        clamp01(e / 0.1) * clamp01((1.0 - e) / 0.15),
                    )
                };
                d += ctx.size * 3.0 * o_ex * o_ex;
                let p_f = (dt * flip).cos();
                if f > 0.01 {
                    sprites_out.push(SpriteInstance::from_id(
                        if r % 3 == 2 { SpriteId::Triangle } else { SpriteId::Square },
                        ox + px + u, oy + py + d,
                        sz * p_f.abs().max(0.08), sz * aspect,
                        dt * spin,
                        pick_orn_color(&ctx.palette, ctx.spec.color, r),
                        f * (1.0 - o_ex) * sa * (0.75 + 0.25 * p_f.abs()) * alpha_mul,
                    ));
                }
            }
        }
        OrnamentKind::Shards => {
            let radial = matches!(ctx.spec.placement, OrnamentPlacement::Behind | OrnamentPlacement::Around | OrnamentPlacement::Screen);
            let sites = build_sites(ctx, true, 8);
            let per = if is_glyphs { 4 } else { (count(18.0, 5) / sites.len().max(1)).max(3) };
            let ex = exit_p(0.0);
            for (a, s) in sites.iter().enumerate() {
                let (px, py, sa, _) = site_pos(s, anchors);
                let dt = t - s.start;
                for si in 0..per {
                    let ang = (TAU * (si as f32 + rng.next_f32() * 0.8)) / per as f32 + a as f32;
                    let c_a = ang.cos();
                    let s_a = ang.sin();
                    let edge = if radial {
                        1.0 / ((c_a / (s.w + ctx.size * 0.2)).powi(2) + (s_a / (s.h + ctx.size * 0.2)).powi(2)).sqrt().max(1e-4)
                    } else {
                        s.w * 0.8
                    };
                    let reach = ctx.size * if is_glyphs { 0.6 + rng.next_f32() * 0.6 } else { 0.8 + rng.next_f32() * 1.6 };
                    let sz = ctx.size * if is_glyphs { 0.14 + rng.next_f32() * 0.1 } else { 0.18 + rng.next_f32() * 0.22 };
                    let rot0 = rng.next_f32() * TAU;
                    let spin = (rng.next_f32() - 0.5) * 10.0;
                    let stretch = 1.3 + rng.next_f32() * 0.8;
                    if dt < 0.0 || ex >= 1.0 || (is_glyphs && dt > 1.1) {
                        continue;
                    }
                    let c = reach * (1.0 - (-5.0 * dt).exp()) + ctx.size * 0.08 * dt + ctx.size * 4.0 * smooth5(ex);
                    let l = edge + c;
                    let mut u = ease_out_back(clamp01(dt / 0.2), 2.0) * lerp(1.0, 0.7, clamp01(dt / 3.0)) * (1.0 - ex);
                    let mut d = sa * (1.0 - ex);
                    if is_glyphs {
                        let k = clamp01((dt - 0.4) / 0.7);
                        u *= 1.0 - k;
                        d *= 1.0 - k;
                    }
                    if u > 0.01 {
                        sprites_out.push(SpriteInstance::from_id(
                            SpriteId::Triangle,
                            ox + px + c_a * l, oy + py + s_a * l,
                            sz * u, sz * u * stretch,
                            rot0 + spin * (1.0 - (-2.0 * dt).exp()) + 0.2 * dt,
                            pick_orn_color(&ctx.palette, ctx.spec.color, a + si),
                            d * alpha_mul,
                        ));
                    }
                }
            }
        }
        OrnamentKind::DashCircle => {
            let sw = (ctx.size * 0.05).max(1.5);
            let ex = exit_p(0.0);
            for (si, s) in build_sites(ctx, true, 6).iter().enumerate() {
                let rad = if is_glyphs { s.w * 1.35 } else { glyph_radius(s) * 1.05 };
                let r_in = rad * 0.84;
                let (px, py, sa, _) = site_pos(s, anchors);
                let dt = t - s.start;
                let g_fade = if is_glyphs { clamp01((dt - 1.0) / 0.4) } else { 0.0 };
                if dt < 0.0 || ex >= 1.0 || g_fade >= 1.0 {
                    continue;
                }
                let sc = lerp(0.55, 1.0, ease_out_back(clamp01(dt / 0.5), 2.0)) * (1.0 + 0.3 * smooth5(ex));
                let d_rot = (1.0 - cheb_smooth(dt / 0.9)) * PI * 1.2;
                let al = clamp01(dt / 0.1) * (1.0 - ex) * (1.0 - g_fade) * sa * alpha_mul;
                let dashes = if rad > ctx.size * 2.0 { 36 } else { 18 };
                let xf_out = Xform2D { tx: ox + px, ty: oy + py, rot: 0.35 * t + d_rot + ex * ex * 3.0, sx: sc, sy: sc };
                let col_out = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si), al);
                for k in 0..dashes {
                    let a0 = (k as f32 * TAU) / dashes as f32;
                    let a1 = a0 + (TAU / dashes as f32) * 0.55;
                    push_ring_stroke(tris_out, &xf_out, 0.0, 0.0, rad, rad, sw, a0, a1, 3, col_out);
                }
                let xf_in = Xform2D {
                    tx: ox + px, ty: oy + py,
                    rot: -stepped_bounce((t - s.start) / 0.5, 0.35) * (PI / 18.0) - d_rot,
                    sx: sc, sy: sc,
                };
                let col_in = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si + 1), al * 0.85);
                for k in 0..(dashes * 2) {
                    let a0 = (k as f32 * TAU) / (dashes * 2) as f32;
                    push_circle(tris_out, &xf_in, a0.cos() * r_in, a0.sin() * r_in, sw * 0.7, col_in);
                }
            }
        }
        OrnamentKind::Squares => {
            let radial = matches!(ctx.spec.placement, OrnamentPlacement::Behind | OrnamentPlacement::Around | OrnamentPlacement::Screen);
            let n = count(3.2, 2).clamp(2, 4);
            let sw = (ctx.size * 0.05).max(1.5);
            let pad = ctx.size * 0.35;
            for (si, s) in build_sites(ctx, true, 5).iter().enumerate() {
                let (px, py, sa, _) = site_pos(s, anchors);
                for k in 0..n {
                    let lw = if radial { s.w + pad * (k + 1) as f32 } else { s.w * (1.1 + 0.3 * k as f32) };
                    let lh = if radial { s.h + pad * (k + 1) as f32 } else { lw };
                    let dt = t - s.start - k as f32 * 0.07;
                    let ex = exit_p((n - 1 - k) as f32 * 0.05).max(if is_glyphs { clamp01((dt - 1.1) / 0.4) } else { 0.0 });
                    if dt < 0.0 || ex >= 1.0 {
                        continue;
                    }
                    let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let d = dt + k as f32 * 0.25;
                    let rot = if radial {
                        let sgn = if (d.floor() as i32) % 2 == 0 { 1.0 } else { -1.0 };
                        dir * 0.09 * lerp(-sgn, sgn, ease_out_back(clamp01(fract_pos(d) / 0.35), 2.0))
                    } else {
                        dir * stepped_bounce(d, 0.35) * FRAC_PI_4
                    };
                    let sc = (ease_out_back(clamp01(dt / 0.4), 2.2) * (1.0 - ex * ex)).max(0.001);
                    let al = clamp01(dt / 0.06) * (1.0 - ex) * sa * alpha_mul;
                    let xf = Xform2D { tx: ox + px, ty: oy + py, rot, sx: sc, sy: sc };
                    let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si + k), al);
                    push_polyline(tris_out, &xf, &[[-lw, -lh], [lw, -lh], [lw, lh], [-lw, lh]], sw * if k == 0 { 1.5 } else { 1.0 }, true, col);
                }
            }
        }
        OrnamentKind::Streaks => {
            let sites = build_sites(ctx, false, 6);
            let n = count(if ctx.spec.placement == OrnamentPlacement::Screen { 30.0 } else { 20.0 }, 6);
            let a = exit_p(0.0);
            for r in 0..n {
                let s = &sites[r % sites.len()];
                let (ox_s, _) = scatter_in_site(s, &mut rng, median_sz);
                let y0 = rng.next_f32();
                let len = ctx.size * (1.4 + rng.next_f32() * 2.6);
                let thick = (ctx.size * (0.025 + rng.next_f32() * 0.05)).max(1.0);
                let spd = ctx.size * (5.0 + rng.next_f32() * 7.0);
                let dly = rng.next_f32() * 0.3;
                let dt = t - s.start - dly;
                if dt < 0.0 || a >= 1.0 {
                    continue;
                }
                let (px, py, sa, _) = site_pos(s, anchors);
                let top = -s.h - ctx.size * 2.0 - len;
                let span = s.h * 2.0 + ctx.size * 4.0 + len * 2.0;
                let l_spd = spd * (dt + 2.0 * a * a);
                let u = top + wrap_mod(y0 * span + l_spd, span);
                let d = (u - top) / span;
                let f = clamp01(d / 0.15) * clamp01((1.0 - d) / 0.15);
                let flk = if pseudo_noise((t * 15.0).floor(), (r * 13 + 1) as f32) < 0.2 { 0.3 } else { 1.0 };
                if f > 0.01 {
                    sprites_out.push(SpriteInstance::from_id(
                        SpriteId::Streak, ox + px + ox_s, oy + py + u, thick, len * (1.0 + a), PI,
                        pick_orn_color(&ctx.palette, ctx.spec.color, r), f * flk * clamp01(dt / 0.25) * (1.0 - a) * sa * 0.85 * alpha_mul,
                    ));
                }
            }
        }
        OrnamentKind::Petals => {
            let sites = build_sites(ctx, false, 4);
            let n = count(16.0, 5);
            let a = exit_p(0.0);
            for r in 0..n {
                let s = &sites[r % sites.len()];
                let x0 = (rng.next_f32() * 2.0 - 1.0) * (s.w + ctx.size * 1.5);
                let period = 4.5 + rng.next_f32() * 3.0;
                let offset = rng.next_f32();
                let sway = ctx.size * (0.3 + rng.next_f32() * 0.4);
                let sway_f = 0.25 + rng.next_f32() * 0.3;
                let flip = 1.5 + rng.next_f32() * 2.5;
                let spin = (rng.next_f32() - 0.5) * 2.0;
                let sz = ctx.size * (0.22 + rng.next_f32() * 0.16);
                let dly = r as f32 * 0.05;
                let dt = t - s.start - dly;
                if dt < 0.0 || a >= 1.0 {
                    continue;
                }
                let (px, py, sa, _) = site_pos(s, anchors);
                let top = -s.h - ctx.size * 2.0;
                let bot = s.h + ctx.size * 1.5;
                let l = fract_pos(dt / period + offset);
                let u = s.w + ctx.size * 2.0;
                let d = wrap_mod(x0 + u + l * ctx.size * 2.5 + u, u * 2.0) - u + (dt * sway_f * TAU).sin() * sway + ctx.size * 6.0 * a * a;
                let f_y = lerp(top, bot, l);
                let p_f = (dt * flip).cos();
                let m = clamp01(l / 0.1) * clamp01((1.0 - l) / 0.15) * clamp01(dt / 0.3);
                let h = ease_out_back(clamp01(dt / 0.35), 2.0);
                if m > 0.01 {
                    sprites_out.push(SpriteInstance::from_id(
                        SpriteId::Petal, ox + px + d, oy + py + f_y,
                        sz * p_f.abs().max(0.1) * h, sz * 1.35 * h,
                        0.6 + (dt * 0.9 + offset * TAU).sin() * 0.7 + dt * spin * 0.2,
                        pick_orn_color(&ctx.palette, ctx.spec.color, r), m * (1.0 - a) * sa * 0.9 * alpha_mul,
                    ));
                }
            }
        }
        OrnamentKind::Stamp => {
            let n = ctx.size * 0.6;
            let mut r_rad = ctx.size * 0.72;
            let c_pick = (rng.next_f32() * 4.0).floor() as usize;
            let sc_x = if c_pick == 0 || c_pick == 3 { -1.0 } else { 1.0 };
            let sc_y = if c_pick < 2 { -1.0 } else { 1.0 };
            let mut is_bg = false;
            let (sx, sy) = match ctx.spec.placement {
                OrnamentPlacement::Behind => {
                    r_rad = ctx.hw.min(ctx.hh) * 1.1 + ctx.size * 0.3;
                    is_bg = true;
                    (ctx.cx, ctx.cy)
                }
                OrnamentPlacement::Screen => {
                    r_rad = ctx.width.min(ctx.height) * 0.08 * ctx.spec.scale;
                    (sc_x * ctx.width * 0.36, sc_y * ctx.height * 0.32)
                }
                OrnamentPlacement::LineStart => (
                    if ctx.vertical { ctx.cx } else { ctx.cx - ctx.hw - n - r_rad },
                    if ctx.vertical { ctx.cy - ctx.hh - n - r_rad } else { ctx.cy },
                ),
                OrnamentPlacement::LineEnd | OrnamentPlacement::Glyphs => (
                    if ctx.vertical { ctx.cx } else { ctx.cx + ctx.hw + n * 0.6 + r_rad },
                    if ctx.vertical { ctx.cy + ctx.hh + n * 0.6 + r_rad } else { ctx.cy + ctx.hh * 0.4 },
                ),
                _ => (ctx.cx + sc_x * (ctx.hw + r_rad * 0.6), ctx.cy + sc_y * (ctx.hh + r_rad * 0.5)),
            };
            let stamp_chars = ["花", "火", "夏", "夜", "空", "光"];
            let ch = stamp_chars[((rng.next_f32() * 6.0).floor() as usize) % 6];
            let target_rot = (rng.next_f32() - 0.5) * 0.3;
            let dt = t - ctx.start;
            let s = exit_p(0.0);
            if dt < 0.0 || s >= 1.0 {
                return;
            }
            let (mut sc, rot) = if dt < 0.18 {
                let e = smooth5(dt / 0.18);
                (lerp(2.4, 1.0, e), lerp(-0.5, target_rot, e))
            } else {
                let e = dt - 0.18;
                (1.0 + 0.14 * (-e * 9.0).exp() * (e * 38.0).cos(), target_rot + 0.02 * (t * 0.6).sin())
            };
            sc = (sc * (1.0 - s.powf(2.4))).max(0.001);
            let blink = if s > 0.6 && ((s * 20.0).floor() as i32) % 2 != 0 { 0.3 } else { 1.0 };
            let al = clamp01(dt / 0.06) * if is_bg { 0.3 } else { 1.0 } * blink * alpha_mul;
            let c0 = pick_orn_color(&ctx.palette, ctx.spec.color, 0);
            let col0 = rgb_u32_to_rgba(c0, al);
            let xf = Xform2D { tx: ox + sx, ty: oy + sy, rot, sx: sc, sy: sc };
            push_ring_stroke(tris_out, &xf, 0.0, 0.0, r_rad, r_rad, r_rad * 0.1, 0.0, TAU, 32, col0);
            push_ring_stroke(tris_out, &xf, 0.0, 0.0, r_rad * 0.8, r_rad * 0.8, r_rad * 0.035, 0.0, TAU, 32, col0);
            let f_px = (r_rad * 1.02 * sc).max(8.0);
            emit_centered_text_glyphs(ch, ox + sx, oy + sy, f_px, 0.0, rot, c0, al, FontStyleKind::SerifBold, atlas, glyphs_out);

            let ring_dt = dt - 0.18;
            let ring_f = clamp01(ring_dt / 0.45);
            if ring_dt >= 0.0 && ring_f < 1.0 {
                let r_sz = r_rad * 2.0 * (1.0 + 0.9 * cheb_smooth(ring_f));
                sprites_out.push(SpriteInstance::from_id(
                    SpriteId::Ring, ox + sx, oy + sy, r_sz, r_sz, 0.0,
                    pick_orn_color(&ctx.palette, ctx.spec.color, 1),
                    (1.0 - ring_f).powi(2) * if is_bg { 0.3 } else { 0.8 } * alpha_mul,
                ));
            }
        }
        OrnamentKind::Rays => {
            let radial = matches!(ctx.spec.placement, OrnamentPlacement::Behind | OrnamentPlacement::Screen);
            let base_a = if radial { 0.26 } else { 0.45 };
            let ex = exit_p(0.0);
            let beat = (-(t - last_sung) / 0.15).exp();
            for (si, s) in build_sites(ctx, true, 3).iter().enumerate() {
                let rad = match ctx.spec.placement {
                    OrnamentPlacement::Screen => ctx.width.hypot(ctx.height) * 0.6,
                    OrnamentPlacement::Behind | OrnamentPlacement::Around => s.w.hypot(s.h) * 1.7,
                    _ => s.w * 2.4,
                };
                let rays = if is_glyphs { 8 } else { count(12.0, 6).max(6) };
                let (px, py, sa, _) = site_pos(s, anchors);
                let dt = t - s.start;
                if dt < 0.0 || ex >= 1.0 || (is_glyphs && dt > 1.2) {
                    continue;
                }
                let mut sc = ease_out_back(clamp01(dt / 0.6), 1.6) * (1.0 + 0.03 * (TAU * t * 0.8).sin() + 0.04 * beat) * (1.0 + 0.25 * ex);
                let mut al = base_a * clamp01(dt / 0.1) * (1.0 - ex);
                if is_glyphs {
                    let k = clamp01((dt - 0.5) / 0.7);
                    al *= 1.0 - k;
                    sc *= 1.0 + 0.3 * k;
                }
                let dir = if si % 2 == 0 { 1.0 } else { -1.0 };
                let rot = dir * (t * 0.12 - 0.8 * (1.0 - cheb_smooth(dt / 0.8)) + ex * ex * 1.5);
                let xf = Xform2D { tx: ox + px, ty: oy + py, rot, sx: sc.max(0.001), sy: sc.max(0.001) };
                let col = rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, si), al * sa * alpha_mul);
                for ri in 0..rays {
                    let a0 = (ri as f32 * TAU) / rays as f32;
                    let a1 = a0 + (TAU / rays as f32) * 0.5;
                    push_fan_poly(tris_out, &xf, &[[0.0, 0.0], [a0.cos() * rad, a0.sin() * rad], [a1.cos() * rad, a1.sin() * rad]], col);
                }
            }
        }
        OrnamentKind::Underline => {
            let sw = |sz: f32| (sz * 0.09 * ctx.spec.scale).max(2.0);
            let s_ex = exit_p(0.0);
            if matches!(ctx.spec.placement, OrnamentPlacement::Glyphs | OrnamentPlacement::Corners) || ctx.settled_anchors.is_empty() {
                let nb: Vec<(usize, &GlyphAnchor)> = ctx.settled_anchors.iter().enumerate().filter(|(_, a)| !a.blank).collect();
                for (ni, (gi, ga)) in nb.into_iter().enumerate() {
                    let cur = anchors.get(gi).unwrap_or(ga);
                    let h_al = cur.alpha * (1.0 - s_ex) * alpha_mul;
                    let g = t - ga.sung_at;
                    let lo = smooth5(clamp01((t - ga.sung_end - 0.1) / 0.25));
                    let hi = if g < 0.0 { 0.0 } else { ease_out_cubic(clamp01(g / 0.18)) };
                    let y_len = cur.size * 1.04;
                    let bx = if ctx.vertical { cur.x + cur.size * 0.6 } else { cur.x - y_len * 0.5 };
                    let by = if ctx.vertical { cur.y - y_len * 0.5 } else { cur.y + cur.size * 0.6 };
                    let thick = sw(cur.size);
                    if hi - lo > 0.002 && h_al > 0.01 {
                        let u = ((lo + hi) * 0.5) * y_len;
                        let d = (hi - lo) * y_len;
                        let xf = Xform2D::identity();
                        if ctx.vertical {
                            push_rect(tris_out, &xf, ox + bx - thick * 0.5, oy + by + u - d * 0.5, thick, d, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, ni), h_al));
                        } else {
                            push_rect(tris_out, &xf, ox + bx + u - d * 0.5, oy + by - thick * 0.5, d, thick, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, ni), h_al));
                        }
                    }
                    let e_hi = if g < 0.06 { 0.0 } else { ease_out_cubic(clamp01((g - 0.06) / 0.2)) };
                    let e_lo = smooth5(clamp01((t - ga.sung_end - 0.16) / 0.25));
                    if e_hi - e_lo > 0.002 && h_al > 0.01 {
                        let u = ((e_lo + e_hi) * 0.5) * y_len;
                        let d = (e_hi - e_lo) * y_len;
                        let ex_off = thick * 1.6;
                        let xf = Xform2D::identity();
                        if ctx.vertical {
                            push_rect(tris_out, &xf, ox + bx + ex_off - thick * 0.175, oy + by + u - d * 0.5, thick * 0.35, d, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, ni + 1), h_al * 0.9));
                        } else {
                            push_rect(tris_out, &xf, ox + bx + u - d * 0.5, oy + by + ex_off - thick * 0.175, d, thick * 0.35, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, ni + 1), h_al * 0.9));
                        }
                    }
                }
            } else {
                let mut sorted: Vec<&GlyphAnchor> = ctx.settled_anchors.iter().filter(|a| !a.blank).collect();
                sorted.sort_by(|a, b| a.sung_at.total_cmp(&b.sung_at));
                if let (Some(first), Some(last)) = (sorted.first(), sorted.last()) {
                    let c = ctx.size * 0.3;
                    let is_s = ctx.spec.placement == OrnamentPlacement::LineStart;
                    let is_e = ctx.spec.placement == OrnamentPlacement::LineEnd;
                    let mut g_acc = 0.0f32;
                    for a in &sorted {
                        if t >= a.sung_at {
                            g_acc += clamp01((t - a.sung_at) / (a.sung_end - a.sung_at).max(0.08));
                        }
                    }
                    let u1 = cheb_smooth(g_acc / sorted.len() as f32);
                    let u0 = smooth5(clamp01((t - last.sung_end - 0.15) / 0.35));
                    let y_b = 1.0 + 0.5 * (-(t - last_sung) / 0.15).exp();
                    let thick = sw(ctx.size / ctx.spec.scale) * if is_s || is_e { y_b } else { 1.2 };
                    let x_al = (1.0 - s_ex) * if t >= first.sung_at { 1.0 } else { 0.0 } * alpha_mul;
                    let m_len = ctx.size * 1.2;
                    let p_len = if ctx.vertical { ctx.hh * 2.0 } else { ctx.hw * 2.0 };
                    if is_s || is_e {
                        let nx = if ctx.vertical { ctx.cx - m_len * 0.5 } else if is_s { ctx.cx - ctx.hw - c - m_len } else { ctx.cx + ctx.hw + c };
                        let ny = if ctx.vertical { if is_s { ctx.cy - ctx.hh - c - m_len } else { ctx.cy + ctx.hh + c } } else { ctx.cy - m_len * 0.5 };
                        let s_prog = ease_out_back(clamp01((t - first.sung_at) / 0.3), 2.0);
                        if s_prog - u0 > 0.002 && x_al > 0.01 {
                            let u = ((u0 + s_prog) * 0.5) * m_len;
                            let d = (s_prog - u0) * m_len;
                            if ctx.vertical {
                                push_rect(tris_out, &Xform2D::identity(), ox + ctx.cx - thick * 0.5, oy + ny + u - d * 0.5, thick, d, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 0), x_al));
                            } else {
                                push_rect(tris_out, &Xform2D::identity(), ox + nx + u - d * 0.5, oy + ctx.cy - thick * 0.5, d, thick, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 0), x_al));
                            }
                        }
                    } else {
                        let sx = if ctx.vertical { ctx.cx + ctx.hw + c } else { ctx.cx - ctx.hw };
                        let sy = if ctx.vertical { ctx.cy - ctx.hh } else { ctx.cy + ctx.hh + c };
                        if u1 - u0 > 0.002 && x_al > 0.01 {
                            let u = ((u0 + u1) * 0.5) * p_len;
                            let d = (u1 - u0) * p_len;
                            if ctx.vertical {
                                push_rect(tris_out, &Xform2D::identity(), ox + sx - thick * 0.5, oy + sy + u - d * 0.5, thick, d, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 0), x_al));
                            } else {
                                push_rect(tris_out, &Xform2D::identity(), ox + sx + u - d * 0.5, oy + sy - thick * 0.5, d, thick, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 0), x_al));
                            }
                        }
                        let e_u1 = (u1 - 0.04).max(0.0);
                        if e_u1 - u0 > 0.002 && x_al > 0.01 {
                            let u = ((u0 + e_u1) * 0.5) * p_len;
                            let d = (e_u1 - u0) * p_len;
                            let ex_off = thick * 1.6;
                            if ctx.vertical {
                                push_rect(tris_out, &Xform2D::identity(), ox + sx + ex_off - thick * 0.175, oy + sy + u - d * 0.5, thick * 0.35, d, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 1), x_al * 0.9));
                            } else {
                                push_rect(tris_out, &Xform2D::identity(), ox + sx + u - d * 0.5, oy + sy + ex_off - thick * 0.175, d, thick * 0.35, rgb_u32_to_rgba(pick_orn_color(&ctx.palette, ctx.spec.color, 1), x_al * 0.9));
                            }
                        }
                    }
                }
            }
        }
        OrnamentKind::DotsLine => {
            let r_sp = ctx.size * 0.3;
            let s_pad = ctx.size * 0.45;
            let nearest_sung = |coord: f32| -> f32 {
                let mut best = f32::INFINITY;
                let mut st = ctx.start + 0.6;
                for a in &ctx.settled_anchors {
                    if a.blank {
                        continue;
                    }
                    let d = (if ctx.vertical { a.y } else { a.x } - coord).abs();
                    if d < best {
                        best = d;
                        st = a.sung_at;
                    }
                }
                st
            };
            // `(x, y, order, lit_at, sz, glyph_idx)`
            let mut dots: Vec<(f32, f32, f32, f32, f32, isize)> = Vec::new();
            let mut add_line = |lx: f32, ly: f32, dx: f32, dy: f32, len: f32, taper: bool| {
                let d_cnt = (len / r_sp).round().max(3.0).min(count(48.0, 8) as f32) as usize;
                for r in 0..d_cnt {
                    let f = if d_cnt == 1 { 0.0 } else { r as f32 / (d_cnt - 1) as f32 };
                    let px = lx + dx * f * len;
                    let py = ly + dy * f * len;
                    let sz = ctx.size * if taper { 0.14 * (1.0 - f * 0.7) } else { 0.12 };
                    dots.push((px, py, f, nearest_sung(if ctx.vertical { py } else { px }), sz, -1));
                }
            };
            match ctx.spec.placement {
                OrnamentPlacement::Glyphs => {
                    let nb: Vec<(usize, &GlyphAnchor)> = ctx.settled_anchors.iter().enumerate().filter(|(_, a)| !a.blank).collect();
                    let denom = nb.len().saturating_sub(1).max(1) as f32;
                    for (idx, (gi, a)) in nb.into_iter().enumerate() {
                        dots.push((
                            if ctx.vertical { a.size * 0.62 } else { 0.0 },
                            if ctx.vertical { 0.0 } else { a.size * 0.62 },
                            idx as f32 / denom,
                            a.sung_at,
                            ctx.size * 0.16,
                            gi as isize,
                        ));
                    }
                }
                OrnamentPlacement::LineStart | OrnamentPlacement::LineEnd => {
                    let r_s = if ctx.spec.placement == OrnamentPlacement::LineStart { -1.0 } else { 1.0 };
                    let i_len = ctx.size * 3.0;
                    if ctx.vertical {
                        add_line(ctx.cx, ctx.cy + r_s * (ctx.hh + s_pad), 0.0, r_s, i_len, true);
                    } else {
                        add_line(ctx.cx + r_s * (ctx.hw + s_pad), ctx.cy, r_s, 0.0, i_len, true);
                    }
                }
                OrnamentPlacement::Screen => {
                    let tw = ctx.width * 0.5;
                    if ctx.vertical {
                        add_line(ctx.cx + ctx.hw + s_pad * 2.0, -ctx.height * 0.5, 0.0, 1.0, ctx.height, false);
                    } else {
                        add_line(-tw, ctx.cy + ctx.hh + s_pad * 1.8, 1.0, 0.0, tw * 2.0, false);
                    }
                }
                OrnamentPlacement::Corners => {
                    let t_l = ctx.size * 1.5;
                    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                        let ix = ctx.cx + sx * (ctx.hw + s_pad);
                        let iy = ctx.cy + sy * (ctx.hh + s_pad);
                        add_line(ix, iy, -sx, 0.0, t_l, true);
                        add_line(ix, iy, 0.0, -sy, t_l * 0.7, true);
                    }
                }
                _ => {
                    if ctx.vertical {
                        add_line(ctx.cx + ctx.hw + s_pad, ctx.cy - ctx.hh, 0.0, 1.0, ctx.hh * 2.0, false);
                        if ctx.spec.placement == OrnamentPlacement::Around {
                            add_line(ctx.cx - ctx.hw - s_pad, ctx.cy + ctx.hh, 0.0, -1.0, ctx.hh * 2.0, false);
                        }
                    } else {
                        add_line(ctx.cx - ctx.hw, ctx.cy + ctx.hh + s_pad, 1.0, 0.0, ctx.hw * 2.0, false);
                        if ctx.spec.placement == OrnamentPlacement::Around {
                            add_line(ctx.cx + ctx.hw, ctx.cy - ctx.hh - s_pad, -1.0, 0.0, ctx.hw * 2.0, false);
                        }
                    }
                }
            }
            let r_ex = exit_p(0.0);
            let wave_p = fract_pos((t - ctx.start) / 2.4);
            for (idx, (mut px, mut py, ord, lit_at, sz, gi)) in dots.into_iter().enumerate() {
                let dt = t - ctx.start - ord * 0.5;
                if dt < 0.0 || r_ex * 1.4 - ord * 0.4 >= 0.5 {
                    continue;
                }
                let mut m_al = 1.0f32;
                if gi >= 0
                    && let Some(a) = anchors.get(gi as usize)
                {
                    px += a.x;
                    py += a.y;
                    m_al = a.alpha;
                }
                let h = t >= lit_at;
                let g = if h { 1.0 + 0.8 * (-(t - lit_at) / 0.12).exp() } else { 1.0 };
                let wave = (1.0 - (wave_p - ord).abs() * 12.0).max(0.0);
                let v = sz * if h { 1.0 } else { 0.6 } * g * ease_out_back(clamp01(dt / 0.2), 2.5) * (1.0 + wave * 0.6);
                if v > 0.3 {
                    sprites_out.push(SpriteInstance::from_id(
                        SpriteId::Dot, ox + px, oy + py, v, v, 0.0,
                        pick_orn_color(&ctx.palette, ctx.spec.color, idx),
                        m_al * if h { 1.0 } else { 0.35 + wave * 0.5 } * alpha_mul,
                    ));
                }
            }
        }
        OrnamentKind::Glints => {
            let rect_pt = |phase: f32, hw: f32, hh: f32| -> (f32, f32) {
                let r = 4.0 * (hw + hh);
                let mut i = fract_pos(phase) * r;
                if i < 2.0 * hw {
                    (-hw + i, -hh)
                } else {
                    i -= 2.0 * hw;
                    if i < 2.0 * hh {
                        (hw, -hh + i)
                    } else {
                        i -= 2.0 * hh;
                        if i < 2.0 * hw {
                            (hw - i, hh)
                        } else {
                            i -= 2.0 * hw;
                            (-hw, hh - i)
                        }
                    }
                }
            };
            let ex = exit_p(0.0);
            if is_glyphs || ctx.settled_anchors.is_empty() {
                let n = count(16.0, 4);
                let nb: Vec<(usize, &GlyphAnchor)> = ctx.settled_anchors.iter().enumerate().filter(|(_, a)| !a.blank).collect();
                let pick_n = if nb.is_empty() { n } else { n.min(nb.len()) };
                let s0 = build_sites(ctx, true, 1)[0];
                for i in 0..pick_n {
                    let (trig, gi) = if nb.is_empty() {
                        let span = (ctx.exit_at - ctx.start).max(0.5);
                        (ctx.start + (span * i as f32) / pick_n.max(1) as f32, -1isize)
                    } else {
                        let idx = (((i as f32 + 0.5) * nb.len() as f32) / pick_n as f32).floor() as usize;
                        let (gi, a) = nb[idx];
                        (ctx.start.max(a.sung_at), gi as isize)
                    };
                    let corner = (rng.next_f32() * 4.0).floor() * 0.25;
                    let c = t - trig;
                    if c < 0.0 || ex >= 1.0 {
                        continue;
                    }
                    let (px, py, aa, sz_g) = if gi >= 0 {
                        let a = &anchors[gi as usize];
                        (a.x, a.y, a.alpha, a.size)
                    } else {
                        let (ax, ay, aa, _) = site_pos(&s0, anchors);
                        (ax, ay, aa, ctx.size)
                    };
                    let rad = sz_g * 0.56;
                    let y = clamp01(c / 0.55);
                    if y < 1.0 {
                        let x = cheb_smooth(y);
                        let (sx, sy) = rect_pt(x, rad, rad);
                        let (tx, ty) = rect_pt((x - 0.08).max(0.0), rad, rad);
                        let e_sz = ctx.size * 0.35;
                        sprites_out.push(SpriteInstance::from_id(SpriteId::Glow, ox + px + sx, oy + py + sy, e_sz, e_sz, 0.0, pick_orn_color(&ctx.palette, ctx.spec.color, i), aa * alpha_mul));
                        sprites_out.push(SpriteInstance::from_id(SpriteId::Dot, ox + px + tx, oy + py + ty, e_sz * 0.25, e_sz * 0.25, 0.0, pick_orn_color(&ctx.palette, ctx.spec.color, i), aa * 0.7 * alpha_mul));
                    }
                    let k = c - 0.55;
                    if k >= 0.0 {
                        let a_spr = (1.0 - (-6.0 * k).exp() * (k * 2.5 * TAU).cos()) * (0.55 + 0.45 * (t * 7.0 + corner * 20.0).sin());
                        let j = ctx.size * 0.4 * a_spr * (1.0 - smooth5(ex));
                        if j > 0.5 {
                            let (dx, dy) = rect_pt(corner, rad, rad);
                            sprites_out.push(SpriteInstance::from_id(SpriteId::Star4, ox + px + dx, oy + py + dy, j, j, 0.0, pick_orn_color(&ctx.palette, ctx.spec.color, i), aa * (1.0 - ex) * alpha_mul));
                        }
                    }
                }
            } else {
                let o_beat = (-(t - last_sung) / 0.2).exp();
                for (si, s) in build_sites(ctx, true, 1).iter().enumerate() {
                    let (px, py, sa, _) = site_pos(s, anchors);
                    let r = t - s.start;
                    if r < 0.0 || ex >= 1.0 {
                        continue;
                    }
                    let l = s.w + ctx.size * 0.15;
                    let u = s.h + ctx.size * 0.15;
                    let f = clamp01(r / 0.2) * (1.0 - ex) * sa * alpha_mul;
                    let h_sz = ctx.size * (0.3 + 0.25 * o_beat);
                    for (ri, phase) in [0.0f32, 0.5].into_iter().enumerate() {
                        let d = phase + r / 2.8 + (0.1 * stepped_bounce(r * 1.2, 0.3)) / 1.2;
                        let col = pick_orn_color(&ctx.palette, ctx.spec.color, si + ri);
                        let (hx, hy) = rect_pt(d, l, u);
                        sprites_out.push(SpriteInstance::from_id(SpriteId::Glow, ox + px + hx, oy + py + hy, h_sz, h_sz, 0.0, col, f));
                        for k in 0..3 {
                            let (tx, ty) = rect_pt(d - 0.012 * (k as f32 + 1.0), l, u);
                            let t_sz = h_sz * 0.3 * (1.0 - k as f32 * 0.25);
                            sprites_out.push(SpriteInstance::from_id(SpriteId::Dot, ox + px + tx, oy + py + ty, t_sz, t_sz, 0.0, col, f * (0.7 - k as f32 * 0.2)));
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Collage Item Emitter (`Oe` in `createHanabiPixiRuntime.js` L669-1003)
// ---------------------------------------------------------------------------

fn sticker_sprite_id(sh: StickerShape) -> SpriteId {
    match sh {
        StickerShape::Heart => SpriteId::StickerHeart,
        StickerShape::Star => SpriteId::StickerStar,
        StickerShape::Sparkle => SpriteId::StickerSparkle,
        StickerShape::Flower => SpriteId::StickerFlower,
        StickerShape::Cloud => SpriteId::StickerCloud,
        StickerShape::Ribbon => SpriteId::StickerRibbon,
        StickerShape::Cat => SpriteId::StickerCat,
        StickerShape::Bubble => SpriteId::StickerBubble,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn emit_collage_item(
    item: &CollageItem,
    t: f32,
    ox: f32,
    oy: f32,
    alpha_mul: f32,
    unit: f32,
    pal: &HanabiPalette,
    atlas: &mut GlyphAtlas,
    font_style: FontStyleKind,
    tris_out: &mut Vec<TriVertex>,
    sprites_out: &mut Vec<SpriteInstance>,
    glyphs_out: &mut Vec<HanabiGlyphInstance>,
) {
    if alpha_mul <= 0.002 {
        return;
    }
    let _ = unit;
    match item {
        CollageItem::Strip {
            style, x, y, length, thickness, rotation, color, speed, from, at, exit_at, exit_duration,
        } => {
            let m = match style { StripStyle::Cut => 1.25, StripStyle::Lace => 0.55, StripStyle::Film => 0.42 };
            let n = clamp01((t - *at) / m);
            let i = if *style == StripStyle::Cut { n * n * (3.0 - 2.0 * n) } else { cheb_smooth(n) };
            let o = smooth5(clamp01((t - *exit_at) / (*exit_duration).max(0.05)));
            if t <= *at || o >= 1.0 {
                return;
            }
            let s = if *from < 0.0 { o } else { 1.0 - i };
            let h = if *from < 0.0 { i } else { 1.0 - o };
            let vis_len = *length * (h - s).abs();
            if vis_len <= 1.0 {
                return;
            }
            let center_u = -(*length * 0.5) + *length * ((s + h) * 0.5);
            let (sr, cr) = rotation.sin_cos();
            let p_w = match style {
                StripStyle::Film => 256.0 * (*thickness / 72.0),
                StripStyle::Cut => *thickness * 0.9,
                StripStyle::Lace => *thickness * 0.84,
            }
            .max(8.0);
            let gx = -(*length * 0.5) + *length * s.min(h);
            let tile_x = -((*speed * t - (gx + *length * 0.5)) / p_w);
            let rep_u = vis_len / p_w;
            let spr = match style {
                StripStyle::Film => SpriteId::StripFilm,
                StripStyle::Cut => SpriteId::StripCut,
                StripStyle::Lace => SpriteId::StripLace,
            };
            if *style == StripStyle::Film {
                let p = *thickness * 0.14;
                let sh_xf = Xform2D { tx: ox + *x, ty: oy + *y, rot: *rotation, sx: 1.0, sy: 1.0 };
                push_rect(tris_out, &sh_xf, center_u - vis_len * 0.5 + p, -*thickness * 0.5 + p * 1.3, vis_len, *thickness, rgb_u32_to_rgba(DARK_INK, 0.3 * alpha_mul));
            }
            sprites_out.push(SpriteInstance::tiled(
                spr,
                ox + *x + cr * center_u,
                oy + *y + sr * center_u,
                vis_len,
                *thickness,
                *rotation,
                *color,
                alpha_mul,
                tile_x,
                0.0,
                rep_u,
                1.0,
            ));
            if *style == StripStyle::Cut && n < 1.0 && o <= 0.0 {
                let edge_u = if *from < 0.0 { gx + vis_len } else { gx };
                let r_dt = t - *at;
                let sc_y = 1.0 - 0.3 * (r_dt * 16.0).sin().abs();
                let sc_sz = *thickness * 1.35;
                sprites_out.push(SpriteInstance::from_id(
                    SpriteId::Scissors,
                    ox + *x + cr * edge_u,
                    oy + *y + sr * edge_u,
                    sc_sz * if *from < 0.0 { 1.0 } else { -1.0 },
                    sc_sz * sc_y,
                    *rotation,
                    LIGHT_INK,
                    clamp01(r_dt / 0.12) * alpha_mul,
                ));
            }
        }
        CollageItem::Echo {
            axis_x, text, size, alpha, x, y, width, height, rotation, color, speed, at, exit_at, exit_duration,
        } => {
            let n = cheb_smooth((t - *at) / 0.6);
            let r = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            let a = *alpha * n * (1.0 - r) * alpha_mul;
            if a <= 0.002 {
                return;
            }
            let sc = 1.0 + 0.06 * (1.0 - n);
            let f_px = (*size * sc).max(10.0);
            let step = (text.chars().count().max(1) as f32 * f_px * 0.85 + f_px * 0.6).max(f_px * 2.0);
            if *axis_x {
                let shift = wrap_mod(*speed * t, step);
                let copies = (*width / step).ceil() as isize + 2;
                let (sr, cr) = rotation.sin_cos();
                for k in (-copies / 2)..=(copies / 2) {
                    let u = k as f32 * step + shift;
                    emit_centered_text_glyphs(
                        text, ox + *x + cr * u, oy + *y + sr * u,
                        f_px, 0.04, *rotation, *color, a * 0.72, font_style, atlas, glyphs_out,
                    );
                }
            } else {
                let shift = wrap_mod(*speed * t, f_px * 2.2);
                let copies = (*height / (f_px * 2.2)).ceil() as isize + 2;
                for k in (-copies / 2)..=(copies / 2) {
                    let v = k as f32 * f_px * 2.2 + shift;
                    emit_centered_text_glyphs(
                        text, ox + *x, oy + *y + v,
                        f_px, 0.04, *rotation, *color, a * 0.72, font_style, atlas, glyphs_out,
                    );
                }
            }
        }
        CollageItem::Patch {
            x, y, width, height, rotation, color, pattern, dark, at, exit_at, exit_duration,
        } => {
            let i = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            if t < *at || i >= 1.0 {
                return;
            }
            let n = ease_out_back((t - *at) / 0.36, 2.4);
            let al = clamp01((t - *at) / 0.12) * (1.0 - i) * alpha_mul;
            let sc = 1.14 - 0.14 * n;
            let rot = *rotation + 0.12 * (1.0 - n.min(1.0));
            let cy = *y + i * *height * 0.15;
            let hw = *width * 0.5;
            let hh = *height * 0.5;
            let u = (width.min(*height) * 0.025).max(3.0);
            let xf = Xform2D { tx: ox + *x, ty: oy + cy, rot, sx: sc, sy: sc };
            push_rect(tris_out, &xf, -hw - u + u * 2.2, -hh - u + u * 2.6, *width + u * 2.0, *height + u * 2.0, rgb_u32_to_rgba(DARK_INK, if *dark { 0.35 } else { 0.3 } * al));
            push_rect(tris_out, &xf, -hw - u, -hh - u, *width + u * 2.0, *height + u * 2.0, rgb_u32_to_rgba(LIGHT_INK, if *dark { 0.9 } else { 1.0 } * al));
            push_rect(tris_out, &xf, -hw, -hh, *width, *height, rgb_u32_to_rgba(*color, if *dark { 0.86 } else { 1.0 } * al));
            if *pattern != PatchPattern::Plain {
                let sid = match pattern {
                    PatchPattern::Grid => SpriteId::PatGrid,
                    PatchPattern::Dots => SpriteId::PatDots,
                    PatchPattern::Gingham | PatchPattern::Plain => SpriteId::PatGingham,
                };
                sprites_out.push(SpriteInstance::tiled(
                    sid, ox + *x, oy + cy, *width * sc, *height * sc, rot,
                    LIGHT_INK, if *dark { 0.16 } else { 0.45 } * al,
                    0.0, 0.0, (*width * sc) / 24.0, (*height * sc) / 24.0,
                ));
            }
        }
        CollageItem::Window {
            x, y, width, height, rotation, bar, title, at, exit_at, exit_duration,
        } => {
            let r = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            if t < *at || r >= 1.0 {
                return;
            }
            let n = ease_out_back((t - *at) / 0.34, 2.4);
            let al = clamp01((t - *at) / 0.1) * (1.0 - smooth5(r)) * alpha_mul;
            let sc = (0.86 + 0.14 * n) * (1.0 - 0.12 * r);
            let hw = *width * 0.5;
            let hh = *height * 0.5;
            let d = (*bar * 0.12).max(2.5);
            let f = *bar * 0.32;
            let xf = Xform2D { tx: ox + *x, ty: oy + *y, rot: *rotation, sx: sc, sy: sc };
            push_rect(tris_out, &xf, -hw + f, -hh + f, *width, *height, rgb_u32_to_rgba(KAWAII_STICKER_RING[0], 0.85 * al));
            push_rect(tris_out, &xf, -hw - d, -hh - d, *width + d * 2.0, *height + d * 2.0, rgb_u32_to_rgba(LIGHT_INK, al));
            push_rect(tris_out, &xf, -hw, -hh + *bar, *width, *height - *bar, rgb_u32_to_rgba(PATCH_DARK_BG, 0.62 * al));
            let bar_col = KAWAII_STICKER_RING[((*x + *y).round().abs() as usize) % 6];
            push_rect(tris_out, &xf, -hw, -hh, *width, *bar, rgb_u32_to_rgba(bar_col, al));
            for (idx, dc) in [16_748_469u32, 16_769_658, 9_433_288].into_iter().enumerate() {
                let dx = hw - *bar * (0.55 + idx as f32 * 0.6);
                let dy = -hh + *bar * 0.5;
                let p = xf.apply(dx, dy);
                let d_sz = *bar * 0.42 * sc;
                sprites_out.push(SpriteInstance::from_id(SpriteId::Dot, p[0], p[1], d_sz, d_sz, 0.0, dc, al));
            }
            let title_pos = xf.apply(0.0, -hh + *bar * 0.5);
            emit_centered_text_glyphs(
                title, title_pos[0], title_pos[1], (*bar * 0.46 * sc).max(10.0), 0.02, *rotation, DARK_INK, al, font_style, atlas, glyphs_out,
            );
        }
        CollageItem::Sticker {
            shape, x, y, size, rotation, color, label, at, exit_at, exit_duration, ..
        } => {
            let n = clamp01((t - *exit_at) / exit_duration.min(0.3).max(0.05));
            if t < *at || n >= 1.0 {
                return;
            }
            let i = ease_out_back((t - *at) / 0.32, 2.4);
            let a = t - *at;
            let phase = (*x * 0.013 + *y * 0.007).rem_euclid(TAU);
            let sc = i * (1.0 - smooth5(n));
            let rot = *rotation + (1.0 - i.min(1.0)) * 0.8 + (a * 2.6 + phase).sin() * 0.07 + n * 0.9;
            let cy = *y + (a * 1.9 + phase).sin() * *size * 0.05;
            let draw_sz = (*size / 0.8) * sc;
            if draw_sz > 0.5 {
                sprites_out.push(SpriteInstance::from_id(
                    sticker_sprite_id(*shape), ox + *x, oy + cy, draw_sz, draw_sz, rot, *color, alpha_mul,
                ));
                if let Some(txt) = label {
                    let tp = (*size * 0.22 * sc).max(8.0);
                    emit_centered_text_glyphs(
                        txt, ox + *x, oy + cy - *size * 0.04 * sc, tp, 0.0, rot, DARK_INK, alpha_mul, font_style, atlas, glyphs_out,
                    );
                }
            }
        }
        CollageItem::Tape {
            x, y, length, width, rotation, color, pattern, at, exit_at, exit_duration,
        } => {
            let n = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            if t < *at || n >= 1.0 {
                return;
            }
            let a = cheb_smooth((t - *at) / 0.16);
            let sc = 1.25 - 0.25 * a;
            let spr = match pattern {
                TapePattern::Stripe => SpriteId::TapeStripe,
                TapePattern::Dot => SpriteId::TapeDot,
                TapePattern::Check => SpriteId::TapeCheck,
            };
            sprites_out.push(SpriteInstance::from_id(
                spr, ox + *x, oy + *y, *length * sc, *width * sc, *rotation, *color, a * (1.0 - n) * alpha_mul,
            ));
        }
        CollageItem::Label {
            x, y, text, color, size, rotation, at, exit_at, exit_duration,
        } => {
            let n = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            if t < *at || n >= 1.0 {
                return;
            }
            let sc = ease_out_back((t - *at) / 0.28, 2.4) * (1.0 - smooth5(n));
            if sc <= 0.01 {
                return;
            }
            let s_h = (*size * 1.7).ceil();
            let c_w = (text.chars().count().max(1) as f32 * *size * 0.68 + *size * 1.4).ceil();
            let xf = Xform2D { tx: ox + *x, ty: oy + *y, rot: *rotation, sx: sc, sy: sc };
            push_round_rect(tris_out, &xf, -c_w * 0.5 + 3.0, -s_h * 0.5 + 3.0, c_w, s_h, s_h * 0.5, rgb_u32_to_rgba(DARK_INK, 0.85 * alpha_mul));
            push_round_rect(tris_out, &xf, -c_w * 0.5, -s_h * 0.5, c_w, s_h, s_h * 0.5, rgb_u32_to_rgba(LIGHT_INK, alpha_mul));
            push_round_rect(tris_out, &xf, -c_w * 0.5 + 2.0, -s_h * 0.5 + 2.0, c_w - 4.0, s_h - 4.0, (s_h - 4.0) * 0.5, rgb_u32_to_rgba(*color, alpha_mul));
            emit_centered_text_glyphs(text, ox + *x, oy + *y, (*size * sc).max(8.0), 0.02, *rotation, DARK_INK, alpha_mul, font_style, atlas, glyphs_out);
        }
        CollageItem::Headline {
            x, y, text, color, size, rotation, at, exit_at, exit_duration,
        } => {
            let n = clamp01((t - *exit_at) / (*exit_duration).max(0.05));
            if t < *at || n >= 1.0 {
                return;
            }
            let dt = t - *at;
            let sc = ease_out_back(dt / 0.4, 2.4) * (1.0 - smooth5(n));
            if sc <= 0.01 {
                return;
            }
            let rot = *rotation + (dt * 1.6).sin() * 0.015;
            let cy = *y + (dt * 2.1).sin() * *size * 0.04;
            let f_px = (*size * sc).max(10.0);
            let s_off = f_px * 0.09;
            emit_centered_text_glyphs(text, ox + *x + s_off, oy + cy + s_off, f_px, 0.02, rot, DARK_INK, 0.9 * alpha_mul, font_style, atlas, glyphs_out);
            emit_centered_text_glyphs(text, ox + *x, oy + cy, f_px, 0.02, rot, *color, alpha_mul, font_style, atlas, glyphs_out);
        }
        CollageItem::Pop {
            x, y, color, size, rotation, at, duration,
        } => {
            let n = t - *at;
            if n < 0.0 || n > *duration {
                return;
            }
            let i = clamp01((n - (*duration - 0.35)) / 0.35);
            let a = ease_out_back(n / 0.24, 3.0);
            let wobble = (-n / 0.18).exp() * (n * 38.0).sin() * 0.22;
            let draw_sz = (*size * a.max(0.0) * (1.0 + 0.06 * i)).max(0.0);
            let py = *y - i * *size * 0.6;
            let al = (1.0 - smooth5(i)) * alpha_mul;
            if draw_sz > 0.5 && al > 0.005 {
                sprites_out.push(SpriteInstance::from_id(
                    SpriteId::StickerFlower, ox + *x, oy + py, draw_sz, draw_sz, *rotation + wobble, *color, al,
                ));
            }
        }
        CollageItem::Whoosh {
            from_x, from_y, to_x, to_y, at, duration, color, size,
        } => {
            let n = t - *at;
            let span = *duration + 0.55;
            if n < 0.0 || n > span {
                return;
            }
            let a = cheb_smooth(n / (*duration).max(0.05));
            let px = lerp(*from_x, *to_x, a) + *size * 0.8;
            let py = lerp(*from_y, *to_y, a) + *size * 0.3;
            let al = clamp01(n / 0.08) * (1.0 - clamp01((n - *duration - 0.2) / 0.35)) * alpha_mul;
            let draw_sz = *size * (0.7 + 0.3 * clamp01(n / (*duration).max(0.05)));
            if al > 0.005 {
                sprites_out.push(SpriteInstance::from_id(
                    SpriteId::StickerFlower, ox + px, oy + py, draw_sz, draw_sz, a * PI * 1.5, *color, al,
                ));
            }
        }
        CollageItem::Floater {
            shape, x, y, rise, size, color, at, duration, sway,
        } => {
            let n = t - *at;
            if n < 0.0 || n > *duration {
                return;
            }
            let a = n / (*duration).max(0.05);
            let px = *x + (n * 2.2 + (*x * 0.017).rem_euclid(TAU)).sin() * *sway;
            let py = *y - *rise * a;
            let rot = (n * 1.7 + (*x * 0.017).rem_euclid(TAU)).sin() * 0.25;
            let sc = ease_out_back((t - *at) / 0.3, 2.4).min(1.0);
            let al = (1.0 - clamp01((a - 0.82) / 0.18)) * alpha_mul;
            let draw_sz = (*size / 0.8) * sc;
            if draw_sz > 0.5 && al > 0.005 {
                sprites_out.push(SpriteInstance::from_id(
                    sticker_sprite_id(*shape), ox + px, oy + py, draw_sz, draw_sz, rot, *color, al,
                ));
            }
        }
    }
    let _ = pal;
}

/// Overlay frame (`Bi` in `createHanabiPixiRuntime.js` L8880-8953):
/// Top-left `花火` stamp badge, top-right vertical `HANABI` letters + line,
/// bottom-left 3 palette dots + rule, bottom-right L corner bracket.
pub fn emit_overlay_frame(
    width: f32,
    height: f32,
    pal: &HanabiPalette,
    atlas: &mut GlyphAtlas,
    font_style: FontStyleKind,
    tris_out: &mut Vec<TriVertex>,
    glyphs_out: &mut Vec<HanabiGlyphInstance>,
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let u = width.min(height);
    let d = (width * 0.07).max(u * 0.06);
    let f = (height * 0.08).max(u * 0.06);
    let p = (u / 640.0).max(1.2);
    let r = u * 0.024;
    let vx = d + r;
    let vy = f + r;
    let xf = Xform2D::identity();
    let blk0 = pal.blocks.first().copied().unwrap_or(pal.accent);
    push_circle(tris_out, &xf, vx, vy, r, rgb_u32_to_rgba(blk0, 0.85));
    push_ring_stroke(tris_out, &xf, vx, vy, r * 1.28, r * 1.28, p, 0.0, TAU, 28, rgb_u32_to_rgba(blk0, 0.5));
    emit_centered_text_glyphs("花火", vx, vy, (r * 0.66).max(8.0), -0.04, 0.0, pal.ink, 1.0, font_style, atlas, glyphs_out);

    let x_sz = u * 0.017;
    for (idx, ch) in ["H", "A", "N", "A", "B", "I"].into_iter().enumerate() {
        emit_centered_text_glyphs(
            ch, width - d, f + x_sz * (0.6 + idx as f32 * 1.5),
            x_sz.max(8.0), 0.0, 0.0, pal.paper, 0.55, font_style, atlas, glyphs_out,
        );
    }
    let c_y = f + x_sz * 9.6;
    push_polyline(tris_out, &xf, &[[width - d, c_y], [width - d, c_y + u * 0.08]], p, false, rgb_u32_to_rgba(pal.paper, 0.35));

    let w_y = height - f;
    for (idx, &sp) in pal.sparks.iter().take(3).enumerate() {
        push_circle(tris_out, &xf, d + idx as f32 * u * 0.018, w_y, u * 0.0055, rgb_u32_to_rgba(sp, 0.85));
    }
    push_polyline(tris_out, &xf, &[[d + u * 0.05, w_y], [d + u * 0.16, w_y]], p, false, rgb_u32_to_rgba(pal.paper, 0.35));

    let arm = u * 0.035;
    push_polyline(
        tris_out,
        &xf,
        &[[width - d - arm, height - f], [width - d, height - f], [width - d, height - f - arm]],
        p * 1.4,
        false,
        rgb_u32_to_rgba(pal.accent, 0.6),
    );
}
