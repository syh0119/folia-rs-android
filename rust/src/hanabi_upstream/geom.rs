//! 2D geometry helpers & premultiplied vertex-color triangles for Hanabi blocks,
//! curved bands, animated outlines, rounded pills, ticket cutouts, and vector ornaments.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TriVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[inline]
pub fn push_tri_premul(out: &mut Vec<TriVertex>, p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], rgba: [f32; 4]) {
    let pm = [
        rgba[0] * rgba[3],
        rgba[1] * rgba[3],
        rgba[2] * rgba[3],
        rgba[3],
    ];
    out.push(TriVertex { pos: p0, color: pm });
    out.push(TriVertex { pos: p1, color: pm });
    out.push(TriVertex { pos: p2, color: pm });
}

pub fn push_quad_pts(
    out: &mut Vec<TriVertex>,
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    rgba: [f32; 4],
) {
    push_tri_premul(out, p0, p1, p2, rgba);
    push_tri_premul(out, p0, p2, p3, rgba);
}

#[derive(Clone, Copy, Debug)]
pub struct Xform2D {
    pub tx: f32,
    pub ty: f32,
    pub rot: f32,
    pub sx: f32,
    pub sy: f32,
}

impl Xform2D {
    pub fn identity() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            rot: 0.0,
            sx: 1.0,
            sy: 1.0,
        }
    }

    #[inline]
    pub fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        let sx = x * self.sx;
        let sy = y * self.sy;
        let (s, c) = self.rot.sin_cos();
        [self.tx + sx * c - sy * s, self.ty + sx * s + sy * c]
    }
}

pub fn push_rect(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rgba: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 || rgba[3] <= 1e-4 {
        return;
    }
    let p0 = xf.apply(x, y);
    let p1 = xf.apply(x + w, y);
    let p2 = xf.apply(x + w, y + h);
    let p3 = xf.apply(x, y + h);
    push_quad_pts(out, p0, p1, p2, p3, rgba);
}

