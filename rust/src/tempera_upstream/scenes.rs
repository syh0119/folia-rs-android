//! Tempera vector block scene builder, gradient vertex shader-space coloring,
//! shared editorial accents (`kt`, `At`), and animated node transform evaluator.

use std::f32::consts::{FRAC_PI_4, TAU};

use super::geom::{
    Circle2D, HatchSpec, Mark2D, Segment2D, angled_lines, append_polyline_triangles,
    append_segment_triangles, circle_poly, diamond_poly, hatch_polygon_segments, hatch_spec,
    line_marks, rect_poly, rotated_rect_poly, spiral_pts, triangulate_with_holes,
};
use super::hash::{clamp01, ease_in_out_h, ease_out_m, seeded_f32};
use super::palette::TemperaPalette;
use super::program::{DecorSpec, MotifKind, Shot};

#[derive(Clone, Debug)]
pub struct TriVertex {
    pub x: f32,
    pub y: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct BlockAnim {
    pub base_x: f32,
    pub base_y: f32,
    pub base_rot: f32,
    pub base_alpha: f32,
    pub enter_dx: f32,
    pub enter_dy: f32,
    pub delay_frac: f32,
    pub span_frac: f32,
    pub drift: bool,
    pub drift_phase: f32,
    pub grow: bool,
}

#[derive(Clone, Debug)]
pub struct BlockNode {
    /// Triangle corner list in node-local coordinates (centered around node pivot `(base_x, base_y)`).
    pub tris: Vec<TriVertex>,
    pub anim: BlockAnim,
    /// Optional parent group (rotation around `(group_x, group_y)` applied after child's local motion).
    pub group: Option<(f32, f32, f32)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NodeOpts {
    pub alpha: f32,
    pub delay: f32,
    pub span: f32,
    pub enter_dx: f32,
    pub enter_dy: f32,
    pub drift: bool,
    pub grow: bool,
}

impl NodeOpts {
    pub fn new() -> Self {
        Self {
            alpha: 1.0,
            delay: 0.0,
            span: 0.45,
            enter_dx: 0.0,
            enter_dy: 0.0,
            drift: false,
            grow: false,
        }
    }
    pub fn delay(mut self, d: f32) -> Self {
        self.delay = d;
        self
    }
    pub fn span(mut self, s: f32) -> Self {
        self.span = s;
        self
    }
    pub fn alpha(mut self, a: f32) -> Self {
        self.alpha = a;
        self
    }
    pub fn enter_dx(mut self, dx: f32) -> Self {
        self.enter_dx = dx;
        self
    }
    pub fn enter_dy(mut self, dy: f32) -> Self {
        self.enter_dy = dy;
        self
    }
    pub fn drift(mut self, v: bool) -> Self {
        self.drift = v;
        self
    }
    pub fn grow(mut self, v: bool) -> Self {
        self.grow = v;
        self
    }
}

pub struct SceneBuilder<'a> {
    pub width: f32,
    pub height: f32,
    pub bleed: f32,
    pub seed: u32,
    pub flow_angle: f32,
    pub show_decor: bool,
    pub palette: &'a TemperaPalette,
    pub decor: &'a DecorSpec,
    pub grad_angle: f32,
    pub nodes: Vec<BlockNode>,
}

impl<'a> SceneBuilder<'a> {
    pub fn new(
        width: f32,
        height: f32,
        seed: u32,
        flow_angle: f32,
        show_decor: bool,
        palette: &'a TemperaPalette,
        decor: &'a DecorSpec,
    ) -> Self {
        let m = width.max(height);
        let bleed = m * 0.09 + m * 0.08;
        let grad_angle = seeded_f32(seed, 3, 197) * TAU;
        Self {
            width,
            height,
            bleed,
            seed,
            flow_angle,
            show_decor,
            palette,
            decor,
            grad_angle,
            nodes: Vec::with_capacity(20),
        }
    }

    pub fn bleed_step(&self) -> f32 {
        self.width.max(self.height) * 0.09
    }

