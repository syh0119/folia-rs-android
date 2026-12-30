//! 米偌 · Folia 0.8.6. A single page keyed by the original row and song.
pub(crate) mod colors;
mod math;
mod paper;
mod pen;
use crate::{
    fonts::GlyphAtlas,
    nebbia_upstream::{Ink, start_stroke_load},
    stage::{Frame, Text, timeline},
};
use cosmic_text::{Attrs, CacheKeyFlags, Family, Style};
use glam::{Vec3, vec2};
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;
struct Letter {
    text: Text,
    x: f32,
    s: String,
    start: f64,
    duration: f64,
    color: Vec3,
    decision: Option<Option<Arc<Ink>>>,
}
struct Page {
    key: (u64, usize, bool),
    labels: [Text; 4],
    letters: Vec<Letter>,
    width: f32,
    caption: Option<Text>,
    motion: Vec<f64>,
    start: f64,
}
#[derive(Default)]
pub struct Miro {
    page: Option<Page>,
    pen: pen::Pen,
    #[cfg(test)]
    pub(crate) force_fade: bool,
}

// The Android font set may have no italic face, and Georgia Italic lacks CJK.
// Keep native italics when available, otherwise slant the regular serif glyphs.
fn italic_text(atlas: &mut GlyphAtlas, text: &str, family: Family<'_>) -> Text {
    let attrs = Attrs::new().family(family).style(Style::Italic);
    if !atlas.font_system.get_font_matches(&attrs).is_empty() {
        let shaped = Text::shape(atlas, text, family, 400, true);
        if !shaped.glyphs.is_empty() && shaped.glyphs.iter().all(|g| g.key.glyph_id != 0) {
            return shaped;
        }
    }
    let mut shaped = Text::new(atlas, text, true, 400);
    for glyph in &mut shaped.glyphs {
        glyph.key.flags.insert(CacheKeyFlags::FAKE_ITALIC);
    }
    shaped
}

fn prepare(f: &mut Frame<'_>, index: Option<usize>, key: (u64, usize, bool)) -> Page {
    let src = &f.song.source;
    #[cfg(windows)]
    if !f
        .atlas
        .font_system
        .db()
        .faces()
        .any(|v| v.families.iter().any(|(name, _)| name == "Georgia"))
    {
        let _ = f
            .atlas
            .font_system
            .db_mut()
            .load_font_file("C:/Windows/Fonts/georgiai.ttf");
    }
    let italic = if cfg!(windows) {
        Family::Name("Georgia")
    } else {
        Family::Serif
    };
    let labels = [
        Text::shape(f.atlas, "FOLIA   /   MIRO", Family::SansSerif, 500, false),
        Text::shape(
            f.atlas,
            src.title.as_deref().unwrap_or(""),
            Family::SansSerif,
            500,
            false,
        ),
        italic_text(f.atlas, &format!("{:02}", key.1), italic),
        Text::shape(
            f.atlas,
            src.artist.as_deref().unwrap_or(""),
            Family::SansSerif,
            400,
            false,
        ),
    ];
    let mut page = Page {
        key,
        labels,
        letters: Vec::new(),
        width: 0.,
        caption: None,
        motion: vec![],
        start: 0.,
    };
    let Some(i) = index else { return page };
    let l = &src.lines[i];
    let data = f.song.source_timing.get(i);
    let next = data
        .and_then(|d| d.next)
        .or_else(|| src.lines.get(i + 1).map(|l| l.start))
        .unwrap_or(f64::INFINITY);
    page.start = l.start;
    page.motion = math::page(l.start, l.end, next);
    page.caption = l
        .translation
        .as_deref()
        .map(str::trim)
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .map(|s| italic_text(f.atlas, s, italic));
    let cues = timeline(f.song, i, f.palette.primary);
    let timed = data.map_or(src.word_timed, |d| !d.syllables.is_empty());
    let colors = colors::colors(&l.text, &f.song.classic_word_colors, f.palette.primary);
    let family = if cfg!(windows) {
        Family::Name("SimSun")
    } else {
        Family::Serif
    };
    for (j, s) in l.text.graphemes(true).enumerate() {
        let cue = cues[j];
        let window = math::writing(
            l.start,
            l.end,
            next,
            cues.len() as f64,
            j as f64,
            timed,
            cue.start,
            cue.end,
        );
        let text = Text::shape(f.atlas, s, family, 400, false);
        let x = page.width;
        page.width += text.width + 0.065;
        page.letters.push(Letter {
            text,
            x,
            s: s.into(),
            start: window[0],
            duration: window[1],
            color: colors[j],
            decision: None,
        });
    }
    page
}

pub(crate) fn active_line_index(song: &crate::lyrics::LyricSong, t: f64) -> Option<usize> {
    let lines = &song.source.lines;
    let n = lines.partition_point(|l| l.start <= t);
    let row = if song.row_starts.is_empty() {
        n
    } else {
        song.row_starts.partition_point(|&v| v <= t)
    };
    n.checked_sub(1)
        .filter(|&i| song.source_timing.get(i).is_none_or(|d| d.index + 1 == row))
}

