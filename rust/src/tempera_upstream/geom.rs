//! 2D vector geometry primitives, scanline cross-hatching, hole-bridging &
//! ear-clipping triangulation matching `createTemperaPixiRuntime.js`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::hash::seeded_f32;

#[derive(Clone, Copy, Debug)]
pub struct Segment2D {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark2D {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub rotation: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Circle2D {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct HatchSpec {
    pub angle: f32,
    pub spacing: f32,
    pub width: f32,
}

/// `M(seed, salt, scale = 1)`
pub fn hatch_spec(seed: u32, salt: u32, scale: f32) -> HatchSpec {
    let idx = ((seeded_f32(seed, 1, salt) * 4.0).floor() as usize).min(3);
    let angle = [-PI / 4.0, PI / 4.0, -PI / 3.0, PI / 6.0][idx];
    let sp_idx = ((seeded_f32(seed, 2, salt) * 3.0).floor() as usize).min(2);
    let spacing = [9.0_f32, 13.0, 18.0][sp_idx] * scale;
    let width = (spacing * (0.16 + seeded_f32(seed, 3, salt) * 0.14)).max(0.8);
    HatchSpec {
        angle,
        spacing,
        width,
    }
}

/// `N(x, y, w, h)`
pub fn rect_poly(x: f32, y: f32, w: f32, h: f32) -> Vec<[f32; 2]> {
    vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// `P(cx, cy, r, segs = 28)`
pub fn circle_poly(cx: f32, cy: f32, r: f32, segs: usize) -> Vec<[f32; 2]> {
    let n = segs.max(6);
    (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * TAU;
            [cx + a.cos() * r, cy + a.sin() * r]
        })
        .collect()
}

/// `Ze(cx, cy, rx, ry, segs = 32)`
pub fn ellipse_poly(cx: f32, cy: f32, rx: f32, ry: f32, segs: usize) -> Vec<[f32; 2]> {
    let n = segs.max(8);
    (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * TAU;
            [cx + a.cos() * rx, cy + a.sin() * ry]
        })
        .collect()
}

/// `Qe(x, y, w, h, r, segs = 6)`
pub fn rounded_rect_poly(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    segs: usize,
) -> Vec<[f32; 2]> {
    let rad = r.min(w.min(h) * 0.5).max(0.0);
    let s = segs.max(1);
    let corners = [
        (x + w - rad, y + rad, -FRAC_PI_2),
        (x + w - rad, y + h - rad, 0.0),
        (x + rad, y + h - rad, FRAC_PI_2),
        (x + rad, y + rad, PI),
    ];
    let mut out = Vec::with_capacity(4 * (s + 1));
    for (cx, cy, a0) in corners {
        for j in 0..=s {
            let a = a0 + (j as f32 / s as f32) * FRAC_PI_2;
            out.push([cx + a.cos() * rad, cy + a.sin() * rad]);
        }
    }
    out
}

/// `he(cx, cy, rx, ry)`
pub fn diamond_poly(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<[f32; 2]> {
    vec![
        [cx, cy - ry],
        [cx + rx, cy],
        [cx, cy + ry],
        [cx - rx, cy],
    ]
}

/// `$e(pts, cx, cy, angle)`
pub fn rotate_poly(pts: &[[f32; 2]], cx: f32, cy: f32, angle: f32) -> Vec<[f32; 2]> {
    if angle.abs() < 1e-6 {
        return pts.to_vec();
    }
    let (sn, cs) = angle.sin_cos();
    pts.iter()
        .map(|&[x, y]| {
            let dx = x - cx;
            let dy = y - cy;
            [cx + dx * cs - dy * sn, cy + dx * sn + dy * cs]
        })
        .collect()
}

/// `lt(cx, cy, w, h, angle)`
pub fn rotated_rect_poly(cx: f32, cy: f32, w: f32, h: f32, angle: f32) -> Vec<[f32; 2]> {
    rotate_poly(&rect_poly(cx - w * 0.5, cy - h * 0.5, w, h), cx, cy, angle)
}

/// `et(cx, cy, rx, ry, lobes, amp, segs = 96)`
pub fn lobed_ellipse_poly(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    lobes: usize,
    amp: f32,
    segs: usize,
) -> Vec<[f32; 2]> {
    let n = segs.max(24);
    let c = lobes.max(1) as f32;
    let l = amp.max(0.0);
    (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * TAU;
            let k = (1.0 + (a * c).cos() * l) / (1.0 + l);
            [cx + a.cos() * rx * k, cy + a.sin() * ry * k]
        })
        .collect()
}

/// `tt(x0, x1, edge_y, scallop_y, count, arc_segs = 10)`
pub fn scallop_poly(
    x0: f32,
    x1: f32,
    edge_y: f32,
    scallop_y: f32,
    count: usize,
    arc_segs: usize,
) -> Vec<[f32; 2]> {
    let c = count.max(1);
    let s = arc_segs.max(3);
    let step = (x1 - x0) / c as f32;
    let rad = step.abs() * 0.5;
    let dir = if scallop_y >= edge_y { 1.0 } else { -1.0 };
    let mut pts = vec![[x0, edge_y], [x1, edge_y]];
    for i in (0..c).rev() {
        let mid_x = x0 + step * (i as f32 + 0.5);
        for j in 0..=s {
            let a = (j as f32 / s as f32) * PI;
            pts.push([mid_x + step * 0.5 * a.cos(), scallop_y + dir * a.sin() * rad]);
        }
    }
    pts
}

/// `nt(cx, cy, rx, ry, segs = 64)`
pub fn heart_poly(cx: f32, cy: f32, rx: f32, ry: f32, segs: usize) -> Vec<[f32; 2]> {
    let n = segs.max(16);
    let mut raw = Vec::with_capacity(n);
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for i in 0..n {
        let t = (i as f32 / n as f32) * TAU;
        let x = t.sin().powi(3) * 16.0;
        let y = -(13.0 * t.cos()
            - 5.0 * (2.0 * t).cos()
            - 2.0 * (3.0 * t).cos()
            - (4.0 * t).cos());
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        raw.push([x, y]);
    }
    let dx = ((max_x - min_x) * 0.5).max(1e-5);
    let dy = ((max_y - min_y) * 0.5).max(1e-5);
    let mx = (min_x + max_x) * 0.5;
    let my = (min_y + max_y) * 0.5;
    raw.into_iter()
        .map(|[x, y]| [cx + ((x - mx) / dx) * rx, cy + ((y - my) / dy) * ry])
        .collect()
}

/// `rt(cx, cy, r_in, r_out, a0, a1, segs = 10)`
pub fn annular_sector_poly(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    segs: usize,
) -> Vec<[f32; 2]> {
    let s = segs.max(2);
    let mut out = Vec::with_capacity((s + 1) * 2);
    for i in 0..=s {
        let a = a0 + (a1 - a0) * (i as f32 / s as f32);
        out.push([cx + a.cos() * r_out, cy + a.sin() * r_out]);
    }
    for i in (0..=s).rev() {
        let a = a0 + (a1 - a0) * (i as f32 / s as f32);
        out.push([cx + a.cos() * r_in, cy + a.sin() * r_in]);
    }
    out
}

/// `it(cx, cy, r_outer, r_inner, points, rot = 0)`
pub fn star_poly(
    cx: f32,
    cy: f32,
    r_outer: f32,
    r_inner: f32,
    points: usize,
    rot: f32,
) -> Vec<[f32; 2]> {
    let p = points.max(3);
    let total = p * 2;
    (0..total)
        .map(|i| {
            let r = if i % 2 == 0 { r_outer } else { r_inner };
            let a = rot - FRAC_PI_2 + (i as f32 / total as f32) * TAU;
            [cx + a.cos() * r, cy + a.sin() * r]
        })
        .collect()
}

/// `at(x0, x1, y, thickness, arch_amp, segs = 28)`
pub fn ribbon_poly(
    x0: f32,
    x1: f32,
    y: f32,
    thickness: f32,
    arch_amp: f32,
    segs: usize,
) -> Vec<[f32; 2]> {
    let n = segs.max(4);
    let half = thickness * 0.5;
    let mut top = Vec::with_capacity(n + 1);
    let mut bot = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let px = x0 + (x1 - x0) * u;
        let py = y + (u * PI).sin() * arch_amp;
        top.push([px, py - half]);
        bot.push([px, py + half]);
    }
    bot.reverse();
    top.extend(bot);
    top
}

/// `ot(seed, salt, w, h, count, base_radius)`
pub fn scatter_circles(
    seed: u32,
    salt: u32,
    w: f32,
    h: f32,
    count: usize,
    base_radius: f32,
) -> Vec<Circle2D> {
    if count == 0 || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let cols = ((w / h) * count as f32).sqrt().round().max(1.0) as usize;
    let rows = count.div_ceil(cols).max(1);
    let cw = w / cols as f32;
    let ch = h / rows as f32;
    (0..count)
        .map(|i| {
            let c = i % cols;
            let r = i / cols;
            Circle2D {
                x: cw * (c as f32 + 0.15 + seeded_f32(seed, i as i32, salt) * 0.7),
                y: ch * (r as f32 + 0.15 + seeded_f32(seed, i as i32, salt + 3) * 0.7),
                radius: base_radius * (0.55 + seeded_f32(seed, i as i32, salt + 7) * 0.75),
            }
        })
        .collect()
}

/// `ve(seed, salt, cx, cy, r, turns = 2)`
pub fn spiral_pts(
    seed: u32,
    salt: u32,
    cx: f32,
    cy: f32,
    r: f32,
    turns: f32,
) -> Vec<[f32; 2]> {
    let steps = (13.0 * turns.max(1.0)).round().max(13.0) as usize;
    (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32;
            let a = u * TAU * turns.max(1.0);
            let jr = (seeded_f32(seed, i as i32, salt) - 0.5) * r * 0.26;
            let ja = (seeded_f32(seed, i as i32, salt + 7) - 0.5) * 0.22;
            let rad = r * (0.52 + 0.48 * u) + jr;
            [cx + (a + ja).cos() * rad, cy + (a + ja).sin() * rad * 0.82]
        })
        .collect()
}

