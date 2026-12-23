//! native port of upstream `Folia-rust/crates/folia-visualizer/src/anim.rs` and `styles/glow.rs`.
//! Shared across Partita (云阶), Tilt (倾诉), Cadenza (心象) and other upstream styles.

use folia_core::{AnimationIntensity, Line, Rgb, Theme};
use folia_lyrics::{RenderHints, Reveal, Transition, active_line};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;

/// `cubic-bezier(x1, y1, x2, y2)` easing as CSS defines it.
#[derive(Debug, Clone, Copy)]
pub struct Ease(f64, f64, f64, f64);

impl Ease {
    pub const LINEAR: Ease = Ease(0.0, 0.0, 1.0, 1.0);
    pub const OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
    pub const IN_OUT: Ease = Ease(0.42, 0.0, 0.58, 1.0);

    pub const fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Ease {
        Ease(x1, y1, x2, y2)
    }

    /// Eased progress for linear progress `t` in `0.0..=1.0`.
    pub fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let Ease(x1, y1, x2, y2) = self;
        if x1 == y1 && x2 == y2 {
            return t;
        }
        let bezier = |a: f64, b: f64, s: f64| {
            3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3)
        };
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..20 {
            let mid = (low + high) / 2.0;
            if bezier(x1, x2, mid) < t {
                low = mid;
            } else {
                high = mid;
            }
        }
        bezier(y1, y2, (low + high) / 2.0)
    }
}

/// A tween from `from` to `to` that started `elapsed` seconds ago.
pub fn tween(from: f64, to: f64, elapsed: f64, duration: f64, ease: Ease) -> f64 {
    if duration <= 0.0 || elapsed >= duration {
        return to;
    }
    from + (to - from) * ease.at(elapsed.max(0.0) / duration)
}

/// A spring released at rest from `from` towards `to` `elapsed` seconds ago (unit mass).
pub fn spring(from: f64, to: f64, elapsed: f64, stiffness: f64, damping: f64) -> f64 {
    let t = elapsed.max(0.0);
    let offset = from - to;
    let omega = stiffness.sqrt();
    let zeta = damping / (2.0 * omega);
    let decay = (-zeta * omega * t).exp();
    let displacement = if zeta < 1.0 {
        let omega_d = omega * (1.0 - zeta * zeta).sqrt();
        offset * decay * ((omega_d * t).cos() + zeta * omega / omega_d * (omega_d * t).sin())
    } else {
        offset * decay * (1.0 + omega * t)
    };
    to + displacement
}

/// Evaluates keyframes `values` placed at `times` (fractions of `duration`), easing each segment.
pub fn keyframes(values: &[f64], times: &[f64], elapsed: f64, duration: f64, ease: Ease) -> f64 {
    let progress = if duration > 0.0 {
        (elapsed / duration).clamp(0.0, 1.0)
    } else {
        1.0
    };
    for (i, pair) in times.windows(2).enumerate() {
        if progress <= pair[1] {
            let span = pair[1] - pair[0];
            let local = if span > 0.0 {
                (progress - pair[0]) / span
            } else {
                1.0
            };
            return values[i] + (values[i + 1] - values[i]) * ease.at(local);
        }
    }
    values.last().copied().unwrap_or_default()
}

/// Upstream seeded hash used by Classic and Partita (`fract(sin(seed + offset) * 10000)`).
#[inline]
pub fn random(seed: f64, offset: f64) -> f64 {
    let x = (seed + offset).sin() * 10000.0;
    x - x.floor()
}

pub fn intensity_from_i32(value: i32) -> AnimationIntensity {
    match value {
        0 => AnimationIntensity::Calm,
        2 => AnimationIntensity::Chaotic,
        _ => AnimationIntensity::Normal,
    }
}

pub fn theme_for(daylight: bool) -> Theme {
    if daylight {
        Theme::DAYLIGHT
    } else {
        Theme::MIDNIGHT
    }
}

pub fn bg_clear_color(daylight: bool) -> [f64; 3] {
    let bg = theme_for(daylight).background;
    [
        f64::from(bg.r) / 255.0,
        f64::from(bg.g) / 255.0,
        f64::from(bg.b) / 255.0,
    ]
}

