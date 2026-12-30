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
pub struct SourceTiming {
    pub index: usize,
    pub next: Option<f64>,
    pub render_end: Option<f64>,
    /// One slot per explicit word, even if it has no syllables. Empty for a line-only row.
    pub syllables: Vec<Vec<(f64, f64)>>,
}

#[derive(Clone, Debug)]
pub struct LyricSong {
    /// Optional input timings by source line, word and extended grapheme (seconds).
    pub source_timing: Vec<SourceTiming>,
    pub row_starts: Vec<f64>,
    pub revision: u64,
    /// Optional Web geometry seed from the timed JSON, not a title-derived track identity.
    pub sonnet_seed: Option<String>,
    /// Optional Classic highlighting supplied by a caller; (phrase, CSS colour).
    pub classic_word_colors: Vec<(String, String)>,
    /// Hide Miro's paper independently of the host's shared background choice.
    pub miro_transparent: bool,
    pub source: folia_core::Lyrics,
    pub duration: f32,
    pub lines: Vec<LyricLine>,
}

impl LyricSong {
    /// SodaPulse stores one syllable slot per supplied word, even if the slot
    /// is empty. Line-only JSON may have synthetic words for legacy layouts.
    pub(crate) fn has_authored_words(&self, index: usize) -> bool {
        !self.source.lines[index].words.is_empty()
            && self.source_timing.get(index)
                .map_or(self.source.word_timed, |row| !row.syllables.is_empty())
    }

    /// Authored render hints take priority over the timing derived from the last word.
    pub fn render_end(&self, index: usize) -> f64 {
        self.source_timing.get(index).and_then(|row| row.render_end)
            .unwrap_or_else(|| folia_lyrics::RenderHints::of(&self.source.lines[index]).render_end)
    }

    /// Sonnet and Tempera split the remaining tail only. Hanabi recursively
    /// splits oversized heads too. Compare gaps before narrowing to GPU floats.
    pub fn paragraphs(&self, recursive_split: bool) -> Vec<folia_lyrics::ParagraphDraft<'_>> {
        use folia_lyrics::{ParagraphParams, draft_paragraphs, gap_threshold, structure_lines};
        let params = ParagraphParams { recursive_split, ..ParagraphParams::DEFAULT };
        let lines = &self.source.lines;
        let mut rows = structure_lines(lines);
        if !self.source_timing.iter().any(|row| row.render_end.is_some()) {
            return draft_paragraphs(&rows, gap_threshold(lines, &params), &params);
        }
        for (i, row) in rows.iter_mut().enumerate() {
            let next = lines.get(i + 1).map_or(f64::INFINITY, |line| line.start);
            row.render_end = self.render_end(i).min(next).max(row.line.start);
        }
        let mut gaps: Vec<_> = rows.windows(2).map(|p| p[1].line.start - p[0].render_end)
            .filter(|gap| *gap > 0.).collect();
        gaps.sort_by(f64::total_cmp);
        let median = if gaps.is_empty() { 0.5 } else {
            (gaps[(gaps.len() - 1) / 2] + gaps[gaps.len() / 2]) * 0.5
        };
        let threshold = (median * params.gap_multiplier).clamp(params.gap_min, params.gap_max);
        draft_paragraphs(&rows, threshold, &params)
    }
}

#[derive(Clone, Debug)]
pub struct Grapheme {
    pub ch: String,
    pub start_time: f32,
    pub end_time: f32,
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub text: String,
    pub start_offset: usize,
    pub end_offset: usize,
    // Keep parser precision until Sonnet has compared emphasis scores. Narrowing
    // absolute times first can reverse near ties, switching the entire layout.
    pub start_time: f64,
    pub end_time: f64,
    pub is_word_like: bool,
    pub graphemes: Vec<Grapheme>,
}

#[cfg(any(windows, target_os = "android"))]
#[path = "lyrics/platform_icu.rs"]
mod platform_icu;

#[path = "lyrics/portable.rs"]
mod portable;

fn is_han(ch: char) -> bool {
    matches!(ch as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x323af)
}

#[cfg(target_os = "android")]
pub(crate) use platform_icu::remember_vm;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Punctuation {
    /// Metaphor keeps punctuation as separate camera targets.
    Separate,
    /// Sonnet attaches punctuation without changing its time.
    Append,
    /// Tempera attaches untimed marks to the preceding word's end.
    Pin,
}

