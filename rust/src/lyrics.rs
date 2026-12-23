#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphMood {
    Breath,
    Verse,
    Chorus,
    Outro,
}

#[derive(Clone, Debug)]
pub struct CharTiming {
    pub ch: String,
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug)]
pub struct WordSegment {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub is_word_like: bool,
    pub is_keyword: bool,
    pub chars: Vec<CharTiming>,
}

#[derive(Clone, Debug)]
pub struct LyricLine {
    pub start: f32,
    pub end: f32,
    pub mood: ParagraphMood,
    pub paragraph_id: usize,
    pub full_text: String,
    pub segments: Vec<WordSegment>,
}

#[derive(Clone, Debug)]
pub struct LyricSong {
    pub revision: u64,
    /// Optional Web geometry seed from the timed JSON, not a title-derived track identity.
    pub sonnet_seed: Option<String>,
    /// Optional Classic highlighting supplied by a caller; (phrase, CSS colour).
    pub classic_word_colors: Vec<(String, String)>,
    pub source: folia_core::Lyrics,
    pub duration: f32,
    pub lines: Vec<LyricLine>,
}

fn is_cjk_or_kana(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF | // Hiragana & Katakana
        0x3400..=0x4DBF | // CJK Ext A
        0x4E00..=0x9FFF | // CJK Unified
        0xF900..=0xFAFF | // CJK Compat
        0xAC00..=0xD7AF   // Hangul
    )
}

fn revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Preserve the player’s native timing and metadata.
pub fn build_song_from_lrc(lrc: &str, duration_ms: u64) -> Option<LyricSong> {
    use folia_lyrics::{Format, ParagraphKind, ParagraphParams};
    let (mut source, sonnet_seed, classic_word_colors) = if lrc.trim_start().starts_with('{') {
        soda_lyrics(lrc)?
    } else {
        let format = lrc.lines().find_map(|s| {
            let (tag, rest) = s.trim().strip_prefix('[')?.split_once(']')?;
            let (a, b) = tag.split_once(',')?;
            a.parse::<u64>().ok()?;
            b.parse::<u64>().ok()?;
            Some(if rest.starts_with('(') { Format::Yrc }
                 else if rest.starts_with('<') { Format::Krc } else { Format::Qrc })
        }).unwrap_or_else(|| Format::detect(lrc));
        (folia_lyrics::parse(format, lrc, "", ""), None, Vec::new())
    };
    source.lines.retain(|l| l.start.is_finite() && l.end.is_finite() && l.end >= l.start);
    if source.lines.is_empty() { return None; }
    folia_lyrics::resolve_chorus(Some(&mut source), &[], None);
    let params = ParagraphParams::DEFAULT;
    let timeline = folia_lyrics::structure_lines(&source.lines);
    let drafts = folia_lyrics::draft_paragraphs(&timeline, folia_lyrics::gap_threshold(&source.lines, &params), &params);
    let mut lines = Vec::with_capacity(source.lines.len());
    for (id, draft) in drafts.iter().enumerate() {
        let mood = match folia_lyrics::classify(&draft.lines, id, drafts.len()) {
            ParagraphKind::Chorus => ParagraphMood::Chorus,
            ParagraphKind::Outro => ParagraphMood::Outro,
            ParagraphKind::Breath | ParagraphKind::Break => ParagraphMood::Breath,
            _ => ParagraphMood::Verse,
        };
        for row in &draft.lines {
            let l = row.line;
            // Keep supplied word boundaries; an extended grapheme is one timed unit.
            let segments = folia_lyrics::display_words(l, &folia_lyrics::layout_units(l, true))
                .into_iter().map(|word| {
                    let start = word.start as f32;
                    let end = word.end as f32;
                    let ranges = folia_lyrics::graphemes(&word.text);
                    let count = ranges.len().max(1) as f32;
                    let at = |index: usize| start + (end - start) * index as f32 / count;
                    let chars = ranges.into_iter().enumerate().map(|(i, range)| CharTiming {
                        ch: word.text[range].to_owned(), start: at(i), end: at(i+1),
                    }).collect();
                    WordSegment { start, end, chars, is_keyword: false,
                        is_word_like: word.text.chars().any(char::is_alphanumeric), text: word.text }
                }).collect();
            lines.push(LyricLine { start: l.start as f32, end: l.end as f32, paragraph_id: id,
                mood: if l.is_chorus { ParagraphMood::Chorus } else { mood },
                full_text: l.text.clone(), segments });
        }
    }
    if lines.len() != source.lines.len() { return None; }
    let end = lines.iter().map(|l| l.end).fold(0.0, f32::max);
    let duration = if duration_ms == 0 { end + 2.0 } else { duration_ms as f32 / 1000.0 };
    Some(LyricSong { revision: revision(), sonnet_seed, classic_word_colors, source, duration: duration.max(0.5), lines })
}

