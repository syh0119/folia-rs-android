//! Tempera geometric scenes part C (`yt`, `St`, `Ct`, `Et` — 35 shots).

use std::f32::consts::FRAC_PI_2;

use super::geom::{
    Circle2D, Segment2D, circle_poly, hatch_spec, line_marks, rect_poly, rotate_poly,
    rotated_rect_poly, rounded_rect_poly,
};
use super::hash::seeded_f32;
use super::program::ShotKind;
use super::scenes::{NodeOpts, SceneBuilder};

pub fn emit_shot_c(b: &mut SceneBuilder<'_>, kind: ShotKind) -> bool {
    let t = b.width;
    let n = b.height;
    let a = b.bleed;
    let m = t.min(n);
    let p = b.palette;

    let mono_bg = || -> [f32; 4] {
        if seeded_f32(b.seed, 167, 173) > 0.5 { p.tone4 } else { p.tone1 }
    };

    match kind {
        ShotKind::FlowChannel => {
            let band = b.channel_band(t * 0.26, m * 0.3);
            b.fill_backdrop_with_holes(p.tone3, &[band.clone()], 0.94);
            b.stroke_edge_ink(&band, 2.6, 0.85, 0.08);
            b.add_channel_rails(t * 0.26, m * 0.19, 0.55);
        }
        ShotKind::TwinChannel => {
            let h0 = b.channel_band(-t * 0.34, m * 0.16);
            let h1 = b.channel_band(t * 0.34, m * 0.16);
            b.fill_backdrop_with_holes(p.tone4, &[h0.clone(), h1.clone()], 0.94);
            b.stroke_edge_ink(&h0, 2.4, 0.8, 0.1);
            b.stroke_edge_ink(&h1, 2.4, 0.8, 0.14);
        }
        ShotKind::ReedRun => {
            let mut holes = Vec::with_capacity(8);
            for dir in [-1.0_f32, 1.0] {
                for k in 0..4 {
                    holes.push(b.channel_band(dir * t * (0.22 + k as f32 * 0.08), m * 0.035));
                }
            }
            b.fill_backdrop_with_holes(p.tone2, &holes, 0.9);
            b.add_channel_rails(0.0, t * 0.17, 0.4);
        }
        ShotKind::TaperChannel => {
            let hl = t.hypot(n) * 0.8;
            let w0 = m * 0.24;
            let w1 = m * 0.06;
            let acr = t * 0.24;
            let poly = vec![
                b.channel_point(-hl, acr - w0),
                b.channel_point(-hl, acr + w0),
                b.channel_point(hl, acr + w1),
                b.channel_point(hl, acr - w1),
            ];
            b.fill_backdrop_with_holes(p.tone3, &[poly.clone()], 0.94);
            b.stroke_edge_ink(&poly, 2.6, 0.85, 0.08);
        }
        ShotKind::ChainPorts => {
            let acr = t * 0.28;
            let step = n * 0.26;
            let pts: Vec<[f32; 2]> = [-1.5_f32, -0.5, 0.5, 1.5]
                .into_iter()
                .map(|k| b.channel_point(k * step, acr))
                .collect();
            let holes: Vec<Vec<[f32; 2]>> = pts.iter().map(|pt| circle_poly(pt[0], pt[1], m * 0.11, 40)).collect();
            b.fill_backdrop_with_holes(p.tone4, &holes, 0.94);
            let cs: Vec<Circle2D> = pts.iter().map(|pt| Circle2D { x: pt[0], y: pt[1], radius: m * 0.11 }).collect();
            b.add_stroke_circles(&cs, p.ink, 2.4, 0.85, NodeOpts::new().delay(0.1).span(0.55));
            let p0 = b.channel_point(-step * 2.4, acr);
            let p1 = b.channel_point(step * 2.4, acr);
            b.add_segments(&[Segment2D { x1: p0[0], y1: p0[1], x2: p1[0], y2: p1[1] }], p.tone2, 1.6, 0.6, NodeOpts::new().delay(0.18).span(0.5));
        }
        ShotKind::DashChannel => {
            let acr = t * 0.24;
            let step = n * 0.32;
            let ang = b.channel_angle();
            let holes: Vec<Vec<[f32; 2]>> = [-1.5_f32, -0.5, 0.5, 1.5]
                .into_iter()
                .map(|k| {
                    let pt = b.channel_point(k * step, acr);
                    rotated_rect_poly(pt[0], pt[1], step * 0.72, m * 0.22, ang)
                })
                .collect();
            b.fill_backdrop_with_holes(p.tone3, &holes, 0.94);
            for (idx, h) in holes.iter().enumerate() {
                b.stroke_edge_ink(h, 2.2, 0.8, 0.08 + idx as f32 * 0.03);
            }
        }
        ShotKind::WindowRun => {
            let acr = t * 0.27;
            let step = n * 0.36;
            let ang = b.channel_angle();
            let holes: Vec<Vec<[f32; 2]>> = [-1.5_f32, -0.5, 0.5, 1.5]
                .into_iter()
                .map(|k| {
                    let pt = b.channel_point(k * step, acr);
                    let r = m * 0.2;
                    rotate_poly(&rounded_rect_poly(pt[0] - r, pt[1] - r * 0.62, r * 2.0, r * 1.24, r * 0.3, 6), pt[0], pt[1], ang + FRAC_PI_2)
                })
                .collect();
            b.fill_backdrop_with_holes(p.tone4, &holes, 0.94);
            for (idx, h) in holes.iter().enumerate() {
                b.stroke_edge_ink(h, 2.4, 0.85, 0.08 + idx as f32 * 0.03);
            }
        }
        ShotKind::BridgeSpan => {
            let band = b.channel_band(0.0, m * 0.62);
            b.fill_backdrop_with_holes(p.tone4, &[band.clone()], 0.94);
            b.stroke_edge_ink(&band, 2.6, 0.8, 0.08);
            let span = rotated_rect_poly(t * 0.5, n * 0.5, t.hypot(n) * 1.6, n * 0.46, b.channel_angle() + FRAC_PI_2);
            b.add_poly(&span, p.tone3, 0.95, true, NodeOpts::new().delay(0.12).span(0.6).enter_dx(-t * 0.16));
            b.add_stroke_poly(&span, p.ink, 2.0, 0.7, NodeOpts::new().delay(0.2).span(0.5).enter_dx(t * 0.1));
        }
        ShotKind::BraidChannel => {
            let ang = b.channel_angle();
            let step = n * 0.42;
            let mut holes = Vec::with_capacity(6);
            for dir in [-1.0_f32, 1.0] {
                for r in -1..=1 {
                    let pt = b.channel_point(r as f32 * step + dir * step * 0.5, dir * t * 0.32);
                    holes.push(rotated_rect_poly(pt[0], pt[1], step * 0.78, m * 0.16, ang));
                }
            }
            b.fill_backdrop_with_holes(p.tone3, &holes, 0.94);
            for (idx, h) in holes.iter().enumerate() {
                b.stroke_edge_ink(h, 2.2, 0.8, 0.08 + idx as f32 * 0.025);
            }
        }
        ShotKind::PortLadder => {
            let acr = t * 0.3;
            let band = b.channel_band(acr, m * 0.14);
            b.fill_backdrop_with_holes(p.tone2, &[band.clone()], 0.94);
            b.stroke_edge_ink(&band, 2.2, 0.8, 0.08);
            let rungs: Vec<Segment2D> = (0..9)
                .map(|r| {
                    let along = (r - 4) as f32 * n * 0.13;
                    let len = if r % 3 == 0 { 0.22 } else { 0.15 };
                    let c = b.channel_point(along, acr - m * 0.09);
                    let l = b.channel_point(along, acr - m * len);
                    Segment2D { x1: c[0], y1: c[1], x2: l[0], y2: l[1] }
                })
                .collect();
            b.add_segments(&rungs, p.tone4, 2.0, 0.7, NodeOpts::new().delay(0.14).span(0.6));
        }
        ShotKind::ApexMass => {
            let apex = t * (0.46 + seeded_f32(b.seed, 3, 227) * 0.12);
            let sy = n * 0.38;
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&[[-a, n + a], [apex, sy], [t + a, n + a]], p.tone3, 0.04, 0.0, n * 0.1, true, 2.4);
            b.add_monolith_hatch(&[[apex, sy], [t + a, n + a], [apex + t * 0.24, n + a]], 229, p.tone4, 0.5);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
                b.add_monolith_spiral(t * 0.12, n * 0.84, m * 0.09);
            }
        }
        ShotKind::Ziggurat => {
            b.fill_backdrop(p.tone1, 0.94);
            for (r, tone) in [p.tone4, p.tone3, p.tone3, p.tone2].into_iter().enumerate() {
                let hw = t * (0.44 - r as f32 * 0.09);
                let sy = n * (0.9 - r as f32 * 0.13) - n * 0.13;
                b.add_monolith_block(&rect_poly(t * 0.5 - hw, sy, hw * 2.0, n * 0.13 + a), tone, 0.04 + r as f32 * 0.05, 0.0, n * 0.08, true, 2.0);
            }
            b.add_monolith_wires(2, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::SlabWall => {
            let x = t * 0.36;
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(x, -a, t - x + a, n + a * 2.0), p.tone3, 0.04, 0.0, 0.0, false, 2.4);
            b.add_segments(&[Segment2D { x1: x, y1: -a, x2: x, y2: n + a }], p.ink, 3.5, 0.9, NodeOpts::new().delay(0.1).span(0.55).enter_dx(t * 0.06));
            b.add_monolith_hatch(&rect_poly(t * 0.62, n * 0.1, t * 0.3, n * 0.8), 233, p.tone4, 0.5);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_spiral(t * 0.16, n * 0.24, m * 0.08);
            }
        }
        ShotKind::Cantilever => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(0.16 * t, n * 0.5, t * 0.1, n * 0.5 + a), p.tone4, 0.02, 0.0, n * 0.1, false, 2.4);
            b.add_monolith_block(&rect_poly(-a, n * 0.34, t * 0.78 + a, n * 0.16), p.tone3, 0.08, -t * 0.14, 0.0, true, 2.4);
            b.add_monolith_hatch(&rect_poly(t * 0.3, n * 0.36, t * 0.44, n * 0.12), 239, p.paper, 0.35);
            b.add_monolith_wires(2, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::PylonPair => {
            let hole = rect_poly(t * 0.26, n * 0.3, t * 0.48, n * 0.7 + a);
            b.fill_backdrop_with_holes(p.tone1, &[hole.clone()], 0.94);
            b.stroke_edge_ink(&hole, 2.0, 0.6, 0.12);
            for (idx, xf) in [0.1_f32, 0.74].into_iter().enumerate() {
                b.add_monolith_block(&rect_poly(t * xf, n * 0.28, t * 0.16, n * 0.72 + a), p.tone4, 0.04 + idx as f32 * 0.05, 0.0, n * 0.08, true, 2.0);
            }
            b.add_monolith_block(&rect_poly(t * 0.04, n * 0.14, t * 0.92, n * 0.16), p.tone3, 0.14, 0.0, -n * 0.1, true, 2.4);
            b.add_monolith_wires(2, 211);
        }
        ShotKind::BunkerSlit => {
            let slit = rect_poly(-a, n * 0.62, t + a * 2.0, n * 0.06);
            b.fill_backdrop_with_holes(p.tone1, &[slit], 0.94);
            b.add_poly(&rect_poly(-a, n * 0.34, t + a * 2.0, n * 0.28), p.tone4, 0.95, true, NodeOpts::new().delay(0.05).span(0.6).enter_dy(-n * 0.08));
            b.add_poly(&rect_poly(-a, n * 0.68, t + a * 2.0, n * 0.32 + a), p.tone4, 0.95, true, NodeOpts::new().delay(0.08).span(0.6).enter_dy(n * 0.1));
            b.add_segments(&[Segment2D { x1: -a, y1: n * 0.34, x2: t + a, y2: n * 0.34 }], p.ink, 3.0, 0.85, NodeOpts::new().delay(0.14).span(0.5));
            b.add_monolith_hatch(&rect_poly(t * 0.08, n * 0.72, t * 0.36, n * 0.2), 241, p.paper, 0.3);
            b.add_monolith_wires(2, 211);
        }
        ShotKind::PlinthStack => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(t * 0.06, n * 0.72, t * 0.88, n * 0.28 + a), p.tone4, 0.04, 0.0, 0.0, true, 2.0);
            b.add_monolith_block(&rect_poly(t * 0.16, n * 0.52, t * 0.68, n * 0.2), p.tone3, 0.08, 0.0, 0.0, true, 2.0);
            b.add_monolith_block(&rect_poly(t * 0.28, n * 0.34, t * 0.44, n * 0.18), p.tone2, 0.14, 0.0, n * 0.06, true, 2.4);
            b.add_monolith_hatch(&rect_poly(t * 0.2, n * 0.76, t * 0.6, n * 0.16), 243, p.tone4, 0.5);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::ButtressRun => {
            let bot = rect_poly(-a, n * 0.42, t + a * 2.0, n * 0.58 + a);
            b.fill_backdrop_with_holes(p.tone1, &[bot], 0.94);
            for k in 0..5 {
                let x0 = t * (k as f32 * 0.2 + 0.01);
                b.add_monolith_block(&[[x0, n + a], [x0 + t * 0.09, n * 0.42], [x0 + t * 0.17, n + a]], if k % 2 == 0 { p.tone4 } else { p.tone3 }, 0.04 + k as f32 * 0.04, 0.0, n * 0.12, true, 2.0);
            }
            b.add_segments(&[Segment2D { x1: -a, y1: n * 0.42, x2: t + a, y2: n * 0.42 }], p.ink, 2.4, 0.8, NodeOpts::new().delay(0.2).span(0.5).enter_dx(-t * 0.1));
            b.add_monolith_wires(2, 211);
        }
        ShotKind::VoidCore => {
            let hole = rect_poly(t * 0.22, n * 0.34, t * 0.56, n * 0.46);
            b.fill_backdrop_with_holes(p.tone3, &[hole.clone()], 0.95);
            b.stroke_edge_ink(&hole, 3.5, 0.9, 0.08);
            b.add_monolith_hatch(&rect_poly(t * 0.04, n * 0.36, t * 0.14, n * 0.42), 247, p.tone4, 0.45);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
                b.add_monolith_spiral(t * 0.86, n * 0.86, m * 0.08);
            }
        }
        ShotKind::ShearBlock => {
            let i = t * 0.14;
            let e = t * 0.86;
            let o = n * 0.2;
            let s = n * 0.8;
            let c = t * 0.56;
            let l = t * 0.44;
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&[[i, o], [c, o], [l, s], [i, s]], p.tone3, 0.04, -t * 0.08, -n * 0.03, true, 2.0);
            b.add_monolith_block(
                &[[c + t * 0.03, o + n * 0.04], [e, o + n * 0.04], [e, s + n * 0.04], [l + t * 0.03, s + n * 0.04]],
                p.tone4,
                0.1,
                t * 0.08,
                n * 0.03,
                true,
                2.0,
            );
            b.add_monolith_wires(2, 211);
            if b.show_decor {
                b.add_stroke_poly(&rect_poly(t * 0.1, n * 0.16, t * 0.8, n * 0.68), p.paper, 1.2, 0.35, NodeOpts::new().delay(0.28).span(0.55));
            }
        }
        ShotKind::RidgeLine => {
            let o = seeded_f32(b.seed, 5, 251) * 0.06;
            b.fill_backdrop(p.tone1, 0.94);
            let ridge = vec![
                [-a, n * (0.68 + o)],
                [t * 0.34, n * (0.4 + o)],
                [t * 0.62, n * (0.58 + o)],
                [t + a, n * (0.34 + o)],
                [t + a, n + a],
                [-a, n + a],
            ];
            b.add_monolith_block(&ridge, p.tone3, 0.04, 0.0, n * 0.08, true, 2.4);
            b.add_monolith_hatch(&[[t * 0.34, n * (0.42 + o)], [t * 0.62, n * (0.6 + o)], [t * 0.62, n + a], [t * 0.34, n + a]], 253, p.tone4, 0.45);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
                b.add_monolith_spiral(t * 0.1, n * 0.86, m * 0.08);
            }
        }
        ShotKind::Chasm => {
            b.fill_backdrop_with_holes(p.tone1, &[rect_poly(t * 0.46, -a, t * 0.1, n + a * 2.0)], 0.94);
            b.add_monolith_block(&rect_poly(-a, n * 0.3, t * 0.46 + a, n * 0.7 + a), p.tone3, 0.04, -t * 0.1, 0.0, true, 2.0);
            b.add_monolith_block(&rect_poly(t * 0.56, n * 0.2, t * 0.44 + a, n * 0.8 + a), p.tone4, 0.08, t * 0.1, 0.0, true, 2.0);
            b.add_monolith_wires(2, 211);
        }
        ShotKind::Overhang => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(-a, -a, t + a * 2.0, n * 0.34 + a), p.tone4, 0.04, 0.0, -n * 0.1, true, 3.0);
            b.add_monolith_block(&rect_poly(t * 0.72, n * 0.34, t * 0.28 + a, n * 0.66 + a), p.tone3, 0.08, t * 0.1, 0.0, false, 2.4);
            b.add_poly(&rect_poly(-a, n * 0.34, t + a * 2.0, n * 0.14), p.tone2, 0.5, true, NodeOpts::new().delay(0.16).span(0.6));
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::StepWell => {
            let pit = rect_poly(t * 0.36, n * 0.6, t * 0.28, n * 0.4 + a);
            b.fill_backdrop_with_holes(p.tone2, &[pit.clone()], 0.94);
            for (idx, (xf, yf, wf, tone)) in [(0.14_f32, 0.3_f32, 0.72_f32, p.tone3), (0.24, 0.44, 0.52, p.tone4)].into_iter().enumerate() {
                b.add_poly_holes(&rect_poly(t * xf, n * yf, t * wf, n * (1.0 - yf) + a), &[pit.clone()], tone, 0.95, true, NodeOpts::new().delay(0.06 + idx as f32 * 0.06).span(0.6).enter_dy(n * 0.06));
            }
            b.stroke_edge_ink(&pit, 3.0, 0.85, 0.18);
            b.add_monolith_wires(2, 211);
        }
        ShotKind::PierRow => {
            b.fill_backdrop_with_holes(p.tone1, &[rect_poly(-a, n * 0.46, t + a * 2.0, n * 0.54 + a)], 0.94);
            for (idx, xf) in [0.04_f32, 0.28, 0.52, 0.76].into_iter().enumerate() {
                b.add_monolith_block(&rect_poly(t * xf, n * 0.46, t * 0.14, n * 0.54 + a), p.tone4, 0.06 + idx as f32 * 0.04, 0.0, n * 0.1, false, 2.0);
            }
            b.add_monolith_block(&rect_poly(-a, n * 0.32, t + a * 2.0, n * 0.16), p.tone3, 0.02, -t * 0.12, 0.0, true, 2.0);
            b.add_monolith_wires(2, 211);
        }
        ShotKind::Revetment => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&[[-a, n * 0.72], [t * 0.62, n * 0.3], [t + a, n * 0.34], [t + a, n + a], [-a, n + a]], p.tone3, 0.04, 0.0, n * 0.1, true, 2.4);
            let ribs: Vec<Segment2D> = (0..9)
                .map(|r| {
                    let rx = t * (0.04 + r as f32 * 0.11);
                    let ry = (n * (0.72 - (rx / (t * 0.62)) * 0.42)).max(n * 0.3) + n * 0.03;
                    Segment2D { x1: rx, y1: ry, x2: rx - t * 0.03, y2: n + a }
                })
                .collect();
            b.add_segments(&ribs, p.tone4, 2.4, 0.5, NodeOpts::new().delay(0.16).span(0.65));
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::TowerCrop => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(t * 0.58, n * 0.18, t * 0.42 + a, n * 0.82 + a), p.tone4, 0.04, t * 0.08, n * 0.06, true, 3.0);
            b.add_monolith_hatch(&rect_poly(t * 0.62, n * 0.26, t * 0.12, n * 0.6), 257, p.paper, 0.3);
            b.add_monolith_wires(2, 211);
            if b.show_decor {
                b.add_monolith_spiral(t * 0.2, n * 0.7, m * 0.1);
                b.add_monolith_corners();
            }
        }
        ShotKind::Lintel => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_monolith_block(&rect_poly(-a, n * 0.4, t + a * 2.0, n * 0.2), p.tone3, 0.04, -t * 0.16, 0.0, true, 3.0);
            for (idx, xf) in [0.18_f32, 0.66].into_iter().enumerate() {
                b.add_monolith_block(&rect_poly(t * xf, n * 0.6, t * 0.16, n * 0.12), p.tone4, 0.12 + idx as f32 * 0.04, 0.0, n * 0.06, false, 2.0);
            }
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
            }
        }
        ShotKind::RubbleFan => {
            let cx = -t * 0.12;
            let cy = n * 1.12;
            b.fill_backdrop(p.tone1, 0.94);
            for s in 0..5 {
                let ang = -1.24 + s as f32 * 0.19 + seeded_f32(b.seed, s, 259) * 0.05;
                let dist = t.hypot(n) * (0.5 + s as f32 * 0.09);
                let slab = rotate_poly(&rect_poly(cx + dist * 0.34, cy - n * 0.06, dist * 0.5, n * 0.12 + s as f32 * 8.0), cx, cy, ang);
                b.add_monolith_block(&slab, if s % 2 == 0 { p.tone3 } else { p.tone4 }, 0.04 + s as f32 * 0.05, -t * 0.06, n * 0.06, true, 2.0);
            }
            b.add_monolith_wires(2, 211);
        }
        ShotKind::Gnomon => {
            b.fill_backdrop(p.tone1, 0.94);
            b.add_poly(&[[t * 0.42, n * 0.86], [t + a, n * 0.6], [t + a, n * 0.78], [t * 0.46, n * 0.94]], p.tone2, 0.6, true, NodeOpts::new().delay(0.1).span(0.65).enter_dx(t * 0.1));
            b.add_monolith_block(&[[t * 0.3, n + a], [t * 0.36, n * 0.16], [t * 0.42, n * 0.16], [t * 0.46, n + a]], p.tone4, 0.04, 0.0, n * 0.08, true, 2.0);
            b.add_monolith_wires(3, 211);
            if b.show_decor {
                b.add_monolith_corners();
                b.add_monolith_spiral(t * 0.8, n * 0.82, m * 0.08);
            }
        }
        ShotKind::MonogatariCard => {
            b.add_poly(&b.full_bleed_rect(), mono_bg(), 1.0, true, NodeOpts::new().span(0.45));
            if b.show_decor {
                b.add_segments(&[Segment2D { x1: t * 0.12, y1: n * 0.9, x2: t * 0.88, y2: n * 0.9 }], p.paper, 1.2, 0.45, NodeOpts::new().delay(0.22).span(0.6).enter_dx(t * 0.15));
            }
        }
        ShotKind::MonogatariRule => {
            b.add_poly(&b.full_bleed_rect(), mono_bg(), 1.0, true, NodeOpts::new().span(0.45));
            let y = n * (0.62 + seeded_f32(b.seed, 179, 181) * 0.08);
            b.add_poly(&rect_poly(-a, y, t + a * 2.0, n * 0.012), p.paper, 0.85, true, NodeOpts::new().delay(0.12).span(0.55).enter_dx(-t * 0.3));
            if b.show_decor {
                b.add_segments(&[Segment2D { x1: -a, y1: y + n * 0.05, x2: t + a, y2: y + n * 0.05 }], p.paper, 1.0, 0.35, NodeOpts::new().delay(0.2).span(0.6).enter_dx(t * 0.2));
            }
        }
        ShotKind::MonogatariEdge => {
            let bg = mono_bg();
            b.add_poly(&b.full_bleed_rect(), bg, 1.0, true, NodeOpts::new().span(0.45));
            let w = t * (0.1 + seeded_f32(b.seed, 191, 193) * 0.05);
            let left = seeded_f32(b.seed, 197, 199) > 0.5;
            let bar = rect_poly(if left { -a } else { t - w }, -a, w + a, n + a * 2.0);
            let fg = if bg == p.tone4 { p.tone1 } else { p.tone4 };
            b.add_poly(&bar, fg, 0.95, true, NodeOpts::new().delay(0.1).span(0.55).enter_dx((if left { -1.0 } else { 1.0 }) * t * 0.2));
            if b.show_decor {
                b.add_hatch(&bar, hatch_spec(b.seed, 211, 1.0), p.paper, 0.2, NodeOpts::new().delay(0.18).span(0.6).grow(true));
            }
        }
        ShotKind::MonogatariStack => {
            b.add_poly(&b.full_bleed_rect(), mono_bg(), 1.0, true, NodeOpts::new().span(0.45));
            let span = t * 0.5;
            b.add_segments(
                &[
                    Segment2D { x1: (t - span) * 0.5, y1: -a, x2: (t - span) * 0.5, y2: n + a },
                    Segment2D { x1: (t + span) * 0.5, y1: -a, x2: (t + span) * 0.5, y2: n + a },
                ],
                p.paper,
                1.1,
                0.4,
                NodeOpts::new().delay(0.14).span(0.6).enter_dy(n * 0.12),
            );
        }
        ShotKind::MonogatariFlash => {
            b.add_poly(&b.full_bleed_rect(), p.tone4, 1.0, true, NodeOpts::new().span(0.45));
            if b.show_decor {
                let cm = line_marks(b.seed, 223, t * 0.1, n * 0.18, 4, t * 0.05, 10.0, 0.0);
                b.add_cross_marks(&cm, p.paper, 2.4, 0.6, NodeOpts::new().delay(0.2).span(0.5).enter_dx(-t * 0.1));
            }
        }
        _ => return false,
    }
    true
}
