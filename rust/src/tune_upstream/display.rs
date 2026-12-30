//! One full-screen grid, one nearest-neighbour actor and a mask per lyric glyph.
//! The reserved R8 rows never alias ordinary atlas allocations.
use super::{
    Character,
    actor::Sheet,
    scene::{Grid, Scene, round},
    text::{Glyph, ROWS, bitmap, raster},
};
use crate::{
    fonts::{ATLAS_SIZE, GlyphAtlas},
    stage::Frame,
};
use cosmic_text::{Family, FontSystem, SwashCache, fontdb};
use glam::{Vec2, Vec3, vec2};
use std::collections::HashMap;
const WIDTH: usize = 128 * 12;
const ACTOR_Y: usize = 24 + 180;
const STRIDE: usize = ATLAS_SIZE as usize;
#[derive(Default)]
pub struct Display {
    block: Option<(u64, usize)>,
    masks: HashMap<char, [f32; 4]>,
    pub(super) ascii: Vec<u8>,
}
fn ascii_atlas() -> Vec<u8> {
    // Local font files only. Do not change the fonts used by other modes.
    let mut db = fontdb::Database::new();
    for path in [
        #[cfg(windows)]
        "C:/Windows/Fonts/consola.ttf",
        "/system/fonts/DroidSansMono.ttf",
        "/system/fonts/NotoSansMono-Regular.ttf",
        "/system/fonts/RobotoMono-Regular.ttf",
        "/system/fonts/Roboto-Regular.ttf",
    ] {
        if db.load_font_file(path).is_ok() && db.faces().next().is_some() {
            break;
        }
    }
    let name = db
        .faces()
        .next()
        .and_then(|f| f.families.first())
        .map(|s| s.0.clone());
    let mut fs = FontSystem::new_with_locale_and_db("en-US".to_string(), db);
    let mut cache = SwashCache::new();
    let mut atlas = vec![0; WIDTH * 24];
    for code in 33..127 {
        let c = code as u8 as char;
        let mut pixels = vec![];
        if let Some(name) = &name {
            raster(
                &mut fs,
                &mut cache,
                c,
                Family::Name(name),
                20.,
                Some(6.),
                |x, y, a| pixels.push((x, y, a)),
            );
        }
        if pixels.is_empty() {
            if let Some(g) = bitmap(c) {
                for (y, bits) in g.bits.iter().enumerate() {
                    for x in 0..g.width.min(12) {
                        if bits & (0x8000 >> x) != 0 {
                            let i = (y * 2).min(23) * WIDTH
                                + code * 12
                                + ((12 - g.width) / 2).max(0) as usize
                                + x as usize;
                            atlas[i] = 255;
                        }
                    }
                }
            }
        } else {
            for (x, y, a) in pixels {
                let (x, y) = (x + code as i32 * 12, y + 17);
                if (0..WIDTH as i32).contains(&x) && (0..24).contains(&y) {
                    atlas[y as usize * WIDTH + x as usize] = a
                }
            }
        }
    }
    atlas
}
impl Display {
    pub fn mask(&mut self, atlas: &mut GlyphAtlas, c: char, g: Glyph) -> Option<[f32; 4]> {
        if let Some(uv) = self.masks.get(&c) {
            return Some(*uv);
        }
        if g.width <= 0 || g.bits.iter().all(|&v| v == 0) {
            return None;
        }
        let mut pixels = [0u8; 17 * ROWS];
        let width = g.width as usize;
        for (y, bits) in g.bits.iter().enumerate() {
            for x in 0..width.min(16) {
                pixels[y * width + x] = if bits & (0x8000 >> x) != 0 { 255 } else { 0 }
            }
        }
        let off = atlas.bitmap_region(width as u32, ROWS as u32, &pixels[..width * ROWS])?;
        let x = (off % ATLAS_SIZE) as f32;
        let y = (off / ATLAS_SIZE) as f32;
        let uv = [x, y, x + width as f32, y + ROWS as f32];
        self.masks.insert(c, uv);
        Some(uv)
    }
    pub fn draw(
        &mut self,
        f: &mut Frame<'_>,
        grid: &Grid,
        s: &Scene,
        actor: &Sheet,
        ch: Character,
        mut changed: bool,
    ) {
        let atlas = &mut f.atlas;
        let off = if let Some((epoch, off)) = self.block
            && epoch == atlas.epoch
        {
            off
        } else {
            self.masks.clear();
            if self.ascii.is_empty() {
                self.ascii = ascii_atlas()
            }
            let mut data = vec![0; WIDTH * (ACTOR_Y + 48)];
            data[..self.ascii.len()].copy_from_slice(&self.ascii);
            let Some(off) = atlas.bitmap_region(WIDTH as u32, (ACTOR_Y + 48) as u32, &data) else {
                return;
            };
            self.block = Some((atlas.epoch, off as usize));
            changed = true;
            off as usize
        };
        let x = (off % STRIDE) as f32;
        let y = (off / STRIDE) as f32;
        let cols = grid.cols as usize;
        if changed {
            for (row, cells) in grid.data.chunks_exact(cols).enumerate() {
                let start = off + (row + 24) * STRIDE;
                atlas.data[start..start + cols * 4].copy_from_slice(bytemuck::cast_slice(cells))
            }
            for (row, rgba) in actor.pixels.chunks_exact(48).enumerate() {
                let start = off + (row + ACTOR_Y) * STRIDE;
                for (pixel, argb) in atlas.data[start..start + 48 * 4]
                    .chunks_exact_mut(4)
                    .zip(rgba)
                {
                    pixel.copy_from_slice(&argb.to_le_bytes())
                }
            }
            atlas.dirty = true;
            atlas.dirty_min_y = atlas.dirty_min_y.min(y as u32 + 24);
            atlas.dirty_max_y = atlas.dirty_max_y.max(y as u32 + ACTOR_Y as u32 + 48);
        }
        f.push(
            f.size * 0.5,
            f.size * 0.5,
            [x, y, grid.cols as f32, grid.rows as f32],
            f.palette.primary,
            1.,
            [
                0.,
                25.,
                ch as u8 as f32,
                u8::from(f.options.daylight) as f32,
            ],
        );
        let pixel = f.size.min_element() / 115.;
        let at = vec2(
            round(s.x * f.size.x as f64 / grid.cols as f64) as f32,
            round(s.y * f.size.y as f64 / grid.rows as f64) as f32,
        );
        let center = at + vec2(0., (24 - actor.anchor) as f32 * pixel);
        f.push(
            center,
            Vec2::splat(24. * pixel),
            [x, y + ACTOR_Y as f32, 0., 0.],
            Vec3::ONE,
            1.,
            [0., 26., 0., 0.],
        )
    }
}
