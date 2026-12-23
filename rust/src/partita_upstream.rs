//! Partita (云阶 / 组曲) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/partita.rs`
//! and `VisualizerPartita.js`.
//!
//! Splits each lyric line into seeded staggered rows that spring in from alternating sides,
//! with L-shaped corner guide lines and `glow::word_pose` typography. Zero synthetic audio vibration.

use std::rc::Rc;

use folia_core::{AnimationIntensity, Line, Word};
use folia_lyrics::{LayoutUnit, RenderHints, display_words, layout_units};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;
use crate::upstream_glow::{
    self as glow, Ease, Transform2D, WordConfig, bg_clear_color, font_style_for,
    intensity_from_i32, measure_word_css, random, rgba, spring, theme_for, tween,
};

pub const ROW_BASE_HEIGHT: f32 = 100.0;
pub const WORD_GAP: f32 = 12.8;
pub const PAD_X: f32 = 8.0;
pub const PAD_Y: f32 = 3.2;

/// Default tuning from upstream `PARTITA` manifest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartitaTuning {
    pub show_guide_lines: bool,
    pub use_semantic_layout: bool,
    pub stagger_min: f64,
    pub stagger_max: f64,
    pub avoid_overlap: bool,
}

impl Default for PartitaTuning {
    fn default() -> Self {
        Self {
            show_guide_lines: true,
            use_semantic_layout: true,
            stagger_min: 20.0,
            stagger_max: 100.0,
            avoid_overlap: false,
        }
    }
}

/// One staggered row: its words and where it rests (CSS logical pixels).
#[derive(Debug)]
pub struct Row {
    pub words: Vec<Word>,
    pub configs: Vec<WordConfig>,
    /// Word centres relative to the row centre.
    pub offsets: Vec<f32>,
    pub center_x: f32,
    pub center_y: f32,
    pub width: f32,
    pub height: f32,
    pub x: f64,
    pub y: f64,
    pub rotate: f64,
    pub guide_left: bool,
    pub start: f64,
    pub last_word: (f64, f64),
    pub guides: bool,
}

#[derive(Debug)]
pub struct PartitaLayout {
    pub rows: Vec<Row>,
    pub font_px: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    revision: u64,
    start_bits: u64,
    lw_bits: u32,
    lh_bits: u32,
    font_scale_bits: u32,
    intensity: i32,
    serif: bool,
    bold: bool,
    avoid_overlap: bool,
}

#[derive(Default)]
pub struct PartitaCache {
    entries: Vec<(LayoutKey, Rc<PartitaLayout>)>,
    pub tuning: PartitaTuning,
}

impl PartitaCache {
    const CAPACITY: usize = 8;

    fn get_or_insert(
        &mut self,
        key: LayoutKey,
        build_fn: impl FnOnce() -> Rc<PartitaLayout>,
    ) -> Rc<PartitaLayout> {
        if let Some((_, layout)) = self.entries.iter().find(|(k, _)| *k == key) {
            return Rc::clone(layout);
        }
        let layout = build_fn();
        if self.entries.len() == Self::CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((key, Rc::clone(&layout)));
        layout
    }

