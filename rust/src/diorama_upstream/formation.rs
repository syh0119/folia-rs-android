//! Shot-specific layout, text clearance and collision rules (cameraPath and dioramaGeometry).
use super::path::{Rail, Shot, rand};
use glam::{DVec3 as V, dvec3 as v};
use std::f64::consts::{PI, TAU};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Box,
    Sphere,
    Cone,
    Torus,
}
use Family::*;
impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Box => "box",
            Sphere => "sphere",
            Cone => "cone",
            Torus => "torus",
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Cloud {
    pub family: Family,
    pub pos: V,
    pub scale: f64,
    pub stretch: f64,
    pub accent: bool,
    pub far: bool,
    pub slot: usize,
    pub visible: bool,
}
impl Cloud {
    fn radius(self) -> f64 {
        let base: f64 = match self.family {
            Box => 0.5,
            Sphere => 0.74,
            Cone => 0.68,
            Torus => 0.9,
        };
        self.scale * base.max(self.stretch * 0.55)
    }
    fn clear(&mut self) {
        let r = self.radius() * 1.44;
        let dist = self.pos.truncate().length();
        let side = if self.slot % 2 == 0 { 1. } else { -1. };
        if dist < 2.8 + r {
            let dir = if dist > 0.001 {
                self.pos.truncate() / dist
            } else {
                glam::DVec2::from_angle(side * PI * 0.16)
            };
            self.pos.x = dir.x * (2.8 + r);
            self.pos.y = dir.y * (2.8 + r);
        }
        if self.pos.y.abs() - r < 1.4 && self.pos.x.abs() - r < 5.2 {
            self.pos.x = (if self.pos.x == 0. {
                side
            } else {
                self.pos.x.signum()
            }) * (5.55 + r);
        }
    }
}
pub(super) fn build(i: usize, seed: f64, rail: Rail, prev: &[Vec<Cloud>]) -> Vec<Cloud> {
    use Shot::*;
    let rnd = |k: usize| rand(seed + i as f64 * 97. + k as f64);
    let dir = rail.dir;
    let mut specs = Vec::with_capacity(7);
    let mut add = |family, x: f64, y, z, scale, stretch, slot: Option<usize>, pair: bool| {
        for side in if pair { &[-1., 1.][..] } else { &[1.][..] } {
            let index = specs.len();
            specs.push(Cloud {
                family,
                pos: v(x * side, y, z),
                scale,
                stretch,
                slot: index,
                accent: slot.unwrap_or(index) % 2 == 1,
                far: false,
                visible: true,
            });
        }
    };
    match rail.shot {
        Orbit => {
            let r = 4.4 + rnd(1) * 0.6;
            for j in 0..6 {
                let a = j as f64 / 6. * TAU + rnd(2) * 0.6;
                add(
                    if j == 0 { Torus } else { Sphere },
                    a.cos() * r,
                    a.sin() * r,
                    0.6 + rnd(10 + j) * 1.4,
                    0.42 + rnd(20 + j) * 0.32,
                    1.,
                    None,
                    false,
                );
            }
        }
        Push => {
            let gate = 4.3 + rnd(1) * 0.5;
            for (id, d) in [-1., 1.].into_iter().enumerate() {
                add(
                    Box,
                    d * gate,
                    -0.6,
                    0.5 + rnd(id) * 0.5,
                    0.55 + rnd(2 + id) * 0.2,
                    2.8 + rnd(6 + id) * 0.8,
                    None,
                    false,
                );
                add(
                    Box,
                    d * (gate + 1.6),
                    0.6,
                    4.5 + rnd(3 + id) * 2.,
                    0.7 + rnd(4 + id) * 0.3,
                    3.4,
                    None,
                    false,
                );
            }
        }
        Track => {
            for (s, d) in [-1., 1.].into_iter().enumerate() {
                for j in 0..3 {
                    add(
                        Box,
                        d * (4.2 + rnd(s * 5 + j) * 0.4),
                        -0.4 + (rnd(s * 7 + j) - 0.5) * 0.6,
                        0.5 + j as f64 * 2.4,
                        0.5 + rnd(s * 3 + j) * 0.15,
                        2.6 + rnd(s + j) * 0.6,
                        None,
                        false,
                    );
                }
            }
        }
        Crane => {
            let r = 3.6 + rnd(1) * 0.5;
            for j in 0..5 {
                let a = PI * (0.15 + 0.7 * j as f64 / 4.);
                add(
                    Box,
                    a.cos() * r,
                    a.sin().abs() * r + 1.2,
                    0.6 + rnd(30 + j) * 0.8,
                    0.45 + rnd(40 + j) * 0.25,
                    1.4,
                    None,
                    false,
                );
            }
        }
        Swell => {
            let x = 4.2 + rnd(2) * 0.5;
            for j in 0..2 {
                let k = j as f64;
                add(
                    Box,
                    x,
                    -1.5 + k * 2.1,
                    1. + k * 1.2,
                    0.48 - k * 0.06,
                    1.45,
                    Some(j),
                    true,
                );
            }
            add(Sphere, x, 2.65, 3.4, 0.5, 1., Some(0), true);
        }
        Spiral => {
            for j in 0..7 {
                let t = j as f64 / 6.;
                let a = dir * t * PI * 2.2 + rnd(1) * 0.5;
                add(
                    Sphere,
                    a.cos() * 4.3,
                    -2.2 + t * 5.2,
                    0.5 + t * 2.2,
                    0.32 + rnd(20 + j) * 0.2,
                    1.,
                    None,
                    false,
                );
            }
        }
        Pendulum => {
            for j in 0..4 {
                add(
                    Box,
                    -3.9 + j as f64 * 2.6 + (rnd(j) - 0.5) * 0.5,
                    3. + rnd(j * 2) * 1.2,
                    0.5 + rnd(j * 3) * 1.2,
                    0.3 + rnd(j * 4) * 0.12,
                    2.2 + rnd(j * 5) * 0.8,
                    None,
                    false,
                );
            }
        }
        Flyby | Float | Glide => {
            for j in 0..3 {
                let k = j as f64;
                match rail.shot {
                    Flyby => add(
                        Box,
                        4.25 + rnd(j) * 0.25,
                        -0.45 + k * 0.45,
                        1. + k * 2.1,
                        0.42 + rnd(j * 3) * 0.1,
                        2.2,
                        Some(j),
                        true,
                    ),
                    Float => add(
                        Sphere,
                        4.1 + k * 0.85,
                        -1.2 + k * 1.35,
                        1.2 + k * 1.55,
                        0.42 + rnd(j * 4) * 0.22,
                        1.,
                        Some(j),
                        true,
                    ),
                    _ => add(
                        Box,
                        4.25 + rnd(j) * 0.3,
                        -1.5 + k * 1.7,
                        1. + k * 1.7,
                        0.46 + rnd(j * 2) * 0.12,
                        1.85,
                        Some(j),
                        true,
                    ),
                }
            }
        }
        Pull => {
            add(
                Sphere,
                5.8 + rnd(9) * 0.5,
                1.25,
                6.8 + rnd(11),
                1.25 + rnd(12) * 0.25,
                1.,
                Some(0),
                true,
            );
            add(
                Box,
                4.4,
                -1.4,
                2.2,
                0.58 + rnd(0) * 0.18,
                1.5,
                Some(1),
                true,
            );
            add(
                Cone,
                5.55,
                0.8,
                4.3,
                0.58 + rnd(4) * 0.18,
                1.,
                Some(1),
                true,
            );
        }
        Arc => {
            let r = 5.2 + rnd(1) * 0.6;
            for j in 0..5 {
                let a = (-0.5 + j as f64 / 4.) * 1.5 * dir;
                add(
                    if j == 2 { Torus } else { Sphere },
                    a.sin() * r,
                    0.3 + a.cos() * 0.7,
                    1. + rnd(20 + j) * 1.6,
                    0.45 + rnd(30 + j) * 0.32,
                    1.,
                    None,
                    false,
                );
            }
        }
        Hold => {
            add(
                Torus,
                5.6,
                1.55,
                7.2 + rnd(1),
                1.05 + rnd(2) * 0.2,
                1.,
                Some(0),
                true,
            );
            add(
                Sphere,
                4.45,
                -1.1,
                2.1 + rnd(4),
                0.58 + rnd(5) * 0.16,
                1.,
                Some(1),
                true,
            );
        }
    }
    for s in &mut specs {
        s.clear()
    }
    for _ in 0..6 {
        // Each displacement changes the next pair's distance.
        for j in 0..specs.len() {
            let (left, right) = specs.split_at_mut(j + 1);
            let a = &mut left[j];
            for b in right {
                let min = (a.radius() + b.radius()) * 1.3;
                let mut d = b.pos - a.pos;
                if d.length() >= min {
                    continue;
                }
                if d.length() < 0.001 {
                    d = v(1., 0.5, 0.25);
                }
                let push = d * ((min - d.length()) * 0.5 / d.length());
                a.pos -= push;
                b.pos += push;
            }
        }
    }
    for s in &mut specs {
        s.pos.z = s.pos.z.max(1.);
        s.clear();
        s.far = s.pos.z > 3.5;
        s.pos = rail.center + rail.basis * v(s.pos.x, s.pos.y, -s.pos.z);
        s.visible =
            !prev.iter().rev().take(2).flatten().any(|a| {
                a.pos.distance(s.pos) < ((a.radius() + s.radius()) * 1.44 * 1.18).max(1.8)
            });
    }
    specs
}