pub fn rgba(rgb: Rgb, alpha: f32) -> [f32; 4] {
    [
        f32::from(rgb.r) / 255.0,
        f32::from(rgb.g) / 255.0,
        f32::from(rgb.b) / 255.0,
        alpha.clamp(0.0, 1.0),
    ]
}

pub fn font_style_for(options: MotionOptions, bold_default: bool) -> FontStyleKind {
    let bold = bold_default && options.bold;
    match (options.serif, bold) {
        (true, true) => FontStyleKind::SerifBold,
        (true, false) => FontStyleKind::SerifRegular,
        (false, true) => FontStyleKind::SansBold,
        (false, false) => FontStyleKind::SansRegular,
    }
}

/// Exact 2D similarity transform (translate -> rotate -> uniform scale) matching canvas `Frame` stacks.
#[derive(Debug, Clone, Copy)]
pub struct Transform2D {
    pub tx: f32,
    pub ty: f32,
    pub rot: f32,
    pub scale: f32,
}

impl Transform2D {
    pub const IDENTITY: Self = Self {
        tx: 0.0,
        ty: 0.0,
        rot: 0.0,
        scale: 1.0,
    };

    /// Equivalent to upstream `glow::scale_around(center, scale, offset_y)`.
    pub fn scale_around(cx: f32, cy: f32, scale: f64, offset_y: f64) -> Self {
        let s = scale as f32;
        Self {
            tx: cx - cx * s,
            ty: cy + offset_y as f32 - cy * s,
            rot: 0.0,
            scale: s,
        }
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        let (sr, cr) = self.rot.sin_cos();
        Self {
            tx: self.tx + (dx * cr - dy * sr) * self.scale,
            ty: self.ty + (dx * sr + dy * cr) * self.scale,
            rot: self.rot,
            scale: self.scale,
        }
    }

    pub fn rotate(self, radians: f32) -> Self {
        Self {
            rot: self.rot + radians,
            ..self
        }
    }

    pub fn scale(self, factor: f32) -> Self {
        Self {
            scale: self.scale * factor,
            ..self
        }
    }

    pub fn apply_point(self, x: f32, y: f32) -> (f32, f32) {
        let (sr, cr) = self.rot.sin_cos();
        (
            self.tx + (x * cr - y * sr) * self.scale,
            self.ty + (x * sr + y * cr) * self.scale,
        )
    }
}

/// One word's resting geometry; offsets in CSS pixels, angles in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WordConfig {
    pub x: f64,
    pub y: f64,
    pub rotate: f64,
    pub scale: f64,
    pub passed_rotate: f64,
    pub margin_right: f64,
}

/// Maximum half-width and half-height across the active pose and eight passed-turn intervals.
pub fn word_reach(width: f64, font_size: f64, config: &WordConfig) -> [f64; 2] {
    let bounds = |scale: f64, degrees: f64| {
        let angle = degrees.to_radians();
        let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
        [
            scale * (width * cos + font_size * sin) / 2.0,
            scale * (font_size * cos + width * sin) / 2.0,
        ]
    };
    let mut reach = bounds(config.scale * 1.4, config.rotate);
    for step in 0..=8 {
        let passed = bounds(
            config.scale,
            config.rotate + config.passed_rotate * f64::from(step) / 8.0,
        );
        reach[0] = reach[0].max(passed[0]);
        reach[1] = reach[1].max(passed[1]);
    }
    reach
}

/// The gap between two layout boxes that keeps their scaled and turned word drawings apart.
pub fn word_pair_gap(widths: [f64; 2], configs: [&WordConfig; 2], font_size: f64) -> f64 {
    let first = word_reach(widths[0], font_size, configs[0]);
    let second = word_reach(widths[1], font_size, configs[1]);
    first[0] - widths[0] / 2.0 + second[0] - widths[1] / 2.0 + configs[0].x - configs[1].x
}

/// A word's animated state at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub opacity: f64,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub rotate: f64,
    /// 0 is the theme's primary colour, 1 the accent colour.
    pub color: f64,
    pub glow: f64,
}

