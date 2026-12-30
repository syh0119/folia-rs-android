//! Final metadata poster and absolute-time crossfade from sonnetCredits.ts.
use super::{cluster::ClusterShape, decor::{PrimInstance, Transform2D, push_rect_fill}, motion::ease_in_out_sonnet};
use crate::fonts::GlyphAtlas;
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Frame {
    pub lyric_alpha: f32,
    pub blur: f32,
    pub enter: f32,
}

pub(super) fn frame(elapsed: f32, has_metadata: bool) -> Frame {
    let t = if has_metadata { elapsed.max(0.) } else { 0. };
    let exit = ease_in_out_sonnet((t / 1.25).clamp(0., 1.));
    Frame {
        lyric_alpha: 1. - exit,
        blur: 18. * exit,
        enter: ease_in_out_sonnet(((t - 0.38) / 1.55).clamp(0., 1.)),
    }
}

struct Letter {
    x: f32,
    y: f32,
    size: f32,
    shape: ClusterShape,
    title: bool,
}

pub(super) struct Poster {
    title: String,
    artist: String,
    viewport: [f32; 2],
    font_scale: f32,
    letters: Vec<Letter>,
}

impl Poster {
    pub fn matches(&self, title: &str, artist: &str, viewport: [f32; 2], scale: f32) -> bool {
        self.viewport == viewport && self.font_scale == scale && self.title == title && self.artist == artist
    }

    pub fn new(atlas: &mut GlyphAtlas, title: &str, artist: &str, viewport: [f32; 2], font_scale: f32) -> Self {
        let [w, h] = viewport;
        let left = (w * 0.105).max(38.);
        let content = (w - left - (w * 0.09).max(38.)).max(220.);
        let mut letters = Vec::new();
        let detail_size = (w * 0.018 * font_scale).clamp(13., 25.);
        let title_size = (w * 0.088 * font_scale).clamp(42., 118.);
        for (text, heading, size, weight, start, top, width, spacing, leading) in [
            (artist.to_uppercase(), false, detail_size, 500, left + 20., h * 0.205, content * 0.72,
                (detail_size * 0.18).max(2.), 0.),
            (title.to_owned(), true, title_size, 700, left + 16., h * 0.285, content * 0.88,
                -(title_size * 0.018).max(0.5), -(title_size * 0.08).max(2.)),
        ] {
            if text.is_empty() { continue; }
            let (baseline, line_em) = ClusterShape::text_metrics(atlas, weight);
            let line_height = line_em * size;
            let mut x = start;
            let mut y = top + line_height * 0.5;
            for unit in text.graphemes(true) {
                let mut shape = ClusterShape::new(atlas, unit, size, weight);
                shape.set_baseline(baseline);
                let advance = shape.advance_em() * size;
                if unit.contains('\n') || (x > start && x + advance > start + width) {
                    x = start;
                    y += line_height + leading;
                }
                if y - line_height * 0.5 > h { break; }
                if unit.trim().is_empty() {
                    if x > start { x += advance + spacing; }
                    continue;
                }
                letters.push(Letter { x: x + advance * 0.5, y, size, shape, title: heading });
                x += advance + spacing;
            }
        }
        Self { title: title.to_owned(), artist: artist.to_owned(), viewport, font_scale, letters }
    }

    pub fn emit(&self, atlas: &mut GlyphAtlas, out: &mut Vec<PrimInstance>, alpha: f32, palette: [[f32; 3]; 3]) {
        let [primary, secondary, accent] = palette;
        let [w, h] = self.viewport;
        let xf = Transform2D {
            origin_x: w * 0.5, origin_y: h * (0.5 + (1. - alpha) * 0.04),
            pivot_x: w * 0.5, pivot_y: h * 0.5, scale: 0.965 + alpha * 0.035, rot: 0.,
        };
        let left = (w * 0.105).max(38.);
        let end = w - (w * 0.09).max(38.);
        for (x, y, width, height, color, opacity) in [
            (left, h * 0.155, (w * 0.075).max(42.), 5., accent, 0.95),
            (left, h * 0.155, 2., h * 0.57, primary, 0.22),
            (end - 8., h * 0.225, 8., h * 0.34, secondary, 0.32),
            (left, h * 0.79 - 0.5, end - left, 1., primary, 0.36),
        ] {
            push_rect_fill(out, &xf, x + width * 0.5, y + height * 0.5,
                width, height, 0., color, alpha * opacity);
        }
        for letter in &self.letters {
            let [r, g, b] = if letter.title { primary } else { accent };
            let (x, y) = xf.apply(letter.x, letter.y);
            letter.shape.draw(atlas, letter.size * xf.scale, |a, ratio, dx, dy| {
                out.push(PrimInstance {
                    center: [x + dx, y + dy],
                    half_size: [a.width * ratio * 0.5, a.height * ratio * 0.5],
                    uv_rect: [a.u0, a.v0, a.u1, a.v1],
                    color: [r, g, b, alpha],
                    params: [0.; 4],
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credit_timing_can_seek_back_and_requires_metadata() {
        assert_eq!(frame(3., false).lyric_alpha, 1.);
        assert_eq!(frame(0.38, true).enter, 0.);
        let overlap = frame(0.9, true);
        assert!(overlap.enter > 0. && overlap.lyric_alpha > 0. && overlap.blur > 0.);
        assert_eq!(frame(2., true).lyric_alpha, 0.);
        assert_eq!(frame(2., true).enter, 1.);
        assert_eq!(frame(-1., true).lyric_alpha, 1.);
        assert_eq!(frame(-1., true).blur, 0.);
    }
}
