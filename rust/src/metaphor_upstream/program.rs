//! Metaphor director, timeline compiler (`et`), camera framing (`_t`/`vt`),
//! flood/reveal/melt transitions, and shot state machine (`createMetaphorRuntime.js`).

use folia_core::AnimationIntensity;

use folia_core::Line;
use crate::metaphor_upstream::hash::{clamp01, ease_out_cubic, lerp, SeedRng};

const GAP_LEAD: f32 = 0.6; // Pe
const GAP_INTERLUDE: f32 = 2.4; // Fe
const MIN_SHOT_SPACING: f32 = 0.6; // N
const MIN_CUE_DUR: f32 = 0.15; // Ie
const LOOP_DUR: f32 = 48.0; // Le
const INTERLUDE_SEG_TARGET: f32 = 24.0; // Re
const INTERLUDE_SPLIT_THR: f32 = 36.0; // ze
const INFINITE_SPAN: f32 = 720.0; // Be
const DEDUP_START_DELTA: f64 = 0.3; // He

pub(super) const PULLBACK_STEPS: usize = 3;
pub(super) const PUSHIN_STEPS: usize = 3;
pub(super) const PUSHIN_STEP_SEC: f32 = 0.16;
const WIDE_SCALE: f32 = 1.1; // pt
pub const FLOOD_LEAD_SEC: f32 = 0.7; // yt
pub const FLOOD_TRAIL_SEC: f32 = 0.9; // bt

