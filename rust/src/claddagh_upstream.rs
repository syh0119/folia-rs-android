//! Claddagh (回环) — native port of upstream `Folia-rust/crates/folia-visualizer/src/styles/claddagh/`
//! and `VisualizerCladdagh.js`.
//!
//! Graphemes orbit a tilted 3D ellipse whose rotation springs along `center_line`, while
//! two independent Framer-Motion band springs (`bass` 150/25, `vocal` 120/24) drive the
//! center axis line and chorus radius swell. Zero invented beat-pumping vibration.

use std::rc::Rc;

use folia_core::{AnimationIntensity, AudioFrame, Line, Rgb};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;
use crate::upstream_glow::{
    bg_clear_color, font_style_for, intensity_from_i32, measure_word_css, rgba, spring, theme_for,
};

pub const FONT_PX: f32 = 72.0;
const MAX_ARC: f64 = 4.25;
const LETTER_EM: f32 = 0.04;
const TRACKING_EM: f32 = 0.18;
const BACK_FOLLOW: f64 = 0.28;
const BACK_ORBIT: f64 = 0.52;
const ENTRY_LEAD: f64 = 0.34;
const SPRING_K: f64 = 55.0 / 0.9;
const SPRING_C: f64 = 14.0 / 0.9;

/// Exact 13-tap hexagonal Gaussian blur kernel from upstream `claddagh/mod.rs`.
const HEX_13_OFFSETS: &[(f32, f32)] = &[
    (0.0, 0.0),
    (0.7, 0.0),
    (0.35, 0.6062),
    (-0.35, 0.6062),
    (-0.7, 0.0),
    (-0.35, -0.6062),
    (0.35, -0.6062),
    (1.5, 0.0),
    (0.75, 1.299),
    (-0.75, 1.299),
    (-1.5, 0.0),
    (-0.75, -1.299),
    (0.75, -1.299),
];

/// Inner 7-tap hex ring for light blur (`0.2 <= sigma < 1.4`) to preserve crispness without excess quads.
const HEX_7_OFFSETS: &[(f32, f32)] = &[
    (0.0, 0.0),
    (0.7, 0.0),
    (0.35, 0.6062),
    (-0.35, 0.6062),
    (-0.7, 0.0),
    (-0.35, -0.6062),
    (0.35, -0.6062),
];

/// Soft radial ring for word glow layers (`sigma` in CSS px).
const GLOW_6_OFFSETS: &[(f32, f32)] = &[
    (0.65, 0.0),
    (0.325, 0.5629),
    (-0.325, 0.5629),
    (-0.65, 0.0),
    (-0.325, -0.5629),
    (0.325, -0.5629),
];

/// Default tuning from upstream `claddagh/tuning.rs` manifest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CladdaghTuning {
    pub focus_scale_ratio: f32,
    pub radius_scale: f32,
    pub position_x: f32,
    pub position_y: f32,
    pub ellipse_tilt_deg: f32,
    pub show_axis_line: bool,
    pub letter_spacing_offset: f32,
    pub show_translation: bool,
    pub translation_scale: f32,
    pub translation_letter_spacing_offset: f32,
}

impl Default for CladdaghTuning {
    fn default() -> Self {
        Self {
            focus_scale_ratio: 0.65,
            radius_scale: 1.0,
            position_x: 0.0,
            position_y: 0.0,
            ellipse_tilt_deg: 45.0,
            show_axis_line: true,
            letter_spacing_offset: 0.0,
            show_translation: false,
            translation_scale: 1.0,
            translation_letter_spacing_offset: 0.0,
        }
    }
}

/// One second-order spring on an audio band (`VisualizerCladdagh.tsx` `useSpring`). Mass is 1.
#[derive(Debug, Clone, Copy)]
pub struct BandSpring {
    stiffness: f32,
    damping: f32,
    value: f32,
    velocity: f32,
}

