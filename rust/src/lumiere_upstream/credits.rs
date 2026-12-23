// End-card behavior adapted from Folia's Lumière credits and credits-layer timelines
// (chthollyphile, AGPL-3.0-only). All content below comes from actual lyric metadata.
use super::{
    compat::{Font, Size, Typography}, core::{Line, Lyrics, Theme, Word},
    decor, field, glyphs::{Batch, Mark, Sprite}, gpu, profiles::Type,
    text::{Light, glyph_line, slots::{Region, smooth}, window::{Decay, Setup, Window}},
    transitions, tuning::Tuning,
};

fn label(value: Option<&String>) -> &str { value.map_or("", |v| v.trim()) }
pub(super) fn has_metadata(song: &Lyrics) -> bool {
    !label(song.title.as_ref()).is_empty() || !label(song.artist.as_ref()).is_empty()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub elapsed: f64,
    pub lyric_alpha: f32,
    pub lyric_blur: f32,
    pub poster_alpha: f32,
    scale: f32,
}

pub(super) fn frame(time: f64, lyric_end: Option<f64>, lyrics: &Lyrics) -> Option<Frame> {
    let elapsed = time - lyric_end?;
    if elapsed <= 0.0 || !has_metadata(lyrics) { return None; }
    let exit = smooth((elapsed / 1.6) as f32);
    let enter = smooth(((elapsed - 0.5) / 1.4) as f32);
    Some(Frame { elapsed, lyric_alpha: 1.0 - exit, lyric_blur: exit * 10.0,
        poster_alpha: enter, scale: 0.985 + 0.015 * enter })
}

const TITLE_START: f64 = 1.5;
fn title_line(text: &str) -> Line {
    // Array.from in JS counts Unicode code points, not UTF-8 bytes / UTF-16 surrogates.
    let count = text.chars().count();
    let step = 0.14_f64.min(2.4 / count.max(1) as f64);
    let words = text.chars().enumerate().map(|(i, c)| Word {
        text: c.to_string(), start: TITLE_START + i as f64 * step, end: TITLE_START + (i+1) as f64 * step,
    }).collect();
    Line { words, start: TITLE_START, end: TITLE_START + count as f64 * step + 0.6,
        text: text.to_owned(), ..Line::default() }
}

fn artist_delay(title: Option<&Line>) -> f64 {
    0.9 + title.map_or(0.0, |line| line.end - 1.2)
}

// Shape once. Wrap at whitespace when it fits, otherwise at grapheme boundaries.
// Positions, line width and tracking are in the same logical pixels as the title window.
fn artist_label(artist: &str, size: Size, font: Font) -> Vec<Sprite> {
    let mut sprites = Vec::new();
    let px = 13_f32.max(size.height * 0.028);
    let layout = glyph_line::build(&artist.to_uppercase(), px, 0.32, font);
    let glyphs = &layout.graphemes;
    let mut rows = Vec::new();
    let mut from = 0;
    while from < glyphs.len() {
        let mut end = from + 1;
        let mut space = None;
        while end < glyphs.len() && glyphs[end].char_x + glyphs[end].char_width - glyphs[from].char_x <= size.width * 0.6 {
            if glyphs[end].blank { space = Some(end); }
            end += 1;
        }
        if end < glyphs.len() && let Some(at) = space { end = at; }
        rows.push(from..end);
        from = end;
        while from < glyphs.len() && glyphs[from].blank { from += 1; }
    }
    for (i, row) in rows.iter().enumerate() {
        let first = glyphs[row.start].char_x;
        let last = &glyphs[row.end - 1];
        let left = 0.5 * (size.width - (last.char_x + last.char_width - first));
        let y = size.height * 0.35 + (i as f32 - (rows.len() as f32 - 1.0) * 0.5) * px * 1.3;
        for g in &glyphs[row.clone()] {
            if g.blank { continue; }
            for p in &layout.glyphs[g.glyphs.clone()] {
                sprites.push(Sprite {
                    mark: Mark::Glyph { glyph: p.glyph, size: px, outline: 0.0, max_scale: 3.0 },
                    anchor: [left + g.char_x - first + 0.5 * g.char_width, y], pen: p.pen,
                    axes: [1.0, 0.0, 0.0, 1.0], color: [1.0; 4],
                });
            }
        }
    }
    sprites
}

pub(super) struct Poster {
    size: Size,
    typography: u64,
    title: Option<(Line, Window)>,
    artist: Vec<Sprite>,
    detail_delay: f64,
    batch: Batch,
    geometry: Option<(Vec<u8>, Vec<u8>)>,
    split: [u32; 2],
}