    fn color_for_vertex(&self, x: f32, y: f32, min_x: f32, max_x: f32, min_y: f32, max_y: f32, base: [f32; 4], use_grad: bool) -> [f32; 4] {
        if !use_grad {
            return base;
        }
        let Some(ref grad) = self.palette.gradient else {
            return base;
        };
        let w = (max_x - min_x).max(1.0);
        let h = (max_y - min_y).max(1.0);
        let u = (x - min_x) / w;
        let v = (y - min_y) / h;
        let cx = u - 0.5;
        let cy = v - 0.5;
        let pos = (cx * self.grad_angle.cos() + cy * self.grad_angle.sin() + 0.5).clamp(0.0, 1.0);
        let scaled = pos * 3.0;
        let stop = if scaled < 1.0 {
            mix_rgba(grad[0], grad[1], scaled)
        } else if scaled < 2.0 {
            mix_rgba(grad[1], grad[2], scaled - 1.0)
        } else {
            mix_rgba(grad[2], grad[3], scaled - 2.0)
        };
        // `Oe`: colorMix(stop, base, 0.5)
        let mut out = mix_rgba(stop, base, 0.5);
        out[3] = base[3];
        out
    }

    fn push_raw_tris(
        &mut self,
        pts: Vec<[f32; 2]>,
        pivot_x: f32,
        pivot_y: f32,
        color: [f32; 4],
        alpha: f32,
        use_grad: bool,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        if pts.len() < 3 || alpha <= 0.002 {
            return;
        }
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for &[x, y] in &pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let verts = pts
            .into_iter()
            .map(|[x, y]| TriVertex {
                x: x - pivot_x,
                y: y - pivot_y,
                color: self.color_for_vertex(x, y, min_x, max_x, min_y, max_y, color, use_grad),
            })
            .collect();
        let drift_phase = seeded_f32(self.seed, self.nodes.len() as i32, 173) * TAU;
        self.nodes.push(BlockNode {
            tris: verts,
            anim: BlockAnim {
                base_x: pivot_x,
                base_y: pivot_y,
                base_rot: 0.0,
                base_alpha: alpha * opts.alpha,
                enter_dx: opts.enter_dx,
                enter_dy: opts.enter_dy,
                delay_frac: opts.delay,
                span_frac: opts.span,
                drift: opts.drift,
                drift_phase,
                grow: opts.grow,
            },
            group,
        });
    }

    pub fn add_poly(&mut self, poly: &[[f32; 2]], color: [f32; 4], alpha: f32, grad: bool, opts: NodeOpts) {
        self.add_poly_g(poly, color, alpha, grad, opts, None);
    }

    pub fn add_poly_g(
        &mut self,
        poly: &[[f32; 2]],
        color: [f32; 4],
        alpha: f32,
        grad: bool,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        let tris = triangulate_with_holes(poly, &[]);
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, grad, opts, group);
    }

