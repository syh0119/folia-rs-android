use crate::fonts::{classic::{EM, TextStyle, WordShape}, GlyphAtlas};
use crate::lumiere_upstream::core::{parse_color, Rgb, Theme};
use folia_lyrics::{RenderHints, Reveal as ClassicReveal, Transition};
use unicode_bidi::{bidi_class, BidiClass};
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::quad::QuadInstance;

/// Matches Classic's CSS flex direction: skip digits, punctuation and marks.
fn rtl_line(text: &str) -> bool {
    text.chars().filter(|ch| ch.is_alphabetic() && !ch.is_numeric()).find_map(|ch| match bidi_class(ch) {
        BidiClass::AL | BidiClass::R => Some(true),
        BidiClass::L => Some(false),
        _ => None,
    }).unwrap_or(false)
}

fn components(c: Rgb) -> [f32; 3] {
    [c.r, c.g, c.b].map(|v| f32::from(v) / 255.0)
}

fn inline_center(pen: f32, width: f32, viewport: f32, rtl: bool) -> f32 {
    let center = pen + width * 0.5;
    if rtl { viewport - center } else { center }
}

/// Classic calls Web resolveWordColor (first match), not wordColorRanges (longest match).
fn active_word_color(text: &str, colors: &[(String, String)]) -> Option<[f32; 4]> {
    let token = text.trim();
    if token.is_empty() || colors.is_empty() { return None; }
    let cjk = token.chars().any(|c| matches!(c as u32, 0x4e00..=0x9fa5 | 0x3040..=0x30ff | 0xac00..=0xd7af));
    let normalize = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>();
    let ascii = if cjk { String::new() } else { normalize(token) };
    let (_, color) = colors.iter().find(|(target, _)| {
        let target = target.trim();
        if cjk { target.contains(token) }
        else { !ascii.is_empty() && target.split_whitespace().any(|word| normalize(word) == ascii) }
    })?;
    let css = color.trim();
    let (rgb, alpha) = if css.starts_with('#') && css.is_ascii() && matches!(css.len(), 5 | 9) {
        let i = if css.len() == 5 { 4 } else { 7 };
        let a = u8::from_str_radix(&css[i..], 16).ok()?;
        (parse_color(&css[..i])?, f32::from(if i == 4 { a * 17 } else { a }) / 255.0)
    } else if let Some(channels) = css.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        let mut parts = channels.split(',').skip(3);
        let value = parts.next()?.trim();
        let a: f32 = if let Some(percent) = value.strip_suffix('%') { percent.parse::<f32>().ok()? / 100.0 } else { value.parse().ok()? };
        if !a.is_finite() || parts.next().is_some() { return None; }
        (parse_color(css)?, a.clamp(0.0, 1.0))
    } else { (parse_color(css)?, 1.0) };
    let [r,g,b] = components(rgb);
    Some([r,g,b,alpha])
}

/// Every glyph (including zero-advance marks) keeps the shaper's x/y offsets. Both
/// passes share the very same layout rather than re-shaping at each animation scale.
fn draw_word(quads: &mut Vec<QuadInstance>, atlas: &mut GlyphAtlas, shape: &WordShape,
             center: [f32; 2], px: f32, rotation: f32, color: [f32; 4]) {
    let scale = px / EM;
    let (sr, cr) = rotation.sin_cos();
    for pos in &shape.glyphs {
        let Some(g) = atlas.classic_glyph(pos.cache_key) else { continue };
        if g.width <= 0.0 || g.height <= 0.0 { continue; }
        let x = (pos.x as f32 + g.left + g.width * 0.5 - shape.width * 0.5) * scale;
        let y = (shape.baseline + pos.y as f32 - g.top + g.height * 0.5) * scale;
        quads.push(QuadInstance {
            center: [center[0] + x*cr - y*sr, center[1] + x*sr + y*cr],
            half_size: [g.width*scale*0.5, g.height*scale*0.5],
            uv_rect: [g.u0, g.v0, g.u1, g.v1], color, params: [rotation, 0.0, 0.0, 0.0],
        });
    }
}

pub struct ClassicFrame {
    pub bloom_threshold: f32,
    pub bloom_knee: f32,
    pub bloom_spread: f32,
    pub bloom_strength: f32,
    pub bloom_tint: [f32; 3],
}