/// `ye(seed, salt, x0, x1, y, amp, segs = 24)`
pub fn wave_pts(
    seed: u32,
    salt: u32,
    x0: f32,
    x1: f32,
    y: f32,
    amp: f32,
    segs: usize,
) -> Vec<[f32; 2]> {
    let n = segs.max(2);
    let phase = seeded_f32(seed, 0, salt) * TAU;
    (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let s = (u * TAU * 1.5 + phase).sin();
            let j = (seeded_f32(seed, i as i32, salt) - 0.5) * amp * 0.5;
            [x0 + (x1 - x0) * u, y + s * amp + j]
        })
        .collect()
}

/// `be` / `xe` / `Se`
pub fn line_marks(
    seed: u32,
    salt: u32,
    x: f32,
    y: f32,
    count: usize,
    step: f32,
    size: f32,
    angle: f32,
) -> Vec<Mark2D> {
    let (sn, cs) = angle.sin_cos();
    (0..count)
        .map(|i| {
            let jitter = (seeded_f32(seed, i as i32, salt) - 0.5) * step * 0.16;
            let d = i as f32 * step + jitter;
            Mark2D {
                x: x + cs * d,
                y: y + sn * d,
                size: size * (0.82 + seeded_f32(seed, i as i32, salt + 3) * 0.36),
                rotation: (seeded_f32(seed, i as i32, salt + 11) - 0.5) * 0.3,
            }
        })
        .collect()
}

