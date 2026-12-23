//! Tempera geometric scenes part B (`He`, `Ye`, `st`, `mt`, `gt` — 44 shots).

use std::f32::consts::{PI, TAU};

use super::geom::{
    Circle2D, Mark2D, Segment2D, annular_sector_poly, circle_poly, dot_grid_marks, ellipse_poly,
    hatch_spec, heart_poly, lobed_ellipse_poly, rect_poly, ribbon_poly, rotate_poly,
    rotated_rect_poly, rounded_rect_poly, scallop_poly, scatter_circles, spiral_pts, star_poly,
    wave_pts,
};
use super::hash::seeded_f32;
use super::program::ShotKind;
use super::scenes::{NodeOpts, SceneBuilder};

fn emit_cinema_aspect(b: &mut SceneBuilder<'_>, aspect: f32, ratio_base: f32, inner_alpha: f32) {
    let ratio = ratio_base + (seeded_f32(b.seed, 157, 163) - 0.5) * 0.06;
    let w_lim = b.width * ratio;
    let h_lim = b.height * ratio;
    let win_w = w_lim.min(h_lim * aspect);
    let win_h = win_w / aspect;
    let wx = (b.width - win_w) * 0.5;
    let wy = (b.height - win_h) * 0.5;
    let inner = rect_poly(wx, wy, win_w, win_h);
    let p = b.palette;
    b.add_poly(&inner, p.tone1, inner_alpha, true, NodeOpts::new().span(0.55));
    b.add_hatch(&inner, hatch_spec(b.seed, 149, 1.5), p.tone4, 0.2, NodeOpts::new().delay(0.1).span(0.6).grow(true));

    let a = b.bleed;
    let frames = [
        (rect_poly(-a, -a, b.width + a * 2.0, wy + a), 0.0, -b.height * 0.2),
        (rect_poly(-a, wy + win_h, b.width + a * 2.0, b.height - wy - win_h + a), 0.0, b.height * 0.2),
        (rect_poly(-a, wy, wx + a, win_h), -b.width * 0.2, 0.0),
        (rect_poly(wx + win_w, wy, b.width - wx - win_w + a, win_h), b.width * 0.2, 0.0),
    ];
    for (idx, (poly, dx, dy)) in frames.into_iter().enumerate() {
        b.add_poly(&poly, p.tone4, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.04).span(0.5).enter_dx(dx).enter_dy(dy));
    }
    b.add_stroke_poly(&inner, p.ink, 1.6, 0.5, NodeOpts::new().delay(0.2).span(0.5));
    if b.show_decor {
        b.add_segments(
            &[
                Segment2D { x1: wx, y1: wy - b.height * 0.05, x2: wx, y2: wy - b.height * 0.02 },
                Segment2D { x1: wx + win_w, y1: wy + win_h + b.height * 0.02, x2: wx + win_w, y2: wy + win_h + b.height * 0.05 },
            ],
            p.paper,
            2.0,
            0.6,
            NodeOpts::new().delay(0.26).span(0.5),
        );
    }
}