    pub fn add_poly_holes(
        &mut self,
        outer: &[[f32; 2]],
        holes: &[Vec<[f32; 2]>],
        color: [f32; 4],
        alpha: f32,
        grad: bool,
        opts: NodeOpts,
    ) {
        let tris = triangulate_with_holes(outer, holes);
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, grad, opts, None);
    }

    pub fn add_stroke_poly(&mut self, poly: &[[f32; 2]], color: [f32; 4], width: f32, alpha: f32, opts: NodeOpts) {
        self.add_stroke_poly_g(poly, color, width, alpha, opts, None);
    }

    pub fn add_stroke_poly_g(
        &mut self,
        poly: &[[f32; 2]],
        color: [f32; 4],
        width: f32,
        alpha: f32,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        let mut tris = Vec::new();
        append_polyline_triangles(&mut tris, poly, true, width);
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, false, opts, group);
    }

    pub fn add_polyline(&mut self, pts: &[[f32; 2]], color: [f32; 4], width: f32, alpha: f32, opts: NodeOpts) {
        self.add_polyline_g(pts, color, width, alpha, opts, None);
    }

    pub fn add_polyline_g(
        &mut self,
        pts: &[[f32; 2]],
        color: [f32; 4],
        width: f32,
        alpha: f32,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        let mut tris = Vec::new();
        append_polyline_triangles(&mut tris, pts, false, width);
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, false, opts, group);
    }

    pub fn add_segments(&mut self, segs: &[Segment2D], color: [f32; 4], width: f32, alpha: f32, opts: NodeOpts) {
        self.add_segments_g(segs, color, width, alpha, opts, None);
    }

    pub fn add_segments_g(
        &mut self,
        segs: &[Segment2D],
        color: [f32; 4],
        width: f32,
        alpha: f32,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        let mut tris = Vec::new();
        append_segment_triangles(&mut tris, segs, width);
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, false, opts, group);
    }

    /// `R`: hatched polygon clipped inside `poly` with pivot at poly bounding-box center (`Te`).
    pub fn add_hatch(&mut self, poly: &[[f32; 2]], hatch: HatchSpec, color: [f32; 4], alpha: f32, opts: NodeOpts) {
        self.add_hatch_g(poly, hatch, color, alpha, opts, None);
    }

    pub fn add_hatch_g(
        &mut self,
        poly: &[[f32; 2]],
        hatch: HatchSpec,
        color: [f32; 4],
        alpha: f32,
        opts: NodeOpts,
        group: Option<(f32, f32, f32)>,
    ) {
        if poly.len() < 3 {
            return;
        }
        let segs = hatch_polygon_segments(poly, hatch);
        if segs.is_empty() {
            return;
        }
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for &[x, y] in poly {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let mut tris = Vec::new();
        append_segment_triangles(&mut tris, &segs, hatch.width);
        self.push_raw_tris(tris, cx, cy, color, alpha, false, opts, group);
    }

    pub fn add_circles(&mut self, circles: &[Circle2D], color: [f32; 4], alpha: f32, grad: bool, opts: NodeOpts) {
        if circles.is_empty() {
            return;
        }
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut tris = Vec::new();
        for c in circles {
            let r = c.radius.max(0.5);
            min_x = min_x.min(c.x - r);
            max_x = max_x.max(c.x + r);
            min_y = min_y.min(c.y - r);
            max_y = max_y.max(c.y + r);
            let poly = circle_poly(c.x, c.y, r, 24);
            for k in 1..(poly.len() - 1) {
                tris.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
            }
        }
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.push_raw_tris(tris, cx, cy, color, alpha, grad, opts, None);
    }

    pub fn add_stroke_circles(&mut self, circles: &[Circle2D], color: [f32; 4], width: f32, alpha: f32, opts: NodeOpts) {
        if circles.is_empty() {
            return;
        }
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut tris = Vec::new();
        for c in circles {
            let r = c.radius.max(0.5);
            min_x = min_x.min(c.x - r);
            max_x = max_x.max(c.x + r);
            min_y = min_y.min(c.y - r);
            max_y = max_y.max(c.y + r);
            let poly = circle_poly(c.x, c.y, r, 28);
            append_polyline_triangles(&mut tris, &poly, true, width);
        }
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.push_raw_tris(tris, cx, cy, color, alpha, false, opts, None);
    }

    /// `Fe`: concentric nested diamonds
    pub fn add_nested_diamonds(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        count: usize,
        color: [f32; 4],
        alpha: f32,
        opts: NodeOpts,
    ) {
        let mut tris = Vec::new();
        for i in 0..count.max(1) {
            let k = 1.0 - i as f32 * 0.22;
            let w = if i % 2 == 0 { 3.5 } else { 1.4 };
            let d = diamond_poly(cx, cy, rx * k, ry * k);
            append_polyline_triangles(&mut tris, &d, true, w);
        }
        self.push_raw_tris(tris, cx, cy, color, alpha, false, opts, None);
    }

    /// `Ie`: series of X-crosses
    pub fn add_cross_marks(&mut self, marks: &[Mark2D], color: [f32; 4], width: f32, alpha: f32, opts: NodeOpts) {
        if marks.is_empty() {
            return;
        }
        let mut segs = Vec::with_capacity(marks.len() * 2);
        for m in marks {
            let a = m.rotation + FRAC_PI_4;
            let (sn, cs) = a.sin_cos();
            let dx = cs * m.size;
            let dy = sn * m.size;
            segs.push(Segment2D {
                x1: m.x - dx,
                y1: m.y - dy,
                x2: m.x + dx,
                y2: m.y + dy,
            });
            segs.push(Segment2D {
                x1: m.x - dy,
                y1: m.y + dx,
                x2: m.x + dy,
                y2: m.y - dx,
            });
        }
        self.add_segments(&segs, color, width, alpha, opts);
    }

    /// `H`: series of square blocks
    pub fn add_square_marks(&mut self, marks: &[Mark2D], color: [f32; 4], alpha: f32, opts: NodeOpts) {
        if marks.is_empty() {
            return;
        }
        let mut tris = Vec::with_capacity(marks.len() * 6);
        for m in marks {
            let hs = m.size * 0.5;
            let r = rect_poly(m.x - hs, m.y - hs, m.size, m.size);
            tris.extend_from_slice(&[r[0], r[1], r[2], r[0], r[2], r[3]]);
        }
        self.push_raw_tris(tris, 0.0, 0.0, color, alpha, false, opts, None);
    }

    // --- Shared JS composition helpers (`U`, `Le`, `G`, `K`, `J`, `Y`, `bt`, `X`, `Z`, `xt`, `wt`, `W`, `ht`) ---

    pub fn full_bleed_rect(&self) -> Vec<[f32; 2]> {
        rect_poly(-self.bleed, -self.bleed, self.width + self.bleed * 2.0, self.height + self.bleed * 2.0)
    }

    pub fn fill_backdrop(&mut self, color: [f32; 4], alpha: f32) {
        self.add_poly(&self.full_bleed_rect(), color, alpha, true, NodeOpts::new().span(0.5));
    }

    pub fn fill_backdrop_with_holes(&mut self, color: [f32; 4], holes: &[Vec<[f32; 2]>], alpha: f32) {
        self.add_poly_holes(
            &self.full_bleed_rect(),
            holes,
            color,
            alpha,
            true,
            NodeOpts::new().span(0.5),
        );
    }

    pub fn stroke_edge_ink(&mut self, poly: &[[f32; 2]], width: f32, alpha: f32, delay: f32) {
        self.add_stroke_poly(poly, self.palette.ink, width, alpha, NodeOpts::new().delay(delay).span(0.5));
    }

    pub fn add_monolith_block(&mut self, poly: &[[f32; 2]], color: [f32; 4], delay: f32, dx: f32, dy: f32, edge: bool, edge_w: f32) {
        self.add_poly(
            poly,
            color,
            0.95,
            true,
            NodeOpts::new().delay(delay).span(0.6).enter_dx(dx).enter_dy(dy),
        );
        if edge {
            self.add_stroke_poly(
                poly,
                self.palette.ink,
                edge_w,
                0.8,
                NodeOpts::new()
                    .delay(delay + 0.06)
                    .span(0.5)
                    .enter_dx(dx * 0.6)
                    .enter_dy(dy * 0.6),
            );
        }
    }

    pub fn add_monolith_hatch(&mut self, poly: &[[f32; 2]], salt: u32, color: [f32; 4], alpha: f32) {
        self.add_hatch(
            poly,
            hatch_spec(self.seed, salt, 0.7),
            color,
            alpha,
            NodeOpts::new().delay(0.16).span(0.65).grow(true),
        );
    }

    pub fn add_monolith_wires(&mut self, count: usize, salt: u32) {
        let segs: Vec<Segment2D> = (0..count.max(1))
            .map(|i| {
                let y = self.height
                    * (0.16 + ((i as f32 * 0.31 + (self.seed % 7) as f32 * 0.04) % 0.7));
                let dy = self.height * if i % 2 == 0 { 0.22 } else { -0.16 };
                Segment2D {
                    x1: -self.bleed,
                    y1: y - dy,
                    x2: self.width + self.bleed,
                    y2: y + dy,
                }
            })
            .collect();
        self.add_segments(
            &segs,
            self.palette.paper,
            1.0,
            0.45,
            NodeOpts::new()
                .delay(0.2 + (salt % 3) as f32 * 0.02)
                .span(0.7)
                .enter_dx(self.width * 0.2),
        );
    }

    pub fn add_monolith_corners(&mut self) {
        let pad = self.width.min(self.height) * 0.06;
        let arm = self.width.min(self.height) * 0.05;
        for (idx, (sx, sy)) in [(1.0_f32, 1.0_f32), (-1.0, -1.0)].into_iter().enumerate() {
            let x = if sx > 0.0 { pad } else { self.width - pad };
            let y = if sy > 0.0 { pad } else { self.height - pad };
            self.add_segments(
                &[
                    Segment2D { x1: x, y1: y, x2: x + sx * arm, y2: y },
                    Segment2D { x1: x, y1: y, x2: x, y2: y + sy * arm },
                ],
                self.palette.paper,
                1.6,
                0.6,
                NodeOpts::new().delay(0.26 + idx as f32 * 0.04).span(0.5),
            );
        }
    }

    pub fn add_monolith_spiral(&mut self, cx: f32, cy: f32, r: f32) {
        let pts = spiral_pts(self.decor.scribble_seed, 199, 0.0, 0.0, r, 1.0);
        let group = Some((0.0, cx, cy));
        self.add_polyline_g(
            &pts,
            self.palette.paper,
            1.2,
            0.4,
            NodeOpts::new().delay(0.3).span(0.6).drift(true),
            group,
        );
    }

    pub fn channel_angle(&self) -> f32 {
        let sign = if self.flow_angle.sin() >= 0.0 { 1.0 } else { -1.0 };
        let base = sign * std::f32::consts::FRAC_PI_2;
        base + (self.flow_angle - base) * 0.5
    }

    pub fn channel_point(&self, along: f32, across: f32) -> [f32; 2] {
        let ang = self.channel_angle();
        let perp = ang + std::f32::consts::FRAC_PI_2;
        let dir = if perp.cos() >= 0.0 { 1.0 } else { -1.0 };
        let nx = perp.cos() * dir;
        let ny = perp.sin() * dir;
        let cx = self.width * 0.5 + nx * across;
        let cy = self.height * 0.5 + ny * across;
        [cx + ang.cos() * along, cy + ang.sin() * along]
    }

    pub fn channel_band(&self, across: f32, thickness: f32) -> Vec<[f32; 2]> {
        let p = self.channel_point(0.0, across);
        let span = self.width.hypot(self.height) * 1.6;
        rotated_rect_poly(p[0], p[1], span, thickness, self.channel_angle())
    }

    pub fn add_channel_rails(&mut self, across: f32, half_gap: f32, alpha: f32) {
        let ang = self.channel_angle();
        let half_len = self.width.hypot(self.height) * 0.8;
        for (idx, sign) in [-1.0_f32, 1.0].into_iter().enumerate() {
            let p0 = self.channel_point(-half_len, across + sign * half_gap);
            let p1 = self.channel_point(half_len, across + sign * half_gap);
            self.add_segments(
                &[Segment2D { x1: p0[0], y1: p0[1], x2: p1[0], y2: p1[1] }],
                self.palette.tone4,
                1.4,
                alpha,
                NodeOpts::new()
                    .delay(0.18 + idx as f32 * 0.03)
                    .span(0.5)
                    .enter_dx(ang.cos() * self.width * 0.08)
                    .enter_dy(ang.sin() * self.height * 0.08),
            );
        }
    }
}