/// Work in grapheme indices first, then convert display offsets to JS UTF-16 units.
pub(crate) fn semantic_segments(
    line: &folia_core::Line,
    timing: Option<&SourceTiming>,
    punctuation: Punctuation,
) -> Vec<Segment> {
    #[cfg(any(windows, target_os = "android"))]
    let segmenter = platform_icu::han_word_spans;
    #[cfg(not(any(windows, target_os = "android")))]
    let segmenter = |_: &str, _: &[usize]| None;
    semantic_segments_with(line, timing, punctuation, segmenter)
}

/// folia_core::Word only holds the outer interval. Restore the optional syllable
/// times on the matched display graphemes, before applying punctuation rules.
fn apply_syllables(
    line: &folia_core::Line,
    row: &SourceTiming,
    ranges: &[std::ops::Range<usize>],
    timeline: &mut [folia_lyrics::GraphemeTiming],
) {
    let display: Vec<_> = ranges.iter().map(|r| &line.text[r.clone()]).collect();
    let mut cursor = 0;
    let mut last = line.start;
    for (index, word) in line.words.iter().enumerate() {
        let parts: Vec<_> = folia_lyrics::graphemes(&word.text).into_iter()
            .map(|r| &word.text[r]).collect();
        if parts.is_empty() { continue; }
        // buildLineGraphemeTimeline searches forwards even for repeated words.
        // Leave omitted punctuation and gaps at the following word's onset.
        let gap = display[cursor..].windows(parts.len()).position(|v| v == parts).unwrap_or(0);
        cursor += gap;
        let end = (cursor + parts.len()).min(timeline.len());
        let authored = row.syllables.get(index).filter(|v| !v.is_empty());
        for (i, t) in timeline[cursor..end].iter_mut().enumerate() {
            if let Some(times) = authored {
                (t.start, t.end) = times.get(i).copied().unwrap_or((word.start, word.end));
            }
            last = last.max(t.end);
        }
        cursor = end;
    }
    timeline[cursor..].fill(folia_lyrics::GraphemeTiming { start: last, end: last });
}

fn semantic_segments_with(
    line: &folia_core::Line,
    timing: Option<&SourceTiming>,
    punctuation: Punctuation,
    segmenter: impl FnOnce(&str, &[usize]) -> Option<Vec<folia_lyrics::WordSpan>>,
) -> Vec<Segment> {
    let ranges = folia_lyrics::graphemes(&line.text);
    let mut timeline = folia_lyrics::grapheme_timeline(line);
    if let Some(row) = timing.filter(|row| row.syllables.iter().any(|s| !s.is_empty())) {
        apply_syllables(line, row, &ranges, &mut timeline);
    }
    let mut offsets = Vec::with_capacity(ranges.len() + 1);
    offsets.push(0);
    for range in &ranges {
        offsets.push(offsets.last().copied().unwrap() + line.text[range.clone()].encode_utf16().count());
    }

    let mut spans = segmenter(&line.text, &offsets)
        .unwrap_or_else(|| portable::word_spans(&line.text, &ranges));
    // Word boundaries and grapheme boundaries come from independent ICU passes.
    // If they disagree, fall back to whole-line graphemes, never an out-of-range slice.
    if spans.last().map_or(0, |s| s.end) != ranges.len()
        || spans.iter().any(|s| s.end <= s.start || s.end > ranges.len())
        || spans.first().is_some_and(|s| s.start != 0)
        || spans.windows(2).any(|w| w[0].end != w[1].start)
    {
        spans = ranges.iter().enumerate().map(|(i,r)| folia_lyrics::WordSpan {
            start: i, end: i + 1, blank: !line.text[r.clone()].chars().any(char::is_alphanumeric),
        }).collect();
    }
    let mut segments: Vec<Segment> = Vec::new();
    for span in spans {
        let group = &ranges[span.start..span.end];
        let text = &line.text[group[0].start..group.last().unwrap().end];
        let graphemes: Vec<_> = group.iter().zip(&timeline[span.start..span.end]).map(|(r, t)| Grapheme {
            ch: line.text[r.clone()].to_owned(), start_time: t.start as f32, end_time: t.end as f32,
        }).collect();
        let start_time = timeline[span.start].start;
        let end_time = timeline[span.end - 1].end;
        if punctuation != Punctuation::Separate && span.blank && !text.chars().all(folia_lyrics::is_js_space)
            && let Some(prev) = segments.last_mut()
        {
            prev.text.push_str(text);
            prev.end_offset = offsets[span.end];
            // Tempera pins untimed punctuation to the preceding word.
            // Sonnet keeps the full original grapheme timeline.
            let tail = prev.end_time as f32;
            for (mut g, t) in graphemes.into_iter().zip(&timeline[span.start..span.end]) {
                if punctuation == Punctuation::Pin && g.end_time <= g.start_time {
                    g.start_time = tail;
                    g.end_time = tail;
                } else {
                    prev.end_time = prev.end_time.max(t.end);
                }
                prev.graphemes.push(g);
            }
        } else {
            segments.push(Segment {
                text: text.to_owned(), start_offset: offsets[span.start], end_offset: offsets[span.end],
                start_time, end_time, is_word_like: !span.blank, graphemes,
            });
        }
    }
    segments
}

