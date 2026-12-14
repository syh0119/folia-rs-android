// Lyrics structure, paragraphing, word-spans and grapheme timing ported from Techuouo520/Folia-rust `folia-lyrics`.

use crate::lumiere_upstream::core::{ChorusRange, INTERLUDE_TEXT, Line, Lyrics, Word};


pub fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

#[derive(Clone, Debug)]
pub struct LayoutUnit {
    pub words: Vec<usize>,
}

pub fn layout_units(line: &Line, _cjk_split: bool) -> Vec<LayoutUnit> {
    if !line.words.is_empty() {
        return (0..line.words.len()).map(|i| LayoutUnit { words: vec![i] }).collect();
    }
    let mut units = Vec::new();
    for (i, ch) in line.text.chars().enumerate() {
        if !is_js_space(ch) {
            units.push(LayoutUnit { words: vec![i] });
        }
    }
    units
}

#[derive(Clone, Copy, Debug)]
struct SimpleSegmenter;
impl SimpleSegmenter {
    fn segment_str<'a>(&self, s: &'a str) -> impl Iterator<Item = usize> + 'a {
        s.char_indices().map(|(i, _)| i).chain(std::iter::once(s.len()))
    }
}
fn segmenter() -> SimpleSegmenter { SimpleSegmenter }


// --- hints.rs ---
// Per-line render hints shared by every visualizer: how fast a line enters, reveals its words and leaves.


const MICRO_LINE: f64 = 0.10;
const SHORT_LINE: f64 = 0.18;
const MICRO_RENDER_FLOOR: f64 = 0.067;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Normal,
    Fast,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    Normal,
    Fast,
    Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderHints {
    /// The latest time a visualizer may keep the line on screen.
    pub render_end: f64,
    pub transition: Transition,
    pub reveal: Reveal,
}

impl RenderHints {
    pub fn of(line: &Line) -> RenderHints {
        let duration = (line.end - line.start).max(0.0);
        let (transition, reveal) = if duration < MICRO_LINE {
            (Transition::None, Reveal::Instant)
        } else if duration < SHORT_LINE {
            (Transition::Fast, Reveal::Fast)
        } else {
            (Transition::Normal, Reveal::Normal)
        };
        RenderHints { render_end: render_end(line, duration, transition, reveal), transition, reveal }
    }

    /// Enter, exit and pass-hold durations for this line, in seconds.
    pub fn phases(self, line: &Line) -> LinePhases {
        let duration = (line.end - line.start).max(0.0);
        let (enter, exit, hold) = phase_durations(duration, self.transition, self.reveal);
        LinePhases { enter, exit, hold }
    }

    /// How early a word lights up before its start time.
    pub fn word_lookahead(self) -> f64 {
        match self.reveal {
            Reveal::Instant => 0.03,
            Reveal::Fast => 0.08,
            Reveal::Normal => 0.15,
        }
    }

    /// When a word stops being the active one.
    pub fn word_active_end(self, start: f64, end: f64) -> f64 {
        match self.reveal {
            Reveal::Instant => self.render_end,
            Reveal::Fast => self.render_end.min(end.max(start + 0.12)),
            Reveal::Normal => end,
        }
    }
}

/// Enter, exit and the hold after the last word, matching `getLineTransitionTiming`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinePhases {
    pub enter: f64,
    pub exit: f64,
    pub hold: f64,
}

/// Index of the latest line whose render window contains `time`.
pub fn active_line(lines: &[Line], time: f64) -> Option<usize> {
    lines.iter().rposition(|line| time >= line.start && time <= RenderHints::of(line).render_end)
}

fn render_end(line: &Line, duration: f64, transition: Transition, reveal: Reveal) -> f64 {
    if transition == Transition::None {
        return line.end.max(line.start + MICRO_RENDER_FLOOR);
    }
    let (enter, exit, hold) = phase_durations(duration, transition, reveal);
    let last_word_end = line.words.last().map_or(line.end, |word| word.end);
    let pass_start = last_word_end.max(line.start) + hold;
    let exit_start = match transition {
        Transition::Fast => (line.start + enter + 0.01).max(pass_start).max(line.end - exit),
        _ => pass_start.max(line.end - exit),
    };
    line.end.max(exit_start + exit)
}