// ============================================================================
// 流光 (Classic) — adapted from Techuouo520/Folia-rust
//    `styles/glow.rs` + `styles/classic/layout.rs` + `styles/classic/mod.rs`
//    All geometry runs in CSS logical pixels scaled cleanly to physical pixels.
// ============================================================================
fn classic_spring(from: f64, to: f64, elapsed: f64, stiffness: f64, damping: f64) -> f64 {
    if elapsed <= 0.0 {
        return from;
    }
    let w0 = stiffness.sqrt();
    let zeta = damping / (2.0 * w0);
    let delta = from - to;
    if zeta < 1.0 {
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * w0 * elapsed).exp();
        let cos_t = (wd * elapsed).cos();
        let sin_t = (wd * elapsed).sin();
        to + decay * delta * (cos_t + (zeta * w0 / wd) * sin_t)
    } else {
        let decay = (-w0 * elapsed).exp();
        to + decay * delta * (1.0 + w0 * elapsed)
    }
}

#[derive(Clone, Copy)]
enum ClassicEase {
    Linear,
    Out,
    InOut,
}

fn classic_ease(e: ClassicEase, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    match e {
        ClassicEase::Linear => t,
        ClassicEase::Out => {
            let u = 1.0 - t;
            1.0 - u * u * u
        }
        ClassicEase::InOut => {
            if t < 0.5 {
                4.0 * t * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
            }
        }
    }
}

fn classic_tween(from: f64, to: f64, elapsed: f64, dur: f64, ease: ClassicEase) -> f64 {
    if dur <= 1e-6 {
        return to;
    }
    let k = classic_ease(ease, elapsed / dur);
    from + (to - from) * k
}

fn classic_keyframes(values: &[f64], times: &[f64], elapsed: f64, dur: f64, ease: ClassicEase) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let p = if dur <= 1e-6 { 1.0 } else { (elapsed / dur).clamp(0.0, 1.0) };
    for i in 0..times.len().saturating_sub(1) {
        if p >= times[i] && p <= times[i + 1] {
            let span = (times[i + 1] - times[i]).max(1e-6);
            let k = classic_ease(ease, (p - times[i]) / span);
            return values[i] + (values[i + 1] - values[i]) * k;
        }
    }
    *values.last().unwrap()
}

#[inline]
fn classic_rand64(seed: f64, offset: f64) -> f64 {
    let x = (seed + offset).sin() * 10000.0;
    x - x.floor()
}

#[derive(Clone, Copy)]
enum ClassicJustify {
    Start,
    Center,
    End,
    Around,
    Between,
}

