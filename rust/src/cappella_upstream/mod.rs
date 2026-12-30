//! Cappella (群唱) 1:1 upstream port (`VisualizerCappella.js` + `visualizerModes-Btrxds7I.js`).
//! Alternating multi-role chat bubbles, 3x3 cover avatars, progressive grapheme fade & bubble growth,
//! spring scale physics, active shimmer scan, and tabular end-time stamps without any invented beat-shake.

pub mod gpu;
pub mod layout;

use std::collections::HashMap;

use folia_core::{AnimationIntensity, Rgb, Theme};

use crate::cappella_upstream::gpu::{AvatarInstance, BubbleInstance, CappellaGpu};
use crate::cappella_upstream::layout::{
    binary_count_le, emit_bubble_text_quads, emit_timestamp_quads, measure_bubble_text,
    BubbleMeasure, LineMetricsCache,
};
use crate::fonts::GlyphAtlas;
use crate::lyrics::{LyricSong, LyricLine};
use crate::modes::MotionOptions;
use crate::quad::{QuadInstance, QuadStage};
use crate::upstream_glow::{font_style_for, intensity_from_i32, rgba, theme_for, Ease};

const LEFT_AVATAR_CYCLE: [usize; 5] = [0, 3, 6, 1, 4]; // T
const RIGHT_AVATAR_INDEX: usize = 8;
const INTERLUDE_MARKER: &str = "......"; // k
const AVATAR_SIZE_CSS: f32 = 40.0;
const AVATAR_GAP_CSS: f32 = 12.0;
const ROW_GAP_CSS: f32 = 12.0;
const MAX_ROWS_IN_WINDOW: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvatarSource {
    Cover,
    Builtin,
    Color,
}

#[derive(Clone, Copy, Debug)]
pub struct CappellaTuning {
    pub show_emo_messages: bool,
    pub avatar_source: AvatarSource,
}