#[inline]
fn mix_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

fn build_shared_decor(b: &mut SceneBuilder<'_>) {
    let lines = angled_lines(b.seed, 31, b.width, b.height, b.decor.cross_count);
    if !lines.is_empty() {
        b.add_segments(
            &lines,
            b.palette.tone4,
            1.3,
            0.6,
            NodeOpts::new().delay(0.14).span(0.6).enter_dx(b.width * 0.25),
        );
    }
    if !b.show_decor {
        return;
    }
    let ox = if seeded_f32(b.seed, 61, 7) > 0.5 { b.width * 0.14 } else { b.width * 0.86 };
    let oy = if seeded_f32(b.seed, 63, 7) > 0.5 { b.height * 0.18 } else { b.height * 0.82 };
    match b.decor.motif {
        MotifKind::Diamonds => {
            b.add_nested_diamonds(ox, oy, 34.0, 34.0, 3, b.palette.tone4, 0.8, NodeOpts::new().delay(0.34).drift(true));
        }
        MotifKind::HatchTwin => {
            let mut h = hatch_spec(b.seed, 67, 1.0);
            h.angle = b.decor.hatch_angle;
            for idx in 0..2 {
                let r = rect_poly(ox - 34.0 + idx as f32 * 46.0, oy - 26.0, 38.0, 38.0);
                let hh = if idx == 0 {
                    h
                } else {
                    HatchSpec { spacing: h.spacing * 0.55, ..h }
                };
                b.add_hatch(&r, hh, b.palette.tone4, 0.75, NodeOpts::new().delay(0.34 + idx as f32 * 0.05).grow(true));
                b.add_stroke_poly(&r, b.palette.tone4, 1.2, 0.6, NodeOpts::new().delay(0.38 + idx as f32 * 0.05));
            }
        }
        MotifKind::BandCross => {
            let marks = line_marks(b.seed, 71, ox - b.width * 0.1, oy, 5, b.width * 0.05, 8.0, b.decor.hatch_angle * 0.4);
            b.add_cross_marks(&marks, b.palette.tone4, 2.0, 0.8, NodeOpts::new().delay(0.34).span(0.5));
        }
        MotifKind::PosterDiamond => {
            let dx = if ox < b.width * 0.5 { -b.width * 0.04 } else { b.width * 1.04 };
            let dir = if ox < b.width * 0.5 { -1.0 } else { 1.0 };
            b.add_poly(
                &diamond_poly(dx, oy, b.width * 0.14, b.height * 0.2),
                b.palette.tone3,
                0.85,
                false,
                NodeOpts::new().delay(0.32).span(0.55).enter_dx(dir * b.width * 0.1),
            );
        }
        MotifKind::Doodle => {
            let pts = spiral_pts(b.decor.scribble_seed, 73, ox, oy, b.width.min(b.height) * 0.08, 3.0);
            b.add_polyline(&pts, b.palette.tone4, 1.5, 0.72, NodeOpts::new().delay(0.34).span(0.6));
        }
    }
}