/// A word's pose at `time`: waiting until its lookahead, active until its active end, passed after.
pub fn word_pose(
    config: &WordConfig,
    start: f64,
    end: f64,
    hints: RenderHints,
    intensity: AnimationIntensity,
    rotation: bool,
    time: f64,
) -> Pose {
    let waiting = Pose {
        opacity: 0.0,
        scale: 0.5,
        x: config.x + config.y.sin() * 100.0,
        y: config.y + config.x.cos() * 50.0,
        rotate: if rotation { config.rotate + 20.0 } else { 0.0 },
        color: 0.0,
        glow: 0.0,
    };
    let active_at = start - hints.word_lookahead();
    let passed_at = hints.word_active_end(start, end);
    let duration = (passed_at - start).max(match hints.reveal {
        Reveal::Instant => 0.08,
        Reveal::Fast => 0.12,
        Reveal::Normal => 0.1,
    });
    if time < active_at {
        return waiting;
    }

    let active = |elapsed: f64| Pose {
        opacity: tween(0.0, 1.0, elapsed, 0.1, Ease::OUT),
        scale: spring(waiting.scale, config.scale * 1.4, elapsed, 200.0, 20.0),
        x: spring(waiting.x, config.x, elapsed, 200.0, 20.0),
        y: spring(waiting.y, config.y, elapsed, 200.0, 20.0),
        rotate: spring(waiting.rotate, config.rotate, elapsed, 200.0, 20.0),
        color: tween(0.0, 1.0, elapsed, duration, Ease::LINEAR),
        glow: glow_curve(hints.reveal, elapsed, duration),
    };
    if time <= passed_at {
        return active(time - active_at);
    }

    let from = active(passed_at - active_at);
    let elapsed = time - passed_at;
    let color_duration = match hints.reveal {
        Reveal::Instant => 0.12,
        Reveal::Fast => 0.24,
        Reveal::Normal => 0.8,
    };
    let rest = if intensity == AnimationIntensity::Chaotic {
        0.9
    } else {
        0.82
    };
    Pose {
        opacity: tween(from.opacity, rest, elapsed, 0.5, Ease::OUT),
        scale: tween(from.scale, config.scale, elapsed, 0.5, Ease::OUT),
        x: tween(from.x, config.x, elapsed, 0.5, Ease::OUT),
        y: tween(from.y, config.y, elapsed, 0.5, Ease::OUT),
        rotate: tween(
            from.rotate,
            config.rotate + config.passed_rotate,
            elapsed,
            5.0,
            Ease::LINEAR,
        ),
        color: tween(from.color, 0.0, elapsed, color_duration, Ease::IN_OUT),
        glow: tween(from.glow, 0.0, elapsed, 0.3, Ease::OUT),
    }
}

fn glow_curve(reveal: Reveal, elapsed: f64, duration: f64) -> f64 {
    match reveal {
        Reveal::Instant => {
            keyframes(&[0.0, 1.0, 0.0], &[0.0, 0.35, 1.0], elapsed, duration.min(0.12), Ease::OUT)
        }
        Reveal::Fast => keyframes(
            &[0.0, 1.0, 0.0],
            &[0.0, 0.4, 1.0],
            elapsed,
            duration.clamp(0.12, 0.2),
            Ease::IN_OUT,
        ),
        Reveal::Normal => {
            keyframes(&[0.0, 1.0, 1.0], &[0.0, 0.9, 1.0], elapsed, duration, Ease::IN_OUT)
        }
    }
}

/// Calls `draw` for every line on screen at `time` with its container opacity and scale:
/// the lines still leaving, then the active line entering.
pub fn visible_lines<'a>(
    lines: &'a [Line],
    time: f64,
    mut draw: impl FnMut(&'a Line, f64, f64, bool),
) {
    let active = active_line(lines, time);
    let leaving = lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(i, line)| Some(*i) != active && line.start <= time)
        .take(2);
    for (_, line) in leaving {
        let (exit_at, duration) = exit_timing(lines, line);
        if time >= exit_at && time < exit_at + duration {
            let (opacity, scale) =
                exit_pose(RenderHints::of(line).transition, time - exit_at, duration);
            draw(line, opacity, scale, false);
        }
    }
    if let Some(index) = active {
        let line = &lines[index];
        let (opacity, scale) = enter_pose(RenderHints::of(line).transition, time - line.start);
        draw(line, opacity, scale, true);
    }
}

/// When a line starts leaving: its render end, or the next line's start when that is sooner.
pub fn exit_at(lines: &[Line], line: &Line) -> f64 {
    let end = RenderHints::of(line).render_end;
    let next = lines
        .iter()
        .map(|other| other.start)
        .find(|start| *start > line.start);
    next.map_or(end, |start| end.min(start))
}