/// `Ce(w, h, step, size = 1.6)`
pub fn dot_grid_marks(w: f32, h: f32, step: f32, size: f32) -> Vec<Mark2D> {
    if step <= 0.0 || w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let cols = ((w / step).ceil() as usize + 1).min(200);
    let rows = ((h / step).ceil() as usize + 1).min(200);
    let mut out = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        let shift = if r % 2 == 0 { 0.0 } else { step * 0.5 };
        for c in 0..cols {
            out.push(Mark2D {
                x: c as f32 * step + shift,
                y: r as f32 * step,
                size,
                rotation: 0.0,
            });
        }
    }
    out
}

/// `we(seed, salt, w, h, count)`
pub fn angled_lines(
    seed: u32,
    salt: u32,
    w: f32,
    h: f32,
    count: usize,
) -> Vec<Segment2D> {
    let n = count.min(3);
    (0..n)
        .map(|i| {
            let y = h * (0.18 + seeded_f32(seed, i as i32, salt) * 0.64);
            let dir = if seeded_f32(seed, i as i32, salt + 5) > 0.5 {
                1.0
            } else {
                -1.0
            };
            let ang = dir * (0.07 + seeded_f32(seed, i as i32, salt + 9) * 0.11);
            let dy = ang.tan() * (w * 0.9);
            Segment2D {
                x1: -w * 0.3,
                y1: y - dy,
                x2: w * 1.3,
                y2: y + dy,
            }
        })
        .collect()
}

