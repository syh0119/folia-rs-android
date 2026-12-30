use std::collections::HashMap;
use std::path::Path;

#[path = "fonts/classic.rs"]
pub(crate) mod classic;
#[path = "fonts/shadow.rs"]
pub(crate) mod shadow;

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
    /// Rounded collage lettering, aligned to the Canvas middle baseline.
    RoundedBold,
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
    /// Baseline relative to the centre of the line box for get_or_rasterize.
    /// Pre-shaped runs already carry this offset in their own layout.
    pub baseline: f32,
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
    classic: classic::ClassicFontCache,
    shaped_cache: HashMap<CacheKey, AtlasGlyph>,
    serif_cjk_family: Option<String>,
    sans_cjk_family: Option<String>,
    sans_latin_family: Option<String>,
    rounded_family: Option<&'static str>,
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
    pub fn new() -> Self { Self::with_font_profile(false) }

    /// The migrated styles were laid out for the host port's font set/generic families.
    /// Classic/Sonnet continue to use the wider script fallback set of this library.
    pub fn for_migrated_styles() -> Self { Self::with_font_profile(true) }

    /// Changing renderer families invalidates both CPU UVs and the GPU's shared R8 texture.
    pub fn switch_style_family(&mut self, imported: bool) {
        let generation = self.epoch.wrapping_add(1);
        *self = Self::with_font_profile(imported);
        self.epoch = generation;
        self.dirty = true;
        self.dirty_min_y = 0;
        self.dirty_max_y = ATLAS_SIZE;
    }

    fn with_font_profile(imported: bool) -> Self {
        let mut db = fontdb::Database::new();
        let candidates = [
            #[cfg(windows)]
            ("C:/Windows/Fonts/msyh.ttc", true),
            #[cfg(windows)]
            ("C:/Windows/Fonts/msyhbd.ttc", true),
            #[cfg(windows)]
            ("C:/Windows/Fonts/msyhl.ttc", true),
            #[cfg(windows)]
            ("C:/Windows/Fonts/simsun.ttc", true),
            #[cfg(windows)]
            ("C:/Windows/Fonts/segoeui.ttf", true),
            #[cfg(windows)]
            ("C:/Windows/Fonts/segoeuib.ttf", false),
            #[cfg(windows)]
            ("C:/Windows/Fonts/times.ttf", false),
            #[cfg(windows)]
            ("C:/Windows/Fonts/timesbd.ttf", false),
            #[cfg(windows)]
            ("C:/Windows/Fonts/seguiemj.ttf", false),
            ("/system/fonts/NotoSansCJK-Regular.ttc", true),
            ("/system/fonts/NotoSansCJK-Bold.ttc", false),
            ("/system/fonts/SysSans-Hans-Regular.ttf", true),
            ("/system/fonts/SourceSansPro-Bold.ttf", true),
            ("/system/fonts/SourceSansPro-Regular.ttf", true),
            ("/system/fonts/DroidSans-Bold.ttf", true),
            ("/system/fonts/Roboto-Regular.ttf", true),
            ("/system/fonts/NotoSerifCJK-Regular.ttc", true),
            ("/system/fonts/NotoSerifCJK-Bold.ttc", false),
            ("/system/fonts/NotoSerif-Bold.ttf", true),
            ("/system/fonts/NotoSerif-Regular.ttf", true),
            ("/system/fonts/Oplus-Serif.ttf", true),
            ("/system/fonts/Roboto-Bold.ttf", false),
            ("/system/fonts/NotoSansArabic-Regular.ttf", false),
            ("/system/fonts/NotoNaskhArabic-Regular.ttf", false),
            ("/system/fonts/NotoNaskhArabicUI-Regular.ttf", false),
            ("/system/fonts/NotoSansHebrew-Regular.ttf", false),
            ("/system/fonts/NotoSansDevanagari-Regular.ttf", false),
            ("/system/fonts/NotoSansThai-Regular.ttf", false),
            ("/system/fonts/NotoColorEmoji.ttf", false),
        ];
        for (path, in_original_style_font_set) in candidates {
            if imported && !in_original_style_font_set { continue; }
            if Path::new(path).exists() {
                let _ = db.load_font_file(path);
            }
        }
        // The Hanabi collage uses a different family stack from the song.
        // Keep the optional Windows face out of the Classic/Sonnet profile.
        #[cfg(windows)]
        if imported {
            let _ = db.load_font_file("C:/Windows/Fonts/YuGothB.ttc");
        }
        // Fallback scan if empty
        if db.is_empty() {
            db.load_fonts_dir("/system/fonts");
            #[cfg(not(target_os = "android"))]
            db.load_system_fonts();
        }

        let rounded_family = [
            "M PLUS Rounded 1c", "Zen Maru Gothic", "Kosugi Maru",
            "Hiragino Maru Gothic ProN", "Arial Rounded MT Bold", "Yu Gothic UI",
            "Meiryo UI", "Microsoft YaHei UI",
        ].into_iter().find(|name| {
            db.faces().any(|face| face.families.iter().any(|(s, _)| s == name))
        });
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
            "FontSystem loaded {} faces (sans_cjk={:?}, sans_latin={:?})",
            db.len(),
            sans_cjk_family,
            sans_latin_family
        );

        if imported {
            let first_family = db
                .faces()
                .next()
                .and_then(|f| f.families.first().map(|(n, _)| n.clone()));
            if let Some(ref fam) = serif_cjk_family
                .as_ref()
                .or(sans_latin_family.as_ref())
                .or(sans_cjk_family.as_ref())
                .or(first_family.as_ref())
            {
                db.set_serif_family(*fam);
            }
            if let Some(ref fam) = sans_latin_family
                .as_ref()
                .or(sans_cjk_family.as_ref())
                .or(serif_cjk_family.as_ref())
                .or(first_family.as_ref())
            {
                db.set_sans_serif_family(*fam);
            }
            if let Some(ref fam) = sans_latin_family
                .as_ref()
                .or(first_family.as_ref())
            {
                db.set_monospace_family(*fam);
            }
        }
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
            classic: classic::ClassicFontCache::default(),
            shaped_cache: HashMap::with_capacity(512),
            serif_cjk_family,
            sans_cjk_family,
            sans_latin_family,
            rounded_family,
        }
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
        self.cursor_x = 2;
        self.cursor_y = 2;
        self.row_h = 0;
        self.cache.clear();
        self.classic.on_clear();
        self.epoch = self.epoch.wrapping_add(1);
        self.shaped_cache.clear();
        self.dirty = true;
        self.dirty_min_y = 0;
        self.dirty_max_y = ATLAS_SIZE;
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
        let serif = matches!(style, FontStyleKind::SerifBold | FontStyleKind::SerifRegular);
        let family = match (serif, is_cjk) {
            (true, true) => self.serif_cjk_family.as_deref().map_or(Family::Serif, Family::Name),
            (true, false) => Family::Serif,
            (false, true) => self.sans_cjk_family.as_deref().map_or(Family::SansSerif, Family::Name),
            (false, false) => self.sans_latin_family.as_deref().map_or(Family::SansSerif, Family::Name),
        };
        let family = match (style, self.rounded_family) {
            (FontStyleKind::RoundedBold, Some(name)) => Family::Name(name),
            _ => family,
        };
        let weight = match style {
            FontStyleKind::SansBold | FontStyleKind::SerifBold | FontStyleKind::RoundedBold => Weight::BOLD,
            FontStyleKind::SansRegular | FontStyleKind::SerifRegular => Weight::NORMAL,
        };
        let attrs = Attrs::new()
            .family(family)
            .weight(weight);
        buffer.set_text(&mut self.font_system, text, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut advance = bpx * 0.55;
        let mut baseline = 0.0;
        let mut physical_key: Option<CacheKey> = None;

        if let Some(run) = buffer.layout_runs().next() {
            if let Some(glyph) = run.glyphs.first() {
                advance = glyph.w.max(bpx * 0.22);
                baseline = run.line_y - run.line_top - run.line_height * 0.5;
                let phys = glyph.physical((0.0, 0.0), 1.0);
                physical_key = Some(phys.cache_key);
            }
        }

        let mut entry = self.rasterize_key(physical_key, bpx, advance, false).expect("legacy atlas permits eviction");
        if style == FontStyleKind::RoundedBold {
            // The centre of a line box includes leading. Approximate Canvas
            // 'middle' from the selected face, falling back for missing metrics.
            if let Some(font) = physical_key.and_then(|k| self.font_system.get_font(k.font_id)) {
                let x_height = font.as_swash().metrics(&[]).scale(bpx).x_height;
                if x_height > 0.0 {
                    baseline = x_height * 0.5;
                }
            }
        }
        entry.baseline = baseline;
        self.cache.insert(key, entry);
        entry
    }

    fn rasterize_key(&mut self, physical_key: Option<CacheKey>, bpx: f32, advance: f32, defer_clear: bool) -> Option<AtlasGlyph> {
        let mut entry = AtlasGlyph {
            u0: 0.0,
            v0: 0.0,
            u1: 0.0,
            v1: 0.0,
            left: 0.0,
            top: 0.0,
            baseline: 0.0,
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
                        // Don't invalidate a glyph already referenced by this Classic draw list.
                        if defer_clear { return None; }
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

        Some(entry)
    }
    /// The built-in sans stack puts CJK families before the Latin fallback.
    pub(crate) fn theme_sans_family(&self) -> Option<&str> {
        self.sans_cjk_family.as_deref().or(self.sans_latin_family.as_deref())
    }

    pub fn family_for(&self, text: &str, serif: bool) -> Family<'_> {
        let is_cjk = text.chars().any(|c| {
            let u = c as u32;
            (0x3000..=0x9FFF).contains(&u)
                || (0xAC00..=0xD7AF).contains(&u)
                || (0xF900..=0xFAFF).contains(&u)
        });
        if serif {
            if is_cjk {
                self.serif_cjk_family
                    .as_deref()
                    .map_or(Family::Serif, Family::Name)
            } else {
                Family::Serif
            }
        } else if is_cjk {
            self.sans_cjk_family
                .as_deref()
                .map_or(Family::SansSerif, Family::Name)
        } else {
            self.sans_latin_family
                .as_deref()
                .map_or(Family::SansSerif, Family::Name)
        }
    }

    /// Preserve the glyph identity produced by cosmic-text rather than shaping a single scalar.
    pub fn rasterize_cache_key(&mut self, key: CacheKey) -> AtlasGlyph {
        if let Some(&g) = self.shaped_cache.get(&key) { return g; }
        let entry = self.rasterize_key(Some(key), f32::from_bits(key.font_size_bits), 0.0, false)
            .expect("this shaping path permits atlas eviction");
        self.shaped_cache.insert(key, entry);
        entry
    }
}
