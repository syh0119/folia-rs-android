//! Match Hanabi program.ts and text/lyricText.ts. Timed words choose cuts,
//! while the displayed text (including gaps) determines the glyphs in a shot.
use super::program::SlicedLine;
use crate::lyrics::{
    CharTiming, LyricLine, LyricSong, Punctuation, SourceTiming, WordSegment, semantic_segments,
};
use folia_core::{Line, Word};

struct Span {
    byte: usize,
    offset: usize,
    start: f64,
    end: f64,
}

// JS balances cuts and interpolates fallback times in UTF-16 code units.
// Keep byte boundaries too so no UTF-16 index is ever used to slice UTF-8.
fn boundaries(line: &Line, ranges: &[std::ops::Range<usize>]) -> Vec<Span> {
    let text = &line.text;
    let mut spans = Vec::new();
    let (mut cursor, mut offset) = (0, 0);
    for word in line.words.iter().filter(|w| !w.text.is_empty()) {
        let Some(gap) = text[cursor..].find(&word.text) else {
            spans.clear();
            break;
        };
        let byte = cursor + gap;
        offset += text[cursor..byte].encode_utf16().count();
        // Some parsers split a cluster between words. Never cut it in half.
        if ranges.binary_search_by_key(&byte, |r| r.start).is_err() {
            spans.clear();
            break;
        }
        spans.push(Span {
            byte,
            offset,
            start: word.start,
            end: word.end,
        });
        cursor = byte + word.text.len();
        offset += word.text.encode_utf16().count();
    }
    if spans.len() >= 2 {
        return spans;
    }

    spans.clear();
    let len = text.encode_utf16().count().max(1) as f64;
    let at = |i: usize| line.start + (line.end - line.start) * i as f64 / len;
    let mut byte = 0;
    for part in semantic_segments(line, None, Punctuation::Separate) {
        let end = at(part.end_offset);
        if !part.text.chars().any(char::is_alphanumeric)
            && let Some(last) = spans.last_mut()
        {
            last.end = end;
        } else {
            spans.push(Span {
                byte,
                offset: part.start_offset,
                start: at(part.start_offset),
                end,
            });
        }
        byte += part.text.len();
    }
    spans
}

fn display_line(line: &Line, timing: Option<&SourceTiming>, base: &LyricLine) -> LyricLine {
    let segments = semantic_segments(line, timing, Punctuation::Separate)
        .into_iter()
        .map(|s| WordSegment {
            text: s.text,
            start: s.start_time as f32,
            end: s.end_time as f32,
            is_word_like: s.is_word_like,
            is_keyword: false,
            chars: s
                .graphemes
                .into_iter()
                .map(|g| CharTiming {
                    ch: g.ch,
                    start: g.start_time,
                    end: g.end_time,
                })
                .collect(),
        })
        .collect();
    LyricLine {
        start: line.start as f32,
        end: line.end as f32,
        mood: base.mood,
        paragraph_id: base.paragraph_id,
        full_text: line.text.clone(),
        segments,
    }
}

fn slice(line: &Line, base: &LyricLine, from: usize, until: usize) -> LyricLine {
    let text = &line.text;
    let mut cursor = 0;
    let mut words = Vec::new();
    for word in line.words.iter().filter(|w| !w.text.is_empty()) {
        let Some(gap) = text[cursor..].find(&word.text) else {
            words.clear();
            break;
        };
        let start = cursor + gap;
        cursor = start + word.text.len();
        // Cuts only occur at timed word starts, or within an unsplittable
        // single timed word for which the whole-line fallback applies.
        let left = start.max(from);
        let right = cursor.min(until);
        if left >= right {
            continue;
        }
        let len = word.text.encode_utf16().count() as f64;
        let at = |pos| {
            word.start
                + (word.end - word.start) * text[start..pos].encode_utf16().count() as f64 / len
        };
        words.push(Word {
            text: text[left..right].into(),
            start: at(left),
            end: at(right),
        });
    }
    if words.is_empty() {
        let len = text.encode_utf16().count().max(1) as f64;
        let at = |pos| {
            line.start + (line.end - line.start) * text[..pos].encode_utf16().count() as f64 / len
        };
        words.push(Word {
            text: text[from..until].into(),
            start: at(from),
            end: at(until),
        });
    }
    let part = Line {
        text: text[from..until].into(),
        start: words[0].start,
        end: words.last().unwrap().end,
        words,
        ..Default::default()
    };
    // Upstream sliceLine creates fresh timed words without the whole-line syllables.
    display_line(&part, None, base)
}

pub(super) fn split(song: &LyricSong, row: &SlicedLine) -> Vec<(LyricLine, f32, f32)> {
    let line = &song.source.lines[row.source_index];
    let base = &song.lines[row.source_index];
    let whole = || {
        vec![(
            display_line(line, song.source_timing.get(row.source_index), base),
            line.start as f32,
            row.render_end_time,
        )]
    };
    let text = &line.text;
    let ranges = folia_lyrics::graphemes(text);
    let visible = ranges
        .iter()
        .filter(|r| !text[(*r).clone()].trim().is_empty())
        .count();
    let duration = line.end - line.start;
    if visible <= 18 && duration <= 6.0 {
        return whole();
    }
    let spans = boundaries(line, &ranges);
    let count = ((visible as f64 / 18.0).max(duration / 6.0).ceil() as usize)
        .clamp(2, 3)
        .min(spans.len());
    if count < 2 {
        return whole();
    }

    let len = text.encode_utf16().count();
    let mut pieces = Vec::with_capacity(count);
    let mut first = 0;
    for i in 1..=count {
        let next = if i == count {
            spans.len()
        } else {
            // Nearest word boundary to the equal division. Earlier wins ties.
            (first + 1..=spans.len() - (count - i))
                .min_by_key(|&j| (spans[j].offset * count).abs_diff(len * i))
                .unwrap()
        };
        let from = if first == 0 { 0 } else { spans[first].byte };
        let until = spans.get(next).map_or(text.len(), |s| s.byte);
        let start = if first == 0 {
            line.start
        } else {
            spans[first].start
        };
        let end = if i == count {
            row.render_end_time
        } else {
            spans[next - 1].end as f32
        };
        pieces.push((slice(line, base, from, until), start as f32, end));
        first = next;
    }
    pieces
}
