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
    #[allow(dead_code)]
    pub paragraph_id: usize,
    pub full_text: String,
    pub segments: Vec<WordSegment>,
}

#[derive(Clone, Debug)]
pub struct DemoSong {
    pub revision: u64,
    pub source: folia_core::Lyrics,
    pub duration: f32,
    pub lines: Vec<LyricLine>,
}

fn seg(text: &str, start: f32, end: f32, is_word_like: bool, is_keyword: bool) -> WordSegment {
    let raw_chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
    let non_space_count = raw_chars.iter().filter(|c| !c.trim().is_empty()).count().max(1);
    let dur = (end - start).max(0.06);
    let mut chars = Vec::with_capacity(raw_chars.len());
    let mut idx = 0usize;
    for ch in raw_chars {
        if ch.trim().is_empty() {
            let t = start + (idx as f32 / non_space_count as f32) * dur;
            chars.push(CharTiming { ch, start: t, end: t + 0.02 });
        } else {
            let c0 = start + (idx as f32 / non_space_count as f32) * dur * 0.88;
            let c1 = (c0 + (dur / non_space_count as f32).max(0.14)).min(end + 0.15);
            chars.push(CharTiming { ch, start: c0, end: c1 });
            idx += 1;
        }
    }
    WordSegment {
        text: text.to_string(),
        start,
        end,
        is_word_like,
        is_keyword,
        chars,
    }
}

fn make_line(
    paragraph_id: usize,
    mood: ParagraphMood,
    segments: Vec<WordSegment>,
) -> LyricLine {
    let start = segments.first().map(|s| s.start).unwrap_or(0.0);
    let end = segments.last().map(|s| s.end).unwrap_or(start + 1.0);
    let full_text = segments.iter().map(|s| s.text.as_str()).collect::<String>();
    LyricLine {
        start,
        end,
        mood,
        paragraph_id,
        full_text,
        segments,
    }
}

