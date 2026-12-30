//! Screen coordinates and shaped text shared by the native Folia stages.
//! Keep glyph IDs, never atlas UVs, in long-lived layouts.
use crate::{
    fonts::{GlyphAtlas, classic::EM},
    lyrics::LyricSong,
    modes::MotionOptions,
    quad::{MAX_QUADS, QuadInstance},
};
use cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping, Weight, Wrap};
use folia_core::AudioFrame;
use glam::{Vec2, Vec3, vec2, vec3};
use unicode_segmentation::UnicodeSegmentation;

pub fn rgb(hex: u32) -> Vec3 {
    vec3(
        (hex >> 16) as f32,
        ((hex >> 8) & 255) as f32,
        (hex & 255) as f32,
    ) / 255.
}
pub fn cjk(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32,0x4e00..=0x9fff|0x3040..=0x30ff|0xac00..=0xd7af))
}
pub fn out(x: f32) -> f32 {
    1. - (1. - x.clamp(0., 1.)).powi(3)
}
pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    if x < 0.5 {
        4. * x * x * x
    } else {
        1. - (-2. * x + 2.).powi(3) * 0.5
    }
}
pub(crate) use crate::lyrics::token_cjk;
/// Folia estimatedLineTiming.buildTimedWords. Leave the legacy parser's word
/// grouping untouched. Compute this only when building a new stage layout.
pub fn words(song: &LyricSong, index: usize) -> std::borrow::Cow<'_, [folia_core::Word]> {
    use std::borrow::Cow;
    let line = &song.source.lines[index];
    if song.has_authored_words(index) {
        return Cow::Borrowed(&line.words);
    }
    Cow::Owned(crate::lyrics::estimated_words(&line.text, line.start, line.end))
}
pub fn keyword(s: &str, song: &LyricSong, default: Vec3) -> Vec3 {
    let s = s.trim();
    if s.is_empty() || song.classic_word_colors.is_empty() {
        return default;
    }
    let clean = |s: &str| {
        s.to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>()
    };
    let ascii = clean(s);
    let result = song
        .classic_word_colors
        .iter()
        .find(|(target, _)| {
            let v = target.trim();
            if token_cjk(s) {
                s.contains(v) || v.contains(s)
            } else {
                !ascii.is_empty() && v.split_whitespace().any(|w| clean(w) == ascii)
            }
        })
        .and_then(|(_, color)| crate::lumiere_upstream::core::parse_color(color));
    result.map_or(default, |c| vec3(c.r as f32, c.g as f32, c.b as f32) / 255.)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Vec3,
    pub primary: Vec3,
    pub secondary: Vec3,
    pub accent: Vec3,
    pub name: &'static str,
}
impl Palette {
    pub fn new(day: bool) -> Self {
        if day {
            Self {
                bg: rgb(0xf5f5f4),
                primary: rgb(0x1c1917),
                secondary: rgb(0x44403c),
                accent: rgb(0xea580c),
                name: "Daylight Default",
            }
        } else {
            Self {
                bg: rgb(0x09090b),
                primary: rgb(0xf4f4f5),
                secondary: rgb(0x71717a),
                accent: rgb(0xf4f4f5),
                name: "Midnight Default",
            }
        }
    }
}

pub struct Frame<'a> {
    pub song: &'a LyricSong,
    pub time: f32,
    pub size: Vec2,
    pub options: MotionOptions,
    pub palette: Palette,
    pub audio: &'a AudioFrame,
    pub atlas: &'a mut GlyphAtlas,
    pub quads: &'a mut Vec<QuadInstance>,
}