impl Miro {
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        start_stroke_load();
        if !f.song.miro_transparent {
            paper::draw(f);
        }
        let t = f.seconds();
        let index = active_line_index(f.song, t);
        let row = if f.song.row_starts.is_empty() {
            f.song.source.lines.partition_point(|l| l.start <= t)
        } else {
            f.song.row_starts.partition_point(|&v| v <= t)
        };
        let key = (f.song.revision, row, f.options.daylight);
        if self.page.as_ref().is_none_or(|p| p.key != key) {
            self.page = Some(prepare(f, index, key));
        }
        let Some(page) = self.page.as_mut() else {
            return;
        };
        let [w, h] = f.size.to_array();
        let small = (w / 85.).min(h / 46.);
        let m = w * 0.054;
        let ink = f.palette.primary;
        for (label, (x, y, px, width, align, space)) in page.labels.iter().zip([
            (m, h * 0.076, small, w * 0.36, 0., 0.15),
            (w - m, h * 0.076, small, w * 0.48, 1., 0.15),
            (m, h * 0.92, small * 1.3, w, 0., 0.),
            (m + small * 10., h * 0.92, small * 1.15, w * 0.64, 0., 0.),
        ]) {
            label.label(f, vec2(x, y), px, width, align, space, ink, 1.);
        }
        for (x, y, width, a) in [
            (w * 0.5, h * 0.122, w - 2. * m, 0.2),
            (m + small * 6., h * 0.92, small * 4., 1.),
        ] {
            f.rect(vec2(x, y + 0.5), vec2(width, 1.), 0., ink, a);
        }
        let p = &page.motion;
        if p.is_empty() || t >= p[0] {
            return;
        }
        let dt = t - page.start;
        let ease = |x: f64| 0.5 - 0.5 * (std::f64::consts::PI * x.clamp(0., 1.)).cos();
        let opacity = (ease(dt / p[1]) * ease((p[0] - t) / p[2])) as f32;
        if opacity <= 0. {
            return;
        }
        let lift = 24. * (1. - (dt * 3.).clamp(0., 1.)).powi(3) as f32;
        let z = 0.94 + 0.1 * (dt / p[3]).clamp(0., 1.) as f32;
        let size = (h * 0.23)
            .min(h * 0.136 * f.options.font_scale)
            .min(w * 0.84 / page.width.max(1.));
        let sub = page.caption.as_ref().filter(|_| f.options.translation);
        let center = vec2(
            w * 0.5,
            h * ((if sub.is_some() { 0.475 } else { 0.5 }) + lift / 900.),
        );
        let px = size * z;
        for l in &mut page.letters {
            if t < l.start {
                continue;
            }
            let progress = ((t - l.start) / l.duration).min(1.) as f32;
            if progress >= 1. {
                l.decision = None;
            } else {
                l.decision.get_or_insert_with(|| {
                    #[cfg(test)]
                    if self.force_fade {
                        return None;
                    }
                    pen::lookup(&l.s)
                });
            }
            if progress <= 0. {
                continue;
            }
            for g in &l.text.glyphs {
                let anchor = center + vec2((l.x - page.width * 0.5 + g.x) * px, 0.);
                if let Some(Some(ink)) = &l.decision
                    && self
                        .pen
                        .draw(f, g, ink, anchor, px, l.color, opacity, progress)
                {
                    continue;
                }
                g.draw(f, anchor, px, 0., l.color, opacity * progress);
            }
        }
        if let Some(c) = sub {
            c.label(
                f,
                center + vec2(0., (size * 0.85).max(h * 0.15) * z),
                (h * 0.07).min(small * 1.85) * z,
                w * 0.82 * z,
                0.5,
                0.,
                f.palette.secondary,
                opacity,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CacheKeyFlags, Family, GlyphAtlas, Style, active_line_index, italic_text};
    use crate::lyrics::build_song_from_lrc;

    #[test]
    fn page_number_keeps_its_slant_without_an_italic_font() {
        let mut atlas = GlyphAtlas::for_migrated_styles();
        let db = atlas.font_system.db_mut();
        let remove: Vec<_> = db
            .faces()
            .filter(|face| face.style != Style::Normal || face.post_script_name.contains("Emoji"))
            .map(|face| face.id)
            .collect();
        for id in remove {
            db.remove_face(id);
        }
        let number = italic_text(&mut atlas, "04", Family::Serif);
        assert_eq!(number.glyphs.len(), 2);
        for glyph in number.glyphs {
            assert_ne!(glyph.key.glyph_id, 0);
            assert!(glyph.key.flags.contains(CacheKeyFlags::FAKE_ITALIC));
        }
    }

    #[test]
    #[ignore = "requires a system font with Chinese glyphs"]
    fn chinese_caption_survives_the_switch_to_english_lyrics() {
        use crate::{
            modes::{MotionOptions, VisualMode},
            stage::Stage,
        };

        let song = build_song_from_lrc(include_str!("../../tests/lyrics.json"), 25_000).unwrap();
        let mut atlas = GlyphAtlas::for_migrated_styles();
        let mut stage = Stage::default();
        let mut quads = Vec::new();
        for time in [8.16, 10.5] {
            stage.prepare(
                VisualMode::Miro,
                &song,
                time,
                MotionOptions {
                    translation: true,
                    ..Default::default()
                },
                768.,
                432.,
                &folia_core::AudioFrame::SILENT,
                &mut atlas,
                &mut quads,
            );
            let caption = stage.miro.page.as_ref().unwrap().caption.as_ref().unwrap();
            assert!(!caption.glyphs.is_empty());
            assert!(
                caption.glyphs.iter().all(|g| g.key.glyph_id != 0),
                "missing caption glyph at {time}s"
            );
        }
    }

    #[test]
    fn page_selection_respects_empty_rows_and_long_gaps() {
        let song = build_song_from_lrc(
            r#"{"lines":[{"t":0,"d":500,"x":"甲"},{"t":1000,"d":500,"x":" "},{"t":4000,"d":500,"x":"乙"}]}"#,
            6000,
        )
        .unwrap();
        assert_eq!(active_line_index(&song, -0.001), None);
        assert_eq!(active_line_index(&song, 0.25), Some(0));
        assert_eq!(active_line_index(&song, 1.25), None);
        assert_eq!(active_line_index(&song, 3.5), None);
        assert_eq!(active_line_index(&song, 4.25), Some(1));
    }
}