pub fn build_demo_song() -> DemoSong {
    // ~36s multi-lingual CJK + Japanese + English word/character-timed timeline
    let lines = vec![
        // Paragraph 0: Breath intro (CN + EN)
        make_line(
            0,
            ParagraphMood::Breath,
            vec![
                seg("夜风", 0.30, 1.05, true, false),
                seg("穿过", 1.05, 1.75, true, false),
                seg("玻璃窗的", 1.75, 2.75, true, false),
                seg(" ", 2.75, 2.78, false, false),
                seg("Echoes", 2.78, 4.10, true, true),
            ],
        ),
        make_line(
            0,
            ParagraphMood::Breath,
            vec![
                seg("光", 4.45, 4.95, true, true),
                seg("在", 4.95, 5.20, true, false),
                seg("指缝里", 5.20, 6.15, true, false),
                seg("慢慢", 6.15, 6.95, true, false),
                seg("苏醒", 6.95, 8.20, true, true),
            ],
        ),
        // Paragraph 1: Verse (JP + EN crossed)
        make_line(
            1,
            ParagraphMood::Verse,
            vec![
                seg("静かな", 8.80, 9.85, true, false),
                seg("夜明けの", 9.85, 11.15, true, true),
                seg(" ", 11.15, 11.18, false, false),
                seg("Horizon", 11.18, 12.60, true, true),
            ],
        ),
        make_line(
            1,
            ParagraphMood::Verse,
            vec![
                seg("星屑が", 12.95, 14.05, true, true),
                seg("そっと", 14.05, 14.80, true, false),
                seg("降り注ぐ", 14.80, 16.05, true, false),
                seg(" ", 16.05, 16.08, false, false),
                seg("Light", 16.08, 17.35, true, true),
            ],
        ),
        // Paragraph 2: Chorus (CN + JP + EN high energy)
        make_line(
            2,
            ParagraphMood::Chorus,
            vec![
                seg("燃える", 17.90, 18.85, true, true),
                seg("残響の", 18.85, 19.95, true, false),
                seg("中で", 19.95, 20.60, true, false),
                seg(" ", 20.60, 20.63, false, false),
                seg("Resonant", 20.63, 21.80, true, true),
            ],
        ),
        make_line(
            2,
            ParagraphMood::Chorus,
            vec![
                seg("万千微尘", 22.10, 23.15, true, false),
                seg("化作", 23.15, 23.80, true, false),
                seg("不熄的", 23.80, 24.75, true, false),
                seg(" ", 24.75, 24.78, false, false),
                seg("Lumiere", 24.78, 26.50, true, true),
            ],
        ),
        make_line(
            2,
            ParagraphMood::Chorus,
            vec![
                seg("写给", 26.85, 27.55, true, false),
                seg("黎明与诗人的", 27.55, 29.05, true, false),
                seg(" ", 29.05, 29.08, false, false),
                seg("Sonnet", 29.08, 30.90, true, true),
            ],
        ),
        // Paragraph 3: Outro
        make_line(
            3,
            ParagraphMood::Outro,
            vec![
                seg("直到", 31.40, 32.20, true, false),
                seg("光影", 32.20, 33.05, true, true),
                seg("退回", 33.05, 33.80, true, false),
                seg("纸页的", 33.80, 34.70, true, false),
                seg(" ", 34.70, 34.73, false, false),
                seg("Silence", 34.73, 36.60, true, true),
            ],
        ),
    ];

    preview(37.5, lines)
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

/// Automatically segment any live lyric line (CN/JP/EN mixed) into expressive WordSegments.
fn segment_line_auto(text: &str, start: f32, end: f32) -> Vec<WordSegment> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // Tokenize into natural chunks: ASCII/Latin words, whitespace, and 2-3 char CJK chunks
    let mut raw_tokens: Vec<(String, bool)> = Vec::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let mut s = String::new();
            while i < chars.len() && chars[i].is_whitespace() {
                s.push(chars[i]);
                i += 1;
            }
            raw_tokens.push((" ".to_string(), false));
        } else if is_cjk_or_kana(c) {
            // Group 2..=3 CJK/Kana characters into rhythmic phrases
            let mut s = String::new();
            let remaining_cjk = chars[i..].iter().take_while(|&&ch| is_cjk_or_kana(ch)).count();
            let take = if remaining_cjk <= 3 {
                remaining_cjk
            } else if remaining_cjk == 4 {
                2
            } else {
                3
            };
            for _ in 0..take {
                s.push(chars[i]);
                i += 1;
            }
            raw_tokens.push((s, true));
        } else {
            let mut s = String::new();
            while i < chars.len() && !chars[i].is_whitespace() && !is_cjk_or_kana(chars[i]) {
                s.push(chars[i]);
                i += 1;
            }
            raw_tokens.push((s, true));
        }
    }

    let word_count = raw_tokens.iter().filter(|(_, wl)| *wl).count().max(1);
    let total_chars: usize = raw_tokens
        .iter()
        .filter(|(_, wl)| *wl)
        .map(|(t, _)| t.chars().count().max(1))
        .sum::<usize>()
        .max(1);

    let dur = (end - start).max(0.8);
    let mut cursor = start;
    let mut word_idx = 0usize;
    let mut out = Vec::with_capacity(raw_tokens.len());

    for (tok, is_word) in raw_tokens {
        if !is_word {
            out.push(seg(&tok, cursor, cursor + 0.02, false, false));
            continue;
        }
        let weight = tok.chars().count().max(1) as f32 / total_chars as f32;
        let seg_dur = (dur * weight).max(0.18);
        let seg_end = (cursor + seg_dur).min(end);
        // Emphasize last word or prominent middle word as keyword
        let is_kw = (word_idx + 1 == word_count)
            || (word_count >= 4 && word_idx == word_count / 2);
        out.push(seg(&tok, cursor, seg_end.max(cursor + 0.08), true, is_kw));
        cursor = seg_end;
        word_idx += 1;
    }
    out
}

fn revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn preview(duration: f32, lines: Vec<LyricLine>) -> DemoSong {
    let source = folia_core::Lyrics {
        lines: lines.iter().map(|l| folia_core::Line {
            start: l.start.into(), end: l.end.into(), text: l.full_text.clone(),
            is_chorus: l.mood == ParagraphMood::Chorus,
            words: l.segments.iter().flat_map(|s| &s.chars).map(|ch| folia_core::Word {
                text: ch.ch.clone(), start: ch.start.into(), end: ch.end.into(),
            }).collect(), ..Default::default()
        }).collect(),
        word_timed: true, ..Default::default()
    };
    DemoSong { revision: revision(), duration, lines, source }
}