impl Frame<'_> {
    // Restore whole milliseconds supplied through the host's f32 playback clock.
    pub fn seconds(&self) -> f64 {
        let t = f64::from(self.time);
        let ms = (t * 1000.).round() / 1000.;
        if ms as f32 == self.time { ms } else { t }
    }
    pub fn push(
        &mut self,
        center: Vec2,
        half: Vec2,
        uv: [f32; 4],
        col: Vec3,
        alpha: f32,
        params: [f32; 4],
    ) {
        if self.quads.len() >= MAX_QUADS || alpha <= 0.001 || half.min_element() <= 0. {
            return;
        }
        let radius = half.length();
        if center.x < -radius
            || center.y < -radius
            || center.x > self.size.x + radius
            || center.y > self.size.y + radius
        {
            return;
        }
        self.quads.push(QuadInstance {
            center: center.into(),
            half_size: half.into(),
            uv_rect: uv,
            color: col.extend(alpha.min(1.)).into(),
            params,
        });
    }
    pub fn rect(&mut self, pos: Vec2, size: Vec2, angle: f32, color: Vec3, alpha: f32) {
        self.push(pos, size * 0.5, [0.; 4], color, alpha, [angle, 1., 0., 0.])
    }
    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, color: Vec3, alpha: f32) {
        let d = b - a;
        self.rect(
            (a + b) * 0.5,
            vec2(d.length() + width * 0.4, width),
            d.to_angle(),
            color,
            alpha,
        );
    }
    pub fn glow(&mut self, pos: Vec2, size: Vec2, angle: f32, blur: f32, color: Vec3, alpha: f32) {
        let pad = blur * 1.5;
        self.push(
            pos,
            size * 0.5 + Vec2::splat(pad),
            [0., blur * 0.5, pad, 0.],
            color,
            alpha,
            [angle, 10., 0., 0.],
        );
    }
}