/// Arbitrary simple polygon scanline clipping for `R` (`_e` cross-hatching).
pub fn hatch_polygon_segments(pts: &[[f32; 2]], hatch: HatchSpec) -> Vec<Segment2D> {
    if pts.len() < 3 || hatch.spacing <= 0.0 {
        return Vec::new();
    }
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &[x, y] in pts {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let cx = (min_x + max_x) * 0.5;
    let cy = (min_y + max_y) * 0.5;
    let diag = (max_x - min_x).hypot(max_y - min_y);
    if diag <= 1e-3 {
        return Vec::new();
    }

    let (sin_a, cos_a) = hatch.angle.sin_cos();
    // Normal perpendicular to hatch direction (cos_a, sin_a)
    let nx = -sin_a;
    let ny = cos_a;
    let max_lines = (diag / (hatch.spacing * 2.0)).ceil() as i32 + 2;
    let k_max = max_lines.min(160);
    let n = pts.len();
    let mut out = Vec::new();
    let mut hits = Vec::with_capacity(16);

    for k in -k_max..=k_max {
        let offset = k as f32 * hatch.spacing;
        let ox = cx + nx * offset;
        let oy = cy + ny * offset;
        // Intersect ray (ox, oy) + t * (cos_a, sin_a) against polygon edges using perpendicular distance v = dot(p - o, n)
        hits.clear();
        for i in 0..n {
            let p0 = pts[i];
            let p1 = pts[(i + 1) % n];
            let v0 = (p0[0] - ox) * nx + (p0[1] - oy) * ny;
            let v1 = (p1[0] - ox) * nx + (p1[1] - oy) * ny;
            if (v0 <= 0.0 && v1 > 0.0) || (v1 <= 0.0 && v0 > 0.0) {
                let u = v0 / (v0 - v1);
                let ix = p0[0] + (p1[0] - p0[0]) * u;
                let iy = p0[1] + (p1[1] - p0[1]) * u;
                let t = (ix - ox) * cos_a + (iy - oy) * sin_a;
                hits.push(t);
            }
        }
        hits.sort_by(|a, b| a.total_cmp(b));
        for pair in hits.chunks_exact(2) {
            if pair[1] - pair[0] >= 0.5 {
                out.push(Segment2D {
                    x1: ox + cos_a * pair[0],
                    y1: oy + sin_a * pair[0],
                    x2: ox + cos_a * pair[1],
                    y2: oy + sin_a * pair[1],
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Triangulation (Hole bridging + Ear-clipping)
// ---------------------------------------------------------------------------
fn signed_area(pts: &[[f32; 2]]) -> f32 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0_f32;
    for i in 0..pts.len() {
        let [x0, y0] = pts[i];
        let [x1, y1] = pts[(i + 1) % pts.len()];
        area += x0 * y1 - x1 * y0;
    }
    area * 0.5
}

fn ensure_winding(pts: &[[f32; 2]], ccw: bool) -> Vec<[f32; 2]> {
    let area = signed_area(pts);
    let is_ccw = area > 0.0;
    if is_ccw == ccw {
        pts.to_vec()
    } else {
        pts.iter().copied().rev().collect()
    }
}

#[inline]
fn cross2(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

#[inline]
fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let c1 = cross2(a, b, p);
    let c2 = cross2(b, c, p);
    let c3 = cross2(c, a, p);
    c1 >= -1e-4 && c2 >= -1e-4 && c3 >= -1e-4
}

fn bridge_one_hole(outer: &mut Vec<[f32; 2]>, hole: &[[f32; 2]]) {
    if hole.len() < 3 || outer.len() < 3 {
        return;
    }
    // Find rightmost vertex M in hole.
    let (m_idx, _) = hole
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
        .unwrap();
    let m = hole[m_idx];

    // Ray from M in +X direction: find closest intersection on any outer edge.
    let n = outer.len();
    let mut best_t = f32::INFINITY;
    let mut best_edge = None;
    for i in 0..n {
        let a = outer[i];
        let b = outer[(i + 1) % n];
        if (a[1] <= m[1] && b[1] > m[1]) || (b[1] <= m[1] && a[1] > m[1]) {
            let u = (m[1] - a[1]) / (b[1] - a[1]);
            let ix = a[0] + (b[0] - a[0]) * u;
            if ix >= m[0] - 1e-4 && ix - m[0] < best_t {
                best_t = ix - m[0];
                best_edge = Some((i, [ix, m[1]]));
            }
        }
    }

    let p_idx = if let Some((ei, inter)) = best_edge {
        let a = outer[ei];
        let b = outer[(ei + 1) % n];
        let cand_idx = if a[0] >= b[0] { ei } else { (ei + 1) % n };
        let cand = outer[cand_idx];
        // Check if any reflex vertex inside triangle (M, inter, cand) is closer/visible.
        let (t0, t1, t2) = if cross2(m, inter, cand) >= 0.0 {
            (m, inter, cand)
        } else {
            (m, cand, inter)
        };
        let mut chosen = cand_idx;
        let mut best_dist = (cand[0] - m[0]).hypot(cand[1] - m[1]);
        for (vi, &v) in outer.iter().enumerate() {
            if v[0] >= m[0] && point_in_tri(v, t0, t1, t2) {
                let d = (v[0] - m[0]).hypot(v[1] - m[1]);
                if d < best_dist - 1e-4 {
                    best_dist = d;
                    chosen = vi;
                }
            }
        }
        chosen
    } else {
        // Fallback: closest outer vertex to M.
        outer
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let da = (a[0] - m[0]).powi(2) + (a[1] - m[1]).powi(2);
                let db = (b[0] - m[0]).powi(2) + (b[1] - m[1]).powi(2);
                da.total_cmp(&db)
            })
            .map_or(0, |(idx, _)| idx)
    };

    // Splice hole into outer at p_idx -> m_idx.. -> m_idx -> p_idx.
    let mut combined = Vec::with_capacity(outer.len() + hole.len() + 2);
    combined.extend_from_slice(&outer[..=p_idx]);
    for k in 0..=hole.len() {
        combined.push(hole[(m_idx + k) % hole.len()]);
    }
    combined.push(outer[p_idx]);
    if p_idx + 1 < outer.len() {
        combined.extend_from_slice(&outer[p_idx + 1..]);
    }
    *outer = combined;
}

/// Triangulate a simple polygon (with optional holes) into triangle corner positions.
pub fn triangulate_with_holes(outer: &[[f32; 2]], holes: &[Vec<[f32; 2]>]) -> Vec<[f32; 2]> {
    if outer.len() < 3 {
        return Vec::new();
    }
    let mut ring = ensure_winding(outer, true);
    if !holes.is_empty() {
        // Process holes from rightmost maximum-x to leftmost so bridges never cross earlier holes.
        let mut sorted_holes: Vec<(f32, Vec<[f32; 2]>)> = holes
            .iter()
            .filter(|h| h.len() >= 3)
            .map(|h| {
                let cw = ensure_winding(h, false);
                let max_x = cw.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
                (max_x, cw)
            })
            .collect();
        sorted_holes.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, h) in sorted_holes {
            bridge_one_hole(&mut ring, &h);
        }
    }

    ear_clip(&ring)
}

fn ear_clip(ring: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![ring[0], ring[1], ring[2]];
    }
    // Fast path for axis-aligned or convex 4-gons.
    if n == 4 {
        let c0 = cross2(ring[0], ring[1], ring[2]);
        let c1 = cross2(ring[2], ring[3], ring[0]);
        if c0 >= -1e-4 && c1 >= -1e-4 {
            return vec![ring[0], ring[1], ring[2], ring[0], ring[2], ring[3]];
        }
    }

    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity((n - 2) * 3);
    let mut guard = 0usize;
    let max_iter = n * n + 16;

    let mut i = 0usize;
    while idx.len() > 3 && guard < max_iter {
        guard += 1;
        let len = idx.len();
        let prev_i = (i + len - 1) % len;
        let next_i = (i + 1) % len;
        let a = ring[idx[prev_i]];
        let b = ring[idx[i]];
        let c = ring[idx[next_i]];
        if cross2(a, b, c) > 1e-5 {
            let mut blocked = false;
            for &vi in &idx {
                if vi == idx[prev_i] || vi == idx[i] || vi == idx[next_i] {
                    continue;
                }
                let p = ring[vi];
                if (p[0] - a[0]).abs() < 1e-4 && (p[1] - a[1]).abs() < 1e-4
                    || (p[0] - b[0]).abs() < 1e-4 && (p[1] - b[1]).abs() < 1e-4
                    || (p[0] - c[0]).abs() < 1e-4 && (p[1] - c[1]).abs() < 1e-4
                {
                    continue;
                }
                if point_in_tri(p, a, b, c) {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                out.push(a);
                out.push(b);
                out.push(c);
                idx.remove(i);
                i %= idx.len();
                continue;
            }
        }
        i = (i + 1) % len;
        if i == 0 && guard > len * 2 {
            // Degenerate zero-area vertex fallback: drop collinear vertex cleanly.
            let rem = idx.len();
            if rem > 3 {
                let pa = ring[idx[rem - 1]];
                let pb = ring[idx[0]];
                let pc = ring[idx[1]];
                if cross2(pa, pb, pc).abs() <= 1e-3 {
                    idx.remove(0);
                }
            }
        }
    }
    if idx.len() == 3 {
        out.push(ring[idx[0]]);
        out.push(ring[idx[1]]);
        out.push(ring[idx[2]]);
    }
    out
}

/// Converts a sequence of polyline vertices into quad-strip triangle corners with `thickness`.
pub fn append_polyline_triangles(
    out: &mut Vec<[f32; 2]>,
    pts: &[[f32; 2]],
    closed: bool,
    width: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let half = (width * 0.5).max(0.5);
    let seg_count = if closed { pts.len() } else { pts.len() - 1 };
    for i in 0..seg_count {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % pts.len()];
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let len = dx.hypot(dy);
        if len < 1e-4 {
            continue;
        }
        let nx = (-dy / len) * half;
        let ny = (dx / len) * half;
        let a = [p0[0] + nx, p0[1] + ny];
        let b = [p0[0] - nx, p0[1] - ny];
        let c = [p1[0] - nx, p1[1] - ny];
        let d = [p1[0] + nx, p1[1] + ny];
        out.extend_from_slice(&[a, b, c, a, c, d]);
    }
}

pub fn append_segment_triangles(out: &mut Vec<[f32; 2]>, segs: &[Segment2D], width: f32) {
    let half = (width * 0.5).max(0.45);
    for s in segs {
        let dx = s.x2 - s.x1;
        let dy = s.y2 - s.y1;
        let len = dx.hypot(dy);
        if len < 1e-4 {
            continue;
        }
        let nx = (-dy / len) * half;
        let ny = (dx / len) * half;
        let a = [s.x1 + nx, s.y1 + ny];
        let b = [s.x1 - nx, s.y1 - ny];
        let c = [s.x2 - nx, s.y2 - ny];
        let d = [s.x2 + nx, s.y2 + ny];
        out.extend_from_slice(&[a, b, c, a, c, d]);
    }
}
