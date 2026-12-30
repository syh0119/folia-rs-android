//! FumeBackground.ts draws the article's own parallax layer even when the shell geometry is disabled.
use super::{layout::Paper, timing::seed};
use crate::stage::Frame;
use glam::{Vec2, Vec3, vec2};
use std::f32::consts::PI;

pub(super) struct Shape {
    kind: usize,
    center: Vec2,
    size: f32,
    rotation: f32,
    speed: f32,
    stroke: f32,
    opacity: f32,
    accent: bool,
    depth: f32,
    gap: [f32; 2],
    band: usize,
}
pub(super) fn build(p: &Paper, f: &Frame<'_>) -> Vec<Shape> {
    let world = p.world.max(f.size * 1.2);
    let base = (f.size.min_element() * 0.72).clamp(320., 760.);
    let (count, sparks) = if world.x > world.y { (8, 12) } else { (7, 9) };
    let cols = (sparks as f32 * world.x / world.y).sqrt().ceil() as usize;
    let rows = (sparks as f32 / cols as f32).ceil();
    let mut shapes = Vec::new();
    for index in 0..count + sparks {
        let spark = index >= count;
        let i = if spark { index - count } else { index };
        let tag = if spark { "spark:" } else { "" };
        let key = format!(
            "{}:{}:{}:{tag}{i}",
            f.song.sonnet_seed.as_deref().unwrap_or("fume"),
            f.palette.name,
            p.world_key
        );
        let r = |tail: &str| seed(format!("{key}:{tail}")) as f32;
        let range = |tail, a: f32, b: f32| a + (b - a) * r(tail);
        let size = base
            * if spark {
                range("size", 0.1, 0.24)
            } else {
                range("size", 0.82, 1.36)
            };
        let lo = p.margin;
        let hi = world - lo;
        let d = Vec2::splat(size * 0.12);
        let center = if spark {
            let cell = world * vec2(0.6, 0.64) / vec2(cols as f32, rows);
            world * vec2(0.2, 0.18)
                + cell
                    * vec2(
                        (i % cols) as f32 + range("jitter-x", 0.18, 0.82),
                        (i / cols) as f32 + range("jitter-y", 0.18, 0.82),
                    )
        } else if r("inside-chance") < 0.22 {
            lo + d + (hi - lo - 2. * d) * vec2(r("inside-x"), r("inside-y"))
        } else {
            let side = (r("side") * 4.) as usize;
            let extra = size
                * vec2(
                    range("overflow-x", 0.16, 0.24),
                    range("overflow-y", 0.16, 0.24),
                );
            let at = lo - d
                + (hi - lo + 2. * d) * vec2(r("x"), r("y"))
                + size
                    * vec2(
                        range("span-jitter-x", -0.18, 0.18),
                        range("span-jitter-y", -0.18, 0.18),
                    );
            match side {
                0 => vec2(lo.x - extra.x, at.y),
                1 => vec2(hi.x + extra.x, at.y),
                2 => vec2(at.x, lo.y - extra.y),
                _ => vec2(at.x, hi.y + extra.y),
            }
        }
        .clamp(Vec2::ZERO, world);
        shapes.push(Shape {
            kind: if spark { 3 } else { i % 3 },
            center,
            size,
            rotation: range("rotation", -PI, PI) * if spark { 1. } else { 0.2 },
            speed: range("rotation-speed", -0.18, 0.18) * if spark { 1. } else { 0.25 },
            stroke: if spark {
                range("stroke-width", 0.75, 1.7)
            } else {
                range("stroke-width", 0.25, 2.1)
            },
            opacity: if spark {
                range("opacity", 0.08, 0.22)
            } else {
                range("opacity", 0.01, 0.16)
            },
            accent: r("color") > 0.5,
            depth: r("depth"),
            gap: [
                range("gap-start", -PI, PI),
                range("gap-size", PI * 0.12, PI * 0.24),
            ],
            band: i % 5,
        });
    }
    shapes.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    shapes
}

pub(super) fn draw(f: &mut Frame<'_>, paper: &Paper, view: Vec3, shapes: &[Shape]) {
    let center = paper.world.max(f.size * 1.2) * 0.5;
    let cam = center + (view.truncate() - center) * vec2(0.9, 0.74)
        - vec2(0., (f.size.y * 0.22 / view.z).clamp(48., 180.));
    let scale = (view.z * 0.94).clamp(0.22, 2.24);
    let levels = [
        f.audio.treble,
        f.audio.vocal,
        f.audio.mid,
        f.audio.treble,
        f.audio.low_mid,
    ];
    for s in shapes {
        let pos = f.size * 0.5
            + (s.center + (cam - center) * (0.42 - 0.58 * s.depth) * 0.72 - cam) * scale;
        let audio = ((levels[s.band] - 10.) / 190.).clamp(0., 1.);
        let a = s.opacity * f.options.decor.clamp(0., 2.);
        let rot = s.rotation + s.speed * f.time;
        let w = s.stroke * scale;
        let size = s.size * scale;
        let color = if s.accent {
            f.palette.accent
        } else {
            f.palette.secondary
        };
        if s.kind == 3 {
            let factor = 0.95 + 0.5 * audio;
            let extent = size * factor;
            let alpha = (a * (0.85 + 0.7 * audio)).min(0.42);
            // One closed mitered path. Independent line quads double-blend each tip.
            let sigma = 5. * factor;
            f.push(
                pos,
                Vec2::splat(extent * 0.5 + w * 1.6 + 3. * sigma),
                [extent, sigma, a * (0.85 + 0.7 * audio) * 0.75, 0.],
                color,
                alpha,
                [rot, 15., w, 0.],
            );
            continue;
        }
        for (stroke, alpha) in [
            ((s.stroke * 0.28).max(0.14) * scale, a * 0.56),
            ((s.stroke * 0.92).max(0.78) * scale, a),
        ] {
            let radius = size * 0.5;
            f.push(
                pos,
                Vec2::splat(radius + 1. + stroke * 0.5),
                f.palette.accent.extend(radius).into(),
                f.palette.secondary,
                alpha.min(0.42),
                [rot, 12. + s.kind as f32, s.gap[0], s.gap[1]],
            );
        }
    }
}
