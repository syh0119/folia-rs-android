//! Cadenza (心象) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/cadenza/`
//! (`mod.rs`, `envelopes.rs`, `place.rs`, `tuning.rs`) and `VisualizerCadenza.js`.
//!
//! One active line broken into word fragments scattered around a larger hero word,
//! chased with closed-form exponential smoothing envelopes, per-word / per-grapheme glow,
//! and gentle `audio.power` lift & float. Zero invented beat shake.

use std::rc::Rc;

use folia_core::{AnimationIntensity, Line, Theme};
use folia_lyrics::{RenderHints, Reveal, Transition, active_line};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;
use crate::upstream_glow::{
    self as glow, Transform2D, bg_clear_color, font_style_for, intensity_from_i32,
    measure_word_css, rgba, theme_for,
};

pub const FONT_SCALE: f32 = 1.12;
pub const WIDTH_RATIO: f64 = 0.72;
pub const MOTION: f64 = 1.0;
pub const GLOW: f64 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Waiting,
    Active,
    Passed,
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub hints: RenderHints,
    pub last_word_end: f64,
    pub enter: f64,
    pub exit: f64,
    pub hold: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct WordPose {
    pub scale: f64,
    pub rotation: f64,
    pub alpha: f64,
    pub glow: f64,
    pub mix: f64,
    pub drift_x: f64,
    pub drift_y: f64,
}

/// The placement fields `motion` needs. Kept together so the chase stays one call.
#[derive(Debug, Clone, Copy)]
pub struct WordMotion {
    pub scale: f64,
    pub passed_rotate: f64,
    pub drift_x: f64,
    pub drift_y: f64,
    pub start: f64,
    pub end: f64,
    pub line_start: f64,
    pub motion_amount: f64,
}

pub fn timing_of(line: &Line) -> Timing {
    let hints = RenderHints::of(line);
    let phases = hints.phases(line);
    Timing {
        hints,
        last_word_end: line.words.last().map_or(line.end, |word| word.end),
        enter: phases.enter,
        exit: phases.exit,
        hold: phases.hold,
    }
}

pub fn graphemes(text: &str) -> Vec<String> {
    text.chars().map(|ch| ch.to_string()).collect()
}

pub fn is_cjk_text(text: &str) -> bool {
    text.chars().any(|ch| {
        ('\u{4e00}'..='\u{9fa5}').contains(&ch)
            || ('\u{3040}'..='\u{30ff}').contains(&ch)
            || ('\u{ac00}'..='\u{d7af}').contains(&ch)
    })
}

#[inline]
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

#[inline]
fn ease_out_cubic(value: f64) -> f64 {
    1.0 - (1.0 - clamp(value, 0.0, 1.0)).powi(3)
}

