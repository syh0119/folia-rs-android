//! Keep one transform per grapheme but retain all of its physical glyphs.
//! The shot caches shaper keys only. Atlas coordinates can change between frames.
use crate::fonts::{AtlasGlyph, GlyphAtlas, pick_bucket_px};
use crate::fonts::shadow::{Shadow, blurred_glyphs};
use std::cell::Cell;
use cosmic_text::{Attrs, Buffer, Family, Metrics, PhysicalGlyph, Shaping, Weight, Wrap};

pub(super) struct ClusterShape {
    em: f32,
    width: f32,
    baseline: f32,
    glyphs: Vec<PhysicalGlyph>,
    shadow: Cell<Option<Shadow>>,
}

impl ClusterShape {
    pub fn new(atlas: &mut GlyphAtlas, text: &str, px: f32, weight: u16) -> Self {
        let em = f32::from(pick_bucket_px(px));
        let family = atlas.theme_sans_family().map(str::to_owned);
        let attrs = Attrs::new()
            .family(family.as_deref().map_or(Family::SansSerif, Family::Name))
            .weight(Weight(weight));
        let fonts = &mut atlas.font_system;
        let mut buffer = Buffer::new(fonts, Metrics::new(em, em * 1.2));
        buffer.set_wrap(fonts, Wrap::None);
        buffer.set_size(fonts, None, None);
        buffer.set_text(fonts, text, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(fonts, false);
        let Some(run) = buffer.layout_runs().next() else {
            return Self { em, width: 0., baseline: 0., glyphs: Vec::new(), shadow: Cell::new(None) };
        };
        Self {
            em,
            width: run.line_w,
            shadow: Cell::new(None),
            baseline: run.line_y - run.line_top - 0.5 * run.line_height,
            glyphs: run.glyphs.iter().map(|g| g.physical((0., 0.), 1.)).collect(),
        }
    }

    /// Pixi anchors to the measured ink ascent and descent of this sample,
    /// not the typographic ascender and descender of the first face in a run.
    pub fn text_metrics(atlas: &mut GlyphAtlas, weight: u16) -> (f32, f32) {
        let sample = Self::new(atlas, "|ÉqÅM", 160., weight);
        let mut ascent = 0;
        let mut descent = 0;
        for pos in sample.glyphs {
            if let Some(image) = atlas.swash_cache.get_image(&mut atlas.font_system, pos.cache_key) {
                let top = image.placement.top - pos.y;
                ascent = ascent.max(top);
                descent = descent.max(image.placement.height as i32 - top);
            }
        }
        if ascent + descent == 0 { return (0.35, 1.); }
        ((ascent - descent) as f32 * 0.5 / sample.em, (ascent + descent) as f32 / sample.em)
    }

    pub fn set_baseline(&mut self, relative: f32) { self.baseline = relative * self.em; }

    pub fn advance_em(&self) -> f32 { self.width / self.em }

    pub fn glow(&self, atlas: &mut GlyphAtlas, px: f32) -> Option<Shadow> {
        if let Some(s) = self.shadow.get().filter(|s| s.epoch == atlas.epoch) {
            return Some(s);
        }
        let unit = px / self.em;
        let sigma = (px * 0.18).max(12.) * 0.5;
        let mut mask = blurred_glyphs(atlas, &self.glyphs, self.baseline, unit, sigma)?;
        mask.center[0] -= self.width * unit * 0.5;
        self.shadow.set(Some(mask));
        Some(mask)
    }

    pub fn draw(&self, atlas: &mut GlyphAtlas, px: f32, mut emit: impl FnMut(AtlasGlyph, f32, f32, f32)) {
        let scale = px / self.em;
        for pos in &self.glyphs {
            let Some(g) = atlas.classic_glyph(pos.cache_key) else { continue };
            if g.width <= 0. || g.height <= 0. { continue; }
            let dx = (pos.x as f32 + g.left + (g.width - self.width) * 0.5) * scale;
            let dy = (self.baseline + pos.y as f32 - g.top + g.height * 0.5) * scale;
            emit(g, scale, dx, dy);
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn base_and_non_precomposed_mark_keep_distinct_physical_glyphs() {
        let mut atlas = GlyphAtlas::new();
        atlas.begin_classic_frame();
        let shape = ClusterShape::new(&mut atlas, "q\u{301}", 72., 400);
        assert!(shape.glyphs.len() >= 2);
        let mut positions = Vec::new();
        shape.draw(&mut atlas, 72., |_, _, x, y| positions.push((x, y)));
        assert!(positions.len() >= 2, "base and combining mark should both be visible");
        assert_ne!(positions[0], positions[1]);
    }
}
