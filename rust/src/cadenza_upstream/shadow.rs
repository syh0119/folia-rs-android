//! Cadenza's DOM layer uses three zero-offset text shadows, each with a
//! 40 CSS pixel blur radius. Keep one small, filtered mask per grapheme.
//! The word transform scales the mask and the text together.
use crate::fonts::{
    GlyphAtlas,
    classic::{EM, WordShape},
    shadow::blurred_glyphs,
};
pub(super) use crate::fonts::shadow::Shadow;

pub(super) fn layers(intensity: f32) -> [f32; 3] {
    let glow = intensity.clamp(0.0, 1.6);
    [
        glow.min(0.98),
        (glow * 0.92).min(0.92),
        (glow * 0.26).min(0.35),
    ]
}

pub(super) fn build(atlas: &mut GlyphAtlas, shape: &WordShape, px: f32) -> Option<Shadow> {
    blurred_glyphs(atlas, &shape.glyphs, shape.baseline, px / EM, 20.)
}
