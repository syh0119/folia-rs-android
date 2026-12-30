//! 时计 · Pendolo 0.8.6, default flat projection. The subtitle rotates with its parent line.
mod clock;
mod math;
use crate::stage::{Cue, Frame, Text, timeline};
use glam::{Vec2, vec2};
use std::f32::consts::{PI, TAU};
const STEP: f32 = 100. * PI / 180. / 8.;
const ACTIVE: f32 = 1.25;
#[derive(Default)]
pub struct Pendolo {
    key: Option<(u64, Vec2, f32, bool, bool, bool, bool, i32)>,
    items: Vec<Item>,
    motion: Motion,
}
#[derive(Default)]
struct Motion {
    rev: u64,
    last: f32,
    wheel: f32,
    velocity: f32,
    phase: f32,
    bass: f32,
    sec: f32,
    speed: f32,
}
impl Motion {
    fn step(&mut self, f: &Frame<'_>, target: f32) {
        let dt = f.time - self.last;
        let reset = self.rev != f.song.revision || !(0.0..=0.35).contains(&dt);
        if !reset && dt == 0. {
            return;
        }
        let (speed, response, k, d): (f32, f32, f32, f32) = match f.options.intensity {
            0 => (0.72, 0.62, 0.72, 1.2),
            2 => (1.3, 1.38, 1.3, 0.84),
            _ => (1., 1., 1., 1.),
        };
        let raw = math::bass(f.audio.bass as f64) as f32;
        if reset {
            // A seek has no audio history. Warm up the escapement with the current sample.
            let origin = (f.time.floor() - 2.).max(0.);
            *self = Self {
                rev: f.song.revision,
                last: origin,
                wheel: target,
                // Sum the exponential bass smoothing over the skipped, constant-input frames.
                phase: {
                    let decay = 1. - 0.12 * response;
                    let correction =
                        (0.15 - raw) * decay * (1. - decay.powf(origin * 60.)) / (1. - decay) / 60.;
                    (origin * 2.8 + (origin * raw + correction) * 3.5 * response) * speed
                },
                bass: if origin > 0. { raw } else { 0.15 },
                sec: origin * TAU / 15.,
                ..Self::default()
            };
        }
        let span = f.time - self.last;
        let n = (span * 60.).round().clamp(1., 180.) as usize;
        let h = span / n as f32;
        for j in 1..=n {
            let now = self.last + h * j as f32;
            self.bass += (raw - self.bass) * (0.12 * response).min(0.24);
            self.phase += h * (2.8 + self.bass * 3.5 * response) * speed;
            self.speed += (now.floor() * TAU / 15. - self.sec) * 92. * k * h;
            self.speed *= (-13. * d * h).exp();
            self.sec += h * self.speed;
            self.velocity += ((target - self.wheel) * 360. * k - self.velocity * 20. * d) * h / 0.8;
            self.wheel += self.velocity * h;
        }
        self.last = f.time;
    }
}
struct Item {
    angle: f32,
    scale: f32,
    opacity: f32,
    focal: bool,
    chorus: bool,
    px: f32,
    lh: f32,
    sub_px: f32,
    rows: Vec<(usize, Text)>,
    subs: Vec<(usize, Text)>,
    cues: Vec<Cue>,
}
impl Pendolo {
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        let lines = &f.song.source.lines;
        if lines.is_empty() {
            return;
        }
        let t = f.seconds();
        let count = lines.partition_point(|l| l.start <= t);
        let ix = count.saturating_sub(1);
        let end = |i: usize| crate::stage::render_end(f.song, i);
        let active = if count > 0 && t <= end(ix) {
            ix as i32
        } else {
            -1
        };
        let target = math::anchor(
            lines.len() as f64,
            active as f64,
            ix as f64,
            count > 0,
            t,
            end(lines.len() - 1),
        ) as f32;
        self.motion.step(f, target);
        let m = &self.motion;
        let (amp, response) = match f.options.intensity {
            0 => (0.58, 0.62),
            2 => (1.42, 1.38),
            _ => (1., 1.),
        };
        clock::draw(
            f,
            m.wheel * STEP,
            m.phase,
            m.phase.sin() * (0.15 + m.bass * 0.70 * response) * amp,
            m.sec,
        );
        let o = f.options;
        let key = (
            f.song.revision,
            f.size,
            o.font_scale,
            o.serif,
            o.bold,
            o.daylight,
            o.translation,
            (target * 2.) as i32,
        );
        let r = f.size.min_element() * 0.48;
        if self.key != Some(key) {
            let max_width = (f.size.x * 0.46)
                .min(f.size.x - f.size.min_element() * 0.42 - 48.)
                .max(140.);
            let start = ix.saturating_sub(8);
            let stop = (ix + 9).min(lines.len());
            let mut heights = Vec::new();
            self.items.clear();
            for i in start..stop {
                let l = &lines[i];
                let focal = i as i32 == active;
                let distance = (i as f32 - target).abs();
                let scale = if focal {
                    ACTIVE
                } else {
                    (1. - distance * 0.08).max(0.7)
                };
                let tr = l
                    .translation
                    .as_deref()
                    .filter(|s| o.translation && s.chars().any(char::is_alphanumeric));
                let mut build = |focus: bool, z: f32| {
                    let px = (o.font_scale * if focus { 28. } else { 22. }).round();
                    let lh = if focus { (px * 1.2).round() } else { px * 1.5 };
                    let rows = Text::wrap(f.atlas, &l.text, o.serif, 400, max_width / z / px);
                    let sub_px = if focus { 16. } else { 12. };
                    let subs = tr.map_or_else(Vec::new, |s| {
                        Text::wrap(f.atlas, s, o.serif, 500, max_width / z / sub_px)
                    });
                    let height = lh * rows.len() as f32
                        + if tr.is_some() {
                            sub_px * (0.25 + 1.5 * subs.len() as f32)
                        } else {
                            0.
                        };
                    (height, px, lh, rows, sub_px, subs)
                };
                let reserve = build(true, ACTIVE);
                heights.push(reserve.0 * ACTIVE);
                let (_, px, lh, rows, sub_px, subs) =
                    if focal { reserve } else { build(false, scale) };
                let angle = (i as f32 - target) * STEP;
                let color = f
                    .palette
                    .primary
                    .lerp(f.palette.accent, if l.is_chorus { 0.58 } else { 0.32 });
                let cues = if focal {
                    timeline(f.song, i, color)
                } else {
                    Vec::new()
                };
                self.items.push(Item {
                    angle,
                    scale,
                    opacity: 1. - distance * 0.18,
                    focal,
                    chorus: l.is_chorus,
                    px,
                    lh,
                    rows,
                    sub_px,
                    subs,
                    cues,
                });
            }
            if active >= 0 {
                let k = ix - start;
                let gap = |i: usize| STEP.max((heights[i] + heights[i - 1] + 24.) / (2. * r));
                for i in k + 1..self.items.len() {
                    self.items[i].angle = self.items[i - 1].angle + gap(i)
                }
                for i in (0..k).rev() {
                    self.items[i].angle = self.items[i + 1].angle - gap(i + 1)
                }
            }
            self.key = Some(key)
        }
        let delta = (target - self.motion.wheel) * STEP;
        for item in &self.items {
            if item.angle.abs() >= PI * 0.5 {
                continue;
            }
            let alpha = ((item.angle * 0.75).cos().powf(2.5) * item.opacity).max(0.12);
            let opacity = math::opacity(
                item.angle.to_degrees() as f64,
                delta.to_degrees() as f64,
                alpha as f64,
            ) as f32;
            let angle = item.angle + delta;
            let pos = vec2(0., f.size.y * 0.5) + Vec2::from_angle(angle) * r;
            item.paint(f, pos, angle * 0.35, opacity);
        }
    }
}
impl Item {
    fn paint(&self, f: &mut Frame<'_>, origin: Vec2, angle: f32, alpha: f32) {
        let dir = Vec2::from_angle(angle);
        let z = self.scale;
        let pos = |x, y| origin + dir.rotate(vec2(x, y) * z);
        let tr = self.sub_px;
        let mut y = -0.5
            * (self.lh * self.rows.len() as f32
                + if self.subs.is_empty() {
                    0.
                } else {
                    tr * (0.25 + 1.5 * self.subs.len() as f32)
                });
        let px = self.px;
        let t = f.seconds();
        for (start, row) in &self.rows {
            let mut fill = 0.;
            if self.focal {
                for (i, c) in self
                    .cues
                    .iter()
                    .skip(*start)
                    .take(row.offsets.len() - 1)
                    .enumerate()
                {
                    if t < c.start {
                        break;
                    }
                    if t <= c.end {
                        fill = row.offsets[i]
                            + (row.offsets[i + 1] - row.offsets[i])
                                * ((t - c.start) / (c.end - c.start).max(0.001)) as f32;
                        break;
                    }
                    fill = row.offsets[i + 1];
                }
            }
            for g in &row.glyphs {
                let pen = pos(
                    (g.x + if self.focal { 0. } else { 0.01 * g.i as f32 }) * px,
                    y + self.lh * 0.5,
                );
                g.draw(
                    f,
                    pen,
                    px * z,
                    angle,
                    f.palette.primary,
                    alpha * if self.focal { 0.52 } else { 0.75 },
                );
                if let Some(c) = self.cues.get(start + g.i)
                    && self.cues.get(*start).is_some_and(|c| t >= c.start)
                    && g.x < fill + 1.
                {
                    if self.chorus && g.x < fill {
                        let factor = match f.options.intensity {
                            0 => 0.72,
                            2 => 1.42,
                            _ => 1.,
                        };
                        g.shadow(
                            f,
                            pen,
                            px * z,
                            c.color,
                            0.72 * alpha,
                            (px * 0.3 * factor).round() * z,
                        );
                        g.shadow(
                            f,
                            pen,
                            px * z,
                            f.palette.accent,
                            0.28 * alpha,
                            (px * 0.62 * factor).round() * z,
                        );
                    }
                    let before = f.quads.len();
                    g.draw(f, pen, px * z, angle, c.color, alpha);
                    if let Some(q) = f.quads.get_mut(before) {
                        let edge = (fill - g.x) * px * z - (Vec2::from(q.center) - pen).dot(dir);
                        q.params = [angle, 16., edge, (px * 0.42).clamp(8., 16.) * z];
                    }
                }
            }
            y += self.lh;
        }
        y += tr * 0.25;
        for (_, row) in &self.subs {
            for g in &row.glyphs {
                g.draw(
                    f,
                    pos(g.x * tr, y + tr * 0.75),
                    tr * z,
                    angle,
                    f.palette.secondary,
                    alpha * if self.focal { 1. } else { 0.6 },
                );
            }
            y += tr * 1.5;
        }
    }
}
#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn outro_uses_render_cutoff() {
        let at = |t, end| math::anchor(1., -1., 0., true, t, end);
        let song = crate::lyrics::build_song_from_lrc(
            r#"{"lines":[{"x":"now","t":0,"d":10000,"renderHints":{"renderEndTime":12}}]}"#,
            14000,
        )
        .unwrap();
        assert_eq!(at(11., crate::stage::render_end(&song, 0)), 0.5);
        assert_eq!(at(11., 12.), 0.5);
        assert_eq!(at(12., 12.), 0.5);
        assert_eq!(at(12.001, 12.), 1.);
        assert_eq!(at(1., 0.), 1.);
    }
}