fn exit_timing(lines: &[Line], line: &Line) -> (f64, f64) {
    let duration = match RenderHints::of(line).transition {
        Transition::Normal => 0.3,
        Transition::Fast => 0.16,
        Transition::None => 0.12,
    };
    (exit_at(lines, line), duration)
}

fn enter_pose(transition: Transition, elapsed: f64) -> (f64, f64) {
    match transition {
        Transition::None => (1.0, 1.0),
        Transition::Fast => (
            tween(0.35, 1.0, elapsed, 0.16, Ease::OUT),
            tween(0.96, 1.0, elapsed, 0.16, Ease::OUT),
        ),
        Transition::Normal => (
            tween(0.0, 1.0, elapsed, 0.3, Ease::OUT),
            spring(0.9, 1.0, elapsed, 500.0, 25.0),
        ),
    }
}

fn exit_pose(transition: Transition, elapsed: f64, duration: f64) -> (f64, f64) {
    let (ease, scale) = match transition {
        Transition::Normal => (Ease::OUT, 1.1),
        Transition::Fast => (Ease::IN_OUT, 1.04),
        Transition::None => (Ease::OUT, 1.02),
    };
    (
        tween(1.0, 0.0, elapsed, duration, ease),
        tween(1.0, scale, elapsed, duration, ease),
    )
}

/// The whole line's slow float: a vertical offset in CSS pixels and a scale.
pub fn breathing(time: f64, intensity: AnimationIntensity, multiplier: f64) -> (f64, f64) {
    if multiplier <= 0.0 {
        return (0.0, 1.0);
    }
    let (distance, period) = match intensity {
        AnimationIntensity::Calm => (10.0, 8.5),
        AnimationIntensity::Normal => (14.0, 7.0),
        AnimationIntensity::Chaotic => (18.0, 5.8),
    };
    let d = distance * multiplier;
    let phase = time.rem_euclid(period);
    let times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let y = keyframes(&[0.0, -d, 0.0, d * 0.45, 0.0], &times, phase, period, Ease::IN_OUT);
    let scale = keyframes(
        &[1.0, 1.0 + 0.01 * multiplier, 1.0, 1.0 - 0.005 * multiplier, 1.0],
        &times,
        phase,
        period,
        Ease::IN_OUT,
    );
    (y, scale)
}

/// Measure a word's advance width in CSS logical pixels using the shared glyph atlas.
pub fn measure_word_css(
    atlas: &mut GlyphAtlas,
    text: &str,
    font_css: f32,
    scale_factor: f32,
    style: FontStyleKind,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let phys = (font_css * scale_factor).max(8.0);
    let mut total_css = 0.0_f32;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, phys, style);
        total_css += (g.advance * (phys / g.bucket_px)) / scale_factor;
    }
    total_css
}

/// Emit one centered word under `word_tf` (in CSS logical space -> scaled to physical pixels).
#[allow(clippy::too_many_arguments)]
pub fn emit_word_quads(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    font_css: f32,
    style: FontStyleKind,
    word_tf: Transform2D,
    scale_factor: f32,
    color: [f32; 4],
) {
    emit_word_quads_sheared(quads, atlas, text, font_css, style, word_tf, scale_factor, color, 0.0);
}

/// Emit one centered word/grapheme with optional synthetic italic horizontal shear (`tan(angle)`, top leans right).
#[allow(clippy::too_many_arguments)]
pub fn emit_word_quads_sheared(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    font_css: f32,
    style: FontStyleKind,
    word_tf: Transform2D,
    scale_factor: f32,
    color: [f32; 4],
    shear: f32,
) {
    if text.trim().is_empty() || color[3] <= 0.002 {
        return;
    }
    let eff_px_phys = (font_css * word_tf.scale * scale_factor).clamp(8.0, 320.0);
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut total_w_css = 0.0_f32;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, eff_px_phys, style);
        let adv_css = g.advance * (font_css / g.bucket_px);
        glyphs.push((g, adv_css));
        total_w_css += adv_css;
    }

    let mut local_x = -total_w_css * 0.5;
    for (g, adv_css) in glyphs {
        let cx_local = local_x + adv_css * 0.5;
        local_x += adv_css;
        if g.width <= 0.5 || g.height <= 0.5 {
            continue;
        }
        let unit_css = font_css / g.bucket_px;
        let ox = (g.left + g.width * 0.5 - g.advance * 0.5) * unit_css;
        let oy = (font_css * 0.32) - (g.top - g.height * 0.5) * unit_css;
        let sheared_x = cx_local + ox - oy * shear;
        let (px_css, py_css) = word_tf.apply_point(sheared_x, oy);
        let unit_phys = unit_css * word_tf.scale * scale_factor;
        quads.push(QuadInstance {
            center: [px_css * scale_factor, py_css * scale_factor],
            half_size: [g.width * unit_phys * 0.5, g.height * unit_phys * 0.5],
            uv_rect: [g.u0, g.v0, g.u1, g.v1],
            color,
            params: [word_tf.rot, 0.0, shear, 0.0],
        });
    }
}