pub fn push_fan_poly(out: &mut Vec<TriVertex>, xf: &Xform2D, pts: &[[f32; 2]], rgba: [f32; 4]) {
    if pts.len() < 3 || rgba[3] <= 1e-4 {
        return;
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in pts {
        cx += p[0];
        cy += p[1];
    }
    cx /= pts.len() as f32;
    cy /= pts.len() as f32;
    let center = xf.apply(cx, cy);
    for i in 0..pts.len() {
        let a = xf.apply(pts[i][0], pts[i][1]);
        let b = xf.apply(pts[(i + 1) % pts.len()][0], pts[(i + 1) % pts.len()][1]);
        push_tri_premul(out, center, a, b, rgba);
    }
}

pub fn push_round_rect(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    rgba: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 || rgba[3] <= 1e-4 {
        return;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.5 {
        push_rect(out, xf, x, y, w, h, rgba);
        return;
    }
    let segs = 6usize;
    let mut pts = Vec::with_capacity(4 * (segs + 1));
    let corners = [
        (x + w - r, y + r, -FRAC_PI_2, 0.0),
        (x + w - r, y + h - r, 0.0, FRAC_PI_2),
        (x + r, y + h - r, FRAC_PI_2, PI),
        (x + r, y + r, PI, PI + FRAC_PI_2),
    ];
    for (cx, cy, a0, a1) in corners {
        for s in 0..=segs {
            let a = a0 + (a1 - a0) * (s as f32 / segs as f32);
            pts.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
    }
    push_fan_poly(out, xf, &pts, rgba);
}

pub fn push_circle(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    cx: f32,
    cy: f32,
    r: f32,
    rgba: [f32; 4],
) {
    if r <= 0.1 || rgba[3] <= 1e-4 {
        return;
    }
    let segs = (r * 0.9).clamp(16.0, 44.0) as usize;
    let center = xf.apply(cx, cy);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let p0 = xf.apply(cx + a0.cos() * r, cy + a0.sin() * r);
        let p1 = xf.apply(cx + a1.cos() * r, cy + a1.sin() * r);
        push_tri_premul(out, center, p0, p1, rgba);
    }
}

pub fn push_ring_stroke(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    width: f32,
    a_start: f32,
    a_end: f32,
    segs: usize,
    rgba: [f32; 4],
) {
    if width <= 0.05 || rgba[3] <= 1e-4 || segs == 0 {
        return;
    }
    let hw = width * 0.5;
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let a0 = a_start + (a_end - a_start) * t0;
        let a1 = a_start + (a_end - a_start) * t1;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        // Normal offset along radial direction
        let nx0 = c0 * hw;
        let ny0 = s0 * hw;
        let nx1 = c1 * hw;
        let ny1 = s1 * hw;
        let p0 = xf.apply(cx + c0 * rx - nx0, cy + s0 * ry - ny0);
        let p1 = xf.apply(cx + c0 * rx + nx0, cy + s0 * ry + ny0);
        let p2 = xf.apply(cx + c1 * rx + nx1, cy + s1 * ry + ny1);
        let p3 = xf.apply(cx + c1 * rx - nx1, cy + s1 * ry - ny1);
        push_quad_pts(out, p0, p1, p2, p3, rgba);
    }
}

/// Ticket polygon matching `createHanabiPixiRuntime.js` L3173-3190 (semicircular end notches + perf holes).
pub fn push_ticket(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    w: f32,
    h: f32,
    rgba: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 || rgba[3] <= 1e-4 {
        return;
    }
    let notch = (h * 0.2).min(w * 0.25);
    let hw = w * 0.5;
    let hh = h * 0.5;
    // Build middle span minus notches + top/bottom strips for exact concavity!
    // Left notches cut inward centered at (-hw, 0), radius `notch`.
    // Right notches cut inward centered at (+hw, 0), radius `notch`.
    push_rect(out, xf, -hw, -hh, w, hh - notch, rgba);
    push_rect(out, xf, -hw, notch, w, hh - notch, rgba);
    // Center band between left notch edge and right notch edge:
    if hw > notch {
        push_rect(out, xf, -hw + notch, -notch, w - 2.0 * notch, 2.0 * notch, rgba);
    }
    // Fill curved corners between rectangle boundary and semicircular notch:
    let segs = 10usize;
    for i in 0..segs {
        let t0 = -FRAC_PI_2 + PI * (i as f32 / segs as f32);
        let t1 = -FRAC_PI_2 + PI * ((i + 1) as f32 / segs as f32);
        // Right notch (-PI/2 .. +PI/2 pointing inward from +hw)
        let rx0 = hw - t0.cos() * notch;
        let ry0 = t0.sin() * notch;
        let rx1 = hw - t1.cos() * notch;
        let ry1 = t1.sin() * notch;
        let r_corner0 = xf.apply(hw - notch, ry0);
        let r_corner1 = xf.apply(hw - notch, ry1);
        push_quad_pts(out, r_corner0, xf.apply(rx0, ry0), xf.apply(rx1, ry1), r_corner1, rgba);
        // Left notch (pointing inward from -hw)
        let lx0 = -hw + t0.cos() * notch;
        let lx1 = -hw + t1.cos() * notch;
        let l_corner0 = xf.apply(-hw + notch, ry0);
        let l_corner1 = xf.apply(-hw + notch, ry1);
        push_quad_pts(out, l_corner0, xf.apply(lx0, ry0), xf.apply(lx1, ry1), l_corner1, rgba);
    }
    // Perforation dots near right tear line
    let perf_x = hw - (h * 0.62).min(w * 0.2);
    let dot_r = (h * 0.028).max(0.8);
    let mut y = -hh + h * 0.14;
    let dark = [0.0, 0.0, 0.0, 0.28 * rgba[3]];
    while y < hh - h * 0.1 {
        push_circle(out, xf, perf_x, y, dot_r, dark);
        y += h * 0.16;
    }
}

/// Polyline stroke expansion with miter/bevel joins.
pub fn push_polyline(
    out: &mut Vec<TriVertex>,
    xf: &Xform2D,
    pts: &[[f32; 2]],
    width: f32,
    closed: bool,
    rgba: [f32; 4],
) {
    if pts.len() < 2 || width <= 0.05 || rgba[3] <= 1e-4 {
        return;
    }
    let hw = width * 0.5;
    let count = if closed { pts.len() } else { pts.len() - 1 };
    for i in 0..count {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        if len < 1e-4 {
            continue;
        }
        let nx = -dy / len * hw;
        let ny = dx / len * hw;
        let p0 = xf.apply(a[0] - nx, a[1] - ny);
        let p1 = xf.apply(a[0] + nx, a[1] + ny);
        let p2 = xf.apply(b[0] + nx, b[1] + ny);
        let p3 = xf.apply(b[0] - nx, b[1] - ny);
        push_quad_pts(out, p0, p1, p2, p3, rgba);
        // Round cap at vertex a & b for clean joins
        if i > 0 || closed {
            push_circle(out, xf, a[0], a[1], hw * 0.96, rgba);
        }
    }
    if !closed {
        push_circle(out, xf, pts[0][0], pts[0][1], hw * 0.92, rgba);
        let last = pts[pts.len() - 1];
        push_circle(out, xf, last[0], last[1], hw * 0.92, rgba);
    }
}