#[derive(Clone, Copy)]
pub struct Glyph {
    pub key: cosmic_text::CacheKey,
    // Grapheme index and metrics in em units.
    pub i: usize,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
}
pub struct Text {
    pub glyphs: Vec<Glyph>,
    pub baseline: f32,
    pub width: f32,
    pub offsets: Vec<f32>,
}
impl Text {
    pub fn new(atlas: &mut GlyphAtlas, text: &str, serif: bool, weight: u16) -> Self {
        let family = if serif {
            Family::Serif
        } else if cfg!(windows) {
            Family::Name("Microsoft YaHei")
        } else {
            Family::SansSerif
        };
        Self::shape(atlas, text, family, weight, false)
    }
    pub fn shape(
        atlas: &mut GlyphAtlas,
        text: &str,
        family: Family<'_>,
        weight: u16,
        italic: bool,
    ) -> Self {
        let mut buffer = Buffer::new(&mut atlas.font_system, Metrics::new(EM, EM * 1.22));
        buffer.set_wrap(&mut atlas.font_system, Wrap::None);
        buffer.set_size(&mut atlas.font_system, None, None);
        let attrs = Attrs::new()
            .family(family)
            .style(if italic {
                cosmic_text::Style::Italic
            } else {
                cosmic_text::Style::Normal
            })
            .weight(Weight(weight));
        buffer.set_text(&mut atlas.font_system, text, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut atlas.font_system, false);
        let boundaries: Vec<_> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        let mut offsets = vec![0.; boundaries.len() + 1];
        let mut glyphs = Vec::new();
        let mut width = 0.;
        let mut baseline = 0.;
        for run in buffer.layout_runs().take(1) {
            width = run.line_w / EM;
            baseline = (run.line_y - run.line_top - run.line_height * 0.5) / EM;
            for g in run.glyphs {
                let i = boundaries
                    .partition_point(|&n| n <= g.start)
                    .saturating_sub(1);
                let end = boundaries
                    .partition_point(|&n| n < g.end)
                    .max(i + 1)
                    .min(boundaries.len());
                if end <= i {
                    continue;
                }
                let advance = g.w / EM;
                for v in &mut offsets[i + 1..=end] {
                    *v += advance / (end - i) as f32;
                }
                let phys = g.physical((0., 0.), 1.);
                glyphs.push(Glyph {
                    key: phys.cache_key,
                    i,
                    x: phys.x as f32 / EM,
                    y: phys.y as f32 / EM + baseline,
                    advance,
                });
            }
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        Self {
            glyphs,
            baseline,
            width,
            offsets,
        }
    }
}

impl Glyph {
    pub fn shadow(
        &self,
        f: &mut Frame<'_>,
        anchor: Vec2,
        px: f32,
        color: Vec3,
        alpha: f32,
        blur: f32,
    ) {
        if alpha < 0.002 || blur < 0.5 {
            return;
        }
        let Some(g) = f.atlas.classic_glyph(self.key) else {
            return;
        };
        if g.width <= 0. || g.height <= 0. {
            return;
        }
        let half = vec2(g.width, g.height) * (0.5 * px / EM);
        let center = anchor + vec2(g.left / EM, self.y - g.top / EM) * px + half;
        f.push(
            center,
            half + Vec2::splat(blur),
            [g.u0, g.v0, g.u1, g.v1],
            color,
            alpha,
            [0., 11., blur, 0.],
        );
    }
    // Anchor is the left edge of this glyph's advance, on the line's centre.
    pub fn draw(
        &self,
        f: &mut Frame<'_>,
        anchor: Vec2,
        px: f32,
        angle: f32,
        color: Vec3,
        alpha: f32,
    ) {
        if alpha <= 0.001 || px <= 0. {
            return;
        }
        let Some(g) = f.atlas.classic_glyph(self.key) else {
            return;
        };
        let half = vec2(g.width, g.height) * (0.5 * px / EM);
        let local = vec2(g.left / EM, self.y - g.top / EM) * px + half;
        let center = anchor + Vec2::from_angle(angle).rotate(local);
        f.push(
            center,
            half,
            [g.u0, g.v0, g.u1, g.v1],
            color,
            alpha,
            [angle, 0., 0., 0.],
        );
    }
}
use crate::modes::VisualMode;
#[derive(Default)]
pub struct Stage {
    fume: crate::fume_upstream::Fume,
    pendolo: crate::pendolo_upstream::Pendolo,
    pub(crate) miro: crate::miro_upstream::Miro,
    diorama: crate::diorama_upstream::Diorama,
    pub(crate) tune: crate::tune_upstream::Tune,
    paused_audio: Option<(u64, f32, AudioFrame)>,
}
impl Stage {
    pub(crate) fn reset_for_mode_change(&mut self) {
        let tune = self.tune.take_resources();
        *self = Self {
            tune,
            ..Self::default()
        };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        mode: VisualMode,
        song: &LyricSong,
        time: f32,
        mut options: MotionOptions,
        w: f32,
        h: f32,
        audio: &AudioFrame,
        atlas: &mut GlyphAtlas,
        quads: &mut Vec<QuadInstance>,
    ) -> [f64; 3] {
        quads.clear();
        atlas.begin_classic_frame();
        if !options.font_scale.is_finite() {
            options.font_scale = 1.;
        }
        options.font_scale = options.font_scale.clamp(0.5, 2.);
        let time = if time.is_finite() { time.max(0.) } else { 0. };
        let palette = Palette::new(options.daylight);
        // The host can continue delivering an idle spectrum after pausing.
        if self
            .paused_audio
            .as_ref()
            .is_none_or(|(rev, t, _)| *rev != song.revision || *t != time)
        {
            self.paused_audio = Some((song.revision, time, *audio));
        }
        let audio = self.paused_audio.as_ref().map_or(audio, |v| &v.2);
        let mut frame = Frame {
            song,
            time,
            size: vec2(w, h).max(Vec2::ONE),
            options,
            palette,
            audio,
            atlas,
            quads,
        };
        match mode {
            VisualMode::Fume => self.fume.draw(&mut frame),
            VisualMode::Pendolo => self.pendolo.draw(&mut frame),
            VisualMode::Miro => self.miro.draw(&mut frame),
            VisualMode::Diorama => self.diorama.draw(&mut frame),
            VisualMode::Tune => self.tune.draw(&mut frame),
            _ => unreachable!("not a frame-based visualizer"),
        }
        frame.palette.bg.to_array().map(f64::from)
    }
}

/// Grapheme offsets are in the displayed string, including separators missing from word data.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub word: Option<usize>,
    pub start: f64,
    pub end: f64,
    pub color: Vec3,
}
pub fn timeline(song: &LyricSong, index: usize, default: Vec3) -> Vec<Cue> {
    let line = &song.source.lines[index];
    let text: Vec<_> = line.text.graphemes(true).collect();
    let mut out = Vec::with_capacity(text.len());
    let mut last = line.start;
    let words = words(song, index);
    for (wi, w) in words.iter().enumerate() {
        let part: Vec<_> = w.text.graphemes(true).collect();
        if part.is_empty() {
            continue;
        }
        let count = part.len();
        let gap = text[out.len()..]
            .windows(count)
            .position(|xs| xs == part)
            .unwrap_or(0);
        out.resize(
            out.len() + gap,
            Cue {
                word: None,
                start: w.start,
                end: w.start,
                color: default,
            },
        );
        let timed = song
            .source_timing
            .get(index)
            .and_then(|s| s.syllables.get(wi))
            .filter(|v| !v.is_empty());
        let delta = (w.end - w.start).max(0.) / count as f64;
        let color = keyword(&w.text, song, default);
        for i in 0..count.min(text.len() - out.len()) {
            let (a, b) = if let Some(v) = timed {
                v.get(i).copied().unwrap_or((w.start, w.end))
            } else {
                (
                    w.start + i as f64 * delta,
                    if i + 1 == count {
                        w.end
                    } else {
                        w.start + (i + 1) as f64 * delta
                    },
                )
            };
            last = last.max(b);
            out.push(Cue {
                word: Some(wi),
                start: a,
                end: b,
                color,
            });
        }
    }
    if words.is_empty() {
        let dt = (line.end - line.start) / text.len().max(1) as f64;
        return (0..text.len())
            .map(|i| Cue {
                word: None,
                start: line.start + dt * i as f64,
                end: line.start + dt * (i + 1) as f64,
                color: default,
            })
            .collect();
    }
    out.resize(
        text.len(),
        Cue {
            word: None,
            start: last,
            end: last,
            color: default,
        },
    );
    out
}

