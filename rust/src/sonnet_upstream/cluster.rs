//! An animation unit is an extended grapheme, not necessarily one physical glyph.
use crate::fonts::{AtlasGlyph, FontStyleKind, GlyphAtlas, classic::{EM, TextStyle, WordShape}};
use std::sync::Arc;

pub(super) enum ClusterShape {
    Single(AtlasGlyph),
    Run(Arc<WordShape>),
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn base_and_non_precomposed_mark_keep_distinct_physical_glyphs() {
        let mut atlas = GlyphAtlas::new();
        atlas.begin_classic_frame();
        let shape = ClusterShape::new(&mut atlas, "q\u{301}", 72., FontStyleKind::SansRegular);
        let ClusterShape::Run(ref run) = shape else { panic!("must shape the complete cluster") };
        assert!(run.glyphs.len() >= 2);
        let mut positions = Vec::new();
        shape.draw(&mut atlas, 72., |_, _, x, y| positions.push((x, y)));
        assert!(positions.len() >= 2, "base and combining mark should both be visible");
        assert_ne!(positions[0], positions[1]);
    }
}

impl ClusterShape {
    pub fn new(atlas: &mut GlyphAtlas, text: &str, target_px: f32, style: FontStyleKind) -> Self {
        if text.chars().nth(1).is_none() {
            return Self::Single(atlas.get_or_rasterize(text, target_px, style));
        }
        Self::Run(atlas.classic_word(text, TextStyle {
            serif: false, bold: matches!(style, FontStyleKind::SansBold), rtl: false,
        }))
    }

    pub fn advance_em(&self) -> f32 {
        match self {
            Self::Single(g) => g.advance / g.bucket_px.max(1.0),
            Self::Run(shape) => shape.width / EM,
        }
    }

    /// Visit all atlas rectangles at their shaper offsets, in layout pixels.
    pub fn draw(&self, atlas: &mut GlyphAtlas, px: f32, mut emit: impl FnMut(AtlasGlyph, f32, f32, f32)) {
        match self {
            Self::Single(g) => {
                if g.width > 0.5 && g.height > 0.5 {
                    emit(*g, px / g.bucket_px.max(1.0), 0.0, 0.0);
                }
            }
            Self::Run(shape) => {
                let scale = px / EM;
                for pos in &shape.glyphs {
                    let Some(g) = atlas.classic_glyph(pos.cache_key) else { continue };
                    if g.width <= 0.0 || g.height <= 0.0 { continue; }
                    let dx = (pos.x as f32 + g.left + g.width * 0.5 - shape.width * 0.5) * scale;
                    let dy = (shape.baseline + pos.y as f32 - g.top + g.height * 0.5) * scale;
                    emit(g, scale, dx, dy);
                }
            }
        }
    }
}