/// Preserve native timing and metadata. Only the ticker preview invents a local clock.
pub fn build_song_from_lrc(lrc: &str, duration_ms: u64) -> Option<DemoSong> {
    use folia_lyrics::{Format, ParagraphKind, ParagraphParams};
    let mut source = if lrc.trim_start().starts_with('{') {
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
        folia_lyrics::parse(format, lrc, "", "")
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
            let words = folia_lyrics::display_words(l, &folia_lyrics::layout_units(l, true));
            let segments = words.into_iter().map(|w| {
                let start = w.start as f32;
                let end = w.end as f32;
                let count = w.text.chars().count().max(1) as f32;
                let at = |i: usize| start + (end - start) * i as f32 / count;
                let chars = w.text.chars().enumerate().map(|(i,c)| CharTiming {
                    ch: c.to_string(), start: at(i), end: at(i+1),
                }).collect();
                WordSegment { start, end, chars, is_word_like: w.text.chars().any(char::is_alphanumeric),
                    is_keyword: false, text: w.text }
            }).collect();
            lines.push(LyricLine { start: l.start as f32, end: l.end as f32, paragraph_id: id,
                mood: if l.is_chorus { ParagraphMood::Chorus } else { mood },
                full_text: l.text.clone(), segments });
        }
    }
    if lines.len() != source.lines.len() { return None; }
    let end = lines.iter().map(|l| l.end).fold(0.0, f32::max);
    let duration = if duration_ms == 0 { end + 2.0 } else { duration_ms as f32 / 1000.0 };
    Some(DemoSong { revision: revision(), source, duration: duration.max(0.5), lines })
}

/// Build a reactive single-line timeline for live status-bar / Fluid Cloud ticker broadcasts.
/// Active line starts at t=0.05s and animates across 3.8s, with optional previous echo & upcoming preview.
pub fn build_live_line_song(
    prev_line: Option<&str>,
    current_line: &str,
    next_line: &str,
    seq: usize,
) -> DemoSong {
    let moods = [
        ParagraphMood::Verse,
        ParagraphMood::Chorus,
        ParagraphMood::Breath,
        ParagraphMood::Chorus,
    ];
    let mood = moods[seq % moods.len()];
    let mut lines = Vec::new();

    if let Some(prev) = prev_line {
        let p = prev.trim();
        if !p.is_empty() && p != current_line.trim() {
            let segs = segment_line_auto(p, -3.5, -0.05);
            if !segs.is_empty() {
                lines.push(make_line(seq.saturating_sub(1), ParagraphMood::Breath, segs));
            }
        }
    }

    let cur_segs = segment_line_auto(current_line, 0.05, 3.85);
    if !cur_segs.is_empty() {
        lines.push(make_line(seq, mood, cur_segs));
    }

    let nxt = next_line.trim();
    if !nxt.is_empty() {
        let nxt_segs = segment_line_auto(nxt, 4.10, 7.80);
        if !nxt_segs.is_empty() {
            lines.push(make_line(seq + 1, ParagraphMood::Verse, nxt_segs));
        }
    }

    preview(8.0, lines)
}

/// Synthetic reactive beat & vocal energy matching the timeline
pub fn sample_audio_energy(song: &DemoSong, t: f32) -> (f32, f32, f32) {
    let mut active_boost = 0.0_f32;
    let mut chorus_lift = 0.0_f32;
    for line in &song.lines {
        if t >= line.start - 0.15 && t <= line.end + 0.35 {
            if line.mood == ParagraphMood::Chorus {
                chorus_lift = 1.0;
            }
            for seg in &line.segments {
                if seg.is_word_like && t >= seg.start && t <= seg.end + 0.25 {
                    let p = ((t - seg.start) / (seg.end - seg.start).max(0.08)).clamp(0.0, 1.0);
                    let pulse = (1.0 - p).powf(1.5) * if seg.is_keyword { 1.0 } else { 0.6 };
                    active_boost = active_boost.max(pulse);
                }
            }
        }
    }
    // Smooth, gentle lyrical energy envelope (no synthetic 2Hz beat-pumping vibration)
    let gentle_swell = (t * 0.55).sin() * 0.5 + 0.5;
    let bass = (0.12 + 0.14 * gentle_swell + 0.12 * chorus_lift).clamp(0.0, 1.0);
    let treble = (0.12 + 0.38 * active_boost + 0.10 * chorus_lift).clamp(0.0, 1.0);
    let power = (0.18 + 0.30 * active_boost + 0.16 * bass).clamp(0.0, 1.0);
    (power, bass, treble)
}

/// Consume SodaPulse's existing stage payload without rounding milliseconds through LRC.
fn soda_lyrics(json: &str) -> Option<folia_core::Lyrics> {
    use folia_core::{Line, Lyrics, Word};
    use serde_json::Value;
    let payload: Value = serde_json::from_str(json).ok()?;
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
    Some(Lyrics { lines, word_timed: payload["wordTimed"].as_bool().unwrap_or(false),
        title: payload["title"].as_str().map(str::to_owned),
        artist: payload["artist"].as_str().map(str::to_owned) })
}
