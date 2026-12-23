//! Tilt (倾诉) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/tilt/`
//! and `VisualizerTilt.js`.
//!
//! Splits each lyric line into 1–4 centered rows, one of them slanted (`14°` synthetic italic shear)
//! with alternating vertical grapheme stagger, per-row reveal timing, and per-character sung pulse.
//! Zero synthetic audio vibration.

use std::rc::Rc;

use folia_core::{Line, Rgb, Theme, Word};
use folia_lyrics::{RenderHints, active_line, graphemes as grapheme_ranges, is_js_space, split_sentences};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;
use crate::upstream_glow::{
    self as glow, Ease, Transform2D, bg_clear_color, font_style_for, measure_word_css, rgba,
    theme_for, tween,
};

const LOG_OFFSET: f64 = 4.0;
const CHAR_REF: f64 = 20.0;
const LINE_THRESHOLDS: [f64; 3] = [0.45, 1.05, 1.7];
const RESPLIT_THRESHOLD: f32 = 1.6;
pub const MAX_ROWS: usize = 4;
const SCALE_FLOOR_NORMAL: f32 = 0.55;
const SCALE_FLOOR_TILT: f32 = 0.5;

const REVEAL: Ease = Ease::new(0.25, 0.46, 0.45, 0.94);
const COLUMN_ENTER: f64 = 0.3;
const COLUMN_EXIT: f64 = 0.45;
const ROW_ENTER_NORMAL: f64 = 0.55;
const ROW_ENTER_TILT: f64 = 0.6;
const CHAR_ENTER: f64 = 0.5;
/// Blink's italic slope / CSS default oblique angle; shear is `tan(14°)`.
pub const SYNTHETIC_ITALIC_DEGREES: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TiltColorScheme {
    Default,
    Swap,
    AccentAll,
    PrimaryAll,
}

/// Default tuning from upstream `tilt/tuning.rs` and `tilt/layout.rs`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TiltTuning {
    pub split_probability: f64,
    pub tilt_style_probability: f64,
    pub color_scheme: TiltColorScheme,
}

impl Default for TiltTuning {
    fn default() -> Self {
        Self {
            split_probability: 0.75,
            tilt_style_probability: 0.35,
            color_scheme: TiltColorScheme::Default,
        }
    }
}

/// One row of a tilted line.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub text: String,
    pub tilt: bool,
    pub short_last: bool,
    /// Character index into the line text where this row's trimmed text begins.
    pub char_offset: usize,
}

/// Rows plus the factor applied to every font size so the widest row fits.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrangement {
    pub segments: Vec<Segment>,
    pub scale: f32,
}

#[derive(Debug)]
struct CharTiming {
    index: usize,
    start: f64,
    end: f64,
}

#[derive(Debug)]
struct Glyph {
    style: FontStyleKind,
    text: String,
    x: f32,
    width: f32,
    space: bool,
    index: usize,
    shear: f32,
}

#[derive(Debug)]
struct DrawnSegment {
    glyphs: Vec<Glyph>,
    font_px: f32,
    tilt: bool,
    width: f32,
    height: f32,
    stagger: f32,
    start: f64,
    timings: Vec<CharTiming>,
}

#[derive(Debug)]
pub struct TiltLayout {
    segments: Vec<DrawnSegment>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    revision: u64,
    start_bits: u64,
    lw_bits: u32,
    lh_bits: u32,
    font_scale_bits: u32,
    serif: bool,
    bold: bool,
    split_prob_bits: u64,
    tilt_prob_bits: u64,
}

#[derive(Default)]
pub struct TiltCache {
    entries: Vec<(LayoutKey, Rc<TiltLayout>)>,
    pub tuning: TiltTuning,
}

impl TiltCache {
    const CAPACITY: usize = 8;