const SCREEN_ANGLES: [f32; 4] = [0.26, 0.52, 0.79, 1.31]; // P

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Composition {
    Block,
    Justify,
    Stair,
    Hero,
    Column,
    Scatter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transition {
    Cut,
    Flood,
    Smash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotKind {
    Wide,
    Close,
    Follow,
    Macro,
    Dutch,
    Void,
    Pullback,
    Pushin,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MetaphorShot {
    pub start: f32,
    pub end: f32,
    pub kind: ShotKind,
    pub roll: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub invert: bool,
    pub screen_angle: f32,
    pub seed: f32,
}

#[derive(Clone, Debug)]
pub struct MetaphorCue {
    pub line_index: Option<usize>,
    pub start: f32,
    pub end: f32,
    pub sing_start: f32,
    pub sing_end: f32,
    pub composition: Composition,
    pub shots: Vec<MetaphorShot>,
    pub transition: Transition,
    pub chorus: bool,
    pub text: String,
    pub loop_dur: f32,
}

#[derive(Clone, Debug)]
pub struct MetaphorProgram {
    pub cues: Vec<MetaphorCue>,
}

#[derive(Clone, Copy, Debug)]
pub struct Bounds2D {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Default for Bounds2D {
    fn default() -> Self {
        Self {
            x0: -4.5,
            y0: -2.6,
            x1: 4.5,
            y1: 2.6,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WordTimingBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub t0: f32,
    pub t1: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphCameraTarget {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub t0: f32,
    pub word: usize,
}

#[derive(Clone, Debug)]
pub struct CameraLayoutRef {
    pub bounds: Bounds2D,
    pub words: Vec<WordTimingBox>,
    pub glyphs: Vec<GlyphCameraTarget>,
}

impl Default for CameraLayoutRef {
    fn default() -> Self {
        Self {
            bounds: Bounds2D::default(),
            words: Vec::new(),
            glyphs: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FocusRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraPose {
    pub x: f32,
    pub y: f32,
    pub distance: f32,
    pub roll: f32,
    pub fov: f32,
}

#[derive(Clone, Debug)]
pub struct ProgramConfig<'a> {
    pub seed: &'a str,
    pub title: &'a str,
    pub cut_pace: f32,
    pub negative: bool,
    pub transitions: bool,
    pub intensity: AnimationIntensity,
}

#[inline]
pub fn is_cjk_jp_kr_char(c: char) -> bool {
    let u = c as u32;
    (0x3040..=0x30FF).contains(&u)
        || (0x3400..=0x9FFF).contains(&u)
        || (0xAC00..=0xD7AF).contains(&u)
        || (0xFF66..=0xFF9F).contains(&u)
}

#[inline]
fn intensity_mul(intensity: AnimationIntensity) -> f32 {
    match intensity {
        AnimationIntensity::Calm => 0.75,
        AnimationIntensity::Normal => 1.0,
        AnimationIntensity::Chaotic => 1.3,
    }
}

fn pick_shot_params(kind: ShotKind, rng: &mut SeedRng) -> (f32, f32, f32) {
    match kind {
        ShotKind::Wide => (rng.range(-0.05, 0.05), 0.0, 0.0),
        ShotKind::Close => (
            rng.range(-0.07, 0.07),
            rng.range(-0.08, 0.08),
            rng.range(-0.05, 0.05),
        ),
        ShotKind::Follow => (rng.range(-0.03, 0.03), 0.0, 0.0),
        ShotKind::Macro => (
            rng.sign() * rng.range(0.25, 0.6),
            rng.range(-0.12, 0.12),
            rng.range(-0.12, 0.12),
        ),
        ShotKind::Dutch => (
            rng.sign() * rng.range(0.2, 0.4),
            rng.range(-0.1, 0.1),
            0.0,
        ),
        ShotKind::Void => (
            rng.range(-0.04, 0.04),
            rng.sign() * rng.range(0.18, 0.3),
            rng.sign() * rng.range(0.1, 0.22),
        ),
        ShotKind::Pullback => (rng.range(-0.1, 0.1), 0.0, 0.0),
        ShotKind::Pushin => (rng.range(-0.12, 0.12), 0.0, 0.0),
    }
}

struct ShotBuilder {
    rng: SeedRng,
    compose_rng: SeedRng,
    transition_rng: SeedRng,
    split_rng: SeedRng,
    negative: bool,
    chorus: bool,
    inverted: usize,
    last_kind: Option<ShotKind>,
    last_angle_idx: Option<usize>,
}

impl ShotBuilder {
    fn make_shot(&mut self, start: f32, end: f32, kind: ShotKind) -> MetaphorShot {
        let neg_prob = if self.negative {
            if self.chorus {
                0.34
            } else {
                0.2
            }
        } else {
            0.0
        };
        // Roll even when two previous shots already force a non-inverted frame.
        let roll = self.rng.next_f32();
        let invert = self.inverted < 2 && roll < neg_prob;
        self.inverted = if invert { self.inverted + 1 } else { 0 };
        self.last_kind = Some(kind);

        let mut angle_idx = ((self.rng.next_f32() * SCREEN_ANGLES.len() as f32).floor() as usize)
            .min(SCREEN_ANGLES.len() - 1);
        if Some(angle_idx) == self.last_angle_idx {
            angle_idx = (angle_idx + 1) % SCREEN_ANGLES.len();
        }
        self.last_angle_idx = Some(angle_idx);

        let (roll, offset_x, offset_y) = pick_shot_params(kind, &mut self.rng);
        let seed = self.rng.next_f32();
        MetaphorShot {
            start,
            end,
            kind,
            roll,
            offset_x,
            offset_y,
            invert,
            screen_angle: SCREEN_ANGLES[angle_idx],
            seed,
        }
    }
}

/// Upstream `Ye(start, end, count, anchors)`.
fn split_shot_cuts(start: f32, end: f32, count: usize, anchors: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    let step = (end - start) / count.max(1) as f32;
    for o in 1..count {
        let target = start + step * o as f32;
        let closest = anchors
            .iter()
            .copied()
            .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
            .unwrap_or(f32::INFINITY);
        let chosen = if (closest - target).abs() <= step * 0.4 {
            closest
        } else {
            target
        };
        let prev = out.last().copied().unwrap_or(start);
        if chosen - prev >= MIN_SHOT_SPACING && end - chosen >= MIN_SHOT_SPACING {
            out.push(chosen);
        }
    }
    out
}

fn build_lyric_shots(
    sb: &mut ShotBuilder,
    start: f32,
    end: f32,
    transition: Transition,
    line: &Line,
    pace: f32,
) -> Vec<MetaphorShot> {
    let dur = end - start;
    let count = ((dur * pace * if sb.chorus { 1.25 } else { 1.0 }) / 2.6)
        .round()
        .clamp(1.0, 7.0) as usize;
    let anchors: Vec<f32> = line
        .words
        .iter()
        .map(|w| w.start as f32)
        .filter(|&t| t > start + MIN_SHOT_SPACING && t < end - MIN_SHOT_SPACING)
        .collect();
    let mut cuts = Vec::with_capacity(count + 1);
    cuts.push(start);
    cuts.extend(split_shot_cuts(start, end, count, &anchors));
    cuts.push(end);

    let last_idx = cuts.len().saturating_sub(2);
    let mut out = Vec::with_capacity(cuts.len().saturating_sub(1));
    for r in 0..last_idx + 1 {
        let s_t = cuts[r];
        let e_t = cuts[r + 1];
        if r == 0 && transition == Transition::Smash {
            out.push(sb.make_shot(s_t, e_t, ShotKind::Pushin));
            continue;
        }
        let mut weights: Vec<(ShotKind, f32)> = if r == 0 {
            vec![
                (ShotKind::Wide, 3.0),
                (ShotKind::Close, 2.0),
                (ShotKind::Dutch, 1.5),
                (ShotKind::Void, 0.8),
                (ShotKind::Follow, 1.5),
            ]
        } else {
            vec![
                (ShotKind::Close, 3.0),
                (ShotKind::Follow, 2.0),
                (ShotKind::Macro, 2.0),
                (ShotKind::Dutch, 1.5),
                (ShotKind::Wide, 1.0),
                (ShotKind::Void, 0.6),
            ]
        };
        if r == last_idx && r > 0 && e_t - s_t >= 1.4 {
            weights.push((ShotKind::Pullback, 5.0));
        }
        if sb.chorus {
            if r == 0 {
                weights.push((ShotKind::Macro, 0.0));
            }
            for (k, w) in &mut weights {
                if *k == ShotKind::Macro {
                    *w += 1.5;
                } else if *k == ShotKind::Dutch {
                    *w += 1.0;
                }
            }
        }
        let kind = sb.rng.pick_weighted(&weights, sb.last_kind);
        out.push(sb.make_shot(s_t, e_t, kind));
    }
    out
}

fn build_interlude_shots(sb: &mut ShotBuilder, start: f32, end: f32, pace: f32) -> Vec<MetaphorShot> {
    let weights = [
        (ShotKind::Void, 3.0),
        (ShotKind::Macro, 2.0),
        (ShotKind::Pullback, 1.5),
        (ShotKind::Wide, 1.5),
        (ShotKind::Dutch, 1.0),
    ];
    let mut out = Vec::new();
    let mut cur = start;
    while end - cur > 0.01 {
        let span = sb.rng.range(4.5, 8.0) / pace.max(0.1);
        let nxt = if end - (cur + span) < 2.5 {
            end
        } else {
            cur + span
        };
        let kind = sb.rng.pick_weighted(&weights, sb.last_kind);
        out.push(sb.make_shot(cur, nxt, kind));
        cur = nxt;
    }
    if out.is_empty() {
        out.push(sb.make_shot(start, end.max(start + 0.1), ShotKind::Wide));
    }
    out
}

fn pick_composition(rng: &mut SeedRng, text: &str, prev: Option<Composition>) -> Composition {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let cjk_count = chars.iter().filter(|&&c| is_cjk_jp_kr_char(c)).count();
    let cjk_ratio = cjk_count as f32 / chars.len().max(1) as f32;
    let tok_est = if cjk_ratio > 0.5 {
        chars.len() as f32 / 2.0
    } else {
        text.split_whitespace().count() as f32
    };
    let weights = [
        (Composition::Block, 2.0),
        (Composition::Justify, if tok_est >= 3.0 { 3.0 } else { 0.0 }),
        (Composition::Stair, if chars.len() >= 6 { 2.0 } else { 0.0 }),
        (Composition::Hero, if tok_est >= 2.0 { 2.5 } else { 0.0 }),
        (
            Composition::Column,
            if cjk_ratio > 0.7 && (2..=16).contains(&chars.len()) {
                2.0
            } else {
                0.0
            },
        ),
        (Composition::Scatter, if tok_est >= 3.0 { 1.5 } else { 0.0 }),
    ];
    rng.pick_weighted(&weights, prev)
}

fn pick_transition(rng: &mut SeedRng, enabled: bool, enter_chorus: bool) -> Transition {
    if !enabled {
        return Transition::Cut;
    }
    if enter_chorus {
        rng.pick_weighted(
            &[
                (Transition::Flood, 3.0),
                (Transition::Smash, 3.0),
                (Transition::Cut, 1.5),
            ],
            None,
        )
    } else {
        rng.pick_weighted(
            &[
                (Transition::Cut, 5.5),
                (Transition::Flood, 1.5),
                (Transition::Smash, 1.2),
            ],
            None,
        )
    }
}

/// Upstream `et(lines, config)` director compiler.
pub fn compile_program(lines: &[Line], cfg: &ProgramConfig<'_>) -> MetaphorProgram {
    let mut sb = ShotBuilder {
        // Folia keeps these decisions independent of the number of camera draws.
        rng: SeedRng::from_seed(&format!("metaphor:{}", cfg.seed)),
        compose_rng: SeedRng::from_seed(&format!("metaphor:{}:compose", cfg.seed)),
        transition_rng: SeedRng::from_seed(&format!("metaphor:{}:transition", cfg.seed)),
        split_rng: SeedRng::from_seed(&format!("metaphor:{}:split", cfg.seed)),
        negative: cfg.negative,
        chorus: false,
        inverted: 0,
        last_kind: None,
        last_angle_idx: None,
    };
    let pace = (cfg.cut_pace * intensity_mul(cfg.intensity)).max(0.1);
    let mut cues: Vec<MetaphorCue> = Vec::new();
    let title = cfg.title.trim().to_string();

    let push_interlude = |sb: &mut ShotBuilder,
                          cues: &mut Vec<MetaphorCue>,
                          start: f32,
                          end: f32,
                          text: String,
                          loop_dur: f32| {
        sb.chorus = false;
        let shot_end = if loop_dur > 0.0 { start + loop_dur } else { end };
        let trans = if cues.is_empty() {
            Transition::Cut
        } else {
            pick_transition(&mut sb.transition_rng, cfg.transitions, false)
        };
        let shots = build_interlude_shots(sb, start, shot_end, pace);
        cues.push(MetaphorCue {
            line_index: None,
            start,
            end,
            sing_start: start,
            sing_end: end,
            composition: Composition::Block,
            shots,
            transition: trans,
            chorus: false,
            text,
            loop_dur,
        });
    };

    let push_gaps = |sb: &mut ShotBuilder,
                     cues: &mut Vec<MetaphorCue>,
                     start: f32,
                     end: f32,
                     first_text: String| {
        let is_inf = !end.is_finite();
        let target_end = if is_inf { start + INFINITE_SPAN } else { end };
        let span = target_end - start;
        let segs = if span > INTERLUDE_SPLIT_THR {
            (span / INTERLUDE_SEG_TARGET).round().max(1.0) as usize
        } else {
            1
        };
        let mut cur = start;
        for t in 1..=segs {
            let nxt = if t == segs {
                target_end
            } else {
                start + (span * t as f32) / segs as f32 + (sb.split_rng.next_f32() - 0.5) * 6.0
            };
            let txt = if t == 1 { first_text.clone() } else { String::new() };
            push_interlude(sb, cues, cur, nxt, txt, 0.0);
            cur = nxt;
        }
        if is_inf {
            push_interlude(sb, cues, target_end, f32::INFINITY, String::new(), LOOP_DUR);
        }
    };

    let mut indexed: Vec<(usize, &Line)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.start.is_finite() && l.text.chars().any(|c| c.is_alphanumeric()))
        .collect();
    indexed.sort_by(|(ia, a), (ib, b)| a.start.total_cmp(&b.start).then(ia.cmp(ib)));

    let mut deduped: Vec<(usize, &Line)> = Vec::with_capacity(indexed.len());
    for (idx, line) in indexed {
        if let Some((_, prev)) = deduped.last() {
            if line.start - prev.start < DEDUP_START_DELTA {
                continue;
            }
        }
        deduped.push((idx, line));
    }

    if deduped.is_empty() {
        push_gaps(&mut sb, &mut cues, 0.0, f32::INFINITY, title);
        return MetaphorProgram { cues };
    }

    let mut cursor = 0.0_f32;
    let mut prev_comp: Option<Composition> = None;
    for r in 0..deduped.len() {
        let (line_idx, line) = deduped[r];
        let lead_start = cursor.max(line.start as f32 - GAP_LEAD);
        if lead_start - cursor >= GAP_INTERLUDE || (r == 0 && lead_start - cursor >= 1.2) {
            let txt = if r == 0 { title.clone() } else { String::new() };
            push_gaps(&mut sb, &mut cues, cursor, lead_start, txt);
            cursor = lead_start;
        }
        let d = cursor;
        let sing_end = if line.end.is_finite() {
            line.end.max(line.start + 0.2)
        } else {
            line.start + 0.2
        };
        let sing_end = sing_end as f32;
        let tail_end = sing_end + 2.0;
        let next_lead = deduped
            .get(r + 1)
            .map(|(_, nl)| nl.start as f32 - GAP_LEAD)
            .unwrap_or(f32::INFINITY);
        let cue_end = if next_lead - tail_end >= GAP_INTERLUDE {
            tail_end
        } else {
            next_lead.max(d)
        };
        if cue_end - d < MIN_CUE_DUR {
            continue;
        }
        let is_chorus = line.is_chorus;
        let trans = if cues.is_empty() {
            Transition::Cut
        } else {
            pick_transition(&mut sb.transition_rng, cfg.transitions, is_chorus && !sb.chorus)
        };
        sb.chorus = is_chorus;
        let comp = pick_composition(&mut sb.compose_rng, &line.text, prev_comp);
        prev_comp = Some(comp);
        let shots = build_lyric_shots(&mut sb, d, cue_end, trans, line, pace);
        cues.push(MetaphorCue {
            line_index: Some(line_idx),
            start: d,
            end: cue_end,
            sing_start: line.start as f32,
            sing_end,
            composition: comp,
            shots,
            transition: trans,
            chorus: is_chorus,
            text: String::new(),
            loop_dur: 0.0,
        });
        cursor = cue_end;
    }

    push_gaps(&mut sb, &mut cues, cursor, f32::INFINITY, String::new());
    MetaphorProgram { cues }
}

pub fn active_cue_index(program: &MetaphorProgram, t: f32) -> usize {
    if program.cues.is_empty() {
        return 0;
    }
    let mut lo = 0usize;
    let mut hi = program.cues.len() - 1;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if program.cues[mid].start <= t {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

#[inline]
pub fn cue_loop_time(cue: &MetaphorCue, t: f32) -> f32 {
    if cue.loop_dur > 0.0 {
        cue.start + (t - cue.start).rem_euclid(cue.loop_dur)
    } else {
        t
    }
}

pub fn active_shot(cue: &MetaphorCue, local_t: f32) -> MetaphorShot {
    for shot in cue.shots.iter().rev().skip(0) {
        if shot.start <= local_t {
            return *shot;
        }
    }
    cue.shots[0]
}

#[inline]
fn box_focus(x0: f32, y0: f32, x1: f32, y1: f32) -> FocusRect {
    FocusRect {
        x: (x0 + x1) * 0.5,
        y: (y0 + y1) * 0.5,
        width: (x1 - x0).max(1.6),
        height: (y1 - y0).max(1.2),
    }
}

#[inline]
fn fallback_focus(b: Bounds2D, seed: f32) -> FocusRect {
    let w = b.x1 - b.x0;
    let h = b.y1 - b.y0;
    FocusRect {
        x: b.x0 + w * (0.2 + 0.6 * seed),
        y: b.y0 + h * (0.2 + 0.6 * (seed * 7.31).fract()),
        width: w * 0.3,
        height: h * 0.3,
    }
}

pub(super) fn word_index_at(layout: &CameraLayoutRef, t: f32) -> usize {
    let mut best_idx = 0usize;
    let mut best_t0 = f32::NEG_INFINITY;
    for (i, w) in layout.words.iter().enumerate() {
        if w.t0 <= t && w.t0 >= best_t0 {
            best_t0 = w.t0;
            best_idx = i;
        }
    }
    best_idx
}

fn active_word_focus(layout: &CameraLayoutRef, t: f32, seed: f32) -> FocusRect {
    if layout.words.is_empty() {
        return fallback_focus(layout.bounds, seed);
    }
    let w = layout.words[word_index_at(layout, t)];
    box_focus(w.x0, w.y0, w.x1, w.y1)
}

pub(super) fn glyph_at(layout: &CameraLayoutRef, t: f32) -> Option<GlyphCameraTarget> {
    let mut best = *layout.glyphs.first()?;
    for &g in &layout.glyphs {
        if g.t0 <= t && g.t0 >= best.t0 {
            best = g;
        }
    }
    Some(best)
}

#[inline]
fn fit_distance(r: FocusRect, mult: f32, aspect: f32) -> f32 {
    let tan_half = (30.0_f32 * std::f32::consts::PI / 360.0).tan();
    (r.height * 0.5).max(r.width / (2.0 * aspect.max(0.2))) * mult / tan_half
}

fn pullback_progress(shot: &MetaphorShot, layout: &CameraLayoutRef, t: f32) -> usize {
    let mut times: Vec<f32> = layout
        .words
        .iter()
        .map(|w| w.t0)
        .filter(|&wt| wt > shot.start + 0.3 && wt < shot.end - 0.3)
        .collect();
    times.sort_by(|a, b| a.total_cmp(b));
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);

    let mut gates = Vec::with_capacity(PULLBACK_STEPS);
    if times.len() >= PULLBACK_STEPS {
        for e in 0..PULLBACK_STEPS {
            gates.push(times[(e * times.len()) / PULLBACK_STEPS]);
        }
    } else {
        for s in 1..=PULLBACK_STEPS {
            gates.push(shot.start + ((shot.end - shot.start) * s as f32) / (PULLBACK_STEPS + 1) as f32);
        }
    }
    gates.into_iter().filter(|&gt| gt <= t).count()
}

#[inline]
fn drift_wave(t: f32, phase: f32) -> f32 {
    (t * 0.23 + phase).sin() * 0.6 + (t * 0.37 + phase * 2.3).sin() * 0.4
}

/// Base pose before the sung-word visibility corrections in camera.rs.
pub(super) fn planned_pose(
    shot: &MetaphorShot,
    layout: &CameraLayoutRef,
    time: f32,
    aspect: f32,
    motion: f32,
) -> CameraPose {
    let a = clamp01((time - shot.start) / (shot.end - shot.start).max(0.001));
    let o = 1.0 - 0.035 * motion * a;
    let b = layout.bounds;
    let s = box_focus(b.x0, b.y0, b.x1, b.y1);
    let mut c = s;
    let mut roll = shot.roll;
    let dist;

    match shot.kind {
        ShotKind::Wide => {
            dist = fit_distance(s, WIDE_SCALE, aspect) * o;
        }
        ShotKind::Close => {
            c = active_word_focus(layout, shot.start, shot.seed);
            dist = fit_distance(c, 1.3, aspect) * o;
        }
        ShotKind::Follow => {
            c = active_word_focus(layout, time, shot.seed);
            dist = fit_distance(c, 1.45, aspect);
        }
        ShotKind::Macro => {
            let glyph = glyph_at(layout, shot.start);
            let anchor = glyph.and_then(|g| layout.words.get(g.word));
            let current = layout.words.get(word_index_at(layout, time));
            if let (Some(first), Some(next)) = (anchor, current) && next.t0 > first.t0 {
                c = box_focus(next.x0, next.y0, next.x1, next.y1);
                dist = fit_distance(c, 1.3, aspect) * o;
                roll *= 0.12;
            } else {
                c = glyph.map_or_else(|| fallback_focus(b, shot.seed), |g| FocusRect {
                    x: g.x, y: g.y, width: g.size * 0.9, height: g.size * 0.9,
                });
                dist = fit_distance(c, 0.8, aspect) * o;
                roll += 0.03 * motion * (a - 0.5);
            }
        }
        ShotKind::Dutch => {
            dist = fit_distance(s, 1.1, aspect) * o;
        }
        ShotKind::Void => {
            dist = fit_distance(s, 1.85, aspect) * (2.0 - o);
        }
        ShotKind::Pullback => {
            let wf = active_word_focus(layout, shot.start, shot.seed);
            let p = pullback_progress(shot, layout, time) as f32 / PULLBACK_STEPS as f32;
            c = FocusRect {
                x: lerp(wf.x, s.x, p),
                y: lerp(wf.y, s.y, p),
                width: s.width,
                height: s.height,
            };
            dist = lerp(fit_distance(wf, 1.15, aspect), fit_distance(s, 1.4, aspect), p);
        }
        ShotKind::Pushin => {
            let wf = active_word_focus(layout, shot.start, shot.seed);
            let steps = ((time - shot.start).max(0.0) / PUSHIN_STEP_SEC).floor();
            let p = (steps.min(PUSHIN_STEPS as f32)) / PUSHIN_STEPS as f32;
            c = FocusRect {
                x: lerp(s.x, wf.x, p),
                y: lerp(s.y, wf.y, p),
                width: wf.width,
                height: wf.height,
            };
            dist = lerp(fit_distance(s, 3.2, aspect), fit_distance(wf, 1.3, aspect), p) * o;
        }
    }

    let tan_half = (30.0_f32 * std::f32::consts::PI / 360.0).tan();
    let d = 2.0 * dist * tan_half;
    let f = shot.seed * 40.0;
    let p = 0.008 * motion * d;
    CameraPose {
        x: c.x - shot.offset_x * d + drift_wave(time, f) * p,
        y: c.y - shot.offset_y * d + drift_wave(time, f + 11.0) * p,
        distance: dist,
        roll: roll + drift_wave(time, f + 23.0) * 0.004 * motion,
        fov: 30.0,
    }
}

/// Upstream `vt(layout, aspect)` static mode camera.
pub fn static_camera(layout: &CameraLayoutRef, aspect: f32) -> CameraPose {
    let b = layout.bounds;
    let s = box_focus(b.x0, b.y0, b.x1, b.y1);
    CameraPose {
        x: s.x,
        y: s.y,
        distance: fit_distance(s, WIDE_SCALE, aspect),
        roll: 0.0,
        fov: 30.0,
    }
}

/// Upstream `xt(program, cueIdx, time)`.
pub fn flood_amount(program: &MetaphorProgram, cue_idx: usize, time: f32) -> f32 {
    let mut flood = 0.0_f32;
    let cue = &program.cues[cue_idx];
    let after = time - cue.start;
    if after >= 0.0 && cue.transition == Transition::Flood && after < FLOOD_TRAIL_SEC {
        flood = 1.15 * (1.0 - ease_out_cubic(after / FLOOD_TRAIL_SEC));
    }
    if cue_idx + 1 < program.cues.len() {
        let nxt = &program.cues[cue_idx + 1];
        let before = nxt.start - time;
        if nxt.transition == Transition::Flood && before < FLOOD_LEAD_SEC && before >= 0.0 {
            flood = flood.max(1.15 * (1.0 - before / FLOOD_LEAD_SEC).powi(2));
        }
    }
    flood
}

/// Upstream `St(cue, time)` reveal progress.
#[inline]
pub fn cue_reveal(cue: &MetaphorCue, time: f32) -> f32 {
    let interlude_bonus = if cue.line_index.is_none() { 1.0 } else { 0.0 };
    clamp01((time - cue.start) / 0.5 + interlude_bonus)
}

/// Upstream `Ct(cue, time)` melt progress.
#[inline]
pub fn cue_melt(cue: &MetaphorCue, time: f32) -> f32 {
    if cue.line_index.is_none() || cue.end - cue.sing_end < 1.2 {
        return 0.0;
    }
    let start = (cue.sing_end + 0.3).max(cue.end - 1.5);
    clamp01((time - start) / (cue.end - start).max(0.05))
}