pub fn emit_shot_b(b: &mut SceneBuilder<'_>, kind: ShotKind) -> bool {
    let t = b.width;
    let n = b.height;
    let a = b.bleed;
    let m = t.min(n);
    let p = b.palette;

    match kind {
        ShotKind::QuietLine => {
            let lw = t * 0.7;
            let x0 = (t - lw) * 0.5;
            for (idx, yf) in [0.38_f32, 0.5, 0.62].into_iter().enumerate() {
                let dir = if idx % 2 == 0 { -1.0 } else { 1.0 };
                b.add_poly(&rect_poly(x0, n * yf, lw, 1.0), p.line, 1.0, true, NodeOpts::new().delay(idx as f32 * 0.08).span(0.6).enter_dx(dir * t * 0.2));
            }
            if b.show_decor {
                let sp = spiral_pts(b.decor.scribble_seed, 47, t * 0.2, n * 0.26, m * 0.09, 2.0);
                b.add_polyline(&sp, p.tone4, 1.6, 0.7, NodeOpts::new().delay(0.24).span(0.6));
                let sx = t * 0.82;
                let sy = n * 0.74;
                let segs: Vec<Segment2D> = (0..6)
                    .map(|k| {
                        let skew = (seeded_f32(b.decor.scribble_seed, k, 59) - 0.5) * 34.0;
                        Segment2D {
                            x1: sx + k as f32 * 7.0,
                            y1: sy,
                            x2: sx + k as f32 * 7.0 + skew,
                            y2: sy - 24.0 - k as f32 * 3.0,
                        }
                    })
                    .collect();
                b.add_segments(&segs, p.tone4, 1.4, 0.7, NodeOpts::new().delay(0.3).span(0.55));
            }
        }
        ShotKind::StarfieldDots => {
            let step = (t * n / 900.0).sqrt().max(24.0);
            let grid = dot_grid_marks(t + a, n + a, step, 2.6);
            let lower: Vec<Mark2D> = grid.iter().copied().filter(|d| d.y > n * 0.45).collect();
            let upper: Vec<Mark2D> = grid.iter().copied().filter(|d| d.y <= n * 0.45 && (d.x + d.y) % 3.0 < 1.0).collect();
            b.add_square_marks(&lower, p.tone4, 0.45, NodeOpts::new().span(0.6).enter_dy(n * 0.2));
            b.add_square_marks(&upper, p.tone4, 0.25, NodeOpts::new().delay(0.08).span(0.6).enter_dy(-n * 0.15));
            if b.show_decor {
                b.add_segments(&[Segment2D { x1: -a, y1: n * 0.45, x2: t + a, y2: n * 0.45 }], p.tone4, 1.2, 0.5, NodeOpts::new().delay(0.2).span(0.5).enter_dx(t * 0.2));
            }
        }
        ShotKind::RippleLines => {
            for idx in 0..7 {
                let y = n * (0.16 + idx as f32 * 0.11);
                let amp = n * (0.006 + idx as f32 * 0.004);
                let w = wave_pts(b.seed, 89 + idx as u32, -a, t + a, y, amp, 26);
                let dir = if idx % 2 == 0 { -1.0 } else { 1.0 };
                b.add_polyline(&w, p.tone4, if idx % 3 == 0 { 2.0 } else { 1.1 }, 0.55, NodeOpts::new().delay(idx as f32 * 0.045).span(0.6).enter_dx(dir * t * 0.15));
            }
        }
        ShotKind::HairGrid => {
            let v: Vec<Segment2D> = (0..7).map(|r| Segment2D { x1: (t / 6.0) * r as f32, y1: -a, x2: (t / 6.0) * r as f32, y2: n + a }).collect();
            let h: Vec<Segment2D> = (0..5).map(|r| Segment2D { x1: -a, y1: (n / 4.0) * r as f32, x2: t + a, y2: (n / 4.0) * r as f32 }).collect();
            b.add_segments(&v, p.line, 1.0, 0.8, NodeOpts::new().span(0.6).enter_dy(-n * 0.1));
            b.add_segments(&h, p.line, 1.0, 0.8, NodeOpts::new().delay(0.08).span(0.6).enter_dx(t * 0.1));
        }
        ShotKind::MarginRule => {
            let left = seeded_f32(b.seed, 121, 127) > 0.5;
            let x = if left { t * 0.12 } else { t * 0.88 };
            b.add_poly(&rect_poly(x - 3.0, -a, 6.0, n + a * 2.0), p.tone4, 0.9, true, NodeOpts::new().span(0.6).enter_dy(n * 0.15));
            if b.show_decor {
                let marks: Vec<Mark2D> = (0..3)
                    .map(|idx| Mark2D { x: x + if left { 22.0 } else { -22.0 }, y: n * (0.32 + idx as f32 * 0.18), size: 7.0, rotation: 0.0 })
                    .collect();
                b.add_square_marks(&marks, p.tone4, 0.8, NodeOpts::new().delay(0.22).drift(true));
            }
        }
        ShotKind::DotDrift => {
            let step = (t * n / 1200.0).sqrt().max(22.0);
            let grid = dot_grid_marks(t + a, n + a, step, 2.4);
            let diag = t + n;
            let c1: Vec<Mark2D> = grid.iter().copied().filter(|d| d.x + d.y > diag * 0.5).collect();
            let c2: Vec<Mark2D> = grid.iter().copied().filter(|d| d.x + d.y <= diag * 0.5 && (d.x + d.y) % 2.0 < 1.0).collect();
            b.add_square_marks(&c1, p.tone4, 0.5, NodeOpts::new().span(0.6).enter_dx(t * 0.12));
            b.add_square_marks(&c2, p.tone4, 0.24, NodeOpts::new().delay(0.08).span(0.6).enter_dx(-t * 0.12));
        }
        ShotKind::ArcSweep => {
            let cx = t * if seeded_f32(b.seed, 131, 137) > 0.5 { 1.15 } else { -0.15 };
            let cy = n * 1.05;
            let rad = t.hypot(n) * 0.42;
            for idx in 0..5 {
                let ring = circle_poly(cx, cy, rad + idx as f32 * rad * 0.22, 72);
                b.add_stroke_poly(&ring, p.tone4, if idx % 2 == 0 { 1.8 } else { 1.0 }, 0.55, NodeOpts::new().delay(idx as f32 * 0.05).span(0.6).enter_dy(n * 0.08));
            }
        }
        ShotKind::BlankPage => {
            b.add_segments(&[Segment2D { x1: t * 0.18, y1: n * 0.7, x2: t * 0.36, y2: n * 0.7 }], p.line, 1.4, 0.8, NodeOpts::new().span(0.6).enter_dx(-t * 0.12));
            if b.show_decor {
                let sp = spiral_pts(b.decor.scribble_seed, 139, t * 0.82, n * 0.26, m * 0.06, 2.0);
                b.add_polyline(&sp, p.tone4, 1.4, 0.6, NodeOpts::new().delay(0.28).span(0.6));
            }
        }
        ShotKind::CinemaScope => emit_cinema_aspect(b, 2.39, 0.88, 0.35),
        ShotKind::CinemaWide => emit_cinema_aspect(b, 1.85, 0.84, 0.35),
        ShotKind::CinemaAcademy => emit_cinema_aspect(b, 1.33, 0.78, 0.35),
        ShotKind::CinemaSquare => emit_cinema_aspect(b, 1.0, 0.72, 0.35),
        ShotKind::CinemaPortrait => emit_cinema_aspect(b, 0.75, 0.72, 0.35),
        ShotKind::CinemaTall => emit_cinema_aspect(b, 0.5625, 0.72, 0.35),
        ShotKind::CinemaTwin => {
            let py = n * 0.16;
            let gap = t * 0.04;
            let s = (t * 0.08, py, t * 0.5, n - py * 2.0);
            let c = (s.0 + s.2 + gap, py + n * 0.1, t * 0.28, n - py * 2.0 - n * 0.2);
            b.fill_backdrop(p.tone4, 0.96);
            for (idx, r) in [s, c].into_iter().enumerate() {
                let poly = rect_poly(r.0, r.1, r.2, r.3);
                b.add_poly(&poly, p.tone1, if idx == 0 { 0.4 } else { 0.85 }, true, NodeOpts::new().delay(idx as f32 * 0.08).span(0.55).enter_dx((if idx == 0 { -1.0 } else { 1.0 }) * t * 0.14));
                b.stroke_edge_ink(&poly, 1.6, 0.5, 0.16 + idx as f32 * 0.05);
            }
            if b.show_decor {
                b.add_hatch(&rect_poly(c.0, c.1, c.2, c.3), hatch_spec(b.seed, 151, 1.0), p.tone4, 0.35, NodeOpts::new().delay(0.24).span(0.6).grow(true));
            }
        }
        ShotKind::BubbleDrift => {
            b.fill_backdrop(p.tone1, 0.92);
            let big = scatter_circles(b.seed, 11, t, n, 8, m * 0.115);
            let small = scatter_circles(b.seed, 17, t, n, 13, m * 0.042);
            b.add_circles(&big, p.tone3, 0.88, true, NodeOpts::new().delay(0.05).span(0.6).enter_dy(n * 0.16).drift(true));
            b.add_stroke_circles(&big, p.ink, 2.0, 0.55, NodeOpts::new().delay(0.12).span(0.55).enter_dy(n * 0.12));
            b.add_circles(&small, p.tone4, 0.7, false, NodeOpts::new().delay(0.18).span(0.6).enter_dy(n * 0.22).drift(true));
            if b.show_decor && big.len() >= 2 {
                let glints: Vec<Circle2D> = big[..2].iter().map(|c| Circle2D { x: c.x - c.radius * 0.36, y: c.y - c.radius * 0.36, radius: c.radius * 0.16 }).collect();
                b.add_circles(&glints, p.paper, 0.85, false, NodeOpts::new().delay(0.28).drift(true));
            }
        }
        ShotKind::CloudWindow => {
            let cx = t * 0.5;
            let cy = n * 0.52;
            let rx = t * 0.3;
            let ry = n * 0.3;
            b.fill_backdrop(p.tone3, 0.92);
            let cloud = lobed_ellipse_poly(cx, cy, rx, ry, 9, 0.1, 96);
            b.add_poly(&lobed_ellipse_poly(cx, cy + n * 0.025, rx * 1.05, ry * 1.05, 9, 0.1, 96), p.tone4, 0.5, false, NodeOpts::new().delay(0.04).span(0.6));
            b.add_poly(&cloud, p.paper, 0.96, true, NodeOpts::new().delay(0.08).span(0.55));
            b.stroke_edge_ink(&cloud, 2.4, 0.85, 0.12);
            if b.show_decor {
                b.add_circles(
                    &[
                        Circle2D { x: cx - rx * 1.16, y: cy + ry * 0.66, radius: m * 0.035 },
                        Circle2D { x: cx - rx * 1.32, y: cy + ry * 0.9, radius: m * 0.02 },
                    ],
                    p.paper,
                    0.92,
                    true,
                    NodeOpts::new().delay(0.22).drift(true),
                );
            }
        }
        ShotKind::HeartBurst => {
            let dir = if seeded_f32(b.seed, 3, 83) > 0.5 { 1.0 } else { -1.0 };
            let cx = t * 0.5;
            let cy = n * 0.52;
            let rx = t * 0.32;
            let ry = n * 0.4;
            b.fill_backdrop(p.tone4, 0.94);
            let main_h = rotate_poly(&heart_poly(cx, cy, rx, ry, 64), cx, cy, dir * 0.06);
            let sh_h = rotate_poly(&heart_poly(cx + dir * t * 0.022, cy + n * 0.025, rx, ry, 64), cx, cy, dir * 0.06);
            b.add_poly(&sh_h, p.tone2, 0.6, false, NodeOpts::new().delay(0.04).span(0.6));
            b.add_poly(&main_h, p.paper, 0.95, true, NodeOpts::new().delay(0.08).span(0.55).enter_dy(n * 0.1));
            b.add_stroke_poly(&main_h, p.ink, 3.0, 0.9, NodeOpts::new().delay(0.14).span(0.5).enter_dy(n * 0.08));
            for (idx, sc) in [0.4_f32, 0.24].into_iter().enumerate() {
                let gx = if dir > 0.0 { t * (0.88 + idx as f32 * 0.08) } else { t * (0.12 - idx as f32 * 0.08) };
                let gy = n * (0.24 + idx as f32 * 0.42);
                let grp = Some((0.0, gx, gy));
                let sm = rotate_poly(&heart_poly(0.0, 0.0, rx * sc, ry * sc, 40), 0.0, 0.0, -dir * 0.22);
                b.add_poly_g(&sm, p.tone2, 0.9, true, NodeOpts::new().delay(0.2 + idx as f32 * 0.06).span(0.5).enter_dx(dir * t * 0.12).drift(true), grp);
            }
        }
        ShotKind::SparkleField => {
            b.fill_backdrop(p.tone1, 0.88);
            let pts = scatter_circles(b.seed, 23, t, n, 9, m * 0.07);
            for (idx, c) in pts.iter().take(5).enumerate() {
                let star = star_poly(0.0, 0.0, c.radius, c.radius * 0.16, 4, seeded_f32(b.seed, idx as i32, 29) * 0.9);
                b.add_poly_g(&star, p.tone4, 0.9, true, NodeOpts::new().delay(0.06 + idx as f32 * 0.05).span(0.5).drift(true), Some((0.0, c.x, c.y)));
            }
            let tiny: Vec<Circle2D> = pts.iter().skip(5).map(|c| Circle2D { radius: c.radius * 0.22, ..*c }).collect();
            b.add_circles(&tiny, p.tone4, 0.7, false, NodeOpts::new().delay(0.24).span(0.55).drift(true));
            b.add_segments(&[Segment2D { x1: t * 0.08, y1: n * 0.74, x2: t * 0.92, y2: n * 0.72 }], p.tone4, 1.2, 0.5, NodeOpts::new().delay(0.3).span(0.5).enter_dx(-t * 0.12));
        }
        ShotKind::PetalArc => {
            let left = seeded_f32(b.seed, 5, 89) > 0.5;
            let cx = if left { -t * 0.1 } else { t * 1.1 };
            let cy = n * 0.12;
            let rx = t * 0.26;
            let ry = n * 0.085;
            b.fill_backdrop(p.tone2, 0.92);
            for i in 0..5 {
                let petal = rotate_poly(
                    &ellipse_poly(cx + if left { rx } else { -rx }, cy, rx, ry, 28),
                    cx,
                    cy,
                    (if left { 1.0 } else { -1.0 }) * (0.18 + i as f32 * 0.3),
                );
                b.add_poly(&petal, if i % 2 == 0 { p.tone3 } else { p.tone1 }, 0.9, true, NodeOpts::new().delay(i as f32 * 0.05).span(0.55).enter_dy(-n * 0.1));
                b.stroke_edge_ink(&petal, 1.6, 0.5, 0.06 + i as f32 * 0.05);
            }
            let flower = lobed_ellipse_poly(0.0, 0.0, t * 0.11, t * 0.11, 6, 0.34, 64);
            b.add_poly_g(&flower, p.tone4, 0.9, true, NodeOpts::new().delay(0.28).span(0.5).drift(true), Some((0.0, cx, cy)));
            if b.show_decor {
                let dots: Vec<Circle2D> = (0..3)
                    .map(|k| Circle2D {
                        x: if left { t * (0.78 + k as f32 * 0.07) } else { t * (0.22 - k as f32 * 0.07) },
                        y: n * (0.7 + k as f32 * 0.1),
                        radius: n * (0.03 - k as f32 * 0.006),
                    })
                    .collect();
                b.add_circles(&dots, p.tone4, 0.75, true, NodeOpts::new().delay(0.32).span(0.5).drift(true));
            }
        }
        ShotKind::ScallopBand => {
            b.fill_backdrop(p.tone1, 0.9);
            let top = scallop_poly(-a, t + a, -a, n * 0.28, 9, 10);
            let bot = scallop_poly(-a, t + a, n + a, n * 0.72, 9, 10);
            b.add_poly(&top, p.tone3, 0.92, true, NodeOpts::new().delay(0.04).span(0.55).enter_dy(-n * 0.18));
            b.add_poly(&bot, p.tone4, 0.92, true, NodeOpts::new().delay(0.1).span(0.55).enter_dy(n * 0.18));
            b.add_stroke_poly(&top, p.ink, 2.0, 0.75, NodeOpts::new().delay(0.14).span(0.5).enter_dy(-n * 0.12));
            b.add_stroke_poly(&bot, p.ink, 2.0, 0.75, NodeOpts::new().delay(0.18).span(0.5).enter_dy(n * 0.12));
            if b.show_decor {
                let step = (t + a * 2.0) / 9.0;
                let pearls: Vec<Circle2D> = (0..5).map(|k| Circle2D { x: -a + step * (k as f32 + 2.0), y: n * 0.28, radius: m * 0.018 }).collect();
                b.add_circles(&pearls, p.ink, 0.7, false, NodeOpts::new().delay(0.26).drift(true));
            }
        }
        ShotKind::RibbonLoop => {
            let amp = n * (0.06 + seeded_f32(b.seed, 7, 97) * 0.05) * if seeded_f32(b.seed, 9, 97) > 0.5 { 1.0 } else { -1.0 };
            b.fill_backdrop(p.tone2, 0.92);
            let main_r = ribbon_poly(-a, t + a, n * 0.5, n * 0.3, amp, 28);
            let back_r = ribbon_poly(-a, t + a, n * 0.68, n * 0.06, -amp, 28);
            b.add_poly(&back_r, p.tone4, 0.7, true, NodeOpts::new().delay(0.04).span(0.6).enter_dx(-t * 0.16));
            b.add_poly(&main_r, p.paper, 0.95, true, NodeOpts::new().delay(0.08).span(0.55).enter_dx(t * 0.18));
            b.add_stroke_poly(&main_r, p.ink, 2.6, 0.85, NodeOpts::new().delay(0.14).span(0.5).enter_dx(t * 0.14));

            let bx = t * if seeded_f32(b.seed, 11, 97) > 0.5 { 0.24 } else { 0.76 };
            let by = n * 0.5 + (((bx + a) / (t + a * 2.0)) * PI).sin() * amp;
            let grp = Some((0.0, bx, by));
            for (idx, s) in [-1.0_f32, 1.0].into_iter().enumerate() {
                let wing = rotate_poly(&ellipse_poly(s * t * 0.055, 0.0, t * 0.05, n * 0.07, 26), 0.0, 0.0, s * 0.3);
                b.add_poly_g(&wing, p.tone4, 0.92, true, NodeOpts::new().delay(0.2 + idx as f32 * 0.04).span(0.5).enter_dx(s * t * 0.06), grp);
                b.add_stroke_poly_g(&wing, p.ink, 2.0, 0.8, NodeOpts::new().delay(0.24 + idx as f32 * 0.04).span(0.5), grp);
            }
            let knot = rounded_rect_poly(-t * 0.018, -n * 0.035, t * 0.036, n * 0.07, n * 0.02, 6);
            b.add_poly_g(&knot, p.tone4, 0.95, true, NodeOpts::new().delay(0.28).span(0.5), grp);
            b.add_stroke_poly_g(&knot, p.ink, 2.0, 0.85, NodeOpts::new().delay(0.3).span(0.5), grp);
        }
        ShotKind::RoundPlate => {
            b.fill_backdrop(p.tone3, 0.92);
            let outer = rounded_rect_poly(t * 0.16, n * 0.24, t * 0.68, n * 0.52, m * 0.11, 6);
            let inner = rounded_rect_poly(t * 0.19, n * 0.29, t * 0.62, n * 0.42, m * 0.08, 6);
            b.add_poly(&outer, p.paper, 0.95, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(n * 0.06));
            b.add_hatch(&inner, hatch_spec(b.seed, 101, 1.3), p.tone2, 0.35, NodeOpts::new().delay(0.1).span(0.6).grow(true));
            b.stroke_edge_ink(&outer, 3.0, 0.9, 0.12);
            b.add_stroke_poly(&inner, p.tone4, 1.2, 0.55, NodeOpts::new().delay(0.16).span(0.5));
            if b.show_decor {
                let r = m * 0.016;
                b.add_circles(
                    &[
                        Circle2D { x: t * 0.22, y: n * 0.3, radius: r },
                        Circle2D { x: t * 0.78, y: n * 0.3, radius: r },
                        Circle2D { x: t * 0.22, y: n * 0.7, radius: r },
                        Circle2D { x: t * 0.78, y: n * 0.7, radius: r },
                    ],
                    p.ink,
                    0.75,
                    false,
                    NodeOpts::new().delay(0.22).span(0.5),
                );
            }
        }
        ShotKind::HaloBurst => {
            let cx = t * (0.44 + seeded_f32(b.seed, 13, 103) * 0.12);
            let cy = n * 0.5;
            let ray_len = t.hypot(n) * 0.7;
            b.fill_backdrop(p.tone1, 0.92);
            for k in (0..14).step_by(2) {
                let ang = (k as f32 / 14.0) * TAU + seeded_f32(b.seed, k, 107) * 0.09;
                let da = 0.11;
                let ray = vec![
                    [cx, cy],
                    [cx + (ang - da).cos() * ray_len, cy + (ang - da).sin() * ray_len],
                    [cx + (ang + da).cos() * ray_len, cy + (ang + da).sin() * ray_len],
                ];
                b.add_poly(&ray, p.tone3, 0.55, true, NodeOpts::new().delay(0.04 + k as f32 * 0.012).span(0.6));
            }
            b.add_poly(&circle_poly(cx, cy, m * 0.34, 48), p.paper, 0.94, true, NodeOpts::new().delay(0.14).span(0.55));
            for (idx, (rf, lw)) in [(0.34_f32, 3.0_f32), (0.44, 1.4)].into_iter().enumerate() {
                b.add_stroke_circles(&[Circle2D { x: cx, y: cy, radius: m * rf }], p.ink, lw, 0.75, NodeOpts::new().delay(0.2 + idx as f32 * 0.06).span(0.5).drift(true));
            }
        }
        ShotKind::IrisHole => {
            let cx = t * 0.68;
            let cy = n * 0.42;
            let rad = m * 0.3;
            let hole = circle_poly(cx, cy, rad, 56);
            b.fill_backdrop_with_holes(p.tone3, &[hole.clone()], 0.94);
            b.stroke_edge_ink(&hole, 3.0, 0.9, 0.08);
            b.add_poly(&rect_poly(-a, cy - m * 0.035, cx - rad * 0.7 + a, m * 0.07), p.tone4, 0.9, true, NodeOpts::new().delay(0.14).span(0.55).enter_dx(-t * 0.12));
            if b.show_decor {
                b.add_stroke_circles(&[Circle2D { x: cx, y: cy, radius: rad * 1.14 }], p.tone4, 1.4, 0.6, NodeOpts::new().delay(0.2).span(0.5).drift(true));
            }
        }
        ShotKind::SlotRail => {
            let y0 = n * 0.22;
            let slot = rect_poly(-a, y0, t + a * 2.0, n * 0.16);
            b.fill_backdrop_with_holes(p.tone4, &[slot.clone()], 0.94);
            b.stroke_edge_ink(&slot, 2.4, 0.8, 0.1);
            b.add_poly(&rect_poly(t * 0.66, y0 - n * 0.06, t * 0.12, n * 0.28), p.tone2, 0.95, true, NodeOpts::new().delay(0.16).span(0.55).enter_dy(-n * 0.1));
            b.add_segments(&[Segment2D { x1: -a, y1: y0 + n * 0.22, x2: t + a, y2: y0 + n * 0.22 }], p.tone2, 1.4, 0.55, NodeOpts::new().delay(0.22).span(0.5).enter_dx(t * 0.14));
        }
        ShotKind::PunchRow => {
            let rad = m * 0.028;
            let mut holes = Vec::with_capacity(18);
            for k in 0..9 {
                let cx = t * (0.08 + k as f32 * 0.105);
                holes.push(circle_poly(cx, n * 0.14, rad, 20));
                holes.push(circle_poly(cx, n * 0.86, rad, 20));
            }
            b.fill_backdrop_with_holes(p.tone3, &holes, 0.94);
            for (idx, yf) in [0.22_f32, 0.78].into_iter().enumerate() {
                b.add_segments(&[Segment2D { x1: 0.0, y1: n * yf, x2: t, y2: n * yf }], p.tone4, 1.6, 0.6, NodeOpts::new().delay(0.12 + idx as f32 * 0.04).span(0.5).enter_dx((if idx == 0 { 1.0 } else { -1.0 }) * t * 0.12));
            }
        }
        ShotKind::FilmGate => {
            let gate = rect_poly(t * 0.2, n * 0.1, t * 0.6, n * 0.52);
            let mut holes = vec![gate.clone()];
            for k in 0..4 {
                let y = n * (0.14 + k as f32 * 0.13);
                holes.push(rect_poly(t * 0.08, y, t * 0.05, n * 0.06));
                holes.push(rect_poly(t * 0.87, y, t * 0.05, n * 0.06));
            }
            b.fill_backdrop_with_holes(p.tone4, &holes, 0.94);
            b.stroke_edge_ink(&gate, 3.0, 0.9, 0.08);
            b.add_hatch(&rect_poly(t * 0.2, n * 0.68, t * 0.6, n * 0.1), hatch_spec(b.seed, 131, 1.2), p.tone2, 0.5, NodeOpts::new().delay(0.18).span(0.6).grow(true));
        }
        ShotKind::CrossVent => {
            let cx = t * 0.5;
            let cy = n * 0.38;
            let o = m * 0.3;
            let s = m * 0.1;
            let cross = vec![
                [cx - s, cy - o],
                [cx + s, cy - o],
                [cx + s, cy - s],
                [cx + o, cy - s],
                [cx + o, cy + s],
                [cx + s, cy + s],
                [cx + s, cy + o],
                [cx - s, cy + o],
                [cx - s, cy + s],
                [cx - o, cy + s],
                [cx - o, cy - s],
                [cx - s, cy - s],
            ];
            b.fill_backdrop_with_holes(p.tone3, &[cross.clone()], 0.94);
            b.stroke_edge_ink(&cross, 2.6, 0.85, 0.1);
            if b.show_decor {
                b.add_stroke_circles(&[Circle2D { x: cx, y: cy, radius: o * 1.24 }], p.tone4, 1.2, 0.5, NodeOpts::new().delay(0.2).span(0.5));
            }
        }
        ShotKind::LouvreSlats => {
            let mut holes = Vec::with_capacity(6);
            for k in 0..6 {
                let y = n * (0.08 + k as f32 * 0.1);
                let skew = n * 0.03;
                let h = n * (0.05 - k as f32 * 0.004);
                holes.push(vec![[-a, y], [t + a, y - skew], [t + a, y - skew + h], [-a, y + h]]);
            }
            b.fill_backdrop_with_holes(p.tone4, &holes, 0.94);
            b.add_poly(&rect_poly(t * 0.1, n * 0.72, t * 0.08, n * 0.2), p.tone2, 0.9, true, NodeOpts::new().delay(0.2).span(0.55).enter_dy(n * 0.1));
        }
        ShotKind::RingEye => {
            let cx = t * 0.5;
            let cy = n * 0.5;
            let r_in = m * 0.31;
            let r_out = m * 0.44;
            let pad = 0.03;
            let holes: Vec<Vec<[f32; 2]>> = (0..12)
                .map(|k| {
                    let a0 = (k as f32 / 12.0) * TAU + pad;
                    let a1 = ((k + 1) as f32 / 12.0) * TAU - pad;
                    annular_sector_poly(cx, cy, r_in, r_out, a0, a1, 8)
                })
                .collect();
            b.fill_backdrop_with_holes(p.tone3, &holes, 0.94);
            b.add_stroke_circles(
                &[Circle2D { x: cx, y: cy, radius: r_in }, Circle2D { x: cx, y: cy, radius: r_out }],
                p.ink,
                2.4,
                0.85,
                NodeOpts::new().delay(0.12).span(0.5),
            );
        }
        ShotKind::NotchStack => {
            let holes: Vec<Vec<[f32; 2]>> = (0..4)
                .map(|k| {
                    let side = m * (0.26 - k as f32 * 0.05);
                    rect_poly(t * (0.6 + k as f32 * 0.06), n * (0.1 + k as f32 * 0.19), side, side)
                })
                .collect();
            b.fill_backdrop_with_holes(p.tone4, &holes, 0.94);
            for (idx, h) in holes.iter().enumerate() {
                b.stroke_edge_ink(h, 2.0, 0.75, 0.1 + idx as f32 * 0.04);
            }
        }
        ShotKind::WedgeGap => {
            let apex = t * (0.4 + seeded_f32(b.seed, 3, 137) * 0.2);
            let tri = vec![[t * 0.1, -a], [t * 0.92, -a], [apex, n * 0.56]];
            b.fill_backdrop_with_holes(p.tone3, &[tri.clone()], 0.94);
            b.stroke_edge_ink(&tri, 3.0, 0.9, 0.08);
            b.add_segments(&[Segment2D { x1: apex, y1: n * 0.58, x2: apex, y2: n + a }], p.tone4, 1.6, 0.6, NodeOpts::new().delay(0.18).span(0.5).enter_dy(n * 0.12));
        }
        ShotKind::DotSieve => {
            let mut holes = Vec::new();
            for r in 0..6 {
                for s in 0..5 {
                    let chance = 1.0 - s as f32 / 4.5;
                    if seeded_f32(b.seed, r * 9 + s, 139) > chance {
                        continue;
                    }
                    let lx = t * (0.06 + s as f32 * 0.105) + if r % 2 == 0 { 0.0 } else { t * 0.05 };
                    holes.push(circle_poly(lx, n * (0.1 + r as f32 * 0.16), m * 0.045 * chance + m * 0.012, 18));
                }
            }
            b.fill_backdrop_with_holes(p.tone2, &holes, 0.92);
        }
        ShotKind::SightMark => {
            let cx = t * 0.5;
            let cy = n * 0.5;
            b.fill_backdrop(p.tone1, 0.92);
            b.add_segments(
                &[
                    Segment2D { x1: -a, y1: cy, x2: t + a, y2: cy },
                    Segment2D { x1: cx, y1: -a, x2: cx, y2: n + a },
                ],
                p.tone4,
                1.4,
                0.6,
                NodeOpts::new().delay(0.04).span(0.55).enter_dx(t * 0.1),
            );
            b.add_poly(&rect_poly(t * 0.24, n * 0.36, t * 0.52, n * 0.28), p.tone3, 0.94, true, NodeOpts::new().delay(0.1).span(0.55).enter_dy(n * 0.06));
            b.add_stroke_poly(&rect_poly(t * 0.2, n * 0.32, t * 0.6, n * 0.36), p.ink, 2.4, 0.85, NodeOpts::new().delay(0.16).span(0.5));
            if b.show_decor {
                for (idx, (xf, yf, sx, sy)) in [
                    (0.2_f32, 0.32_f32, 1.0_f32, 1.0_f32),
                    (0.8, 0.32, -1.0, 1.0),
                    (0.2, 0.68, 1.0, -1.0),
                    (0.8, 0.68, -1.0, -1.0),
                ]
                .into_iter()
                .enumerate()
                {
                    let lx = t * xf;
                    let ly = n * yf;
                    b.add_segments(
                        &[
                            Segment2D { x1: lx, y1: ly, x2: lx + sx * t * 0.04, y2: ly },
                            Segment2D { x1: lx, y1: ly, x2: lx, y2: ly + sy * n * 0.05 },
                        ],
                        p.ink,
                        3.0,
                        0.8,
                        NodeOpts::new().delay(0.2 + idx as f32 * 0.03).span(0.5),
                    );
                }
            }
        }
        ShotKind::DialScale => {
            let cx = t * 0.5;
            let cy = n * 0.5;
            b.fill_backdrop(p.tone2, 0.92);
            b.add_poly(&annular_sector_poly(cx, cy, m * 0.34, m * 0.44, 0.0, TAU - 0.006, 60), p.tone4, 0.92, true, NodeOpts::new().delay(0.05).span(0.6));
            let ticks: Vec<Segment2D> = (0..24)
                .map(|k| {
                    let ang = (k as f32 / 24.0) * TAU;
                    let r0 = m * if k % 6 == 0 { 0.46 } else { 0.475 };
                    Segment2D { x1: cx + ang.cos() * r0, y1: cy + ang.sin() * r0, x2: cx + ang.cos() * m * 0.5, y2: cy + ang.sin() * m * 0.5 }
                })
                .collect();
            b.add_segments(&ticks, p.ink, 1.6, 0.7, NodeOpts::new().delay(0.14).span(0.55));
            let hand_ang = (0.4 + seeded_f32(b.seed, 5, 149) * 0.5) * TAU;
            let hand = rotated_rect_poly(cx + hand_ang.cos() * m * 0.2, cy + hand_ang.sin() * m * 0.2, m * 0.4, m * 0.035, hand_ang);
            b.add_poly(&hand, p.ink, 0.9, false, NodeOpts::new().delay(0.2).span(0.5));
        }
        ShotKind::ChevronRun => {
            b.fill_backdrop(p.tone1, 0.92);
            for idx in 0..5 {
                let y = n * (0.02 + idx as f32 * 0.24);
                let dip = n * 0.12;
                let thick = n * 0.07;
                let poly = vec![
                    [-a, y],
                    [t * 0.5, y - dip],
                    [t + a, y],
                    [t + a, y + thick],
                    [t * 0.5, y - dip + thick],
                    [-a, y + thick],
                ];
                b.add_poly(&poly, if idx == 2 { p.tone4 } else { p.tone3 }, if idx == 2 { 0.95 } else { 0.7 }, true, NodeOpts::new().delay(idx as f32 * 0.04).span(0.55).enter_dy(-n * 0.12));
            }
        }
        ShotKind::TallyColumn => {
            let x = t * 0.82;
            b.fill_backdrop(p.tone1, 0.92);
            let ticks: Vec<Segment2D> = (0..11)
                .map(|r| {
                    let y = n * (0.1 + r as f32 * 0.075);
                    Segment2D { x1: x, y1: y, x2: x + t * if r % 4 == 0 { 0.12 } else { 0.06 }, y2: y }
                })
                .collect();
            b.add_segments(&ticks, p.tone4, 2.4, 0.75, NodeOpts::new().delay(0.06).span(0.6).enter_dx(t * 0.1));
            b.add_poly(&rect_poly(x - t * 0.02, n * 0.4, t * 0.16, n * 0.12), p.tone4, 0.95, true, NodeOpts::new().delay(0.16).span(0.55).enter_dx(t * 0.14));
            b.add_segments(&[Segment2D { x1: x, y1: n * 0.06, x2: x, y2: n * 0.92 }], p.ink, 1.6, 0.6, NodeOpts::new().delay(0.2).span(0.5));
        }
        ShotKind::GridFocus => {
            let x0 = t * 0.08;
            let y0 = n * 0.12;
            let cw = (t * 0.84) / 4.0;
            let ch = (n * 0.76) / 3.0;
            let cell = |col: usize, row: usize| rect_poly(x0 + cw * col as f32, y0 + ch * row as f32, cw, ch);
            let c00 = cell(0, 0);
            let c32 = cell(3, 2);
            b.fill_backdrop_with_holes(p.tone2, &[c00.clone(), c32.clone()], 0.94);
            b.stroke_edge_ink(&c00, 2.0, 0.7, 0.1);
            b.stroke_edge_ink(&c32, 2.0, 0.7, 0.14);
            b.add_poly(&cell(3, 0), p.tone4, 0.95, true, NodeOpts::new().delay(0.08).span(0.55).enter_dx(t * 0.08));
            let mut grid = Vec::new();
            for c in 0..=4 {
                grid.push(Segment2D { x1: x0 + cw * c as f32, y1: y0, x2: x0 + cw * c as f32, y2: y0 + ch * 3.0 });
            }
            for r in 0..=3 {
                grid.push(Segment2D { x1: x0, y1: y0 + ch * r as f32, x2: x0 + cw * 4.0, y2: y0 + ch * r as f32 });
            }
            b.add_segments(&grid, p.tone4, 1.2, 0.6, NodeOpts::new().delay(0.16).span(0.55));
        }
        ShotKind::AxisCaps => {
            let cx = t * 0.5;
            let cy = n * 0.42;
            let band = rotated_rect_poly(cx, cy, t.hypot(n) * 1.6, m * 0.22, b.flow_angle);
            let hole = circle_poly(cx, cy, m * 0.08, 32);
            b.fill_backdrop_with_holes(p.tone1, &[hole.clone()], 0.92);
            b.add_poly_holes(&band, &[hole], p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.6));
            b.add_stroke_circles(&[Circle2D { x: cx, y: cy, radius: m * 0.08 }], p.ink, 2.4, 0.85, NodeOpts::new().delay(0.12).span(0.5));
            for (idx, dir) in [1.0_f32, -1.0].into_iter().enumerate() {
                let d = m * 0.46;
                let lx = cx + b.flow_angle.cos() * d * dir;
                let ly = cy + b.flow_angle.sin() * d * dir;
                b.add_poly(&rotated_rect_poly(lx, ly, m * 0.1, m * 0.34, b.flow_angle), p.ink, 0.85, false, NodeOpts::new().delay(0.16 + idx as f32 * 0.04).span(0.5));
            }
        }
        ShotKind::StrobeSlats => {
            b.fill_backdrop(p.tone1, 0.92);
            let widths = [0.06_f32, 0.03, 0.09, 0.04, 0.34, 0.04, 0.08, 0.03, 0.06];
            let mut x = t * 0.03;
            for (idx, &wf) in widths.iter().enumerate() {
                let wide = wf > 0.2;
                b.add_poly(
                    &rect_poly(x, -a, t * wf, n + a * 2.0),
                    if wide { p.tone2 } else { p.tone4 },
                    if wide { 0.9 } else { 0.85 },
                    true,
                    NodeOpts::new().delay(idx as f32 * 0.03).span(0.55).enter_dy((if idx % 2 == 0 { 1.0 } else { -1.0 }) * n * 0.14),
                );
                x += t * (wf + 0.02);
            }
        }
        ShotKind::OffsetPlate => {
            let step = m * 0.06;
            let cx = t * 0.72;
            let cy = n * 0.36;
            let hole = circle_poly(cx, cy, m * 0.05, 28);
            b.fill_backdrop_with_holes(p.tone1, &[hole.clone()], 0.9);
            for (idx, tone) in [p.tone2, p.tone3, p.tone4].into_iter().enumerate() {
                let plate = rect_poly(t * 0.2 + step * idx as f32, n * 0.2 + step * idx as f32, t * 0.5, n * 0.5);
                b.add_poly_holes(&plate, &[hole.clone()], tone, if idx == 2 { 0.95 } else { 0.8 }, true, NodeOpts::new().delay(idx as f32 * 0.06).span(0.55).enter_dx(-step * 2.0).enter_dy(-step));
            }
            b.add_stroke_circles(&[Circle2D { x: cx, y: cy, radius: m * 0.05 }], p.ink, 2.0, 0.8, NodeOpts::new().delay(0.22).span(0.5));
        }
        ShotKind::RadialComb => {
            let ox = t * 1.06;
            let oy = n * 1.1;
            let ray_len = t.hypot(n) * 1.3;
            b.fill_backdrop(p.tone2, 0.92);
            let rays: Vec<Segment2D> = (0..11)
                .map(|k| {
                    let ang = PI + 0.16 + k as f32 * 0.062;
                    Segment2D { x1: ox, y1: oy, x2: ox + ang.cos() * ray_len, y2: oy + ang.sin() * ray_len }
                })
                .collect();
            b.add_segments(&rays, p.tone4, 2.6, 0.8, NodeOpts::new().delay(0.06).span(0.6));
            let a0 = PI + 0.44;
            let a1 = PI + 0.56;
            b.add_poly(&vec![[ox, oy], [ox + a0.cos() * ray_len, oy + a0.sin() * ray_len], [ox + a1.cos() * ray_len, oy + a1.sin() * ray_len]], p.tone4, 0.95, true, NodeOpts::new().delay(0.14).span(0.6));
            if b.show_decor {
                b.add_hatch(&rect_poly(t * 0.06, n * 0.08, t * 0.2, n * 0.14), hatch_spec(b.seed, 151, 1.0), p.tone4, 0.4, NodeOpts::new().delay(0.24).span(0.6).grow(true));
            }
        }
        ShotKind::BracketTarget => {
            let box_r = rect_poly(t * 0.28, n * 0.54, t * 0.44, n * 0.34);
            b.fill_backdrop_with_holes(p.tone3, &[box_r.clone()], 0.94);
            b.stroke_edge_ink(&box_r, 2.4, 0.85, 0.08);
            let arm = m * 0.08;
            for (idx, (xf, yf, sx, sy)) in [
                (0.28_f32, 0.54_f32, 1.0_f32, 1.0_f32),
                (0.72, 0.54, -1.0, 1.0),
                (0.28, 0.88, 1.0, -1.0),
                (0.72, 0.88, -1.0, -1.0),
            ]
            .into_iter()
            .enumerate()
            {
                let u = t * xf + sx * t * 0.03;
                let v = n * yf + sy * n * 0.04;
                b.add_segments(
                    &[
                        Segment2D { x1: u, y1: v, x2: u + sx * arm, y2: v },
                        Segment2D { x1: u, y1: v, x2: u, y2: v + sy * arm },
                    ],
                    p.ink,
                    3.5,
                    0.9,
                    NodeOpts::new().delay(0.12 + idx as f32 * 0.04).span(0.5).enter_dx(sx * t * 0.05),
                );
            }
            b.add_segments(&[Segment2D { x1: t * 0.1, y1: n * 0.44, x2: t * 0.9, y2: n * 0.44 }], p.tone4, 1.6, 0.6, NodeOpts::new().delay(0.24).span(0.5).enter_dx(-t * 0.1));
        }
        _ => return false,
    }
    true
}