impl Poster {
    pub fn new(size: Size, typography: Typography, song: &Lyrics) -> Self {
        let aspect = size.width / size.height;
        let title = label(song.title.as_ref());
        let title = (!title.is_empty()).then(|| {
            let line = title_line(title);
            let setup = Setup { font: typography.font(Font { weight: cosmic_text::Weight::SEMIBOLD, ..Font::DEFAULT }),
                spacing: 0.06, drift: 0.0, keywords: vec![], width: size.width, height: size.height,
                region: Region { cx: 0.5 * aspect, cy: 0.49, w: 0.6 * aspect, h: 0.2 },
                hero_px: 0.1 * size.height, neighbors: 1, decay: Decay { strength: 0.0, delay: 1.0 },
                always_fly: false, seed: "lumiere:credits:title".into() };
            let window = Window::new(setup, std::slice::from_ref(&line), vec![Type::Horizontal]);
            (line, window)
        });
        let detail_delay = artist_delay(title.as_ref().map(|(l, _)| l));
        let artist = artist_label(label(song.artist.as_ref()), size,
            typography.font(Font { weight: cosmic_text::Weight::MEDIUM, ..Font::DEFAULT }));
        let (lines, particles, split) = decor::credits_mesh(aspect, Tuning::DEFAULT);
        Self { size, typography: typography.fingerprint(), title, artist, detail_delay,
            batch: Batch::default(), geometry: Some((lines, particles)), split }
    }

    pub fn matches(&self, size: Size, typography: Typography) -> bool {
        self.size == size && self.typography == typography.fingerprint()
    }

    pub fn layer(&mut self, close: Frame, theme: &Theme, tuning: Tuning) -> gpu::Layer {
        let time = close.elapsed;
        let rise = smooth(((time - 0.6) / 1.6) as f32);
        let view = field::credits(self.size, theme, tuning, time as f32, rise);
        let [r, g, b] = view.palette.lit;
        {
            let mut out = self.batch.lock(); out.clear();
            let light = Light { beams: &view.beams[..2], light: view.palette.light, lit: view.palette.lit,
                unlit: view.palette.unlit, unlit_alpha: tuning.unlit_opacity,
                intensity: smooth(((time - 0.4) / 0.8) as f32), exit: 1.0,
                hide_trails: tuning.hide_trails, camera: &view.camera, height: self.size.height };
            if let Some((line, window)) = &mut self.title {
                window.paint(std::slice::from_ref(line), time, &light, &mut out);
            }
            let alpha = smooth(((time - self.detail_delay) / 1.4) as f32) * 0.9;
            if alpha > 0.0 {
                out.extend(self.artist.iter().map(|s| Sprite { color: [r, g, b, alpha], ..*s }));
            }
        }
        let (lines, particles) = self.geometry.take().map_or((None,None), |(l,p)| (Some(l),Some(p)));
        let bytes = field::pack(&view);
        let decor = decor::credits_uniform(rise);
        gpu::Layer {
            pass: gpu::Pass { bytes, decor, lines, particles, split: self.split, bloom: tuning.bloom,
                text_bloom: tuning.text_bloom, glyphs: self.batch.clone(), echo: 0,
                text_only: tuning.text_only, base: view.base, graphics_scale: tuning.graphics_scale(), slot: 2 },
            front: gpu::FrontPass { bytes, decor, particles: None },
            frame: transitions::Frame { index: 2, alpha: close.poster_alpha, scale: close.scale, blur: 0.0, light: 1.0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lumiere_upstream::program::Program;

    #[test]
    fn real_metadata_and_final_render_end_gate_closing_even_after_seeking() {
        let mut l = Lyrics { title: Some("  ".into()), ..Lyrics::default() };
        assert!(frame(101., Some(99.), &l).is_none());
        l.artist = Some("artist".into());
        assert!(frame(101., None, &l).is_none());
        assert!(frame(99., Some(99.), &l).is_none());
        let f = frame(99.25, Some(99.), &l).unwrap();
        assert!(f.lyric_alpha < 1.0 && f.lyric_blur > 0.0);
        assert_eq!(f.poster_alpha, 0.0);
        let f = frame(101., Some(99.), &l).unwrap();
        assert_eq!((f.lyric_alpha, f.lyric_blur, f.poster_alpha, f.scale), (0.,10.,1.,1.));
        assert!(frame(1., Some(99.), &l).is_none());
    }

    #[test]
    fn title_codepoint_timing_and_delayed_artist_match_the_original() {
        let t = title_line("A🙂歌");
        assert_eq!(t.words.len(), 3);
        assert_eq!(t.words[0].start, 1.5);
        assert!((t.words[2].end - 1.92).abs() < 1e-9);
        assert!((artist_delay(Some(&t)) - 2.22).abs() < 1e-9);
        assert_eq!(artist_delay(None), 0.9);
        assert!((title_line(&"A".repeat(100)).words.last().unwrap().end - 3.9).abs() < 1e-9);
    }

    #[test]
    fn short_songs_keep_the_original_opening_and_use_structured_lyric_end() {
        for n in 1..=2 {
            let lines = (0..n).map(|i| Line { text: "a".into(), start: i as f64, end: i as f64 + 1.,
                ..Line::default() }).collect();
            let lyrics = Lyrics { lines, ..Lyrics::default() };
            let p = Program::compile(&lyrics, "", false);
            assert!(p.spans[0].opening);
            assert_eq!(p.seed, "lumiere");
            let expected_end = folia_lyrics::structure_lines(&lyrics.lines).iter().map(|l| l.render_end).reduce(f64::max);
            assert_eq!(p.lyric_end, expected_end);
        }
        assert_eq!(Program::compile(&Lyrics::default(), "", false).lyric_end, None);
    }
}