    fn get_or_insert(
        &mut self,
        key: LayoutKey,
        build_fn: impl FnOnce() -> Rc<TiltLayout>,
    ) -> Rc<TiltLayout> {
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

    /// Build the exact Tilt quad list for playback time `t`. Returns background clear RGB.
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
        let lines = &song.source.lines;
        if lines.is_empty() || width <= 0.0 || height <= 0.0 {
            return bg;
        }

        let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
        let lw = (width / scale_factor).max(320.0);
        let lh = (height / scale_factor).max(240.0);
        let time = f64::from(t);
        let theme = theme_for(options.daylight);
        let tuning = self.tuning;

        let active = active_line(lines, time);
        let leaving = lines
            .iter()
            .enumerate()
            .rev()
            .filter(|(index, line)| Some(*index) != active && line.start <= time)
            .take(2);

        for (_, line) in leaving {
            let exit_at = glow::exit_at(lines, line);
            if time >= exit_at && time < exit_at + COLUMN_EXIT {
                let opacity = tween(1.0, 0.0, time - exit_at, COLUMN_EXIT, Ease::IN_OUT);
                let moment = Moment {
                    time,
                    line_start: line.start,
                    opacity,
                    exiting: true,
                    exit_at,
                };
                self.paint(
                    song.revision,
                    line,
                    &theme,
                    options,
                    tuning,
                    lw,
                    lh,
                    scale_factor,
                    moment,
                    atlas,
                    quads,
                );
            }
        }

        if let Some(index) = active {
            let line = &lines[index];
            let opacity = tween(0.0, 1.0, time - line.start, COLUMN_ENTER, Ease::LINEAR);
            let moment = Moment {
                time,
                line_start: line.start,
                opacity,
                exiting: false,
                exit_at: time,
            };
            self.paint(
                song.revision,
                line,
                &theme,
                options,
                tuning,
                lw,
                lh,
                scale_factor,
                moment,
                atlas,
                quads,
            );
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

        bg
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        revision: u64,
        line: &Line,
        theme: &Theme,
        options: MotionOptions,
        tuning: TiltTuning,
        lw: f32,
        lh: f32,
        scale_factor: f32,
        moment: Moment,
        atlas: &mut GlyphAtlas,
        quads: &mut Vec<QuadInstance>,
    ) {
        if moment.opacity <= 0.002 {
            return;
        }
        let key = LayoutKey {
            revision,
            start_bits: line.start.to_bits(),
            lw_bits: lw.to_bits(),
            lh_bits: lh.to_bits(),
            font_scale_bits: options.font_scale.to_bits(),
            serif: options.serif,
            bold: options.bold,
            split_prob_bits: tuning.split_probability.to_bits(),
            tilt_prob_bits: tuning.tilt_style_probability.to_bits(),
        };
        let layout = self.get_or_insert(key, || {
            Rc::new(build_layout(line, lw, scale_factor, options, tuning, atlas))
        });

        let gap = if lw >= 640.0 { 16.0 } else { 12.0 };
        let total = layout.segments.iter().map(|s| s.height).sum::<f32>()
            + gap * layout.segments.len().saturating_sub(1) as f32;
        let mut top = lh * 0.5 - total * 0.5;
        let reveal_time = if moment.exiting { moment.exit_at } else { moment.time };
        let limit = reveal_limit(line, &layout.segments, reveal_time);
        for (index, segment) in layout.segments.iter().enumerate() {
            if index < limit {
                draw_segment(
                    quads,
                    atlas,
                    theme,
                    tuning.color_scheme,
                    segment,
                    lw * 0.5,
                    top,
                    moment,
                    scale_factor,
                );
            }
            top += segment.height + gap;
        }
    }
}

#[derive(Clone, Copy)]
struct Moment {
    time: f64,
    line_start: f64,
    opacity: f64,
    exiting: bool,
    exit_at: f64,
}

fn reveal_limit(line: &Line, segments: &[DrawnSegment], time: f64) -> usize {
    let mut starts = [0.0; MAX_ROWS];
    let count = segments.len().min(MAX_ROWS);
    for (slot, segment) in segments.iter().take(count).enumerate() {
        starts[slot] = segment.start;
    }
    visible_row_count(
        &starts[..count],
        time,
        line.start,
        RenderHints::of(line).render_end,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_segment(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &Theme,
    color_scheme: TiltColorScheme,
    segment: &DrawnSegment,
    center_x: f32,
    top: f32,
    moment: Moment,
    scale_factor: f32,
) {
    let anim_start = moment.line_start.max(segment.start - 0.25);
    let (row_opacity, row_y, row_scale) = row_pose(moment, anim_start, segment.tilt);
    let rgb = tilt_ink(theme, color_scheme, segment.tilt);
    let center_y = top + segment.height * 0.5;
    let moment = Moment {
        opacity: moment.opacity * row_opacity,
        ..moment
    };
    let row_tf = Transform2D::IDENTITY
        .translate(center_x, center_y + row_y)
        .scale(row_scale)
        .translate(-center_x, -center_y);

    for glyph in &segment.glyphs {
        draw_glyph(
            quads,
            atlas,
            segment,
            glyph,
            center_x,
            center_y,
            row_tf,
            moment,
            rgb,
            scale_factor,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glyph(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    segment: &DrawnSegment,
    glyph: &Glyph,
    center_x: f32,
    center_y: f32,
    row_tf: Transform2D,
    moment: Moment,
    rgb: Rgb,
    scale_factor: f32,
) {
    if glyph.space {
        return;
    }
    let anim_start = moment.line_start.max(segment.start - 0.25);
    let delay = glyph.index as f64 * if segment.tilt { 0.05 } else { 0.04 };
    let elapsed = moment.time - anim_start - delay;
    let alpha = (moment.opacity * tween(0.0, 1.0, elapsed, CHAR_ENTER, REVEAL)) as f32;
    if alpha <= 0.002 {
        return;
    }
    let y = if !segment.tilt {
        0.0
    } else {
        char_y(segment, glyph, elapsed)
    };
    let scale = pulse_scale(segment, glyph, moment.time);
    let x = center_x - segment.width * 0.5 + glyph.x + glyph.width * 0.5;
    let glyph_tf = row_tf.translate(x, center_y + y).scale(scale);
    glow::emit_word_quads_sheared(
        quads,
        atlas,
        &glyph.text,
        segment.font_px,
        glyph.style,
        glyph_tf,
        scale_factor,
        rgba(rgb, alpha),
        glyph.shear,
    );
}

fn row_pose(moment: Moment, anim_start: f64, tilt: bool) -> (f64, f32, f32) {
    if moment.exiting {
        let (opacity, y, scale) = leaving_row(moment.time - moment.exit_at, tilt);
        return (opacity, y as f32, scale as f32);
    }
    let duration = if tilt { ROW_ENTER_TILT } else { ROW_ENTER_NORMAL };
    let from_y = if tilt { 24.0 } else { 20.0 };
    let from_scale = if tilt { 0.92 } else { 1.0 };
    let elapsed = moment.time - anim_start;
    (
        tween(0.0, 1.0, elapsed, duration, REVEAL),
        tween(from_y, 0.0, elapsed, duration, REVEAL) as f32,
        tween(from_scale, 1.0, elapsed, duration, REVEAL) as f32,
    )
}

/// Row exit from the shown pose. `elapsed` is seconds since the column's exit instant.
pub fn leaving_row(elapsed: f64, tilt: bool) -> (f64, f64, f64) {
    let duration = if tilt { ROW_ENTER_TILT } else { ROW_ENTER_NORMAL };
    let y_to = if tilt { -16.0 } else { -12.0 };
    let scale_to = if tilt { 0.95 } else { 1.0 };
    (
        tween(1.0, 0.0, elapsed, duration, REVEAL),
        tween(0.0, y_to, elapsed, duration, REVEAL),
        tween(1.0, scale_to, elapsed, duration, REVEAL),
    )
}

fn char_y(segment: &DrawnSegment, glyph: &Glyph, elapsed: f64) -> f32 {
    let direction = if glyph.index % 2 == 0 { -1.0 } else { 1.0 };
    let from = direction * f64::from(segment.stagger) * 2.0;
    let to = direction * f64::from(segment.stagger);
    tween(from, to, elapsed, CHAR_ENTER, REVEAL) as f32
}

fn pulse_scale(segment: &DrawnSegment, glyph: &Glyph, time: f64) -> f32 {
    if glyph.space {
        return 1.0;
    }
    let Some(timing) = segment.timings.iter().find(|t| t.index == glyph.index) else {
        return 1.0;
    };
    let factor = if segment.tilt { 0.18 } else { 0.15 };
    (1.0 + char_pulse(time, timing.start, timing.end) * factor) as f32
}

fn tilt_ink(theme: &Theme, scheme: TiltColorScheme, tilt: bool) -> Rgb {
    match scheme {
        TiltColorScheme::AccentAll => theme.accent,
        TiltColorScheme::PrimaryAll => theme.primary,
        TiltColorScheme::Swap if tilt => theme.primary,
        TiltColorScheme::Swap => theme.accent,
        TiltColorScheme::Default if tilt => theme.accent,
        TiltColorScheme::Default => theme.primary,
    }
}

fn build_layout(
    line: &Line,
    lw: f32,
    scale_factor: f32,
    options: MotionOptions,
    tuning: TiltTuning,
    atlas: &mut GlyphAtlas,
) -> TiltLayout {
    let viewport = lw.max(1.0);
    let available = viewport.max(320.0) * 0.85;
    let base = (viewport * 0.06875).max(90.0 * options.font_scale);
    let normal_style = font_style_for(options, false);
    let tilt_style = font_style_for(options, false);

    let arrangement = arrange(&line.text, line.start, tuning, available, |text, tilt| {
        if tilt {
            graphemes(text)
                .iter()
                .map(|g| measure_word_css(atlas, g, base, scale_factor, tilt_style))
                .sum()
        } else {
            measure_word_css(atlas, text, base, scale_factor, normal_style)
        }
    });

    let times = segment_times(line, &arrangement.segments);
    let base_scale = options.font_scale * arrangement.scale;
    let stagger = (viewport * 0.06875 * base_scale).min(90.0 * base_scale) / 6.0;
    let segments = arrangement
        .segments
        .iter()
        .zip(times)
        .map(|(segment, (start, end))| {
            drawn_segment(
                line,
                segment,
                start..end,
                viewport,
                base_scale,
                stagger,
                scale_factor,
                normal_style,
                tilt_style,
                atlas,
            )
        })
        .collect();
    TiltLayout { segments }
}

#[allow(clippy::too_many_arguments)]
fn drawn_segment(
    line: &Line,
    segment: &Segment,
    timing: std::ops::Range<f64>,
    viewport: f32,
    base_scale: f32,
    stagger: f32,
    scale_factor: f32,
    normal_style: FontStyleKind,
    tilt_style: FontStyleKind,
    atlas: &mut GlyphAtlas,
) -> DrawnSegment {
    let (start, end) = (timing.start, timing.end);
    let boost = if segment.short_last && !segment.tilt { 1.18 } else { 1.0 };
    let font_px = display_px(viewport, base_scale, boost);
    let spacing = font_px * if segment.tilt { 0.15 } else { 0.08 };
    let min_space = font_px * if segment.tilt { 0.35 } else { 0.25 };
    let shear_tan = SYNTHETIC_ITALIC_DEGREES.to_radians().tan();
    let style = if segment.tilt { tilt_style } else { normal_style };

    let mut glyphs = Vec::new();
    let mut x = 0.0;
    let mut non_space = 0;
    for grapheme in graphemes(&segment.text) {
        let space = is_space(&grapheme);
        let mut width = measure_word_css(atlas, &grapheme, font_px, scale_factor, style);
        if space {
            width = width.max(min_space);
        }
        let shear = if segment.tilt && !space { shear_tan } else { 0.0 };
        glyphs.push(Glyph {
            style,
            text: grapheme,
            x,
            width,
            space,
            index: non_space,
            shear,
        });
        if !space {
            non_space += 1;
        }
        x += width + spacing;
    }
    let words = &line.words[word_range(segment.char_offset, &segment.text, &line.text, &line.words)];
    DrawnSegment {
        glyphs,
        font_px,
        tilt: segment.tilt,
        width: x,
        height: font_px * if segment.tilt { 1.25 } else { 1.35 },
        stagger,
        start,
        timings: char_timings(&segment.text, start, end, words),
    }
}

fn display_px(viewport: f32, base_scale: f32, boost: f32) -> f32 {
    let min = 50.0 * base_scale * boost;
    let preferred = viewport * 0.06875 * base_scale * boost;
    let max = 90.0 * base_scale * boost;
    preferred.clamp(min, max)
}

fn char_timings(segment: &str, start: f64, end: f64, words: &[Word]) -> Vec<CharTiming> {
    let count = graphemes(segment).into_iter().filter(|g| !is_space(g)).count();
    if count == 0 {
        return Vec::new();
    }
    let mut timings = Vec::new();
    if !words.is_empty() {
        for word in words {
            let pieces = graphemes(&word.text)
                .into_iter()
                .filter(|g| !is_space(g))
                .count();
            if pieces == 0 {
                continue;
            }
            let each = (word.end - word.start).max(0.05) / pieces as f64;
            for n in 0..pieces {
                if timings.len() == count {
                    break;
                }
                timings.push(CharTiming {
                    index: timings.len(),
                    start: word.start + n as f64 * each,
                    end: word.start + (n as f64 + 1.0) * each,
                });
            }
        }
    }
    if timings.len() == count {
        return timings;
    }
    let each = (end - start).max(0.3) / count as f64;
    (0..count)
        .map(|index| CharTiming {
            index,
            start: start + index as f64 * each,
            end: start + (index as f64 + 1.0) * each,
        })
        .collect()
}

fn graphemes(text: &str) -> Vec<String> {
    grapheme_ranges(text)
        .into_iter()
        .map(|range| text[range].to_owned())
        .collect()
}

fn is_space(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_js_space)
}

/// `sin` fraction used everywhere the original style rolls a layout decision.
pub fn seeded(seed: f64, offset: f64) -> f64 {
    let x = (seed * 1000.0 + offset).sin() * 10000.0;
    x - x.floor()
}

/// How many rows `char_count` characters become.
pub fn line_count(char_count: usize, seed: f64, split_probability: f64) -> usize {
    let normalized = (char_count as f64 + LOG_OFFSET).ln() / (CHAR_REF + LOG_OFFSET).ln();
    let score = normalized * (seeded(seed, 1.0) * 0.6 + 0.7) * split_probability;
    let rows = LINE_THRESHOLDS
        .iter()
        .position(|threshold| score < *threshold)
        .map_or(MAX_ROWS, |index| index + 1);
    rows.min(MAX_ROWS)
}

/// Splits `text` the way the tilt style does. `measure(text, tilt)` is the unscaled row width.
pub fn arrange(
    text: &str,
    seed: f64,
    tuning: TiltTuning,
    available: f32,
    mut measure: impl FnMut(&str, bool) -> f32,
) -> Arrangement {
    let pieces = if ellipsis_only(text) {
        vec![text.to_owned()]
    } else {
        let count = line_count(text.trim().chars().count(), seed, tuning.split_probability);
        split_sentences(text, count, seed)
    };
    let mut segments = segments_from(&pieces);
    if let Some(index) = pick_tilt(segments.len(), seed, tuning.tilt_style_probability) {
        segments[index].tilt = true;
    }
    if let Some(replaced) = resplit(&segments, text, seed, tuning, available, &mut measure) {
        return replaced;
    }
    let scale = shrink_to_fit(&segments, available, &mut measure);
    mark_short_last(&mut segments);
    Arrangement { segments, scale }
}

fn ellipsis_only(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| matches!(c, '.' | '…' | '·' | '。') || is_js_space(c))
}

fn segments_from(pieces: &[String]) -> Vec<Segment> {
    let mut offset = 0;
    let mut segments = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let leading = piece.chars().count() - piece.trim_start().chars().count();
        segments.push(Segment {
            text: piece.trim().to_owned(),
            tilt: false,
            short_last: false,
            char_offset: offset + leading,
        });
        offset += piece.chars().count();
    }
    segments
}

fn pick_tilt(count: usize, seed: f64, probability: f64) -> Option<usize> {
    let candidates: Vec<usize> = (0..count)
        .filter(|i| seeded(seed, 100.0 + *i as f64) < probability)
        .collect();
    let pick = (seeded(seed, 200.0) * candidates.len() as f64).floor() as usize;
    candidates.get(pick).copied()
}

fn resplit(
    segments: &[Segment],
    text: &str,
    seed: f64,
    tuning: TiltTuning,
    available: f32,
    measure: &mut impl FnMut(&str, bool) -> f32,
) -> Option<Arrangement> {
    let (tilt_over, normal_over) = overflow(segments, available, measure);
    if tilt_over.max(normal_over) < RESPLIT_THRESHOLD {
        return None;
    }
    let target_width = available * (RESPLIT_THRESHOLD - 0.15);
    let estimated = measure(text, false);
    let extra = (segments.len() + 1)
        .max((estimated / target_width).ceil() as usize)
        .min(MAX_ROWS);
    if extra <= segments.len() {
        return None;
    }
    let mut segments = segments_from(&split_sentences(text, extra, seed));
    if seeded(seed, 300.0) < tuning.tilt_style_probability && !segments.is_empty() {
        let pick = (seeded(seed, 301.0) * segments.len() as f64).floor() as usize;
        if let Some(segment) = segments.get_mut(pick) {
            segment.tilt = true;
        }
    }
    let scale = resplit_scale(&segments, available, measure);
    mark_short_last(&mut segments);
    Some(Arrangement { segments, scale })
}

fn resplit_scale(
    segments: &[Segment],
    available: f32,
    measure: &mut impl FnMut(&str, bool) -> f32,
) -> f32 {
    if let Some(tilt) = segments.iter().find(|segment| segment.tilt) {
        let width = measure(&tilt.text, true);
        return if width > available {
            (available / width).max(SCALE_FLOOR_TILT)
        } else {
            1.0
        };
    }
    match widest(segments, false, measure) {
        Some((_, width)) if width > available => (available / width).max(SCALE_FLOOR_NORMAL),
        _ => 1.0,
    }
}

fn shrink_to_fit(
    segments: &[Segment],
    available: f32,
    measure: &mut impl FnMut(&str, bool) -> f32,
) -> f32 {
    let (tilt_over, normal_over) = overflow(segments, available, measure);
    if tilt_over.max(normal_over) <= 1.0 {
        return 1.0;
    }
    if tilt_over >= normal_over {
        if let Some((_, width)) = widest(segments, true, measure) {
            return (available / width).max(SCALE_FLOOR_TILT);
        }
    }
    widest(segments, false, measure)
        .map_or(1.0, |(_, width)| (available / width).max(SCALE_FLOOR_NORMAL))
}

fn overflow(
    segments: &[Segment],
    available: f32,
    measure: &mut impl FnMut(&str, bool) -> f32,
) -> (f32, f32) {
    let tilt_over = widest(segments, true, measure)
        .map_or(0.0, |(_, width)| if width > 0.0 { width / available } else { 0.0 });
    let normal_over = widest(segments, false, measure)
        .map_or(0.0, |(_, width)| if width > 0.0 { width / available } else { 0.0 });
    (tilt_over, normal_over)
}

fn widest<'a>(
    segments: &'a [Segment],
    tilt: bool,
    measure: &mut impl FnMut(&str, bool) -> f32,
) -> Option<(&'a Segment, f32)> {
    let mut best: Option<(&'a Segment, f32)> = None;
    for segment in segments.iter().filter(|s| s.tilt == tilt) {
        let width = measure(&segment.text, tilt);
        if best.map_or(true, |(_, w)| width > w) {
            best = Some((segment, width));
        }
    }
    best
}

fn mark_short_last(segments: &mut [Segment]) {
    if segments.len() < 2 {
        return;
    }
    let last = segments.len() - 1;
    let last_len = segments[last].text.trim().chars().count();
    let prev_len = segments[last - 1].text.chars().count();
    if !segments[last].tilt && last_len <= 2 && last_len * 2 <= prev_len {
        segments[last].short_last = true;
    }
}

/// Start and end of each row, taken from the words that overlap it.
pub fn segment_times(line: &Line, segments: &[Segment]) -> Vec<(f64, f64)> {
    let fallback = RenderHints::of(line).render_end;
    segments
        .iter()
        .map(|segment| {
            let words =
                &line.words[word_range(segment.char_offset, &segment.text, &line.text, &line.words)];
            match (words.first(), words.last()) {
                (Some(first), Some(last)) => (first.start, last.end),
                _ => (line.start, fallback),
            }
        })
        .collect()
}

fn word_range(char_offset: usize, segment: &str, full: &str, words: &[Word]) -> std::ops::Range<usize> {
    if char_offset >= full.chars().count() {
        return 0..words.len();
    }
    let segment_end = char_offset + segment.chars().count();
    let mut pos = 0;
    let mut start_word = 0;
    let mut end_word = words.len();
    for (index, word) in words.iter().enumerate() {
        let Some(word_start) = find_from(full, &word.text, pos) else {
            pos += word.text.chars().count();
            continue;
        };
        let word_end = word_start + word.text.chars().count();
        if word_start <= char_offset && word_end > char_offset {
            start_word = index;
        }
        if word_start < segment_end && word_end >= segment_end {
            end_word = index + 1;
            break;
        }
        pos = word_end;
    }
    start_word..end_word
}

fn find_from(haystack: &str, needle: &str, from_char: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from_char);
    }
    let hay: Vec<char> = haystack.chars().collect();
    let needle: Vec<char> = needle.chars().collect();
    hay.get(from_char..)?
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
        .map(|at| at + from_char)
}

/// Last row that has reached its reveal lead, or `None` outside the line's window.
pub fn revealed_through(time: f64, starts: &[f64], line_start: f64, render_end: f64) -> Option<usize> {
    let count = visible_row_count(starts, time, line_start, render_end);
    count.checked_sub(1)
}

/// How many rows are on screen at `time`, including a line frozen at its exit instant.
pub fn visible_row_count(starts: &[f64], time: f64, line_start: f64, render_end: f64) -> usize {
    if time < line_start - 0.1 || time > render_end {
        return 0;
    }
    starts
        .iter()
        .enumerate()
        .filter(|(_, start)| time >= *start - 0.25)
        .map(|(index, _)| index + 1)
        .max()
        .unwrap_or(0)
}

/// The original per-character pulse: a sine while the character is sung, then a short afterglow floor.
pub fn char_pulse(time: f64, start: f64, end: f64) -> f64 {
    let duration = (end - start).max(0.05).clamp(0.2, 0.9);
    let elapsed = time - start;
    if elapsed < 0.0 {
        return 0.0;
    }
    if elapsed <= duration {
        return (elapsed / duration * std::f64::consts::PI).sin();
    }
    let after = elapsed - duration;
    let ramp = duration * 1.2;
    if after >= ramp {
        0.25
    } else {
        0.25 * after / ramp
    }
}