fn phase_durations(duration: f64, transition: Transition, reveal: Reveal) -> (f64, f64, f64) {
    let base = duration.max(0.12);
    match transition {
        Transition::None => (0.0, 0.0, 0.0),
        Transition::Fast => {
            ((duration * 0.45).clamp(0.045, 0.06), (duration * 0.22).clamp(0.03, 0.04), fast_hold(reveal))
        }
        Transition::Normal => ((base * 0.34).clamp(0.22, 0.42), (base * 0.18).clamp(0.18, 0.32), normal_hold(reveal)),
    }
}

fn fast_hold(reveal: Reveal) -> f64 {
    if reveal == Reveal::Instant { 0.0 } else { 0.03 }
}

fn normal_hold(reveal: Reveal) -> f64 {
    if reveal == Reveal::Instant { 0.0 } else { 0.06 }
}


// --- words.rs ---
// Estimated word timing for line-timed lyrics and the interlude lines placed in long gaps.


const INTERLUDE_GAP: f64 = 3.0;
const MIN_WORD: f64 = 0.05;

/// Spreads a line's words over `start..end`, weighting CJK characters equally and longer Latin words more.
pub fn spread(text: &str, start: f64, end: f64) -> Vec<Word> {
    let mut tokens: Vec<(String, f64)> = Vec::new();
    for token in text.split_whitespace() {
        if token.chars().any(is_cjk) {
            tokens.extend(token.chars().map(|c| (c.to_string(), if is_cjk_punctuation(c) { 0.0 } else { 1.0 })));
        } else {
            tokens.push((token.to_owned(), 1.0 + token.chars().count() as f64 * 0.15));
        }
    }

    let total: f64 = tokens.iter().map(|(_, weight)| weight).sum();
    let per_weight = (end - start).max(0.1) * 0.9 / if total > 0.0 { total } else { 1.0 };
    let mut cursor = start;
    let mut words: Vec<Word> = tokens
        .into_iter()
        .map(|(text, weight)| {
            let duration = weight * per_weight;
            let word = Word { text, start: cursor, end: cursor + duration.max(MIN_WORD) };
            cursor += if weight > 0.0 { duration } else { MIN_WORD };
            word
        })
        .collect();

    if let Some(last_end) = words.last().map(|word| word.end)
        && last_end > end
    {
        let scale = (end - start) / (last_end - start);
        for word in &mut words {
            word.start = start + (word.start - start) * scale;
            word.end = start + (word.end - start) * scale;
        }
    }
    words
}

/// Inserts an interlude line before a late first line and into every gap longer than three seconds.
pub fn insert_interludes(lines: Vec<Line>) -> Vec<Line> {
    let mut out = Vec::with_capacity(lines.len() + 4);
    if let Some(first) = lines.first()
        && first.start > INTERLUDE_GAP
    {
        out.push(interlude(0.5, first.start - 0.5));
    }

    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        let gap_end = lines.peek().filter(|next| next.start - line.end > INTERLUDE_GAP).map(|next| next.start);
        let gap_start = line.end;
        out.push(line);
        if let Some(gap_end) = gap_end {
            out.push(interlude(gap_start + 0.05, gap_end - 0.05));
        }
    }
    out
}

fn interlude(start: f64, end: f64) -> Line {
    let step = (end - start) / 6.0;
    let words = (0..6)
        .map(|i| Word { text: ".".to_owned(), start: start + i as f64 * step, end: start + (i + 1) as f64 * step })
        .collect();
    Line { words, start, end, text: INTERLUDE_TEXT.to_owned(), ..Line::default() }
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fa5}' | '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}')
}

fn is_cjk_punctuation(c: char) -> bool {
    matches!(c, '，' | '。' | '！' | '？' | '、' | '：' | '；' | '"' | '\'' | '）')
}


// --- paragraphs.rs ---
// Lyric paragraphs shared by the styles that cut a song into scenes (`paragraphStructure.ts`): gap and metadata
// splits, size caps and paragraph kinds.



