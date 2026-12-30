//! Sonnet motion graphics. Geometry is expressed in shot-local pixels,
//! with the screen overlay and the paragraph backdrop in viewport space.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

use bytemuck::{Pod, Zeroable};

use super::layout::{Placement, Role};
use super::motion::{ShotKind, clamp01, ease_out_elastic, hash_str};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct PrimInstance {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    pub params: [f32; 4], // rot, mode (0=glyph,1=rect/line,2=disc,3=ring,4=stroked_rect), soft/stroke, glow_boost
}

#[derive(Clone, Copy)]
pub struct Transform2D {
    pub origin_x: f32,
    pub origin_y: f32,
    pub pivot_x: f32,
    pub pivot_y: f32,
    pub scale: f32,
    pub rot: f32,
}

impl Transform2D {
    pub fn identity() -> Self {
        Self { origin_x: 0.0, origin_y: 0.0, pivot_x: 0.0, pivot_y: 0.0, scale: 1.0, rot: 0.0 }
    }

    // A child rotates around the shot origin, not around the tracking pivot.
    fn child(&self, x: f32, y: f32, rotation: f32, scale: f32) -> Self {
        let (origin_x, origin_y) = self.apply(x, y);
        Self { origin_x, origin_y, pivot_x: 0., pivot_y: 0., rot: self.rot + rotation, scale: self.scale * scale }
    }

    #[inline]
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let dx = (x - self.pivot_x) * self.scale;
        let dy = (y - self.pivot_y) * self.scale;
        let (cs, sn) = (self.rot.cos(), self.rot.sin());
        (self.origin_x + dx * cs - dy * sn, self.origin_y + dx * sn + dy * cs)
    }
}

fn mix_seed(seed: u32, salt: u32) -> u32 {
    (seed ^ salt).wrapping_mul(2654435761)
}

fn jitter(seed: u32, i: u32, salt: u32) -> f32 {
    mix_seed(seed.wrapping_add((i + 1) * 97), salt) as f32 / 4294967296.
}

// sonnetAnimatedGraphics.ts uses independent stroke/fill indices.
fn stagger(progress: f32, index: u32, fill: bool) -> f32 {
    let slot = (index as f64 * 0.6180339887498949).fract() as f32;
    let rand = index.wrapping_mul(2654435761) as f32 / 4294967296.;
    let delay = slot * if fill { 0.45 } else { 0.5 };
    let span = if fill { 0.4 + rand * 0.25 } else { 0.32 + rand * 0.26 };
    clamp01((progress - delay) / span.min(1. - delay))
}

fn stroke(progress: f32, index: u32) -> f32 {
    1. - (1. - stagger(progress, index, false)).powi(3)
}

fn fill_alpha(progress: f32, index: u32) -> f32 {
    1. - (1. - (stagger(progress, index, true) * 2.).min(1.)).powi(3)
}

