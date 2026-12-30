//! AnimCJK medians projected onto real glyphs. An R8 timestamp tile lives as
//! long as the original atlas entry and never overwrites its coverage.
use crate::{
    fonts::classic::EM,
    nebbia_upstream::{Ink, stroke_ink},
    stage::{Frame, Glyph},
};
use glam::{Vec2, Vec3, vec2};
use std::{collections::HashMap, sync::Arc};
#[derive(Default)]
pub(super) struct Pen {
    epoch: u64,
    tiles: HashMap<cosmic_text::CacheKey, u32>,
}
pub(super) fn lookup(s: &str) -> Option<Arc<Ink>> {
    let c = s.chars().next()?;
    if s.len() != c.len_utf8()
        || !matches!(c as u32,0x4e00..=0x9fff|0x3041..=0x3096|0x30a1..=0x30fa|0x30fc|0x3005)
    {
        return None;
    }
    stroke_ink(c)
}
fn map(ink: &Ink, w: usize, h: usize) -> Vec<u8> {
    let mut lo = Vec2::ONE;
    let mut hi = Vec2::ZERO;
    let mut total = 0.;
    for s in &ink.strokes {
        total += s.len.max(0.04);
        for &(x, y) in &s.pts {
            lo = lo.min(vec2(x, y));
            hi = hi.max(vec2(x, y));
        }
    }
    let size = vec2(w as f32, h as f32) - Vec2::ONE;
    let scale = size / (hi - lo).max(Vec2::splat(0.025));
    let pos = |(x, y): (f32, f32)| (vec2(x, y) - (lo + hi) * 0.5) * scale + size * 0.5;
    let mut arrival = vec![255; w * h];
    let mut dist = vec![u32::MAX / 2; w * h];
    let mut elapsed = 0.;
    for s in &ink.strokes {
        let weight = s.len.max(0.04);
        for (i, pts) in s.pts.windows(2).enumerate() {
            let a = pos(pts[0]);
            let b = pos(pts[1]);
            let steps = (a.distance(b) * 1.5).ceil().max(1.) as usize;
            for j in 0..=steps {
                let t = j as f32 / steps as f32;
                let xy = a.lerp(b, t).round().max(Vec2::ZERO).min(size);
                let k = xy.y as usize * w + xy.x as usize;
                let local = (s.cum[i] + (s.cum[i + 1] - s.cum[i]) * t) / s.len;
                let p = (elapsed + weight * local) / total;
                dist[k] = 0;
                arrival[k] = arrival[k].min((p * 255.).round() as u8);
            }
        }
        elapsed += weight;
    }
    // Two chamfer passes extend the pen times across the ink width.
    for reverse in [false, true] {
        for k in 0..w * h {
            let i = if reverse { w * h - 1 - k } else { k };
            let mut relax = |offset: usize, cost: u32| {
                let j = if reverse { i + offset } else { i - offset };
                if dist[j] + cost < dist[i] {
                    dist[i] = dist[j] + cost;
                    arrival[i] = arrival[j];
                }
            };
            if k % w > 0 {
                relax(1, 3)
            }
            if k >= w {
                relax(w, 3);
                if k % w > 0 {
                    relax(w + 1, 4)
                }
                if k % w + 1 < w {
                    relax(w - 1, 4)
                }
            }
        }
    }
    arrival
}
impl Pen {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        f: &mut Frame<'_>,
        g: &Glyph,
        ink: &Ink,
        anchor: Vec2,
        px: f32,
        color: Vec3,
        alpha: f32,
        p: f32,
    ) -> bool {
        if self.epoch != f.atlas.epoch {
            self.tiles.clear();
            self.epoch = f.atlas.epoch;
        }
        let Some(a) = f.atlas.classic_glyph(g.key) else {
            return false;
        };
        if a.width <= 0. || a.height <= 0. {
            return false;
        }
        let offset = if let Some(&id) = self.tiles.get(&g.key) {
            id
        } else {
            let data = map(ink, a.width as usize, a.height as usize);
            let Some(id) = f.atlas.arrival_map(a.width as u32, a.height as u32, &data) else {
                return false;
            };
            self.tiles.insert(g.key, id);
            id
        };
        let half = vec2(a.width, a.height) * (0.5 * px / EM);
        let center = anchor + vec2(a.left / EM, g.y - a.top / EM) * px + half;
        f.push(
            center,
            half,
            [a.u0, a.v0, a.u1, a.v1],
            color,
            alpha,
            [0., 21., p, offset as f32],
        );
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_strokes() {
        crate::nebbia_upstream::start_stroke_load();
        for _ in 0..500 {
            if let Some(ink) = lookup("二") {
                let m = map(&ink, 60, 50);
                assert!(m[30] < m[49 * 60 + 30]);
                assert!(m[49 * 60 + 5] < m[49 * 60 + 54]);
                assert!(lookup("二人").is_none());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("embedded medians did not load");
    }
}
