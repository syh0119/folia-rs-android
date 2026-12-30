//! PendoloClockworkDraw2d, in physical pixels.
use super::math;
use crate::stage::Frame;
use glam::{Vec2, Vec3, vec2};
use std::f32::consts::TAU;
fn gear(
    f: &mut Frame<'_>,
    pos: Vec2,
    r: f32,
    n: usize,
    d: f32,
    turn: f32,
    c: Vec3,
    alpha: f32,
    w: f32,
    fill: f32,
) {
    f.push(
        pos,
        Vec2::splat(r + 3.),
        [r, (r - d).max(0.1), TAU / n as f32, fill],
        c,
        alpha,
        [turn, 17., w, 0.],
    );
}
fn jewel(f: &mut Frame<'_>, pos: Vec2, r: f32, inner: f32, w: f32, thin: f32, m: f32) {
    f.ring(pos, r, w, f.palette.accent, 0.65 * m);
    f.ring(pos, inner, thin, f.palette.accent, 0.28 * m);
}
fn spokes(
    f: &mut Frame<'_>,
    pos: Vec2,
    hub: f32,
    r: f32,
    n: usize,
    rot: f32,
    c: Vec3,
    a: f32,
    w: f32,
) {
    f.ring(pos, hub, w, c, a);
    f.ring(pos, r, w, c, a);
    for i in 0..n {
        let step = TAU / n as f32;
        let theta = rot + i as f32 * step;
        let dir = Vec2::from_angle(theta);
        f.line(pos + dir * hub, pos + dir * r, w, c, a);
        f.ring(
            pos + Vec2::from_angle(theta + step * 0.5) * ((hub + r) * 0.5),
            (r - hub) * 0.22,
            w,
            c,
            a,
        );
    }
}
pub(super) fn draw(f: &mut Frame<'_>, angle: f32, phase: f32, swing: f32, sec: f32) {
    // Center wash remains visible over an optional shared background.
    let center = vec2(0., f.size.y * 0.5);
    f.push(
        center,
        Vec2::splat(f.size.min_element() * 0.42 * 1.65),
        [0.; 4],
        f.palette.bg,
        1.,
        [0., 18., 0., 0.],
    );
    let m = f.options.decor.clamp(0., 1.66) * 0.6;
    if m <= 0. {
        return;
    }
    let r = f.size.min_element() * 0.42;
    let o = vec2(0., f.size.y * 0.5);
    let a = f.palette.accent;
    let p = f.palette.primary;
    for q in [0.3, 0.6, 0.85, 1.15, 1.4] {
        f.ring(o, r * q, 1., p, 0.15 * m)
    }
    for i in 0..60 {
        let d = Vec2::from_angle(TAU * i as f32 / 60. + angle * 0.2);
        let (w, len, c, alpha) = if i % 5 == 0 {
            (1.5, 12., a, 0.35)
        } else {
            (1., 6., p, 0.15)
        };
        f.line(o + d * r * 1.15, o + d * (r * 1.15 + len), w, c, alpha * m)
    }
    gear(f, o, r + 8., 36, 10., angle, a, 0.58 * m, 2.2, 0.08 * m);
    spokes(f, o, 0.2 * r, 0.85 * r, 6, angle, p, 0.42 * m, 1.8);
    for q in [0.88, 0.92] {
        f.ring(o, r * q, 0.8, p, 0.18 * m)
    }
    for i in 0..48 {
        let d = Vec2::from_angle(TAU * i as f32 / 48. + angle);
        let (start, alpha) = if i % 2 == 0 {
            (0.62, 0.1)
        } else {
            (0.683, 0.07)
        };
        f.line(o + d * r * start, o + d * r * 0.83, 0.7, p, alpha * m);
    }
    for i in 0..12 {
        f.ring(
            o + Vec2::from_angle(TAU * i as f32 / 12. + angle) * r * 0.96,
            2.2,
            0.8,
            p,
            0.25 * m,
        )
    }
    gear(f, o, r * 0.22, 12, 6., -angle * 2.5, a, 0.72 * m, 2.1, 0.);
    jewel(f, o, 4.5, 2.5, 1.2, 0.8, m);
    for i in 0..3 {
        let pos = o + Vec2::from_angle(angle * 0.4 + TAU * i as f32 / 3.) * r * 0.52;
        gear(
            f,
            pos,
            r * 0.16,
            14,
            5.,
            -angle * 3. + i as f32 * 0.5,
            p,
            0.24 * m,
            1.7,
            0.,
        );
        jewel(f, pos, 3.5, 1.8, 1., 0.7, m)
    }
    let bal = o + vec2(0.2, -0.75) * r;
    let br = r * 0.28;
    gear(f, bal, br, 20, 7., phase * 0.1, a, 0.72 * m, 2.1, 0.1 * m);
    f.ring(bal, br * 0.52, 1.8, p, 0.32 * m);
    let spiral = |t: f32| {
        bal + Vec2::from_angle(t * TAU * 3.5 + swing * 0.6 + phase * 0.03)
            * br
            * (0.56 + 0.32 * t.powf(0.9))
    };
    let mut last = spiral(0.);
    for i in 1..=210 {
        let pt = spiral(i as f32 / 210.);
        f.line(last, pt, 0.8, a, 0.30 * m);
        last = pt;
    }
    jewel(f, bal, 3.5, 1.8, 1., 0.7, m);
    let tr = o + vec2(0.32, 0.78) * r;
    let theta = -angle * 1.4;
    let radius = r * 0.34;
    gear(f, tr, radius, 24, 7., theta, p, 0.42 * m, 1.8, 0.);
    spokes(
        f,
        tr,
        radius * 0.25,
        radius * 0.85,
        5,
        theta,
        p,
        0.32 * m,
        1.5,
    );
    for i in 1..10 {
        let y = radius * (-0.8 + 0.16 * i as f32);
        let x = ((radius * 0.8).powi(2) - y * y).max(0.).sqrt();
        let d = Vec2::from_angle(theta);
        f.line(
            tr + d.rotate(vec2(-x, y)),
            tr + d.rotate(vec2(x, y)),
            0.7,
            p,
            if i % 2 == 0 { 0.1 } else { 0.06 } * m,
        )
    }
    jewel(f, tr, 3.5, 1.8, 1., 0.7, m);
    let s = o + vec2(0.68, 0.76) * r;
    gear(f, s, r * 0.16, 15, 5., sec, a, 0.58 * m, 1.8, 0.06 * m);
    spokes(
        f,
        s,
        r * 0.16 * 0.28,
        r * 0.16 * 0.76,
        4,
        -sec,
        p,
        0.32 * m,
        1.3,
    );
    jewel(f, s, 2.8, 1.5, 0.8, 0.6, m);
    let idler = (s + tr) * 0.5 + vec2(0.04, -0.02) * r;
    gear(
        f,
        idler,
        r * 0.08,
        10,
        3.5,
        angle * 2.2,
        p,
        0.28 * m,
        1.3,
        0.,
    );
    f.ring(idler, r * 0.08 * 0.45, 0.8, p, 0.18 * m);
    let end = math::axis(r as f64, (f.size.min_element() * 0.48) as f64) as f32;
    f.line(o + vec2(r * 0.8, 0.), o + vec2(end, 0.), 2., a, 0.72 * m);
    for i in 0..8 {
        f.rect(
            o + vec2(end + i as f32 + 0.5, 0.),
            vec2(1., 7.5 - i as f32),
            0.,
            a,
            0.72 * m,
        )
    }
    let star = |i: usize| {
        bal + Vec2::from_angle(TAU * (i as f32 * 0.1 - 0.25))
            * (r * 0.13).max(14.)
            * if i % 2 == 0 { 0.45 } else { 0.23 }
    };
    for i in 0..10 {
        f.line(star(i), star(i + 1), 1.2, a, 0.62 * m)
    }
}
