//! A small separable Gaussian mask, cached by the owning text layout until
//! atlas eviction. All positions are in local logical pixels relative to the pen.
use super::{ATLAS_SIZE, GlyphAtlas};
use cosmic_text::PhysicalGlyph;

const PAD: usize = 10;

#[derive(Clone, Copy)]
pub(crate) struct Shadow {
    pub epoch: u64,
    pub uv: [f32; 4],
    pub center: [f32; 2],
    pub half: [f32; 2],
}

pub(crate) fn blurred_glyphs(
    atlas: &mut GlyphAtlas,
    run: &[PhysicalGlyph],
    baseline: f32,
    unit: f32,
    sigma: f32,
) -> Option<Shadow> {
    let step = sigma / 3.0;
    let mut glyphs = Vec::new();
    let (mut x0, mut y0) = (f32::INFINITY, f32::INFINITY);
    let (mut x1, mut y1) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in run {
        let g = atlas.classic_glyph(p.cache_key)?;
        if g.width == 0.0 || g.height == 0.0 {
            continue;
        }
        let left = (p.x as f32 + g.left) * unit;
        let top = (baseline + p.y as f32 - g.top) * unit;
        x0 = x0.min(left);
        x1 = x1.max(left + g.width * unit);
        y0 = y0.min(top);
        y1 = y1.max(top + g.height * unit);
        glyphs.push((g, left, top));
    }
    if glyphs.is_empty() {
        return None;
    }
    let w = ((x1 - x0) / step).ceil() as usize + 2 * PAD;
    let h = ((y1 - y0) / step).ceil() as usize + 2 * PAD;
    if w >= ATLAS_SIZE as usize || h >= ATLAS_SIZE as usize {
        return None;
    }
    let mut mask = vec![0.0; w * h];
    let area = (unit / step).powi(2);
    // Average coverage before filtering. The kernel extends three standard
    // deviations beyond the ink, including room for bilinear interpolation.
    for (g, left, top) in glyphs {
        let u = (g.u0 * ATLAS_SIZE as f32) as usize;
        let v = (g.v0 * ATLAS_SIZE as f32) as usize;
        for y in 0..g.height as usize {
            let row = (v + y) * ATLAS_SIZE as usize + u;
            let iy = PAD + ((top - y0 + (y as f32 + 0.5) * unit) / step) as usize;
            for x in 0..g.width as usize {
                let ix = PAD + ((left - x0 + (x as f32 + 0.5) * unit) / step) as usize;
                mask[iy * w + ix] += f32::from(atlas.data[row + x]) * area;
            }
        }
    }
    let pixels = filter(mask, w, h);
    let offset = atlas.bitmap_region(w as u32, h as u32, &pixels)?;
    let u = (offset % ATLAS_SIZE) as f32;
    let v = (offset / ATLAS_SIZE) as f32;
    let half = [w as f32 * step * 0.5, h as f32 * step * 0.5];
    Some(Shadow {
        epoch: atlas.epoch,
        uv: [u, v, u + w as f32, v + h as f32].map(|c| c / ATLAS_SIZE as f32),
        center: [
            x0 - PAD as f32 * step + half[0],
            y0 - PAD as f32 * step + half[1],
        ],
        half,
    })
}

// Two transposing passes keep both convolutions contiguous.
fn filter(mut mask: Vec<f32>, w: usize, h: usize) -> Vec<u8> {
    let mut kernel = [0.0; PAD];
    for (i, k) in kernel.iter_mut().enumerate() {
        *k = (-0.5 * (i as f32 * (1.0 / 3.0)).powi(2)).exp();
    }
    let sum = 2.0 * kernel.iter().sum::<f32>() - kernel[0];
    let mut tmp = vec![0.0; mask.len()];
    for (width, height) in [(w, h), (h, w)] {
        for (y, row) in mask.chunks_exact(width).enumerate() {
            for x in 0..width {
                let mut value = row[x];
                for (d, &k) in kernel.iter().enumerate().skip(1) {
                    if x >= d {
                        value += k * row[x - d];
                    }
                    if x + d < width {
                        value += k * row[x + d];
                    }
                }
                tmp[x * height + y] = value / sum;
            }
        }
        std::mem::swap(&mut tmp, &mut mask);
    }
    mask.into_iter().map(|v| v.round() as u8).collect()
}
