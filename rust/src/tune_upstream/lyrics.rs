//! Banners use fractional cell positions on the display clock. Their cleared
//! strips stay on the 30 Hz scenery clock. See tune/lyrics.ts and lyricLayer.ts.
use super::{
    color::readable,
    display::Display,
    math::{glide, late, margin},
    scene::Grid,
    space,
    text::{self, Glyph, HEIGHT},
};
use crate::stage::{Frame, timeline};
use glam::{Vec3, vec2};
use std::collections::HashMap;
use unicode_segmentation::UnicodeSegmentation;
#[derive(Clone)]
struct Letter {
    c: char,
    offset: i32,
    glyph: Glyph,
    start: f64,
    color: Vec3,
}
#[derive(Default)]
pub struct Banner {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    pub width: f64,
    letters: Vec<Letter>,
    pub spawn: f64,
    pub y: i32,
    pub lane: usize,
    exit: f64,
}
pub struct Layout {
    pub item: usize,
    pub left: f64,
    pub lit: i32,
    pub light: f32,
}
#[derive(Default)]
pub struct Plan {
    pub items: Vec<Banner>,
    pub speed: f64,
    pub lanes: usize,
}
fn breakable(a: char, b: char) -> bool {
    !space(b)
        && !"，。、！？：；,.!?:;)]}）】」』》〉…~〜ーっッ".contains(b)
        && !"([{（【「『《〈".contains(a)
        && (space(a) || a as u32 >= 0x2e80 || b as u32 >= 0x2e80)
}
impl Banner {
    fn wrap(self, max: f64, items: &mut Vec<Banner>) {
        let letters = &self.letters;
        if self.width <= max || letters.len() < 2 || max < 1. {
            items.push(self);
            return;
        }
        let mut bounds = vec![0];
        let mut from = 0;
        while from + 1 < letters.len() && self.width - letters[from].offset as f64 > max {
            let left = letters[from].offset as f64;
            let rest = self.width - left;
            let ideal = left + rest / (rest / max).ceil();
            let mut best = None;
            let mut distance = f64::INFINITY;
            let mut last = from + 1;
            for i in from + 1..letters.len() {
                let offset = letters[i].offset as f64;
                if offset - left > max {
                    break;
                }
                last = i;
                if breakable(letters[i - 1].c, letters[i].c) && (offset - ideal).abs() < distance {
                    best = Some(i);
                    distance = (offset - ideal).abs()
                }
            }
            from = best.unwrap_or(last);
            bounds.push(from)
        }
        bounds.push(letters.len());
        for (k, pair) in bounds.windows(2).enumerate() {
            let (mut start, end) = (pair[0], pair[1]);
            let mut stop = end;
            while start < end && space(letters[start].c) {
                start += 1
            }
            while stop > start && space(letters[stop - 1].c) {
                stop -= 1
            }
            if start == stop {
                continue;
            }
            let left = letters[start].offset;
            let last = &letters[stop - 1];
            let mut group = letters[start..stop].to_vec();
            for l in &mut group {
                l.offset -= left
            }
            items.push(Banner {
                index: self.index,
                start: if k > 0 {
                    letters[start].start
                } else {
                    self.start
                },
                end: letters.get(end).map_or(self.end, |l| l.start),
                width: (last.offset - left + last.glyph.width) as f64,
                letters: group,
                ..Banner::default()
            })
        }
    }
    fn count(&self, now: f64) -> usize {
        self.letters.iter().take_while(|l| l.start <= now).count()
    }
    fn drift(&self, now: f64, cols: f64, speed: f64) -> f64 {
        cols - (now - self.spawn) * speed
            - glide(self.start, self.spawn, self.width, now, cols, speed)
    }
    fn sung_left(&self, now: f64, cols: f64, speed: f64) -> f64 {
        let progress =
            ((now - self.start) / ((self.end - self.start).max(0.001) * 0.9)).clamp(0., 1.);
        let target = if self.width > cols * 0.3 {
            cols * 0.7 - (self.width - cols * 0.3) * progress
        } else {
            f64::INFINITY
        };
        let letter = &self.letters[self.count(now).saturating_sub(1)];
        let offset = letter.offset as f64;
        (-offset).max(
            self.drift(now, cols, speed)
                .min(target)
                .min(cols - offset - letter.glyph.width as f64),
        )
    }
    fn left(&self, now: f64, cols: f64, speed: f64) -> f64 {
        if now < self.start {
            self.drift(now, cols, speed)
        } else if now < self.end {
            self.sung_left(now, cols, speed)
        } else {
            self.exit - (now - self.end) * speed
        }
    }
}
impl Plan {
    pub fn build(f: &mut Frame<'_>, g: &Grid, keywords: bool) -> Self {
        let cols = g.cols as f64;
        let margin = margin(cols);
        let first = (g.rows as f64 * 0.06).ceil() as i32;
        let band = ((g.rows as f64 * 0.35).floor() as i32 - first).max(0);
        let lanes = ((band + 2) / (HEIGHT + 2)).clamp(1, 3);
        let pitch = (HEIGHT + 1).max(band / lanes);
        let mut available = [f64::NEG_INFINITY; 3];
        let mut items = Vec::new();
        let mut glyphs = HashMap::new();
        let mut tones = HashMap::new();
        for (index, line) in f.song.source.lines.iter().enumerate() {
            if line.text.chars().all(|c| space(c) || ".…。".contains(c)) {
                continue;
            }
            let ink = f.palette.primary;
            let colors = if keywords && !f.song.classic_word_colors.is_empty() {
                crate::miro_upstream::colors::colors(&line.text, &f.song.classic_word_colors, ink)
            } else {
                vec![]
            };
            let times = timeline(f.song, index, ink);
            let mut letters = vec![];
            let mut offset = 0;
            for (i, grapheme) in line.text.graphemes(true).enumerate() {
                let color = colors.get(i).copied().unwrap_or(ink);
                let color = *tones
                    .entry(color.to_array().map(f32::to_bits))
                    .or_insert_with(|| readable(color, f.palette.bg));
                for c in text::normalize(grapheme).chars() {
                    let glyph = *glyphs.entry(c).or_insert_with(|| text::glyph(c, f.atlas));
                    letters.push(Letter {
                        c,
                        offset,
                        glyph,
                        start: times[i].start,
                        color,
                    });
                    offset += glyph.width
                }
            }
            if !letters.is_empty() {
                Banner {
                    index,
                    start: line.start,
                    end: line.end,
                    width: offset as f64,
                    letters,
                    ..Banner::default()
                }
                .wrap(cols - 2. * margin, &mut items)
            }
        }
        let total = items.iter().map(|b| b.width + 8.).sum::<f64>();
        let span = items
            .first()
            .zip(items.last())
            .map_or(8., |(a, b)| b.start - a.start + 8.);
        let speed = (cols * 3. / 13.).min((cols / 13.).max(total * 1.15 / span / lanes as f64));
        for b in &mut items {
            let lead = (cols * 0.3).max((b.width + margin).min(cols));
            let lane = (0..lanes as usize)
                .min_by(|&a, &b| available[a].total_cmp(&available[b]))
                .unwrap_or(0);
            b.lane = lane;
            b.spawn = (b.start - lead / speed).max(available[lane]);
            b.y = first + lane as i32 * pitch + ((pitch - HEIGHT) / 2).max(0);
            let after = b.spawn + (b.width + 8.) / speed;
            available[lane] = after
                .min((after - late(b.start, b.spawn, b.width, cols, speed) / speed).max(b.start));
            b.exit = b.sung_left(b.end, cols, speed)
        }
        Self {
            items,
            speed,
            lanes: lanes as usize,
        }
    }
    pub fn layout(&self, cols: f64, now: f64, active: Option<usize>) -> Vec<Layout> {
        let mut lanes: [Vec<(usize, f64)>; 3] = Default::default();
        let mut current = None;
        for (i, item) in self.items.iter().enumerate() {
            if Some(item.index) == active && (current.is_none() || item.start <= now) {
                current = Some(i)
            }
            let left = item.left(now, cols, self.speed);
            if left <= 2. * cols && left + item.width >= -cols {
                lanes[item.lane].push((i, left))
            }
        }
        let mut layout = Vec::new();
        for lane in &mut lanes[..self.lanes] {
            for j in (1..lane.len()).rev() {
                if lane[j].1 < cols {
                    let next = lane[j].1;
                    let (i, x) = &mut lane[j - 1];
                    *x = x.min(next - self.items[*i].width - 4.)
                }
            }
            for &(i, left) in lane.iter() {
                let b = &self.items[i];
                if left >= cols || left + b.width < 0. {
                    continue;
                }
                let sung = Some(b.index) == active;
                let entry = Layout {
                    item: i,
                    left,
                    lit: if sung && b.start <= now {
                        b.count(now) as i32
                    } else {
                        -1
                    },
                    light: if sung { 0.5 } else { 0.3 },
                };
                if current == Some(i) {
                    layout.insert(0, entry)
                } else {
                    layout.push(entry)
                }
            }
        }
        layout
    }
    pub fn clear(&self, g: &mut Grid, layout: &[Layout]) {
        let pad = 1 + (self.speed / 30.).ceil() as i32;
        for l in layout {
            let b = &self.items[l.item];
            let x0 = (l.left.floor() as i32 - pad).max(0);
            let x1 = ((l.left + b.width).ceil() as i32 + pad).min(g.cols);
            for y in (b.y - 1).max(0)..(b.y + HEIGHT + 1).min(g.rows) {
                let row = y * g.cols;
                g.data[(row + x0) as usize..(row + x1) as usize].fill([0; 4])
            }
        }
    }
    pub fn draw(&self, f: &mut Frame<'_>, g: &Grid, display: &mut Display, layout: &[Layout]) {
        let cell = f.size / vec2(g.cols as f32, g.rows as f32 * 2.);
        for l in layout {
            let b = &self.items[l.item];
            for (i, letter) in b.letters.iter().enumerate() {
                let x = l.left + letter.offset as f64;
                if x >= g.cols as f64 || x + letter.glyph.width as f64 <= 0. {
                    continue;
                }
                let Some(uv) = display.mask(f.atlas, letter.c, letter.glyph) else {
                    continue;
                };
                let half = cell * vec2(letter.glyph.width as f32 * 0.5, HEIGHT as f32);
                let at = cell * vec2(x as f32, (b.y * 2) as f32);
                let alpha = if (i as i32) < l.lit { 1. } else { l.light };
                f.push(at + half, half, uv, letter.color, alpha, [0., 27., 0., 0.])
            }
        }
    }
}
