//! Local path frames, weighted shot choice and the thirteen camera offsets in cameraPath.ts.
use super::math::smooth;
use crate::{lyrics::LyricSong, stage::words};
use glam::{DQuat, DVec3 as V, dvec3 as v};
use std::f64::consts::{PI, TAU};

pub(super) fn hash(s: &str) -> f64 {
    let h = s
        .encode_utf16()
        .fold(0u32, |h, u| (h * 31 + u32::from(u)) % 100000);
    h.max(1) as f64
}
pub(super) fn rand(s: f64) -> f64 {
    let n = (s * 12.9898).sin() * 43758.5453;
    n - n.floor()
}
pub(super) fn ramp(t: f64) -> f64 {
    smooth(t.clamp(0., 1.))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shot {
    Push,
    Pull,
    Orbit,
    Track,
    Crane,
    Hold,
    Swell,
    Spiral,
    Pendulum,
    Flyby,
    Arc,
    Float,
    Glide,
}
use Shot::*;
const ALL: [Shot; 13] = [
    Push, Pull, Orbit, Track, Crane, Hold, Swell, Spiral, Pendulum, Flyby, Arc, Float, Glide,
];

fn pick(song: &LyricSong, i: usize, seed: f64, intensity: i32) -> Shot {
    let lines = &song.source.lines;
    let Some(line) = lines.get(i) else {
        return Hold;
    };
    let part = line.song_part.as_deref().unwrap_or("").to_ascii_lowercase();
    let chorus = line.is_chorus
        || ["chorus", "hook", "refrain", "drop"]
            .iter()
            .any(|s| part.contains(s));
    let section = i > 0
        && (line.block_index != lines[i - 1].block_index
            || line.song_part.as_deref().unwrap_or("")
                != lines[i - 1].song_part.as_deref().unwrap_or(""));
    let words = words(song, i);
    let (mut sum, mut max, mut count) = (0., 0_f64, 0);
    for w in words.iter() {
        let dt = w.end - w.start;
        if dt > 0. {
            sum += dt;
            max = max.max(dt);
            count += 1;
        }
    }
    let mut weights: [f64; 13] = [1., 1., 1., 1., 1., 1., 0.85, 0.9, 1., 0.9, 1., 0.9, 1.];
    let mut add = |items: &[(Shot, f64)]| {
        for &(s, d) in items {
            weights[s as usize] += d;
        }
    };
    if chorus {
        add(&[
            (Orbit, 2.4),
            (Push, 1.8),
            (Spiral, 1.2),
            (Crane, 0.8),
            (Flyby, 0.6),
            (Arc, 1.),
            (Glide, 0.6),
            (Hold, -0.6),
            (Track, -0.2),
        ])
    } else {
        add(&[
            (Track, 1.1),
            (Crane, 0.9),
            (Hold, 0.9),
            (Pendulum, 0.8),
            (Float, 0.8),
            (Glide, 0.6),
            (Arc, 0.4),
        ])
    }
    if words.len() >= 8 {
        add(&[(Track, 1.6), (Pull, 1.), (Orbit, -0.4), (Push, -0.3)])
    } else if words.len() <= 3 {
        add(&[(Push, 1.4), (Orbit, 0.9), (Hold, 0.5), (Track, -0.8)])
    }
    if section {
        add(&[(Pull, 2.2), (Crane, 1.4), (Glide, 1.), (Push, -0.4)])
    }
    if max >= 1.3 {
        add(&[
            (Swell, 2.4),
            (Spiral, 1.),
            (Float, 1.2),
            (Pendulum, 0.6),
            (Orbit, 0.8),
            (Arc, 0.6),
            (Hold, 0.3),
            (Track, -0.5),
        ])
    }
    if count >= 4 && sum / count as f64 <= 0.34 {
        add(&[
            (Track, 1.4),
            (Flyby, 1.5),
            (Push, 0.8),
            (Swell, -1.6),
            (Hold, -0.8),
            (Crane, -0.4),
        ])
    }
    if intensity == 0 {
        add(&[
            (Hold, 1.4),
            (Float, 1.3),
            (Swell, 0.9),
            (Glide, 0.8),
            (Arc, 0.5),
            (Crane, 0.4),
        ]);
        for (s, m) in [
            (Orbit, 0.4),
            (Spiral, 0.35),
            (Flyby, 0.3),
            (Pendulum, 0.5),
            (Push, 0.7),
        ] {
            weights[s as usize] *= m;
        }
    } else if intensity == 2 {
        add(&[
            (Orbit, 1.3),
            (Spiral, 1.3),
            (Flyby, 1.2),
            (Pendulum, 1.),
            (Push, 0.8),
            (Arc, 0.6),
            (Crane, 0.4),
        ]);
        for (s, m) in [(Hold, 0.35), (Float, 0.55), (Swell, 0.7)] {
            weights[s as usize] *= m;
        }
    }
    let w = weights.map(|x| x.max(0.05));
    let mut a = rand(seed + i as f64 * 101. + 7.) * w.iter().sum::<f64>();
    for (k, s) in ALL.iter().enumerate() {
        a -= w[k];
        if a <= 0. {
            return *s;
        }
    }
    Hold
}

pub(super) const HERO: f64 = 5.2;
pub(super) const LIFT: f64 = 0.5;
#[derive(Clone, Copy)]
pub(super) struct Rail {
    pub origin: V,
    pub basis: DQuat,
    pub center: V,
    pub tilt: DQuat,
    pub scale: f64,
    pub look: f64,
    pub dir: f64,
    pub shot: Shot,
}
impl Rail {
    pub fn build(song: &LyricSong, seed: f64, intensity: i32, weave: f64) -> Vec<Self> {
        let n = if song.source.lines.is_empty() {
            96
        } else {
            song.source.lines.len()
        };
        let mut origin = V::ZERO;
        let choices: Vec<_> = (0..n).map(|i| pick(song, i, seed, intensity)).collect();
        (0..n)
            .map(|idx| {
                let i = idx as f64;
                let prev = &choices[idx.saturating_sub(2)..idx];
                let mut shot = choices[idx];
                if prev.contains(&shot) {
                    let len = ALL.iter().filter(|s| !prev.contains(s)).count();
                    shot = ALL
                        .into_iter()
                        .filter(|s| !prev.contains(s))
                        .nth((rand(seed + i * 53. + 19.) * len as f64) as usize)
                        .unwrap_or(Hold);
                }
                let yaw = 0.5
                    * ((i * 0.23 + seed * 0.017).sin() * 0.62
                        + (i * 0.11 + seed * 0.041 + 1.3).sin() * 0.38);
                let pitch = 0.32 * (i * 0.17 + seed * 0.029 + 0.7).sin();
                let basis = DQuat::from_rotation_y(-yaw) * DQuat::from_rotation_x(pitch);
                let r = |k: f64| rand(seed + i * 11. + k) - 0.5;
                let off = v(
                    ((i * 0.47 + seed * 0.019).sin() * 0.7 + r(2.) * 0.6) * 1.8,
                    ((i * 0.29 + seed * 0.027 + 0.9).sin() * 0.7 + r(4.) * 0.6) * 1.2,
                    0.,
                ) * weave;
                let center = origin + basis * off;
                let tilt = basis
                    * DQuat::from_rotation_y(r(7.) * 0.32 * weave)
                    * DQuat::from_rotation_z(r(6.) * 0.4 * weave);
                let rail = Self {
                    origin,
                    basis,
                    center,
                    tilt,
                    scale: 0.82 + rand(seed + i * 11. + 5.) * 0.46,
                    look: r(8.) * 2.2 * weave,
                    dir: if rand(seed + i * 7. + 3.) < 0.5 {
                        -1.
                    } else {
                        1.
                    },
                    shot,
                };
                origin -= basis * V::Z * 8.;
                rail
            })
            .collect()
    }
    pub fn ceiling(&self) -> f64 {
        [
            0.85, 0.7, 0.55, 0.85, 0.7, 0.9, 0.8, 0.5, 0.6, 0.5, 0.62, 0.78, 0.72,
        ][self.shot as usize]
    }
    pub fn offset(&self, p: f64, q: f64) -> V {
        let h = HERO;
        let d = self.dir;
        let e = ramp(p);
        let s = (PI * e).sin();
        match self.shot {
            Push => v(0., LIFT * (1.2 - 0.5 * e) + 0.15, h * (1.5 - 0.8 * e)),
            Pull => v(0., LIFT + 1.7 * e, h * (0.85 + 1.15 * e)),
            Orbit => {
                let a = d * 0.55 * (2. * e - 1.);
                v(h * a.sin(), LIFT + 0.4, h * a.cos())
            }
            Track => v(d * h * 0.34 * (PI * q).sin(), LIFT + 0.12, h * 1.06),
            Crane => v(
                0.,
                if d > 0. {
                    -1.5 + 3.9 * e
                } else {
                    2.4 - 3.8 * e
                },
                h * 1.05,
            ),
            Hold => v(0., LIFT + 0.3 * (p * PI).sin(), h),
            Swell => v(
                h * (d * 0.4 * e).sin() * 1.1,
                LIFT + 1.2 * e + 0.3,
                h * (1. + 0.35 * e),
            ),
            Spiral => v(
                h * (d * 0.7 * (2. * e - 1.)).sin() * 0.85,
                LIFT - 0.8 + 2.4 * e,
                h * (1.05 - 0.1 * e),
            ),
            Pendulum => v(d * h * 0.45 * (2. * e - 1.), LIFT + 0.9 - 0.9 * s, h * 1.02),
            Flyby => v(d * h * (0.7 - 1.4 * e), LIFT + 0.05, h * (0.78 + 0.12 * s)),
            Arc => {
                let a = d * 0.5 * s;
                v(
                    h * a.sin() * 1.3,
                    LIFT + 0.5 * s,
                    h * (1.05 + 0.12 * (1. - a.cos())),
                )
            }
            Float => v(
                d * h * 0.16 * (e * TAU).sin(),
                LIFT + 0.6 + 0.5 * (e * TAU + 1.).sin(),
                h * (1.05 + 0.06 * s),
            ),
            Glide => v(d * h * 0.22 * e, LIFT + 1.4 * e, h * (1.15 - 0.25 * e)),
        }
    }
}
