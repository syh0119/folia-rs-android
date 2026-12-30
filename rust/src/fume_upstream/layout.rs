//! fumeArticleLayout: the same shuffled paper, span balancing and two eight-step searches.
use super::timing::seed;
use crate::{
    fonts::GlyphAtlas,
    stage::{Frame, Text, keyword},
};
use folia_core::Line;
use glam::{Vec2, Vec3, vec2};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Range {
    pub first: usize,
    pub starts: Vec<f64>,
    pub ends: Vec<f64>,
    pub end: usize,
    pub start: f64,
    pub until: f64,
    pub color: Vec3,
}
pub(super) struct Row {
    pub start: usize,
    pub end: usize,
    pub pos: Vec2,
    pub text: Text,
}
pub(super) struct Block {
    pub index: usize,
    pub hero: bool,
    pub pos: Vec2,
    pub size: Vec2,
    pub px: f32,
    pub lh: f32,
    pub rows: Vec<Row>,
    pub ranges: Vec<Range>,
    pub graphemes: Vec<String>,
    pub render_end: f64,
}
struct Measure {
    text: Text,
    clusters: Vec<String>,
    count: usize,
}
impl Measure {
    fn new(atlas: &mut GlyphAtlas, line: &Line, serif: bool, bold: bool) -> Self {
        let clusters: Vec<_> = line.text.graphemes(true).map(str::to_owned).collect();
        let count = clusters.iter().filter(|x| !x.trim().is_empty()).count();
        Self {
            text: Text::new(atlas, &line.text, serif, if bold { 640 } else { 400 }),
            clusters,
            count,
        }
    }
    fn rows(&self, width: f32) -> Vec<std::ops::Range<usize>> {
        let offsets = &self.text.offsets;
        let mut rows = Vec::new();
        let mut start = 0;
        while start < self.clusters.len() {
            let until = offsets[start] + width;
            let mut end = offsets
                .partition_point(|&x| x <= until)
                .saturating_sub(1)
                .max(start + 1);
            if end < self.clusters.len() && self.clusters[end].is_ascii() {
                if let Some(space) = (start..end)
                    .rev()
                    .find(|&i| self.clusters[i].trim().is_empty())
                {
                    end = space + 1;
                }
            }
            rows.push(start..end);
            start = end;
        }
        rows
    }
    fn fit(&self, width: f32, scale: f32, hero: bool) -> (f32, usize) {
        let (mut lo, mut hi) = if hero { (18., 58.) } else { (10., 30.) };
        for _ in 0..8 {
            let mid = (lo + hi) * 0.5;
            if self.text.width * mid * scale <= width {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let px = lo * scale;
        (
            px,
            if self.text.width * px <= width {
                1
            } else {
                self.rows(width / px).len()
            },
        )
    }
}
fn variants(order: &[usize], lines: &[Line], measures: &[Measure]) -> Vec<bool> {
    let mut hero: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(i, &idx)| {
            let line = &lines[idx];
            let n = measures[idx].count;
            n > 0
                && ((line.is_chorus && n <= 22)
                    || ((4..=28).contains(&n)
                        && ((i + 1) % 6 == 0 || seed(format!("{}:{i}", line.text)) > 0.965)))
        })
        .collect();
    if !hero.contains(&true) {
        let mut best = None;
        let mut score = f64::NEG_INFINITY;
        for (i, &idx) in order.iter().enumerate() {
            let line = &lines[idx];
            let n = measures[idx].count;
            if n == 0 || n > 36 {
                continue;
            }
            let center = 1. - (i as f64 / order.len() as f64 - 0.5).abs();
            let length = if (6..=22).contains(&n) {
                1.
            } else if n <= 28 {
                0.72
            } else {
                0.36
            };
            let value = center * 0.62
                + length * 0.34
                + if line.is_chorus { 0.28 } else { 0. }
                + seed(format!("{}:{i}:fallback-hero", line.text)) * 0.04;
            if value > score {
                score = value;
                best = Some(i)
            }
        }
        if let Some(i) = best.or_else(|| (0..order.len()).min_by_key(|&i| measures[order[i]].count))
        {
            hero[i] = true;
        }
    }
    hero
}
pub(super) struct Paper {
    pub blocks: Vec<Block>,
    pub world: Vec2,
    pub world_key: String,
    pub margin: Vec2,
    pub overview: Vec3,
    pub end_shot: f32,
}
impl Paper {
    pub fn build(f: &mut Frame<'_>) -> Self {
        let lines = &f.song.source.lines;
        let measures: Vec<_> = lines
            .iter()
            .map(|l| Measure::new(f.atlas, l, f.options.serif, f.options.bold))
            .collect();
        let (w, h) = (f.size.x as f64, f.size.y as f64);
        let width = (w * 1.95).max(w + 520.).clamp(920., 2400.);
        let margin = vec2((w * 0.86).max(280.) as f32, (h * 0.82).max(220.) as f32);
        let target = h.max(240.) as f32 * 2.45;
        let max_cols = if width >= 1120. { 4 } else { 3 };
        let mut best = Vec::new();
        let mut best_height = 0.;
        let mut exact_height = 0.;
        let margin_y = (h * 0.82).max(220.);
        let mut best_score = f32::INFINITY;
        for cols in (1..=max_cols).rev() {
            let gap = (width
                * match cols {
                    4 => 0.0065,
                    3 => 0.0085,
                    _ => 0.0115,
                })
            .round()
            .clamp(6., 14.) as f32;
            let cw = (width as f32 - gap * (cols - 1) as f32) / cols as f32;
            let mut order: Vec<_> = (0..lines.len())
                .filter(|&i| measures[i].count > 0)
                .collect();
            order.sort_by_cached_key(|&i| {
                let original = f.song.source_timing.get(i).map_or(i, |r| r.index);
                seed(format!(
                    "{}:{cols}:{width}:{original}:{}",
                    f.palette.name, lines[i].text
                ))
                .to_bits()
            });
            let heroes = variants(&order, lines, &measures);
            let (mut low, mut high) = (0.82, 1.42);
            for _ in 0..8 {
                let density = (low + high) * 0.5;
                let mut heights = [margin.y; 4];
                let mut exact = [margin_y; 4];
                let mut tie = [0, 0];
                let mut blocks = Vec::with_capacity(order.len());
                for (&idx, &hero) in order.iter().zip(&heroes) {
                    let span = if hero && cols > 1 { 2 } else { 1 };
                    let full = if span == 2 { cw * 2. + gap } else { cw };
                    let bw = if hero && cols == 2 {
                        cw * 1.5 + gap * 0.5
                    } else {
                        full
                    };
                    let (px, n) =
                        measures[idx].fit(bw.max(120.), f.options.font_scale * density, hero);
                    let lh = (px * if hero { 1.02 } else { 1.06 }).round().max(1.);
                    let bh = lh * n as f32;
                    let block_gap = if hero {
                        (lh * 0.2).round().max(6.)
                    } else {
                        (lh * 0.08).round().max(2.)
                    };
                    let mut candidates = [0; 4];
                    let mut count = 0;
                    let mut y = f32::INFINITY;
                    for col in 0..=cols - span {
                        let top = heights[col].max(heights[col + span - 1]);
                        if top < y {
                            count = 0;
                            y = top;
                        }
                        if top == y {
                            candidates[count] = col;
                            count += 1;
                        }
                    }
                    let cur = &mut tie[hero as usize];
                    let col = candidates[*cur % count];
                    *cur += 1;
                    let x = margin.x + col as f32 * (cw + gap) + (full - bw) * 0.5;
                    heights[col..col + span].fill(y + bh + block_gap);
                    let bottom = exact[col].max(exact[col + span - 1])
                        + f64::from(bh)
                        + f64::from(block_gap);
                    exact[col..col + span].fill(bottom);
                    blocks.push((idx, hero, vec2(x, y), vec2(bw, bh), px, lh));
                }
                let total = heights[..cols].iter().copied().fold(0., f32::max) + margin.y;
                let score = (total - target).abs() + (total - target).max(0.) * 0.14;
                if score < best_score {
                    best_score = score;
                    best_height = total;
                    exact_height = exact.into_iter().fold(0., f64::max) + margin_y;
                    best = blocks;
                }
                if total < target {
                    low = density;
                } else {
                    high = density;
                }
            }
        }
        let world = vec2(width as f32 + margin.x * 2., best_height);
        let mut min = world;
        let mut max = Vec2::ZERO;
        let mut blocks = Vec::new();
        for (index, hero, pos, size, px, lh) in best {
            let m = &measures[index];
            let rows = m
                .rows(size.x.max(120.) / px)
                .into_iter()
                .enumerate()
                .map(|(row, r)| {
                    let text = Text::new(
                        f.atlas,
                        &m.clusters[r.clone()].concat(),
                        f.options.serif,
                        if !f.options.bold {
                            400
                        } else if hero {
                            780
                        } else {
                            640
                        },
                    );
                    let left = if hero {
                        (size.x - text.width * px).max(0.) * 0.08
                    } else {
                        0.
                    };
                    Row {
                        start: r.start,
                        end: r.end,
                        pos: vec2(left, row as f32 * lh),
                        text,
                    }
                })
                .collect();
            let mut cursor = 0;
            let mut ranges = Vec::new();
            let words = crate::stage::words(f.song, index);
            for (wi, word) in words.iter().enumerate().filter(|(_, w)| !w.text.is_empty()) {
                let first = cursor;
                cursor = (cursor + word.text.graphemes(true).count()).min(m.clusters.len());
                while cursor < m.clusters.len() && m.clusters[cursor].trim().is_empty() {
                    cursor += 1;
                }
                let (starts, ends) = f
                    .song
                    .source_timing
                    .get(index)
                    .and_then(|row| row.syllables.get(wi))
                    .into_iter()
                    .flatten()
                    .copied()
                    .unzip();
                ranges.push(Range {
                    starts,
                    ends,
                    first,
                    end: cursor,
                    start: word.start,
                    until: word.end,
                    color: keyword(&word.text, f.song, f.palette.accent),
                });
            }
            min = min.min(pos);
            max = max.max(pos + size);
            blocks.push(Block {
                index,
                hero,
                pos,
                size,
                px,
                lh,
                rows,
                ranges,
                graphemes: m.clusters.clone(),
                render_end: crate::stage::render_end(f.song,index),
            });
        }
        let padding = (f.size * 0.2).clamp(vec2(120., 96.), vec2(280., 220.));
        let scale = (f.size / (max - min + padding * 2.).max(Vec2::ONE))
            .min_element()
            .clamp(0.22, 0.72);
        let overview = ((min + max) * 0.5).extend(scale);
        let end_shot = blocks
            .iter()
            .max_by_key(|b| b.index)
            .map_or(f32::INFINITY, |b| {
                ((lines[b.index].start + b.render_end) * 0.5) as f32
            });
        Self {
            blocks,
            world,
            // Hash JS doubles before narrowing world coordinates to GPU floats.
            world_key: format!(
                "{}:{}",
                (width + (w * 0.86).max(280.) * 2.).max(w * 1.2),
                exact_height.max(h * 1.2)
            ),
            margin,
            overview,
            end_shot,
        }
    }
}
