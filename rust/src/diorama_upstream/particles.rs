//! Structured point clouds and the moving eight-line mote window.
use super::{
    Scene,
    audio::Sound,
    camera::View,
    color,
    formation::{self, Cloud, Family},
    path::{Rail, hash, ramp, rand},
    surfaces::Surface,
};
use crate::stage::Frame;
use glam::{DVec3, Vec2, Vec3, dvec3, vec3};
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
};

pub(super) struct Point {
    pos: Vec2,
    diameter: f32,
    ratio: f32,
    reaction: f32,
    col: Vec3,
    alpha: f32,
}
pub(super) struct Field {
    clouds: Vec<Vec<Cloud>>,
    surfaces: HashMap<(Family, u8), Surface>,
    motes: Vec<[DVec3; 56]>,
    phases: Vec<Vec<f32>>,
}
fn stretch_key(c: Cloud) -> u8 {
    (c.stretch * 4.).round() as u8
}
impl Field {
    pub fn new(rails: &[Rail], seed: f64, key: &str) -> Self {
        let mut clouds = Vec::new();
        let mut phases = Vec::new();
        let mut surfaces = HashMap::new();
        for (i, &rail) in rails.iter().enumerate() {
            let row = formation::build(i, seed, rail, &clouds);
            phases.push(
                row.iter()
                    .map(|&c| {
                        let k = stretch_key(c);
                        surfaces
                            .entry((c.family, k))
                            .or_insert_with(|| Surface::new(c.family, k as f32 * 0.25));
                        let name = c.family.name();
                        (rand(hash(&format!("{key}:{i}:{}:{name}|{name}", c.slot)) + 31.) * TAU)
                            as f32
                    })
                    .collect(),
            );
            clouds.push(row);
        }
        let motes = (-2..rails.len() as i32 + 5)
            .map(|i| {
                let anchor = i.clamp(0, rails.len() as i32 - 1);
                let rail = rails[anchor as usize];
                std::array::from_fn(|p| {
                    let s = seed + i as f64 * 131. + p as f64 * 17.;
                    let ring = (p / 28) as f64;
                    let r = 2.4 + ((ring + 0.35 + rand(s + 4.) * 0.3) / 2.).sqrt() * 5.2;
                    let a = rand(seed + 991.) * TAU
                        + (i as f64 + ring) * PI * (3. - 5_f64.sqrt())
                        + ((p % 28) as f64 + rand(s + 3.) - 0.5) * TAU / 28.;
                    let inverse = ((p + 1) as u32).reverse_bits() as f64 / 4294967296.;
                    let d = (inverse + (rand(s + 2.) - 0.5) / 56. - 0.5 + (i - anchor) as f64) * 8.;
                    rail.origin + rail.basis * dvec3(a.cos() * r, a.sin() * r * 0.64, -d)
                })
            })
            .collect();
        Self {
            clouds,
            surfaces,
            motes,
            phases,
        }
    }
    pub fn draw(
        &self,
        f: &mut Frame<'_>,
        view: &View,
        scene: &Scene,
        i: usize,
        sound: &Sound,
        points: &mut Vec<Point>,
    ) {
        let t = f.seconds();
        let decor = f.options.decor.clamp(0., 1.5);
        if !decor.is_finite() || decor <= 0. {
            return;
        }
        let pal = f.palette;
        let offset = dvec3(
            (t * 0.17).sin() * 0.12,
            (t * 0.11 + 1.7).sin() * 0.09,
            (t * 0.13).cos() * 0.12,
        );
        for p in self.motes[i..i + 8].iter().flatten() {
            let q = view.local(*p + offset);
            if q.z >= -0.1 || q.z <= -30. {
                continue;
            }
            let px = (0.03 * (1. + 0.42 * sound.high) * view.size.y as f64 * 0.5 / -q.z)
                .clamp(1., 26.) as f32;
            let a = (0.16 + 0.18 * sound.power) * (1. - ramp((-q.z - 12.) / 18.));
            f.rect(
                view.project(q),
                Vec2::splat(px),
                0.,
                pal.secondary.lerp(pal.accent, 0.3),
                a as f32 * decor,
            );
        }
        let flow = sound.flow as f32;
        let scatter = 1. - sound.formation;
        let formed = ramp((sound.formation / 0.45) as f64) as f32;
        if formed < 0.001 {
            return;
        }
        let classes = color::particles(pal);
        let centroid = 0.2 + sound.treble * 0.8;
        let tint = classes[1].lerp(classes[2], ramp(((centroid - 0.2) / 0.7) as f64) as f32);
        let mut visible = Vec::with_capacity(32);
        let mut spacing = 0.000025_f32;
        for row in i.saturating_sub(2)..(i + 4).min(self.clouds.len()) {
            for (c, &phase) in self.clouds[row].iter().zip(&self.phases[row]) {
                if !c.visible {
                    continue;
                }
                let surface = &self.surfaces[&(c.family, stretch_key(*c))];
                spacing = spacing.max(surface.spacing);
                let q = view.local(c.pos);
                let margin = c.scale * (c.stretch + 1.) * sound.pulse;
                if q.z > margin
                    || q.length() > 27. + margin
                    || q.x.abs() > -q.z * super::camera::tan_half() * scene.aspect + margin * 2.
                    || q.y.abs() > -q.z * super::camera::tan_half() + margin * 2.
                {
                    continue;
                }
                visible.push((c, phase, surface));
            }
        }
        let limit = std::f32::consts::FRAC_PI_2 / spacing;
        points.clear();
        let local_rot = view.inv.as_quat();
        for (c, phase, surface) in visible {
            let eye = view.local(c.pos).as_vec3();
            let spin = glam::Quat::from_rotation_y(phase);
            let sway = (flow * 0.6 + phase).sin() * 0.12 * sound.mid * surface.radius;
            let size = (c.scale * sound.pulse) as f32;
            for &(p, n) in &surface.points {
                let unit = p / surface.radius;
                let idle =
                    0.11 * (unit.x * 1.7 + flow * 0.5).sin() * (unit.z * 1.4 - flow * 0.37).cos()
                        + 0.06 * (unit.y * 2.1 - flow * 0.66).sin();
                let mut audio = if sound.count > 0 {
                    let local = spin * unit;
                    sound
                        .waves
                        .iter()
                        .map(|w| w.at(local, flow, limit))
                        .sum::<f32>()
                } else {
                    0.
                };
                let detail = (sound.treble * scene.gain as f32).min(1.)
                    * ramp(((audio.abs() - 0.06) / 0.39) as f64) as f32;
                if detail > 0. {
                    let p = unit * (0.7 * limit);
                    audio += (p.x + flow * 3.1).sin()
                        * (p.y - flow * 2.6).sin()
                        * (p.z + flow * 2.2).sin()
                        * detail
                        * 0.3;
                }
                let swell = (audio + idle).clamp(-1.6, 1.6) * 0.34 * scene.gain as f32;
                let base = vec3(p.x, p.y * c.stretch as f32, p.z);
                let dispersal = if scatter > 0.001 {
                    let hash = |x: f32| {
                        let n = x.sin() * 43758.547;
                        n - n.floor()
                    };
                    let r1 = hash(phase * 12.9898 + unit.x * 78.233);
                    let r2 = hash(phase * 39.346 + unit.y * 11.135 + 3.7);
                    let r3 = hash(r1 * 91.7 + r2 * 47.3);
                    (n * 0.75 + (vec3(r1, r2, r3) - 0.5) * 1.6).normalize_or_zero()
                        * (scatter * scatter * 1.4 * (0.55 + r3 * 0.9))
                } else {
                    Vec3::ZERO
                };
                let q = eye
                    + local_rot
                        * ((base + n * (swell * surface.radius) + Vec3::Z * sway + dispersal)
                            * size);
                if q.z >= -0.1 {
                    continue;
                }
                let dist = q.length() as f64;
                let life = (ramp((27. - dist) / 7.) * ramp((dist - 1.2) / 1.8)) as f32;
                if life <= 0.002 {
                    continue;
                }
                let d = (audio.abs() * scene.gain as f32 / 0.85).min(1.);
                let raw = (0.05 + (d.powi(3) + detail * 0.35) * 0.3) * view.focal as f32 / -q.z;
                let px = raw.clamp(1.4, 26.);
                let pos = view.project(q.as_dvec3());
                if pos.min_element() < -px || (pos - view.size).max_element() > px {
                    continue;
                }
                let a = (base.dot(vec3(0.2, 0.16, 0.13))
                    + phase * 0.05
                    + if c.accent { 0.5 } else { 0. }
                    + flow * 0.02
                    + centroid * 0.3)
                    * std::f32::consts::TAU;
                let w = [a, a - 2.094, a - 4.188].map(|x| (0.5 + 0.5 * x.cos()).powi(2));
                let col = (classes[0] * w[0] + classes[1] * w[1] + classes[2] * w[2])
                    / w.iter().sum::<f32>().max(0.001);
                let hot = (ramp(((d - 0.1) / 0.65) as f64) as f32 * 0.75 + detail * 0.3).min(1.);
                let col = color::srgb(col.lerp(tint, hot) * ((0.92 + d * 0.5) * (0.95 + d * 0.22)));
                let alpha = formed * life * ((if c.far { 0.5 } else { 0.72 }) + d * 0.28) * decor;
                let diameter = if d > 0.1 {
                    (raw * 2.745).clamp(2., 64.)
                } else {
                    px
                };
                points.push(Point {
                    pos,
                    diameter,
                    ratio: diameter / px,
                    reaction: d,
                    col,
                    alpha,
                });
            }
        }
        // Discard offscreen points before applying the instance budget. Usually
        // the full projected lattice fits. Reserve all visible text passes first.
        let reserve = scene.lines[i.saturating_sub(2)..(i + 4).min(scene.lines.len())]
            .iter()
            .map(|row| row.text.glyphs.len())
            .sum::<usize>()
            + 2 * scene.lines[i].text.glyphs.len();
        let budget = crate::quad::MAX_QUADS.saturating_sub(reserve + f.quads.len() + 1);
        let count = points.len().min(budget);
        for k in 0..count {
            let p = &points[k * points.len() / count];
            f.push(
                p.pos,
                Vec2::splat(p.diameter * 0.5),
                [0.; 4],
                p.col,
                p.alpha,
                [0., 22., p.ratio, p.reaction],
            );
        }
    }
}
