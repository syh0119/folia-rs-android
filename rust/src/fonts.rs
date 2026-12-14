use std::collections::HashMap;
use std::path::Path;

use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache,
    SwashContent, Weight,
};

pub const ATLAS_SIZE: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontStyleKind {
    SerifBold,
    SerifRegular,
    SansBold,
    SansRegular,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphLookupKey {
    ch_hash: u64,
    bucket_px: u16,
    style: FontStyleKind,
}

#[derive(Clone, Copy, Debug)]
pub struct AtlasGlyph {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    /// Placement relative to pen baseline origin in `bucket_px` units
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub advance: f32,
    pub bucket_px: f32,
}

pub struct GlyphAtlas {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    pub data: Vec<u8>,
    pub dirty: bool,
    pub epoch: u64,
    pub dirty_min_y: u32,
    pub dirty_max_y: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    cache: HashMap<GlyphLookupKey, AtlasGlyph>,
    serif_cjk_family: Option<String>,
    sans_cjk_family: Option<String>,
    sans_latin_family: Option<String>,
}

fn fnv1a_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn pick_bucket_px(target_px: f32) -> u16 {
    // Official Pixi rasterizes lyrics at one invariant texture size and scales smoothly on GPU.
    // Using a single 96px bucket for all normal lyric sizes (24..115px) eliminates bucket thrashing
    // and hinting size-jumps during continuous zoom/breath/flight animations.
    if target_px <= 24.0 {
        48
    } else if target_px <= 115.0 {
        96
    } else {
        160
    }
}

impl GlyphAtlas {
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        let candidates = [
            #[cfg(windows)]
            "C:/Windows/Fonts/msyh.ttc",
            #[cfg(windows)]
            "C:/Windows/Fonts/msyhbd.ttc",
            #[cfg(windows)]
            "C:/Windows/Fonts/simsun.ttc",
            #[cfg(windows)]
            "C:/Windows/Fonts/segoeui.ttf",
            "/system/fonts/NotoSansCJK-Regular.ttc",
            "/system/fonts/SysSans-Hans-Regular.ttf",
            "/system/fonts/SourceSansPro-Bold.ttf",
            "/system/fonts/SourceSansPro-Regular.ttf",
            "/system/fonts/DroidSans-Bold.ttf",
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/NotoSerifCJK-Regular.ttc",
            "/system/fonts/NotoSerif-Bold.ttf",
            "/system/fonts/NotoSerif-Regular.ttf",
            "/system/fonts/Oplus-Serif.ttf",
        ];
        for path in candidates {
            if Path::new(path).exists() {
                let _ = db.load_font_file(path);
            }
        }
        // Fallback scan if empty
        if db.is_empty() {
            db.load_fonts_dir("/system/fonts");
            #[cfg(not(target_os = "android"))]
            db.load_system_fonts();
        }

        let mut serif_cjk_family: Option<String> = None;
        let mut sans_cjk_family: Option<String> = None;
        let mut sans_latin_family: Option<String> = None;
        for face in db.faces() {
            for (fam, _) in &face.families {
                let low = fam.to_lowercase();
                if serif_cjk_family.is_none() && (low.contains("simsun") || low.contains("noto serif cjk") || low.contains("oplus-serif")) {
                    serif_cjk_family = Some(fam.clone());
                }
                if sans_cjk_family.is_none()
                    && (low.contains("microsoft yahei") || low.contains("noto sans cjk") || low.contains("syssans") || low.contains("sans hans") || low.contains("sans sc"))
                {
                    sans_cjk_family = Some(fam.clone());
                }
                if sans_latin_family.is_none()
                    && (low.contains("segoe ui") || low.contains("source sans") || low.contains("roboto") || low.contains("droid sans"))
                {
                    sans_latin_family = Some(fam.clone());
                }
            }
        }
        log::info!(
            "FontSystem loaded {} faces (serif_cjk={:?}, sans_cjk={:?}, sans_latin={:?})",
            db.len(),
            serif_cjk_family,
            sans_cjk_family,
            sans_latin_family
        );

        let font_system = FontSystem::new_with_locale_and_db("zh-CN".to_string(), db);
        let swash_cache = SwashCache::new();

        Self {
            font_system,
            swash_cache,
            data: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            dirty: false,
            epoch: 0,
            dirty_min_y: 0,
            dirty_max_y: 0,
            cursor_x: 2,
            cursor_y: 2,
            row_h: 0,
            cache: HashMap::with_capacity(512),
            serif_cjk_family,
            sans_cjk_family,
            sans_latin_family,
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
        self.cursor_x = 2;
        self.cursor_y = 2;
        self.row_h = 0;
        self.epoch = self.epoch.wrapping_add(1);
        self.cache.clear();
        self.dirty = true;
        self.dirty_min_y = 0;
        self.dirty_max_y = ATLAS_SIZE;
    }

    fn attrs_for<'a>(&'a self, ch: &str, style: FontStyleKind) -> Attrs<'a> {
        let is_cjk = ch.chars().any(|c| {
            let u = c as u32;
            (0x3000..=0x9FFF).contains(&u) || (0xAC00..=0xD7AF).contains(&u) || (0xF900..=0xFAFF).contains(&u)
        });

        match style {
            FontStyleKind::SerifBold => {
                let fam = if is_cjk {
                    self.serif_cjk_family.as_deref().map_or(Family::Serif, Family::Name)
                } else {
                    Family::Serif
                };
                Attrs::new().family(fam).weight(Weight::BOLD)
            }
            FontStyleKind::SerifRegular => {
                let fam = if is_cjk {
                    self.serif_cjk_family.as_deref().map_or(Family::Serif, Family::Name)
                } else {
                    Family::Serif
                };
                Attrs::new().family(fam).weight(Weight::NORMAL)
            }
            FontStyleKind::SansBold => {
                let fam = if is_cjk {
                    self.sans_cjk_family.as_deref().map_or(Family::SansSerif, Family::Name)
                } else {
                    self.sans_latin_family.as_deref().map_or(Family::SansSerif, Family::Name)
                };
                Attrs::new().family(fam).weight(Weight::BOLD)
            }
            FontStyleKind::SansRegular => {
                let fam = if is_cjk {
                    self.sans_cjk_family.as_deref().map_or(Family::SansSerif, Family::Name)
                } else {
                    self.sans_latin_family.as_deref().map_or(Family::SansSerif, Family::Name)
                };
                Attrs::new().family(fam).weight(Weight::NORMAL)
            }
        }
    }

    pub fn get_or_rasterize(
        &mut self,
        text: &str,
        target_px: f32,
        style: FontStyleKind,
    ) -> AtlasGlyph {
        let bucket_px = pick_bucket_px(target_px);
        let key = GlyphLookupKey {
            ch_hash: fnv1a_str(text),
            bucket_px,
            style,
        };
        if let Some(entry) = self.cache.get(&key) {
            return *entry;
        }

        let bpx = bucket_px as f32;
        let metrics = Metrics::new(bpx, bpx * 1.25);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(&mut self.font_system, Some(bpx * 4.0), Some(bpx * 2.0));
        let is_cjk = text.chars().any(|c| {
            let u = c as u32;
            (0x3000..=0x9FFF).contains(&u) || (0xAC00..=0xD7AF).contains(&u) || (0xF900..=0xFAFF).contains(&u)
        });
        let serif_fam = self.serif_cjk_family.clone();
        let sans_fam = self.sans_cjk_family.clone();
        let latin_fam = self.sans_latin_family.clone();
        let attrs = match style {
            FontStyleKind::SerifBold => {
                let fam = if is_cjk { serif_fam.as_deref().map_or(Family::Serif, Family::Name) } else { Family::Serif };
                Attrs::new().family(fam).weight(Weight::BOLD)
            }
            FontStyleKind::SerifRegular => {
                let fam = if is_cjk { serif_fam.as_deref().map_or(Family::Serif, Family::Name) } else { Family::Serif };
                Attrs::new().family(fam).weight(Weight::NORMAL)
            }
            FontStyleKind::SansBold => {
                let fam = if is_cjk { sans_fam.as_deref().map_or(Family::SansSerif, Family::Name) } else { latin_fam.as_deref().map_or(Family::SansSerif, Family::Name) };
                Attrs::new().family(fam).weight(Weight::BOLD)
            }
            FontStyleKind::SansRegular => {
                let fam = if is_cjk { sans_fam.as_deref().map_or(Family::SansSerif, Family::Name) } else { latin_fam.as_deref().map_or(Family::SansSerif, Family::Name) };
                Attrs::new().family(fam).weight(Weight::NORMAL)
            }
        };
        buffer.set_text(&mut self.font_system, text, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut advance = bpx * 0.55;
        let mut physical_key: Option<CacheKey> = None;

        if let Some(run) = buffer.layout_runs().next() {
            if let Some(glyph) = run.glyphs.first() {
                advance = glyph.w.max(bpx * 0.22);
                let phys = glyph.physical((0.0, 0.0), 1.0);
                physical_key = Some(phys.cache_key);
            }
        }

        let mut entry = AtlasGlyph {
            u0: 0.0,
            v0: 0.0,
            u1: 0.0,
            v1: 0.0,
            left: 0.0,
            top: 0.0,
            width: 0.0,
            height: 0.0,
            advance,
            bucket_px: bpx,
        };

        if let Some(ck) = physical_key {
            if let Some(img) = self.swash_cache.get_image_uncached(&mut self.font_system, ck) {
                let w = img.placement.width;
                let h = img.placement.height;
                if w > 0 && h > 0 && w < ATLAS_SIZE - 8 && h < ATLAS_SIZE - 8 {
                    let pad = 2u32;
                    let alloc_w = w + pad * 2;
                    let alloc_h = h + pad * 2;
                    if self.cursor_x + alloc_w >= ATLAS_SIZE {
                        self.cursor_x = 2;
                        self.cursor_y += self.row_h + 2;
                        self.row_h = 0;
                    }
                    if self.cursor_y + alloc_h >= ATLAS_SIZE {
                        self.clear();
                    }

                    let ax = self.cursor_x + pad;
                    let ay = self.cursor_y + pad;

                    for row in 0..h {
                        let dst_off = ((ay + row) * ATLAS_SIZE + ax) as usize;
                        match img.content {
                            SwashContent::Mask => {
                                let src_off = (row * w) as usize;
                                self.data[dst_off..dst_off + w as usize]
                                    .copy_from_slice(&img.data[src_off..src_off + w as usize]);
                            }
                            SwashContent::SubpixelMask | SwashContent::Color => {
                                for col in 0..w {
                                    let si = ((row * w + col) * 4) as usize;
                                    let val = if img.content == SwashContent::Color {
                                        img.data[si + 3]
                                    } else {
                                        ((img.data[si] as u16 + img.data[si + 1] as u16 + img.data[si + 2] as u16) / 3) as u8
                                    };
                                    self.data[dst_off + col as usize] = val;
                                }
                            }
                        }
                    }

                    self.dirty = true;
                    self.dirty_min_y = self.dirty_min_y.min(self.cursor_y);
                    self.dirty_max_y = self.dirty_max_y.max(ay + h + pad);

                    self.cursor_x += alloc_w;
                    self.row_h = self.row_h.max(alloc_h);

                    let inv = 1.0 / ATLAS_SIZE as f32;
                    entry.u0 = ax as f32 * inv;
                    entry.v0 = ay as f32 * inv;
                    entry.u1 = (ax + w) as f32 * inv;
                    entry.v1 = (ay + h) as f32 * inv;
                    entry.left = img.placement.left as f32;
                    entry.top = img.placement.top as f32;
                    entry.width = w as f32;
                    entry.height = h as f32;
                }
            }
        }

        self.cache.insert(key, entry);
        entry
    }

    pub fn measure_word(&mut self, text: &str, font_px: f32, style: FontStyleKind, vertical: bool) -> (f32, f32) {
        if text.trim().is_empty() {
            return (font_px * 0.28, font_px * 1.1);
        }
        if vertical {
            let mut total_h = 0.0_f32;
            let mut max_w = font_px * 0.85;
            for ch in text.chars() {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                let g = self.get_or_rasterize(s, font_px, style);
                let scale = font_px / g.bucket_px;
                let adv = g.advance * scale;
                total_h += font_px * 1.04;
                max_w = max_w.max(adv * 1.05);
            }
            (max_w, total_h.max(font_px))
        } else {
            let mut total_w = 0.0_f32;
            for ch in text.chars() {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                let g = self.get_or_rasterize(s, font_px, style);
                let scale = font_px / g.bucket_px;
                total_w += g.advance * scale;
            }
            (total_w.max(font_px * 0.4), font_px * 1.18)
        }
    }
}
