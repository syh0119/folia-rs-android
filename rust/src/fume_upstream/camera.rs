//! fumeCamera and fumeCameraStep. Motion is driven by playback so a paused frame is stable.
use super::{
    layout::{Block, Paper},
    timing,
};
use crate::stage::{Frame, ease, out};
use folia_lyrics::{RenderHints, Transition};
use glam::{Vec2, Vec3, vec2};

impl Block {
    pub fn progress(&self, line: &folia_core::Line, t: f64, stepped: bool) -> f32 {
        let len = self.graphemes.len() as f64;
        if t < line.start {
            return 0.;
        }
        if t >= line.end {
            return len as f32;
        }
        if self.ranges.is_empty() {
            let p = ((t - line.start) / (line.end - line.start).max(0.12)).clamp(0., 1.) * len;
            return if stepped && p > 0. {
                (p + 1.).floor().min(len)
            } else {
                p
            } as f32;
        }
        let mut total = 0.;
        for range in &self.ranges {
            if t < range.start {
                break;
            }
            let n = (range.end - range.first) as f64;
            let part = if stepped {
                timing::timed_printed(range.start, range.until, n, t, &range.starts)
            } else if range.until <= range.start {
                n
            } else {
                ((t - range.start) / (range.until - range.start).max(0.08)).clamp(0., 1.) * n
            };
            total = range.first as f64 + part;
            if part < n {
                break;
            }
        }
        total.min(len) as f32
    }
    fn focus(&self, p: f32) -> Vec2 {
        let i = self
            .rows
            .iter()
            .position(|r| p <= r.end as f32)
            .unwrap_or(self.rows.len() - 1);
        let row = &self.rows[i];
        let point = |i: usize, t: f32| {
            let r = &self.rows[i];
            let offsets = &r.text.offsets;
            let q = (t - r.start as f32).clamp(0., (offsets.len() - 1) as f32);
            let x = offsets[q as usize];
            let x = x + (offsets.get(q as usize + 1).copied().unwrap_or(x) - x) * q.fract();
            self.pos + r.pos + vec2(x * self.px, self.lh * 0.5)
        };
        let current = point(i, p);
        if i > 0 && p < row.start as f32 + 0.7 {
            current.lerp(
                point(i - 1, row.start as f32),
                ease(1. - (p - row.start as f32) / 0.7),
            )
        } else if i + 1 < self.rows.len() && p > row.end as f32 - 0.7 {
            current.lerp(
                point(i + 1, row.end as f32),
                ease(1. - (row.end as f32 - p) / 0.7),
            )
        } else {
            current
        }
    }
}
fn duration(line: &folia_core::Line) -> f32 {
    let hints = RenderHints::of(line);
    let phase = hints.phases(line);
    (match hints.transition {
        Transition::None => ((line.end - line.start).max(0.08) * 0.34).clamp(0.04, 0.075),
        Transition::Fast => (phase.enter * 0.5 + phase.exit * 0.12).clamp(0.055, 0.095),
        Transition::Normal => (phase.enter * 0.44 + phase.hold * 0.22).clamp(0.075, 0.13),
    }) as f32
}
#[derive(Default)]
pub(super) struct Camera {
    pub view: Vec3,
    focus: Vec3,
    velocity: Vec3,
    from: Vec3,
    waypoint: Option<Vec3>,
    direct: bool,
    target: Option<usize>,
    start: f32,
    duration: f32,
    last: Option<f32>,
}
impl Camera {
    pub fn step(&mut self, f: &Frame<'_>, paper: &Paper) {
        let t = f.time;
        if self.last == Some(t) {
            return;
        }
        let delta = self.last.map_or(1., |v| t - v);
        let jump = !(0.0..=0.25).contains(&delta);
        let dt = delta.clamp(1. / 240., 0.05);
        self.last = Some(t);
        let short = f.size.min_element();
        let overview = t >= paper.end_shot;
        let lines = &f.song.source.lines;
        let i = folia_lyrics::active_line(lines, f.seconds());
        let Some(b) = paper
            .blocks
            .iter()
            .find(|b| Some(b.index) == i)
            .or_else(|| {
                paper
                    .blocks
                    .iter()
                    .filter(|b| b.progress(&lines[b.index], f.seconds(), true) > 0.)
                    .max_by_key(|b| b.index)
            })
            .or_else(|| paper.blocks.iter().min_by_key(|b| b.index))
        else {
            self.view = (paper.world * 0.5).extend(1.18);
            return;
        };
        let line = &lines[b.index];
        let progress = b.progress(line, f.seconds(), false);
        let key = if overview { usize::MAX } else { b.index };
        let retarget = self.target != Some(key) || jump;
        if retarget {
            self.target = Some(key);
            self.start = t;
            self.duration = if overview {
                (short / 1500.).clamp(0.38, 0.58)
            } else {
                duration(line)
            };
            self.from = self.view;
            self.waypoint = None;
        }
        let phase = if jump {
            1.
        } else {
            ((t - self.start) / self.duration).clamp(0., 1.)
        };
        let boost = 1. - out(phase);
        let mut goal = if overview {
            paper.overview
        } else {
            let loc = b.focus(progress).lerp(b.focus(0.), boost.powf(0.58));
            loc.extend(timing::scale(f.size.y as f64, f.size.x as f64, b.lh as f64) as f32)
        };
        let (distance, period, amount) = match f.options.intensity {
            0 => (14., 8.5, 0.008),
            2 => (24., 5.8, 0.014),
            _ => (18., 7., 0.011),
        };
        let a = t / period * std::f32::consts::TAU;
        let atten = if overview { 0.36 } else { 1. };
        goal.x -= (a * 0.74 + 0.8).sin() * distance * 0.34 * f.options.motion / goal.z;
        goal.y -=
            (a.sin() + (a * 0.5 + 1.1).sin() * 0.22) * distance * atten * f.options.motion / goal.z;
        goal.z =
            (goal.z * (1. + (a + 0.9).sin() * amount * atten * f.options.motion)).clamp(0.22, 2.24);
        if jump {
            // A hard seek must not fly across the intervening lyrics.
            self.start = t - self.duration;
            self.view = goal;
            self.focus = goal;
            self.velocity = Vec3::ZERO;
            self.direct = false;
            return;
        }
        let distance = self.view.truncate().distance(goal.truncate());
        if retarget {
            let scale = self.from.z.max(goal.z);
            let screens = distance * scale.max(paper.overview.z) / short;
            self.direct = distance * scale >= short * 0.42;
            if !overview && screens >= 2.75 {
                let strength = ((screens - 2.75) / 3.4).clamp(0., 1.);
                let mid = self
                    .from
                    .lerp(goal, 0.5)
                    .lerp(paper.overview, 0.18 + 0.24 * strength);
                let z = (scale * (0.62 - 0.22 * strength))
                    .max(paper.overview.z * (1.85 - 0.30 * strength))
                    .clamp(0.22, (scale * 0.92).max(0.22));
                self.waypoint = Some(mid.truncate().extend(z));
                self.duration = self
                    .duration
                    .max((0.26 + screens / 5.5 * 0.28).clamp(0.3, 0.68));
            }
        }
        if (self.direct || self.waypoint.is_some()) && phase < 1. {
            let rate = if let Some(mid) = self.waypoint {
                let p = out(phase);
                self.focus = self.from.lerp(mid, p).lerp(mid.lerp(goal, p), p);
                22. - 9.5 * phase
            } else {
                self.focus = self.from.lerp(goal, ease(phase));
                17.5 - 7. * phase
            };
            self.view = self.view.lerp(self.focus, 1. - (-dt * rate).exp());
            self.velocity *= Vec3::new(0.72, 0.72, 0.68);
        } else {
            let mix = |x: f32, y: f32| x + (y - x) * boost;
            let rate = mix(11.2, (4.8 / self.duration.max(0.05)).clamp(20., 54.));
            let filter =
                Vec2::splat(1. - (-dt * rate).exp()).extend(1. - (-dt * mix(5.4, 12.8)).exp());
            self.focus += (goal - self.focus) * filter;
            let k = mix(
                208.,
                (15.8 / (self.duration * self.duration).max(0.0064)).clamp(260., 780.),
            );
            let damp = mix(24., (k.sqrt() * 1.36).clamp(24., 40.));
            let max = mix(
                1320.,
                (distance / (self.duration * 0.28).max(0.028)).clamp(2600., 8800.),
            );
            let limits = Vec2::splat(max).extend(1.6);
            let accel = (self.focus - self.view) * Vec2::splat(k).extend(mix(54., 108.))
                - self.velocity * Vec2::splat(damp).extend(mix(13.5, 21.));
            self.velocity = (self.velocity + accel * dt).clamp(-limits, limits);
            self.view += self.velocity * dt;
        }
        self.view.z = self.view.z.clamp(0.22, 2.24);
    }
}