/// Consume SodaPulse's existing stage payload without rounding milliseconds through LRC.
fn soda_lyrics(json: &str) -> Option<(folia_core::Lyrics, Option<String>, Vec<(String, String)>)> {
    use folia_core::{Line, Lyrics, Word};
    use serde_json::Value;
    let payload: Value = serde_json::from_str(json).ok()?;
    // Optional; ignore overlong/mistyped values rather than hashing a truncated identity.
    let sonnet_seed = payload["sonnetSeed"].as_str().filter(|s| s.len() <= 1024).map(str::to_owned);
    let word_colors = payload["wordColors"].as_array().into_iter().flatten().take(128).filter_map(|entry| {
        let word = entry["word"].as_str().filter(|v| !v.trim().is_empty() && v.len() <= 256)?;
        let color = entry["color"].as_str().filter(|v| !v.trim().is_empty() && v.len() <= 64)?;
        Some((word.to_owned(), color.to_owned()))
    }).collect();
    let timings = |v: &Value| {
        let start = v["t"].as_u64()? as f64 / 1000.0;
        let duration = v["durationMs"].as_u64().or_else(|| v["d"].as_u64())?.max(1);
        Some((start, start + duration as f64 / 1000.0))
    };
    let mut lines = Vec::new();
    for row in payload["lines"].as_array()? {
        let (start, end) = timings(row)?;
        let text = row["x"].as_str()?.to_owned();
        if text.trim().is_empty() { continue; }
        let mut words = Vec::new();
        for w in row["w"].as_array().into_iter().flatten() {
            let (start, end) = timings(w)?;
            words.push(Word { start, end, text: w["x"].as_str()?.to_owned() });
        }
        if words.is_empty() {
            // Line-only payloads have no word boundaries. Do not animate every
            // Latin letter as a separate word (especially in Partita/Cadenza).
            // Preserve graphemes, and never regroup explicit karaoke timings.
            let ranges = folia_lyrics::graphemes(&text);
            let step = (end-start)/ranges.len().max(1) as f64;
            let mut join = false;
            for (i, range) in ranges.into_iter().enumerate() {
                let part = &text[range];
                let western = part.chars().next().is_some_and(|c| {
                    !is_cjk_or_kana(c) && (c.is_alphanumeric() || matches!(c, '’' | '\''))
                });
                let until = start + (i+1) as f64 * step;
                if western && join && let Some(word) = words.last_mut() {
                    word.text.push_str(part);
                    word.end = until;
                } else if !part.trim().is_empty() {
                    words.push(Word { text: part.to_owned(), start: start+i as f64*step, end: until });
                }
                join = western;
            }
        }
        lines.push(Line { start, end, text, words, translation: row["tr"].as_str().map(str::to_owned),
            agent_id: row["agentId"].as_str().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned),
            ..Line::default() });
    }
    lines.sort_by(|a,b| a.start.total_cmp(&b.start));
    Some((Lyrics { lines, word_timed: payload["wordTimed"].as_bool().unwrap_or(false),
        title: payload["title"].as_str().map(str::to_owned),
        artist: payload["artist"].as_str().map(str::to_owned) }, sonnet_seed, word_colors))
}

#[cfg(test)]
mod optional_visual_metadata {
    use super::*;

    #[test]
    fn ignores_invalid_seed_and_bounds_color_rules() {
        let mut rules = vec![serde_json::json!({"word":"a","color":"#808080"}); 140];
        rules[0] = serde_json::json!({"word":" ", "color":"no word"});
        rules[1] = serde_json::json!({"word":"x".repeat(257),"color":"#fff"});
        let payload = serde_json::json!({"lines":[{"t":0,"d":100,"x":"a"}],
            "sonnetSeed":"x".repeat(1025),"wordColors":rules});
        let song = build_song_from_lrc(&payload.to_string(), 1000).unwrap();
        assert_eq!(song.sonnet_seed, None);
        assert_eq!(song.classic_word_colors.len(), 126);
        assert_eq!(song.classic_word_colors[0], ("a".to_owned(), "#808080".to_owned()));
        assert!(build_song_from_lrc("[00:00.00]a", 1000).unwrap().classic_word_colors.is_empty());
    }
}