/// What a paragraph is, from its song part, length, word count and punctuation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParagraphKind {
    Breath,
    Verse,
    Lift,
    Chorus,
    Break,
    Outro,
}

/// Where a paragraph was cut. `Intro` and `Instrumental` are the interlude paragraphs a style adds itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParagraphBoundary {
    SongStart,
    TimeGap,
    Metadata,
    DurationCap,
    LineCap,
    Intro,
    Instrumental,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParagraphParams {
    /// The split threshold is the median line gap times this, clamped to `[gap_min, gap_max]` seconds.
    pub gap_multiplier: f64,
    pub gap_min: f64,
    pub gap_max: f64,
    /// Paragraphs with more lines or a longer span are cut at their widest gap.
    pub max_lines: usize,
    pub max_duration: f64,
    /// The head of an oversized paragraph is cut again too.
    pub recursive_split: bool,
}

impl ParagraphParams {
    pub const DEFAULT: ParagraphParams = ParagraphParams {
        gap_multiplier: 2.5,
        gap_min: 1.25,
        gap_max: 3.5,
        max_lines: 6,
        max_duration: 18.0,
        recursive_split: true,
    };
}

/// A song line with its index in the song and its render end, which never passes the next line's start.
#[derive(Debug, Clone, Copy)]
pub struct StructureLine<'a> {
    pub source_index: usize,
    pub line: &'a Line,
    pub render_end: f64,
}

#[derive(Debug, Clone)]
pub struct ParagraphDraft<'a> {
    pub lines: Vec<StructureLine<'a>>,
    pub boundary: ParagraphBoundary,
}

/// From the first line's start to the last line's render end.
fn span(lines: &[StructureLine<'_>]) -> f64 {
    match (lines.first(), lines.last()) {
        (Some(first), Some(last)) => last.render_end - first.line.start,
        _ => 0.0,
    }
}

pub fn structure_lines(lines: &[Line]) -> Vec<StructureLine<'_>> {
    lines
        .iter()
        .enumerate()
        .map(|(source_index, line)| {
            let next = lines.get(source_index + 1).map_or(f64::INFINITY, |next| next.start);
            let render_end = line.start.max(RenderHints::of(line).render_end.min(next));
            StructureLine { source_index, line, render_end }
        })
        .collect()
}

/// The median of the positive gaps between lines (0.5 when there are none) times the multiplier, clamped.
pub fn gap_threshold(lines: &[Line], params: &ParagraphParams) -> f64 {
    let mut gaps: Vec<f64> = lines
        .windows(2)
        .map(|pair| pair[1].start - RenderHints::of(&pair[0]).render_end.min(pair[1].start))
        .filter(|gap| *gap > 0.0)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let middle = gaps.len() / 2;
    let median = match gaps.len() {
        0 => 0.5,
        len if len.is_multiple_of(2) => (gaps[middle - 1] + gaps[middle]) / 2.0,
        _ => gaps[middle],
    };
    (median * params.gap_multiplier).clamp(params.gap_min, params.gap_max)
}

/// Both lines carry a block index or a song part and they differ.
pub fn metadata_changed(previous: &Line, next: &Line) -> bool {
    let block = matches!((previous.block_index, next.block_index), (Some(a), Some(b)) if a != b);
    let part = matches!((&previous.song_part, &next.song_part), (Some(a), Some(b)) if a != b);
    block || part
}

/// Cuts a paragraph over the line or duration cap at its widest gap; the head is cut again when recursive.
pub fn split_oversized<'a>(draft: ParagraphDraft<'a>, params: &ParagraphParams) -> Vec<ParagraphDraft<'a>> {
    let mut output = Vec::new();
    let mut remaining = draft;
    while remaining.lines.len() > params.max_lines
        || (remaining.lines.len() > 1 && span(&remaining.lines) > params.max_duration)
    {
        let at = split_index(&remaining.lines);
        let tail = remaining.lines.split_off(at);
        if params.recursive_split {
            output.extend(split_oversized(remaining, params));
        } else {
            output.push(remaining);
        }
        let capped = output.last().is_some_and(|head: &ParagraphDraft<'_>| head.lines.len() >= params.max_lines);
        let boundary = if capped { ParagraphBoundary::LineCap } else { ParagraphBoundary::DurationCap };
        remaining = ParagraphDraft { lines: tail, boundary };
    }
    output.push(remaining);
    output
}