#[inline]
fn ease_in_out_quad(value: f64) -> f64 {
    let t = clamp(value, 0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

#[inline]
fn mix(from: f64, to: f64, amount: f64) -> f64 {
    from + (to - from) * amount
}

pub fn status(time: f64, timing: &Timing, start: f64, end: f64) -> Status {
    let active_end = if timing.hints.reveal == Reveal::Instant {
        timing.hints.render_end
    } else {
        end
    };
    if time >= start - lookahead(timing.hints.reveal) && time <= active_end {
        Status::Active
    } else if time > active_end {
        Status::Passed
    } else {
        Status::Waiting
    }
}

fn lookahead(reveal: Reveal) -> f64 {
    match reveal {
        Reveal::Fast => 0.045,
        Reveal::Instant => 0.0,
        Reveal::Normal => 0.18,
    }
}

pub fn glow_envelope(time: f64, timing: &Timing, start: f64, end: f64) -> f64 {
    match timing.hints.reveal {
        Reveal::Instant => instant_glow(time, start, timing.hints.render_end),
        Reveal::Fast => fast_glow(time, start, end),
        Reveal::Normal => normal_glow(time, start, end),
    }
}

fn instant_glow(time: f64, start: f64, active_end: f64) -> f64 {
    if time < start || time > active_end {
        return 0.0;
    }
    keyframed_glow(clamp((time - start) / 0.067, 0.0, 1.0))
}

fn fast_glow(time: f64, start: f64, end: f64) -> f64 {
    if time < start {
        return 0.0;
    }
    if time <= end {
        let progress = clamp((time - start) / (end - start).max(0.045), 0.0, 1.0);
        return if progress < 0.14 {
            ease_out_cubic(progress / 0.14)
        } else if progress < 0.82 {
            1.0
        } else {
            mix(1.0, 0.92, (progress - 0.82) / 0.18)
        };
    }
    (1.0 - clamp((time - end) / 0.14, 0.0, 1.0)).powi(2)
}

fn normal_glow(time: f64, start: f64, end: f64) -> f64 {
    if time < start {
        return 0.0;
    }
    if time <= end {
        let progress = clamp((time - start) / (end - start).max(0.1), 0.0, 1.0);
        return if progress < 0.18 {
            ease_out_cubic(progress / 0.18)
        } else if progress < 0.9 {
            1.0
        } else {
            mix(1.0, 0.9, (progress - 0.9) / 0.1)
        };
    }
    0.9 * (1.0 - clamp((time - end) / 0.9, 0.0, 1.0)).powi(2)
}

fn keyframed_glow(progress: f64) -> f64 {
    if progress <= 0.0 || progress >= 1.0 {
        return 0.0;
    }
    if progress < 0.3 {
        ease_out_cubic(progress / 0.3)
    } else {
        1.0 - clamp((progress - 0.3) / 0.7, 0.0, 1.0)
    }
}

pub fn body_mix(time: f64, timing: &Timing, start: f64, end: f64) -> f64 {
    if timing.hints.reveal == Reveal::Instant {
        return if time < start {
            0.0
        } else if time <= timing.hints.render_end {
            1.0
        } else {
            0.0
        };
    }
    if time < start {
        return 0.0;
    }
    if time <= end {
        let floor = if timing.hints.reveal == Reveal::Fast {
            0.045
        } else {
            0.01
        };
        return clamp((time - start) / (end - start).max(floor), 0.0, 1.0);
    }
    let fade = if timing.hints.reveal == Reveal::Fast {
        0.12
    } else {
        0.8
    };
    1.0 - clamp((time - end) / fade, 0.0, 1.0)
}

pub fn char_glow(time: f64, end: f64, glyph_start: f64, glyph_end: f64) -> f64 {
    let duration = (glyph_end - glyph_start).max(0.001);
    let active = if time - glyph_start <= 0.0 {
        0.0
    } else {
        keyframed_glow((time - glyph_start) / (duration * 6.0))
    };
    if time <= end {
        active
    } else {
        active * (1.0 - clamp((time - end) / 0.9, 0.0, 1.0)).powi(2)
    }
}

pub fn passed_drift(time: f64, end: f64) -> f64 {
    if time <= end {
        0.0
    } else {
        ease_in_out_quad(clamp((time - end) / 5.0, 0.0, 1.0))
    }
}

pub fn line_fade(time: f64, line: &Line, timing: &Timing) -> (f64, f64) {
    if timing.hints.transition == Transition::None {
        return (1.0, 1.0);
    }
    let pass = timing.last_word_end.max(line.start) + timing.hold;
    if timing.hints.transition == Transition::Fast {
        return fast_line(
            time,
            line.start,
            timing.hints.render_end,
            timing.enter,
            timing.exit,
            pass,
        );
    }
    let pre = 0.1_f64.min(timing.enter * 0.35);
    let enter = ease_out_cubic(clamp(
        (time - (line.start - pre)) / (timing.enter + pre),
        0.0,
        1.0,
    ));
    let mut opacity = enter;
    let mut scale = mix(0.9, 1.0, enter);
    let exit_start = pass.max(timing.hints.render_end - timing.exit);
    let exit = ease_out_cubic(clamp((time - exit_start) / timing.exit, 0.0, 1.0));
    if exit > 0.0 {
        opacity *= 1.0 - exit;
        scale = mix(scale, 1.1, exit);
    }
    (clamp(opacity, 0.0, 1.0), scale)
}

fn fast_line(
    time: f64,
    start: f64,
    render_end: f64,
    enter: f64,
    exit: f64,
    pass: f64,
) -> (f64, f64) {
    let entered = ease_out_cubic(clamp((time - start) / enter, 0.0, 1.0));
    let mut opacity = mix(0.65, 1.0, entered);
    let mut scale = mix(0.97, 1.0, entered);
    let exit_start = (start + enter + 0.01).max(pass).max(render_end - exit);
    let leaving = ease_out_cubic(clamp((time - exit_start) / exit, 0.0, 1.0));
    if leaving > 0.0 {
        opacity = mix(opacity, 0.0, leaving);
        scale = mix(scale, 1.03, leaving);
    }
    (clamp(opacity, 0.0, 1.0), scale)
}

/// Scale, rotation and alpha chased with the original rates. Glow and colour follow their curves.
pub fn motion(
    word: &WordMotion,
    time: f64,
    timing: &Timing,
    intensity: AnimationIntensity,
) -> WordPose {
    let WordMotion {
        scale,
        passed_rotate,
        drift_x,
        drift_y,
        start,
        end,
        line_start,
        motion_amount,
    } = *word;
    let reveal = timing.hints.reveal;
    let active_at = start - lookahead(reveal);
    let passed_at = if reveal == Reveal::Instant {
        timing.hints.render_end
    } else {
        end
    };
    let now = status(time, timing, start, end);
    let pulse = if now == Status::Active && reveal != Reveal::Instant {
        1.0 + (time * 10.0 + start * 5.0).sin() * 0.04 * motion_amount
    } else {
        1.0
    };
    let waiting_scale = (scale * 0.5).max(0.5);
    let active_scale = if reveal == Reveal::Instant {
        scale
    } else {
        scale * 1.3
    };
    let rest = if reveal == Reveal::Instant {
        0.0
    } else if intensity == AnimationIntensity::Chaotic {
        0.9
    } else {
        0.82
    };
    let drift = if reveal == Reveal::Instant {
        0.0
    } else {
        passed_drift(time, end)
    };
    let born_active = reveal == Reveal::Instant && line_start >= start;
    let born_scale = if born_active { scale } else { waiting_scale };
    let scale_at = chase(
        Chase {
            origin: line_start,
            active_at,
            passed_at,
            born: born_scale,
            waiting: waiting_scale,
            active: active_scale,
            passed: scale,
            rate: 11.0,
        },
        time,
    );
    let born_rotation = if born_active {
        0.0
    } else {
        (if line_start < active_at { 20.0 } else { 0.0 }) + 16.0
    };
    WordPose {
        scale: if now == Status::Active && reveal != Reveal::Instant {
            scale_at * pulse
        } else {
            scale_at
        },
        rotation: chase(
            Chase {
                origin: line_start,
                active_at,
                passed_at,
                born: born_rotation,
                waiting: 20.0,
                active: 0.0,
                passed: passed_rotate * drift,
                rate: 11.0,
            },
            time,
        ),
        alpha: chase(
            Chase {
                origin: line_start,
                active_at,
                passed_at,
                born: if born_active { 1.0 } else { 0.0 },
                waiting: 0.0,
                active: 1.0,
                passed: rest,
                rate: 14.0,
            },
            time,
        ),
        glow: glow_envelope(time, timing, start, end),
        mix: body_mix(time, timing, start, end),
        drift_x: if now == Status::Passed {
            drift_x * drift
        } else {
            0.0
        },
        drift_y: if now == Status::Passed {
            drift_y * drift
        } else {
            0.0
        },
    }
}

struct Chase {
    origin: f64,
    active_at: f64,
    passed_at: f64,
    born: f64,
    waiting: f64,
    active: f64,
    passed: f64,
    rate: f64,
}

/// Exponential chase. `born` is the value when the line appears; targets then step at the status changes.
fn chase(chase: Chase, time: f64) -> f64 {
    let Chase {
        origin,
        active_at,
        passed_at,
        born,
        waiting,
        active,
        passed,
        rate,
    } = chase;
    let mut value = born;
    let mut cursor = origin;
    if active_at > cursor {
        if time <= active_at {
            return lag(value, waiting, time - cursor, rate);
        }
        value = lag(value, waiting, active_at - cursor, rate);
        cursor = active_at;
    }
    if time <= passed_at {
        return lag(value, active, time - cursor, rate);
    }
    value = lag(value, active, (passed_at - cursor).max(0.0), rate);
    lag(value, passed, time - passed_at, rate)
}

#[inline]
fn lag(from: f64, to: f64, elapsed: f64, rate: f64) -> f64 {
    if elapsed <= 0.0 {
        from
    } else {
        to + (from - to) * (-rate * elapsed).exp()
    }
}

// ---------------------------------------------------------------------------
// Placement (`cadenza/place.rs`)
// ---------------------------------------------------------------------------

/// One glyph of a placed fragment, with its left edge and sung interval.
#[derive(Debug, Clone)]
pub struct Glyph {
    pub text: String,
    pub offset: f32,
    pub start: f64,
    pub end: f64,
}

/// A word fragment after collision. Coordinates are pixels from the cloud's origin.
#[derive(Debug, Clone)]
pub struct Placement {
    pub text: String,
    pub word_index: usize,
    pub start: f64,
    pub end: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub passed_rotate: f64,
    pub passed_drift_x: f64,
    pub passed_drift_y: f64,
    pub emphasis: f64,
    pub glyphs: Vec<Glyph>,
    pub interlude: bool,
    pub cjk: bool,
}

struct Range {
    index: usize,
    start: usize,
    end: usize,
    word_start: f64,
    word_end: f64,
    word_text: String,
}

struct Fragment {
    word_index: usize,
    line_index: usize,
    fragment_index: usize,
    text: String,
    word_text: String,
    start_in_word: usize,
    word_len: usize,
    word_start: f64,
    word_end: f64,
    start_x: f64,
    end_x: f64,
    split: bool,
    primary: bool,
}

struct Plan {
    fragment: usize,
    line_index: usize,
    emphasis: f64,
    base_x: f64,
    base_y: f64,
    width: f64,
    height: f64,
    scale: f64,
    collision_width: f64,
    collision_height: f64,
    padding: f64,
    step: f64,
}

struct Spot {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

pub fn font_px(
    viewport_width: f32,
    grapheme_count: usize,
    word_count: usize,
    lyrics_scale: f32,
) -> f32 {
    let width_base = (viewport_width * 0.086).clamp(34.0, 94.0);
    let length_penalty = if grapheme_count > 12 {
        ((grapheme_count - 12) as f32 * 1.8).min(34.0)
    } else {
        0.0
    };
    let density = if word_count > 7 {
        ((word_count - 7) as f32 * 1.5).min(18.0)
    } else {
        0.0
    };
    let chosen = (width_base - length_penalty - density).clamp(28.0, 104.0);
    (chosen * FONT_SCALE * lyrics_scale).clamp(24.0, 132.0)
}

pub fn build_placements(
    line: &Line,
    width: f32,
    height: f32,
    lyrics_scale: f32,
    intensity: AnimationIntensity,
    width_ratio: f64,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<Placement> {
    let chars = graphemes(&line.text);
    if chars.is_empty() || width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let px = font_px(width, chars.len(), line.words.len().max(1), lyrics_scale);
    let widths = measure_widths(&chars, px, style, scale_factor, atlas);
    let limit = max_width(width, chars.len(), width_ratio);
    let rows = wrap(&chars, &widths, limit);
    let ranges = word_ranges(line, &chars);
    let fragments = fragments(&chars, &widths, &rows, &ranges);
    scatter(line, &fragments, px, limit, intensity, style, scale_factor, atlas)
}

fn measure_widths(
    chars: &[String],
    font_px: f32,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<f32> {
    chars
        .iter()
        .map(|glyph| {
            let measured = measure_word_css(atlas, glyph, font_px, scale_factor, style);
            if measured > 0.0 {
                measured
            } else if is_cjk_text(glyph) {
                font_px
            } else {
                font_px * 0.5
            }
        })
        .collect()
}

fn max_width(viewport: f32, grapheme_count: usize, width_ratio: f64) -> f32 {
    let available = (viewport - 48.0).max(120.0);
    let min_width = 220.0_f32.min(available);
    let compression = if grapheme_count > 12 {
        (0.92 - (grapheme_count - 12) as f64 * 0.018).clamp(0.62, 0.92)
    } else {
        0.92
    };
    ((viewport as f64) * width_ratio * compression)
        .min(820.0)
        .clamp(f64::from(min_width), f64::from(available)) as f32
}

fn wrap(chars: &[String], widths: &[f32], max_width: f32) -> Vec<(usize, usize)> {
    let mut rows = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        index = skip_spaces(chars, index);
        if index >= chars.len() {
            break;
        }
        let start = index;
        let (mut end, break_at) = take_row(chars, widths, start, max_width);
        if end < chars.len()
            && let Some(at) = break_at.filter(|&at| at > start)
        {
            end = at;
        }
        while end > start && is_space(&chars[end - 1]) {
            end -= 1;
        }
        if end == start {
            end = (start + 1).min(chars.len());
        }
        rows.push((start, end));
        index = end;
    }
    rows
}

fn take_row(
    chars: &[String],
    widths: &[f32],
    start: usize,
    max_width: f32,
) -> (usize, Option<usize>) {
    let mut end = start;
    let mut width = 0.0_f32;
    let mut break_at = None;
    while end < chars.len() {
        if width + widths[end] > max_width && end > start {
            break;
        }
        width += widths[end];
        end += 1;
        if is_space(&chars[end - 1]) {
            break_at = Some(end);
        }
    }
    (end, break_at)
}

fn skip_spaces(chars: &[String], mut index: usize) -> usize {
    while index < chars.len() && is_space(&chars[index]) {
        index += 1;
    }
    index
}

fn is_space(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

fn word_ranges(line: &Line, chars: &[String]) -> Vec<Range> {
    let mut cursor = 0;
    line.words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let target = graphemes(&word.text);
            let found = find_sequence(chars, &target, cursor);
            let start = found.unwrap_or(cursor.min(chars.len()));
            let end = (start + target.len()).min(chars.len()).max(start);
            cursor = end;
            Range {
                index,
                start,
                end,
                word_start: word.start,
                word_end: word.end,
                word_text: word.text.clone(),
            }
        })
        .collect()
}

fn find_sequence(chars: &[String], target: &[String], from: usize) -> Option<usize> {
    let last = chars.len().checked_sub(target.len())?;
    if target.is_empty() || from > last {
        return None;
    }
    (from..=last).find(|&index| chars[index..index + target.len()] == *target)
}

fn fragments(
    chars: &[String],
    widths: &[f32],
    rows: &[(usize, usize)],
    ranges: &[Range],
) -> Vec<Fragment> {
    let mut raw = Vec::new();
    let mut per_line = vec![0; rows.len()];
    for (line_index, &(row_start, row_end)) in rows.iter().enumerate() {
        for range in ranges {
            if range.end <= row_start || range.start >= row_end {
                continue;
            }
            let start = range.start.max(row_start);
            let end = range.end.min(row_end);
            if start >= end {
                continue;
            }
            let fragment_index = per_line[line_index];
            per_line[line_index] += 1;
            raw.push(Fragment {
                word_index: range.index,
                line_index,
                fragment_index,
                text: chars[start..end].join(""),
                word_text: range.word_text.clone(),
                start_in_word: start - range.start,
                word_len: (range.end - range.start).max(1),
                word_start: range.word_start,
                word_end: range.word_end,
                start_x: sum_widths(widths, row_start, start),
                end_x: sum_widths(widths, row_start, end),
                split: false,
                primary: false,
            });
        }
    }
    mark_splits(&mut raw);
    raw
}

fn sum_widths(widths: &[f32], from: usize, to: usize) -> f64 {
    widths[from..to].iter().map(|width| f64::from(*width)).sum()
}

fn mark_splits(raw: &mut [Fragment]) {
    let mut counts = Vec::new();
    for fragment in raw.iter() {
        if counts.len() <= fragment.word_index {
            counts.resize(fragment.word_index + 1, 0);
        }
        counts[fragment.word_index] += 1;
    }
    let mut seen = vec![0; counts.len()];
    for fragment in raw.iter_mut() {
        let count = counts.get(fragment.word_index).copied().unwrap_or(1);
        let index = seen.get(fragment.word_index).copied().unwrap_or(0);
        if fragment.word_index < seen.len() {
            seen[fragment.word_index] += 1;
        }
        fragment.split = count > 1;
        fragment.primary = index == 0;
    }
}

#[allow(clippy::too_many_arguments)]
fn scatter(
    line: &Line,
    fragments: &[Fragment],
    font_px: f32,
    max_width: f32,
    intensity: AnimationIntensity,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<Placement> {
    let line_height =
        (f64::from(font_px) * if is_cjk_text(&line.text) { 1.22 } else { 1.1 }).round();
    let total_height =
        (fragments.iter().map(|f| f.line_index).max().unwrap_or(0) + 1) as f64 * line_height;
    let (base_scale, margin) = base_scale(intensity);
    let emphasis = emphasis_of(fragments, line.is_interlude());
    let mut plans = build_plans(
        fragments,
        &emphasis,
        font_px,
        line_height,
        total_height,
        base_scale,
        margin,
    );
    plans.sort_by(|a, b| {
        b.emphasis
            .total_cmp(&a.emphasis)
            .then(a.line_index.cmp(&b.line_index))
            .then_with(|| {
                fragments[a.fragment]
                    .start_x
                    .total_cmp(&fragments[b.fragment].start_x)
            })
    });
    let hero = hero_metrics(&plans);
    let mut occupied = Vec::new();
    let mut placed = Vec::with_capacity(plans.len());
    for plan in &plans {
        let (x, y) = choose_spot(
            plan,
            fragments,
            &hero,
            max_width,
            total_height,
            line_height,
            &occupied,
        );
        occupied.push(rect(x, y, plan));
        placed.push(finish(
            line,
            &fragments[plan.fragment],
            plan,
            x,
            y,
            font_px,
            style,
            scale_factor,
            atlas,
            intensity,
        ));
    }
    placed
}

fn base_scale(intensity: AnimationIntensity) -> (f64, f64) {
    match intensity {
        AnimationIntensity::Calm => (1.0, 4.0),
        AnimationIntensity::Chaotic => (1.02, 6.0),
        AnimationIntensity::Normal => (1.01, 6.0),
    }
}

fn emphasis_of(fragments: &[Fragment], interlude: bool) -> Vec<f64> {
    let mut emphasis = vec![
        1.0;
        fragments
            .iter()
            .map(|f| f.word_index)
            .max()
            .map_or(0, |i| i + 1)
    ];
    if interlude {
        return emphasis;
    }
    let primary: Vec<_> = fragments.iter().filter(|fragment| fragment.primary).collect();
    let mut best: Option<(usize, f64)> = None;
    for fragment in primary
        .iter()
        .filter(|fragment| !fragment.split && !fragment.text.trim().is_empty())
    {
        let count = fragment
            .word_len
            .max(graphemes(&fragment.word_text).len())
            .max(1);
        let semantic = if is_cjk_text(&fragment.word_text) {
            0.18
        } else {
            (count as f64 * 0.08).min(0.36)
        };
        let center = 1.0
            - (fragment.word_index as f64 - (primary.len() - 1) as f64 / 2.0).abs()
                / primary.len().max(1) as f64;
        let score = semantic + center * 0.18;
        if best.is_none_or(|(_, held)| score > held) {
            best = Some((fragment.word_index, score));
        }
    }
    if let Some((index, score)) = best {
        let boost = 1.0 + clamp(score - 0.48, 0.0, 0.52);
        if index < emphasis.len() {
            emphasis[index] = 1.46 * boost;
        }
    }
    emphasis
}

fn build_plans(
    fragments: &[Fragment],
    emphasis: &[f64],
    font_px: f32,
    line_height: f64,
    total_height: f64,
    base_scale: f64,
    margin: f64,
) -> Vec<Plan> {
    fragments
        .iter()
        .enumerate()
        .map(|(index, fragment)| {
            let weight = emphasis.get(fragment.word_index).copied().unwrap_or(1.0);
            let width = (fragment.end_x - fragment.start_x).max(f64::from(font_px) * 0.18);
            let scale = if weight > 1.0 {
                base_scale * weight
            } else {
                base_scale
            };
            let height = f64::from(font_px) * scale * 0.95;
            let line_left = -sum_row_width(fragments, fragment.line_index) / 2.0;
            Plan {
                fragment: index,
                line_index: fragment.line_index,
                emphasis: weight,
                base_x: line_left + fragment.start_x,
                base_y: -total_height / 2.0
                    + f64::from(font_px)
                    + fragment.line_index as f64 * line_height,
                width,
                height,
                scale,
                collision_width: width * scale * if weight > 1.0 { 1.48 } else { 1.26 },
                collision_height: height * if weight > 1.0 { 1.36 } else { 1.24 },
                padding: margin + if weight > 1.0 { 10.0 } else { 2.0 },
                step: 10.0_f64.max((f64::from(font_px) * 0.14).round()),
            }
        })
        .collect()
}

fn sum_row_width(fragments: &[Fragment], line_index: usize) -> f64 {
    fragments
        .iter()
        .filter(|fragment| fragment.line_index == line_index)
        .map(|fragment| fragment.end_x)
        .fold(0.0, f64::max)
}

struct Hero {
    center_x: f64,
    center_y: f64,
    width: f64,
}

fn hero_metrics(plans: &[Plan]) -> Option<Hero> {
    let hero = plans
        .iter()
        .max_by(|a, b| a.emphasis.total_cmp(&b.emphasis))
        .filter(|plan| plan.emphasis > 1.0)?;
    Some(Hero {
        center_x: hero.width * hero.scale / 2.0,
        center_y: -hero.height * 0.46,
        width: hero.width * hero.scale,
    })
}

fn choose_spot(
    plan: &Plan,
    fragments: &[Fragment],
    hero: &Option<Hero>,
    max_width: f32,
    total_height: f64,
    line_height: f64,
    occupied: &[Spot],
) -> (f64, f64) {
    let fragment = &fragments[plan.fragment];
    let mut preferred_x = if plan.emphasis > 1.0 {
        -plan.width / 2.0
    } else {
        plan.base_x
    };
    let mut preferred_y = if plan.emphasis > 1.0 {
        0.0
    } else {
        plan.base_y
    };
    if plan.emphasis <= 1.0
        && let Some(hero) = hero
    {
        push_from_hero(
            &mut preferred_x,
            &mut preferred_y,
            plan,
            fragment.line_index,
            hero,
        );
    }
    let field = Field {
        has_hero: hero.is_some(),
        max_width,
        total_height,
        line_height,
    };
    search(plan, preferred_x, preferred_y, &field, occupied)
}

fn push_from_hero(x: &mut f64, y: &mut f64, plan: &Plan, line_index: usize, hero: &Hero) {
    let mut dx = *x + plan.width / 2.0 - hero.center_x;
    let mut dy = *y - plan.height * 0.46 - hero.center_y;
    if dx.hypot(dy) < 1.0 {
        dx = if *x >= 0.0 { 1.0 } else { -1.0 };
        dy = if line_index.is_multiple_of(2) {
            -0.65
        } else {
            0.65
        };
    }
    let separation = hero.width * 0.34 + plan.width * 0.52 + plan.padding * 2.0;
    let distance = dx.hypot(dy);
    if distance < separation {
        let push = separation - distance;
        let length = distance.max(1.0);
        *x += dx / length * push;
        *y += dy / length * push * 0.92;
    }
}

struct Field {
    has_hero: bool,
    max_width: f32,
    total_height: f64,
    line_height: f64,
}

fn search(
    plan: &Plan,
    preferred_x: f64,
    preferred_y: f64,
    field: &Field,
    occupied: &[Spot],
) -> (f64, f64) {
    let Field {
        has_hero,
        max_width,
        total_height,
        line_height,
    } = *field;
    let max_radius = if plan.emphasis > 1.0 {
        20.0_f64.max(line_height * 0.5)
    } else {
        (line_height * 2.2)
            .max(plan.collision_width * 0.75)
            .max(56.0)
    };
    let horizontal_min = -f64::from(max_width) / 2.0 - 72.0;
    let horizontal_max = f64::from(max_width) / 2.0 + 72.0;
    let vertical_min = -(total_height * 0.9).max(line_height * 1.6);
    let vertical_max = (total_height * 0.9).max(line_height * 1.45);
    let base_angle = if has_hero && plan.emphasis <= 1.0 {
        preferred_y.atan2(preferred_x + plan.width / 2.0)
    } else {
        0.0
    };
    let mut best = (preferred_x, preferred_y, f64::INFINITY);
    let mut radius = 0.0;
    while radius <= max_radius {
        let samples = sample_count(radius, plan.emphasis, plan.step);
        for sample in 0..samples {
            let (dx, dy) = offset(radius, sample, samples, base_angle, plan.emphasis);
            let spot = rect(preferred_x + dx, preferred_y + dy, plan);
            if spot.left < horizontal_min
                || spot.right > horizontal_max
                || spot.top < vertical_min
                || spot.bottom > vertical_max
            {
                continue;
            }
            let area: f64 = occupied.iter().map(|held| overlap(&spot, held)).sum();
            let score = area * 2.2 + dx.hypot(dy);
            if score < best.2 {
                best = (preferred_x + dx, preferred_y + dy, score);
            }
            if area == 0.0 {
                return (preferred_x + dx, preferred_y + dy);
            }
        }
        if radius == 0.0 {
            radius = plan.step;
        } else {
            radius += plan.step;
        }
    }
    (best.0, best.1)
}

fn sample_count(radius: f64, emphasis: f64, step: f64) -> usize {
    if radius == 0.0 {
        1
    } else if emphasis > 1.0 {
        8
    } else {
        12.max(((std::f64::consts::PI * 2.0 * radius) / (step * 1.1).max(10.0)).round() as usize)
    }
}

fn offset(
    radius: f64,
    sample: usize,
    samples: usize,
    base_angle: f64,
    emphasis: f64,
) -> (f64, f64) {
    if radius == 0.0 {
        return (0.0, 0.0);
    }
    let angle = base_angle + sample as f64 / samples as f64 * std::f64::consts::PI * 2.0;
    let ellipse = if emphasis > 1.0 { 0.8 } else { 0.92 };
    (angle.cos() * radius, angle.sin() * radius * ellipse)
}

fn overlap(a: &Spot, b: &Spot) -> f64 {
    let width = (a.right.min(b.right) - a.left.max(b.left)).max(0.0);
    let height = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0.0);
    if width <= 0.0 || height <= 0.0 {
        0.0
    } else {
        width * height
    }
}

fn rect(x: f64, y: f64, plan: &Plan) -> Spot {
    Spot {
        left: x - plan.padding,
        top: y - plan.collision_height - plan.padding,
        right: x + plan.collision_width + plan.padding,
        bottom: y + plan.padding,
    }
}

#[allow(clippy::too_many_arguments)]
fn finish(
    line: &Line,
    fragment: &Fragment,
    plan: &Plan,
    x: f64,
    y: f64,
    font_px: f32,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
    intensity: AnimationIntensity,
) -> Placement {
    let seed = line.start * 1000.0
        + fragment.word_index as f64 * 17.0
        + fragment.line_index as f64 * 31.0
        + fragment.fragment_index as f64 * 13.0;
    let random = |offset: f64| {
        let value = (seed + offset).sin() * 10000.0;
        value - value.floor()
    };
    let outward_x = x + plan.width / 2.0;
    let outward_y = y - plan.height * 0.46;
    let length = outward_x.hypot(outward_y).max(1.0);
    let drift = if line.is_interlude() {
        3.0 + random(6.0) * 3.0
    } else if plan.emphasis > 1.0 {
        4.0 + random(6.0) * 4.0
    } else if intensity == AnimationIntensity::Chaotic {
        8.0 + random(6.0) * 9.0
    } else {
        5.0 + random(6.0) * 6.0
    };
    Placement {
        text: fragment.text.clone(),
        word_index: fragment.word_index,
        start: fragment.word_start,
        end: fragment.word_end,
        x,
        y,
        width: plan.width,
        height: plan.height,
        scale: plan.scale,
        passed_rotate: (random(3.0) - 0.5)
            * if intensity == AnimationIntensity::Chaotic {
                20.0
            } else {
                12.0
            },
        passed_drift_x: outward_x / length * drift + (random(7.0) - 0.5) * 2.4,
        passed_drift_y: outward_y / length * drift * 0.72 + (random(8.0) - 0.5) * 2.0,
        emphasis: plan.emphasis,
        glyphs: glyphs(fragment, font_px, style, scale_factor, atlas),
        interlude: line.is_interlude(),
        cjk: is_cjk_text(&fragment.text),
    }
}

fn glyphs(
    fragment: &Fragment,
    font_px: f32,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<Glyph> {
    let chars: Vec<char> = fragment.text.chars().collect();
    let count = fragment.word_len.max(1);
    let unit = (fragment.word_end - fragment.word_start).max(0.0) / count as f64;
    let mut offset = 0.0_f32;
    chars
        .iter()
        .enumerate()
        .map(|(local, ch)| {
            let index = fragment.start_in_word + local;
            let start = fragment.word_start + unit * index as f64;
            let end = if index + 1 == count {
                fragment.word_end
            } else {
                fragment.word_start + unit * (index as f64 + 1.0)
            };
            let text = ch.to_string();
            let glyph = Glyph {
                text: text.clone(),
                offset,
                start,
                end,
            };
            offset += measure_word_css(atlas, &text, font_px, scale_factor, style);
            glyph
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Layout Cache & Frame Renderer (`cadenza/mod.rs`)
// ---------------------------------------------------------------------------

pub struct CadenzaLayout {
    pub placements: Vec<Placement>,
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
}

#[derive(Default)]
pub struct CadenzaCache {
    entries: Vec<(LayoutKey, Rc<CadenzaLayout>)>,
}

impl CadenzaCache {
    const CAPACITY: usize = 8;

    fn get_or_insert(
        &mut self,
        key: LayoutKey,
        build_fn: impl FnOnce() -> Rc<CadenzaLayout>,
    ) -> Rc<CadenzaLayout> {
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

    /// Build the exact Cadenza quad list for playback time `t` and smoothed normalized `audio_power` (`0..=1`).
    /// Returns background clear RGB.
    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        audio_power: f32,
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
        let intensity = intensity_from_i32(options.intensity);
        let style = font_style_for(options, true);

        let Some(index) = active_line(lines, time) else {
            return bg;
        };
        let line = &lines[index];

        let timing = timing_of(line);
        let (opacity, line_scale) = line_fade(time, line, &timing);
        if opacity <= 0.01 {
            return bg;
        }

        let key = LayoutKey {
            revision: song.revision,
            start_bits: line.start.to_bits(),
            lw_bits: lw.to_bits(),
            lh_bits: lh.to_bits(),
            font_scale_bits: options.font_scale.to_bits(),
            intensity: options.intensity,
            serif: options.serif,
            bold: options.bold,
        };
        let layout = self.get_or_insert(key, || {
            let px = font_px(
                lw,
                line.text.chars().count(),
                line.words.len().max(1),
                options.font_scale,
            );
            Rc::new(CadenzaLayout {
                placements: build_placements(
                    line,
                    lw,
                    lh,
                    options.font_scale,
                    intensity,
                    WIDTH_RATIO,
                    style,
                    scale_factor,
                    atlas,
                ),
                font_px: px,
            })
        });

        let energy = f64::from(audio_power).clamp(0.0, 1.0);
        let motion_amount = MOTION * f64::from(options.motion.max(0.0));
        let motion_energy = energy * motion_amount;
        let lift = (time * 2.3).sin() * (3.0 + motion_energy * 8.0);
        let line_tf = Transform2D::scale_around(lw * 0.5, lh * 0.42, line_scale, 0.0);

        let mut placement_index = 0usize;
        for bucket in buckets(&layout.placements, time, &timing) {
            for p_idx in bucket {
                let ctx = PaintCtx {
                    time,
                    theme: &theme,
                    timing: &timing,
                    intensity,
                    style,
                    lw,
                    lh,
                    scale_factor,
                    lift,
                    opacity,
                    line_start: line.start,
                    font_px: layout.font_px,
                    motion_amount,
                    glow_amount: GLOW,
                    energy,
                    motion_energy,
                    index: placement_index,
                    line_tf,
                };
                placement_index += 1;
                paint_placement(quads, atlas, &layout.placements[p_idx], &ctx);
            }
        }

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

        bg
    }
}

fn buckets(placements: &[Placement], time: f64, timing: &Timing) -> [Vec<usize>; 3] {
    let mut order = [Vec::new(), Vec::new(), Vec::new()];
    for (index, placement) in placements.iter().enumerate() {
        let bucket = match status(time, timing, placement.start, placement.end) {
            Status::Waiting => 0,
            Status::Passed => 1,
            Status::Active => 2,
        };
        order[bucket].push(index);
    }
    order
}

struct PaintCtx<'a> {
    time: f64,
    theme: &'a Theme,
    timing: &'a Timing,
    intensity: AnimationIntensity,
    style: FontStyleKind,
    lw: f32,
    lh: f32,
    scale_factor: f32,
    lift: f64,
    opacity: f64,
    line_start: f64,
    font_px: f32,
    motion_amount: f64,
    glow_amount: f64,
    energy: f64,
    motion_energy: f64,
    index: usize,
    line_tf: Transform2D,
}

fn paint_placement(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    placement: &Placement,
    ctx: &PaintCtx<'_>,
) {
    let posed = motion(
        &WordMotion {
            scale: placement.scale,
            passed_rotate: placement.passed_rotate,
            drift_x: placement.passed_drift_x,
            drift_y: placement.passed_drift_y,
            start: placement.start,
            end: placement.end,
            line_start: ctx.line_start,
            motion_amount: ctx.motion_amount,
        },
        ctx.time,
        ctx.timing,
        ctx.intensity,
    );
    if posed.alpha * ctx.opacity < 0.015 && posed.glow * ctx.opacity < 0.015 {
        return;
    }

    let local_x = (ctx.time * 1.2 + ctx.index as f64 * 0.6).sin() * ctx.motion_energy * 4.0;
    let local_y = (ctx.time * 1.5 + ctx.index as f64 * 0.4).cos() * ctx.motion_energy * 2.5;
    let left = f64::from(ctx.lw) * 0.5 + placement.x + posed.drift_x + local_x;
    let baseline = f64::from(ctx.lh) * 0.42 + ctx.lift + placement.y + posed.drift_y + local_y;
    let anchor_x = (left + placement.width * 0.5) as f32;
    let anchor_y = (baseline - placement.height * 0.42) as f32;

    let word_tf = ctx
        .line_tf
        .translate(anchor_x, anchor_y)
        .rotate((posed.rotation as f32).to_radians())
        .scale(posed.scale as f32);

    paint_glow(
        quads,
        atlas,
        placement,
        ctx,
        word_tf,
        posed.glow * ctx.opacity,
        1.0 + ctx.energy * 0.22,
    );

    let alpha = (posed.alpha * ctx.opacity) as f32;
    if alpha > 0.002 {
        let body = ctx.theme.primary.mix(ctx.theme.accent, posed.mix as f32);
        glow::emit_word_quads(
            quads,
            atlas,
            &placement.text,
            ctx.font_px,
            ctx.style,
            word_tf,
            ctx.scale_factor,
            rgba(body, alpha),
        );
    }
}

fn paint_glow(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    placement: &Placement,
    ctx: &PaintCtx<'_>,
    word_tf: Transform2D,
    glow: f64,
    blur: f64,
) {
    if glow <= 0.02 {
        return;
    }
    let split = ctx.timing.hints.reveal == Reveal::Normal
        && !placement.cjk
        && placement.glyphs.len() > 1;
    let spread = (1.08 * blur) as f32;
    if !split {
        let alpha = (glow * 0.55 * ctx.glow_amount) as f32;
        if alpha > 0.002 {
            glow::emit_word_quads(
                quads,
                atlas,
                &placement.text,
                ctx.font_px,
                ctx.style,
                word_tf.scale(spread),
                ctx.scale_factor,
                rgba(ctx.theme.accent, alpha),
            );
        }
        return;
    }
    let halo_scale = (1.06 * blur) as f32;
    for (index, glyph) in placement.glyphs.iter().enumerate() {
        let next = placement.glyphs.get(index + 1).map(|next| next.offset);
        let width = next.unwrap_or(placement.width as f32) - glyph.offset;
        let intensity = char_glow(ctx.time, placement.end, glyph.start, glyph.end);
        let alpha = (glow * intensity * 0.7 * ctx.glow_amount) as f32;
        if alpha <= 0.002 {
            continue;
        }
        let x = glyph.offset + width * 0.5 - placement.width as f32 * 0.5;
        glow::emit_word_quads(
            quads,
            atlas,
            &glyph.text,
            ctx.font_px,
            ctx.style,
            word_tf.translate(x, 0.0).scale(halo_scale),
            ctx.scale_factor,
            rgba(ctx.theme.accent, alpha),
        );
    }
}
