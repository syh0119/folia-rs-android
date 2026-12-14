// Core data types ported verbatim from Techuouo520/Folia-rust `folia-core`.

use std::borrow::Cow;
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub struct VocalEnvelope {
    pub fps: u32,
    pub from: u32,
    pub top: f32,
    pub db: Vec<f32>,
    pub onsets: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BeatEvent {
    pub time: f64,
    pub downbeat: bool,
    pub strength: f32,
    pub rhythmic: Option<bool>,
    pub impact: Option<f32>,
}

#[derive(Clone, Debug, Default)]
pub struct DrumHits {
    pub times: Vec<f64>,
    pub strengths: Vec<f32>,
    pub kinds: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SmartBeat<'a> {
    pub beats: Option<&'a [BeatEvent]>,
    pub drums: Option<&'a DrumHits>,
    pub vocal: Option<&'a VocalEnvelope>,
    pub heard: f64,
    pub bump_strength: f32,
    pub rain_strength: f32,
    pub aqua_strength: [f32; 4],
}


pub use folia_core::AudioFrame;
pub use folia_core::{BackgroundVocal, ChorusRange, INTERLUDE_TEXT, Line, Lyrics, SubtitleContentMode, Word};

// --- theme.rs ---
// Colour themes of the interface and lyrics, with the original app's two built-in presets.



#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn hex(value: u32) -> Rgb {
        Rgb { r: (value >> 16) as u8, g: (value >> 8) as u8, b: value as u8 }
    }

    /// Linear mix towards `other`; `t` is clamped to `0.0..=1.0`.
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Rgb { r: lerp(self.r, other.r), g: lerp(self.g, other.g), b: lerp(self.b, other.b) }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AnimationIntensity {
    Calm,
    #[default]
    Normal,
    Chaotic,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Theme {
    pub name: Cow<'static, str>,
    pub background: Rgb,
    pub primary: Rgb,
    pub accent: Rgb,
    pub secondary: Rgb,
    pub intensity: AnimationIntensity,
        pub word_colors: Vec<WordColor>,
        pub lyrics_icons: Vec<String>,
        pub description: Option<String>,
}

impl Theme {
    /// "Midnight Default" (午夜墨染), the original dark preset.
    pub const MIDNIGHT: Theme = Theme {
        name: Cow::Borrowed("Midnight Default"),
        background: Rgb::hex(0x09090b),
        primary: Rgb::hex(0xf4f4f5),
        accent: Rgb::hex(0xf4f4f5),
        secondary: Rgb::hex(0x71717a),
        intensity: AnimationIntensity::Normal,
        word_colors: Vec::new(),
        lyrics_icons: Vec::new(),
        description: None,
    };

    /// "Daylight Default" (日光素白), the original light preset.
    pub const DAYLIGHT: Theme = Theme {
        name: Cow::Borrowed("Daylight Default"),
        background: Rgb::hex(0xf5f5f4),
        primary: Rgb::hex(0x1c1917),
        accent: Rgb::hex(0xea580c),
        secondary: Rgb::hex(0x44403c),
        intensity: AnimationIntensity::Normal,
        word_colors: Vec::new(),
        lyrics_icons: Vec::new(),
        description: None,
    };
}


// --- word_color.rs ---
// Phrase and whole-ASCII-word colour ranges, matching the visualizers' shared wordColoring rules.


#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WordColor {
    pub word: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordColorRange {
    pub range: Range<usize>,
    pub color: Rgb,
}

/// Selects longer phrases before overlapping short ones and returns byte ranges suitable for Rust text slices.
pub fn word_color_ranges(text: &str, colors: &[WordColor]) -> Vec<WordColorRange> {
    let mut found: Vec<(usize, WordColorRange)> = Vec::new();
    for entry in colors {
        let target = entry.word.trim();
        let Some(color) = parse_color(&entry.color) else { continue };
        if target.is_empty() {
            continue;
        }
        let cjk = target
            .chars()
            .any(|c| matches!(c, '\u{4e00}'..='\u{9fa5}' | '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}'));
        if cjk {
            for (start, _) in text.match_indices(target) {
                found.push((
                    target.encode_utf16().count(),
                    WordColorRange { range: start..start + target.len(), color },
                ));
            }
        } else {
            let words: Vec<String> = target
                .split_whitespace()
                .map(|word| {
                    word.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .flat_map(char::to_lowercase)
                        .collect()
                })
                .filter(|word: &String| !word.is_empty())
                .collect();
            let priority = words.iter().map(String::len).max().unwrap_or(0);
            let mut start = None;
            for (at, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
                if c.is_ascii_alphanumeric() || c == '_' {
                    start.get_or_insert(at);
                } else if let Some(begin) = start.take()
                    && words.iter().any(|word| text[begin..at].eq_ignore_ascii_case(word))
                {
                    found.push((priority, WordColorRange { range: begin..at, color }));
                }
            }
        }
    }
    found.sort_by(|(pa, a), (pb, b)| {
        pb.cmp(pa).then(a.range.start.cmp(&b.range.start)).then(a.range.end.cmp(&b.range.end))
    });
    let mut selected: Vec<WordColorRange> = Vec::new();
    for (_, range) in found {
        if selected.iter().all(|held| held.range.end <= range.range.start || range.range.end <= held.range.start) {
            selected.push(range);
        }
    }
    selected.sort_by_key(|range| range.range.start);
    selected
}

pub fn parse_color(text: &str) -> Option<Rgb> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() == 6 {
            return u32::from_str_radix(hex, 16).ok().map(Rgb::hex);
        }
        if hex.len() == 3 {
            let value = u16::from_str_radix(hex, 16).ok()?;
            return Some(Rgb {
                r: ((value >> 8) as u8) * 17,
                g: ((value >> 4 & 15) as u8) * 17,
                b: ((value & 15) as u8) * 17,
            });
        }
    }
    let rgb = text.strip_prefix("rgb(").or_else(|| text.strip_prefix("rgba("))?.strip_suffix(')')?;
    let mut channels = rgb
        .split(',')
        .take(3)
        .map(|v| v.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 255.0).round() as u8));
    Some(Rgb { r: channels.next()??, g: channels.next()??, b: channels.next()?? })
}