/// The widest gap among lines `2..=len-2` (the first on ties), or line `min(4, len-1)` when there are none.
fn split_index(lines: &[StructureLine<'_>]) -> usize {
    let mut best: Option<(usize, f64)> = None;
    for index in 2..lines.len().saturating_sub(1) {
        let gap = lines[index].line.start - lines[index - 1].render_end;
        if gap.is_nan() {
            continue;
        }
        if best.is_none_or(|(_, widest)| gap > widest) {
            best = Some((index, gap));
        }
    }
    best.map_or(4.min(lines.len() - 1), |(index, _)| index).max(1)
}

/// Cuts where the metadata changes or a gap reaches the threshold, then splits oversized paragraphs.
pub fn draft_paragraphs<'a>(
    lines: &[StructureLine<'a>],
    threshold: f64,
    params: &ParagraphParams,
) -> Vec<ParagraphDraft<'a>> {
    let mut drafts = Vec::new();
    let mut current = ParagraphDraft { lines: Vec::new(), boundary: ParagraphBoundary::SongStart };
    for (index, line) in lines.iter().enumerate() {
        let boundary = index.checked_sub(1).map(|previous| &lines[previous]).and_then(|previous| {
            if metadata_changed(previous.line, line.line) {
                Some(ParagraphBoundary::Metadata)
            } else if line.line.start - previous.render_end >= threshold {
                Some(ParagraphBoundary::TimeGap)
            } else {
                None
            }
        });
        if let Some(boundary) = boundary
            && !current.lines.is_empty()
        {
            let finished = std::mem::replace(&mut current, ParagraphDraft { lines: Vec::new(), boundary });
            drafts.extend(split_oversized(finished, params));
        }
        current.lines.push(*line);
    }
    if !current.lines.is_empty() {
        drafts.extend(split_oversized(current, params));
    }
    drafts
}

/// Word-like segments of a line (`segmentLyricWords(line).filter(isWordLike)`).
pub fn count_word_like(line: &Line) -> usize {
    word_spans(&line.text).iter().filter(|span| !span.blank).count()
}

/// Chorus mark, then break mark, then the last paragraph is the outro, short or few words is a breath, many
/// exclamations or dense words is a lift, everything else a verse.
pub fn classify(lines: &[StructureLine<'_>], index: usize, total: usize) -> ParagraphKind {
    let part = |line: &StructureLine<'_>| line.line.song_part.as_deref().unwrap_or_default().to_lowercase();
    let marked = |words: &[&str]| lines.iter().any(|line| words.iter().any(|word| part(line).contains(word)));
    if lines.iter().any(|line| line.line.is_chorus) || marked(&["chorus", "副歌"]) {
        return ParagraphKind::Chorus;
    }
    if marked(&["bridge", "break", "間奏", "ブリッジ"]) {
        return ParagraphKind::Break;
    }
    if index + 1 == total {
        return ParagraphKind::Outro;
    }
    let duration = span(lines);
    let segments: usize = lines.iter().map(|line| count_word_like(line.line)).sum();
    let marks: usize = lines
        .iter()
        .map(|line| line.line.text.chars().filter(|c| matches!(c, '!' | '?' | '！' | '？' | '…')).count())
        .sum();
    if duration <= 3.5 || segments <= 3 {
        ParagraphKind::Breath
    } else if marks >= 2 || segments as f64 / duration.max(1.0) > 2.5 {
        ParagraphKind::Lift
    } else {
        ParagraphKind::Verse
    }
}


// --- graphemes.rs ---
// Grapheme-level lyric data: grapheme ranges, per-grapheme timing and word spans counted in graphemes.

use std::ops::Range;



/// Byte ranges of the user-perceived characters of `text` (`splitLyricGraphemes`).
pub fn graphemes(text: &str) -> Vec<Range<usize>> {
    let boundaries: Vec<usize> = SimpleSegmenter.segment_str(text).collect();
    boundaries.windows(2).map(|pair| pair[0]..pair[1]).filter(|range| !range.is_empty()).collect()
}

/// When one grapheme is sung, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphemeTiming {
    pub start: f64,
    pub end: f64,
}

