//! Cappella text measurement, word/grapheme wrap, per-character timing/fade,
//! and animated bubble size progression (`Y`, `ne`, `H`, `K`, `q`, `ge`).

use std::collections::HashMap;

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricLine;
use crate::quad::QuadInstance;

pub const BUBBLE_TARGET_LEAD: f32 = 0.2; // D

#[derive(Clone, Copy, Debug)]
pub struct BubbleMeasure {
    pub width: f32,
    pub height: f32,
    pub lines: usize,
}

#[derive(Clone, Debug)]
pub struct WrappedLine {
    pub glyphs: Vec<(usize, f32)>, // (char_idx into characters, advance_css)
    pub width: f32,
}

#[derive(Clone, Debug)]
pub struct GraphemeChar {
    pub ch: String,
    pub reveal_time: f32,
    pub bubble_target_time: f32,
    pub fade_ms: f32,
}

#[derive(Clone, Debug)]
pub struct ActiveLineMetrics {
    pub chars: Vec<GraphemeChar>,
    pub sizes: Vec<BubbleMeasure>, // length = chars.len() + 1 (prefix lengths 0..=N)
    pub timestamp_ready_time: f32,
}

#[inline]
pub fn binary_count_le(times: &[f32], t: f32) -> usize {
    let mut lo = 0usize;
    let mut hi = times.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        if times[mid] <= t {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn extract_char_timings(line: &LyricLine) -> Vec<(String, f32, f32)> {
    let mut out = Vec::new();
    for seg in &line.segments {
        if !seg.chars.is_empty() {
            for c in &seg.chars {
                out.push((c.ch.clone(), c.start, c.end));
            }
        } else {
            let cs: Vec<char> = seg.text.chars().collect();
            let n = cs.len().max(1) as f32;
            let dur = (seg.end - seg.start).max(0.06);
            for (i, ch) in cs.into_iter().enumerate() {
                let s = seg.start + dur * (i as f32 / n);
                let e = if i + 1 == n as usize {
                    seg.end
                } else {
                    seg.start + dur * ((i + 1) as f32 / n)
                };
                out.push((ch.to_string(), s, e));
            }
        }
    }
    if out.is_empty() && !line.full_text.is_empty() {
        let cs: Vec<char> = line.full_text.chars().collect();
        let n = cs.len().max(1) as f32;
        let dur = (line.end - line.start).max(0.1);
        for (i, ch) in cs.into_iter().enumerate() {
            let s = line.start + dur * (i as f32 / n);
            let e = line.start + dur * ((i + 1) as f32 / n);
            out.push((ch.to_string(), s, e));
        }
    }
    out
}

#[inline]
fn is_break_boundary(ch: &str) -> bool {
    let Some(c) = ch.chars().next() else {
        return true;
    };
    c.is_whitespace() || c.is_ascii_punctuation() || !c.is_ascii_alphanumeric()
}

/// Wrap glyphs according to CSS `white-space: pre-wrap; overflow-wrap: anywhere` matching `_()`.
pub fn wrap_glyph_lines(
    chars: &[&str],
    atlas: &mut GlyphAtlas,
    font_css: f32,
    scale_factor: f32,
    style: FontStyleKind,
    max_text_width: f32,
) -> Vec<WrappedLine> {
    if chars.is_empty() {
        return vec![WrappedLine {
            glyphs: Vec::new(),
            width: font_css,
        }];
    }
    let phys = (font_css * scale_factor).max(8.0);
    let mut advs = Vec::with_capacity(chars.len());
    for ch in chars {
        if *ch == " " || *ch == "\t" {
            let g = atlas.get_or_rasterize(" ", phys, style);
            advs.push(g.advance * (font_css / g.bucket_px));
        } else if *ch == "\n" {
            advs.push(0.0);
        } else {
            let g = atlas.get_or_rasterize(ch, phys, style);
            advs.push(g.advance * (font_css / g.bucket_px));
        }
    }

    let limit = max_text_width.max(1.0);
    let mut lines: Vec<WrappedLine> = Vec::new();
    let mut cur: Vec<(usize, f32)> = Vec::new();
    let mut cur_w = 0.0_f32;

    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == "\n" {
            lines.push(WrappedLine {
                glyphs: std::mem::take(&mut cur),
                width: cur_w,
            });
            cur_w = 0.0;
            i += 1;
            continue;
        }
        // Check whole Latin/word token wrapping first before anywhere-breaking
        if !is_break_boundary(ch) && ch.is_ascii() {
            let start = i;
            let mut token_w = 0.0_f32;
            while i < chars.len() && !is_break_boundary(chars[i]) && chars[i].is_ascii() {
                token_w += advs[i];
                i += 1;
            }
            if !cur.is_empty() && cur_w + token_w > limit && token_w <= limit {
                lines.push(WrappedLine {
                    glyphs: std::mem::take(&mut cur),
                    width: cur_w,
                });
                cur_w = 0.0;
            }
            for k in start..i {
                let aw = advs[k];
                if !cur.is_empty() && cur_w + aw > limit {
                    lines.push(WrappedLine {
                        glyphs: std::mem::take(&mut cur),
                        width: cur_w,
                    });
                    cur_w = 0.0;
                }
                cur.push((k, aw));
                cur_w += aw;
            }
            continue;
        }

        let aw = advs[i];
        if !cur.is_empty() && cur_w + aw > limit && !ch.trim().is_empty() {
            lines.push(WrappedLine {
                glyphs: std::mem::take(&mut cur),
                width: cur_w,
            });
            cur_w = 0.0;
        }
        if !(cur.is_empty() && ch.trim().is_empty() && !lines.is_empty()) {
            cur.push((i, aw));
            cur_w += aw;
        }
        i += 1;
    }

    if !cur.is_empty() || lines.is_empty() {
        lines.push(WrappedLine {
            glyphs: cur,
            width: cur_w,
        });
    }
    lines
}

/// Upstream `Y(...)`: measure bubble total `(width, height, lines)` in CSS px.
pub fn measure_bubble_text(
    text: &str,
    atlas: &mut GlyphAtlas,
    font_css: f32,
    line_height_css: f32,
    max_text_width: f32,
    padding_x: f32,
    padding_y: f32,
    scale_factor: f32,
    style: FontStyleKind,
) -> BubbleMeasure {
    let chars_owned: Vec<String> = if text.is_empty() {
        vec![" ".to_string()]
    } else {
        text.chars().map(|c| c.to_string()).collect()
    };
    let refs: Vec<&str> = chars_owned.iter().map(|s| s.as_str()).collect();
    let wrapped = wrap_glyph_lines(&refs, atlas, font_css, scale_factor, style, max_text_width);
    let max_line_w = wrapped
        .iter()
        .map(|l| l.width)
        .fold(font_css, f32::max);
    let line_cnt = wrapped.len().max(1);
    let total_h = line_cnt as f32 * line_height_css;
    BubbleMeasure {
        width: (max_line_w.min(max_text_width) + padding_x * 2.0 + 2.0).ceil(),
        height: (total_h + padding_y * 2.0 + 2.0).ceil(),
        lines: line_cnt,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MetricsCacheKey {
    pub line_index: usize,
    pub start_bits: u32,
    pub end_bits: u32,
    pub font_bits: u32,
    pub max_w_bits: u32,
    pub pad_x_bits: u32,
    pub pad_y_bits: u32,
}

#[derive(Default)]
pub struct LineMetricsCache {
    map: HashMap<MetricsCacheKey, ActiveLineMetrics>,
    order: Vec<MetricsCacheKey>,
}

impl LineMetricsCache {
    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_or_build(
        &mut self,
        line_index: usize,
        line: &LyricLine,
        atlas: &mut GlyphAtlas,
        font_css: f32,
        line_height_css: f32,
        max_text_width: f32,
        padding_x: f32,
        padding_y: f32,
        scale_factor: f32,
        style: FontStyleKind,
    ) -> &ActiveLineMetrics {
        let key = MetricsCacheKey {
            line_index,
            start_bits: line.start.to_bits(),
            end_bits: line.end.to_bits(),
            font_bits: font_css.to_bits(),
            max_w_bits: max_text_width.to_bits(),
            pad_x_bits: padding_x.to_bits(),
            pad_y_bits: padding_y.to_bits(),
        };
        if !self.map.contains_key(&key) {
            let raw = extract_char_timings(line);
            let mut chars = Vec::with_capacity(raw.len());
            let mut ready = line.start;
            for (ch, s, e) in raw {
                let fade_ms = ((e - s) * 1000.0).max(40.0);
                if s.is_finite() {
                    ready = ready.max(s + fade_ms / 1000.0);
                }
                chars.push(GraphemeChar {
                    ch,
                    reveal_time: s,
                    bubble_target_time: s - BUBBLE_TARGET_LEAD,
                    fade_ms,
                });
            }
            if chars.is_empty() {
                ready = line.end;
            }
            let timestamp_ready_time = ready.max(line.start);

            let mut sizes = Vec::with_capacity(chars.len() + 1);
            let mut acc = String::new();
            sizes.push(measure_bubble_text(
                "",
                atlas,
                font_css,
                line_height_css,
                max_text_width,
                padding_x,
                padding_y,
                scale_factor,
                style,
            ));
            for c in &chars {
                acc.push_str(&c.ch);
                sizes.push(measure_bubble_text(
                    &acc,
                    atlas,
                    font_css,
                    line_height_css,
                    max_text_width,
                    padding_x,
                    padding_y,
                    scale_factor,
                    style,
                ));
            }
            if self.order.len() >= 32 {
                let oldest = self.order.remove(0);
                self.map.remove(&oldest);
            }
            self.order.push(key.clone());
            self.map.insert(
                key.clone(),
                ActiveLineMetrics {
                    chars,
                    sizes,
                    timestamp_ready_time,
                },
            );
        }
        self.map.get(&key).unwrap()
    }
}

/// Emit crisp glyphs inside a bubble in top-left CSS coords `(bx, by)`, clipping to `visible_chars`
/// and fading each newly revealed grapheme by `(t - reveal_time) / (fade_ms / 1000)`.
#[allow(clippy::too_many_arguments)]
pub fn emit_bubble_text_quads(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    char_fades: Option<&[(f32, f32)]>, // (reveal_time, fade_ms)
    visible_limit: Option<usize>,
    bx: f32,
    by: f32,
    pad_x: f32,
    pad_y: f32,
    font_css: f32,
    line_height_css: f32,
    max_text_width: f32,
    scale_factor: f32,
    style: FontStyleKind,
    color_rgba: [f32; 4],
    t: f32,
) {
    if color_rgba[3] <= 0.002 || text.is_empty() {
        return;
    }
    let chars_owned: Vec<String> = text.chars().map(|c| c.to_string()).collect();
    let refs: Vec<&str> = chars_owned.iter().map(|s| s.as_str()).collect();
    let wrapped = wrap_glyph_lines(&refs, atlas, font_css, scale_factor, style, max_text_width);
    let eff_phys = (font_css * scale_factor).clamp(8.0, 240.0);
    let max_chars = visible_limit.unwrap_or(chars_owned.len());

    let baseline_off = (line_height_css - font_css) * 0.5 + font_css * 0.80;
    for (row_idx, wline) in wrapped.iter().enumerate() {
        let baseline_y_css = by + pad_y + row_idx as f32 * line_height_css + baseline_off;
        let mut cursor_x = bx + pad_x;
        for &(ch_idx, adv_css) in &wline.glyphs {
            if ch_idx >= max_chars {
                break;
            }
            let ch = refs[ch_idx];
            if !ch.trim().is_empty() {
                let mut fade_a = 1.0_f32;
                if let Some(fades) = char_fades {
                    if let Some(&(rev_t, fade_ms)) = fades.get(ch_idx) {
                        let dur = (fade_ms / 1000.0).max(0.04);
                        fade_a = ((t - rev_t) / dur).clamp(0.0, 1.0);
                    }
                }
                let alpha = color_rgba[3] * fade_a;
                if alpha > 0.002 {
                    let g = atlas.get_or_rasterize(ch, eff_phys, style);
                    if g.width > 0.5 && g.height > 0.5 {
                        let unit = font_css / g.bucket_px;
                        let cx_css = cursor_x + (g.left + g.width * 0.5) * unit;
                        let cy_css = baseline_y_css - (g.top - g.height * 0.5) * unit;
                        quads.push(QuadInstance {
                            center: [cx_css * scale_factor, cy_css * scale_factor],
                            half_size: [
                                g.width * unit * 0.5 * scale_factor,
                                g.height * unit * 0.5 * scale_factor,
                            ],
                            uv_rect: [g.u0, g.v0, g.u1, g.v1],
                            color: [
                                color_rgba[0] * alpha,
                                color_rgba[1] * alpha,
                                color_rgba[2] * alpha,
                                alpha,
                            ],
                            params: [0.0, 0.0, 0.0, 0.0],
                        });
                    }
                }
            }
            cursor_x += adv_css;
        }
    }
}

/// Emit right/left-aligned 11px tabular timestamp (`ce`) next to a bubble.
#[allow(clippy::too_many_arguments)]
pub fn emit_timestamp_quads(
    quads: &mut Vec<QuadInstance>,
    atlas: &mut GlyphAtlas,
    text: &str,
    anchor_x_css: f32,
    bottom_y_css: f32,
    is_right: bool,
    scale_factor: f32,
    style: FontStyleKind,
    color_rgba: [f32; 4],
) {
    if color_rgba[3] <= 0.002 || text.is_empty() {
        return;
    }
    let font_css = 11.0_f32;
    let phys = (font_css * scale_factor).max(8.0);
    let mut glyphs = Vec::with_capacity(text.len());
    let mut total_w = 0.0_f32;
    for ch in text.chars() {
        let mut b = [0u8; 4];
        let s = ch.encode_utf8(&mut b);
        let g = atlas.get_or_rasterize(s, phys, style);
        let adv = g.advance * (font_css / g.bucket_px);
        glyphs.push((g, adv));
        total_w += adv;
    }
    // If is_right, timestamp sits to the LEFT of the bubble (`right: calc(100% + 8px)`), right-aligned ending at anchor_x_css.
    // If !is_right, timestamp sits to the RIGHT of the bubble (`left: calc(100% + 8px)`), left-aligned starting at anchor_x_css.
    let mut cx = if is_right { anchor_x_css - total_w } else { anchor_x_css };
    let baseline_y = bottom_y_css - 2.0;
    let a = color_rgba[3];
    for (g, adv) in glyphs {
        if g.width > 0.5 && g.height > 0.5 {
            let unit = font_css / g.bucket_px;
            let gx = cx + (g.left + g.width * 0.5) * unit;
            let gy = baseline_y - (g.top - g.height * 0.5) * unit;
            quads.push(QuadInstance {
                center: [gx * scale_factor, gy * scale_factor],
                half_size: [
                    g.width * unit * 0.5 * scale_factor,
                    g.height * unit * 0.5 * scale_factor,
                ],
                uv_rect: [g.u0, g.v0, g.u1, g.v1],
                color: [
                    color_rgba[0] * a,
                    color_rgba[1] * a,
                    color_rgba[2] * a,
                    a,
                ],
                params: [0.0, 0.0, 0.0, 0.0],
            });
        }
        cx += adv;
    }
}