    /// Build the exact Partita quad list for playback time `t`. Returns background clear RGB.
    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        options: MotionOptions,
        width: f32,
        height: f32,
        atlas: &mut GlyphAtlas,
        quads: &mut Vec<QuadInstance>,
    ) -> [f64; 3] {
        quads.clear();
        let bg = bg_clear_color(options.daylight);
        if song.source.lines.is_empty() || width <= 0.0 || height <= 0.0 {
            return bg;
        }

        let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
        let lw = (width / scale_factor).max(320.0);
        let lh = (height / scale_factor).max(240.0);
        let time = f64::from(t);

        let theme = theme_for(options.daylight);
        let intensity = intensity_from_i32(options.intensity);
        let style = font_style_for(options, true);
        let tuning = self.tuning;
        let (stagger_min, stagger_max) = (
            tuning.stagger_min.min(tuning.stagger_max),
            tuning.stagger_min.max(tuning.stagger_max),
        );

        let (breath_y, breath_scale) = glow::breathing(time, intensity, 1.0);
        let cx = lw * 0.5;
        let cy = lh * 0.5;

        glow::visible_lines(&song.source.lines, time, |line, opacity, scale, active| {
            let key = LayoutKey {
                revision: song.revision,
                start_bits: line.start.to_bits(),
                lw_bits: lw.to_bits(),
                lh_bits: lh.to_bits(),
                font_scale_bits: options.font_scale.to_bits(),
                intensity: options.intensity,
                serif: options.serif,
                bold: options.bold,
                avoid_overlap: tuning.avoid_overlap,
            };
            let layout = self.get_or_insert(key, || {
                build_layout(
                    line,
                    lw,
                    lh,
                    scale_factor,
                    options,
                    intensity,
                    tuning.use_semantic_layout,
                    stagger_min,
                    stagger_max,
                    tuning.show_guide_lines,
                    tuning.avoid_overlap,
                    atlas,
                )
            });
            let hints = RenderHints::of(line);
            let line_tf = Transform2D::scale_around(cx, cy, scale * breath_scale, breath_y);
            for row in &layout.rows {
                draw_row(
                    quads,
                    atlas,
                    &theme,
                    style,
                    intensity,
                    row,
                    hints,
                    time,
                    line_tf,
                    opacity,
                    layout.font_px,
                    scale_factor,
                );
            }
            if active {
                glow::draw_translation(
                    quads,
                    atlas,
                    &theme,
                    options,
                    line,
                    lw,
                    lh,
                    scale_factor,
                    opacity,
                );
            }
        });

        bg
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &folia_core::Theme,
    style: crate::fonts::FontStyleKind,
    intensity: AnimationIntensity,
    row: &Row,
    hints: RenderHints,
    time: f64,
    line_tf: Transform2D,
    line_opacity: f64,
    font_px: f32,
    scale_factor: f32,
) {
    let active_at = row.start - hints.word_lookahead();
    let passed_at = hints.word_active_end(row.last_word.0, row.last_word.1);
    if time < active_at {
        return;
    }
    let from_x = row.x + if row.guide_left { -40.0 } else { 40.0 };
    let elapsed = time - active_at;
    let (mut opacity, mut scale, mut x) = (
        tween(0.0, 1.0, elapsed, 0.1, Ease::OUT),
        spring(0.85, 1.0, elapsed, 200.0, 20.0),
        spring(from_x, row.x, elapsed, 200.0, 20.0),
    );
    if time > passed_at {
        let since = time - passed_at;
        opacity = tween(opacity, 1.0, since, 0.4, Ease::OUT);
        scale = tween(scale, 1.0, since, 0.4, Ease::OUT);
        x = tween(x, row.x, since, 0.4, Ease::OUT);
    }
    let guide = tween(0.0, 1.0, elapsed, 0.4, Ease::OUT);
    let mut guide_color = if time <= passed_at {
        rgba(theme.accent, 1.0)
    } else {
        [1.0, 1.0, 1.0, 0.22]
    };
    guide_color[3] *= (opacity * line_opacity) as f32;

    let row_tf = line_tf
        .translate(row.center_x + x as f32, row.center_y + row.y as f32)
        .rotate((row.rotate as f32).to_radians())
        .scale(scale as f32);

    if row.guides {
        draw_guides(quads, row, guide, row_tf, scale_factor, guide_color);
    }

    let row_opacity = opacity * line_opacity;
    for ((word, config), &offset) in row.words.iter().zip(&row.configs).zip(&row.offsets) {
        let pose = glow::word_pose(config, word.start, word.end, hints, intensity, true, time);
        glow::draw_word(
            quads,
            atlas,
            theme,
            style,
            &word.text,
            offset,
            0.0,
            &pose,
            row_tf,
            row_opacity,
            font_px,
            scale_factor,
        );
    }
}