/// Per-grapheme timing of `line.text` (`buildLineGraphemeTimeline`): each timed word is found in the line and split
/// evenly over its graphemes; graphemes before a word take its start, ones no word covers take the last time reached.
pub fn grapheme_timeline(line: &Line) -> Vec<GraphemeTiming> {
    let ranges = graphemes(&line.text);
    if ranges.is_empty() {
        return Vec::new();
    }
    if line.words.is_empty() {
        return even(ranges.len(), line.start, line.end);
    }
    let texts: Vec<&str> = ranges.iter().map(|range| &line.text[range.clone()]).collect();
    let mut timeline: Vec<Option<GraphemeTiming>> = vec![None; texts.len()];
    let mut cursor = 0;
    let mut last = line.start;
    for word in &line.words {
        let word_ranges = graphemes(&word.text);
        if word_ranges.is_empty() {
            continue;
        }
        let pieces: Vec<&str> = word_ranges.iter().map(|range| &word.text[range.clone()]).collect();
        let start = find(&texts, &pieces, cursor).unwrap_or(cursor);
        let end = (start + pieces.len()).min(texts.len());
        for slot in timeline.iter_mut().take(start).skip(cursor) {
            *slot = Some(GraphemeTiming { start: word.start, end: word.start });
        }
        let timings = even(pieces.len(), word.start, word.end);
        for (offset, timing) in timings.iter().take(end.saturating_sub(start)).enumerate() {
            timeline[start + offset] = Some(*timing);
            last = last.max(timing.end);
        }
        cursor = cursor.max(end);
    }
    timeline.into_iter().map(|timing| timing.unwrap_or(GraphemeTiming { start: last, end: last })).collect()
}

fn even(count: usize, start: f64, end: f64) -> Vec<GraphemeTiming> {
    let unit = (end - start).max(0.0) / count as f64;
    (0..count)
        .map(|index| GraphemeTiming {
            start: start + unit * index as f64,
            end: if index + 1 == count { end } else { start + unit * (index + 1) as f64 },
        })
        .collect()
}

fn find(source: &[&str], target: &[&str], from: usize) -> Option<usize> {
    if target.len() > source.len() {
        return None;
    }
    (from..=source.len() - target.len()).find(|&index| source[index..index + target.len()] == *target)
}

/// One segmenter word of a line, as a grapheme range. `blank` is whitespace, punctuation or symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordSpan {
    pub start: usize,
    pub end: usize,
    pub blank: bool,
}

/// The line cut into words counted in graphemes (`segmentWords` over `Intl.Segmenter`'s word granularity).
pub fn word_spans(text: &str) -> Vec<WordSpan> {
    let mut spans = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let is_cjk = matches!(
            c,
            '\u{3040}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}'
        );
        if is_cjk {
            spans.push(WordSpan { start: i, end: i + 1, blank: false });
            i += 1;
        } else if c.is_alphanumeric() || c == '\'' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '\'')
                && !matches!(chars[i], '\u{3040}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}')
            {
                i += 1;
            }
            spans.push(WordSpan { start, end: i, blank: false });
        } else {
            let start = i;
            i += 1;
            while i < chars.len() && !chars[i].is_alphanumeric() && chars[i] != '\'' {
                i += 1;
            }
            spans.push(WordSpan { start, end: i, blank: true });
        }
    }
    spans
}


// --- chorus.rs ---
// Chorus marks for lyrics without them (`chorusDetector.ts`, `chorusEffects.ts`, `chorusResolver.ts`): platform
// ranges first, otherwise the most repeated line texts.

use std::collections::{HashMap, HashSet};



