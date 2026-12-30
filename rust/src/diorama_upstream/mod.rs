//! 镜台 / Diorama. Folia dee99ca4. The rail and the lyric planes are in
//! world space. Only the projected glyph and point instances enter the shared pass.
mod audio;
mod camera;
mod color;
mod formation;
mod math;
mod particles;
mod path;
mod surfaces;
#[cfg(test)]
mod tests;
use crate::{
    fonts::classic::EM,
    stage::{Cue, Frame, Text, timeline, words},
};
use audio::Sound;
use camera::{Camera, View};
use glam::{DVec3 as V, Vec2, Vec3, vec2};
use particles::Field;
use path::{Rail, ramp};
use unicode_segmentation::UnicodeSegmentation;

// Only an explicit empty timed payload with a known duration denotes an
// instrumental. A missing or malformed stream must not start a synthetic song.
pub(crate) fn instrumental(payload: &str, duration_ms: u64) -> Option<crate::lyrics::LyricSong> {
    if duration_ms == 0 || !payload.trim_start().starts_with('{') {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(payload).ok()?;
    if !json["lines"].as_array()?.is_empty() {
        return None;
    }
    let lines = (0..96)
        .map(|i| {
            let block = i / 4;
            let is_chorus = block % 3 == 2;
            folia_core::Line {
                start: i as f64 * 5.,
                end: (i + 1) as f64 * 5.,
                is_chorus,
                block_index: Some(block),
                song_part: Some(if is_chorus { "chorus" } else { "verse" }.to_owned()),
                ..Default::default()
            }
        })
        .collect();
    Some(crate::lyrics::LyricSong {
        revision: crate::lyrics::revision(),
        duration: duration_ms as f32 / 1000.,
        sonnet_seed: json["sonnetSeed"]
            .as_str()
            .filter(|s| s.len() <= 1024)
            .map(str::to_owned),
        source: folia_core::Lyrics {
            lines,
            ..Default::default()
        },
        source_timing: vec![],
        row_starts: vec![],
        classic_word_colors: vec![],
        miro_transparent: false,
        lines: vec![],
    })
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    revision: u64,
    size: Vec2,
    font: f32,
    serif: bool,
    bold: bool,
    intensity: i32,
}
struct Row {
    start: f64,
    end: f64,
    interlude: bool,
    rtl: bool,
    width: f64,
    em: f64,
    text: Text,
    cues: Vec<Cue>,
    units: Vec<Unit>,
}
#[derive(Clone, Copy)]
struct Unit {
    start: f64,
    end: f64,
    center: f32,
    color: Vec3,
}
fn single(g: &str) -> bool {
    g.chars().any(|c|matches!(c as u32,0x2e80..=0x9fff|0xf900..=0xfaff|0xff66..=0xff9f|0x2022|0xb7|0x25a0..=0x25ff))
}
impl Row {
    fn new(f: &mut Frame<'_>, i: usize, scale: f64, aspect: f64) -> Self {
        let line = &f.song.source.lines[i];
        let rtl = unicode_bidi::BidiInfo::new(&line.text, None)
            .paragraphs
            .first()
            .is_some_and(|p| p.level.is_rtl());
        let mut text = Text::new(
            f.atlas,
            &line.text,
            f.options.serif,
            if f.options.bold { 700 } else { 400 },
        );
        // Chrome's Canvas middle baseline is defined by the em box, whereas
        // cosmic-text centres the font's line metrics. Keep mark offsets intact.
        if cfg!(windows) && !f.options.serif && f.options.bold {
            // Microsoft YaHei Bold, textBaseline='middle', 128 px raster.
            let correction = 0.262_084_96 - text.baseline;
            for glyph in &mut text.glyphs {
                glyph.y += correction;
            }
        }
        let cues = timeline(f.song, i, Vec3::NEG_ONE);
        let mut units = Vec::with_capacity(cues.len());
        let chars: Vec<_> = line.text.graphemes(true).collect();
        let colors = crate::miro_upstream::colors::colors(
            &line.text,
            &f.song.classic_word_colors,
            Vec3::NEG_ONE,
        );
        let mut a = 0;
        while a < cues.len() {
            let mut b = a + 1;
            if !single(chars[a]) && !chars[a].trim().is_empty() {
                while b < cues.len()
                    && cues[b].word == cues[a].word
                    && !single(chars[b])
                    && !chars[b].trim().is_empty()
                {
                    b += 1;
                }
            }
            let x = (text.offsets[a] + text.offsets[b] - text.width) * 0.5;
            let color = colors[a..b]
                .iter()
                .find(|c| c.x >= 0.)
                .copied()
                .unwrap_or(Vec3::NEG_ONE);
            units.resize(
                b,
                Unit {
                    start: cues[a].start,
                    end: cues[b - 1].end,
                    center: if rtl { -x } else { x },
                    color,
                },
            );
            a = b;
        }
        let em = 0.62
            * camera::fit(text.width as f64 * 0.62, aspect)
            * scale
            * f.options.font_scale as f64;
        Self {
            start: line.start,
            // buildLineRenderHints uses the same estimated words as the read
            // head, not the legacy parser's equal-length character spans.
            end: f
                .song
                .source_timing
                .get(i)
                .and_then(|s| s.render_end)
                .unwrap_or_else(|| match words(f.song, i) {
                    std::borrow::Cow::Borrowed(_) => folia_lyrics::RenderHints::of(line).render_end,
                    std::borrow::Cow::Owned(words) => {
                        folia_lyrics::RenderHints::of(&folia_core::Line {
                            start: line.start,
                            end: line.end,
                            words,
                            ..Default::default()
                        })
                        .render_end
                    }
                }),
            interlude: line.is_interlude(),
            rtl,
            width: text.width as f64 * em,
            em,
            text,
            cues,
            units,
        }
    }
    fn revealed(&self, t: f64) -> f64 {
        if self.cues.is_empty() {
            return 0.;
        }
        if t >= self.end {
            return 1.;
        }
        if t <= self.start {
            return 0.;
        }
        let mut n = 0.;
        for u in &self.cues {
            if t >= u.end {
                n += 1.;
            } else {
                n += ((t - u.start) / (u.end - u.start).max(0.001)).clamp(0., 1.);
                break;
            }
        }
        n / self.cues.len() as f64
    }
}
struct Scene {
    key: Key,
    identity: String,
    lines: Vec<Row>,
    rails: Vec<Rail>,
    field: Field,
    seed: f64,
    aspect: f64,
    motion: f64,
    smooth: f64,
    drift: f64,
    gain: f64,
}
impl Scene {
    fn build(f: &mut Frame<'_>, key: Key) -> Self {
        let (motion, drift, smooth, gain, weave) = match key.intensity {
            0 => (0.6, 0.4, 0.56, 0.5, 0.5),
            2 => (1.35, 0.85, 0.33, 1.35, 1.35),
            _ => (1., 0.62, 0.42, 1., 1.),
        };
        let identity = f.song.sonnet_seed.as_deref().unwrap_or("diorama");
        let seed = path::hash(identity);
        let rails = Rail::build(f.song, seed, key.intensity, weave);
        let field = Field::new(&rails, seed, identity);
        let aspect = key.size.x as f64 / key.size.y as f64;
        let lines = rails
            .iter()
            .enumerate()
            .map(|(i, r)| Row::new(f, i, r.scale, aspect))
            .collect();
        Self {
            key,
            identity: identity.to_owned(),
            lines,
            rails,
            field,
            seed,
            aspect,
            motion,
            smooth,
            drift,
            gain,
        }
    }
    fn index(&self, t: f64) -> usize {
        let n = self.lines.partition_point(|r| r.start <= t);
        self.lines[..n]
            .iter()
            .rposition(|r| !r.interlude)
            .unwrap_or(0)
    }
}

struct Departure {
    previous: Option<Scene>,
    index: usize,
    shift: V,
}

#[derive(Default)]
pub(crate) struct Diorama {
    scene: Option<Scene>,
    camera: Camera,
    sound: Sound,
    points: Vec<particles::Point>,
    leaving: Option<Departure>,
    epoch: u32,
    last_index: usize,
    launched: Option<f64>,
}
impl Diorama {
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        if f.song.source.lines.is_empty() {
            return;
        }
        let o = f.options;
        let key = Key {
            revision: f.song.revision,
            size: f.size,
            font: o.font_scale,
            serif: o.serif,
            bold: o.bold,
            intensity: o.intensity,
        };
        let t = f.seconds();
        let changed = self.scene.as_ref().is_none_or(|s| s.key != key);
        if changed {
            let new = Scene::build(f, key);
            let previous = self.scene.replace(new);
            if let (Some(old), Some(new)) = (previous, self.scene.as_ref())
                && old.identity != new.identity
                && old.key.size == new.key.size
            {
                self.epoch = self.epoch.wrapping_add(1);
                let shift = old.rails[self.last_index].origin + camera::shift(new.seed, self.epoch);
                self.camera.launch(new, t, shift, self.epoch);
                self.leaving = Some(Departure {
                    previous: Some(old),
                    index: self.last_index,
                    shift,
                });
                self.launched = Some(t);
            } else {
                self.camera = Camera::default();
                self.leaving = None;
                self.launched = None;
            }
            self.sound = Sound::default();
        }
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let i = scene.index(t);
        if !changed && i <= 1 && self.last_index > i {
            self.epoch = self.epoch.wrapping_add(1);
            self.camera.launch(scene, t, V::ZERO, self.epoch);
            self.leaving = Some(Departure {
                previous: None,
                index: self.last_index,
                shift: V::ZERO,
            });
            self.launched = Some(t);
        }
        self.last_index = i;
        let view = self.camera.sample(scene, t, f.size);
        if !self.camera.in_flight() {
            self.leaving = None;
        }
        let elapsed = self.launched.map(|start| t - start);
        let formation = match elapsed {
            Some(x) if (0.0..3.6).contains(&x) => (-3.2 * x).exp(),
            Some(x) if (3.6..10.).contains(&x) => {
                1. - (1. - (-3.2_f64 * 3.6).exp()) * (-1.5 * (x - 3.6)).exp()
            }
            _ => {
                self.launched = None;
                1.
            }
        };
        self.sound.step(t, f.audio, scene.gain);
        self.sound.formation = formation as f32;
        if let Some(departure) = &self.leaving {
            let from = departure.previous.as_ref().unwrap_or(scene);
            let old_view = View {
                eye: view.eye + departure.shift,
                ..view
            };
            let k = departure.index;
            if departure.previous.is_some() {
                from.field
                    .draw(f, &old_view, from, k, &self.sound, &mut self.points);
            }
            for j in (k.saturating_sub(2)..(k + 2).min(from.lines.len())).rev() {
                if departure.previous.is_some() || (j != i && j.abs_diff(k) <= j.abs_diff(i)) {
                    draw_line(f, &old_view, from, j, j as i32 - k as i32, None);
                }
            }
        }
        scene
            .field
            .draw(f, &view, scene, i, &self.sound, &mut self.points);
        for j in (i.saturating_sub(2)..(i + 4).min(scene.lines.len())).rev() {
            if j != i
                && !self.leaving.as_ref().is_some_and(|d| {
                    d.previous.is_none()
                        && j.abs_diff(d.index) <= j.abs_diff(i)
                        && j >= d.index.saturating_sub(2)
                        && j <= d.index + 1
                })
            {
                draw_line(
                    f,
                    &view,
                    scene,
                    j,
                    j as i32 - i as i32,
                    Some(self.sound.power),
                );
            }
        }
        draw_line(f, &view, scene, i, 0, Some(self.sound.power));
    }
}
fn response(t: f64, unit: Unit, attack: f64, release: f64) -> f64 {
    let charge = math::envelope(
        0.,
        1.,
        attack,
        release,
        (t.min(unit.end) - unit.start).max(0.),
    );
    math::envelope(charge, 0., attack, release, (t - unit.end).max(0.))
}
fn draw_line(
    f: &mut Frame<'_>,
    view: &View,
    scene: &Scene,
    i: usize,
    offset: i32,
    power: Option<f64>,
) {
    let row = &scene.lines[i];
    let rail = scene.rails[i];
    let origin = view.local(rail.center);
    let dist = origin.length();
    let life = ramp((40. - dist) / 8.) * ramp((dist - 0.9) / 1.1);
    if life < 0.001 {
        return;
    }
    let axes = view.inv * rail.tilt;
    let dx = axes * V::X * row.em;
    let dy = axes * (-V::Y) * row.em;
    let t = f.seconds();
    let pal = f.palette;
    let primary = color::linear(pal.primary);
    let accent = if f.options.daylight {
        color::linear(pal.accent)
    } else {
        Vec3::splat(primary.element_sum() / 6.)
    };
    for g in &row.text.glyphs {
        let Some(unit) = row.units.get(g.i).copied() else {
            continue;
        };
        let Some(b) = f.atlas.classic_glyph(g.key) else {
            continue;
        };
        if b.width <= 0. || b.height <= 0. {
            continue;
        }
        let x = g.x - row.text.width * 0.5 + (b.left + b.width * 0.5) / EM;
        let y = g.y + (b.height * 0.5 - b.top) / EM;
        let center = origin + dx * x as f64 + dy * y as f64;
        if center.z >= -0.12 {
            continue;
        }
        let fog = (1. - ramp((-center.z - 12.) / 18.)) as f32;
        if fog <= 0.001 {
            continue;
        }
        let point = view.project(center);
        // Project the two plane tangents at each glyph. The atlas shader accepts
        // rotation and shear, so oblique text keeps its plane's verticals.
        let tangent =
            |d: V| (view.project(center + d * 0.005) - view.project(center - d * 0.005)) * 100.;
        let right = tangent(dx);
        let down = tangent(dy);
        let along = right.normalize_or_zero();
        let height = along.perp_dot(down);
        if height <= 0.01 {
            continue;
        }
        let half = vec2(right.length() * b.width, height * b.height) * (0.5 / EM);
        let uv = [b.u0, b.v0, b.u1, b.v1];
        let params = [right.to_angle(), 0., -along.dot(down) / height, 0.];
        if offset != 0 || power.is_none() {
            let opacity = if power.is_none() {
                math::outgoing(offset as f64)
            } else {
                math::opacity(offset as f64)
            };
            let col = if offset < 0 || power.is_none() {
                color::tone(primary)
            } else {
                color::tone(color::linear(pal.secondary))
            };
            f.push(point, half, uv, col, (life * opacity) as f32 * fog, params);
            continue;
        }
        let light = response(t, unit, 14., 4.5);
        let mix = ((t - unit.start) / (unit.end - unit.start).max(0.001)).clamp(0., 1.);
        let target = if unit.color.x >= 0. {
            color::linear(unit.color)
        } else {
            accent
        };
        let col = color::tone(primary.lerp(target, (light * 1.15).min(1.) as f32));
        let glow = light * life * (0.9 + 0.1 * (t * 1.9).sin()) * (0.6 + 0.4 * power.unwrap_or(0.));
        if glow > 0.012 {
            let pad = height * 0.32;
            f.push(
                point,
                half + Vec2::splat(pad),
                uv,
                col,
                (0.9 * glow) as f32 * fog,
                [params[0], 24., pad, 0.],
            );
        }
        let flight = ramp((t - unit.end) / 0.5);
        let soul = 0.6 * life * response(t, unit, 12., 2.2) * flight;
        if soul > 0.015 {
            let swell = 1. + 0.3 * flight;
            let lifted = center
                + dx * ((x - unit.center) as f64 * (swell - 1.))
                + dy * (y as f64 * (swell - 1.) - 0.5 * flight);
            if lifted.z < -0.12 {
                f.push(
                    view.project(lifted),
                    half * swell as f32,
                    uv,
                    col,
                    soul as f32 * fog,
                    [params[0], 23., params[2], 0.],
                );
            }
        }
        f.push(
            point,
            half,
            uv,
            col,
            ((0.5 + 0.42 * mix) * life) as f32 * fog,
            params,
        );
    }
}
