//! Metaphor 6-composition typography (`Nn`), note splitting (`nn`),
//! and dual-channel tight/wide Gaussian-like 3-pass box-blurred glyph atlas (`gn`/`_n`).

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use cosmic_text::{Attrs, Buffer, Metrics, Shaping, SwashContent, Weight};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricLine;
use crate::metaphor_upstream::diagrams::DiagramNote;
use crate::metaphor_upstream::hash::SeedRng;
use crate::metaphor_upstream::palette::MetaphorPalette;
use crate::metaphor_upstream::program::{Bounds2D, Composition, GlyphCameraTarget, WordTimingBox};

pub const ATLAS_CELL_PX: usize = 128; // q
const ATLAS_COLS: usize = 8; // pn
const BASE_FONT_PX: f32 = 72.0;
const BASELINE_Y: f32 = 89.92;
const BLUR_TIGHT_R: usize = 1; // an
const BLUR_WIDE_R: usize = 6; // on
const WIDE_GAIN: f32 = 1.5; // sn
const CJK_WIDE_SCALE: f32 = 0.6; // ln
pub const CELL_WORLD_SCALE: f32 = 128.0 / 72.0; // rn
const LINE_HEIGHT_RATIO: f32 = 1.14; // yn
const MAX_JUSTIFY_SCALE: f32 = 2.6; // On
const COL_MAX_ROWS: usize = 6; // An
const COL_Y_STEP: f32 = 1.08; // jn
const COL_X_STEP: f32 = 1.3; // Mn
pub const NOTE_T1_SENTINEL: f32 = -100_000.0; // qn

#[derive(Clone, Debug)]
pub struct CharTiming {
    pub ch: String,
    pub t0: f32,
    pub t1: f32,
}

#[derive(Clone, Debug)]
pub struct MetaphorToken {
    pub text: String,
    pub chars: Vec<CharTiming>,
    pub word_like: bool,
    pub space: bool,
}

#[derive(Clone, Debug)]
pub struct PlacedGlyph {
    pub key: String, // char for lyrics, " " + char for diagram notes
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub rot: f32,
    pub t0: f32,
    pub t1: f32,
    pub accent: bool,
    pub tint: Option<[f32; 3]>,
    pub seed: f32,
}

#[derive(Clone, Debug)]
pub struct MetaphorLayout {
    pub composition: Composition,
    pub glyphs: Vec<PlacedGlyph>,
    pub words: Vec<WordTimingBox>,
    pub camera_glyphs: Vec<GlyphCameraTarget>,
    pub bounds: Bounds2D,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct GlyphVertex {
    pub base_x: f32,
    pub base_y: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub uv_x: f32,
    pub uv_y: f32,
    pub t0: f32,
    pub t1: f32,
    pub seed: f32,
    pub accent: f32,
    pub size: f32,
    pub quad_x: f32,
    pub quad_y: f32,
    pub tint_r: f32,
    pub tint_g: f32,
    pub tint_b: f32,
}

#[inline]
fn is_cjk_char_box(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        (0x2E80..=0x2FDF).contains(&u)
            || (0x3040..=0x30FF).contains(&u)
            || (0x3400..=0x4DBF).contains(&u)
            || (0x4E00..=0x9FFF).contains(&u)
            || (0xAC00..=0xD7AF).contains(&u)
            || (0xF900..=0xFAFF).contains(&u)
    })
}

#[inline]
fn is_word_like_tok(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric())
}