/// Which source marked the chorus (`ResolvedProviderLyricsChorus.mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChorusSource {
    /// There were no lyrics.
    None,
    /// The lyrics came with chorus marks.
    Existing,
    /// The platform's chorus ranges.
    Native,
    /// The most repeated line texts.
    Text,
}

/// `detectChorusLines`: the line texts of an LRC-style text repeated most often, when that is more than once. Time
/// tags are removed first; blank, interlude and one-unit lines are not counted.
pub fn detect_chorus_lines(source: &str) -> HashSet<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for line in source.split('\n') {
        let stripped = strip_time_tags(line);
        let text = stripped.trim_matches(is_js_space);
        if text.is_empty() || text == INTERLUDE_TEXT || text.encode_utf16().count() < 2 {
            continue;
        }
        *counts.entry(text.to_owned()).or_default() += 1;
    }
    let most = counts.values().copied().max().unwrap_or(0);
    if most <= 1 {
        return HashSet::new();
    }
    counts.into_iter().filter(|(_, count)| *count == most).map(|(text, _)| text).collect()
}

/// Removes every `[mm:ss.xx]` tag (`/\[(\d{2,3}):(\d{2})[.:](\d{2,3})\]/g`).
fn strip_time_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..at]);
        match time_tag_len(&rest[at..]) {
            Some(len) => rest = &rest[at + len..],
            None => {
                out.push('[');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Byte length of a time tag at the start of `text`.
fn time_tag_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    let minutes = digits(1);
    let mut at = 1 + minutes;
    if !(2..=3).contains(&minutes) || bytes.get(at) != Some(&b':') || digits(at + 1) != 2 {
        return None;
    }
    at += 3;
    if !matches!(bytes.get(at), Some(b'.' | b':')) {
        return None;
    }
    let fraction = digits(at + 1);
    at += 1 + fraction;
    ((2..=3).contains(&fraction) && bytes.get(at) == Some(&b']')).then_some(at + 1)
}

/// `applyDetectedChorusEffects`: marks the lines whose trimmed text is one of `source`'s most repeated lines.
pub fn mark_chorus_text(lyrics: &mut Lyrics, source: &str) {
    let chorus = detect_chorus_lines(source);
    if chorus.is_empty() {
        return;
    }
    for line in &mut lyrics.lines {
        if chorus.contains(line.text.trim_matches(is_js_space)) {
            line.is_chorus = true;
        }
    }
}

/// `applyChorusRangesByTime`: marks every line overlapping a range (touching ends do not overlap).
pub fn mark_chorus_ranges(lyrics: &mut Lyrics, ranges: &[ChorusRange]) {
    for line in &mut lyrics.lines {
        if ranges.iter().any(|range| line.start < range.end && line.end > range.start) {
            line.is_chorus = true;
        }
    }
}

/// The marked lines as ranges, which `createLyricsSetter` keeps for the song.
pub fn chorus_ranges_of(lyrics: &Lyrics) -> Vec<ChorusRange> {
    lyrics
        .lines
        .iter()
        .filter(|line| line.is_chorus)
        .map(|line| ChorusRange { start: line.start, end: line.end })
        .collect()
}

/// `resolveProviderLyricsChorus`: keeps existing marks, else marks by `ranges`, else by the repeated lines of
/// `source` (the platform's raw text) or, when that is blank, of the lines themselves.
pub fn resolve_chorus(lyrics: Option<&mut Lyrics>, ranges: &[ChorusRange], source: Option<&str>) -> ChorusSource {
    let Some(lyrics) = lyrics else { return ChorusSource::None };
    if lyrics.lines.iter().any(|line| line.is_chorus) {
        return ChorusSource::Existing;
    }
    if !ranges.is_empty() {
        mark_chorus_ranges(lyrics, ranges);
        return ChorusSource::Native;
    }
    let source = source.map(|text| text.trim_matches(is_js_space)).filter(|text| !text.is_empty());
    let text = match source {
        Some(text) => text.to_owned(),
        None => lyrics.lines.iter().map(|line| format!("[00:00.00]{}", line.text)).collect::<Vec<_>>().join("\n"),
    };
    mark_chorus_text(lyrics, &text);
    ChorusSource::Text
}