/// Draws one word at `(at_x, at_y)` in parent space with its pose: 1.06x accent halo + body.
#[allow(clippy::too_many_arguments)]
pub fn draw_word(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &Theme,
    style: FontStyleKind,
    text: &str,
    at_x: f32,
    at_y: f32,
    pose: &Pose,
    parent_tf: Transform2D,
    line_opacity: f64,
    font_css: f32,
    scale_factor: f32,
) {
    let alpha = (pose.opacity * line_opacity) as f32;
    if alpha <= 0.002 {
        return;
    }
    let body = rgba(theme.primary.mix(theme.accent, pose.color as f32), alpha);
    let glow_a = (pose.glow * pose.opacity * line_opacity * 0.45) as f32;
    let word_tf = parent_tf
        .translate(at_x + pose.x as f32, at_y + pose.y as f32)
        .rotate((pose.rotate as f32).to_radians())
        .scale(pose.scale as f32);

    if glow_a > 0.01 {
        emit_word_quads(
            quads,
            atlas,
            text,
            font_css,
            style,
            word_tf.scale(1.06),
            scale_factor,
            rgba(theme.accent, glow_a),
        );
    }
    emit_word_quads(
        quads,
        atlas,
        text,
        font_css,
        style,
        word_tf,
        scale_factor,
        body,
    );
}

/// Emit a 1px crisp line segment between `(x0, y0)` and `(x1, y1)` in `tf` CSS space.
#[allow(clippy::too_many_arguments)]
pub fn emit_line_segment(
    quads: &mut Vec<QuadInstance>,
    tf: Transform2D,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness_css: f32,
    scale_factor: f32,
    color: [f32; 4],
) {
    if color[3] <= 0.002 {
        return;
    }
    let (ax, ay) = tf.apply_point(x0, y0);
    let (bx, by) = tf.apply_point(x1, y1);
    let dx = (bx - ax) * scale_factor;
    let dy = (by - ay) * scale_factor;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.25 {
        return;
    }
    let thick = (thickness_css * tf.scale * scale_factor).max(1.0);
    quads.push(QuadInstance {
        center: [(ax + bx) * 0.5 * scale_factor, (ay + by) * 0.5 * scale_factor],
        half_size: [len * 0.5, thick * 0.5],
        uv_rect: [0.0, 0.0, 0.0, 0.0],
        color,
        params: [dy.atan2(dx), 1.0, 0.0, 0.0],
    });
}

/// The active line's translation under the lyrics, in the theme's secondary colour (`glow::draw_translation`).
#[allow(clippy::too_many_arguments)]
pub fn draw_translation(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    theme: &Theme,
    options: MotionOptions,
    line: &Line,
    lw: f32,
    lh: f32,
    scale_factor: f32,
    opacity: f64,
) {
    if !options.translation {
        return;
    }
    let Some(translation) = folia_core::SubtitleContentMode::Translation.single(line) else {
        return;
    };
    let alpha = opacity as f32;
    if alpha <= 0.002 {
        return;
    }
    let sub_px = 20.0 * options.font_scale;
    let style = font_style_for(options, false);
    let tf = Transform2D::IDENTITY.translate(lw * 0.5, lh * 0.86);
    emit_word_quads(
        quads,
        atlas,
        translation,
        sub_px,
        style,
        tf,
        scale_factor,
        rgba(theme.secondary, alpha),
    );
}