pub(crate) fn token_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32,0x4e00..=0x9fa5|0x3040..=0x30ff|0xac00..=0xd7af))
}
/// Default word timing for rows without authored tokens (estimatedLineTiming.ts).
pub(crate) fn estimated_words(text: &str, line_start: f64, line_end: f64) -> Vec<folia_core::Word> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut tokens = Vec::new();
    for s in text.split(folia_lyrics::is_js_space).filter(|s| !s.is_empty()) {
        if token_cjk(s) {
            tokens.extend(s.graphemes(true).map(|g| {
                let pause = g.chars().any(|c| "，。！？、：；\"'）".contains(c));
                (g, if pause { 0. } else { 1. })
            }));
        } else {
            tokens.push((s, 1. + s.encode_utf16().count() as f64 * 0.15));
        }
    }
    let total = tokens.iter().map(|t| t.1).sum::<f64>();
    let step = (line_end - line_start).max(0.1) * 0.9 / total.max(1.);
    let mut start = line_start;
    let mut result: Vec<_> = tokens
        .into_iter()
        .map(|(text, w)| {
            let len = w * step;
            let word = folia_core::Word {
                text: text.to_owned(),
                start,
                end: start + len.max(0.05),
            };
            start += if w > 0. { len } else { 0.05 };
            word
        })
        .collect();
    if let Some(last) = result.last()
        && last.end > line_end
    {
        let scale = (line_end - line_start) / (last.end - line_start);
        for w in &mut result {
            w.start = line_start + (w.start - line_start) * scale;
            w.end = line_start + (w.end - line_start) * scale;
        }
    }
    result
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

pub(crate) fn revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Preserve the player’s native timing and metadata.
pub fn build_song_from_lrc(lrc: &str, duration_ms: u64) -> Option<LyricSong> {
    use folia_lyrics::{Format, ParagraphKind, ParagraphParams};
    let ParsedPayload {
        mut source, sonnet_seed, classic_word_colors, miro_transparent, source_timing, row_starts,
    } = if lrc.trim_start().starts_with('{') {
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
        ParsedPayload { source: folia_lyrics::parse(format, lrc, "", ""), ..Default::default() }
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
    Some(LyricSong {
        revision: revision(), row_starts, source_timing, sonnet_seed, classic_word_colors,
        miro_transparent, source, duration: duration.max(0.5), lines,
    })
}

/// Consume SodaPulse's existing stage payload without rounding milliseconds through LRC.
#[derive(Default)]
struct ParsedPayload {
    source: folia_core::Lyrics,
    sonnet_seed: Option<String>,
    classic_word_colors: Vec<(String, String)>,
    miro_transparent: bool,
    source_timing: Vec<SourceTiming>,
    row_starts: Vec<f64>,
}

fn soda_lyrics(json: &str) -> Option<ParsedPayload> {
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
        let render_end = row["renderHints"]["renderEndTime"].as_f64().filter(|v| v.is_finite());
        let text = row["x"].as_str()?.to_owned();
        if text.trim().is_empty() {
            // Preserve page seed and cutoff while keeping the same visible legacy lines.
            lines.push((Line {start,end,text,..Line::default()},Vec::new(),render_end));
            continue;
        }
        let mut words = Vec::new();
        let mut details = Vec::new();
        for w in row["w"].as_array().into_iter().flatten() {
            let (start, end) = timings(w)?;
            let mut chars = Vec::new();
            for s in w["syllables"].as_array().into_iter().flatten() {
                let Some(text) = s["text"].as_str().or_else(|| s["x"].as_str()) else { continue };
                let Some((a,b)) = s["startTime"].as_f64().zip(s["endTime"].as_f64())
                    .or_else(|| timings(s)) else { continue };
                let count = folia_lyrics::graphemes(text).len();
                if count == 0 { continue; }
                let step = (b-a).max(0.) / count as f64;
                chars.extend((0..count).map(|i| (a + step * i as f64,
                    if i+1 == count { b } else { a + step * (i+1) as f64 })));
            }
            details.push(chars);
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
        lines.push((Line { start, end, text, words, translation: row["tr"].as_str().map(str::to_owned),
            block_index: row["blockIndex"].as_u64().and_then(|v| v.try_into().ok()),
            song_part: row["songPart"].as_str().map(str::to_owned),
            is_chorus: row["isChorus"].as_bool().unwrap_or(false),
            agent_id: row["agentId"].as_str().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned),
            ..Line::default() }, details, render_end));
    }
    lines.sort_by(|a,b| a.0.start.total_cmp(&b.0.start));
    let row_starts = lines.iter().map(|(l, _, _)| l.start).collect();
    let mut rows = lines.into_iter().enumerate().peekable();
    let mut lines = Vec::new();
    let mut details = Vec::new();
    while let Some((index, (line,syllables,render_end))) = rows.next() {
        if line.text.trim().is_empty() { continue; }
        let next = rows.peek().map(|(_, (l, _, _))| l.start);
        details.push(SourceTiming { index, next, render_end, syllables });
        lines.push(line);
    }
    Some(ParsedPayload {
        source: Lyrics {
            lines,
            word_timed: payload["wordTimed"].as_bool().unwrap_or(false),
            title: payload["title"].as_str().map(str::to_owned),
            artist: payload["artist"].as_str().map(str::to_owned),
        },
        sonnet_seed,
        classic_word_colors: word_colors,
        miro_transparent: payload["miroTuning"]["transparent"].as_bool().unwrap_or(false),
        source_timing: details,
        row_starts,
    })
}