fn triangle(out: &mut Vec<PrimInstance>, xf: &Transform2D, x: f32, top: f32, base: f32, half_width: f32, color: [f32; 3], alpha: f32) {
    let (cx, cy) = xf.apply(x, (top + base) * 0.5);
    out.push(PrimInstance {
        center: [cx, cy],
        half_size: [half_width * xf.scale, (base - top) * 0.5 * xf.scale],
        uv_rect: [0.; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [xf.rot, 6., 0., 0.],
    });
}

pub fn push_line(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    color: [f32; 3],
    alpha: f32,
) {
    if alpha <= 0.002 {
        return;
    }
    let (ax, ay) = xf.apply(x0, y0);
    let (bx, by) = xf.apply(x1, y1);
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx.hypot(dy);
    if len < 0.5 {
        return;
    }
    let rot = dy.atan2(dx);
    let w = (width * xf.scale).max(1.0);
    out.push(PrimInstance {
        center: [(ax + bx) * 0.5, (ay + by) * 0.5],
        half_size: [len * 0.5 + 0.4, w * 0.5 + 0.3],
        uv_rect: [0.0; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [rot, 1.0, 0.0, 0.0],
    });
}

pub fn push_rect_fill(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    rot: f32,
    color: [f32; 3],
    alpha: f32,
) {
    if alpha <= 0.002 {
        return;
    }
    let (tx, ty) = xf.apply(cx, cy);
    out.push(PrimInstance {
        center: [tx, ty],
        half_size: [(w * 0.5 * xf.scale).max(0.6), (h * 0.5 * xf.scale).max(0.6)],
        uv_rect: [0.0; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [xf.rot + rot, 1.0, 0.0, 0.0],
    });
}

pub fn push_rect_stroke(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
    rot: f32,
    stroke: f32,
    color: [f32; 3],
    alpha: f32,
) {
    if alpha <= 0.002 {
        return;
    }
    let (tx, ty) = xf.apply(cx, cy);
    out.push(PrimInstance {
        center: [tx, ty],
        half_size: [(w * 0.5 * xf.scale).max(1.0), (h * 0.5 * xf.scale).max(1.0)],
        uv_rect: [0.0; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [xf.rot + rot, 4.0, (stroke * xf.scale).max(1.0), 0.0],
    });
}

pub fn push_circle_stroke(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke: f32,
    color: [f32; 3],
    alpha: f32,
) {
    if alpha <= 0.002 || radius < 0.5 {
        return;
    }
    let (tx, ty) = xf.apply(cx, cy);
    let r = (radius * xf.scale).max(1.0);
    out.push(PrimInstance {
        center: [tx, ty],
        half_size: [r + 1.0, r + 1.0],
        uv_rect: [0.0; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [0.0, 3.0, (stroke * xf.scale).max(1.0), 0.0],
    });
}

pub fn push_circle_fill(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    radius: f32,
    softness: f32,
    color: [f32; 3],
    alpha: f32,
    glow: f32,
) {
    if alpha <= 0.002 || radius < 0.3 {
        return;
    }
    let (tx, ty) = xf.apply(cx, cy);
    let r = (radius * xf.scale).max(0.8);
    out.push(PrimInstance {
        center: [tx, ty],
        half_size: [r, r],
        uv_rect: [0.0; 4],
        color: [color[0], color[1], color[2], alpha],
        params: [0.0, 2.0, softness, glow],
    });
}

fn push_cross_x(out: &mut Vec<PrimInstance>, xf: &Transform2D, x: f32, y: f32, r: f32, color: [f32; 3], alpha: f32) {
    push_line(out, xf, x - r, y - r, x + r, y + r, 1.0, color, alpha);
    push_line(out, xf, x + r, y - r, x - r, y + r, 1.0, color, alpha);
}

fn push_arc_stroke(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    radius: f32,
    a0: f32,
    a1: f32,
    segs: usize,
    stroke: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let mut prev = (cx + a0.cos() * radius, cy + a0.sin() * radius);
    for i in 1..=segs {
        let a = a0 + (a1 - a0) * (i as f32 / segs as f32);
        let cur = (cx + a.cos() * radius, cy + a.sin() * radius);
        push_line(out, xf, prev.0, prev.1, cur.0, cur.1, stroke, color, alpha);
        prev = cur;
    }
}

fn push_polygon_stroke(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    pts: &[(f32, f32)],
    closed: bool,
    stroke: f32,
    color: [f32; 3],
    alpha: f32,
) {
    if pts.len() < 2 {
        return;
    }
    for w in pts.windows(2) {
        push_line(out, xf, w[0].0, w[0].1, w[1].0, w[1].1, stroke, color, alpha);
    }
    if closed && pts.len() >= 3 {
        let last = pts[pts.len() - 1];
        let first = pts[0];
        push_line(out, xf, last.0, last.1, first.0, first.1, stroke, color, alpha);
    }
}

fn push_ellipse_stroke(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    rx: f32,
    ry: f32,
    tilt: f32,
    segs: usize,
    stroke: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let (cs, sn) = (tilt.cos(), tilt.sin());
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let x = a.cos() * rx;
        let y = a.sin() * ry;
        pts.push((x * cs - y * sn, x * sn + y * cs));
    }
    push_polygon_stroke(out, xf, &pts, false, stroke, color, alpha);
}

/// Official `zt` 45-degree diagonal hatch pattern clipped inside rect `(x, y, w, h)`.
fn push_hatch_rect(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    step: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let s = step.max(4.5);
    let mut d = -h;
    while d < w + h {
        // Line from (x + d, y) to (x + d + h, y + h) clipped to [x, x+w] x [y, y+h]
        let t0 = ((0.0 - d) / h).max(0.0);
        let t1 = ((w - d) / h).min(1.0);
        if t1 > t0 {
            push_line(out, xf, x + d + t0 * h, y + t0 * h, x + d + t1 * h, y + t1 * h, 1.0, color, alpha);
        }
        d += s;
    }
}

/// Official 4-petal flower line art (seen throughout official Sonnet PV reference)
fn push_flower_icon(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    r: f32,
    color: [f32; 3],
    alpha: f32,
) {
    let pr = r * 0.44;
    for k in 0..4 {
        let a = (k as f32) * PI * 0.5;
        push_circle_stroke(out, xf, cx + a.cos() * pr, cy + a.sin() * pr, pr, 1.5, color, alpha);
    }
    push_circle_stroke(out, xf, cx, cy, r * 0.22, 1.4, color, alpha);
}

/// Official 4-pointed star (`✦`)
fn push_four_star(
    out: &mut Vec<PrimInstance>,
    xf: &Transform2D,
    cx: f32,
    cy: f32,
    r: f32,
    color: [f32; 3],
    alpha: f32,
) {
    push_rect_fill(out, xf, cx, cy, r * 1.4, r * 0.36, 0.0, color, alpha);
    push_rect_fill(out, xf, cx, cy, r * 0.36, r * 1.4, 0.0, color, alpha);
    push_rect_fill(out, xf, cx, cy, r * 0.72, r * 0.72, PI * 0.25, color, alpha);
}

/// Official `mt` (`bgMG`, 8 variants: classic-cross..arc-gauge)
#[allow(clippy::too_many_arguments)]
pub fn emit_bg_mg_layer(
    out: &mut Vec<PrimInstance>,
    seed: u32,
    width: f32,
    height: f32,
    progress: f32,
    xf: &Transform2D,
    primary: [f32; 3],
    secondary: [f32; 3],
) {
    let fade = 0.25 + 0.75 * clamp01(progress * 1.8);
    let hw = width * 0.5;
    let hh = height * 0.5;
    let mx = width * 0.05;
    let my = height * 0.05;
    let variant = mix_seed(seed, 0x9e3779b9) % 8;

    match variant {
        0 => {
            // classic-cross
            for &(x, y) in &[(-hw + mx, -hh + my), (hw - mx, -hh + my), (-hw + mx, hh - my), (hw - mx, hh - my)] {
                push_cross_x(out, xf, x, y, 4.0, primary, 0.40 * fade);
            }
            for e in 0..8 {
                push_cross_x(out, xf, -hw + mx, -hh + my + e as f32 * 20.0 + 30.0, 3.0, primary, 0.30 * fade);
            }
            let cy = hh - my - 10.0;
            push_line(out, xf, -hw + mx + 20.0, cy, hw - mx - 20.0, cy, 1.0, primary, 0.30 * fade);
            push_circle_fill(out, xf, 0.0, cy, 2.5, 0.2, secondary, 0.75 * fade, 0.0);
        }
        1 => {
            // corner-brackets + bottom 24-tick ruler
            let l = hw.min(hh) * 0.08;
            for (idx, &(x, y, sx, sy)) in [
                (-hw + mx, -hh + my, 1.0f32, 1.0f32),
                (hw - mx, -hh + my, -1.0, 1.0),
                (-hw + mx, hh - my, 1.0, -1.0),
                (hw - mx, hh - my, -1.0, -1.0),
            ]
            .iter()
            .enumerate()
            {
                push_line(out, xf, x + sx * l, y, x, y, 2.0, primary, 0.52 * fade);
                push_line(out, xf, x, y, x, y + sy * l, 2.0, primary, 0.52 * fade);
                if idx % 2 == 0 {
                    push_rect_fill(out, xf, x + sx * l * 0.4, y + sy * l * 0.4, 4.0, 4.0, 0.0, secondary, 0.58 * fade);
                }
            }
            let u = hh - my + 6.0;
            let x0 = -hw + mx + l + 12.0;
            let x1 = hw - mx - l - 12.0;
            push_line(out, xf, x0, u, x1, u, 1.0, primary, 0.30 * fade);
            for e in 0..=24 {
                let rx = x0 + (x1 - x0) * (e as f32 / 24.0);
                let major = e % 6 == 0;
                push_line(out, xf, rx, u, rx, u - if major { 8.0 } else { 4.0 }, 1.0, if major { secondary } else { primary }, if major { 0.55 } else { 0.28 } * fade);
            }
        }
        2 => {
            // marquee-strips
            let c = -hw + mx;
            let l = hw - mx;
            for sign in [-1.0f32, 1.0] {
                let y = sign * (hh - my);
                push_line(out, xf, c, y, l, y, 2.0, primary, 0.45 * fade);
                push_line(out, xf, c, y + sign * 6.0, l, y + sign * 6.0, 1.0, primary, 0.20 * fade);
                push_rect_fill(out, xf, c + 7.0, y, 14.0, 6.0, 0.0, secondary, 0.55 * fade);
                push_rect_fill(out, xf, l - 7.0, y, 14.0, 6.0, 0.0, secondary, 0.55 * fade);
                for r in (3..18).step_by(3) {
                    let x = c + (l - c) * (r as f32 / 18.0);
                    push_line(out, xf, x, y, x, y + sign * 6.0, 1.0, primary, 0.35 * fade);
                }
            }
        }
        3 => {
            // diagonal-corners
            let c = hw.min(hh) * 0.12;
            for &(x, y, sx, sy) in &[
                (-hw + mx, -hh + my, 1.0f32, 1.0f32),
                (hw - mx, -hh + my, -1.0, 1.0),
                (-hw + mx, hh - my, 1.0, -1.0),
                (hw - mx, hh - my, -1.0, -1.0),
            ] {
                push_polygon_stroke(out, xf, &[(x + sx * c, y), (x, y), (x, y + sy * c)], true, 1.5, primary, 0.48 * fade);
                push_line(out, xf, x + sx * c * 0.55, y, x, y + sy * c * 0.55, 1.0, secondary, 0.38 * fade);
            }
            let ly = hh - my - 12.0;
            push_line(out, xf, -hw + mx + c + 10.0, ly, hw - mx - c - 10.0, ly, 1.0, primary, 0.30 * fade);
            for e in 0..5 {
                let rx = -hw + mx + c + 30.0 + e as f32 * 26.0;
                let a = if e == 2 { 5.0 } else { 3.0 };
                push_rect_stroke(out, xf, rx, ly, a * 1.4, a * 1.4, PI * 0.25, 1.0, if e == 2 { secondary } else { primary }, 0.52 * fade);
            }
        }
        4 => {
            // dotted-columns + center crosshair
            for e in 0..14 {
                let y = -hh + my + 10.0 + (e as f32 / 13.0) * (hh - my - 10.0) * 2.0;
                let major = e % 4 == 0;
                let rad = if major { 2.4 } else { 1.4 };
                let col = if major { secondary } else { primary };
                let al = if major { 0.58 } else { 0.30 } * fade;
                push_circle_fill(out, xf, -hw + mx, y, rad, 0.15, col, al, 0.0);
                push_circle_fill(out, xf, hw - mx, y, rad, 0.15, col, al, 0.0);
            }
            push_line(out, xf, -18.0, 0.0, 18.0, 0.0, 1.0, primary, 0.22 * fade);
            push_line(out, xf, 0.0, -18.0, 0.0, 18.0, 1.0, primary, 0.22 * fade);
            push_circle_stroke(out, xf, 0.0, 0.0, 6.0, 1.0, primary, 0.30 * fade);
        }
        5 => {
            // double-frame with mid-gaps
            let (c, l, u, d) = (-hw + mx, hw - mx, -hh + my, hh - my);
            let gx = (l - c) * 0.09;
            let gy = (d - u) * 0.11;
            push_line(out, xf, c, u, -gx, u, 2.0, primary, 0.42 * fade);
            push_line(out, xf, gx, u, l, u, 2.0, primary, 0.42 * fade);
            push_line(out, xf, c, d, -gx, d, 2.0, primary, 0.42 * fade);
            push_line(out, xf, gx, d, l, d, 2.0, primary, 0.42 * fade);
            push_line(out, xf, c, u, c, -gy, 2.0, primary, 0.42 * fade);
            push_line(out, xf, c, gy, c, d, 2.0, primary, 0.42 * fade);
            push_line(out, xf, l, u, l, -gy, 2.0, primary, 0.42 * fade);
            push_line(out, xf, l, gy, l, d, 2.0, primary, 0.42 * fade);
            push_rect_stroke(out, xf, 0.0, 0.0, l - c - 14.0, d - u - 14.0, 0.0, 1.0, primary, 0.18 * fade);
        }
        6 => {
            // ruler-frame (32 horizontal + 18 vertical ticks)
            let (c, l, u, d) = (-hw + mx, hw - mx, -hh + my, hh - my);
            for e in 0..=32 {
                let x = c + (l - c) * (e as f32 / 32.0);
                let len = if e % 8 == 0 { 12.0 } else if e % 4 == 0 { 7.0 } else { 4.0 };
                let col = if e % 8 == 0 { secondary } else { primary };
                let al = if e % 8 == 0 { 0.55 } else { 0.30 } * fade;
                push_line(out, xf, x, u, x, u + len, 1.0, col, al);
                push_line(out, xf, x, d, x, d - len, 1.0, col, al);
            }
            for e in 0..=18 {
                let y = u + (d - u) * (e as f32 / 18.0);
                let len = if e % 6 == 0 { 12.0 } else if e % 3 == 0 { 7.0 } else { 4.0 };
                let col = if e % 6 == 0 { secondary } else { primary };
                let al = if e % 6 == 0 { 0.55 } else { 0.30 } * fade;
                push_line(out, xf, c, y, c + len, y, 1.0, col, al);
                push_line(out, xf, l, y, l - len, y, 1.0, col, al);
            }
            push_circle_stroke(out, xf, 0.0, 0.0, 10.0, 1.0, primary, 0.25 * fade);
        }
        _ => {
            // arc-gauge (corner quarter arcs + bottom protractor dial)
            let r = hw.min(hh) * 0.11;
            for &(x, y, a0, a1) in &[
                (-hw + mx, -hh + my, 0.0, PI * 0.5),
                (hw - mx, -hh + my, PI * 0.5, PI),
                (hw - mx, hh - my, PI, PI * 1.5),
                (-hw + mx, hh - my, PI * 1.5, TAU),
            ] {
                push_arc_stroke(out, xf, x, y, r, a0, a1, 10, 2.0, primary, 0.48 * fade);
                push_arc_stroke(out, xf, x, y, r * 0.72, a0, a1, 8, 1.0, primary, 0.24 * fade);
            }
            let fy = hh - my + r * 0.4;
            let pr = hw.min(hh) * 0.16;
            push_arc_stroke(out, xf, 0.0, fy, pr, PI, TAU, 16, 1.5, primary, 0.40 * fade);
            let needle = PI + ((seed % 100) as f32 / 100.0) * PI;
            push_line(out, xf, 0.0, fy, needle.cos() * (pr - 8.0), fy + needle.sin() * (pr - 8.0), 2.0, secondary, 0.60 * fade);
        }
    }
}

/// Official `Yt` (`fixedGeo` 8 counter-rotating variants with solid blocks + 45-deg hatch rects)
#[allow(clippy::too_many_arguments)]
pub fn emit_fixed_geo_layer(
    out: &mut Vec<PrimInstance>,
    seed: u32,
    radius: f32,
    progress: f32,
    xf: &Transform2D,
    primary: [f32; 3],
    secondary: [f32; 3],
) {
    let fxf = xf.child(0., 0., -xf.rot, 1.);
    let fade = 0.28 + 0.72 * clamp01(progress * 1.6);
    let n = radius;
    let accent = if seed % 2 == 0 { secondary } else { primary };
    let sign = if seed % 2 == 0 { 1.0f32 } else { -1.0 };
    let variant = mix_seed(seed, 0x85ebca6b) % 8;

    match variant {
        0 => {
            // classic-blocks
            push_rect_fill(out, &fxf, -n * 0.10, -n * 0.125, n * 0.60, n * 0.15, 0.0, primary, 0.36 * fade);
            push_rect_stroke(out, &fxf, n * 0.15, n * 0.25, n * 0.50, n * 0.30, 0.0, 2.0, primary, 0.45 * fade);
            push_hatch_rect(out, &fxf, -n * 0.30, -n * 0.40, n * 0.40, n * 0.25, 8.0, primary, 0.22 * fade);
        }
        1 => {
            // twin-pillars
            push_rect_fill(out, &fxf, -n * 0.28, 0.0, n * 0.12, n * 0.56, 0.0, accent, 0.35 * fade);
            push_rect_stroke(out, &fxf, n * 0.20, 0.0, n * 0.28, n * 0.68, 0.0, 2.0, primary, 0.45 * fade);
            push_hatch_rect(out, &fxf, -n * 0.14, -n * 0.20, n * 0.12, n * 0.40, 7.0, primary, 0.22 * fade);
        }
        2 => {
            // disc-ring
            push_circle_fill(out, &fxf, -n * 0.20, n * 0.12, n * 0.15, 0.06, accent, 0.36 * fade, 0.0);
            push_circle_fill(out, &fxf, -n * 0.20, n * 0.12, n * 0.06, 0.08, primary, 0.32 * fade, 0.0);
            push_circle_stroke(out, &fxf, n * 0.14, -n * 0.06, n * 0.30, 2.0, primary, 0.48 * fade);
            push_circle_stroke(out, &fxf, n * 0.14, -n * 0.06, n * 0.22, 1.0, primary, 0.25 * fade);
            push_hatch_rect(out, &fxf, n * 0.02, -n * 0.14, n * 0.24, n * 0.16, 7.0, primary, 0.22 * fade);
        }
        3 => {
            // diamond-pair
            let s = n * 0.30;
            let cx = -n * 0.08 * sign;
            push_polygon_stroke(out, &fxf, &[(cx, -s), (cx + s, 0.0), (cx, s), (cx - s, 0.0)], true, 2.0, primary, 0.48 * fade);
            push_polygon_stroke(out, &fxf, &[(cx, -s * 0.7), (cx + s * 0.7, 0.0), (cx, s * 0.7), (cx - s * 0.7, 0.0)], true, 1.0, primary, 0.24 * fade);
            let ux = n * 0.30 * sign;
            push_rect_fill(out, &fxf, ux, -n * 0.20, n * 0.15, n * 0.15, PI * 0.25, accent, 0.36 * fade);
            push_hatch_rect(out, &fxf, ux - n * 0.09, n * 0.16, n * 0.18, n * 0.13, 6.0, primary, 0.22 * fade);
        }
        4 => {
            // stripe-stack
            push_rect_fill(out, &fxf, -n * 0.08 * sign, -n * 0.215, n * 0.56, n * 0.09, 0.0, accent, 0.36 * fade);
            push_rect_stroke(out, &fxf, 0.0, n * 0.02, n * 0.56, n * 0.16, 0.0, 2.0, primary, 0.45 * fade);
            push_rect_fill(out, &fxf, 0.0, n * 0.22, n * 0.40, n * 0.045, 0.0, primary, 0.32 * fade);
            push_hatch_rect(out, &fxf, n * 0.26 * sign, -n * 0.30, n * 0.12, n * 0.60, 7.0, primary, 0.22 * fade);
        }
        5 => {
            // corner-els
            let s = n * 0.24;
            let c = n * 0.07;
            let lx = -n * 0.30 * sign;
            let ly = -n * 0.24;
            let x1 = lx - if sign < 0. { s } else { 0. };
            let x2 = -lx - if sign > 0. { s } else { 0. };
            for (i, (x, y, rw, rh, color, a)) in [
                (x1, ly, s, c, accent, 0.7), (x1, ly, c, s, accent, 0.7),
                (x2, -ly - c, s, c, primary, 0.55), (x2 + s - c, -ly - s, c, s, primary, 0.55),
            ].into_iter().enumerate() {
                let rw = rw * (1. - (1. - stagger(progress, i as u32, true)).powi(3));
                push_rect_fill(out, &fxf, x + rw * 0.5, y + rh * 0.5, rw, rh, 0., color,
                    a * fill_alpha(progress, i as u32));
            }
            push_rect_stroke(out, &fxf, 0.0, 0.0, n * 0.26, n * 0.26, 0.0, 2.0, primary, 0.6 * stroke(progress, 0));
            push_hatch_rect(out, &fxf, -n * 0.09 * sign, n * 0.02, n * 0.16, n * 0.10, 6.0, primary, 0.22 * fade);
        }
        6 => {
            // twin-wedges
            triangle(out, &fxf, -n * 0.14 * sign, -n * 0.3, n * 0.02, n * 0.24, accent, 0.6 * fill_alpha(progress, 0));
            let cx = n * 0.16 * sign;
            push_polygon_stroke(out, &fxf, &[(cx, n * 0.30), (cx + n * 0.24, -n * 0.02), (cx - n * 0.24, -n * 0.02)], true, 2.0, primary, 0.48 * fade);
            push_polygon_stroke(out, &fxf, &[(cx, n * 0.20), (cx + n * 0.15, 0.), (cx - n * 0.15, 0.)],
                true, 1., primary, 0.3 * stroke(progress, 1));
            push_hatch_rect(out, &fxf, -n * 0.30 * sign - n * 0.05, n * 0.10, n * 0.20, n * 0.18, 7.0, primary, 0.22 * fade);
        }
        _ => {
            // cross-ring
            let ox = ((seed % 3) as f32 - 1.0) * n * 0.08;
            let s = n * 0.17;
            let c = n * 0.075;
            for (i, (width, height)) in [(2. * s, c), (c, 2. * s)].into_iter().enumerate() {
                let extent = width * (1. - (1. - stagger(progress, i as u32, true)).powi(3));
                push_rect_fill(out, &fxf, ox + (extent - width) * 0.5, 0., extent, height, 0., accent,
                    0.7 * fill_alpha(progress, i as u32));
            }
            for (i, (r, weight, a)) in [(0.30, 2., 0.6), (0.36, 1., 0.25)].into_iter().enumerate() {
                push_arc_stroke(out, &fxf, ox, 0., n * r, 0., TAU * stroke(progress, i as u32), 96, weight, primary, a);
            }
            push_hatch_rect(out, &fxf, ox + n * 0.18, n * 0.14, n * 0.16, n * 0.16, 6.0, primary, 0.22 * fade);
        }
    }
}

/// Official `Pt` (`decor` parallax floating particle icons: flowers, 4-pt stars, bullseyes, hexagons, chevrons, crosses)
#[allow(clippy::too_many_arguments)]
pub fn emit_decor_particles(
    out: &mut Vec<PrimInstance>,
    shot_kind: ShotKind,
    seed: u32,
    width: f32,
    height: f32,
    elapsed_in_shot: f32,
    parallax: (f32, f32),
    primary: [f32; 3],
    secondary: [f32; 3],
    accent: [f32; 3],
) {
    let count = if shot_kind == ShotKind::TypeImpact { 18u32 } else { 12u32 };
    let pxf = Transform2D {
        origin_x: width * 0.5 + parallax.0 * 0.4,
        origin_y: height * 0.5 + parallax.1 * 0.4,
        pivot_x: 0.0,
        pivot_y: 0.0,
        scale: 1.0,
        rot: elapsed_in_shot * 0.04,
    };
    let hw = width * 0.46;
    let hh = height * 0.44;
    for i in 0..count {
        let h = hash_str(&format!("decor:{seed}:{i}"));
        let rx = ((h & 1023) as f32 / 1024.0 * 2.0 - 1.0) * hw;
        let ry = (((h >> 10) & 1023) as f32 / 1024.0 * 2.0 - 1.0) * hh;
        let sz = 10.0 + ((h >> 20) & 15) as f32 * 2.2;
        let kind = (h >> 24) % 7;
        let col = match i % 3 {
            0 => accent,
            1 => primary,
            _ => secondary,
        };
        let pulse = 0.55 + 0.25 * ((elapsed_in_shot * 2.2 + i as f32 * 0.9).sin() * 0.5 + 0.5);
        match kind {
            0 => {
                // 4-petal flower line art (prominent in official reference!)
                push_flower_icon(out, &pxf, rx, ry, sz * 1.45, accent, 0.46 * pulse);
            }
            1 => {
                // 4-pointed star
                push_four_star(out, &pxf, rx, ry, sz * 0.85, primary, 0.52 * pulse);
            }
            2 => {
                // Bullseye ring + center dot
                push_circle_stroke(out, &pxf, rx, ry, sz * 0.72, 1.5, col, 0.48 * pulse);
                push_circle_fill(out, &pxf, rx, ry, sz * 0.20, 0.15, col, 0.65 * pulse, 0.0);
            }
            3 => {
                // Small hexagon
                let pts: Vec<(f32, f32)> = (0..6)
                    .map(|k| {
                        let a = k as f32 * PI / 3.0;
                        (rx + a.cos() * sz * 0.7, ry + a.sin() * sz * 0.7)
                    })
                    .collect();
                push_polygon_stroke(out, &pxf, &pts, true, 1.8, primary, 0.52 * pulse);
            }
            4 => {
                // Thick `+` cross
                push_rect_fill(out, &pxf, rx, ry, sz * 0.95, sz * 0.28, 0.0, primary, 0.48 * pulse);
                push_rect_fill(out, &pxf, rx, ry, sz * 0.28, sz * 0.95, 0.0, primary, 0.48 * pulse);
            }
            5 => {
                // Chevron `<`
                let s = sz * 0.55;
                push_line(out, &pxf, rx + s * 0.5, ry - s, rx - s * 0.5, ry, 2.0, primary, 0.50 * pulse);
                push_line(out, &pxf, rx - s * 0.5, ry, rx + s * 0.5, ry + s, 2.0, primary, 0.50 * pulse);
            }
            _ => {
                // Small hollow ring or bar
                push_circle_stroke(out, &pxf, rx, ry, sz * 0.65, 2.0, col, 0.45 * pulse);
            }
        }
    }
}

/// Official `xt(...)` word-behind geometric shape (split-arches, orbit-crosshair, orb-hatch, frames)
#[allow(clippy::too_many_arguments)]
pub fn emit_word_bg_shape(
    out: &mut Vec<PrimInstance>,
    placement: &Placement,
    seg_text: &str,
    font_px: f32,
    layout_w: f32,
    is_chorus: bool,
    camera_delta: (f32, f32),
    xf: &Transform2D,
    primary: [f32; 3],
    secondary: [f32; 3],
    accent: [f32; 3],
) {
    if placement.role == Role::Decoration {
        return;
    }
    let seed = seg_text.encode_utf16().fold((placement.segment_index as u32).wrapping_mul(13),
        |n, unit| n.wrapping_add(u32::from(unit)));
    let is_ch = is_chorus || (seed % 100) < 35;
    let thresh = if is_ch { 26 } else { 15 };
    if !placement.word_like || (placement.frame_hash & 1023) < 410 || (seed % 100) >= thresh {
        return;
    }
    let scale_m = if is_ch { 1.5 + (seed % 5) as f32 * 0.3 } else { 1.0 };
    let fw = (font_px * 2.5 * scale_m).max(layout_w * 0.12 * scale_m);
    let fh = (font_px * 1.8 * scale_m).max(layout_w * 0.08 * scale_m);
    let col = if seed % 2 == 0 { primary } else { secondary };
    let alpha = (if is_ch { 0.4 } else { 0.25 }) + (seed % 10) as f32 * 0.03;

    let depth = -0.5 - (seed % 5) as f32 * 0.1;
    let lxf = xf.child(placement.x + camera_delta.0 * depth * 2.5,
        placement.y + camera_delta.1 * depth * 2.5, placement.rotation, 1. + depth * 0.45);
    let (divisor, kind) = if is_ch { (10, seed % 10) } else { (4, seed % 4) };
    let hollow = if is_ch { kind < 9 } else { kind == 1 || kind == 2 };
    let variant = if hollow { (seed / divisor + kind) % 4 } else { 4 + seed / divisor % 3 };
    match variant {
        3 => {
            // split-arches (famous double-arch behind `QQ` in official video!)
            let o = fw * 0.46;
            let s = (fw * 0.34).min(fh * 0.52);
            for (idx, sign) in [-1.0f32, 1.0].iter().enumerate() {
                let lx = sign * o * 0.42;
                let c1 = if idx == 0 { col } else { secondary };
                let r1 = s * 0.72;
                push_line(out, &lxf, lx - r1, fh * 0.42, lx - r1, 0.0, 1.5, c1, alpha);
                push_arc_stroke(out, &lxf, lx, 0.0, r1, PI, TAU, 12, 1.5, c1, alpha);
                push_line(out, &lxf, lx + r1, 0.0, lx + r1, fh * 0.42, 1.5, c1, alpha);
                let r2 = s * 0.48;
                push_line(out, &lxf, lx - r2, fh * 0.42, lx - r2, 0.0, 1.0, secondary, alpha * 0.58);
                push_arc_stroke(out, &lxf, lx, 0.0, r2, PI, TAU, 10, 1.0, secondary, alpha * 0.58);
                push_line(out, &lxf, lx + r2, 0.0, lx + r2, fh * 0.42, 1.0, secondary, alpha * 0.58);
            }
            push_line(out, &lxf, -o, fh * 0.42, o, fh * 0.42, 2.0, col, alpha * 0.72);
        }
        2 => {
            // orbit-crosshair
            let o = fw.min(fh) * 0.46;
            push_circle_stroke(out, &lxf, 0.0, 0.0, o, 1.5, col, alpha);
            push_circle_stroke(out, &lxf, -fw * 0.17, 0.0, o * 0.72, 1.0, secondary, alpha * 0.72);
            push_circle_stroke(out, &lxf, fw * 0.17, 0.0, o * 0.72, 1.0, secondary, alpha * 0.72);
            push_line(out, &lxf, -fw * 0.62, 0.0, fw * 0.62, 0.0, 1.0, col, alpha * 0.64);
            push_line(out, &lxf, 0.0, -fh * 0.62, 0.0, fh * 0.62, 1.0, col, alpha * 0.64);
        }
        0 | 1 => {
            let rot = if variant == 0 { 0. } else { PI * 0.25 };
            let size = if variant == 0 { 1. } else { 0.8 };
            push_rect_stroke(out, &lxf, 0., 0., fw * size, fh * size, rot, (font_px * 0.02).max(1.5), col, alpha);
            if is_ch && seed % 2 == 0 {
                push_rect_stroke(out, &lxf, 0., 0., fw * size * 1.2, fh * size * 1.2, rot, 1., col, alpha * 0.5);
            }
        }
        5 => {
            // music-steps
            let heights = [0.24f32, 0.35, 0.20, 0.82, 0.30, 0.10, 0.23, 0.16];
            let step = fw / (heights.len() as f32 + 1.0);
            for (s, &h_frac) in heights.iter().enumerate() {
                let cx = -fw * 0.5 + step * (s as f32 + 1.0);
                let cy = fh * (0.12 - s as f32 * 0.035);
                let c = if s % 2 == 0 { accent } else { secondary };
                push_line(out, &lxf, cx - step * 0.12, cy - fh * h_frac * 0.5, cx + step * 0.12, cy + fh * h_frac * 0.5, (fh * 0.025).max(2.0), c, alpha * 0.52);
            }
        }
        6 => {
            for i in 0..5 {
                let v = i as f32;
                let c = if i % 2 == 0 { accent } else { secondary };
                let x = fw * (-0.34 + 0.17 * v);
                push_polygon_stroke(out, &lxf, &[
                    (x - fw * 0.16, -fh * (0.42 - v * 0.035)),
                    (x, -fh * (0.08 - v * 0.025)),
                    (x - fw * 0.015, fh * (0.35 + v * 0.035)),
                ], false, (fh * 0.022).max(2.), c, alpha * 0.52);
            }
        }
        _ => {
            let r = fw * 0.5;
            push_circle_fill(out, &lxf, 0., 0., r, 0., col, alpha * 0.15, 0.);
            let mut x = -r;
            while x < r {
                let dy = (r * r - x * x).max(0.).sqrt();
                push_line(out, &lxf, x + r * 0.4, r * 0.4 - dy, x + r * 0.4, r * 0.4 + dy,
                    1.5, col, alpha * 0.6);
                x += (fw * 0.05).max(4.);
            }
        }
    }
}

/// Official `ut(...)` MG geometric background layer
#[allow(clippy::too_many_arguments)]
pub fn emit_mg_geometry(
    out: &mut Vec<PrimInstance>,
    shot_kind: ShotKind,
    seed: u32,
    width: f32,
    height: f32,
    progress: f32,
    xf: &Transform2D,
    primary: [f32; 3],
    secondary: [f32; 3],
    accent: [f32; 3],
) {
    let p = width.min(height);
    let fade = 0.25 + 0.75 * clamp01(progress * 1.6);

    // 1. Background horizontal accent hairlines (Ft 1470-1478)
    let id_xf = Transform2D::identity();
    for r in 0..9u32 {
        let x = ((seed.wrapping_add(r * 97) % 997) as f32 / 997.0) * width;
        let y = ((seed.wrapping_add(r * 193) % 991) as f32 / 991.0) * height;
        let len = (32 + (seed.wrapping_add(r * 43) % 180)) as f32;
        let col = if r % 2 == 1 { secondary } else { accent };
        let w = if r % 3 == 0 { 2.0 } else { 1.0 };
        let a = (0.14 + (r % 4) as f32 * 0.04) * fade;
        push_line(out, &id_xf, x, y, (x + len).min(width), y, w, col, a);
    }

    // 2. Official `mt` (`bgMG`) layer
    emit_bg_mg_layer(out, seed, width, height, progress, xf, primary, secondary);

    // 3. Shot-specific primary geometric centerpiece (`ut`) + counter-rotating `fixedGeo` (`Yt`)
    if matches!(shot_kind, ShotKind::TypeImpact | ShotKind::FragmentCollage) {
        let variant = seed % 100;
        let geo_rot = if matches!(variant, 6 | 8 | 9 | 14..=17 | 20 | 22 | 23 | 24..) {
            0.0
        } else {
            (((u64::from(seed) * 13) % 360) as f32).to_radians()
        };
        let gxf = xf.child(0., 0., geo_rot, 1.);
        let a_mul = 0.44 * fade;

        // Keep the prior compact recipes for extended artwork not yet ported.
        let recipe = match variant { 0..=15 | 94 | 97 => variant, _ => seed % 16 };
        match recipe {
            14 | 15 => {
                // Official `Ke` isometric 3D extruded cubes (seen in reference f_01!)
                let sgn = if seed % 2 == 0 { 1.0f32 } else { -1.0 };
                for &(cx, cy, rw, rh, al) in &[
                    (p * 0.16 * sgn, p * 0.03, p * 0.56, p * 0.62, 0.24),
                    (-p * 0.42 * sgn, p * 0.22, p * 0.26, p * 0.34, 0.18),
                    (p * 0.48 * sgn, -p * 0.28, p * 0.18, p * 0.24, 0.15),
                ] {
                    push_rect_fill(out, &gxf, cx, cy, rw, rh, 0.0, primary, al * a_mul);
                    push_rect_fill(out, &gxf, cx + rw * 0.18 * sgn, cy - rh * 0.14, rw, rh, 0.0, primary, al * 0.65 * a_mul);
                    push_rect_stroke(out, &gxf, cx, cy, rw, rh, 0.0, 1.5, primary, al * 1.4 * a_mul);
                }
            }
            0 => {
                for (i, (r, sw, alpha)) in [(0.6, 6., 0.8), (0.58, 2., 0.4)].into_iter().enumerate() {
                    push_arc_stroke(out, &gxf, 0., 0., p * r, 0., TAU * stroke(progress, i as u32), 144, sw, primary, alpha);
                }
                for i in 0..32 {
                    let ang = i as f32 / 32. * TAU;
                    let r0 = p * (0.30 + (i % 3) as f32 * 0.05);
                    let r1 = r0 + (p * 0.55 - r0) * stroke(progress, i + 2);
                    push_line(out, &gxf, ang.cos() * r0, ang.sin() * r0, ang.cos() * r1, ang.sin() * r1, 1., primary, 0.2 + (i % 2) as f32 * 0.1);
                }
            }
            94 => {
                let dx = (jitter(seed, 0, 521) - 0.5) * p * 0.2;
                for sign in [-1., 1.] {
                    let mut prev = (dx, -p * 0.52);
                    for j in 1..=16 {
                        let a = j as f32 / 16.;
                        let b = 1. - a;
                        let x = dx + sign * p * 3. * a * b * (b * 0.07 + a * 0.06);
                        let y = -p * (0.52 * b.powi(3) + 1.08 * b * b * a + 0.9 * b * a * a + 0.27 * a.powi(3));
                        push_line(out, &gxf, prev.0, prev.1, x, y, 2., secondary, 0.65 * stroke(progress, 0));
                        prev = (x, y);
                    }
                    push_line(out, &gxf, dx + sign * p * 0.05, p * 0.2, dx + sign * p * 0.02, p * 0.12,
                        1.5, primary, 0.5 * stroke(progress, if sign < 0. { 5 } else { 6 }));
                }
                for i in 0..4 {
                    let start = jitter(seed, i, 523) * TAU;
                    let radius = p * (0.14 + i as f32 * 0.13);
                    push_arc_stroke(out, &gxf, dx, p * 0.25, radius, start,
                        start + TAU * 0.72 * stroke(progress, i + 1), 72,
                        if i == 0 { 2. } else { 1. }, if i % 2 == 0 { primary } else { secondary },
                        0.5 - i as f32 * 0.09);
                }
            }
            97 => {
                let edge = (p * 0.92).max(width * 0.64);
                let s = p * 0.24;
                let top = -s * 0.7;
                let base = s * 0.55;
                triangle(out, &gxf, 0., top, base, s * 0.8, primary, 0.06 * fill_alpha(progress, 0));
                push_polygon_stroke(out, &gxf, &[(0., top), (s * 0.8, base), (-s * 0.8, base)],
                    true, 2., primary, 0.6 * stroke(progress, 0));
                push_line(out, &gxf, -edge, s * 0.05 + p * 0.12, -s * 0.35, s * 0.05, 2.5, secondary, 0.6 * stroke(progress, 1));
                for i in 0..4 {
                    let y = p * (-0.1 + i as f32 * 0.09);
                    push_line(out, &gxf, s * 0.4, s * 0.05 - p * 0.05, edge, y, 1.5,
                        if i == 1 { secondary } else { primary }, (0.45 - i as f32 * 0.05) * stroke(progress, i + 2));
                }
            }
            1 => {
                let e = p * 0.68;
                for (sc, sw, al) in [(1.0, 4.5, 0.7), (0.96, 1.5, 0.38), (0.40, 1.0, 0.55)] {
                    let d = e * sc;
                    push_polygon_stroke(out, &gxf, &[(0.0, -d), (d, 0.0), (0.0, d), (-d, 0.0)], true, sw, primary, al * a_mul);
                }
                push_line(out, &gxf, -e, 0.0, e, 0.0, 1.0, primary, 0.3 * a_mul);
                push_line(out, &gxf, 0.0, -e, 0.0, e, 1.0, primary, 0.3 * a_mul);
            }
            2 => {
                for (r, sw, al) in [(p * 0.60, 4.5, 0.7), (p * 0.57, 1.5, 0.38), (p * 0.25, 1.0, 0.45)] {
                    let pts: Vec<(f32, f32)> = (0..6).map(|k| { let ang = (k as f32) * PI / 3.0; (r * ang.sin(), -r * ang.cos()) }).collect();
                    push_polygon_stroke(out, &gxf, &pts, true, sw, primary, al * a_mul);
                }
                for e in 0..6 {
                    let ang = (e as f32) * PI / 3.0 - PI / 6.0;
                    push_line(out, &gxf, ang.cos() * p * 0.25, ang.sin() * p * 0.25, ang.cos() * p * 0.57, ang.sin() * p * 0.57, 1.5, primary, 0.38 * a_mul);
                }
            }
            3 => {
                let r = p * 0.22 * 1.2;
                let dx = (PI / 3.0).sin() * r * 2.0;
                for (cx, cy) in [(0.0, 0.0), (dx, 0.0), (-(PI / 6.0).sin() * dx, -(PI / 6.0).cos() * dx)] {
                    let pts: Vec<(f32, f32)> = (0..6).map(|k| { let ang = (k as f32) * PI / 3.0; (cx + r * ang.sin(), cy - r * ang.cos()) }).collect();
                    push_polygon_stroke(out, &gxf, &pts, true, 2.5, primary, 0.75 * a_mul);
                }
            }
            4 => {
                for t in 0..3 {
                    push_ellipse_stroke(out, &gxf, p * 0.7, p * 0.7 * 0.18, (t as f32) * PI / 3.0, 48, 1.2, primary, 0.35 * a_mul);
                }
                push_circle_fill(out, &gxf, 0.0, 0.0, p * 0.045, 0.15, primary, 0.75 * a_mul, 0.15);
            }
            5 => {
                let e = p * 0.25;
                push_circle_fill(out, &gxf, 0.0, 0.0, e, 0.08, primary, 0.12 * a_mul, 0.0);
                push_circle_stroke(out, &gxf, 0.0, 0.0, e, 2.0, primary, 0.72 * a_mul);
                push_ellipse_stroke(out, &gxf, p * 0.60, p * 0.15, PI / 6.0, 48, 3.0, primary, 0.48 * a_mul);
                push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.70, 1.0, primary, 0.22 * a_mul);
            }
            7 => {
                for e in 1..=6 {
                    push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.15 * e as f32, if e % 2 == 0 { 1.8 } else { 1.0 }, primary, (0.2 + (e % 3) as f32 * 0.1) * a_mul);
                }
                push_line(out, &gxf, -p * 0.85, 0.0, p * 0.85, 0.0, 1.0, primary, 0.35 * a_mul);
                push_line(out, &gxf, 0.0, -p * 0.85, 0.0, p * 0.85, 1.0, primary, 0.35 * a_mul);
            }
            8 => {
                let ex = p * 0.80;
                let ey = p * 0.56;
                let br = p * 0.14;
                for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let cx = sx * ex;
                    let cy = sy * ey;
                    push_line(out, &gxf, cx - sx * br, cy, cx, cy, 2.8, primary, 0.65 * a_mul);
                    push_line(out, &gxf, cx, cy, cx, cy - sy * br, 2.8, primary, 0.65 * a_mul);
                }
                push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.10, 1.8, primary, 0.4 * a_mul);
            }
            10 => {
                push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.75, 1.0, primary, 0.20 * a_mul);
                let mut pts = Vec::with_capacity(18);
                for t in 0..18u32 {
                    let rad = p * (0.10 + ((seed.wrapping_mul(17).wrapping_add(t * 23)) % 65) as f32 / 100.0);
                    let ang = (((seed.wrapping_mul(11).wrapping_add(t * 37)) % 360) as f32).to_radians();
                    pts.push((ang.cos() * rad, ang.sin() * rad));
                }
                for i in 0..pts.len() {
                    push_circle_fill(out, &gxf, pts[i].0, pts[i].1, 3.0, 0.2, primary, 0.7 * a_mul, 0.1);
                    for j in (i + 1)..pts.len() {
                        let d = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1);
                        if d < p * 0.45 {
                            push_line(out, &gxf, pts[i].0, pts[i].1, pts[j].0, pts[j].1, 1.0, primary, 0.4 * (1.0 - d / (p * 0.45)) * a_mul);
                        }
                    }
                }
            }
            11 => {
                push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.40, 1.2, primary, 0.35 * a_mul);
                push_circle_stroke(out, &gxf, 0.0, 0.0, p * 0.65, 1.0, primary, 0.22 * a_mul);
                for e in 0..8 {
                    let ang = (e as f32 / 8.0) * TAU - PI * 0.5;
                    push_circle_stroke(out, &gxf, ang.cos() * p * 0.65, ang.sin() * p * 0.65, 8.0, 1.0, primary, 0.5 * a_mul);
                }
            }
            12 => {
                let r = p * 0.50;
                for ring in 0..3 {
                    let petals = 8 + ring * 4;
                    let rr = r * (1.0 - ring as f32 * 0.22);
                    let off = (PI / petals as f32) * ring as f32;
                    let al = (0.75 - ring as f32 * 0.15) * a_mul;
                    for k in 0..petals {
                        let ang = (k as f32 / petals as f32) * TAU + off;
                        let tip = (ang.cos() * rr, ang.sin() * rr);
                        let l = ((ang - 0.22).cos() * rr * 0.5, (ang - 0.22).sin() * rr * 0.5);
                        let ri = ((ang + 0.22).cos() * rr * 0.5, (ang + 0.22).sin() * rr * 0.5);
                        push_polygon_stroke(out, &gxf, &[(0.0, 0.0), l, tip, ri], true, 1.0, primary, al);
                    }
                }
            }
            _ => {
                let e = p * 0.25;
                push_circle_stroke(out, &gxf, 0.0, 0.0, e, 1.5, primary, 0.45 * a_mul);
                for n in 0..6 {
                    let ang = (n as f32 / 6.0) * TAU;
                    push_circle_stroke(out, &gxf, ang.cos() * e, ang.sin() * e, e, 1.2, primary, 0.30 * a_mul);
                }
                push_circle_stroke(out, &gxf, 0.0, 0.0, e * 3.0, 1.5, primary, 0.25 * a_mul);
            }
        }
        emit_fixed_geo_layer(out, seed, p, progress, xf, primary, secondary);
    } else if shot_kind == ShotKind::EditorialColumn {
        let hw = width * 0.5;
        let hh = height * 0.5;
        for e in 1..=6 {
            let x = -hw + (e as f32 / 7.0) * width;
            push_line(out, xf, x, -hh, x, hh, 1.0, primary, 0.14 * fade);
        }
        for e in 1..=4 {
            let y = -hh + (e as f32 / 5.0) * height;
            push_line(out, xf, -hw, y, hw, y, 1.0, primary, 0.14 * fade);
        }
        push_rect_stroke(out, xf, 0.0, 0.0, width * 0.6, height * 0.6, 0.0, 3.0, primary, 0.35 * fade);
    } else {
        let hw = width * 0.5;
        let hh = height * 0.5;
        for e in 0..5u32 {
            let sz = (10 + (seed % (e + 1)) * 5) as f32;
            let x = -hw + width * (0.20 + ((seed.wrapping_mul(11).wrapping_add(e)) % 60) as f32 / 100.0);
            let y = -hh + height * (0.20 + ((seed.wrapping_mul(17).wrapping_add(e)) % 60) as f32 / 100.0);
            push_rect_fill(out, xf, x, y, sz, sz, 0.0, primary, 0.32 * fade);
        }
    }
}

