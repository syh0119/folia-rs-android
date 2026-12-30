//! 浮名 · VisualizerFume (Folia 0.8.6). Native article, printing press and tracked camera.
mod background;
mod camera;
mod layout;
mod timing;
use crate::stage::{Frame, cjk, ease, out};
use camera::Camera;
use glam::{Vec2, vec2};
use layout::{Block, Paper};

#[derive(Default)]
pub struct Fume {
    key: Option<(u64, Vec2, f32, bool, bool, bool)>,
    paper: Option<Paper>,
    camera: Camera,
    shapes: Vec<background::Shape>,
}
impl Fume {
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        let opt = f.options;
        let key = (
            f.song.revision,
            f.size,
            opt.font_scale,
            opt.serif,
            opt.bold,
            opt.daylight,
        );
        if self.key != Some(key) {
            let paper = Paper::build(f);
            self.shapes = background::build(&paper, f);
            self.paper = Some(paper);
            self.camera = Camera::default();
            self.key = Some(key);
        }
        let Some(paper) = self.paper.as_ref() else {
            return;
        };
        self.camera.step(f, paper);
        let view = self.camera.view;
        background::draw(f, paper, view, &self.shapes);
        for block in &paper.blocks {
            let origin = f.size * 0.5 + (block.pos - view.truncate()) * view.z;
            if (origin + block.size * view.z).min_element() < -180.
                || (origin - f.size).max_element() > 180.
            {
                continue;
            }
            block.draw(f, origin, view.z);
        }
    }
}

