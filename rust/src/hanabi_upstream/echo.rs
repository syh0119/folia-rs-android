//! The collage repeats a stroked word, not individual letters. Its tile is
//! measured before scaling the strip and scrolls from the top or left edge.
use crate::fonts::{FontStyleKind, GlyphAtlas};
use super::typography::HanabiGlyphInstance;

#[allow(clippy::too_many_arguments)]
pub(super) fn emit(
    text: &str,
    size: f32,
    horizontal: bool,
    center: [f32; 2],
    length: f32,
    angle: f32,
    scroll: f32,
    scale: f32,
    color: [f32; 4],
    atlas: &mut GlyphAtlas,
    out: &mut Vec<HanabiGlyphInstance>,
) {
    let px = size.round().max(10.0);
    let radius = (px * 0.045).max(1.5) * 0.5;
    let mut advance = 0.0;
    let mut glyphs = Vec::new();
    for range in folia_lyrics::graphemes(text) {
        let g = atlas.get_or_rasterize(&text[range], px, FontStyleKind::RoundedBold);
        let unit = px / g.bucket_px;
        if g.width > 0.0 && g.height > 0.0 {
            glyphs.push((g, unit, advance));
        }
        advance += g.advance * unit;
    }
    let width = (advance + px * if horizontal { 1.2 } else { 0.4 }).ceil();
    let height = (px * if horizontal { 1.25 } else { 1.3 }).ceil();
    let period = if horizontal { width } else { height };
    let (sin, cos) = angle.sin_cos();
    let half = length * 0.5;
    let mut pos = scroll.rem_euclid(period) - period * 0.5 - half;
    while pos - period * 0.5 < half {
        let (tx, ty) = if horizontal { (pos, 0.0) } else { (0.0, pos) };
        for &(g, unit, pen) in &glyphs {
            let x = pen - advance * 0.5 + (g.left + g.width * 0.5) * unit;
            let y = height * 0.02 + (g.baseline - g.top + g.height * 0.5) * unit;
            let hx = g.width * unit * 0.5 + radius;
            let hy = g.height * unit * 0.5 + radius;
            let (u, v) = (x + tx, y + ty);
            if (if horizontal { u.abs() - hx } else { v.abs() - hy }) >= half {
                continue;
            }
            let cx = center[0] + (u * cos - v * sin) * scale;
            let cy = center[1] + (u * sin + v * cos) * scale;
            // Intersect the canvas with the strip. Express both clips relative
            // to the glyph centre so rotation by the shot holder preserves them.
            let mut lo = [-width * 0.5 - x, -height * 0.5 - y];
            let mut hi = [width * 0.5 - x, height * 0.5 - y];
            let (axis, at) = if horizontal { (0, u) } else { (1, v) };
            lo[axis] = lo[axis].max(-half - at);
            hi[axis] = hi[axis].min(half - at);
            out.push(HanabiGlyphInstance {
                center_px: [cx, cy],
                half_size_px: [hx * scale, hy * scale],
                uv_rect: [g.u0, g.v0, g.u1, g.v1],
                color,
                rot_skew_scale: [angle, 0.0, 1.0, 0.0],
                clip_min: [cx + lo[0] * scale, cy + lo[1] * scale],
                clip_max: [cx + hi[0] * scale, cy + hi[1] * scale],
                stroke_radius: radius / unit,
            });
        }
        pos += period;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires installed fonts"]
    fn hanabi_echo_uses_measured_tiles_and_wraps_backwards_in_strip_space() {
        let mut atlas = GlyphAtlas::for_migrated_styles();
        let px = 59.0;
        let metric = atlas.get_or_rasterize("M", px, FontStyleKind::RoundedBold);
        let advance = metric.advance * px / metric.bucket_px;
        for horizontal in [false, true] {
            let period = if horizontal { (advance + 1.2 * px).ceil() } else { 77.0 };
            let length = 4.0 * period;
            let mut draw = |scroll| {
                let mut out = Vec::new();
                emit("M", 59.4, horizontal, [200., 200.], length, 0.0,
                    scroll, 1.0, [1., 1., 1., 0.3], &mut atlas, &mut out);
                out
            };
            let first = draw(0.);
            let left = draw(-3.);
            let wrapped = draw(period - 3.);
            assert_eq!(first.len(), 4);
            assert_eq!(left.len(), first.len());
            assert_eq!(wrapped.len(), first.len());
            let axis = usize::from(!horizontal);
            for (i, g) in first.iter().enumerate() {
                let offset = g.center_px[axis] - first[0].center_px[axis];
                assert!((offset - i as f32 * period).abs() < 0.001);
                assert!((left[i].center_px[axis] - g.center_px[axis] + 3.).abs() < 0.001);
                assert_eq!(left[i].center_px, wrapped[i].center_px);
                assert!(g.clip_min[axis] >= 200. - length * 0.5 - 0.001);
                assert!(g.clip_max[axis] <= 200. + length * 0.5 + 0.001);
                assert!((g.stroke_radius - metric.bucket_px * 0.0225).abs() < 0.001);
                assert_eq!(g.color[3], 0.3);
            }
        }
    }
}