#[cfg(test)]
mod optional_visual_metadata {
    use super::*;

    #[test]
    fn portable_segmentation_preserves_graphemes_and_times_without_system_icu() {
        let line = folia_core::Line {
            text: "停一停再出发，𠮷 e\u{301}!".into(),
            start: 1.,
            end: 5.,
            ..Default::default()
        };
        for policy in [Punctuation::Separate, Punctuation::Append, Punctuation::Pin] {
            let segments = semantic_segments_with(&line, None, policy, |_, _| None);
            let text: String = segments.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(text, line.text);
            assert_eq!(segments.first().unwrap().start_offset, 0);
            assert_eq!(segments.last().unwrap().end_offset, line.text.encode_utf16().count());
            assert!(segments.windows(2).all(|s| s[0].end_offset == s[1].start_offset));
            let glyphs: Vec<_> = segments.iter().flat_map(|s| &s.graphemes).collect();
            assert_eq!(glyphs.len(), folia_lyrics::graphemes(&line.text).len());
            assert!(glyphs.iter().any(|g| g.ch == "e\u{301}"));
            assert_eq!(glyphs.first().unwrap().start_time, 1.);
            assert_eq!(glyphs.last().unwrap().end_time, 5.);
            assert!(glyphs.windows(2).all(|g| g[0].end_time == g[1].start_time));
        }
    }

    #[test]
    fn retains_empty_row_cutoff_without_new_legacy_lyrics() {
        let song=build_song_from_lrc(r#"{"lines":[{"t":0,"d":3000,"x":"A"},
            {"t":1000,"d":1000,"x":" "},{"t":4000,"d":1000,"x":"B"}]}"#,6000).unwrap();
        assert_eq!(song.lines.len(),2);
        assert_eq!(song.source_timing[0].next,Some(1.));
        assert_eq!(song.source_timing[1].index,2);
    }

    #[test]
    fn keeps_nonuniform_syllables_aligned_when_sorting() {
        let song = build_song_from_lrc(r#"{"lines":[
            {"t":4000,"d":100,"x":"later"},
            {"t":0,"d":1000,"x":"abcd ","w":[{"t":0,"d":1000,"x":"abcd","syllables":[
                {"t":0,"d":200,"x":"ab"},{"text":"c","startTime":0.2,"endTime":0.9},
                {"t":900,"d":100,"x":"d"}]}]}]}"#, 5000).unwrap();
        assert_eq!(song.source_timing[0].syllables[0],[(0.,0.1),(0.1,0.2),(0.2,0.9),(0.9,1.)]);
        assert!(song.source_timing[1].syllables.is_empty());
    }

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