/// The L-shaped corner under the row, growing from its corner as the row arrives.
fn draw_guides(
    quads: &mut Vec<QuadInstance>,
    row: &Row,
    progress: f64,
    row_tf: Transform2D,
    scale_factor: f32,
    color: [f32; 4],
) {
    let (half_w, half_h) = (row.width * 0.5, row.height * 0.5);
    let progress = progress as f32;
    let side = if row.guide_left { -1.0 } else { 1.0 };
    let edge = side * (half_w + 8.0);
    glow::emit_line_segment(
        quads,
        row_tf,
        edge,
        half_h + 16.0,
        edge,
        half_h + 16.0 - 32.0 * progress,
        1.0,
        scale_factor,
        color,
    );
    let start_x = side * (half_w + 16.0);
    glow::emit_line_segment(
        quads,
        row_tf,
        start_x,
        half_h + 8.0,
        start_x - side * (row.width + 36.0) * progress,
        half_h + 8.0,
        1.0,
        scale_factor,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn build_layout(
    line: &Line,
    lw: f32,
    lh: f32,
    scale_factor: f32,
    options: MotionOptions,
    intensity: AnimationIntensity,
    semantic: bool,
    stagger_min: f64,
    stagger_max: f64,
    guides: bool,
    avoid_overlap: bool,
    atlas: &mut GlyphAtlas,
) -> Rc<PartitaLayout> {
    let style = font_style_for(options, true);
    let units = layout_units(line, semantic);
    let graphemes = line
        .text
        .chars()
        .filter(|c| !c.is_whitespace())
        .count()
        .max(line.words.len())
        .max(1);
    let density = if graphemes > 40 { 0.8 } else { 1.0 };
    let scale = density * options.font_scale;
    let font_px = (5.5 * scale * lw / 100.0).clamp(2.5 * scale * 16.0, 4.5 * scale * 16.0);

    let target_rows = ((lh * 0.65 / ROW_BASE_HEIGHT).floor() as usize).max(1);
    let row_count = units.len().min(target_rows);
    let mut seed = line.start;
    let mut next_random = || {
        let value = random(seed, 0.0);
        seed += 1.0;
        value
    };
    let chunks = split_rows(&units, row_count, &mut next_random);

    let margin_bottom = if intensity == AnimationIntensity::Chaotic {
        6.4
    } else {
        9.6
    };
    let mut rows: Vec<Row> = chunks
        .iter()
        .enumerate()
        .filter_map(|(index, chunk)| {
            let words = display_words(line, chunk);
            let first = chunk.first()?;
            let last_word = &line.words[chunk.last()?.words.end - 1];
            let guide_left = index % 2 == 0;
            let stagger = stagger_min + next_random() * (stagger_max - stagger_min);
            let chunk_scale = if intensity == AnimationIntensity::Calm {
                1.0
            } else {
                0.8 + next_random() * 0.9
            };
            let row_bias = index as f64 - (row_count as f64 - 1.0) / 2.0;
            let configs = word_configs(&words, intensity, chunk_scale);
            let widths: Vec<f32> = words
                .iter()
                .map(|w| measure_word_css(atlas, &w.text, font_px, scale_factor, style))
                .collect();
            let width = widths.iter().map(|w| w + WORD_GAP).sum::<f32>() + PAD_X * 2.0;
            let mut cursor = -width * 0.5 + PAD_X;
            let offsets = widths
                .iter()
                .map(|w| {
                    let center = cursor + w * 0.5;
                    cursor += w + WORD_GAP;
                    center
                })
                .collect();
            Some(Row {
                words,
                configs,
                offsets,
                center_x: 0.0,
                center_y: 0.0,
                width,
                height: font_px + PAD_Y * 2.0,
                x: if guide_left { -stagger } else { stagger },
                y: if intensity == AnimationIntensity::Calm {
                    0.0
                } else {
                    row_bias * 2.5
                },
                rotate: match intensity {
                    AnimationIntensity::Chaotic if guide_left => -3.0,
                    AnimationIntensity::Chaotic => 3.0,
                    _ => 0.0,
                },
                guide_left,
                start: first.start,
                last_word: (last_word.start, last_word.end),
                guides,
            })
        })
        .collect();

    let total: f32 = rows.iter().map(|row| row.height + margin_bottom).sum();
    let mut y = lh * 0.5 - total * 0.5;
    for row in &mut rows {
        row.center_x = lw * 0.5;
        row.center_y = y + row.height * 0.5;
        y += row.height + margin_bottom;
    }

    let font_px = if avoid_overlap {
        fit_overlap(&mut rows, lw, lh, scale_factor, style, font_px, margin_bottom, atlas)
    } else {
        font_px
    };

    Rc::new(PartitaLayout { rows, font_px })
}

#[allow(clippy::too_many_arguments)]
fn fit_overlap(
    rows: &mut [Row],
    lw: f32,
    lh: f32,
    scale_factor: f32,
    style: crate::fonts::FontStyleKind,
    original_font: f32,
    margin: f32,
    atlas: &mut GlyphAtlas,
) -> f32 {
    let widths: Vec<Vec<f64>> = rows
        .iter()
        .map(|row| {
            row.words
                .iter()
                .map(|word| {
                    f64::from(measure_word_css(atlas, &word.text, 100.0, scale_factor, style))
                        / 100.0
                })
                .collect()
        })
        .collect();
    let mut font_px = original_font;
    loop {
        let height = space_overlap(rows, &widths, font_px, lw, lh, margin);
        let widest = rows.iter().map(|row| row.width).fold(0.0_f32, f32::max);
        let ratio =
            ((lh * 0.7 - 64.0).max(1.0) / height.max(1.0)).min((lw - 64.0).max(1.0) / widest.max(1.0));
        let next = (font_px * ratio * 0.98).max(original_font * 0.5);
        if ratio >= 1.0 || next >= font_px - original_font * 0.005 {
            return font_px;
        }
        font_px = next;
    }
}

fn space_overlap(
    rows: &mut [Row],
    widths: &[Vec<f64>],
    font_px: f32,
    lw: f32,
    lh: f32,
    margin: f32,
) -> f32 {
    let mut reaches = Vec::with_capacity(rows.len());
    for (row, widths) in rows.iter_mut().zip(widths) {
        let mut over_em = f64::NEG_INFINITY;
        let mut top_px = f64::NEG_INFINITY;
        let mut bottom_px = f64::NEG_INFINITY;
        let mut row_width_em = 0.0;
        let mut cursor = PAD_X;
        for (index, (width, config)) in widths.iter().zip(&row.configs).enumerate() {
            let reach = glow::word_reach(*width, 1.0, config);
            over_em = over_em.max(reach[1] - 1.22 / 2.0);
            top_px = top_px.max(-config.y);
            bottom_px = bottom_px.max(config.y);
            row_width_em += width.max(2.0 * reach[0]) + 0.8;
            let word_width = (*width * f64::from(font_px)) as f32;
            row.offsets[index] = cursor + word_width * 0.5;
            let gap = if let Some(next) = row.configs.get(index + 1) {
                glow::word_pair_gap(
                    [f64::from(word_width), widths[index + 1] * f64::from(font_px)],
                    [config, next],
                    f64::from(font_px),
                ) + 0.05 * f64::from(font_px)
            } else {
                f64::from(WORD_GAP)
            };
            cursor += word_width + (gap as f32).max(WORD_GAP);
        }
        row.width = cursor + PAD_X;
        row.height = font_px * 1.22 + PAD_Y * 2.0;
        for offset in &mut row.offsets {
            *offset -= row.width * 0.5;
        }
        let turn = row_width_em / 2.0 * row.rotate.to_radians().sin().abs();
        reaches.push([
            ((over_em + turn) * f64::from(font_px) + top_px) as f32,
            ((over_em + turn) * f64::from(font_px) + bottom_px) as f32,
        ]);
    }
    let top = reaches
        .first()
        .map_or(0.0, |reach| (reach[0] - PAD_Y).max(0.0));
    let margins: Vec<_> = reaches
        .iter()
        .enumerate()
        .map(|(index, reach)| {
            let needed = reaches.get(index + 1).map_or(reach[1] - PAD_Y, |below| {
                reach[1] + below[0] + 0.05 * font_px - PAD_Y * 2.0
            });
            margin.max(needed)
        })
        .collect();
    let total = top
        + rows
            .iter()
            .zip(&margins)
            .map(|(row, m)| row.height + m)
            .sum::<f32>();
    let mut y = (lh - total) * 0.5 + top;
    for (row, m) in rows.iter_mut().zip(margins) {
        row.center_x = lw * 0.5;
        row.center_y = y + row.height * 0.5;
        y += row.height + m;
    }
    total
}

/// Splits units into `count` rows of roughly even, seeded-random lengths, matching upstream `partita.rs`.
pub fn split_rows(
    units: &[LayoutUnit],
    count: usize,
    next_random: &mut impl FnMut() -> f64,
) -> Vec<Vec<LayoutUnit>> {
    let mut rows = Vec::with_capacity(count);
    let (mut remaining, mut index) = (units.len(), 0);
    for row in 0..count {
        let rows_left = count - row;
        let average = remaining as f64 / rows_left as f64;
        let mut length = if row == count - 1 {
            remaining
        } else {
            let max = (average * 1.5).ceil();
            (average + (next_random() - 0.5) * average)
                .round()
                .clamp(1.0, max.max(1.0)) as usize
        };
        length = length.clamp(1, remaining - (rows_left - 1));
        rows.push(units[index..index + length].to_vec());
        index += length;
        remaining -= length;
    }
    rows
}

fn word_configs(words: &[Word], intensity: AnimationIntensity, scale: f64) -> Vec<WordConfig> {
    let (spread, rotate) = match intensity {
        AnimationIntensity::Chaotic => (15.0, 8.0),
        AnimationIntensity::Calm => (0.0, 0.0),
        AnimationIntensity::Normal => (6.0, 3.0),
    };
    let base = words.first().map_or(0.0, |word| word.start);
    (0..words.len())
        .map(|i| {
            let seed = base + i as f64 * 7.13;
            WordConfig {
                x: (random(seed, 1.0) - 0.5) * spread * 2.0,
                y: (random(seed, 2.0) - 0.5) * spread * 2.0,
                rotate: (random(seed, 3.0) - 0.5) * rotate * 2.0,
                scale,
                passed_rotate: (random(seed, 8.0) - 0.5) * 20.0,
                margin_right: f64::from(WORD_GAP),
            }
        })
        .collect()
}
