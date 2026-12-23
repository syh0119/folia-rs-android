//! Tempera geometric scenes part A (`Re`, `ze`, `Be`, `Ve` — 42 shots).

use std::f32::consts::{FRAC_PI_3, FRAC_PI_4};

use super::geom::{
    Segment2D, circle_poly, diamond_poly, hatch_spec, line_marks, rect_poly, wave_pts,
};
use super::hash::seeded_f32;
use super::program::ShotKind;
use super::scenes::{NodeOpts, SceneBuilder};

fn add_split_panels(b: &mut SceneBuilder<'_>, panels: &[(&[f32], [f32; 4], f32, f32)], hatch_idx: usize) {
    let h = hatch_spec(b.seed, 5, 1.0);
    for (idx, &(poly_flat, tone, dx, dy)) in panels.iter().enumerate() {
        let poly: Vec<[f32; 2]> = poly_flat.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        b.add_poly(
            &poly,
            tone,
            0.96,
            true,
            NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(dx).enter_dy(dy),
        );
        if idx == hatch_idx {
            b.add_hatch(
                &poly,
                h,
                b.palette.tone4,
                0.5,
                NodeOpts::new().delay(idx as f32 * 0.05 + 0.06).span(0.5).grow(true),
            );
        }
    }
}

pub fn emit_shot_a(b: &mut SceneBuilder<'_>, kind: ShotKind) -> bool {
    let t = b.width;
    let n = b.height;
    let a = b.bleed;
    let p = b.palette;

    match kind {
        ShotKind::DuoSplit => {
            let horiz = seeded_f32(b.seed, 1, 3) > 0.5;
            if horiz {
                let p0 = rect_poly(-a, -a, t + a * 2.0, n * 0.52 + a);
                let p1 = rect_poly(-a, n * 0.52, t + a * 2.0, n * 0.48 + a);
                let f0: Vec<f32> = p0.iter().flat_map(|v| *v).collect();
                let f1: Vec<f32> = p1.iter().flat_map(|v| *v).collect();
                add_split_panels(b, &[(&f0, p.tone1, 0.0, -n * 0.55), (&f1, p.tone3, 0.0, n * 0.55)], 0);
                b.add_poly(&rect_poly(-a, n * 0.52 - 1.5, t + a * 2.0, 3.0), p.ink, 0.85, true, NodeOpts::new().delay(0.16).span(0.5));
            } else {
                let p0 = rect_poly(-a, -a, t * 0.5 + a, n + a * 2.0);
                let p1 = rect_poly(t * 0.5, -a, t * 0.5 + a, n + a * 2.0);
                let f0: Vec<f32> = p0.iter().flat_map(|v| *v).collect();
                let f1: Vec<f32> = p1.iter().flat_map(|v| *v).collect();
                add_split_panels(b, &[(&f0, p.tone1, -t * 0.5, 0.0), (&f1, p.tone3, t * 0.5, 0.0)], 0);
                b.add_poly(&rect_poly(t * 0.5 - 1.5, -a, 3.0, n + a * 2.0), p.ink, 0.85, true, NodeOpts::new().delay(0.16).span(0.5));
            }
        }
        ShotKind::QuadSplit => {
            let o = t * (0.42 + seeded_f32(b.seed, 2, 7) * 0.16);
            let s = n * (0.42 + seeded_f32(b.seed, 3, 11) * 0.16);
            let rects = [
                (rect_poly(-a, -a, o + a, s + a), p.tone1, -t * 0.3, -n * 0.3),
                (rect_poly(o, -a, t - o + a, s + a), p.tone4, t * 0.3, -n * 0.3),
                (rect_poly(-a, s, o + a, n - s + a), p.tone3, -t * 0.3, n * 0.3),
                (rect_poly(o, s, t - o + a, n - s + a), p.tone2, t * 0.3, n * 0.3),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dx, dy)) in rects.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(*dx).enter_dy(*dy));
                if idx == 3 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.21).span(0.5).grow(true));
                }
            }
            b.add_poly(&rect_poly(o - 1.5, -a, 3.0, n + a * 2.0), p.ink, 0.85, true, NodeOpts::new().delay(0.2).span(0.5));
            b.add_poly(&rect_poly(-a, s - 1.5, t + a * 2.0, 3.0), p.ink, 0.85, true, NodeOpts::new().delay(0.24).span(0.5));
        }
        ShotKind::TriColumn => {
            let o = t * (0.26 + seeded_f32(b.seed, 4, 13) * 0.06);
            let rects = [
                (rect_poly(-a, -a, o + a, n + a * 2.0), p.tone1, -t * 0.25, 0.0),
                (rect_poly(o, -a, t - o * 2.0, n + a * 2.0), p.tone4, 0.0, -n * 0.3),
                (rect_poly(t - o, -a, o + a, n + a * 2.0), p.tone1, t * 0.25, 0.0),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dx, dy)) in rects.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(*dx).enter_dy(*dy));
                if idx == 0 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.06).span(0.5).grow(true));
                }
            }
        }
        ShotKind::ThirdsStack => {
            let s_h = n * 0.34;
            let bands = [
                (rect_poly(-a, -a, t + a * 2.0, s_h + a), p.tone2, -t * 0.2),
                (rect_poly(-a, s_h, t + a * 2.0, s_h), p.tone4, t * 0.2),
                (rect_poly(-a, s_h * 2.0, t + a * 2.0, n - s_h * 2.0 + a), p.tone1, -t * 0.2),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dx)) in bands.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(*dx));
                if idx == 0 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.06).span(0.5).grow(true));
                }
            }
        }
        ShotKind::CheckerQuad => {
            let hw = t * 0.5;
            let hh = n * 0.5;
            let quads = [
                (rect_poly(-a, -a, hw + a, hh + a), p.tone4, -n * 0.35),
                (rect_poly(hw, -a, t - hw + a, hh + a), p.tone1, -n * 0.35),
                (rect_poly(-a, hh, hw + a, n - hh + a), p.tone1, n * 0.35),
                (rect_poly(hw, hh, t - hw + a, n - hh + a), p.tone4, n * 0.35),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dy)) in quads.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dy(*dy));
                if idx == 1 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.11).span(0.5).grow(true));
                }
            }
        }
        ShotKind::CornerWedge => {
            let left = seeded_f32(b.seed, 5, 17) > 0.5;
            let sx = if left { t * 0.78 } else { t * 0.22 };
            b.add_poly(&b.full_bleed_rect(), p.tone1, 0.96, true, NodeOpts::new().span(0.5));
            let wedge = if left {
                vec![[-a, -a], [sx, -a], [-a, n + a]]
            } else {
                vec![[t + a, -a], [sx, -a], [t + a, n + a]]
            };
            b.add_poly(&wedge, p.tone4, 0.96, true, NodeOpts::new().delay(0.05).span(0.5).enter_dx(if left { -t * 0.4 } else { t * 0.4 }));
            b.add_hatch(&wedge, hatch_spec(b.seed, 5, 1.0), p.tone4, 0.5, NodeOpts::new().delay(0.11).span(0.5).grow(true));
        }
        ShotKind::DiagonalHalves => {
            let o = n * (0.2 + seeded_f32(b.seed, 6, 19) * 0.3);
            let p0 = vec![[-a, -a], [t + a, -a], [t + a, o], [-a, n - o]];
            let p1 = vec![[-a, n - o], [t + a, o], [t + a, n + a], [-a, n + a]];
            b.add_poly(&p0, p.tone2, 0.96, true, NodeOpts::new().span(0.5).enter_dy(-n * 0.4));
            b.add_poly(&p1, p.tone4, 0.96, true, NodeOpts::new().delay(0.05).span(0.5).enter_dy(n * 0.4));
            b.add_hatch(&p1, hatch_spec(b.seed, 5, 1.0), p.tone4, 0.5, NodeOpts::new().delay(0.11).span(0.5).grow(true));
        }
        ShotKind::CrossAxis => {
            let w = t * 0.11;
            let h = n * 0.13;
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&rect_poly((t - w) * 0.5, -a, w, n + a * 2.0), p.tone4, 0.95, false, NodeOpts::new().delay(0.06).span(0.5).enter_dy(-n * 0.5));
            b.add_poly(&rect_poly(-a, (n - h) * 0.5, t + a * 2.0, h), p.tone3, 0.95, false, NodeOpts::new().delay(0.12).span(0.5).enter_dx(t * 0.5));
        }
        ShotKind::OffsetHalves => {
            let o = n * (0.06 + seeded_f32(b.seed, 7, 23) * 0.06);
            let s = t * 0.48;
            let quads = [
                (rect_poly(-a, -a, s + a, n * 0.5 + o + a), p.tone1, -t * 0.3),
                (rect_poly(s, -a, t - s + a, n * 0.5 - o + a), p.tone3, t * 0.3),
                (rect_poly(-a, n * 0.5 + o, s + a, n * 0.5 - o + a), p.tone4, -t * 0.2),
                (rect_poly(s, n * 0.5 - o, t - s + a, n * 0.5 + o + a), p.tone2, t * 0.2),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dx)) in quads.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(*dx));
                if idx == 2 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.16).span(0.5).grow(true));
                }
            }
        }
        ShotKind::StairBlocks => {
            b.fill_backdrop(p.tone1, 0.9);
            for (idx, tone) in [p.tone1, p.tone2, p.tone3, p.tone4].into_iter().enumerate() {
                let x = t * (0.06 + idx as f32 * 0.2);
                let y = n * (0.1 + idx as f32 * 0.16);
                b.add_poly(&rect_poly(x, y, t * 0.3, n * 0.34), tone, 0.94, true, NodeOpts::new().delay(idx as f32 * 0.06).span(0.5).enter_dx(-t * 0.2).enter_dy(n * 0.12));
            }
        }
        ShotKind::PillarGap => {
            let o = (t - t * (0.26 + seeded_f32(b.seed, 8, 29) * 0.08)) * 0.5;
            let p0 = rect_poly(-a, -a, o + a, n + a * 2.0);
            let p1 = rect_poly(t - o, -a, o + a, n + a * 2.0);
            b.add_poly(&p0, p.tone4, 0.96, true, NodeOpts::new().span(0.5).enter_dx(-t * 0.3));
            b.add_poly(&p1, p.tone4, 0.96, true, NodeOpts::new().delay(0.05).span(0.5).enter_dx(t * 0.3));
            b.add_hatch(&p1, hatch_spec(b.seed, 5, 1.0), p.tone4, 0.5, NodeOpts::new().delay(0.11).span(0.5).grow(true));
        }
        ShotKind::CornerQuad => {
            let o = t * (0.6 + seeded_f32(b.seed, 9, 31) * 0.12);
            let s = n * (0.62 + seeded_f32(b.seed, 10, 37) * 0.1);
            let quads = [
                (rect_poly(-a, -a, o + a, s + a), p.tone2, 0.0, -n * 0.25),
                (rect_poly(o, -a, t - o + a, s + a), p.tone4, t * 0.25, 0.0),
                (rect_poly(-a, s, o + a, n - s + a), p.tone1, -t * 0.25, 0.0),
                (rect_poly(o, s, t - o + a, n - s + a), p.tone3, 0.0, n * 0.25),
            ];
            let h = hatch_spec(b.seed, 5, 1.0);
            for (idx, (poly, tone, dx, dy)) in quads.iter().enumerate() {
                b.add_poly(poly, *tone, 0.96, true, NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(*dx).enter_dy(*dy));
                if idx == 0 {
                    b.add_hatch(poly, h, p.tone4, 0.5, NodeOpts::new().delay(0.06).span(0.5).grow(true));
                }
            }
        }
        ShotKind::SliverStack => {
            let left = seeded_f32(b.seed, 11, 41) > 0.5;
            let s = t * 0.46;
            let x = if left { -a } else { t - s };
            b.fill_backdrop(p.tone1, 0.9);
            let step = (n + a * 2.0) / 9.0;
            for row in 0..9 {
                if row % 2 != 1 {
                    b.add_poly(
                        &rect_poly(x, -a + step * row as f32, s + a, step),
                        p.tone4,
                        0.92,
                        true,
                        NodeOpts::new().delay(row as f32 * 0.02).span(0.5).enter_dx((if left { -1.0 } else { 1.0 }) * t * 0.2),
                    );
                }
            }
        }
        ShotKind::BandStrip => {
            let top = n * 0.37;
            let bh = n * 0.3;
            b.add_poly(&rect_poly(-a, top, t + a * 2.0, bh), p.tone3, 0.96, true, NodeOpts::new().span(0.55).enter_dx(-t * 0.5));
            b.add_segments(
                &[
                    Segment2D { x1: -a, y1: top - 10.0, x2: t + a, y2: top - 22.0 },
                    Segment2D { x1: -a, y1: top + bh + 22.0, x2: t + a, y2: top + bh + 10.0 },
                ],
                p.tone4,
                1.4,
                0.75,
                NodeOpts::new().delay(0.12).enter_dx(t * 0.25),
            );
            if b.show_decor {
                let cm = line_marks(b.seed, 17, t * 0.06, top - n * 0.16, 4, t * 0.055, 9.0, 0.0);
                b.add_cross_marks(&cm, p.ink, 2.0, 0.8, NodeOpts::new().delay(0.2).span(0.5));
                let sm = line_marks(b.seed, 19, t * 0.94, top + bh + n * 0.06, 3, n * 0.05, 6.0, std::f32::consts::FRAC_PI_2);
                b.add_square_marks(&sm, p.ink, 0.75, NodeOpts::new().delay(0.26).drift(true));
            }
        }
        ShotKind::HorizonBand => {
            let o = n * (0.5 + seeded_f32(b.seed, 1, 23) * 0.12);
            b.add_poly(&rect_poly(-a, -a, t + a * 2.0, o + a), p.tone1, 0.94, true, NodeOpts::new().span(0.55).enter_dy(-n * 0.3));
            let lower = rect_poly(-a, o, t + a * 2.0, n - o + a);
            b.add_poly(&lower, p.tone3, 0.95, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(n * 0.3));
            let mut h = hatch_spec(b.seed, 29, 1.0);
            h.angle = 0.0;
            b.add_hatch(&lower, h, p.tone4, 0.55, NodeOpts::new().delay(0.1).span(0.55).grow(true));
            let w = wave_pts(b.seed, 31, -a, t + a, o, n * 0.012, 30);
            b.add_polyline(&w, p.ink, 2.2, 0.85, NodeOpts::new().delay(0.16).span(0.5));
        }
        ShotKind::DeepDive => {
            let tones = [p.tone1, p.tone2, p.tone3, p.tone4];
            let step = (n + a * 2.0) / 4.0;
            for (idx, tone) in tones.into_iter().enumerate() {
                let y = -a + step * idx as f32;
                b.add_poly(&rect_poly(-a, y, t + a * 2.0, step + 1.0), tone, 0.95, true, NodeOpts::new().delay(idx as f32 * 0.06).span(0.55).enter_dy(n * 0.3));
                if idx != 0 {
                    let w = wave_pts(b.seed, 37 + idx as u32, -a, t + a, y, n * 0.008, 24);
                    b.add_polyline(&w, p.paper, 1.6, 0.5, NodeOpts::new().delay(idx as f32 * 0.06 + 0.05).span(0.5));
                }
            }
        }
        ShotKind::ToneRamp => {
            let h = hatch_spec(b.seed, 41, 1.0);
            b.fill_backdrop(p.tone1, 0.92);
            let col_w = (t + a * 2.0) / 4.0;
            for o in 0..4 {
                let c = rect_poly(-a + col_w * o as f32, -a, col_w, n + a * 2.0);
                let mut hh = h;
                hh.spacing = h.spacing * (1.6 - o as f32 * 0.32);
                b.add_hatch(&c, hh, p.tone4, 0.6, NodeOpts::new().delay(o as f32 * 0.06).span(0.55).grow(true));
            }
        }
        ShotKind::DoubleBand => {
            let gap = n * (0.2 + seeded_f32(b.seed, 51, 43) * 0.08);
            let bh = n * 0.3;
            let top = (n - gap) * 0.5 - bh;
            b.add_poly(&rect_poly(-a, top, t + a * 2.0, bh), p.tone3, 0.95, true, NodeOpts::new().span(0.55).enter_dx(-t * 0.4));
            b.add_poly(&rect_poly(-a, top + bh + gap, t + a * 2.0, bh), p.tone4, 0.95, true, NodeOpts::new().delay(0.07).span(0.55).enter_dx(t * 0.4));
        }
        ShotKind::TiltBand => {
            let o = n * (0.14 + seeded_f32(b.seed, 53, 47) * 0.14);
            let s = n * 0.17;
            let band = vec![
                [-a, n * 0.5 + o - s],
                [t + a, n * 0.5 - o - s],
                [t + a, n * 0.5 - o + s],
                [-a, n * 0.5 + o + s],
            ];
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&band, p.tone4, 0.95, true, NodeOpts::new().delay(0.06).span(0.55).enter_dx(-t * 0.35));
            let mut h = hatch_spec(b.seed, 59, 1.0);
            h.angle = std::f32::consts::FRAC_PI_2;
            b.add_hatch(&band, h, p.paper, 0.3, NodeOpts::new().delay(0.12).span(0.55).grow(true));
        }
        ShotKind::EdgeRails => {
            let o = n * (0.16 + seeded_f32(b.seed, 61, 53) * 0.06);
            b.add_poly(&rect_poly(-a, -a, t + a * 2.0, o + a), p.tone3, 0.94, true, NodeOpts::new().span(0.55).enter_dy(-n * 0.2));
            b.add_poly(&rect_poly(-a, n - o, t + a * 2.0, o + a), p.tone3, 0.94, true, NodeOpts::new().delay(0.06).span(0.55).enter_dy(n * 0.2));
            if b.show_decor {
                b.add_segments(
                    &[
                        Segment2D { x1: -a, y1: o + 8.0, x2: t + a, y2: o + 8.0 },
                        Segment2D { x1: -a, y1: n - o - 8.0, x2: t + a, y2: n - o - 8.0 },
                    ],
                    p.tone4,
                    1.2,
                    0.6,
                    NodeOpts::new().delay(0.16).span(0.5).enter_dx(t * 0.2),
                );
            }
        }
        ShotKind::GradientWall => {
            let h = hatch_spec(b.seed, 67, 1.0);
            let rev = seeded_f32(b.seed, 71, 59) > 0.5;
            b.fill_backdrop(p.tone2, 0.94);
            let row_h = n / 5.0;
            for r in 0..5 {
                let idx = if rev { r } else { 4 - r };
                let y0 = row_h * r as f32 - if r == 0 { a } else { 0.0 };
                let y1 = row_h * (r + 1) as f32 + if r == 4 { a } else { 0.0 };
                let mut hh = h;
                hh.spacing = h.spacing * (1.9 - idx as f32 * 0.34);
                b.add_hatch(&rect_poly(-a, y0, t + a * 2.0, y1 - y0), hh, p.tone4, 0.55, NodeOpts::new().delay(r as f32 * 0.05).span(0.55).grow(true));
            }
        }
        ShotKind::Terrace => {
            let tones = [p.tone1, p.tone2, p.tone3, p.tone4];
            let step = n / 4.0;
            b.fill_backdrop(p.tone1, 0.9);
            for (r, tone) in tones.into_iter().enumerate() {
                let x = t * r as f32 * 0.14 - a;
                let y0 = step * r as f32 - if r == 0 { a } else { 0.0 };
                let y1 = step * (r + 1) as f32 + if r == 3 { a } else { 1.0 };
                b.add_poly(&rect_poly(x, y0, t + a * 2.0 - x - a, y1 - y0), tone, 0.94, true, NodeOpts::new().delay(r as f32 * 0.06).span(0.55).enter_dx(-t * 0.25));
            }
        }
        ShotKind::FrameWindow => {
            let cx = t * 0.5;
            let cy = n * 0.5;
            let rx = t * 0.42;
            let ry = n * 0.44;
            b.add_hatch(&diamond_poly(cx, cy, rx * 0.78, ry * 0.78), hatch_spec(b.seed, 23, 1.4), p.tone2, 0.45, NodeOpts::new().grow(true).span(0.6));
            b.add_nested_diamonds(cx, cy, rx, ry, 3, p.ink, 0.9, NodeOpts::new().delay(0.08).enter_dy(n * 0.06).span(0.55));
            if b.show_decor {
                let cm = line_marks(b.seed, 29, t * 0.08, n * 0.14, 3, t * 0.045, 8.0, 0.0);
                b.add_cross_marks(&cm, p.tone4, 1.8, 0.85, NodeOpts::new().delay(0.22));
                let sm = line_marks(b.seed, 37, t * 0.92, n * 0.62, 4, n * 0.06, 7.0, std::f32::consts::FRAC_PI_2);
                b.add_square_marks(&sm, p.tone4, 0.8, NodeOpts::new().delay(0.28));
            }
        }
        ShotKind::DoubleFrame => {
            let off = t * 0.05;
            let o = rect_poly(t * 0.16, n * 0.2, t * 0.68, n * 0.6);
            let s = rect_poly(t * 0.16 + off, n * 0.2 + off * 0.6, t * 0.68, n * 0.6);
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&s, p.tone3, 0.8, true, NodeOpts::new().delay(0.06).span(0.55).enter_dx(off * 3.0));
            b.add_hatch(&s, hatch_spec(b.seed, 43, 1.0), p.tone4, 0.4, NodeOpts::new().delay(0.1).span(0.55).grow(true));
            b.add_stroke_poly(&o, p.ink, 3.5, 0.9, NodeOpts::new().delay(0.14).span(0.5).enter_dy(-n * 0.08));
        }
        ShotKind::CircleWindow => {
            let rad = t.min(n) * 0.34;
            let circ = circle_poly(t * 0.5, n * 0.5, rad, 28);
            b.fill_backdrop(p.tone3, 0.92);
            b.add_hatch(&b.full_bleed_rect(), hatch_spec(b.seed, 47, 1.0), p.tone4, 0.4, NodeOpts::new().delay(0.04).span(0.6).grow(true));
            b.add_poly(&circ, p.paper, 0.95, true, NodeOpts::new().delay(0.08).span(0.55));
            b.add_stroke_poly(&circ, p.ink, 3.0, 0.9, NodeOpts::new().delay(0.14).span(0.5));
            if b.show_decor {
                b.add_stroke_poly(&circle_poly(t * 0.5, n * 0.5, rad * 1.12, 32), p.ink, 1.2, 0.55, NodeOpts::new().delay(0.2).drift(true));
            }
        }
        ShotKind::LadderFrame => {
            let x0 = t * 0.14;
            b.fill_backdrop(p.tone1, 0.9);
            for i in 0..5 {
                let y0 = n * (0.18 + i as f32 * 0.14);
                let w_step = t * (0.06 + i as f32 * 0.03);
                b.add_segments(
                    &[
                        Segment2D { x1: x0, y1: y0, x2: x0 + w_step, y2: y0 },
                        Segment2D { x1: x0, y1: y0, x2: x0, y2: y0 + n * 0.14 },
                    ],
                    p.tone4,
                    if i % 2 == 0 { 3.0 } else { 1.4 },
                    0.85,
                    NodeOpts::new().delay(i as f32 * 0.05).span(0.5).enter_dx(-t * 0.1),
                );
            }
            b.add_segments(&[Segment2D { x1: t * 0.9, y1: -a, x2: t * 0.9, y2: n + a }], p.tone4, 1.4, 0.6, NodeOpts::new().delay(0.28).span(0.5).enter_dy(n * 0.2));
        }
        ShotKind::CornerBrackets => {
            let pad = t.min(n) * 0.12;
            let arm = t.min(n) * 0.16;
            b.fill_backdrop(p.tone2, 0.9);
            for (idx, (bx, by, sx, sy)) in [
                (pad, pad, 1.0_f32, 1.0_f32),
                (t - pad, pad, -1.0, 1.0),
                (pad, n - pad, 1.0, -1.0),
                (t - pad, n - pad, -1.0, -1.0),
            ]
            .into_iter()
            .enumerate()
            {
                b.add_segments(
                    &[
                        Segment2D { x1: bx, y1: by, x2: bx + sx * arm, y2: by },
                        Segment2D { x1: bx, y1: by, x2: bx, y2: by + sy * arm },
                    ],
                    p.ink,
                    3.5,
                    0.9,
                    NodeOpts::new().delay(idx as f32 * 0.05).span(0.5).enter_dx(sx * t * 0.06).enter_dy(sy * n * 0.06),
                );
            }
            if b.show_decor {
                if seeded_f32(b.seed, 2, 53) > 0.5 {
                    let sm = line_marks(b.seed, 59, t * 0.5, n * 0.16, 3, t * 0.03, 6.0, 0.0);
                    b.add_square_marks(&sm, p.tone4, 0.8, NodeOpts::new().delay(0.24).drift(true));
                } else {
                    let cm = line_marks(b.seed, 61, t * 0.44, n * 0.84, 3, t * 0.04, 7.0, 0.0);
                    b.add_cross_marks(&cm, p.tone4, 1.8, 0.8, NodeOpts::new().delay(0.24).drift(true));
                }
            }
        }
        ShotKind::InsetBox => {
            let box_r = rect_poly(t * 0.14, n * 0.2, t * 0.72, n * 0.6);
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&box_r, p.tone3, 0.55, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(n * 0.06));
            b.add_stroke_poly(&box_r, p.ink, 2.4, 0.85, NodeOpts::new().delay(0.1).span(0.5));
        }
        ShotKind::BracketPair => {
            let margin = t * 0.16;
            let lip = t * 0.09;
            let y0 = n * 0.26;
            let y1 = n * 0.74;
            b.fill_backdrop(p.tone2, 0.9);
            for (idx, dir) in [1.0_f32, -1.0].into_iter().enumerate() {
                let lx = if dir > 0.0 { margin } else { t - margin };
                b.add_segments(
                    &[
                        Segment2D { x1: lx, y1: y0, x2: lx + dir * lip, y2: y0 },
                        Segment2D { x1: lx, y1: y0, x2: lx, y2: y1 },
                        Segment2D { x1: lx, y1: y1, x2: lx + dir * lip, y2: y1 },
                    ],
                    p.ink,
                    4.0,
                    0.9,
                    NodeOpts::new().delay(idx as f32 * 0.07).span(0.5).enter_dx(dir * t * 0.08),
                );
            }
        }
        ShotKind::ArchWindow => {
            let rad = t * 0.24;
            let cx = t * 0.5;
            let cy = n * 0.42;
            b.fill_backdrop(p.tone3, 0.92);
            let top = circle_poly(cx, cy, rad, 48);
            let bot = rect_poly(cx - rad, cy, rad * 2.0, n * 0.4);
            b.add_poly(&top, p.paper, 0.95, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(-n * 0.08));
            b.add_poly(&bot, p.paper, 0.95, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(n * 0.08));
            b.add_stroke_poly(&top, p.ink, 2.4, 0.8, NodeOpts::new().delay(0.12).span(0.5));
            b.add_stroke_poly(&bot, p.ink, 2.4, 0.8, NodeOpts::new().delay(0.12).span(0.5));
        }
        ShotKind::GridCells => {
            b.fill_backdrop(p.tone1, 0.9);
            let x0 = t * 0.12;
            let y0 = n * 0.18;
            let cw = (t * 0.76) / 3.0;
            let ch = (n * 0.64) / 3.0;
            for r in 0..3 {
                for c in 0..3 {
                    let cell = rect_poly(x0 + cw * c as f32, y0 + ch * r as f32, cw, ch);
                    let idx = (r * 3 + c) as f32;
                    if r == 1 && c == 1 {
                        b.add_poly(&cell, p.tone4, 0.75, true, NodeOpts::new().delay(idx * 0.03).span(0.5));
                    }
                    b.add_stroke_poly(&cell, p.tone4, 1.2, 0.6, NodeOpts::new().delay(idx * 0.03).span(0.5));
                }
            }
        }
        ShotKind::Keyhole => {
            let rad = t.min(n) * 0.19;
            let cx = t * 0.5;
            let cy = n * 0.36;
            b.fill_backdrop(p.tone4, 0.94);
            let circ = circle_poly(cx, cy, rad, 48);
            let stem = rect_poly(cx - rad * 0.55, cy, rad * 1.1, n * 0.46);
            b.add_poly(&circ, p.paper, 0.96, true, NodeOpts::new().delay(0.05).span(0.55));
            b.add_poly(&stem, p.paper, 0.96, true, NodeOpts::new().delay(0.08).span(0.55).enter_dy(n * 0.1));
            b.add_stroke_poly(&circ, p.ink, 2.0, 0.7, NodeOpts::new().delay(0.14).span(0.5));
        }
        ShotKind::PosterPanel => {
            let grp = Some((-0.06, t * 0.5, n * 0.5));
            let d0 = diamond_poly(-t * 0.12, 0.0, t * 0.42, n * 0.66);
            let d1 = diamond_poly(t * 0.2, -n * 0.06, t * 0.3, n * 0.48);
            b.add_poly_g(&d0, p.ink, 0.92, true, NodeOpts::new().enter_dx(-t * 0.6).span(0.55), grp);
            b.add_hatch_g(&d1, hatch_spec(b.seed, 41, 1.0), p.tone4, 0.7, NodeOpts::new().delay(0.08).grow(true).span(0.55), grp);
            b.add_stroke_poly_g(&d1, p.ink, 2.0, 0.8, NodeOpts::new().delay(0.12).span(0.55), grp);
            let w = wave_pts(b.seed, 43, -t * 0.6, t * 0.6, n * 0.42, n * 0.02, 24);
            b.add_polyline_g(&w, p.tone4, 2.0, 0.7, NodeOpts::new().delay(0.2).enter_dy(n * 0.1), grp);
        }
        ShotKind::DiamondStack => {
            b.fill_backdrop(p.tone1, 0.9);
            for (idx, tone) in [p.ink, p.tone4, p.tone3].into_iter().enumerate() {
                let sc = 1.0 - idx as f32 * 0.28;
                let cx = t * (0.34 + idx as f32 * 0.24);
                let cy = n * (0.52 - idx as f32 * 0.14);
                b.add_poly(
                    &diamond_poly(cx, cy, t * 0.3 * sc, n * 0.46 * sc),
                    tone,
                    0.93,
                    true,
                    NodeOpts::new().delay(idx as f32 * 0.07).span(0.55).enter_dx(t * 0.25).enter_dy(-n * 0.12),
                );
            }
        }
        ShotKind::SlashPoster => {
            let s = n * 0.34;
            let slash = vec![
                [-a, n * 0.24 + s],
                [t + a, n * 0.24 - s],
                [t + a, n * 0.72 - s],
                [-a, n * 0.72 + s],
            ];
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&slash, p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx(-t * 0.4));
            let mut h = hatch_spec(b.seed, 67, 1.0);
            h.angle = FRAC_PI_3;
            b.add_hatch(&slash, h, p.paper, 0.3, NodeOpts::new().delay(0.1).span(0.55).grow(true));
            b.stroke_edge_ink(&slash, 2.2, 0.8, 0.14);
        }
        ShotKind::ArrowWedge => {
            let tip_y = n * (0.24 + seeded_f32(b.seed, 3, 71) * 0.14);
            let inner = n * 0.2;
            let tri = vec![[-a, n + a], [t * 0.5, tip_y], [t + a, n + a]];
            let chevron = vec![
                [-a, n + a],
                [t * 0.5, tip_y],
                [t + a, n + a],
                [t * 0.5, tip_y + inner],
            ];
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&tri, p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.55).enter_dy(n * 0.3));
            let mut h = hatch_spec(b.seed, 73, 1.0);
            h.angle = -FRAC_PI_4;
            b.add_hatch(&chevron, h, p.paper, 0.35, NodeOpts::new().delay(0.1).span(0.55).grow(true));
            b.add_polyline(
                &[[-a, n * 0.9], [t * 0.5, tip_y - inner * 0.4], [t + a, n * 0.9]],
                p.ink,
                2.0,
                0.7,
                NodeOpts::new().delay(0.16).span(0.5).enter_dy(-n * 0.1),
            );
        }
        ShotKind::EdgeBleed => {
            let left = seeded_f32(b.seed, 4, 79) > 0.5;
            let w = t * 0.42;
            let r = rect_poly(if left { -a } else { t - w }, -a, w + a, n + a * 2.0);
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&r, p.ink, 0.93, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx((if left { -1.0 } else { 1.0 }) * t * 0.4));
            b.add_hatch(&r, hatch_spec(b.seed, 83, 1.0), p.paper, 0.22, NodeOpts::new().delay(0.12).span(0.55).grow(true));
        }
        ShotKind::TriangleMass => {
            let left = seeded_f32(b.seed, 91, 89) > 0.5;
            let apex_x = if left { t * 1.02 } else { -t * 0.02 };
            let tri = vec![
                [if left { -a } else { t + a }, -a],
                [if left { -a } else { t + a }, n + a],
                [apex_x, n * (0.3 + seeded_f32(b.seed, 93, 97) * 0.3)],
            ];
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&tri, p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx((if left { -1.0 } else { 1.0 }) * t * 0.35));
            b.add_hatch(&tri, hatch_spec(b.seed, 101, 1.0), p.paper, 0.24, NodeOpts::new().delay(0.12).span(0.55).grow(true));
        }
        ShotKind::RibbonCross => {
            let thick = n * 0.14;
            let slant = n * 0.3;
            let rib = |s: f32| {
                vec![
                    [-a, n * 0.5 + s * slant - thick],
                    [t + a, n * 0.5 - s * slant - thick],
                    [t + a, n * 0.5 - s * slant + thick],
                    [-a, n * 0.5 + s * slant + thick],
                ]
            };
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&rib(1.0), p.tone3, 0.8, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx(-t * 0.3));
            b.add_poly(&rib(-1.0), p.tone4, 0.8, true, NodeOpts::new().delay(0.11).span(0.55).enter_dx(t * 0.3));
        }
        ShotKind::HalfDisc => {
            let right = seeded_f32(b.seed, 103, 107) > 0.5;
            let rad = t.hypot(n) * 0.62;
            let disc = circle_poly(if right { t + rad * 0.55 } else { -rad * 0.55 }, n * 0.5, rad, 64);
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&disc, p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx((if right { 1.0 } else { -1.0 }) * t * 0.3));
            b.stroke_edge_ink(&disc, 2.0, 0.6, 0.12);
        }
        ShotKind::StackedSlabs => {
            b.fill_backdrop(p.tone1, 0.9);
            for (idx, tone) in [p.tone2, p.tone3, p.tone4].into_iter().enumerate() {
                let grp = Some((-0.09 + idx as f32 * 0.08, t * 0.5, n * 0.5));
                let slab = rect_poly(
                    -t * (0.42 - idx as f32 * 0.05),
                    -n * (0.3 - idx as f32 * 0.03),
                    t * (0.84 - idx as f32 * 0.1),
                    n * (0.6 - idx as f32 * 0.06),
                );
                b.add_poly_g(&slab, tone, 0.93, true, NodeOpts::new().delay(idx as f32 * 0.07).span(0.55).enter_dx(t * 0.2).enter_dy(n * 0.12), grp);
            }
        }
        ShotKind::WedgePair => {
            let o = t * (0.2 + seeded_f32(b.seed, 109, 113) * 0.1);
            b.fill_backdrop(p.tone1, 0.9);
            b.add_poly(&[[-a, -a], [(t - o) * 0.5, n * 0.5], [-a, n + a]], p.tone4, 0.94, true, NodeOpts::new().delay(0.05).span(0.55).enter_dx(-t * 0.25));
            b.add_poly(&[[t + a, -a], [(t + o) * 0.5, n * 0.5], [t + a, n + a]], p.tone4, 0.94, true, NodeOpts::new().delay(0.11).span(0.55).enter_dx(t * 0.25));
        }
        _ => return false,
    }
    true
}