impl Default for CappellaTuning {
    fn default() -> Self {
        Self {
            show_emo_messages: true,
            avatar_source: AvatarSource::Cover,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SequencingConfig {
    pub force_right_every_lines: usize,
    pub short_line_carry_chance: f32,
    pub side_sequence: &'static [Side],
    pub side_flip_chance: f32,
    pub random_emo_chance: f32,
    pub min_lines_between_random_emos: usize,
    pub max_random_emo_ratio: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct AvatarSpringCfg {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct CappellaMotionConfig {
    pub row_enter_y: f32,
    pub row_enter_scale: f32,
    pub row_enter_duration: f32,
    pub row_exit_y: f32,
    pub row_exit_scale: f32,
    pub row_exit_duration: f32,
    pub avatar_spring: AvatarSpringCfg,
    pub active_scale: f32,
    pub passed_scale: f32,
    pub passed_opacity: f32,
    pub active_font_multiplier: f32,
    pub inactive_font_multiplier: f32,
    pub active_padding_x: f32,
    pub active_padding_y: f32,
    pub inactive_padding_x: f32,
    pub inactive_padding_y: f32,
    pub active_min_height: f32,
    pub inactive_min_height: f32,
    pub glow_opacity: f32,
    pub glow_duration: f32,
    pub glow_right_alpha: f32,
    pub glow_left_alpha: f32,
    pub active_shadow_alpha: f32,
    pub emo_active_size: f32,
    pub emo_inactive_size: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct IntensityPreset {
    pub sequencing: SequencingConfig,
    pub motion: CappellaMotionConfig,
}

pub fn intensity_preset(intensity: AnimationIntensity) -> IntensityPreset {
    match intensity {
        AnimationIntensity::Calm => IntensityPreset {
            sequencing: SequencingConfig {
                force_right_every_lines: 7,
                short_line_carry_chance: 0.92,
                side_sequence: &[Side::Left, Side::Left, Side::Right, Side::Left, Side::Right],
                side_flip_chance: 0.08,
                random_emo_chance: 0.0,
                min_lines_between_random_emos: 6,
                max_random_emo_ratio: 0.0,
            },
            motion: CappellaMotionConfig {
                row_enter_y: 14.0,
                row_enter_scale: 0.992,
                row_enter_duration: 0.28,
                row_exit_y: -10.0,
                row_exit_scale: 0.985,
                row_exit_duration: 0.22,
                avatar_spring: AvatarSpringCfg {
                    stiffness: 280.0,
                    damping: 30.0,
                    mass: 0.78,
                },
                active_scale: 1.07,
                passed_scale: 0.96,
                passed_opacity: 0.88,
                active_font_multiplier: 1.22,
                inactive_font_multiplier: 0.96,
                active_padding_x: 18.0,
                active_padding_y: 14.0,
                inactive_padding_x: 16.0,
                inactive_padding_y: 12.0,
                active_min_height: 58.0,
                inactive_min_height: 44.0,
                glow_opacity: 0.26,
                glow_duration: 2.2,
                glow_right_alpha: 0.26,
                glow_left_alpha: 0.14,
                active_shadow_alpha: 0.24,
                emo_active_size: 132.0,
                emo_inactive_size: 96.0,
            },
        },
        AnimationIntensity::Chaotic => IntensityPreset {
            sequencing: SequencingConfig {
                force_right_every_lines: 3,
                short_line_carry_chance: 0.36,
                side_sequence: &[
                    Side::Left,
                    Side::Right,
                    Side::Right,
                    Side::Left,
                    Side::Right,
                    Side::Left,
                ],
                side_flip_chance: 0.42,
                random_emo_chance: 0.22,
                min_lines_between_random_emos: 2,
                max_random_emo_ratio: 1.0 / 6.0,
            },
            motion: CappellaMotionConfig {
                row_enter_y: 30.0,
                row_enter_scale: 0.968,
                row_enter_duration: 0.38,
                row_exit_y: -26.0,
                row_exit_scale: 0.94,
                row_exit_duration: 0.28,
                avatar_spring: AvatarSpringCfg {
                    stiffness: 360.0,
                    damping: 24.0,
                    mass: 0.68,
                },
                active_scale: 1.18,
                passed_scale: 0.88,
                passed_opacity: 0.76,
                active_font_multiplier: 1.4,
                inactive_font_multiplier: 0.92,
                active_padding_x: 22.0,
                active_padding_y: 17.0,
                inactive_padding_x: 15.0,
                inactive_padding_y: 11.0,
                active_min_height: 68.0,
                inactive_min_height: 42.0,
                glow_opacity: 0.52,
                glow_duration: 1.35,
                glow_right_alpha: 0.42,
                glow_left_alpha: 0.24,
                active_shadow_alpha: 0.42,
                emo_active_size: 178.0,
                emo_inactive_size: 122.0,
            },
        },
        AnimationIntensity::Normal => IntensityPreset {
            sequencing: SequencingConfig {
                force_right_every_lines: 5,
                short_line_carry_chance: 0.68,
                side_sequence: &[Side::Left, Side::Right, Side::Left, Side::Right, Side::Right],
                side_flip_chance: 0.18,
                random_emo_chance: 0.1,
                min_lines_between_random_emos: 3,
                max_random_emo_ratio: 1.0 / 8.0,
            },
            motion: CappellaMotionConfig {
                row_enter_y: 22.0,
                row_enter_scale: 0.98,
                row_enter_duration: 0.32,
                row_exit_y: -18.0,
                row_exit_scale: 0.965,
                row_exit_duration: 0.24,
                avatar_spring: AvatarSpringCfg {
                    stiffness: 340.0,
                    damping: 28.0,
                    mass: 0.72,
                },
                active_scale: 1.12,
                passed_scale: 0.92,
                passed_opacity: 0.82,
                active_font_multiplier: 1.34,
                inactive_font_multiplier: 0.94,
                active_padding_x: 20.0,
                active_padding_y: 16.0,
                inactive_padding_x: 16.0,
                inactive_padding_y: 12.0,
                active_min_height: 64.0,
                inactive_min_height: 44.0,
                glow_opacity: 0.4,
                glow_duration: 1.8,
                glow_right_alpha: 0.34,
                glow_left_alpha: 0.18,
                active_shadow_alpha: 0.34,
                emo_active_size: 160.0,
                emo_inactive_size: 110.0,
            },
        },
    }
}

/// UTF-16 FNV-1a (`F` in `VisualizerCappella.js`).
fn fnv1a_utf16(s: &str) -> u32 {
    let mut t: u32 = 2_166_136_261;
    for unit in s.encode_utf16() {
        t ^= unit as u32;
        t = t.wrapping_mul(16_777_619);
    }
    t
}

#[inline]
fn hash_unit(key: &str) -> f32 {
    (fnv1a_utf16(key) as f64 / 4_294_967_295.0) as f32
}

#[derive(Clone, Copy, Debug)]
pub enum MessageKind {
    Title,
    Lyric,
    Emo { tile: usize, start: f32, end: f32 },
}

const BUILTIN_AVATARS: usize = 15;
const BUILTIN_REACTIONS: usize = 9;

fn builtin_avatar(seed: &str, side: Side, index: usize) -> usize {
    let right = fnv1a_utf16(&format!("{seed}|right|{BUILTIN_AVATARS}")) as usize % BUILTIN_AVATARS;
    if side == Side::Right {
        return right;
    }
    let count = BUILTIN_AVATARS - 1;
    let offset = fnv1a_utf16(&format!("{seed}|left|{count}")) as usize;
    let left = (index + offset) % count;
    left + usize::from(left >= right)
}

fn builtin_uv(index: usize, sticker: bool) -> [f32; 4] {
    // Half-texel inset keeps the linear filter inside a tile.
    let (columns, size, top) = if sticker { (3, 192., 288.) } else { (6, 96., 0.) };
    let x = (index % columns) as f32 * size;
    let y = top + (index / columns) as f32 * size;
    [(x + 0.5) / 576., (y + 0.5) / 864., (x + size - 0.5) / 576., (y + size - 0.5) / 864.]
}

fn reaction_tile(key: &str) -> usize {
    let fraction = f64::from(fnv1a_utf16(key)) / f64::from(u32::MAX);
    (fraction * BUILTIN_REACTIONS as f64) as usize % BUILTIN_REACTIONS
}

#[derive(Clone, Debug)]
pub struct CappellaMessage {
    pub id: String,
    pub kind: MessageKind,
    pub text: String,
    pub line_index: Option<usize>,
    pub side: Side,
    pub avatar_index: usize,
}

/// Resolve per-agent speaker assignments (`N` in `VisualizerCappella.js`).
fn build_agent_map(song: &LyricSong) -> HashMap<String, (Side, usize)> {
    let mut distinct: Vec<String> = Vec::new();
    for line in &song.source.lines {
        if let Some(ref ag) = line.agent_id {
            let trimmed = ag.trim();
            if !trimmed.is_empty() && !distinct.iter().any(|x| x == trimmed) {
                distinct.push(trimmed.to_string());
            }
        }
    }
    let mut map = HashMap::new();
    if distinct.len() < 2 {
        return map;
    }
    let first = distinct[0].clone();
    for (idx, ag) in distinct.into_iter().enumerate() {
        if ag == first {
            map.insert(ag, (Side::Right, RIGHT_AVATAR_INDEX));
        } else {
            map.insert(ag, (Side::Left, (idx - 1) % LEFT_AVATAR_CYCLE.len()));
        }
    }
    map
}

/// Build dialogue item list (`z` in `VisualizerCappella.js`, preserving interlude/speaker sequencing).
pub fn build_message_sequence(song: &LyricSong, title: &str, cfg: &SequencingConfig) -> Vec<CappellaMessage> {
    let mut items = vec![CappellaMessage {
        id: "title".to_string(),
        kind: MessageKind::Title,
        text: title.to_string(),
        line_index: None,
        side: Side::Right,
        avatar_index: RIGHT_AVATAR_INDEX,
    }];
    if song.lines.is_empty() {
        return items;
    }

    let agent_map = build_agent_map(song);
    let mut seq_idx = 0usize;
    let mut left_idx = 0usize;
    let mut prev_assign: Option<(Side, usize)> = None;

    let cap = (song.lines.len() as f32 * cfg.max_random_emo_ratio).floor() as usize;
    let mut reactions = 0;
    let mut since_reaction = cfg.min_lines_between_random_emos;
    for (r, line) in song.lines.iter().enumerate() {
        let source = &song.source.lines[r];
        // Stable keys use original double-precision times, before GPU narrowing.
        let (start, end) = (source.start, source.end);
        let non_ws_chars = line.full_text.chars().filter(|c| !c.is_whitespace()).count();
        let is_short = non_ws_chars <= 12;

        let agent_assign = song
            .source
            .lines
            .get(r)
            .and_then(|sl| sl.agent_id.as_deref())
            .map(str::trim)
            .and_then(|ag| agent_map.get(ag).copied());

        let force_right = agent_assign.is_none() && (r + 1) % cfg.force_right_every_lines == 0;
        let carry_prev = agent_assign.is_none()
            && is_short
            && prev_assign.is_some()
            && hash_unit(&format!("carry|{start}|{r}")) <= cfg.short_line_carry_chance;

        let base_side = cfg.side_sequence[seq_idx % cfg.side_sequence.len()];
        let flipped_side =
            if !force_right && hash_unit(&format!("flip|{start}|{r}")) < cfg.side_flip_chance {
                match base_side {
                    Side::Left => Side::Right,
                    Side::Right => Side::Left,
                }
            } else {
                base_side
            };

        let assigned = if let Some(a) = agent_assign {
            a
        } else if force_right {
            (Side::Right, RIGHT_AVATAR_INDEX)
        } else if carry_prev {
            prev_assign.unwrap()
        } else {
            (
                flipped_side,
                match flipped_side {
                    Side::Left => left_idx,
                    Side::Right => RIGHT_AVATAR_INDEX,
                },
            )
        };

        let interlude = line.full_text == INTERLUDE_MARKER;
        let display_end = || {
            let next = song.source.lines.get(r + 1).map_or(f64::INFINITY, |l| l.start);
            song.render_end(r).min(next)
        };
        let message = |kind, prefix: &str| CappellaMessage {
            id: format!("{prefix}-{start}-{r}"),
            kind,
            text: line.full_text.clone(),
            line_index: Some(r),
            side: assigned.0,
            avatar_index: assigned.1,
        };
        if interlude {
            items.push(message(MessageKind::Emo {
                tile: reaction_tile(&format!("interlude|{start}|{r}")),
                start: line.start,
                end: display_end().max(start + 0.12) as f32,
            }, "emo"));
        } else {
            items.push(message(MessageKind::Lyric, "line"));
        }
        since_reaction += 1;
        if !interlude && reactions < cap && since_reaction >= cfg.min_lines_between_random_emos
            && end - start >= 0.18 && cfg.random_emo_chance > 0.
        {
            let chance = cfg.random_emo_chance;
            if hash_unit(&format!("random-emo|{start}|{end}|{r}|{chance}")) < chance {
                let side = if assigned.0 == Side::Right { "right" } else { "left" };
                items.push(message(MessageKind::Emo {
                    tile: reaction_tile(&format!("reaction|{start}|{end}|{r}|{side}")),
                    start: line.end,
                    end: display_end().max(end + 0.08) as f32,
                }, "reaction"));
                reactions += 1;
                since_reaction = 0;
            }
        }

        if agent_assign.is_some() {
            prev_assign = Some(assigned);
        } else if force_right {
            seq_idx = 0;
            prev_assign = None;
        } else {
            if !carry_prev {
                if assigned.0 == Side::Left {
                    left_idx += 1;
                }
                seq_idx += 1;
            }
            prev_assign = Some(assigned);
        }
    }
    items
}

pub fn active_line_index_at(lines: &[LyricLine], t: f32) -> Option<usize> {
    for (idx, line) in lines.iter().enumerate().rev() {
        if t >= line.start {
            return Some(idx);
        }
    }
    None
}

#[inline]
fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    Rgb {
        r: (f32::from(a.r) + (f32::from(b.r) - f32::from(a.r)) * t).round() as u8,
        g: (f32::from(a.g) + (f32::from(b.g) - f32::from(a.g)) * t).round() as u8,
        b: (f32::from(a.b) + (f32::from(b.b) - f32::from(a.b)) * t).round() as u8,
    }
}

struct BubbleColors {
    bg: [f32; 4],
    border: [f32; 4],
    text: [f32; 4],
}

fn resolve_bubble_colors(side: Side, avatar_index: usize, theme: &Theme) -> BubbleColors {
    if side == Side::Right {
        BubbleColors {
            bg: rgba(mix_rgb(theme.accent, theme.primary, 0.18), 0.94),
            border: rgba(mix_rgb(theme.accent, theme.primary, 0.34), 0.30),
            text: rgba(theme.background, 1.0),
        }
    } else {
        let n = 0.18 + ((avatar_index % 9) as f32 / 8.0) * 0.62;
        BubbleColors {
            bg: rgba(mix_rgb(theme.secondary, theme.accent, n), 1.0),
            border: rgba(mix_rgb(theme.secondary, theme.accent, (n + 0.18).min(1.0)), 0.26),
            text: rgba(theme.primary, 1.0),
        }
    }
}

/// 3x3 avatar grid UV crop matching `X(e)` in `VisualizerCappella.js`.
fn avatar_grid_uv(side: Side, avatar_index: usize) -> [f32; 4] {
    let cell = match side {
        Side::Right => RIGHT_AVATAR_INDEX,
        Side::Left => LEFT_AVATAR_CYCLE[avatar_index % LEFT_AVATAR_CYCLE.len()],
    };
    let col = (cell % 3) as f32;
    let row = (cell / 3) as f32;
    [col / 3.0, row / 3.0, (col + 1.0) / 3.0, (row + 1.0) / 3.0]
}

fn format_mmss(sec: f32) -> String {
    if !sec.is_finite() || sec < 0.0 {
        return "0:00".to_string();
    }
    let s = sec.max(0.0).floor() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[derive(Clone, Debug)]
struct RowAnimState {
    entered_at: f32,
    state_changed_at: f32,
    was_active: bool,
    was_passed: bool,
    from_scale: f32,
    current_scale: f32,
    from_y: f32,
    current_y: f32,
    moved_at: f32,
    size_changed_at: f32,
    from_w: f32,
    from_h: f32,
    current_w: f32,
    current_h: f32,
    last_target_w: f32,
    last_target_h: f32,
}

/// Exact damped harmonic oscillator spring matching Framer Motion `(stiffness, damping, mass)`.
#[inline]
fn eval_spring(from: f32, to: f32, elapsed: f32, cfg: AvatarSpringCfg) -> f32 {
    if elapsed <= 0.0 {
        return from;
    }
    if (to - from).abs() < 1e-4 {
        return to;
    }
    let k = cfg.stiffness.max(1.0);
    let m = cfg.mass.max(0.05);
    let c = cfg.damping.max(0.0);
    let omega = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());
    let decay = (-zeta * omega * elapsed).exp();
    let diff = from - to;
    let disp = if zeta < 1.0 {
        let wd = omega * (1.0 - zeta * zeta).sqrt();
        diff * decay * ((wd * elapsed).cos() + (zeta * omega / wd) * (wd * elapsed).sin())
    } else {
        diff * decay * (1.0 + omega * elapsed)
    };
    to + disp
}

pub struct CappellaCpuState {
    pub revision: u64,
    pub intensity: AnimationIntensity,
    pub messages: Vec<CappellaMessage>,
    pub metrics_cache: LineMetricsCache,
    row_anims: HashMap<String, RowAnimState>,
    last_t: f32,
    pub bubbles_scratch: Vec<BubbleInstance>,
    pub avatars_scratch: Vec<AvatarInstance>,
    pub quads_scratch: Vec<QuadInstance>,
}

impl CappellaCpuState {
    pub fn new(song: &LyricSong, options: MotionOptions) -> Self {
        let intensity = intensity_from_i32(options.intensity);
        let preset = intensity_preset(intensity);
        let title = song
            .source
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Folia");
        let messages = build_message_sequence(song, title, &preset.sequencing);
        Self {
            revision: song.revision,
            intensity,
            messages,
            metrics_cache: LineMetricsCache::default(),
            row_anims: HashMap::new(),
            last_t: -1.0,
            bubbles_scratch: Vec::with_capacity(32),
            avatars_scratch: Vec::with_capacity(32),
            quads_scratch: Vec::with_capacity(2048),
        }
    }

    fn ensure_song(&mut self, song: &LyricSong, options: MotionOptions) {
        let intensity = intensity_from_i32(options.intensity);
        if song.revision != self.revision || intensity != self.intensity {
            self.revision = song.revision;
            self.intensity = intensity;
            let preset = intensity_preset(intensity);
            let title = song
                .source
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Folia");
            self.messages = build_message_sequence(song, title, &preset.sequencing);
            self.metrics_cache.clear();
            self.row_anims.clear();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        options: MotionOptions,
        width_phys: f32,
        height_phys: f32,
        atlas: &mut GlyphAtlas,
        has_cover: bool,
    ) -> ([f64; 3], f32) {
        self.ensure_song(song, options);
        self.bubbles_scratch.clear();
        self.avatars_scratch.clear();
        self.quads_scratch.clear();

        let scale_factor = (width_phys.min(height_phys) / 540.0).clamp(1.0, 2.6);
        let lw = (width_phys / scale_factor).max(320.0);
        let lh = (height_phys / scale_factor).max(240.0);

        let theme = theme_for(options.daylight);
        let bg = [
            f64::from(theme.background.r) / 255.0,
            f64::from(theme.background.g) / 255.0,
            f64::from(theme.background.b) / 255.0,
        ];

        // Clear animation jump on big backward/forward seek
        if self.last_t >= 0.0 && (t - self.last_t).abs() > 0.8 {
            self.row_anims.clear();
        }
        self.last_t = t;

        let preset = intensity_preset(self.intensity);
        let motion = preset.motion;
        let style = font_style_for(options, false);
        let base_font_css = (18.0 * options.font_scale).clamp(15.0, 26.0);

        let pad_x_outer = if lw >= 1024.0 {
            56.0
        } else if lw >= 640.0 {
            32.0
        } else {
            16.0
        };
        let pad_top = if lw >= 1024.0 {
            80.0
        } else if lw >= 640.0 {
            64.0
        } else {
            48.0
        };
        let container_w = (lw - pad_x_outer * 2.0).max(1.0).min(896.0);
        let container_x = (lw - container_w) * 0.5;
        let group_pct = if lw >= 640.0 { 0.68 } else { 0.78 };
        let group_max_w = (container_w * group_pct).floor();
        let avail_bubble_w = (group_max_w - AVATAR_SIZE_CSS - AVATAR_GAP_CSS).max(0.0);
        let max_text_w = (avail_bubble_w - 46.0).max(96.0);

        let active_idx = active_line_index_at(&song.lines, t);
        let is_active_line = |msg: &CappellaMessage| -> (bool, bool) {
            if let MessageKind::Emo { start, end, .. } = msg.kind {
                return (t >= start && t < end, t >= end);
            }
            match (msg.line_index, active_idx) {
                (Some(li), Some(ai)) => (li == ai, li < ai),
                (Some(_), None) => (false, false),
                _ => (false, false),
            }
        };

        let sticker_size = |active: bool| if active { motion.emo_active_size } else { motion.emo_inactive_size };
        let sticker_margin = |active: bool| {
            48. + if active { (motion.emo_active_size * (motion.active_scale - 1.).max(0.)).ceil() } else { 0. }
        };
        // Visible slice fitting available vertical height (`ie` in VisualizerCappella.js)
        let candidates: Vec<&CappellaMessage> = self
            .messages
            .iter()
            .filter(|m| match m.kind {
                MessageKind::Title => true,
                MessageKind::Emo { start, .. } => t >= start,
                MessageKind::Lyric => match (m.line_index, active_idx) {
                    (Some(li), Some(ai)) => li <= ai,
                    _ => false,
                },
            })
            .collect();

        let max_list_h = (lh - 240.0).max(200.0);
        let mut acc_h = 0.0_f32;
        let mut visible: Vec<&CappellaMessage> = Vec::new();
        for msg in candidates.into_iter().rev() {
            let (is_act, _) = is_active_line(msg);
            if matches!(msg.kind, MessageKind::Emo { .. }) {
                let height = sticker_size(is_act) + sticker_margin(is_act) + ROW_GAP_CSS;
                if (acc_h + height > max_list_h && visible.len() >= 2) || visible.len() >= MAX_ROWS_IN_WINDOW {
                    break;
                }
                acc_h += height;
                visible.insert(0, msg);
                continue;
            }
            let font_sz = match msg.kind {
                MessageKind::Title | MessageKind::Emo { .. } => base_font_css,
                MessageKind::Lyric => {
                    base_font_css
                        * if is_act {
                            motion.active_font_multiplier
                        } else {
                            motion.inactive_font_multiplier
                        }
                }
            };
            let px = if is_act {
                motion.active_padding_x
            } else {
                motion.inactive_padding_x
            };
            let py = if is_act {
                motion.active_padding_y
            } else {
                motion.inactive_padding_y
            };
            let lh_px = font_sz * 1.45;
            let meas = measure_bubble_text(
                &msg.text,
                atlas,
                font_sz,
                lh_px,
                max_text_w,
                px,
                py,
                scale_factor,
                style,
            );
            let min_h = if is_act {
                motion.active_min_height
            } else {
                motion.inactive_min_height
            }
            .max(lh_px + py * 2.0);
            let h = meas.height.max(min_h);
            let margin_top = if is_act && motion.active_scale > 1.0 {
                (h * (motion.active_scale - 1.0)).ceil()
            } else {
                0.0
            };
            let row_est = h + margin_top + ROW_GAP_CSS;
            if (acc_h + row_est > max_list_h && visible.len() >= 2) || visible.len() >= MAX_ROWS_IN_WINDOW {
                break;
            }
            acc_h += row_est;
            visible.insert(0, msg);
        }

        // First compute exact target top-left Y and geometry of each visible row
        struct RowLayout<'a> {
            msg: &'a CappellaMessage,
            is_act: bool,
            is_pass: bool,
            font_sz: f32,
            lh_px: f32,
            px: f32,
            py: f32,
            target_w: f32,
            target_h: f32,
            full_h: f32,
            lines_cnt: usize,
            target_y: f32,
            margin_top: f32,
            visible_chars: Option<usize>,
            reveal_count: usize,
            timestamp_ready: f32,
        }

        let mut rows_layout: Vec<RowLayout<'_>> = Vec::with_capacity(visible.len());
        let mut cursor_y = pad_top;

        for msg in visible {
            let (is_act, is_pass) = is_active_line(msg);
            let font_sz = match msg.kind {
                MessageKind::Title | MessageKind::Emo { .. } => base_font_css,
                MessageKind::Lyric => {
                    base_font_css
                        * if is_act {
                            motion.active_font_multiplier
                        } else {
                            motion.inactive_font_multiplier
                        }
                }
            };
            let px = if is_act {
                motion.active_padding_x
            } else {
                motion.inactive_padding_x
            };
            let py = if is_act {
                motion.active_padding_y
            } else {
                motion.inactive_padding_y
            };
            let lh_px = font_sz * 1.45;
            let min_h = if is_act {
                motion.active_min_height
            } else {
                motion.inactive_min_height
            }
            .max(lh_px + py * 2.0);
            let min_w = if is_act { 72.0_f32 } else { 0.0 };

            let (meas, full_h, visible_chars, reveal_count, ts_ready): (
                BubbleMeasure,
                f32,
                Option<usize>,
                usize,
                f32,
            ) = if let MessageKind::Emo { end, .. } = msg.kind {
                let size = sticker_size(is_act);
                (BubbleMeasure { width: size, height: size, lines: 0 }, size, None, 0, end)
            } else if let (MessageKind::Lyric, Some(li)) = (&msg.kind, msg.line_index) {
                let line = &song.lines[li];
                if is_act {
                    let am = self.metrics_cache.get_or_build(
                        li,
                        line,
                        atlas,
                        font_sz,
                        lh_px,
                        max_text_w,
                        px,
                        py,
                        scale_factor,
                        style,
                    );
                    let rev_times: Vec<f32> = am.chars.iter().map(|c| c.reveal_time).collect();
                    let bub_times: Vec<f32> =
                        am.chars.iter().map(|c| c.bubble_target_time).collect();
                    let rc = binary_count_le(&rev_times, t);
                    let bc = binary_count_le(&bub_times, t);
                    let sz_idx = bc.min(am.sizes.len().saturating_sub(1));
                    let cur_sz = am.sizes[sz_idx];
                    let full = am.sizes.last().map_or(min_h, |s| s.height);
                    (
                        cur_sz,
                        full,
                        Some(rc),
                        rc,
                        am.timestamp_ready_time,
                    )
                } else {
                    let m = measure_bubble_text(
                        &msg.text,
                        atlas,
                        font_sz,
                        lh_px,
                        max_text_w,
                        px,
                        py,
                        scale_factor,
                        style,
                    );
                    (m, m.height, None, msg.text.chars().count(), line.end)
                }
            } else {
                let m = measure_bubble_text(
                    &msg.text,
                    atlas,
                    font_sz,
                    lh_px,
                    max_text_w,
                    px,
                    py,
                    scale_factor,
                    style,
                );
                (m, m.height, None, msg.text.chars().count(), 0.0)
            };

            let sticker = matches!(msg.kind, MessageKind::Emo { .. });
            let target_w = if sticker { meas.width } else { meas.width.max(min_w).min(max_text_w + px * 2.0 + 2.0) };
            let target_h = meas.height.max(min_h);
            let margin_top = if sticker {
                sticker_margin(is_act)
            } else if is_act && motion.active_scale > 1.0 {
                (full_h.max(motion.active_min_height).max(40.0) * (motion.active_scale - 1.0))
                    .ceil()
            } else {
                0.0
            };

            cursor_y += margin_top;
            rows_layout.push(RowLayout {
                msg,
                is_act,
                is_pass,
                font_sz,
                lh_px,
                px,
                py,
                target_w,
                target_h,
                full_h,
                lines_cnt: meas.lines,
                target_y: cursor_y,
                margin_top,
                visible_chars,
                reveal_count,
                timestamp_ready: ts_ready,
            });
            cursor_y += target_h + ROW_GAP_CSS;
        }

        // Update spring / tween animations and emit primitives
        let visible_ids: std::collections::HashSet<&str> =
            rows_layout.iter().map(|r| r.msg.id.as_str()).collect();
        self.row_anims.retain(|k, _| visible_ids.contains(k.as_str()));

        let static_mode = options.motion <= 0.01;
        for row in rows_layout {
            let msg = row.msg;
            let target_scale = if row.is_act {
                motion.active_scale
            } else if row.is_pass {
                motion.passed_scale
            } else {
                1.0
            };

            let birth_t = match (msg.kind, msg.line_index) {
                (MessageKind::Emo { start, .. }, _) => start,
                (MessageKind::Title, _) => -10.0,
                (MessageKind::Lyric, Some(li)) => song.lines[li].start,
                (MessageKind::Lyric, None) => -10.0,
            };
            let settled_enter = static_mode || (t - birth_t) >= motion.row_enter_duration;

            let anim = self
                .row_anims
                .entry(msg.id.clone())
                .or_insert_with(|| RowAnimState {
                    entered_at: birth_t,
                    state_changed_at: birth_t,
                    was_active: row.is_act,
                    was_passed: row.is_pass,
                    from_scale: if settled_enter {
                        target_scale
                    } else {
                        motion.row_enter_scale
                    },
                    current_scale: target_scale,
                    from_y: if settled_enter {
                        row.target_y
                    } else {
                        row.target_y + motion.row_enter_y
                    },
                    current_y: row.target_y,
                    moved_at: birth_t,
                    size_changed_at: birth_t,
                    from_w: row.target_w,
                    from_h: row.target_h,
                    current_w: row.target_w,
                    current_h: row.target_h,
                    last_target_w: row.target_w,
                    last_target_h: row.target_h,
                });

            if anim.was_active != row.is_act || anim.was_passed != row.is_pass {
                anim.from_scale = anim.current_scale;
                anim.state_changed_at = t;
                anim.was_active = row.is_act;
                anim.was_passed = row.is_pass;
            }
            if (anim.last_target_w - row.target_w).abs() > 0.5
                || (anim.last_target_h - row.target_h).abs() > 0.5
            {
                anim.from_w = anim.current_w;
                anim.from_h = anim.current_h;
                anim.last_target_w = row.target_w;
                anim.last_target_h = row.target_h;
                anim.size_changed_at = t;
            }
            if (anim.current_y - row.target_y).abs() > 0.5 && (t - anim.moved_at) > 0.25 {
                anim.from_y = anim.current_y;
                anim.moved_at = t;
            }

            let enter_p = if static_mode {
                1.0
            } else {
                Ease::OUT.at(f64::from(
                    ((t - anim.entered_at) / motion.row_enter_duration.max(0.01)).clamp(0.0, 1.0),
                )) as f32
            };
            let pos_y = if static_mode {
                row.target_y
            } else {
                let mp = Ease::OUT.at(f64::from(((t - anim.moved_at) / 0.22).clamp(0.0, 1.0))) as f32;
                anim.from_y + (row.target_y - anim.from_y) * mp
            };
            let sz_p = if static_mode {
                1.0
            } else {
                Ease::OUT.at(f64::from(((t - anim.size_changed_at) / 0.2).clamp(0.0, 1.0))) as f32
            };
            let cur_w = anim.from_w + (row.target_w - anim.from_w) * sz_p;
            let cur_h = anim.from_h + (row.target_h - anim.from_h) * sz_p;
            let cur_scale = if static_mode {
                target_scale
            } else {
                eval_spring(
                    anim.from_scale,
                    target_scale,
                    (t - anim.state_changed_at).max(0.0),
                    motion.avatar_spring,
                )
            };

            anim.current_scale = cur_scale;
            anim.current_y = pos_y;
            anim.current_w = cur_w;
            anim.current_h = cur_h;

            let _ = (row.full_h, row.margin_top, row.lines_cnt, row.reveal_count);

            let row_op = enter_p * if row.is_pass { motion.passed_opacity } else { 1.0 };
            let is_right = msg.side == Side::Right;
            let cols = resolve_bubble_colors(msg.side, msg.avatar_index, &theme);

            // TransformOrigin = right ? (100%, 100%) : (0%, 100%) of the group
            let group_origin_x = if is_right {
                container_x + container_w
            } else {
                container_x
            };
            let group_origin_y = pos_y + cur_h;

            let scale_x = |x: f32| group_origin_x + (x - group_origin_x) * cur_scale;
            let scale_y = |y: f32| group_origin_y + (y - group_origin_y) * cur_scale;

            let av_x = if is_right {
                container_x + container_w - AVATAR_SIZE_CSS
            } else {
                container_x
            };
            let av_y = pos_y + cur_h - AVATAR_SIZE_CSS;
            let av_cx = scale_x(av_x + AVATAR_SIZE_CSS * 0.5) * scale_factor;
            let av_cy = scale_y(av_y + AVATAR_SIZE_CSS * 0.5) * scale_factor;
            let av_r = (AVATAR_SIZE_CSS * 0.5) * cur_scale * scale_factor;

            let seed = song.source.title.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Folia");
            let (source, uv) = if options.decor <= 0. {
                (0., avatar_grid_uv(msg.side, msg.avatar_index))
            } else if has_cover {
                (1., avatar_grid_uv(msg.side, msg.avatar_index))
            } else {
                (2., builtin_uv(builtin_avatar(seed, msg.side, msg.avatar_index), false))
            };
            self.avatars_scratch.push(AvatarInstance {
                center_rad_op: [av_cx, av_cy, av_r, row_op],
                uv_rect: uv,
                col_a: rgba(theme.primary, 1.0),
                col_b: rgba(theme.accent, 1.0),
                flags: [
                    source,
                    scale_factor.max(1.0),
                    0.22,
                    0.0,
                ],
            });

            let bub_x = if is_right {
                container_x + container_w - AVATAR_SIZE_CSS - AVATAR_GAP_CSS - cur_w
            } else {
                container_x + AVATAR_SIZE_CSS + AVATAR_GAP_CSS
            };
            let bub_y = pos_y;

            let bx_phys = scale_x(bub_x) * scale_factor;
            let by_phys = scale_y(bub_y) * scale_factor;
            let bw_phys = cur_w * cur_scale * scale_factor;
            let bh_phys = cur_h * cur_scale * scale_factor;

            let scaled_x = scale_x(bub_x);
            let scaled_y = scale_y(bub_y);
            if let MessageKind::Emo { tile, .. } = msg.kind {
                self.avatars_scratch.push(AvatarInstance {
                    center_rad_op: [bx_phys + bw_phys * 0.5, by_phys + bh_phys * 0.5, bw_phys * 0.5, row_op],
                    uv_rect: builtin_uv(tile, true),
                    flags: [2., 0., 0., 1.],
                    ..Default::default()
                });
            } else {
                let r_big = 24.0 * cur_scale * scale_factor;
                let r_tail = 6.0 * cur_scale * scale_factor;
                let corners = if is_right {
                    [r_big, r_big, r_tail, r_big] // tl, tr, br(tail), bl
                } else {
                    [r_big, r_big, r_big, r_tail] // tl, tr, br, bl(tail)
                };

                let glow_phase = if row.is_act && !static_mode {
                    (t / motion.glow_duration.max(0.2)).fract()
                } else {
                    0.0
                };
                let sweep_a = if is_right {
                    motion.glow_right_alpha
                } else {
                    motion.glow_left_alpha
                };

                self.bubbles_scratch.push(BubbleInstance {
                    rect: [bx_phys, by_phys, bw_phys, bh_phys],
                    fill_col: cols.bg,
                    border_col: cols.border,
                    corners,
                    glow_cfg: [
                        glow_phase,
                        sweep_a,
                        if row.is_act { motion.glow_opacity } else { 0.0 },
                        if row.is_act {
                            motion.active_shadow_alpha
                        } else {
                            0.18
                        },
                    ],
                    clip_fade: [row_op, scale_factor.max(1.0), 0.0, 0.0],
                });

                // Bubble text quads
                let char_fades: Option<Vec<(f32, f32)>> = if row.is_act {
                    if let (MessageKind::Lyric, Some(li)) = (&msg.kind, msg.line_index) {
                        let am = self.metrics_cache.get_or_build(
                            li,
                            &song.lines[li],
                            atlas,
                            row.font_sz,
                            row.lh_px,
                            max_text_w,
                            row.px,
                            row.py,
                            scale_factor,
                            style,
                        );
                        Some(am.chars.iter().map(|c| (c.reveal_time, c.fade_ms)).collect())
                    } else {
                        None
                    }
                } else {
                    None
                };

                let mut text_col = cols.text;
                text_col[3] *= row_op;

                emit_bubble_text_quads(
                    &mut self.quads_scratch,
                    atlas,
                    &msg.text,
                    char_fades.as_deref(),
                    row.visible_chars,
                    scaled_x,
                    scaled_y,
                    row.px * cur_scale,
                    row.py * cur_scale,
                    row.font_sz * cur_scale,
                    row.lh_px * cur_scale,
                    max_text_w * cur_scale,
                    scale_factor,
                    style,
                    text_col,
                    t,
                );
            }

            // The timestamp belongs to the originating line, including reactions.
            if let Some(li) = msg.line_index {
                let ts_ready = if row.is_pass || t >= row.timestamp_ready {
                    true
                } else {
                    false
                };
                if ts_ready {
                    let ts_elapsed = if row.is_pass {
                        1.0
                    } else {
                        ((t - row.timestamp_ready) / 0.18).clamp(0.0, 1.0)
                    };
                    let ts_alpha = 0.62 * Ease::OUT.at(f64::from(ts_elapsed)) as f32 * row_op;
                    let ts_y_off = 4.0 * (1.0 - Ease::OUT.at(f64::from(ts_elapsed)) as f32);
                    let ts_anchor_x = if is_right {
                        scaled_x - 8.0 * cur_scale
                    } else {
                        scaled_x + cur_w * cur_scale + 8.0 * cur_scale
                    };
                    let ts_bottom_y = scaled_y + cur_h * cur_scale - 4.0 * cur_scale + ts_y_off;
                    let ts_col = rgba(theme.secondary, ts_alpha);
                    emit_timestamp_quads(
                        &mut self.quads_scratch,
                        atlas,
                        &format_mmss(song.lines[li].end),
                        ts_anchor_x,
                        ts_bottom_y,
                        is_right,
                        scale_factor,
                        style,
                        ts_col,
                    );
                }
            }
        }

        (bg, scale_factor)
    }
}

pub struct UpstreamCappellaEngine {
    pub cpu: CappellaCpuState,
    pub gpu: CappellaGpu,
}

impl UpstreamCappellaEngine {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        swap_format: wgpu::TextureFormat,
        song: &LyricSong,
        options: MotionOptions,
    ) -> Self {
        Self {
            cpu: CappellaCpuState::new(song, options),
            gpu: CappellaGpu::new(device, queue, swap_format),
        }
    }

    pub fn set_cover_art(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) {
        self.gpu.set_cover_art(device, queue, rgba, width, height);
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        self.gpu.rebuild_swap_pipeline(device, swap_format);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        song: &LyricSong,
        t: f32,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
        quads: &QuadStage,
        has_custom_bg: bool,
        swap_is_srgb: bool,
    ) {
        let has_cover = self.gpu.has_cover;
        let (bg, scale_factor) = self.cpu.build_frame(
            song,
            t,
            options,
            width as f32,
            height as f32,
            atlas,
            has_cover,
        );
        let clear_col = wgpu::Color {
            r: bg[0],
            g: bg[1],
            b: bg[2],
            a: 1.0,
        };
        self.gpu.render(
            queue,
            encoder,
            swap_view,
            width,
            height,
            scale_factor,
            clear_col,
            has_custom_bg,
            &self.cpu.bubbles_scratch,
            &self.cpu.avatars_scratch,
            &self.cpu.quads_scratch,
            atlas,
            quads,
            swap_is_srgb,
        );
    }
}