/// Convert host `LyricLine` into Metaphor word/grapheme tokens (`bn`).
pub fn tokenize_lyric_line(line: &LyricLine) -> Vec<MetaphorToken> {
    let mut out = Vec::with_capacity(line.segments.len());
    for seg in &line.segments {
        let chars: Vec<CharTiming> = if !seg.chars.is_empty() {
            seg.chars
                .iter()
                .map(|c| CharTiming {
                    ch: c.ch.clone(),
                    t0: c.start,
                    t1: c.end,
                })
                .collect()
        } else {
            let cs: Vec<char> = seg.text.chars().collect();
            let n = cs.len().max(1) as f32;
            let dur = (seg.end - seg.start).max(0.05);
            cs.into_iter()
                .enumerate()
                .map(|(i, c)| CharTiming {
                    ch: c.to_string(),
                    t0: seg.start + dur * (i as f32 / n),
                    t1: seg.start + dur * ((i + 1) as f32 / n),
                })
                .collect()
        };
        if !chars.is_empty() {
            out.push(MetaphorToken {
                text: seg.text.clone(),
                chars,
                word_like: seg.is_word_like || is_word_like_tok(&seg.text),
                space: seg.text.chars().all(|c| c.is_whitespace()),
            });
        }
    }
    out
}

/// Convert plain title/interlude text into tokens (`xn`).
pub fn tokenize_plain_text(text: &str, t: f32) -> Vec<MetaphorToken> {
    let mut tokens: Vec<MetaphorToken> = Vec::new();
    let mut cur = String::new();
    let mut cur_space = None;
    for ch in text.chars() {
        let is_sp = ch.is_whitespace();
        let is_cjk = is_cjk_char_box(&ch.to_string());
        if cur_space == Some(is_sp) && !is_sp && !is_cjk {
            cur.push(ch);
            continue;
        }
        if !cur.is_empty() {
            let chars = cur
                .chars()
                .map(|c| CharTiming {
                    ch: c.to_string(),
                    t0: t,
                    t1: t,
                })
                .collect();
            tokens.push(MetaphorToken {
                word_like: is_word_like_tok(&cur),
                space: cur_space.unwrap_or(false),
                text: std::mem::take(&mut cur),
                chars,
            });
        }
        cur.push(ch);
        cur_space = Some(is_sp);
        if is_cjk && !is_sp {
            let chars = cur
                .chars()
                .map(|c| CharTiming {
                    ch: c.to_string(),
                    t0: t,
                    t1: t,
                })
                .collect();
            tokens.push(MetaphorToken {
                word_like: true,
                space: false,
                text: std::mem::take(&mut cur),
                chars,
            });
            cur_space = None;
        }
    }
    if !cur.is_empty() {
        let chars = cur
            .chars()
            .map(|c| CharTiming {
                ch: c.to_string(),
                t0: t,
                t1: t,
            })
            .collect();
        tokens.push(MetaphorToken {
            word_like: is_word_like_tok(&cur),
            space: cur_space.unwrap_or(false),
            text: cur,
            chars,
        });
    }
    tokens
}

/// 1D sliding box filter matching `mn(src, dst, r, stride, row_stride)`.
fn box_blur_1d(src: &[f32], dst: &mut [f32], r: usize, stride: usize, row_stride: usize) {
    let denom = (r * 2 + 1) as f32;
    for o in 0..ATLAS_CELL_PX {
        let s = o * row_stride;
        let mut sum = 0.0_f32;
        for t in 0..=r {
            sum += src[s + t * stride];
        }
        for i in 0..ATLAS_CELL_PX {
            dst[s + i * stride] = sum / denom;
            let add_idx = i + r + 1;
            if add_idx < ATLAS_CELL_PX {
                sum += src[s + add_idx * stride];
            }
            if i >= r {
                sum -= src[s + (i - r) * stride];
            }
        }
    }
}

/// 3-pass separable box blur approximating Gaussian (`hn`).
fn blur_cell_3x(buf: &mut [f32], scratch: &mut [f32], r: usize) {
    for _ in 0..3 {
        box_blur_1d(buf, scratch, r, 1, ATLAS_CELL_PX);
        box_blur_1d(scratch, buf, r, ATLAS_CELL_PX, 1);
    }
}

/// Dual-channel glyph cell cache + measurement matching `gn`.
pub struct MetaphorGlyphCache {
    advances: HashMap<String, f32>,
    cells: HashMap<String, Vec<u8>>, // 128*128*2 (tight R, wide G)
}