/// Official `he(...)` ALL 4 dynamic geometric frame variants around 40% of segments:
///   variant 0: solid border + corner L-brackets (`v`)
///   variant 1: solid border + 4-petal corner dots + white core (`y`)
///   variant 2: solid border + double L-brackets + mid-edge filled diamonds (`b`)
///   variant 3: DASHED border + outward corner triangles + corner pin dots (`x`)
#[allow(clippy::too_many_arguments)]
pub fn emit_segment_frame_decor(
    out: &mut Vec<PrimInstance>,
    placement: &Placement,
    _seg_text: &str,
    font_px: f32,
    t: f32,
    start_time: f32,
    end_time: f32,
    xf: &Transform2D,
    primary: [f32; 3],
) {
    if placement.role == Role::Decoration {
        return;
    }
    let h = placement.frame_hash;
    if ((h & 1023) as f32) / 1024.0 >= 0.40 {
        return;
    }
    let variant = (h >> 10) % 4;
    let p = clamp01((t - start_time) / (end_time - start_time).max(0.35));
    if p <= 0.005 {
        return;
    }
    let pad = (font_px * 0.22).clamp(8.0, 20.0);
    let half_w = placement.measured_width * 0.5 + pad;
    let half_h = placement.measured_height * 0.5 + pad;
    let gap = (half_w.min(half_h) * if variant == 1 { 0.42 } else { 0.30 }).clamp(6.0, 30.0);
    let col = [primary[0] * 0.65, primary[1] * 0.65, primary[2] * 0.65];
    let sw = (font_px * 0.03).clamp(1.3, 2.4);
    let dashed = variant == 3;

    let (cs, sn) = (placement.rotation.cos(), placement.rotation.sin());
    let to_shot = |lx: f32, ly: f32| -> (f32, f32) {
        (placement.x + lx * cs - ly * sn, placement.y + lx * sn + ly * cs)
    };
    let corners = [
        (-half_w, -half_h, -1.0f32, -1.0f32),
        (half_w, -half_h, 1.0, -1.0),
        (half_w, half_h, 1.0, 1.0),
        (-half_w, half_h, -1.0, 1.0),
    ];

    // 4 edges (solid or dashed)
    for side in 0..4 {
        let r = clamp01((p - side as f32 * 0.20) / 0.40);
        if r <= 0.0 {
            continue;
        }
        let a = corners[side];
        let b = corners[(side + 1) % 4];
        let dx = if (b.0 - a.0).abs() < 1e-4 { 0.0 } else if b.0 > a.0 { gap } else { -gap };
        let dy = if (b.1 - a.1).abs() < 1e-4 { 0.0 } else if b.1 > a.1 { gap } else { -gap };
        let sx = a.0 + dx;
        let sy = a.1 + dy;
        let ex = b.0 - dx;
        let ey = b.1 - dy;
        if !dashed {
            let mx = sx + (ex - sx) * r;
            let my = sy + (ey - sy) * r;
            let (p0x, p0y) = to_shot(sx, sy);
            let (p1x, p1y) = to_shot(mx, my);
            push_line(out, xf, p0x, p0y, p1x, p1y, sw, col, 0.85);
        } else {
            let total = (ex - sx).hypot(ey - sy);
            if total < 1.0 {
                continue;
            }
            let vx = (ex - sx) / total;
            let vy = (ey - sy) / total;
            let dash = (font_px * 0.14).clamp(5.0, 9.0);
            let sp = dash * 0.7;
            let lim = total * r;
            let mut pos = 0.0f32;
            while pos + dash <= lim + 0.01 {
                let (p0x, p0y) = to_shot(sx + vx * pos, sy + vy * pos);
                let (p1x, p1y) = to_shot(sx + vx * (pos + dash), sy + vy * (pos + dash));
                push_line(out, xf, p0x, p0y, p1x, p1y, sw, col, 0.85);
                pos += dash + sp;
            }
        }
    }

    // Corner ornaments matching official `v`, `y`, `b`, `x`
    match variant {
        0 => {
            let br = (pad * 0.8).clamp(5.0, 12.0);
            for (idx, &(cx, cy, sx, sy)) in corners.iter().enumerate() {
                let ep = ease_out_elastic(clamp01((p - 0.35 - idx as f32 * 0.14) / 0.30));
                if ep <= 0.02 { continue; }
                let ax = cx + sx * 3.0;
                let ay = cy + sy * 3.0;
                let (o0x, o0y) = to_shot(ax, ay);
                let (h1x, h1y) = to_shot(ax + sx * br * ep, ay);
                let (v1x, v1y) = to_shot(ax, ay + sy * br * ep);
                let al = 0.90 * ep.min(1.0);
                push_line(out, xf, o0x, o0y, h1x, h1y, sw, col, al);
                push_line(out, xf, o0x, o0y, v1x, v1y, sw, col, al);
            }
        }
        1 => {
            // 4-petal corner dots + white center dot (`y`)
            let d = (pad * 0.55).clamp(4.0, 9.0);
            for (idx, &(cx, cy, _, _)) in corners.iter().enumerate() {
                let ep = ease_out_elastic(clamp01((p - 0.35 - idx as f32 * 0.14) / 0.30));
                if ep <= 0.02 { continue; }
                let rad = d * 0.44 * ep;
                for &(ox, oy) in &[(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d)] {
                    let (px, py) = to_shot(cx + ox, cy + oy);
                    push_circle_fill(out, xf, px, py, rad, 0.15, col, 0.85, 0.0);
                }
                let (px, py) = to_shot(cx, cy);
                push_circle_fill(out, xf, px, py, d * 0.30 * ep, 0.15, [1.0, 1.0, 1.0], 0.60, 0.0);
            }
        }
        2 => {
            // Double L-brackets + 4 mid-edge filled diamonds (`b`)
            let br = pad.clamp(6.0, 14.0);
            for (idx, &(cx, cy, sx, sy)) in corners.iter().enumerate() {
                let ep = ease_out_elastic(clamp01((p - 0.35 - idx as f32 * 0.14) / 0.30));
                if ep <= 0.02 { continue; }
                let ax = cx + sx * 2.5;
                let ay = cy + sy * 2.5;
                let (o0x, o0y) = to_shot(ax, ay);
                let (h1x, h1y) = to_shot(ax + sx * br * ep, ay);
                let (v1x, v1y) = to_shot(ax, ay + sy * br * ep);
                push_line(out, xf, o0x, o0y, h1x, h1y, sw * 1.4, col, 0.90);
                push_line(out, xf, o0x, o0y, v1x, v1y, sw * 1.4, col, 0.90);
                let (o2x, o2y) = to_shot(ax + sx * 4.0, ay + sy * 4.0);
                let (h2x, h2y) = to_shot(ax + sx * (br * ep + 4.0), ay + sy * 4.0);
                let (v2x, v2y) = to_shot(ax + sx * 4.0, ay + sy * (br * ep + 4.0));
                push_line(out, xf, o2x, o2y, h2x, h2y, sw * 0.8, col, 0.50);
                push_line(out, xf, o2x, o2y, v2x, v2y, sw * 0.8, col, 0.50);
            }
            let dm = (pad * 0.45).clamp(3.5, 7.0);
            for side in 0..4 {
                let ep = ease_out_elastic(clamp01((p - 0.35 - side as f32 * 0.14) / 0.30));
                if ep <= 0.02 { continue; }
                let a = corners[side];
                let b = corners[(side + 1) % 4];
                let (mx, my) = to_shot((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
                let sz = dm * ep * 1.4;
                push_rect_fill(out, xf, mx, my, sz, sz, placement.rotation + PI * 0.25, col, 0.85);
            }
        }
        _ => {
            // Dashed corner outward triangles + corner dots (`x`)
            let tsz = (pad * 0.6).clamp(4.0, 9.0);
            for (idx, &(cx, cy, sx, sy)) in corners.iter().enumerate() {
                let ep = ease_out_elastic(clamp01((p - 0.35 - idx as f32 * 0.14) / 0.30));
                if ep <= 0.02 { continue; }
                let (px, py) = to_shot(cx, cy);
                push_circle_fill(out, xf, px, py, sw * 0.9, 0.15, col, 0.90, 0.0);
                let dx = sx * FRAC_1_SQRT_2;
                let dy = sy * FRAC_1_SQRT_2;
                let (tx, ty) = to_shot(cx + dx * (2.5 + tsz * ep * 0.65), cy + dy * (2.5 + tsz * ep * 0.65));
                let ang = dy.atan2(dx) + placement.rotation;
                push_rect_fill(out, xf, tx, ty, tsz * ep * 0.85, tsz * ep * 0.85, ang + PI * 0.25, col, 0.88);
            }
        }
    }
}

/// Official `Et(...)` main + 2 secondary bezier light trails + glowing white-core orbs + outer rings + slash blade + burst
#[allow(clippy::too_many_arguments)]
pub fn emit_segment_guide(
    out: &mut Vec<PrimInstance>,
    placement: &Placement,
    font_px: f32,
    t: f32,
    first_glyph_start: f32,
    seg_dur: f32,
    xf: &Transform2D,
    accent: [f32; 3],
    secondary: [f32; 3],
) {
    if placement.role == Role::Decoration {
        return;
    }
    let pre = (0.18 + seg_dur * 0.10).clamp(0.20, 0.38);
    let g_start = first_glyph_start - pre;
    let g_end = first_glyph_start + 0.65;
    if t < g_start || t > g_end {
        return;
    }
    let e = clamp01((t - g_start) / (g_end - g_start).max(0.001));
    let is_hero = placement.role.is_hero_like();
    let col = if is_hero { accent } else { secondary };
    let base_alpha = if is_hero { 0.85 } else { 0.58 };
    let seed = hash_str(&format!("guide:{}:{}", placement.segment_index, placement.text));

    let dir_s = if placement.timing_phase < 0.5 { -1.0 } else { 1.0 };
    let d = if placement.enter_x.abs() > 1.0 { placement.enter_x } else { dir_s * font_px * 1.8 };
    let f = if placement.enter_y.abs() > 1.0 { placement.enter_y } else { -font_px * 0.9 };
    let eval_bez = |p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), u: f32| -> (f32, f32) {
        let a = 1.0 - u;
        (
            a * a * a * p0.0 + 3.0 * a * a * u * p1.0 + 3.0 * a * u * u * p2.0 + u * u * u * p3.0,
            a * a * a * p0.1 + 3.0 * a * a * u * p1.1 + 3.0 * a * u * u * p2.1 + u * u * u * p3.1,
        )
    };

    let head = clamp01(e / 0.35);
    let fade = 1.0 - clamp01((e - 0.40) / 0.30);

    // 1. Main comet bezier trail
    let p0 = (placement.x + d, placement.y + f);
    let p1 = (placement.x + d * 0.6, placement.y + f * 0.4);
    let p2 = (placement.x + d * 0.2, placement.y + f * 0.1);
    let p3 = (placement.x, placement.y);
    if head > 0.0 && fade > 0.0 {
        let mut prev = p0;
        for step in 1..=14 {
            let frac = step as f32 / 14.0;
            let cur = eval_bez(p0, p1, p2, p3, frac * head);
            let w = (if is_hero { 2.5 } else { 1.5 }) + frac * frac * (if is_hero { 5.0 } else { 3.0 });
            let al = (frac * frac * base_alpha * fade * 1.5).min(1.0);
            push_line(out, xf, prev.0, prev.1, cur.0, cur.1, w, col, al);
            prev = cur;
        }
        let tip = eval_bez(p0, p1, p2, p3, head);
        push_circle_fill(out, xf, tip.0, tip.1, if is_hero { 14.0 } else { 9.0 }, 0.65, col, 0.55 * fade, 0.5);
        push_circle_fill(out, xf, tip.0, tip.1, if is_hero { 4.5 } else { 3.0 }, 0.20, [1.0, 1.0, 1.0], 0.98 * fade, 0.9);
    }

    // 2. Secondary sweeping S-curve trails with outer halo rings (seen in f_08 / f_10!)
    if (is_hero || (seed % 10) > 3) && fade > 0.0 {
        let sgn = if (seed & 1) == 0 { 1.0f32 } else { -1.0 };
        let delay = ((seed >> 4) & 15) as f32 / 100.0;
        let r = (e - delay) / 0.55;
        if r > 0.0 && r < 1.3 {
            let u1 = r.min(1.0);
            let u0 = (r - 0.35).max(0.0);
            let sp0 = (placement.x - sgn * font_px * 2.2, placement.y + font_px * 1.4);
            let sp1 = (placement.x - sgn * font_px * 0.7, placement.y - font_px * 1.8);
            let sp2 = (placement.x + sgn * font_px * 0.7, placement.y + font_px * 1.8);
            let sp3 = (placement.x + sgn * font_px * 2.2, placement.y - font_px * 1.4);
            if u1 > u0 {
                let mut prev = eval_bez(sp0, sp1, sp2, sp3, u0);
                for step in 1..=14 {
                    let frac = step as f32 / 14.0;
                    let cur = eval_bez(sp0, sp1, sp2, sp3, u0 + frac * (u1 - u0));
                    let w = (if is_hero { 2.0 } else { 1.0 }) + frac * frac * (if is_hero { 4.8 } else { 2.5 });
                    push_line(out, xf, prev.0, prev.1, cur.0, cur.1, w, col, frac * frac * base_alpha * fade * 0.9);
                    prev = cur;
                }
            }
            if u1 > 0.0 && u1 < 1.0 {
                let tip = eval_bez(sp0, sp1, sp2, sp3, u1);
                push_circle_fill(out, xf, tip.0, tip.1, if is_hero { 8.0 } else { 5.0 }, 0.5, col, 0.9 * fade, 0.5);
                push_circle_fill(out, xf, tip.0, tip.1, if is_hero { 3.0 } else { 1.8 }, 0.2, [1.0, 1.0, 1.0], 1.0 * fade, 0.8);
                push_circle_stroke(out, xf, tip.0, tip.1, if is_hero { 20.0 } else { 12.0 }, if is_hero { 1.8 } else { 1.0 }, col, 0.45 * fade);
            }
        }
    }

    // 3. Burst particles after arrival
    let r = clamp01((e - 0.30) / 0.70);
    if r > 0.0 && r < 1.0 {
        let burst = 1.0 - (1.0 - r).powi(3);
        let count = if is_hero { 6 } else { 3 };
        for k in 0..count {
            let kh = seed.wrapping_mul(2654435761).wrapping_add(k * 97);
            let ang = ((kh & 1023) as f32 / 1024.0) * TAU;
            let spd = (18.0 + (((kh >> 10) & 255) as f32 / 255.0) * 42.0) * if is_hero { 1.0 } else { 0.7 };
            let px = placement.x + ang.cos() * spd * burst;
            let py = placement.y + ang.sin() * spd * burst;
            let rad = ((if is_hero { 3.2 } else { 1.8 }) + (((kh >> 18) & 63) as f32 / 63.0) * 2.8) * (1.0 - r * 0.4);
            let al = (1.0 - r) * if is_hero { 0.9 } else { 0.7 };
            push_circle_fill(out, xf, px, py, rad, 0.2, col, al, 0.4);
        }
    }
}

/// Official `Xt(...)` screen corner editorial frame overlay
pub fn emit_outer_frame(out: &mut Vec<PrimInstance>, width: f32, height: f32, primary: [f32; 3]) {
    let xf = Transform2D::identity();
    let mx = (width * 0.05).max(30.0);
    let my = (height * 0.05).max(30.0);

    push_rect_fill(out, &xf, mx + 15.0, my + 2.0, 30.0, 4.0, 0.0, primary, 0.78);
    push_line(out, &xf, mx, my + 16.0, mx, my + 120.0, 1.0, primary, 0.50);

    push_rect_fill(out, &xf, width - mx - 2.0, height - my - 8.0, 4.0, 16.0, 0.0, primary, 0.78);
    push_line(out, &xf, width - mx - 160.0, height - my, width - mx - 20.0, height - my, 1.0, primary, 0.50);
    push_line(out, &xf, width - mx, height - my - 180.0, width - mx, height - my - 30.0, 1.0, primary, 0.50);

    let cx = width - mx;
    let cy = my + 20.0;
    push_line(out, &xf, cx - 6.0, cy, cx + 6.0, cy, 1.2, primary, 0.78);
    push_line(out, &xf, cx, cy - 6.0, cx, cy + 6.0, 1.2, primary, 0.78);

    push_rect_fill(out, &xf, mx, height - my, 6.0, 6.0, PI * 0.25, primary, 0.72);
    push_four_star(out, &xf, width - mx - 14.0, height - my, 5.5, primary, 0.65);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_rotates_around_shot_origin_and_uses_distinct_salts() {
        let parent = Transform2D { origin_x: 400., origin_y: 270., pivot_x: -150.,
            pivot_y: 125., scale: 1.3, rot: 0.25 };
        let fixed = parent.child(0., 0., -parent.rot, 1.);
        assert_eq!(fixed.apply(0., 0.), parent.apply(0., 0.));
        assert_eq!(fixed.rot, 0.);
        let seed = hash_str("sonnet:sonnet-p0").wrapping_add(2 * 97);
        assert_eq!(seed % 100, 0);
        assert_eq!(mix_seed(seed, 0x9e3779b9) % 8, 5);
        assert_eq!(mix_seed(seed, 0x85ebca6b) % 8, 7);
        for i in 0..64 {
            assert_eq!(stroke(0., i), 0.);
            assert_eq!(stroke(1., i), 1.);
        }
    }
}