#[allow(clippy::too_many_arguments)]
pub fn build_classic_frame(
    song: &LyricSong,
    t: f32,
    audio_power: f32,
    options: MotionOptions,
    width: f32,
    height: f32,
    atlas: &mut GlyphAtlas,
    quads: &mut Vec<QuadInstance>,
) -> ClassicFrame {
    let theme = Theme::for_options(options);
    let primary = components(theme.primary);
    let accent = components(theme.accent);
    atlas.begin_classic_frame();
    if song.lines.is_empty() {
        return ClassicFrame {
            bloom_threshold: if options.daylight { 1.0 } else { 0.50 },
            bloom_knee: if options.daylight { 0.0 } else { 0.30 },
            bloom_spread: 0.85,
            bloom_strength: 0.72,
            bloom_tint: accent,
        };
    }

    // Official CSS logical pixel coordinate space (matches upstream iced/web `size`)
    let scale_factor = (width.min(height) / 540.0).clamp(1.0, 2.6);
    let lw = (width / scale_factor).max(320.0);
    let lh = (height / scale_factor).max(240.0);
    let t64 = f64::from(t);

    // Official `classic::font_px`: clamp(2.25rem, 6vw, 4.5rem)
    let font_css = (0.06 * lw).clamp(36.0, 72.0) * options.font_scale;
    let line_height_css = font_css * 1.22;
    let padding_css = 32.0f32;
    let max_line_w_css = (lw - padding_css * 2.0).clamp(1.0, 1152.0);
    let left_css = (lw - max_line_w_css) * 0.5;

    // Official `glow::breathing` (period=7.0s, asymmetric 5-keyframe Ease::IN_OUT)
    let chaotic = options.intensity == 2;
    let calm = options.intensity == 0;
    let (distance, period, spread, rot_range) = match options.intensity {
        0 => (10.0, 8.5, 0.0, 0.0),
        2 => (18.0, 5.8, 60.0, 30.0),
        _ => (14.0, 7.0, 20.0, 5.0),
    };
    let b_phase = t64.rem_euclid(period);
    let b_times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let breath_y_css = classic_keyframes(&[0.0, -distance, 0.0, distance * 0.45, 0.0], &b_times, b_phase, period, ClassicEase::InOut);
    let breath_scale = classic_keyframes(&[1.0, 1.01, 1.0, 0.995, 1.0], &b_times, b_phase, period, ClassicEase::InOut);

    // Official `glow::visible_lines`: active line + up to 2 leaving lines
    let source = &song.source.lines;
    let active = folia_lyrics::active_line(source, t64);
    let mut visible: Vec<(usize, f64, f64)> = Vec::new();
    for (li, row) in source.iter().enumerate().rev()
        .filter(|(i,l)| Some(*i) != active && l.start <= t64).take(2) {
            let next = source[li+1..].iter().find(|l| l.start > row.start);
            let end = folia_lyrics::RenderHints::of(row).render_end;
            let exit_at = next.map_or(end, |n| end.min(n.start));
            let (exit_dur, exit_sc, ease) = match RenderHints::of(row).transition {
                Transition::None => (0.12, 1.02, ClassicEase::Out),
                Transition::Fast => (0.16, 1.04, ClassicEase::InOut),
                Transition::Normal => (0.30, 1.10, ClassicEase::Out),
            };
            let el = t64 - exit_at;
            if el >= 0.0 && el < exit_dur {
                let op = classic_tween(1.0, 0.0, el, exit_dur, ease);
                let sc = classic_tween(1.0, exit_sc, el, exit_dur, ease);
                visible.push((li, op, sc));
            }
    }
    if let Some(active) = active {
        let cur = &source[active];
        let el = (t64 - cur.start).max(0.0);
        let (op, sc) = match RenderHints::of(cur).transition {
            Transition::None => (1.0, 1.0),
            Transition::Fast => (classic_tween(0.35, 1.0, el, 0.16, ClassicEase::Out), classic_tween(0.96, 1.0, el, 0.16, ClassicEase::Out)),
            Transition::Normal => (classic_tween(0.0, 1.0, el, 0.30, ClassicEase::Out), classic_spring(0.90, 1.0, el, 500.0, 25.0)),
        };
        visible.push((active, op, sc));
    }


    for (idx, line_opacity, line_scale) in visible {
        if line_opacity <= 0.004 {
            continue;
        }
        let line = &source[idx];
        let seed = line.start;
        let hints = RenderHints::of(line);
        let reveal = hints.reveal;
        let lookahead = hints.word_lookahead();
        let rtl = rtl_line(&line.text);
        let interlude = line.is_interlude();
        let style = TextStyle { rtl, serif: options.serif, bold: options.bold };

        struct WordItem {
            shape: std::sync::Arc<WordShape>,
            accent: [f32; 4],
            start: f64,
            end: f64,
            width_css: f32,
            cfg_x: f64,
            cfg_y: f64,
            cfg_rot: f64,
            cfg_scale: f64,
            passed_rot: f64,
            margin_r_css: f32,
        }

        let display = atlas.classic_display_words(song.revision, idx, line, |word| active_word_color(word, &song.classic_word_colors));
        let raw_segs: Vec<_> = display.iter().filter_map(|(seg, override_color)| {
            let text = seg.text.trim();
            if text.is_empty() { return None; }
            let shape = atlas.classic_word(text, style);
            let width = shape.width * (font_css / EM);
            Some((shape, seg.start, seg.end, width, override_color.unwrap_or([accent[0],accent[1],accent[2],1.])))
        }).collect();
        if raw_segs.is_empty() {
            continue;
        }

        // Official `classic::layout::word_configs` (Normal intensity: spread=20, rotate=5, word_spacing=0.7)
        let word_spacing = 0.7f64;
        let scale_of = |ws: f64| if chaotic { 0.8 + classic_rand64(ws, 4.0) * 0.6 } else { 1.1 + classic_rand64(ws, 4.0) * 0.2 };
        let x_of = |ws: f64| (classic_rand64(ws, 1.0) - 0.5) * spread * 2.0;

        let mut words: Vec<WordItem> = Vec::with_capacity(raw_segs.len());
        for (i, (shape, st, en, w_css, active_color)) in raw_segs.iter().enumerate() {
            let (st, en, w_css) = (*st, *en, *w_css);
            let ws = seed + i as f64;
            let cfg_scale = scale_of(ws);
            let cfg_x = x_of(ws);
            let cfg_y = (classic_rand64(ws, 2.0) - 0.5) * spread * 2.0;
            let cfg_rot = (classic_rand64(ws, 3.0) - 0.5) * rot_range * 2.0;
            let passed_rot = (classic_rand64(ws, 8.0) - 0.5) * 45.0;

            let (next_w, next_sc, next_x) = match raw_segs.get(i + 1) {
                Some((_, _, _, nw, _)) => (f64::from(*nw), scale_of(ws + 1.0) * 1.4, x_of(ws + 1.0)),
                None => (0.0, 1.0, 0.0),
            };
            let overflow = f64::from(w_css) * (cfg_scale * 1.4 - 1.0) * 0.5 + next_w * (next_sc - 1.0) * 0.5;
            let inline_offset = if rtl { next_x - cfg_x } else { cfg_x - next_x };
            let wanted = (overflow + inline_offset + 0.05 * f64::from(font_css)) * word_spacing;
            let minimum = (if chaotic { 0.08 } else { 0.12 }) * f64::from(font_css) * word_spacing;

            words.push(WordItem {
                shape: shape.clone(),
                accent: *active_color,
                start: st,
                end: en,
                width_css: w_css,
                cfg_x: if interlude { 0.0 } else { cfg_x },
                cfg_y: if interlude { (classic_rand64(ws, 2.0) - 0.5) * 15.0 } else { cfg_y },
                cfg_rot: if interlude { 0.0 } else { cfg_rot },
                cfg_scale: if interlude { 1.5 } else { cfg_scale },
                passed_rot: if interlude { 0.0 } else { passed_rot },
                margin_r_css: if interlude { 48.0 } else { wanted.max(minimum) as f32 },
            });
        }

        // Official `classic::layout::justify` (5 modes seeded by line.start)
        const JUSTIFIES: [ClassicJustify; 5] = [
            ClassicJustify::Start,
            ClassicJustify::Center,
            ClassicJustify::End,
            ClassicJustify::Around,
            ClassicJustify::Between,
        ];
        let justify = if calm || interlude { ClassicJustify::Center } else { JUSTIFIES[(seed % 5.0).floor() as usize % 5] };

        // Official `classic::layout::wrap`
        let mut rows: Vec<std::ops::Range<usize>> = Vec::new();
        let mut r_start = 0usize;
        let mut used = 0.0f32;
        for (i, wd) in words.iter().enumerate() {
            let outer = wd.width_css + wd.margin_r_css;
            if i > r_start && used + outer > max_line_w_css {
                rows.push(r_start..i);
                r_start = i;
                used = 0.0;
            }
            used += outer;
        }
        if r_start < words.len() {
            rows.push(r_start..words.len());
        }

        let total_scale = (line_scale * breath_scale) as f32;
        let block_top_css = lh * 0.5 - (rows.len() as f32 * line_height_css) * 0.5;

        for (ri, range) in rows.into_iter().enumerate() {
            let count = range.len() as f32;
            let content: f32 = words[range.clone()].iter().map(|w| w.width_css + w.margin_r_css).sum();
            let free = (max_line_w_css - content).max(0.0);
            let (mut pen_x_css, gap_css) = match justify {
                ClassicJustify::Start => (left_css, 0.0),
                ClassicJustify::Center => (left_css + free * 0.5, 0.0),
                ClassicJustify::End => (left_css + free, 0.0),
                ClassicJustify::Around => (left_css + free / count * 0.5, free / count),
                ClassicJustify::Between if count > 1.0 => (left_css, free / (count - 1.0)),
                ClassicJustify::Between => (left_css, 0.0),
            };
            let row_y_css = block_top_css + (ri as f32 + 0.5) * line_height_css;

            for wd in &words[range] {
                // CSS flex-wrap starts on the inline-start side of each row. Mirroring
                // positions (never words, characters, or timestamps) preserves native bidi inside.
                let at_x_css = inline_center(pen_x_css, wd.width_css, lw, rtl);
                pen_x_css += wd.width_css + wd.margin_r_css + gap_css;

                // Official `glow::word_pose`
                let active_at = wd.start - lookahead;
                let passed_at = hints.word_active_end(wd.start, wd.end);
                if t64 < active_at {
                    continue;
                }
                let wait_x = wd.cfg_x + wd.cfg_y.sin() * 100.0;
                let wait_y = wd.cfg_y + wd.cfg_x.cos() * 50.0;
                let wait_rot = wd.cfg_rot + 20.0;
                let min_dur = match reveal {
                    ClassicReveal::Instant => 0.08,
                    ClassicReveal::Fast => 0.12,
                    ClassicReveal::Normal => 0.10,
                };
                let dur = (passed_at - wd.start).max(min_dur);

                let eval_glow = |el: f64| -> f64 {
                    match reveal {
                        ClassicReveal::Instant => classic_keyframes(&[0.0, 1.0, 0.0], &[0.0, 0.35, 1.0], el, dur.min(0.12), ClassicEase::Out),
                        ClassicReveal::Fast => classic_keyframes(&[0.0, 1.0, 0.0], &[0.0, 0.4, 1.0], el, dur.clamp(0.12, 0.2), ClassicEase::InOut),
                        ClassicReveal::Normal => classic_keyframes(&[0.0, 1.0, 1.0], &[0.0, 0.9, 1.0], el, dur, ClassicEase::InOut),
                    }
                };
                let eval_active = |el: f64| -> (f64, f64, f64, f64, f64, f64, f64) {
                    (
                        classic_tween(0.0, 1.0, el, 0.10, ClassicEase::Out),
                        classic_spring(0.50, wd.cfg_scale * 1.4, el, 200.0, 20.0),
                        classic_spring(wait_x, wd.cfg_x, el, 200.0, 20.0),
                        classic_spring(wait_y, wd.cfg_y, el, 200.0, 20.0),
                        classic_spring(wait_rot, wd.cfg_rot, el, 200.0, 20.0),
                        classic_tween(0.0, 1.0, el, dur, ClassicEase::Linear),
                        eval_glow(el),
                    )
                };

                let (w_op, w_sc, w_x, w_y, w_rot_deg, w_color, w_glow) = if t64 <= passed_at {
                    eval_active(t64 - active_at)
                } else {
                    let (f_op, f_sc, f_x, f_y, f_rot, f_col, f_glow) = eval_active(passed_at - active_at);
                    let el = t64 - passed_at;
                    let col_dur = match reveal {
                        ClassicReveal::Instant => 0.12,
                        ClassicReveal::Fast => 0.24,
                        ClassicReveal::Normal => 0.80,
                    };
                    (
                        classic_tween(f_op, if chaotic { 0.9 } else { 0.82 }, el, 0.50, ClassicEase::Out),
                        classic_tween(f_sc, wd.cfg_scale, el, 0.50, ClassicEase::Out),
                        classic_tween(f_x, wd.cfg_x, el, 0.50, ClassicEase::Out),
                        classic_tween(f_y, wd.cfg_y, el, 0.50, ClassicEase::Out),
                        classic_tween(f_rot, wd.cfg_rot + wd.passed_rot, el, 5.0, ClassicEase::Linear),
                        classic_tween(f_col, 0.0, el, col_dur, ClassicEase::InOut),
                        classic_tween(f_glow, 0.0, el, 0.30, ClassicEase::Out),
                    )
                };

                let alpha = (w_op * line_opacity) as f32;
                if alpha <= 0.003 {
                    continue;
                }

                // Scale around screen center (`glow::scale_around`) and convert CSS -> physical px
                let cx_css = lw * 0.5 + (at_x_css + w_x as f32 - lw * 0.5) * total_scale;
                let cy_css = lh * 0.5 + (row_y_css + w_y as f32 - lh * 0.5) * total_scale + breath_y_css as f32;
                let final_cx = cx_css * scale_factor;
                let final_cy = cy_css * scale_factor;
                let final_rot = (w_rot_deg as f32).to_radians();
                let final_px = font_css * (w_sc as f32) * total_scale * scale_factor;
                let c_mix = w_color as f32;
                let glow_a = (w_glow * w_op * line_opacity * 0.45) as f32;
                let center = [final_cx, final_cy];
                let accent = wd.accent;
                if glow_a > 0.01 {
                    draw_word(quads, atlas, &wd.shape, center, final_px*1.06, final_rot, [accent[0], accent[1], accent[2], glow_a * accent[3]]);
                }
                let [r,g,b] = std::array::from_fn(|i| primary[i] + (accent[i] - primary[i]) * c_mix);
                draw_word(quads, atlas, &wd.shape, center, final_px, final_rot, [r,g,b,alpha * (1.0 + (accent[3]-1.0)*c_mix)]);
            }
        }
    }

    ClassicFrame {
        // A daylight background is already near white. Only HDR highlights
        // may enter the tinted bloom pass, never the page underneath them.
        bloom_threshold: if options.daylight { 1.0 } else { 0.48 },
        bloom_knee: if options.daylight { 0.0 } else { 0.30 },
        bloom_spread: 0.86,
        bloom_strength: 0.72 + audio_power * 0.22,
        bloom_tint: accent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_letter_sets_inline_direction_without_reversing_content() {
        assert!(rtl_line("  123! שלום (AI)"));
        assert!(!rtl_line("…٢٠٢٦ Uy?"));
        assert!(rtl_line("- 2026 ئۇيغۇرچە / AI"));
        assert!(!rtl_line("22 / AI שלום"));
        assert!(!rtl_line("٣٢١ ! 🇨🇦"));
        assert!(!rtl_line("🎵中文 عربي"));
        assert_eq!(inline_center(10., 20., 500., true), 480.);
        assert_eq!(inline_center(40., 30., 500., true), 445.);
        assert_eq!(inline_center(10., 20., 500., false), 20.);
    }

    #[test]
    fn shaped_word_keeps_ltr_digits_inside_rtl_and_combining_marks_attached() {
        let mut atlas = GlyphAtlas::new();
        let ltr = TextStyle { rtl: false, serif: false, bold: true };
        let rtl = TextStyle { rtl: true, ..ltr };
        let sorted_ids = |shape: &WordShape| {
            let mut glyphs: Vec<_> = shape.glyphs.iter().map(|p| (p.x, p.cache_key.glyph_id)).collect();
            glyphs.sort_by_key(|p| p.0);
            glyphs.into_iter().map(|p| p.1).collect::<Vec<_>>()
        };
        let digits = atlas.classic_word("123", ltr);
        assert_eq!(digits.glyphs.len(), 3);
        assert_eq!(sorted_ids(&digits), sorted_ids(&atlas.classic_word("123", rtl)));
        let embedded = sorted_ids(&atlas.classic_word("مرحبا123!", rtl));
        assert!(embedded.windows(3).any(|part| part == sorted_ids(&digits)));
        // A connected Arabic word cannot be assembled from the isolated glyphs of its letters.
        let joined = sorted_ids(&atlas.classic_word("سلام", rtl));
        let isolated: Vec<_> = ["م", "ا", "ل", "س"].iter().flat_map(|c| sorted_ids(&atlas.classic_word(c, rtl))).collect();
        if isolated.iter().all(|id| *id != 0) { assert_ne!(joined, isolated); }
        let a = atlas.classic_word("e\u{301}", ltr);
        let b = atlas.classic_word("é", ltr);
        assert!((a.width-b.width).abs() < EM*0.05, "a combining mark must not reserve another letter cell");
        let family = atlas.classic_word("👩‍👩‍👧‍👦", ltr);
        assert!(!family.glyphs.is_empty() && family.width > 0.0);
        // Cache stores the layout, not stale UVs; it survives a texture reset.
        atlas.clear();
        assert!(std::sync::Arc::ptr_eq(&a, &atlas.classic_word("e\u{301}", ltr)));
    }

    #[test]
    fn rtl_keeps_logical_karaoke_times_and_uses_host_palette() {
        let song = crate::lyrics::build_song_from_lrc(r#"{"lines":[{"t":0,"d":4000,"x":"שלום Z","w":[{"t":0,"d":1500,"x":"שלום"},{"t":2100,"d":1800,"x":"Z"}]}]}"#, 4000).unwrap();
        let mut atlas = GlyphAtlas::new();
        let mut quads = Vec::new();
        let options = MotionOptions { daylight: true, intensity: 0, ..Default::default() };
        let z = atlas.classic_word("Z", TextStyle { rtl: true, bold: options.bold, serif: options.serif });
        let g = atlas.classic_glyph(z.glyphs[0].cache_key).unwrap();
        let uv = [g.u0, g.v0, g.u1, g.v1];
        assert!(g.width > 0.0);
        let first = build_classic_frame(&song, 1.0, 0.0, options, 640., 360., &mut atlas, &mut quads);
        assert!(!quads.is_empty() && !quads.iter().any(|q| q.uv_rect == uv));
        assert!(first.bloom_threshold - first.bloom_knee > 245.0 / 255.0);
        assert_eq!(first.bloom_tint, [234./255., 88./255., 12./255.]);
        quads.clear();
        build_classic_frame(&song, 2.7, 0.0, options, 640., 360., &mut atlas, &mut quads);
        assert!(quads.iter().any(|q| q.uv_rect == uv));
        let dark = build_classic_frame(&song, 1.0, 0., MotionOptions::default(), 640., 360., &mut atlas, &mut Vec::new());
        assert_eq!(dark.bloom_tint, [244./255., 244./255., 245./255.]);
    }

    #[test]
    fn keyword_color_matches_first_web_rule_only_on_that_word() {
        let entries = [("流光".to_string(), "#0f0".into()), ("流".into(), "#f00".into()), ("Blue Moon".into(), "#09f".into())];
        assert_eq!(active_word_color("流", &entries), Some([0.,1.,0.,1.]));
        assert!(active_word_color("流光剑", &entries).is_none());
        assert_eq!(active_word_color("Moon!", &entries), Some([0.,153./255.,1.,1.]));
        assert_eq!(active_word_color("Moon", &[("moon".into(), "rgba(0,255,0,0.5)".into())]), Some([0.,1.,0.,0.5]));
        assert!(active_word_color("Moonlight", &entries).is_none());

        let lines = r#""lines":[{"t":0,"d":4000,"x":"X Z","w":[{"t":0,"d":3000,"x":"X"},{"t":300,"d":3000,"x":"Z"}]}]"#;
        let base = crate::lyrics::build_song_from_lrc(&format!("{{{lines}}}"), 4000).unwrap();
        let custom = crate::lyrics::build_song_from_lrc(&format!(r##"{{{lines},"wordColors":[{{"word":"Z","color":"#00ff00"}}]}}"##), 4000).unwrap();
        let mut atlas = GlyphAtlas::new();
        let style = TextStyle { rtl: false, bold: true, serif: false };
        let z = atlas.classic_word("Z", style);
        let g = atlas.classic_glyph(z.glyphs[0].cache_key).unwrap();
        let z_uv = [g.u0, g.v0, g.u1, g.v1];
        let draw = |song: &LyricSong, atlas: &mut GlyphAtlas| {
            let mut quads = Vec::new();
            build_classic_frame(song, 1.5, 0., MotionOptions::default(), 640., 360., atlas, &mut quads);
            quads
        };
        let before = draw(&base, &mut atlas);
        let after = draw(&custom, &mut atlas);
        assert_eq!(before.len(), after.len());
        let mut changed = 0;
        for (a,b) in before.iter().zip(&after) {
            assert_eq!(a.center, b.center);
            if a.uv_rect == z_uv { assert_ne!(a.color, b.color); changed += 1; }
            else { assert_eq!(a.color, b.color); }
        }
        assert!(changed > 0 && changed < before.len());
    }
}
