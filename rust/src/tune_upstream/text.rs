//! The supplied FPX1 is a proportional, 14-row subset. Decode only used
//! characters. Missing scripts fall back to a 1-bit system-font raster.
use crate::fonts::GlyphAtlas;
use cosmic_text::{Attrs, Buffer, Color, Family, Metrics, Shaping, Weight, Wrap};
use swash::text::{Category, Codepoint};
pub const ROWS: usize = 14;
pub const HEIGHT: i32 = (ROWS / 2) as i32;
const FONT: &[u8] = include_bytes!("fonts/fusion-pixel-10px.fpx");
const BASELINE: i32 = FONT[5] as i32;
const COUNT: usize = u32::from_le_bytes([FONT[8], FONT[9], FONT[10], FONT[11]]) as usize;
const _: () = assert!(
    FONT.len() == 12 + COUNT * (5 + 2 * ROWS)
        && FONT[4] as usize == ROWS
        && u32::from_le_bytes([FONT[0], FONT[1], FONT[2], FONT[3]]) == u32::from_le_bytes(*b"FPX1")
);
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub width: i32,
    pub bits: [u16; ROWS],
}
pub fn bitmap(c: char) -> Option<Glyph> {
    let cp = |i: usize| {
        let off = 12 + i * 4;
        u32::from_le_bytes([FONT[off], FONT[off + 1], FONT[off + 2], FONT[off + 3]])
    };
    let (mut lo, mut hi) = (0, COUNT);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if cp(mid) < c as u32 {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    if lo >= COUNT || cp(lo) != c as u32 {
        return None;
    }
    let width = FONT[12 + 4 * COUNT + lo] as i32;
    let bits = std::array::from_fn(|row| {
        let off = 12 + COUNT * 5 + (lo * ROWS + row) * 2;
        u16::from_le_bytes([FONT[off], FONT[off + 1]])
    });
    Some(Glyph { width, bits })
}
pub fn raster(
    fs: &mut cosmic_text::FontSystem,
    cache: &mut cosmic_text::SwashCache,
    c: char,
    face: Family<'_>,
    px: f32,
    center: Option<f32>,
    mut put: impl FnMut(i32, i32, u8),
) -> f32 {
    let mut buffer = Buffer::new(fs, Metrics::new(px, px * 1.2));
    buffer.set_wrap(fs, Wrap::None);
    buffer.set_text(
        fs,
        c.encode_utf8(&mut [0; 4]),
        &Attrs::new().family(face).weight(Weight(500)),
        Shaping::Advanced,
    );
    buffer.shape_until_scroll(fs, false);
    let Some(run) = buffer.layout_runs().next() else {
        return 0.;
    };
    for glyph in run.glyphs {
        if glyph.glyph_id == 0 {
            continue;
        }
        // Keep the fractional shift in the rasterizer cache key.
        let x = center.map_or(0., |x| x - run.line_w * 0.5);
        let p = glyph.physical((x, 0.), 1.);
        cache.with_pixels(fs, p.cache_key, Color::rgb(255, 255, 255), |x, y, color| {
            put(p.x + x, p.y + y, color.a())
        })
    }
    run.line_w
}
pub fn glyph(c: char, atlas: &mut GlyphAtlas) -> Glyph {
    if let Some(g) = bitmap(c) {
        return g;
    }
    let mut bits = [0; ROWS];
    if super::space(c)
        || matches!(
            c.category(),
            Category::Format
                | Category::SpacingMark
                | Category::NonspacingMark
                | Category::EnclosingMark
        )
    {
        return Glyph {
            width: if super::space(c) { 4 } else { 0 },
            bits,
        };
    }
    let width = raster(
        &mut atlas.font_system,
        &mut atlas.swash_cache,
        c,
        Family::SansSerif,
        BASELINE as f32,
        None,
        |x, y, a| {
            let y = y + BASELINE;
            if (0..16).contains(&x) && (0..ROWS as i32).contains(&y) && a > 110 {
                bits[y as usize] |= 0x8000 >> x
            }
        },
    )
    .round()
    .clamp(1., 16.) as i32;
    for mask in &mut bits {
        *mask &= u16::MAX << (16 - width)
    }
    if bits.iter().any(|&v| v != 0) {
        return Glyph {
            width: width + 1,
            bits,
        };
    }
    bits[3..=ROWS - 3].fill(0x8100);
    bits[3] = 0xff00;
    bits[ROWS - 3] = 0xff00;
    Glyph { width: 10, bits }
}
// Canonical composition for the displayed graphemes and lyric keyword cues.
// Swash supplies the same decomposition tables used by the shaper.
pub fn normalize(s: &str) -> String {
    if s.is_ascii() {
        return s.to_owned();
    }
    let mut chars: Vec<_> = s.chars().flat_map(|c| c.decompose()).collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].combining_class() == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].combining_class() != 0 {
            i += 1
        }
        chars[start..i].sort_by_key(|c| c.combining_class());
    }
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut starter: Option<usize> = None;
    let mut last = 0;
    for c in chars {
        let class = c.combining_class();
        if let Some(i) = starter
            && (last == 0 || last < class)
            && let Some(next) = compose(out[i], c)
        {
            out[i] = next;
            continue;
        }
        if class == 0 {
            starter = Some(out.len())
        }
        last = class;
        out.push(c);
    }
    out.into_iter().collect()
}
fn compose(a: char, b: char) -> Option<char> {
    // A modern Korean vowel follows an initial and a trailing consonant
    // follows an LV syllable. Do not combine isolated or reordered jamo.
    if (0x1161..=0x11c2).contains(&(b as u32)) {
        let v = (0x1161..=0x1175).contains(&(b as u32)) && (0x1100..=0x1112).contains(&(a as u32));
        let t = (0x11a8..=0x11c2).contains(&(b as u32))
            && (0xac00..=0xd7a3).contains(&(a as u32))
            && (a as u32 - 0xac00) % 28 == 0;
        if !v && !t {
            return None;
        }
    }
    char::compose(a, b)
}