impl Text {
    pub fn wrap(
        atlas: &mut GlyphAtlas,
        s: &str,
        serif: bool,
        weight: u16,
        width_em: f32,
    ) -> Vec<(usize, Self)> {
        let all = Self::new(atlas, s, serif, weight);
        if all.width <= width_em {
            return vec![(0, all)];
        }
        let units: Vec<_> = s.graphemes(true).collect();
        let mut rows = Vec::new();
        let mut start = 0;
        while start < units.len() {
            let mut end = all
                .offsets
                .partition_point(|&o| o <= all.offsets[start] + width_em)
                .saturating_sub(1)
                .max(start + 1)
                .min(units.len());
            if end < units.len()
                && !cjk(units[end])
                && let Some(gap) = (start..end).rev().find(|&i| units[i].trim().is_empty())
            {
                end = gap + 1;
            }
            rows.push((
                start,
                Self::new(atlas, &units[start..end].concat(), serif, weight),
            ));
            start = end;
        }
        rows
    }
}
impl Frame<'_> {
    pub fn ring(&mut self, pos: Vec2, r: f32, w: f32, c: Vec3, a: f32) {
        self.push(
            pos,
            Vec2::splat(r + 1.5),
            [0., 0., std::f32::consts::TAU, 0.],
            c,
            a,
            [0., 2., w, 0.],
        );
    }
}

pub fn render_end(song: &LyricSong, i: usize) -> f64 {
    song.render_end(i)
}

impl Text {
    /// Canvas fillText with letterSpacing, textAlign and horizontal maxWidth.
    #[allow(clippy::too_many_arguments)]
    pub fn label(
        &self,
        f: &mut Frame<'_>,
        pos: Vec2,
        px: f32,
        width: f32,
        align: f32,
        space: f32,
        col: Vec3,
        a: f32,
    ) {
        let em = self.width + self.offsets.len().saturating_sub(1) as f32 * space;
        let sx = (width / (em * px).max(0.001)).min(1.);
        let x = pos.x - align * em * px * sx;
        for g in &self.glyphs {
            let Some(b) = f.atlas.classic_glyph(g.key) else {
                continue;
            };
            let scale = vec2(px * sx, px);
            let half = vec2(b.width, b.height) * scale * (0.5 / EM);
            let center = vec2(x, pos.y)
                + scale * vec2(g.x + g.i as f32 * space + b.left / EM, g.y - b.top / EM)
                + half;
            f.push(center, half, [b.u0, b.v0, b.u1, b.v1], col, a, [0.; 4]);
        }
    }
}