impl MetaphorGlyphCache {
    pub fn new() -> Self {
        Self {
            advances: HashMap::with_capacity(512),
            cells: HashMap::with_capacity(512),
        }
    }

    pub fn clear(&mut self) {
        self.advances.clear();
        self.cells.clear();
    }

    pub fn measure_glyph(&mut self, atlas: &mut GlyphAtlas, ch: &str, is_note: bool) -> f32 {
        let cache_key = if is_note {
            format!(" {ch}")
        } else {
            ch.to_string()
        };
        if let Some(&adv) = self.advances.get(&cache_key) {
            return adv;
        }
        let fam_owned = match atlas.family_for(ch, is_note) {
            cosmic_text::Family::Name(s) => Some(s.to_string()),
            _ => None,
        };
        let fam = match fam_owned.as_deref() {
            Some(s) => cosmic_text::Family::Name(s),
            None if is_note => cosmic_text::Family::Serif,
            None => cosmic_text::Family::SansSerif,
        };
        let metrics = Metrics::new(BASE_FONT_PX, BASE_FONT_PX * 1.25);
        let mut buf = Buffer::new(&mut atlas.font_system, metrics);
        buf.set_size(
            &mut atlas.font_system,
            Some(BASE_FONT_PX * 4.0),
            Some(BASE_FONT_PX * 2.0),
        );
        let weight = if is_note {
            Weight::NORMAL
        } else if is_cjk_char_box(ch) {
            Weight::NORMAL
        } else {
            Weight::BOLD
        };
        let attrs = Attrs::new().family(fam).weight(weight);
        buf.set_text(&mut atlas.font_system, ch, &attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut atlas.font_system, false);

        let mut adv_px = 0.0_f32;
        if let Some(run) = buf.layout_runs().next() {
            for g in run.glyphs {
                adv_px += g.w;
            }
        }
        let adv = (adv_px / BASE_FONT_PX).max(0.2);
        if self.advances.len() >= 800 {
            self.advances.clear();
        }
        self.advances.insert(cache_key, adv);
        adv
    }