impl BandSpring {
    pub fn new(stiffness: f32, damping: f32) -> Self {
        Self {
            stiffness,
            damping,
            value: 0.0,
            velocity: 0.0,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn step(&mut self, target: f32, dt: f32) {
        if dt <= 0.0 || self.stiffness <= 0.0 {
            return;
        }
        let omega = self.stiffness.sqrt();
        let zeta = self.damping / (2.0 * omega);
        let offset = self.value - target;
        let (next, velocity) = if (zeta - 1.0).abs() < 1.0e-4 {
            let envelope = (-omega * dt).exp();
            let slope = self.velocity + omega * offset;
            let n = envelope * (offset + slope * dt);
            (n, -omega * n + envelope * slope)
        } else if zeta < 1.0 {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let envelope = (-zeta * omega * dt).exp();
            let (sin, cos) = (wd * dt).sin_cos();
            let coeff = (self.velocity + zeta * omega * offset) / wd;
            let n = envelope * (offset * cos + coeff * sin);
            let derived = envelope * (-offset * wd * sin + coeff * wd * cos);
            (n, -zeta * omega * n + derived)
        } else {
            let wd = omega * (zeta * zeta - 1.0).sqrt();
            let root_a = -zeta * omega + wd;
            let root_b = -zeta * omega - wd;
            let share = (self.velocity - root_b * offset) / (root_a - root_b);
            let rest = offset - share;
            let decay_a = (root_a * dt).exp();
            let decay_b = (root_b * dt).exp();
            (
                share * decay_a + rest * decay_b,
                share * root_a * decay_a + rest * root_b * decay_b,
            )
        };
        self.value = target + next;
        self.velocity = velocity;
    }
}

/// The playback bridge writes 0..=255.
#[inline]
pub fn unit(value: f32) -> f32 {
    if value.is_finite() {
        (value / 255.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// One grapheme and the time it is sung.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// One grapheme after it has been measured onto the ring.
#[derive(Debug, Clone)]
pub struct Placed {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub nominal: f64,
    pub arc_scale: f64,
}

/// Where one glyph sits this frame. Coordinates are CSS pixels from the ring centre.
#[derive(Debug, Clone, Copy)]
pub struct GlyphPose {
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
    pub scale: f32,
    pub rotation: f32,
}

#[derive(Debug, Clone)]
pub struct LineLayout {
    pub placed: Vec<Placed>,
    pub translation: Vec<Placed>,
    pub colors: Vec<Option<Rgb>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    revision: u64,
    start_bits: u64,
    lw_bits: u32,
    lh_bits: u32,
    font_scale_bits: u32,
    focus_bits: u32,
    radius_scale_bits: u32,
    letter_bits: u32,
    show_translation: bool,
    translation_enabled: bool,
    translation_scale_bits: u32,
    translation_letter_bits: u32,
    serif: bool,
    bold: bool,
}

pub struct CladdaghCache {
    entries: Vec<(LayoutKey, Rc<LineLayout>)>,
    pub bass: BandSpring,
    pub vocal: BandSpring,
    pub tuning: CladdaghTuning,
}

impl Default for CladdaghCache {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            bass: BandSpring::new(150.0, 25.0),
            vocal: BandSpring::new(120.0, 24.0),
            tuning: CladdaghTuning::default(),
        }
    }
}

impl CladdaghCache {
    const CAPACITY: usize = 12;

    fn get_or_insert(
        &mut self,
        key: LayoutKey,
        build_fn: impl FnOnce() -> Rc<LineLayout>,
    ) -> Rc<LineLayout> {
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

    #[allow(clippy::too_many_arguments)]
    pub fn build_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        width: f32,
        height: f32,
        atlas: &mut GlyphAtlas,
        quads: &mut Vec<QuadInstance>,
    ) -> [f64; 3] {
        quads.clear();
        let bg = bg_clear_color(options.daylight);
        let step_dt = dt.clamp(0.0, 0.05);
        self.bass.step(audio.bass, step_dt);
        self.vocal.step(audio.vocal, step_dt);

        let lines = &song.source.lines;
        if lines.is_empty() || width <= 0.0 || height <= 0.0 {
            return bg;
        }
        let time = f64::from(t);
        let Some(center) = center_line(lines, time) else {
            return bg;
        };

        let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
        let lw = (width / scale_factor).max(320.0);
        let lh = (height / scale_factor).max(240.0);

        let theme = theme_for(options.daylight);
        let intensity = intensity_from_i32(options.intensity);
        let main_style = font_style_for(options, true);
        let sub_style = font_style_for(options, false);
        let tuning = self.tuning;

        let font_px = FONT_PX * options.font_scale;
        let base_rx = (lw * 0.44).min(560.0) * tuning.radius_scale;
        let ring = ring_angle(lines, time);
        let power = unit(self.bass.value());
        let scale_factor_r = radius_scale_of(intensity, power);
        let rx = base_rx * scale_factor_r;

        let ox = lw * tuning.position_x / 100.0;
        let oy = lh * tuning.position_y / 100.0;

        if tuning.show_axis_line {
            draw_axis(
                quads,
                lw,
                lh,
                ox,
                oy,
                scale_factor,
                &theme,
                tuning.ellipse_tilt_deg,
                &self.bass,
                &self.vocal,
                audio.has_spectrum,
                paused,
            );
        }

        let default_focus = CladdaghTuning::default().focus_scale_ratio;
        let spacing = f64::from((1.0 + tuning.focus_scale_ratio) / (1.0 + default_focus));
        let sub_px = font_px * 0.5 * tuning.translation_scale;

        let mk_key = |line: &Line| LayoutKey {
            revision: song.revision,
            start_bits: line.start.to_bits(),
            lw_bits: lw.to_bits(),
            lh_bits: lh.to_bits(),
            font_scale_bits: options.font_scale.to_bits(),
            focus_bits: tuning.focus_scale_ratio.to_bits(),
            radius_scale_bits: tuning.radius_scale.to_bits(),
            letter_bits: tuning.letter_spacing_offset.to_bits(),
            show_translation: tuning.show_translation,
            translation_enabled: options.translation,
            translation_scale_bits: tuning.translation_scale.to_bits(),
            translation_letter_bits: tuning.translation_letter_spacing_offset.to_bits(),
            serif: options.serif,
            bold: options.bold,
        };

        let active_line = &lines[center];
        let active_key = mk_key(active_line);
        let active_layout = self.get_or_insert(active_key, || {
            measured_line(
                active_line,
                font_px,
                base_rx,
                spacing,
                tuning.letter_spacing_offset,
                options.translation && tuning.show_translation,
                sub_px,
                tuning.translation_letter_spacing_offset,
                main_style,
                sub_style,
                scale_factor,
                &theme.word_colors,
                atlas,
            )
        });
        let active_end = render_end(lines, center);
        let active_offset = sung_offset(&active_layout.placed, time, active_end);
        let active_progress = playback_progress(&active_layout.placed, time, active_end);

        let first_idx = center.saturating_sub(1);
        let last_idx = (center + 2).min(lines.len().saturating_sub(1));
        for index in first_idx..=last_idx {
            let line = &lines[index];
            let layout = if index == center {
                Rc::clone(&active_layout)
            } else {
                let key = mk_key(line);
                self.get_or_insert(key, || {
                    measured_line(
                        line,
                        font_px,
                        base_rx,
                        spacing,
                        tuning.letter_spacing_offset,
                        options.translation && tuning.show_translation,
                        sub_px,
                        tuning.translation_letter_spacing_offset,
                        main_style,
                        sub_style,
                        scale_factor,
                        &theme.word_colors,
                        atlas,
                    )
                })
            };

            let own_end = render_end(lines, index);
            let own_offset = sung_offset(&layout.placed, time, own_end);
            let shift = word_shift(index, center, own_offset, active_offset, active_progress, ring);
            let line_diff = (ring - index as f64 * std::f64::consts::PI).abs() / std::f64::consts::PI;
            let (fade, length_scale) = length_factors(lines, index, center, line_diff);
            let upcoming = entry_progress(line, time, index > center);
            let moment = RingMoment {
                line_index: index,
                center,
                ring,
                word_offset: shift,
                rx,
                focus_scale: tuning.focus_scale_ratio,
                tilt_deg: tuning.ellipse_tilt_deg,
                power,
                chorus: line.is_chorus,
                length_fade: fade,
                length_scale,
                upcoming,
                font_px,
            };

            let center_x = lw * 0.5 + ox;
            let center_y = lh * 0.5 + oy;

            for (gi, item) in layout.placed.iter().enumerate() {
                let pose = glyph(item, gi, &moment);
                if pose.opacity <= 0.004 || pose.scale <= 0.01 {
                    continue;
                }
                let (blur, focus) = camera(item, &moment);
                let sung = sung_amount(item, time);
                let highlight = layout.colors.get(gi).copied().flatten().unwrap_or(theme.accent);
                let color = theme.primary.mix(highlight, sung);
                let alpha = 0.55 + 0.45 * sung;

                let progress = ((time - item.start) / (item.end - item.start).max(0.001))
                    .clamp(0.0, 1.0) as f32;
                let flash = if progress > 0.0 && progress < 0.4 {
                    (1.0 - progress / 0.4).powi(2) * 0.65
                } else {
                    0.0
                };
                let glow = if moment.chorus {
                    (36.0 + moment.power * 24.0) * focus.powf(1.5)
                } else {
                    24.0 * focus.powi(2)
                } * (1.0 + flash);
                let g_fade = ((glow - 0.5) / 2.0).clamp(0.0, 1.0);

                if glow > 0.5 && g_fade > 0.01 {
                    if moment.chorus {
                        emit_blurred_glyph(
                            quads,
                            atlas,
                            &item.text,
                            font_px,
                            main_style,
                            pose,
                            center_x,
                            center_y,
                            scale_factor,
                            color,
                            alpha * g_fade * pose.opacity * 0.42,
                            (glow * 0.8).hypot(blur),
                            true,
                        );
                        emit_blurred_glyph(
                            quads,
                            atlas,
                            &item.text,
                            font_px,
                            main_style,
                            pose,
                            center_x,
                            center_y,
                            scale_factor,
                            color,
                            alpha * g_fade * pose.opacity * 0.48,
                            (glow * 0.5).hypot(blur),
                            true,
                        );
                        emit_blurred_glyph(
                            quads,
                            atlas,
                            &item.text,
                            font_px,
                            main_style,
                            pose,
                            center_x,
                            center_y,
                            scale_factor,
                            color.mix(theme.primary, 0.65),
                            g_fade * pose.opacity * 0.55,
                            (glow * 0.175).hypot(blur),
                            true,
                        );
                    } else {
                        emit_blurred_glyph(
                            quads,
                            atlas,
                            &item.text,
                            font_px,
                            main_style,
                            pose,
                            center_x,
                            center_y,
                            scale_factor,
                            color,
                            alpha * g_fade * pose.opacity * 0.45,
                            (glow * 0.5).hypot(blur),
                            true,
                        );
                    }
                }

                emit_blurred_glyph(
                    quads,
                    atlas,
                    &item.text,
                    font_px,
                    main_style,
                    pose,
                    center_x,
                    center_y,
                    scale_factor,
                    color,
                    alpha * pose.opacity,
                    blur,
                    false,
                );
            }

            if !layout.translation.is_empty() {
                let trans_sung = playback_progress(&layout.placed, time, own_end) as f32
                    * layout.translation.len() as f32;
                for (ti, item) in layout.translation.iter().enumerate() {
                    let (pose, blur) = translation_glyph(item, ti, &moment, sub_px);
                    if pose.opacity <= 0.004 || pose.scale <= 0.01 {
                        continue;
                    }
                    let amount = (trans_sung - ti as f32).clamp(0.0, 1.0);
                    let ink = theme.primary.mix(theme.accent, amount);
                    let op = (0.55 + 0.3 * amount) * pose.opacity;
                    emit_blurred_glyph(
                        quads,
                        atlas,
                        &item.text,
                        sub_px,
                        sub_style,
                        pose,
                        center_x,
                        center_y,
                        scale_factor,
                        ink,
                        op,
                        blur,
                        false,
                    );
                }
            }
        }

        bg
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_axis(
    quads: &mut Vec<QuadInstance>,
    lw: f32,
    lh: f32,
    ox: f32,
    oy: f32,
    scale_factor: f32,
    theme: &folia_core::Theme,
    tilt_deg: f32,
    bass_spring: &BandSpring,
    vocal_spring: &BandSpring,
    has_spectrum: bool,
    paused: bool,
) {
    let (bass, vocal) = if !paused && has_spectrum {
        (unit(bass_spring.value()), unit(vocal_spring.value()))
    } else {
        (0.0, 0.0)
    };
    let color_power = bass.max(vocal);
    let ratio = ((color_power - 0.02).max(0.0) / 0.58).min(1.0);
    let from = theme.primary;
    let mut to = theme.accent;
    if to == from {
        to = theme.secondary;
    }
    if to == from {
        to = Rgb::hex(0x00ff_ffff);
    }
    let mixed = from.mix(to, ratio);
    let alpha = 0.2 + 0.75 * ratio;
    let bass_sq = bass * bass;
    let scale_x = 1.0 + bass_sq * 1.5;
    let scale_y = 1.0 + bass_sq * 0.5;
    let angle = (90.0 - tilt_deg).to_radians();

    quads.push(QuadInstance {
        center: [(lw * 0.5 + ox) * scale_factor, (lh * 0.5 + oy) * scale_factor],
        half_size: [
            150.0 * scale_x * scale_factor,
            2.0 * scale_y * scale_factor,
        ],
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        color: rgba(mixed, alpha),
        params: [angle, 7.0, 0.0, 0.0],
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_blurred_glyph(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    font_px: f32,
    style: FontStyleKind,
    pose: GlyphPose,
    cx_css: f32,
    cy_css: f32,
    scale_factor: f32,
    color: Rgb,
    total_alpha: f32,
    sigma_css: f32,
    is_glow: bool,
) {
    if text.trim().is_empty() || total_alpha <= 0.002 || pose.scale <= 0.01 {
        return;
    }
    let eff_px = (font_px * pose.scale * scale_factor).clamp(8.0, 320.0);
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut total_w_css = 0.0_f32;
    for ch in text.chars() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let g = atlas.get_or_rasterize(s, eff_px, style);
        let adv_css = g.advance * (font_px / g.bucket_px);
        glyphs.push((g, adv_css));
        total_w_css += adv_css;
    }

    let offsets: &[(f32, f32)] = if is_glow {
        GLOW_6_OFFSETS
    } else if sigma_css < 0.2 {
        &[(0.0, 0.0)]
    } else if sigma_css < 1.4 {
        HEX_7_OFFSETS
    } else {
        HEX_13_OFFSETS
    };
    let tap_alpha = if offsets.len() == 1 {
        total_alpha
    } else if is_glow {
        total_alpha / offsets.len() as f32
    } else {
        1.0 - (1.0 - total_alpha.clamp(0.0, 0.999)).powf(1.0 / offsets.len() as f32)
    };
    let col = rgba(color, tap_alpha);
    let rot = pose.rotation.to_radians();
    let (sin_r, cos_r) = rot.sin_cos();

    let mut local_x = -total_w_css * 0.5;
    for (g, adv_css) in glyphs {
        let cx_local = local_x + adv_css * 0.5;
        local_x += adv_css;
        if g.width <= 0.5 || g.height <= 0.5 {
            continue;
        }
        let unit_css = font_px / g.bucket_px;
        let ox = (g.left + g.width * 0.5 - g.advance * 0.5) * unit_css;
        let oy = (font_px * 0.32) - (g.top - g.height * 0.5) * unit_css;
        let unit_phys = unit_css * pose.scale * scale_factor;
        let half_w = g.width * unit_phys * 0.5;
        let half_h = g.height * unit_phys * 0.5;

        for &(tx, ty) in offsets {
            let lx = (cx_local + ox + tx * sigma_css) * pose.scale;
            let ly = (oy + ty * sigma_css) * pose.scale;
            let px = cx_css + pose.x + lx * cos_r - ly * sin_r;
            let py = cy_css + pose.y + lx * sin_r + ly * cos_r;
            quads.push(QuadInstance {
                center: [px * scale_factor, py * scale_factor],
                half_size: [half_w, half_h],
                uv_rect: [g.u0, g.v0, g.u1, g.v1],
                color: col,
                params: [rot, 0.0, 0.0, 0.0],
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn measured_line(
    line: &Line,
    font_px: f32,
    base_rx: f32,
    spacing: f64,
    letter_offset: f32,
    show_translation: bool,
    sub_px: f32,
    trans_letter_offset: f32,
    main_style: FontStyleKind,
    sub_style: FontStyleKind,
    scale_factor: f32,
    word_colors: &[folia_core::WordColor],
    atlas: &mut GlyphAtlas,
) -> Rc<LineLayout> {
    let mut marks = line_marks(line);
    adjust(&mut marks, line.start, line.end);
    let placed = place_marks(
        &marks,
        font_px,
        base_rx,
        spacing,
        letter_offset,
        main_style,
        scale_factor,
        atlas,
    );

    let translation = if show_translation {
        let text = line.translation.as_deref().unwrap_or_default().trim();
        if text.is_empty() {
            Vec::new()
        } else {
            let t_marks: Vec<Mark> = folia_lyrics::graphemes(text)
                .into_iter()
                .map(|r| Mark {
                    text: text[r].to_owned(),
                    start: line.start,
                    end: line.end,
                })
                .collect();
            place_marks(
                &t_marks,
                sub_px,
                base_rx,
                1.0,
                trans_letter_offset,
                sub_style,
                scale_factor,
                atlas,
            )
        }
    } else {
        Vec::new()
    };

    let ranges = folia_core::word_color_ranges(&line.text, word_colors);
    let colors = folia_lyrics::graphemes(&line.text)
        .into_iter()
        .map(|range| {
            ranges
                .iter()
                .find(|wc| range.start < wc.range.end && wc.range.start < range.end)
                .map(|wc| wc.color)
        })
        .collect();

    Rc::new(LineLayout {
        placed,
        translation,
        colors,
    })
}

/// Upstream `isCJKChar` ranges (`claddagh/timeline.rs`).
pub fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fa5}').contains(&ch)
        || ('\u{3040}'..='\u{30ff}').contains(&ch)
        || ('\u{ac00}'..='\u{d7af}').contains(&ch)
}

/// CJK counts as 1.0, everything else as 0.5 (`getVisualLength`).
pub fn visual_length(text: &str) -> f64 {
    text.chars().map(|ch| if is_cjk(ch) { 1.0 } else { 0.5 }).sum()
}

pub fn even_marks(text: &str, start: f64, end: f64) -> Vec<Mark> {
    let chars: Vec<char> = text.chars().collect();
    let count = chars.len();
    if count == 0 {
        return Vec::new();
    }
    let unit = (end - start).max(0.0) / count as f64;
    chars
        .into_iter()
        .enumerate()
        .map(|(index, ch)| Mark {
            text: ch.to_string(),
            start: start + unit * index as f64,
            end: if index + 1 == count {
                end
            } else {
                start + unit * (index as f64 + 1.0)
            },
        })
        .collect()
}

pub fn line_marks(line: &Line) -> Vec<Mark> {
    let graphemes: Vec<String> = line.text.chars().map(|ch| ch.to_string()).collect();
    if graphemes.is_empty() {
        return Vec::new();
    }
    if line.words.is_empty() {
        return even_marks(&line.text, line.start, line.end);
    }
    let mut timeline = vec![None; graphemes.len()];
    let mut cursor = 0;
    let mut last = line.start;
    for word in &line.words {
        let word_chars: Vec<String> = word.text.chars().map(|ch| ch.to_string()).collect();
        if word_chars.is_empty() {
            continue;
        }
        let matched = find_sequence(&graphemes, &word_chars, cursor);
        let start = if matched >= 0 { matched as usize } else { cursor };
        let end = (start + word_chars.len()).min(graphemes.len());
        for gap in cursor..start {
            timeline[gap] = Some(Mark {
                text: graphemes[gap].clone(),
                start: word.start,
                end: word.start,
            });
        }
        let word_marks = even_marks(&word.text, word.start, word.end);
        for (local, slot) in (start..end).enumerate() {
            let Some(timing) = word_marks.get(local) else {
                continue;
            };
            timeline[slot] = Some(Mark {
                text: graphemes[slot].clone(),
                start: timing.start,
                end: timing.end,
            });
            last = last.max(timing.end);
        }
        cursor = cursor.max(end);
    }
    for (index, slot) in timeline.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(Mark {
                text: graphemes[index].clone(),
                start: last,
                end: last,
            });
        }
    }
    timeline.into_iter().flatten().collect()
}

fn find_sequence(source: &[String], target: &[String], from: usize) -> isize {
    if target.is_empty() {
        return from as isize;
    }
    let last = source.len().saturating_sub(target.len());
    for index in from..=last {
        if source[index..index + target.len()] == *target {
            return index as isize;
        }
    }
    -1
}

/// Gives zero-length gaps at least 60ms, borrowing from neighbors (`adjustCladdaghTimeline`).
pub fn adjust(marks: &mut [Mark], line_start: f64, line_end: f64) {
    let n = marks.len();
    let mut i = 0;
    while i < n {
        if marks[i].start != marks[i].end {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && marks[j].start == marks[j].end {
            j += 1;
        }
        let gap_count = j - i;
        let mut gap_start = if i > 0 { marks[i - 1].end } else { line_start };
        let mut gap_end = if j < n { marks[j].start } else { line_end };
        let min_needed = gap_count as f64 * 0.06;
        let mut duration = gap_end - gap_start;
        if duration < min_needed {
            let deficit = min_needed - duration;
            if i > 0 && j < n {
                let half = deficit / 2.0;
                let prev_steal = half.min((marks[i - 1].end - marks[i - 1].start - 0.04).max(0.0));
                let next_steal =
                    (deficit - prev_steal).min((marks[j].end - marks[j].start - 0.04).max(0.0));
                gap_start -= prev_steal;
                gap_end += next_steal;
                marks[i - 1].end = gap_start;
                marks[j].start = gap_end;
            } else if i > 0 {
                let prev_steal = deficit.min((marks[i - 1].end - marks[i - 1].start - 0.04).max(0.0));
                gap_start -= prev_steal;
                marks[i - 1].end = gap_start;
            } else if j < n {
                let next_steal = deficit.min((marks[j].end - marks[j].start - 0.04).max(0.0));
                gap_end += next_steal;
                marks[j].start = gap_end;
            }
            duration = gap_end - gap_start;
        }
        let unit = if duration > 0.0 {
            duration / gap_count as f64
        } else {
            0.0
        };
        for (k, mark) in marks.iter_mut().enumerate().take(j).skip(i) {
            let at = (k - i) as f64;
            mark.start = gap_start + unit * at;
            mark.end = gap_start + unit * (at + 1.0);
        }
        i = j;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn place_marks(
    marks: &[Mark],
    font_px: f32,
    radius: f32,
    spacing_scale: f64,
    letter_offset: f32,
    style: FontStyleKind,
    scale_factor: f32,
    atlas: &mut GlyphAtlas,
) -> Vec<Placed> {
    if marks.is_empty() {
        return Vec::new();
    }
    let mut offsets = Vec::with_capacity(marks.len() + 1);
    offsets.push(0.0_f32);
    let mut prefix = String::new();
    let mut fallback = 0.0_f32;
    for (index, mark) in marks.iter().enumerate() {
        fallback += fallback_width(&mark.text, font_px);
        prefix.push_str(&mark.text);
        let measured = measure_word_css(atlas, &prefix, font_px, scale_factor, style);
        let natural = if measured > 0.0 { measured } else { fallback };
        let gaps = index as f32;
        let width = natural + gaps * font_px * (LETTER_EM + TRACKING_EM) + gaps * letter_offset;
        let previous = offsets.last().copied().unwrap_or(0.0_f32);
        offsets.push(previous.max(width));
    }
    let scale = spacing_scale.max(0.1);
    let safe_radius = f64::from(radius).max(f64::from(font_px) * 2.0).max(1.0);
    let total = f64::from(*offsets.last().unwrap_or(&0.0)) * scale;
    let span = total / safe_radius;
    let arc = if span > MAX_ARC { MAX_ARC / span } else { 1.0 };
    marks
        .iter()
        .enumerate()
        .map(|(index, mark)| {
            let here = f64::from(offsets[index]) * scale;
            let next = f64::from(*offsets.get(index + 1).unwrap_or(&offsets[index])) * scale;
            let start_angle = ((here + next) / 2.0) / safe_radius;
            Placed {
                text: mark.text.clone(),
                start: mark.start,
                end: mark.end,
                nominal: (start_angle - span / 2.0) * arc,
                arc_scale: arc,
            }
        })
        .collect()
}

fn fallback_width(text: &str, font_px: f32) -> f32 {
    if text.chars().all(char::is_whitespace) {
        font_px * 0.36
    } else if text.chars().all(is_cjk) {
        font_px
    } else {
        font_px * 0.62
    }
}

pub fn fractional_index_at(
    len: usize,
    time: f64,
    render_end: Option<f64>,
    at: impl Fn(usize) -> (f64, f64),
) -> f64 {
    if len == 0 {
        return 0.0;
    }
    let first = at(0);
    if len == 1 {
        let end = render_end.filter(|end| end.is_finite()).unwrap_or(first.1);
        let duration = (end - first.0).max(0.2);
        if time <= first.0 {
            return 0.0;
        }
        return (time - first.0) / duration;
    }
    if time <= first.0 {
        return 0.0;
    }
    let last = len - 1;
    let last_time = at(last);
    if time >= last_time.0 {
        if let Some(end) = render_end.filter(|end| end.is_finite() && *end > last_time.0) {
            let progress = ((time - last_time.0) / (end - last_time.0)).clamp(0.0, 1.0);
            return last as f64 + progress * 2.0;
        }
        let prev = at(last - 1);
        let item_dur = last_time.1 - last_time.0;
        let gap_dur = last_time.0 - prev.0;
        let step = if item_dur > 0.0 {
            item_dur
        } else if gap_dur > 0.0 {
            gap_dur
        } else {
            0.5
        };
        return last as f64 + ((time - last_time.0) / step).min(1.8);
    }
    for i in 0..last {
        let (from, _) = at(i);
        let (to, _) = at(i + 1);
        if time >= from && time < to {
            if to == from {
                return i as f64;
            }
            return i as f64 + (time - from) / (to - from);
        }
    }
    last as f64
}

pub fn sung_offset(placed: &[Placed], time: f64, render_end: Option<f64>) -> f64 {
    if placed.is_empty() {
        return 0.0;
    }
    let index = fractional_index_at(placed.len(), time, render_end, |at| {
        (placed[at].start, placed[at].end)
    });
    let last = placed.len() - 1;
    if index <= last as f64 {
        let at = index.floor() as usize;
        let frac = index - at as f64;
        let left = placed[at].nominal;
        let right = placed[(at + 1).min(last)].nominal;
        return left + (right - left) * frac;
    }
    let step = placed[last].nominal - placed[last.saturating_sub(1)].nominal;
    placed[last].nominal + step * (index - last as f64)
}

pub fn render_end(lines: &[Line], index: usize) -> Option<f64> {
    let line = lines.get(index)?;
    let own = folia_lyrics::RenderHints::of(line).render_end;
    let next = lines.get(index + 1).map(|next| next.start - ENTRY_LEAD);
    Some(own.max(next.unwrap_or(line.end + 10.0)))
}

pub fn playback_progress(placed: &[Placed], time: f64, render_end: Option<f64>) -> f64 {
    if placed.is_empty() {
        return 0.0;
    }
    if placed.len() == 1 {
        let end = render_end.filter(|end| end.is_finite()).unwrap_or(placed[0].end);
        let duration = (end - placed[0].start).max(0.001);
        return ((time - placed[0].start) / duration).clamp(0.0, 1.0);
    }
    let index = fractional_index_at(placed.len(), time, render_end, |at| {
        (placed[at].start, placed[at].end)
    });
    (index / (placed.len() - 1) as f64).clamp(0.0, 1.0)
}

pub fn center_line(lines: &[Line], time: f64) -> Option<usize> {
    lines.iter().rposition(|line| line.start <= time)
}

/// Folds ring spring from start of song (`claddagh/layout.rs:ring_angle`).
pub fn ring_angle(lines: &[Line], time: f64) -> f64 {
    let Some(current) = center_line(lines, time) else {
        return 0.0;
    };
    let mut angle = 0.0;
    for index in 1..=current {
        let target = index as f64 * std::f64::consts::PI;
        let boundary = lines[index].start;
        if lines[index - 1].start >= boundary {
            angle = target;
            continue;
        }
        let until = if index == current {
            time
        } else {
            lines[index + 1].start
        };
        angle = spring(angle, target, until - boundary, SPRING_K, SPRING_C);
    }
    angle
}

pub fn word_shift(
    line_index: usize,
    center: usize,
    own: f64,
    active: f64,
    active_progress: f64,
    ring: f64,
) -> f64 {
    if line_index < center {
        return own;
    }
    let line_diff = (ring - line_index as f64 * std::f64::consts::PI).abs() / std::f64::consts::PI;
    let follow = if line_index > center {
        1.0
    } else {
        line_diff.clamp(0.0, 1.0)
    };
    let orbit =
        std::f64::consts::PI * BACK_ORBIT * (1.0 - (1.0 - active_progress).powf(1.35));
    own + (active * BACK_FOLLOW + orbit) * follow
}

#[derive(Clone, Copy)]
pub struct RingMoment {
    pub line_index: usize,
    pub center: usize,
    pub ring: f64,
    pub word_offset: f64,
    pub rx: f32,
    pub focus_scale: f32,
    pub tilt_deg: f32,
    pub power: f32,
    pub chorus: bool,
    pub length_fade: f32,
    pub length_scale: f32,
    pub upcoming: f32,
    pub font_px: f32,
}

pub fn translation_glyph(
    item: &Placed,
    index: usize,
    moment: &RingMoment,
    font_px: f32,
) -> (GlyphPose, f32) {
    let mut pose = glyph(
        item,
        index,
        &RingMoment {
            focus_scale: moment.focus_scale * 0.35,
            chorus: false,
            font_px,
            ..*moment
        },
    );
    let curve =
        moment.line_index as f64 * std::f64::consts::PI + item.nominal - moment.ring - moment.word_offset;
    let depth = ((curve.cos() + 1.0) * 0.5) as f32;
    let depth_scale = 0.22 + 0.98 * depth.powf(1.5);
    let gap = moment.font_px * 0.62 * (1.0 + moment.focus_scale * 0.5) + font_px * 0.8;
    let tilt = -moment.tilt_deg.to_radians();
    pose.x -= tilt.sin() * gap * depth_scale;
    pose.y += tilt.cos() * gap * depth_scale;
    pose.opacity *= 0.9;
    let line_diff =
        (moment.ring - moment.line_index as f64 * std::f64::consts::PI).abs() / std::f64::consts::PI;
    let focus = (1.0 - line_diff).max(0.0) * (1.0 - (curve.abs() / 0.48).min(1.0)).powf(1.8);
    let blur = 8.0 * (1.0 - depth) * (1.0 - 0.5 * focus as f32);
    (pose, blur)
}

pub fn glyph(item: &Placed, index: usize, moment: &RingMoment) -> GlyphPose {
    let RingMoment {
        line_index,
        center,
        ring,
        word_offset,
        rx,
        focus_scale,
        tilt_deg,
        power,
        chorus,
        length_fade,
        length_scale,
        upcoming,
        font_px,
    } = *moment;
    let line_diff = (ring - line_index as f64 * std::f64::consts::PI).abs() / std::f64::consts::PI;
    let theta = line_index as f64 * std::f64::consts::PI + item.nominal;
    let psi = theta - ring - word_offset;
    let delta = psi * f64::from(rx);
    let curve = if rx > 0.0 { delta / f64::from(rx) } else { 0.0 };
    let local_cos = curve.cos();
    let depth = (local_cos + 1.0) / 2.0;
    let spacing = 0.35 + 0.65 * depth.powf(1.2);
    let raw_x = curve.sin() * f64::from(rx) * spacing;
    let mut raw_y = local_cos * f64::from(rx) * 0.09;
    if chorus {
        let stagger = f64::from(font_px) * (0.06 + f64::from(power) * 0.12);
        raw_y += if index.is_multiple_of(2) { stagger } else { -stagger };
    }
    let tilt = -f64::from(tilt_deg) * std::f64::consts::PI / 180.0;
    let (sin_t, cos_t) = tilt.sin_cos();
    let x = raw_x * cos_t - raw_y * sin_t;
    let y = raw_x * sin_t + raw_y * cos_t;
    let tangent_x = curve.cos() * f64::from(rx);
    let tangent_y = -curve.sin() * f64::from(rx) * 0.09;
    let rot_tx = tangent_x * cos_t - tangent_y * sin_t;
    let rot_ty = tangent_x * sin_t + tangent_y * cos_t;
    let tangent = readable_angle(rot_ty.atan2(rot_tx).to_degrees());
    let active = (1.0 - line_diff).max(0.0);
    let dist = (delta.abs() / (f64::from(rx) * 0.48).max(1.0)).min(1.0);
    let focus = active * (1.0 - dist).powf(1.8);
    let distance_opacity = 0.68 + 0.32 * depth.powf(1.9);
    let mut opacity =
        (0.35 + 0.65 * depth.powf(1.5) * (0.35 + 0.65 * focus)) * distance_opacity;
    opacity *= (2.0 - line_diff).clamp(0.0, 1.0);
    if line_index < center {
        opacity *= (1.0 - line_diff).max(0.0);
    }
    opacity *= f64::from(length_fade);
    if line_index > center {
        opacity *= 0.18 + 0.82 * f64::from(upcoming);
    }
    if line_diff > 0.02 {
        let progress = ((line_diff - 0.3) / 0.6).clamp(0.0, 1.0);
        let threshold = 1.0 - 1.2 * progress;
        if local_cos > threshold {
            opacity *= (1.0 - (local_cos - threshold) / 0.15).clamp(0.0, 1.0);
        }
    }
    let scale = (0.22 + 0.98 * depth.powf(1.5))
        * (1.0 + f64::from(focus_scale) * focus)
        * f64::from(length_scale)
        * item.arc_scale;
    let rotation = (tangent * (0.4 + 0.6 * depth)).clamp(-38.0, 38.0);
    GlyphPose {
        x: x as f32,
        y: y as f32,
        opacity: opacity as f32,
        scale: scale as f32,
        rotation: rotation as f32,
    }
}

fn camera(item: &Placed, moment: &RingMoment) -> (f32, f32) {
    let curve =
        moment.line_index as f64 * std::f64::consts::PI + item.nominal - moment.ring - moment.word_offset;
    let depth = ((curve.cos() + 1.0) * 0.5) as f32;
    let line_diff =
        (moment.ring - moment.line_index as f64 * std::f64::consts::PI).abs() / std::f64::consts::PI;
    let focus =
        (1.0 - line_diff).max(0.0) as f32 * (1.0 - (curve.abs() as f32 / 0.48).min(1.0)).powf(1.8);
    (8.0 * (1.0 - depth) * (1.0 - 0.5 * focus), focus)
}

fn readable_angle(mut degrees: f64) -> f64 {
    while degrees > 90.0 {
        degrees -= 180.0;
    }
    while degrees < -90.0 {
        degrees += 180.0;
    }
    degrees
}

pub fn length_factors(
    lines: &[Line],
    line_index: usize,
    center: usize,
    line_diff: f64,
) -> (f32, f32) {
    if line_index <= center {
        return (1.0, 1.0);
    }
    let current = lines
        .get(center)
        .map(|l| visual_length(&l.text))
        .unwrap_or(0.0);
    if current <= 10.0 {
        return (1.0, 1.0);
    }
    let target = lines
        .get(line_index)
        .map(|l| visual_length(&l.text))
        .unwrap_or(0.0);
    let fade = ((current - 10.0) / 8.0).clamp(0.0, 1.0);
    let target_strength = ((target - 5.0) / 5.0).clamp(0.4, 1.0);
    let combined = fade * target_strength;
    let progress = ((line_diff - 0.4) / 0.5).clamp(0.0, 1.0);
    let opacity = 1.0 - (1.0 - (1.0 - combined)) * progress;
    let scale = 1.0 - (1.0 - (1.0 - combined * 0.25)) * progress;
    (opacity as f32, scale as f32)
}

pub fn entry_progress(line: &Line, time: f64, upcoming: bool) -> f32 {
    if !upcoming {
        return 0.0;
    }
    ((time - (line.start - ENTRY_LEAD)) / ENTRY_LEAD).clamp(0.0, 1.0) as f32
}

fn radius_scale_of(intensity: AnimationIntensity, power: f32) -> f32 {
    let (multiplier, max_scale) = match intensity {
        AnimationIntensity::Calm => (0.08, 1.08),
        AnimationIntensity::Normal => (0.25, 1.25),
        AnimationIntensity::Chaotic => (0.95, 1.95),
    };
    (1.0 + power * multiplier).min(max_scale)
}

fn sung_amount(item: &Placed, time: f64) -> f32 {
    if time >= item.end {
        1.0
    } else if time > item.start {
        let duration = item.end - item.start;
        let progress = if duration > 0.0 {
            (time - item.start) / duration
        } else {
            1.0
        };
        (progress * 15.0).min(1.0) as f32
    } else {
        0.0
    }
}