pub fn build_shot_blocks(
    shot: &Shot,
    width: f32,
    height: f32,
    seed: u32,
    show_decor: bool,
    palette: &TemperaPalette,
) -> Vec<BlockNode> {
    let mut b = SceneBuilder::new(width, height, seed, shot.flow_angle, show_decor, palette, &shot.decor);
    let handled = super::scenes_a::emit_shot_a(&mut b, shot.kind)
        || super::scenes_b::emit_shot_b(&mut b, shot.kind)
        || super::scenes_c::emit_shot_c(&mut b, shot.kind);
    debug_assert!(handled, "Unhandled Tempera shot kind: {:?}", shot.kind);
    if shot.kind.spec().shared_decor {
        build_shared_decor(&mut b);
    }
    b.nodes
}

/// Evaluate exact per-node animation state matching `Mt.updateTime` in `createTemperaPixiRuntime.js`.
#[inline]
pub fn eval_block_pose(
    anim: &BlockAnim,
    time: f32,
    start: f32,
    end: f32,
    lyric_end: f32,
    flow_angle: f32,
    bleed_step: f32,
) -> (f32, f32, f32, f32, f32, f32) {
    let dur = (end - start).max(0.2);
    let lyric_dur = (lyric_end - start).max(0.2);
    let settle_base = lyric_dur.max(0.5);
    let delay = (lyric_dur * anim.delay_frac).clamp(0.0, 1.4);
    let span = (lyric_dur * anim.span_frac).clamp(0.7, 2.6);
    let compress = (settle_base / (delay + span)).min(1.0);
    let d_eff = delay * compress;
    let s_eff = (span * compress).max(0.05);

    let c = ease_out_m(clamp01((time - start - d_eff) / s_eff));
    let alpha = anim.base_alpha * c;
    let p = clamp01((time - start) / dur);
    let g = ease_in_out_h(p) * bleed_step * 0.35;
    let d = (1.0 - c) * bleed_step - g;

    let x = anim.base_x + anim.enter_dx * (1.0 - c) - flow_angle.cos() * d;
    let y = anim.base_y + anim.enter_dy * (1.0 - c) - flow_angle.sin() * d;

    let drift_scale = if anim.drift {
        1.0 + (time * 0.5 + anim.drift_phase).sin() * 0.02
    } else {
        1.0
    };
    let sx = if anim.grow { c.max(1e-4) * drift_scale } else { drift_scale };
    let sy = drift_scale;
    let rot = anim.base_rot
        + if anim.drift {
            (time * 0.33 + anim.drift_phase).sin() * 0.012
        } else {
            0.0
        };
    (alpha, x, y, sx, sy, rot)
}