    pub fn get_cell(&mut self, atlas: &mut GlyphAtlas, key: &str) -> &[u8] {
        if self.cells.contains_key(key) {
            return self.cells.get(key).unwrap();
        }
        let is_note = key.starts_with(' ');
        let text = if is_note { &key[1..] } else { key };
        let is_cjk = !is_note && is_cjk_char_box(text);
        let wide_gain = if is_cjk {
            WIDE_GAIN * CJK_WIDE_SCALE
        } else {
            WIDE_GAIN
        };

        let mut tight = vec![0.0_f32; ATLAS_CELL_PX * ATLAS_CELL_PX];
        let mut wide = vec![0.0_f32; ATLAS_CELL_PX * ATLAS_CELL_PX];
        let mut scratch = vec![0.0_f32; ATLAS_CELL_PX * ATLAS_CELL_PX];

        let fam_owned = match atlas.family_for(text, is_note) {
            cosmic_text::Family::Name(s) => Some(s.to_string()),
            _ => None,
        };
        let fam = match fam_owned.as_deref() {
            Some(s) => cosmic_text::Family::Name(s),
            None if is_note => cosmic_text::Family::Serif,
            None => cosmic_text::Family::SansSerif,
        };
        let metrics = Metrics::new(BASE_FONT_PX, BASE_FONT_PX * 1.25);
        let mut buf = Buffer::new(&mut atlas.font_system, metrics);
        buf.set_size(
            &mut atlas.font_system,
            Some(ATLAS_CELL_PX as f32 * 2.0),
            Some(ATLAS_CELL_PX as f32 * 2.0),
        );
        let weight = if is_note || is_cjk {
            Weight::NORMAL
        } else {
            Weight::BOLD
        };
        let attrs = Attrs::new().family(fam).weight(weight);
        buf.set_text(&mut atlas.font_system, text, &attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut atlas.font_system, false);

        if let Some(run) = buf.layout_runs().next() {
            let line_w: f32 = run.glyphs.iter().map(|g| g.w).sum();
            let start_x = (ATLAS_CELL_PX as f32 - line_w) * 0.5;
            for g in run.glyphs {
                let phys = g.physical((start_x, BASELINE_Y), 1.0);
                if let Some(img) = atlas.swash_cache.get_image_uncached(&mut atlas.font_system, phys.cache_key) {
                    let gw = img.placement.width as i32;
                    let gh = img.placement.height as i32;
                    let gx = phys.x + img.placement.left;
                    let gy = phys.y - img.placement.top;
                    for row in 0..gh {
                        let dy = gy + row;
                        if dy < 0 || dy >= ATLAS_CELL_PX as i32 {
                            continue;
                        }
                        for col in 0..gw {
                            let dx = gx + col;
                            if dx < 0 || dx >= ATLAS_CELL_PX as i32 {
                                continue;
                            }
                            let a_val = match img.content {
                                SwashContent::Mask => {
                                    img.data[(row * gw + col) as usize] as f32 / 255.0
                                }
                                SwashContent::Color => {
                                    img.data[((row * gw + col) * 4 + 3) as usize] as f32 / 255.0
                                }
                                SwashContent::SubpixelMask => {
                                    let si = ((row * gw + col) * 4) as usize;
                                    (img.data[si] as f32
                                        + img.data[si + 1] as f32
                                        + img.data[si + 2] as f32)
                                        / (3.0 * 255.0)
                                }
                            };
                            let dst_idx = dy as usize * ATLAS_CELL_PX + dx as usize;
                            tight[dst_idx] = tight[dst_idx].max(a_val);
                            wide[dst_idx] = tight[dst_idx];
                        }
                    }
                }
            }
        }

        blur_cell_3x(&mut tight, &mut scratch, BLUR_TIGHT_R);
        blur_cell_3x(&mut wide, &mut scratch, BLUR_WIDE_R);

        let mut packed = vec![0u8; ATLAS_CELL_PX * ATLAS_CELL_PX * 2];
        for i in 0..tight.len() {
            packed[i * 2] = (tight[i].clamp(0.0, 1.0) * 255.0).round() as u8;
            packed[i * 2 + 1] = ((wide[i] * wide_gain).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        if self.cells.len() >= 400 {
            self.cells.clear();
        }
        self.cells.insert(key.to_string(), packed);
        self.cells.get(key).unwrap()
    }
}

pub struct BuiltAtlas {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub rects: HashMap<String, [f32; 4]>,
}

/// Upstream `_n(cache, keys)`.
pub fn build_cue_atlas(
    cache: &mut MetaphorGlyphCache,
    atlas: &mut GlyphAtlas,
    keys: &[String],
) -> BuiltAtlas {
    let mut uniq = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for k in keys {
        if seen.insert(k.clone()) {
            uniq.push(k.clone());
        }
    }
    let cols = uniq.len().min(ATLAS_COLS).max(1);
    let rows = uniq.len().div_ceil(cols).max(1);
    let width = cols * ATLAS_CELL_PX;
    let height = rows * ATLAS_CELL_PX;
    let mut rgba = vec![0u8; width * height * 4];
    let mut rects = HashMap::with_capacity(uniq.len());

    for (idx, key) in uniq.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cell = cache.get_cell(atlas, key);
        for y in 0..ATLAS_CELL_PX {
            let mut dst = ((row * ATLAS_CELL_PX + y) * width + col * ATLAS_CELL_PX) * 4;
            let mut src = y * ATLAS_CELL_PX * 2;
            for _ in 0..ATLAS_CELL_PX {
                rgba[dst] = cell[src];
                rgba[dst + 1] = cell[src + 1];
                rgba[dst + 3] = 255;
                dst += 4;
                src += 2;
            }
        }
        rects.insert(
            key.clone(),
            [
                col as f32 / cols as f32,
                row as f32 / rows as f32,
                (col + 1) as f32 / cols as f32,
                (row + 1) as f32 / rows as f32,
            ],
        );
    }

    BuiltAtlas {
        rgba,
        width: width as u32,
        height: height as u32,
        rects,
    }
}

/// Upstream `Y(tokens, widths, max_w)`.
fn wrap_lines(tokens: &[MetaphorToken], widths: &[f32], max_w: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut acc = 0.0_f32;
    for (idx, tok) in tokens.iter().enumerate() {
        if cur.is_empty() && tok.space {
            continue;
        }
        if !cur.is_empty() && !tok.space && acc + widths[idx] > max_w {
            rows.push(std::mem::take(&mut cur));
            acc = 0.0;
        }
        cur.push(idx);
        acc += widths[idx];
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows.into_iter()
        .map(|mut r| {
            while let Some(&last) = r.last() {
                if tokens[last].space {
                    r.pop();
                } else {
                    break;
                }
            }
            r
        })
        .filter(|r| !r.is_empty())
        .collect()
}

struct WordSlot {
    index: usize,
    x: f32,
    y: f32,
    size: f32,
    rot: f32,
    width: f32,
}

fn line_scaled_width(row: &[usize], widths: &[f32], scales: &[f32]) -> f32 {
    row.iter().map(|&idx| widths[idx] * scales[idx]).sum()
}

fn place_rows(
    rows: &[Vec<usize>],
    widths: &[f32],
    scales: &[f32],
    x_fn: &dyn Fn(f32, usize) -> f32,
    rot_fn: &dyn Fn(usize) -> f32,
) -> Vec<WordSlot> {
    let mut out = Vec::new();
    let mut y = 0.0_f32;
    for (row_idx, row) in rows.iter().enumerate() {
        let lh = row
            .iter()
            .map(|&idx| scales[idx])
            .fold(0.0_f32, f32::max)
            * LINE_HEIGHT_RATIO;
        let row_w = line_scaled_width(row, widths, scales);
        let mut x = x_fn(row_w, row_idx);
        for &idx in row {
            let w = widths[idx] * scales[idx];
            out.push(WordSlot {
                index: idx,
                x,
                y: y - lh * 0.5,
                size: scales[idx],
                rot: rot_fn(idx),
                width: w,
            });
            x += w;
        }
        y -= lh;
    }
    out
}

/// Build layout matching upstream `Nn`.
pub fn build_typography_layout(
    tokens: &[MetaphorToken],
    composition: Composition,
    cache: &mut MetaphorGlyphCache,
    atlas: &mut GlyphAtlas,
    rng: &mut SeedRng,
    tints: &[Option<[f32; 3]>],
) -> MetaphorLayout {
    let widths: Vec<f32> = tokens
        .iter()
        .map(|tok| {
            tok.chars
                .iter()
                .map(|c| cache.measure_glyph(atlas, &c.ch, false))
                .sum()
        })
        .collect();
    let total_w: f32 = widths.iter().sum();

    let accents: Vec<bool> = tokens
        .iter()
        .enumerate()
        .map(|(i, tok)| !tok.space && tints.get(i).and_then(|x| *x).is_some())
        .collect();

    let mut glyphs: Vec<PlacedGlyph> = Vec::new();
    let mut words: Vec<WordTimingBox> = Vec::new();
    let mut cam_glyphs: Vec<GlyphCameraTarget> = Vec::new();

    let mut push_word = |rng: &mut SeedRng,
                         chars: Vec<(CharTiming, f32, f32, f32, f32, f32)>,
                         accent: bool,
                         tint: Option<[f32; 3]>| {
        if chars.is_empty() {
            return;
        }
        let mut wb = WordTimingBox {
            x0: f32::INFINITY,
            y0: f32::INFINITY,
            x1: f32::NEG_INFINITY,
            y1: f32::NEG_INFINITY,
            t0: f32::INFINITY,
            t1: f32::NEG_INFINITY,
        };
        for (c, x, y, size, rot, half) in chars {
            wb.x0 = wb.x0.min(x - half);
            wb.x1 = wb.x1.max(x + half);
            wb.y0 = wb.y0.min(y - size * 0.55);
            wb.y1 = wb.y1.max(y + size * 0.55);
            wb.t0 = wb.t0.min(c.t0);
            wb.t1 = wb.t1.max(c.t1);
            let seed = rng.next_f32();
            cam_glyphs.push(GlyphCameraTarget { x, y, size, t0: c.t0 });
            glyphs.push(PlacedGlyph {
                key: c.ch,
                x,
                y,
                size,
                rot,
                t0: c.t0,
                t1: c.t1,
                accent,
                tint,
                seed,
            });
        }
        words.push(wb);
    };

    if composition == Composition::Column {
        let mut flat: Vec<(CharTiming, usize)> = Vec::new();
        for (i, tok) in tokens.iter().enumerate() {
            if tok.space {
                continue;
            }
            for ch in &tok.chars {
                flat.push((ch.clone(), i));
            }
        }
        let cols = flat.len().div_ceil(COL_MAX_ROWS).max(1);
        let rows_per_col = flat.len().div_ceil(cols).max(1);
        let mut grouped: Vec<(usize, Vec<(CharTiming, f32, f32, f32, f32, f32)>)> = Vec::new();
        for (idx, (ch, tok_idx)) in flat.into_iter().enumerate() {
            let col = idx / rows_per_col;
            let row = idx % rows_per_col;
            let item = (
                ch,
                -(col as f32) * COL_X_STEP,
                -(row as f32) * COL_Y_STEP - col as f32 * 0.5,
                1.0,
                0.0,
                0.5,
            );
            if let Some(entry) = grouped.iter_mut().find(|(ti, _)| *ti == tok_idx) {
                entry.1.push(item);
            } else {
                grouped.push((tok_idx, vec![item]));
            }
        }
        for (tok_idx, chs) in grouped {
            push_word(
                rng,
                chs,
                accents.get(tok_idx).copied().unwrap_or(false),
                tints.get(tok_idx).copied().flatten(),
            );
        }
    } else {
        let slots: Vec<WordSlot> = match composition {
            Composition::Block => {
                let scales = vec![1.0; tokens.len()];
                let rows = wrap_lines(tokens, &widths, (total_w * 2.2).sqrt().clamp(3.5, 11.0));
                place_rows(&rows, &widths, &scales, &|w, _| -w * 0.5, &|_| 0.0)
            }
            Composition::Stair => {
                let scales = vec![1.0; tokens.len()];
                let rows = wrap_lines(tokens, &widths, (total_w * 1.4).sqrt().clamp(3.0, 8.0));
                let step = 0.7 + rng.next_f32() * 0.6;
                place_rows(&rows, &widths, &scales, &|_, r| r as f32 * step, &|_| 0.0)
            }
            Composition::Hero => {
                let mut hero_idx: Option<usize> = None;
                for (i, tok) in tokens.iter().enumerate() {
                    if tok.word_like && hero_idx.map_or(true, |hi| widths[i] >= widths[hi]) {
                        hero_idx = Some(i);
                    }
                }
                if let Some(hi) = hero_idx {
                    let hscale = (7.0 / widths[hi].max(0.5)).clamp(1.6, 3.0);
                    let hwidth = widths[hi] * hscale;
                    let mut scales = vec![1.0; tokens.len()];
                    scales[hi] = hscale;
                    let max_w = hwidth.max(4.5);
                    let pre = wrap_lines(&tokens[..hi], &widths[..hi], max_w);
                    let pre_len = pre.len();
                    let post: Vec<Vec<usize>> = wrap_lines(&tokens[hi + 1..], &widths[hi + 1..], max_w)
                        .into_iter()
                        .map(|r| r.into_iter().map(|idx| idx + hi + 1).collect())
                        .collect();
                    let mut all_rows = pre;
                    all_rows.push(vec![hi]);
                    all_rows.extend(post);
                    place_rows(
                        &all_rows,
                        &widths,
                        &scales,
                        &|w, r| if r <= pre_len { 0.0 } else { hwidth - w },
                        &|_| 0.0,
                    )
                } else {
                    let scales = vec![1.0; tokens.len()];
                    let rows = wrap_lines(tokens, &widths, (total_w * 2.2).sqrt().clamp(3.5, 11.0));
                    place_rows(&rows, &widths, &scales, &|w, _| -w * 0.5, &|_| 0.0)
                }
            }
            Composition::Scatter => {
                let scales: Vec<f32> = tokens
                    .iter()
                    .map(|t| if t.word_like { 0.8 + rng.next_f32() * 0.8 } else { 1.0 })
                    .collect();
                let scaled_w: Vec<f32> = widths.iter().zip(&scales).map(|(w, s)| w * s).collect();
                let rows = wrap_lines(tokens, &scaled_w, (total_w * 2.0).sqrt().clamp(3.5, 9.0));
                let rots: Vec<f32> = tokens
                    .iter()
                    .map(|t| if t.space { 0.0 } else { (rng.next_f32() - 0.5) * 0.18 })
                    .collect();
                let xshifts: Vec<f32> = (0..rows.len())
                    .map(|_| (rng.next_f32() - 0.5) * 2.2)
                    .collect();
                place_rows(
                    &rows,
                    &widths,
                    &scales,
                    &|w, r| -w * 0.5 + xshifts[r],
                    &|idx| rots[idx],
                )
            }
            Composition::Justify => {
                let rows = wrap_lines(tokens, &widths, (total_w * 1.5).sqrt().clamp(3.0, 8.0));
                let ones = vec![1.0; tokens.len()];
                let raw_w: Vec<f32> = rows.iter().map(|r| line_scaled_width(r, &widths, &ones)).collect();
                let max_w = raw_w.iter().copied().fold(0.0_f32, f32::max);
                let mut scales = vec![1.0; tokens.len()];
                for (r_idx, row) in rows.iter().enumerate() {
                    let s = (max_w / raw_w[r_idx].max(0.5)).clamp(1.0, MAX_JUSTIFY_SCALE);
                    for &idx in row {
                        scales[idx] = s;
                    }
                }
                place_rows(
                    &rows,
                    &widths,
                    &scales,
                    &|w, r| if r % 2 == 0 { -max_w * 0.5 } else { max_w * 0.5 - w },
                    &|_| 0.0,
                )
            }
            Composition::Column => Vec::new(),
        };

        for slot in slots {
            let tok = &tokens[slot.index];
            if tok.space {
                continue;
            }
            let cx = slot.x + slot.width * 0.5;
            let cr = slot.rot.cos();
            let sr = slot.rot.sin();
            let mut cursor_x = slot.x;
            let mut chs = Vec::with_capacity(tok.chars.len());
            for ch in &tok.chars {
                let adv = cache.measure_glyph(atlas, &ch.ch, false) * slot.size;
                let off = cursor_x + adv * 0.5 - cx;
                cursor_x += adv;
                chs.push((
                    ch.clone(),
                    cx + off * cr,
                    slot.y + off * sr,
                    slot.size,
                    slot.rot,
                    adv * 0.5,
                ));
            }
            push_word(
                rng,
                chs,
                accents.get(slot.index).copied().unwrap_or(false),
                tints.get(slot.index).copied().flatten(),
            );
        }
    }

    if words.is_empty() {
        return MetaphorLayout {
            composition,
            glyphs,
            words,
            camera_glyphs: cam_glyphs,
            bounds: Bounds2D {
                x0: -1.0,
                y0: -0.5,
                x1: 1.0,
                y1: 0.5,
            },
        };
    }

    let mut b = Bounds2D {
        x0: f32::INFINITY,
        y0: f32::INFINITY,
        x1: f32::NEG_INFINITY,
        y1: f32::NEG_INFINITY,
    };
    for w in &words {
        b.x0 = b.x0.min(w.x0);
        b.y0 = b.y0.min(w.y0);
        b.x1 = b.x1.max(w.x1);
        b.y1 = b.y1.max(w.y1);
    }
    let fx = (b.x0 + b.x1) * 0.5;
    let fy = (b.y0 + b.y1) * 0.5;
    for g in &mut glyphs {
        g.x -= fx;
        g.y -= fy;
    }
    for g in &mut cam_glyphs {
        g.x -= fx;
        g.y -= fy;
    }
    for w in &mut words {
        w.x0 -= fx;
        w.x1 -= fx;
        w.y0 -= fy;
        w.y1 -= fy;
    }

    MetaphorLayout {
        composition,
        glyphs,
        words,
        camera_glyphs: cam_glyphs,
        bounds: Bounds2D {
            x0: b.x0 - fx,
            y0: b.y0 - fy,
            x1: b.x1 - fx,
            y1: b.y1 - fy,
        },
    }
}

/// Upstream `nn(notes, measureNote)` split diagram notes into per-char placements.
pub fn split_diagram_notes(
    notes: &[DiagramNote],
    cache: &mut MetaphorGlyphCache,
    atlas: &mut GlyphAtlas,
    cue_start: f32,
    rng: &mut SeedRng,
) -> Vec<PlacedGlyph> {
    let mut out = Vec::new();
    for note in notes {
        let chars: Vec<String> = note.text.chars().map(|c| c.to_string()).collect();
        let widths: Vec<f32> = chars
            .iter()
            .map(|c| cache.measure_glyph(atlas, c, true) * note.size)
            .collect();
        let total_w: f32 = widths.iter().sum();
        let cr = note.rot.cos();
        let sr = note.rot.sin();
        let mut cursor = -total_w * note.align;
        for (idx, ch) in chars.into_iter().enumerate() {
            let half = widths[idx] * 0.5;
            let mid = cursor + half;
            cursor += widths[idx];
            if ch.trim().is_empty() {
                continue;
            }
            out.push(PlacedGlyph {
                key: format!(" {ch}"),
                x: note.x + mid * cr,
                y: note.y + mid * sr,
                size: note.size,
                rot: note.rot,
                t0: cue_start + note.born,
                t1: NOTE_T1_SENTINEL,
                accent: false,
                tint: None,
                seed: rng.next_f32(),
            });
        }
    }
    out
}

pub fn build_glyph_mesh_buffers(
    glyphs: &[PlacedGlyph],
    atlas: &BuiltAtlas,
    palette: &MetaphorPalette,
) -> (Vec<GlyphVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(glyphs.len() * 4);
    let mut indices = Vec::with_capacity(glyphs.len() * 6);
    const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

    for (gi, g) in glyphs.iter().enumerate() {
        let r = (g.size * CELL_WORLD_SCALE) * 0.5;
        let cr = g.rot.cos();
        let sr = g.rot.sin();
        let [u0, v0, u1, v1] = atlas.rects.get(&g.key).copied().unwrap_or([0.0; 4]);
        let tint = palette.resolve_word_tint(g.tint);
        let base = (gi * 4) as u32;
        for &(cx, cy) in &CORNERS {
            verts.push(GlyphVertex {
                base_x: g.x,
                base_y: g.y,
                offset_x: (cx * cr - cy * sr) * r,
                offset_y: (cx * sr + cy * cr) * r,
                uv_x: if cx < 0.0 { u0 } else { u1 },
                uv_y: if cy > 0.0 { v0 } else { v1 },
                t0: g.t0,
                t1: g.t1,
                seed: g.seed,
                accent: if g.accent { 1.0 } else { 0.0 },
                size: g.size,
                quad_x: cx,
                quad_y: cy,
                tint_r: tint[0],
                tint_g: tint[1],
                tint_b: tint[2],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, indices)
}
