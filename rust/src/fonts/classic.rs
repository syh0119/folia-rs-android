//! Shape one animated word box as a whole (the Web uses an independently transformed span).
//! Layouts contain glyph identities, never texture coordinates: atlas eviction cannot stale them.
use super::{AtlasGlyph, GlyphAtlas};
use cosmic_text::{Attrs, Buffer, CacheKey, Family, Metrics, PhysicalGlyph, Shaping, Weight, Wrap};
use std::{collections::HashMap, sync::Arc};

pub(crate) const EM: f32 = 72.0;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct TextStyle { pub serif: bool, pub bold: bool, pub rtl: bool }

pub(crate) struct WordShape {
    pub width: f32,
    /// Baseline in pixels relative to the centre of the CSS line box at EM.
    pub baseline: f32,
    pub glyphs: Vec<PhysicalGlyph>,
}

type DisplayWords = Arc<[(folia_core::Word, Option<[f32; 4]>)]>;

#[derive(Default)]
pub(super) struct ClassicFontCache {
    words: HashMap<TextStyle, HashMap<String, Arc<WordShape>>>,
    lines: HashMap<(u64, usize), DisplayWords>,
    pub(super) glyphs: HashMap<CacheKey, AtlasGlyph>,
    clear_next_frame: bool,
}

impl ClassicFontCache {
    pub(super) fn on_clear(&mut self) {
        self.glyphs.clear();
        self.clear_next_frame = false;
    }
}

impl GlyphAtlas {
    pub(crate) fn classic_display_words(&mut self, revision: u64, index: usize, line: &folia_core::Line,
        color_for: impl Fn(&str) -> Option<[f32; 4]>) -> DisplayWords {
        let key = (revision, index);
        if let Some(words) = self.classic.lines.get(&key) { return Arc::clone(words); }
        let words: Arc<[_]> = folia_lyrics::display_words(line, &folia_lyrics::layout_units(line, true))
            .into_iter().map(|word| { let color = color_for(&word.text); (word, color) }).collect();
        if self.classic.lines.len() >= 32 { self.classic.lines.clear(); }
        self.classic.lines.insert(key, Arc::clone(&words));
        words
    }

    pub(crate) fn begin_classic_frame(&mut self) {
        if self.classic.clear_next_frame { self.clear(); }
    }

    pub(crate) fn classic_word(&mut self, text: &str, style: TextStyle) -> Arc<WordShape> {
        if let Some(shape) = self.classic.words.get(&style).and_then(|m| m.get(text)) {
            return Arc::clone(shape);
        }
        let cjk = text.chars().any(|c| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x323AF));
        let family = if style.serif {
            let prefer: &[&str] = if cjk { &["Noto Serif CJK SC", "SimSun", "Noto Serif CJK JP", "Noto Serif"] }
                else { &["Noto Serif", "Times New Roman", "Oplus Serif"] };
            prefer.iter().copied().find(|wanted| self.font_system.db().faces().any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(wanted))))
                .map_or(Family::Serif, Family::Name)
        } else {
            let known = if cjk { &self.sans_cjk_family } else { &self.sans_latin_family };
            known.as_deref().map_or(Family::SansSerif, Family::Name)
        };
        let attrs = Attrs::new().family(family).weight(if style.bold { Weight::BOLD } else { Weight::NORMAL });
        // CSS direction is inherited from the lyric paragraph. An invisible strong mark
        // gives cosmic-text that same base direction without reversing text or numbers.
        let marker = if style.rtl { '\u{200f}' } else { '\u{200e}' };
        let value = format!("{marker}{}", text.split_whitespace().collect::<Vec<_>>().join(" "));
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(EM, EM * 1.22));
        buffer.set_wrap(&mut self.font_system, Wrap::None);
        buffer.set_size(&mut self.font_system, None, None);
        buffer.set_text(&mut self.font_system, &value, &attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);
        let shape = Arc::new(buffer.layout_runs().next().map_or_else(
            || WordShape { width: 0.0, baseline: 0.0, glyphs: Vec::new() },
            |run| WordShape {
                width: run.line_w,
                baseline: run.line_y - run.line_top - run.line_height * 0.5,
                glyphs: run.glyphs.iter().filter(|g| g.end > marker.len_utf8()).map(|g| g.physical((0.0, 0.0), 1.0)).collect(),
            },
        ));
        let cache = self.classic.words.entry(style).or_default();
        if cache.len() >= 256 { cache.clear(); }
        if text.len() <= 4096 { cache.insert(text.to_owned(), Arc::clone(&shape)); }
        shape
    }

    pub(crate) fn classic_glyph(&mut self, key: CacheKey) -> Option<AtlasGlyph> {
        if let Some(entry) = self.classic.glyphs.get(&key) { return Some(*entry); }
        let Some(entry) = self.rasterize_key(Some(key), EM, 0.0, true) else {
            self.classic.clear_next_frame = true;
            return None;
        };
        self.classic.glyphs.insert(key, entry);
        Some(entry)
    }
}