impl Block {
    fn draw(&self, f: &mut Frame<'_>, origin: Vec2, z: f32) {
        let line = &f.song.source.lines[self.index];
        let t = f.seconds();
        let cutoff = f
            .song
            .source_timing
            .get(self.index)
            .and_then(|r| r.next)
            .or_else(|| f.song.source.lines.get(self.index + 1).map(|l| l.start))
            .map_or(self.render_end, |next| next.min(self.render_end));
        let duration = (self.render_end - line.start).max(0.18);
        let choose = |hero: f32, body: f32| if self.hero { hero } else { body };
        let trail = (duration * choose(0.42, 0.52) as f64).clamp(0.45, 1.45);
        let waiting = choose(0.06, 0.035);
        let active = choose(0.985, 0.92);
        let passed = choose(0.74, 0.58);
        let (boost, base) = match f.options.intensity {
            0 => (0.72, 0.35),
            2 => (1.15, 0.95),
            _ => (0.92, 0.62),
        };
        let px = self.px * z;
        let printed = self.progress(line, t, true) as usize;
        let visual = |start: f64, len: f64| timing::visual(start, len, t, cutoff) as f32;
        let pal = f.palette;
        let live = t >= line.start && t <= cutoff;
        let env = visual(line.start, duration);
        let env = if env <= 0.8 {
            out(env / 0.8)
        } else {
            1. - ((env - 0.8) / 0.2).powi(3)
        };
        let glow_alpha = choose(0.16, 0.12) + env * choose(0.26, 0.2);
        let glow_blur = choose(12., 8.) + env * self.px * choose(0.7, 0.52);
        for row in &self.rows {
            let pos = origin
                + (row.pos + vec2(0., self.lh * if cjk(&line.text) { 0.52 } else { 0.5 })) * z;
            if live {
                for glyph in &row.text.glyphs {
                    let pen = pos + vec2(glyph.x * px, 0.);
                    glyph.draw(f, pen, px, 0., pal.accent, glow_alpha);
                    glyph.shadow(
                        f,
                        pen,
                        px,
                        pal.accent,
                        glow_alpha * glow_alpha * 1.35,
                        glow_blur,
                    );
                }
            }
            for glyph in &row.text.glyphs {
                let i = row.start + glyph.i;
                let pen = pos + vec2(glyph.x * px, 0.);
                let mut color = pal.primary;
                let mut alpha = if t >= line.end || i < printed {
                    active
                } else if printed > 0 && i == printed && t < cutoff {
                    0.82
                } else {
                    waiting
                };
                let mut shadow = None;
                if t < line.start {
                    alpha = waiting;
                } else if t >= self.render_end + trail {
                    alpha = passed;
                    shadow = Some((color, 0.1, (2. + self.px * 0.1) * 0.65 * base));
                } else if let Some(range) =
                    self.ranges.get(self.ranges.partition_point(|r| r.end <= i))
                {
                    let count = (range.end - range.first).max(1) as f64;
                    let offset = (i - range.first) as f64;
                    let word_duration = (range.until - range.start).max(0.08);
                    let each = word_duration / count;
                    let j = (i - range.first).min(range.starts.len().saturating_sub(1));
                    let (start, end, raw) = if let Some(&s) = range.starts.get(j) {
                        let end = range.ends[j];
                        (s, end, (t - s) / (end - s).max(0.001))
                    } else {
                        (
                            range.start + offset / count * word_duration,
                            range.start + (offset + 1.) / count * word_duration,
                            ((t - range.start) / word_duration).clamp(0., 1.) * count - offset,
                        )
                    };
                    let trail_start = start + (end - start).max(0.001) * 0.18;
                    let progress = out((raw + 0.16) as f32);
                    let phase = visual(trail_start, trail).powf(1.35);
                    if t >= cutoff || (t >= range.start && t > trail_start) {
                        alpha = active + (passed - active) * phase;
                        color = range.color.lerp(pal.primary, 0.18 + 0.82 * phase);
                        shadow = Some((
                            range.color.lerp(pal.primary, 0.55 + 0.45 * phase),
                            0.1 + (1. - phase) * 0.16,
                            (2. + self.px * 0.1) * (1. - phase * 0.35) * base,
                        ));
                    } else if t < range.start {
                        alpha = waiting;
                    } else {
                        alpha = waiting + (active - waiting) * progress;
                        color = pal.primary.lerp(range.color, 0.22 + 0.78 * progress);
                        shadow = Some((
                            range.color,
                            0.4 + 0.44 * progress,
                            (4. + self.px * 0.22) * progress * boost,
                        ));
                    }
                    if !self.graphemes[i].trim().is_empty() {
                        let lead = (each.max(0.04) * 0.86)
                            .min(duration * 0.16)
                            .clamp(0.055, choose(0.2, 0.16) as f64);
                        let window = visual(trail_start - lead, lead * 1.42);
                        if window > 0. && window < 1. {
                            let fade = ease(visual(trail_start, lead * 0.42));
                            let drop = out(visual(trail_start - lead, lead));
                            let pulse = if fade <= 0. {
                                0.18 + 0.82 * drop.powf(0.78)
                            } else {
                                (1. - fade).powf(1.2)
                            };
                            let advance = px * glyph.advance;
                            let width = (advance * 0.88)
                                .max(px * if cjk(&self.graphemes[i]) { 0.56 } else { 0.38 })
                                + px * choose(0.18, 0.12);
                            let size = vec2(width, px * choose(0.72, 0.62));
                            let p = pen
                                + vec2(
                                    advance * 0.5,
                                    -px * 0.38 - self.lh * z * choose(0.24, 0.2) * (1. - drop),
                                );
                            let a = pulse * choose(0.82, 0.72);
                            f.glow(
                                p,
                                size,
                                0.,
                                (8. + self.px * 0.24) * pulse * boost,
                                range.color,
                                0.56 * pulse * a,
                            );
                            f.rect(p, size, 0., range.color, a);
                        }
                    }
                }
                if let Some((col, a, blur)) = shadow {
                    glyph.shadow(f, pen, px, col, a * alpha, blur);
                }
                glyph.draw(f, pen, px, 0., color, alpha);
            }
        }
    }
}
