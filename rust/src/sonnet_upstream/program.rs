// Verbatim port of official Folia `VisualizerSonnet-JLIbaZcW.js` program/paragraph/shot planner.

use crate::lyrics::{LyricSong, ParagraphMood};
use super::motion::{ShotKind, hash_str};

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
    pub start_time: f32,
    pub end_time: f32,
    pub is_word_like: bool,
    pub graphemes: Vec<Grapheme>,
}

#[derive(Clone, Debug)]
pub struct ProgramLine {
    pub source_index: usize,
    pub start_time: f32,
    pub render_end_time: f32,
    pub full_text: String,
    pub is_chorus: bool,
    pub mood: ParagraphMood,
    pub segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphKind {
    Chorus,
    Outro,
    Breath,
    Lift,
    Verse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionKind {
    FastBlur,
    MonoGlitch,
    CameraPull,
}

impl TransitionKind {
    pub const ALL: [TransitionKind; 3] = [
        TransitionKind::FastBlur,
        TransitionKind::MonoGlitch,
        TransitionKind::CameraPull,
    ];
}

#[derive(Clone, Copy, Debug)]
pub struct ShotCamera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    pub rotation: f32,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub id: String,
    pub kind: ShotKind,
    pub start_time: f32,
    pub end_time: f32,
    pub line_indices: Vec<usize>,
    pub camera: ShotCamera,
}

#[derive(Clone, Copy, Debug)]
pub struct TransitionOut {
    pub kind: TransitionKind,
    pub start_time: f32,
    pub end_time: f32,
}

#[derive(Clone, Debug)]
pub struct Paragraph {
    pub id: String,
    pub kind: ParagraphKind,
    pub start_time: f32,
    pub lines: Vec<ProgramLine>,
    pub shots: Vec<Shot>,
    pub transition_out: Option<TransitionOut>,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub seed: String,
    pub paragraphs: Vec<Paragraph>,
}

fn pick_non_repeating<T: Copy + PartialEq>(pool: &[T], key: &str, prev: Option<T>) -> T {
    let base = (hash_str(key) as usize) % pool.len();
    for i in 0..pool.len() {
        let cand = pool[(base + i) % pool.len()];
        if Some(cand) != prev {
            return cand;
        }
    }
    pool[base]
}

/// Default word segmentation and lossless timing from Folia's sonnetSemantic.ts.
/// The pinned folia-lyrics port implements the full-line grapheme timeline and ICU word
/// boundaries. Work in grapheme indices first; convert display offsets to JS UTF-16 units.
fn build_segments(line: &folia_core::Line) -> Vec<Segment> {
    let ranges = folia_lyrics::graphemes(&line.text);
    let timeline = folia_lyrics::grapheme_timeline(line);
    let mut offsets = Vec::with_capacity(ranges.len() + 1);
    offsets.push(0);
    for range in &ranges {
        offsets.push(offsets.last().copied().unwrap() + line.text[range.clone()].encode_utf16().count());
    }

    let mut spans = folia_lyrics::word_spans(&line.text);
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
        let start_time = graphemes.first().unwrap().start_time;
        let end_time = graphemes.last().unwrap().end_time;
        // A whitespace run is its own part (layout later filters it); nonword
        // punctuation/symbols stick to the preceding part without changing any onsets.
        if span.blank && !text.trim().is_empty() && let Some(prev) = segments.last_mut() {
            prev.text.push_str(text);
            prev.end_offset = offsets[span.end];
            prev.end_time = prev.end_time.max(end_time);
            prev.graphemes.extend(graphemes);
        } else {
            segments.push(Segment {
                text: text.to_owned(), start_offset: offsets[span.start], end_offset: offsets[span.end],
                start_time, end_time, is_word_like: !span.blank, graphemes,
            });
        }
    }
    segments
}

fn split_oversized_draft(lines: Vec<ProgramLine>) -> Vec<Vec<ProgramLine>> {
    let mut out = Vec::new();
    let mut rem = lines;
    let mut guard = 0usize;
    while rem.len() > 6 || (rem.len() > 1 && rem.last().unwrap().render_end_time - rem[0].start_time > 18.0) {
        guard += 1;
        if guard > 256 {
            break;
        }
        let mut best_idx = rem.len().saturating_sub(1).min(4);
        let mut best_gap = f32::NEG_INFINITY;
        if rem.len() > 3 {
            for i in 2..(rem.len() - 1) {
                let gap = rem[i].start_time - rem[i - 1].render_end_time;
                if gap > best_gap {
                    best_gap = gap;
                    best_idx = i;
                }
            }
        }
        let split_at = best_idx.max(1).min(rem.len() - 1);
        let rest = rem.split_off(split_at);
        out.push(rem);
        rem = rest;
    }
    if !rem.is_empty() {
        out.push(rem);
    }
    out
}

fn classify_paragraph(lines: &[ProgramLine], idx: usize, total: usize) -> ParagraphKind {
    if lines.iter().any(|l| l.is_chorus || matches!(l.mood, ParagraphMood::Chorus)) {
        return ParagraphKind::Chorus;
    }
    if lines.iter().any(|l| matches!(l.mood, ParagraphMood::Outro)) || (total > 1 && idx == total - 1) {
        return ParagraphKind::Outro;
    }
    let span = lines.last().unwrap().render_end_time - lines[0].start_time;
    let words: usize = lines.iter().map(|l| l.segments.iter().filter(|s| s.is_word_like).count()).sum();
    let exclam: usize = lines
        .iter()
        .map(|l| l.full_text.chars().filter(|c| matches!(c, '!' | '?' | '！' | '？' | '…')).count())
        .sum();
    if span <= 3.5 || words <= 3 {
        ParagraphKind::Breath
    } else if exclam >= 2 || (words as f32) / span.max(1.0) > 2.5 {
        ParagraphKind::Lift
    } else {
        ParagraphKind::Verse
    }
}

fn group_lines_into_shots(lines: &[ProgramLine]) -> Vec<Vec<ProgramLine>> {
    let mut shots = Vec::new();
    let mut cur: Vec<ProgramLine> = Vec::new();
    let mut start_t = 0.0f32;
    for l in lines {
        if cur.is_empty() {
            start_t = l.start_time;
            cur.push(l.clone());
        } else {
            let span = l.render_end_time - start_t;
            if cur.len() < 4 && span <= 6.0 {
                cur.push(l.clone());
            } else {
                shots.push(cur);
                start_t = l.start_time;
                cur = vec![l.clone()];
            }
        }
    }
    if !cur.is_empty() {
        shots.push(cur);
    }
    shots
}

pub fn compile_song(song: &LyricSong) -> Program {
    build_program(song, song.sonnet_seed.as_deref().unwrap_or("sonnet"))
}

/// Official `ue(lines, seed)` program builder
pub fn build_program(song: &LyricSong, seed: &str) -> Program {
    if song.lines.is_empty() {
        return Program { seed: seed.to_string(), paragraphs: Vec::new() };
    }
    let mut prog_lines = Vec::with_capacity(song.lines.len());
    for (idx, line) in song.lines.iter().enumerate() {
        let next_start = song.lines.get(idx + 1).map_or(f32::INFINITY, |n| n.start);
        let render_end = line.end.min(next_start).max(line.start + 0.12);
        prog_lines.push(ProgramLine {
            source_index: idx,
            start_time: line.start,
            render_end_time: render_end,
            full_text: line.full_text.clone(),
            is_chorus: matches!(line.mood, ParagraphMood::Chorus),
            mood: line.mood,
            segments: build_segments(&song.source.lines[idx]),
        });
    }

    // Median positive gap * 2.5 clamped to [1.25, 3.5]
    let mut gaps: Vec<f32> = prog_lines
        .windows(2)
        .map(|w| w[1].start_time - w[0].render_end_time.min(w[1].start_time))
        .filter(|&g| g > 0.0)
        .collect();
    gaps.sort_by(f32::total_cmp);
    let median_gap = if gaps.is_empty() {
        0.5
    } else if gaps.len() % 2 == 0 {
        (gaps[gaps.len() / 2 - 1] + gaps[gaps.len() / 2]) * 0.5
    } else {
        gaps[gaps.len() / 2]
    };
    let gap_threshold = (median_gap * 2.5).clamp(1.25, 3.5);

    let mut drafts: Vec<Vec<ProgramLine>> = Vec::new();
    let mut cur: Vec<ProgramLine> = Vec::new();
    for (idx, pl) in prog_lines.iter().enumerate() {
        if idx > 0 {
            let prev = &prog_lines[idx - 1];
            let gap = pl.start_time - prev.render_end_time;
            let boundary = song.lines[idx - 1].paragraph_id != song.lines[idx].paragraph_id;
            if (boundary || gap >= gap_threshold) && !cur.is_empty() {
                drafts.extend(split_oversized_draft(std::mem::take(&mut cur)));
            }
        }
        cur.push(pl.clone());
    }
    if !cur.is_empty() {
        drafts.extend(split_oversized_draft(cur));
    }

    let total_p = drafts.len();
    let mut prev_shot_kind: Option<ShotKind> = None;
    let mut prev_trans: Option<TransitionKind> = None;
    let mut paragraphs = Vec::with_capacity(total_p);

    for (p_idx, p_lines) in drafts.iter().enumerate() {
        let p_kind = classify_paragraph(p_lines, p_idx, total_p);
        let shot_groups = group_lines_into_shots(p_lines);
        let mut shots = Vec::with_capacity(shot_groups.len());

        for (s_idx, s_lines) in shot_groups.iter().enumerate() {
            let joined: String = s_lines.iter().map(|l| l.full_text.as_str()).collect::<Vec<_>>().join("|");
            let mut kind = pick_non_repeating(
                &ShotKind::ALL,
                &format!("{seed}:{p_idx}:{s_idx}:{joined}"),
                prev_shot_kind,
            );
            let word_count: usize = s_lines
                .iter()
                .map(|l| l.segments.iter().filter(|s| s.is_word_like).count())
                .sum();
            if p_kind == ParagraphKind::Breath && s_idx == 0 && word_count <= 2 {
                kind = ShotKind::QuietTableau;
            }
            if p_kind == ParagraphKind::Chorus && kind == ShotKind::QuietTableau {
                kind = ShotKind::TypeImpact;
            }
            prev_shot_kind = Some(kind);

            let d = hash_str(&format!("{seed}:{p_idx}:{s_idx}:camera"));
            let f = ((d >> 16) & 255) as f32 / 255.0;
            let (base_z, span_z) = match kind {
                ShotKind::PosterBlocks => (1.02, 0.16),
                ShotKind::QuietTableau => (1.12, 0.20),
                _ => (1.22, 0.26),
            };
            let camera = ShotCamera {
                x: ((d & 255) as f32 / 255.0 - 0.5) * 0.18,
                y: (((d >> 8) & 255) as f32 / 255.0 - 0.5) * 0.14,
                zoom: base_z + f * span_z,
                rotation: (((d >> 24) & 255) as f32 / 255.0 - 0.5) * 0.08,
            };

            shots.push(Shot {
                id: format!("p{p_idx}-s{s_idx}"),
                kind,
                start_time: s_lines[0].start_time,
                end_time: s_lines.last().unwrap().render_end_time,
                line_indices: s_lines.iter().map(|l| l.source_index).collect(),
                camera,
            });
        }

        let p_start = p_lines[0].start_time;
        let p_end = p_lines.last().unwrap().render_end_time;
        let transition_out = if let Some(next_p) = drafts.get(p_idx + 1) {
            let next_start = next_p[0].start_time;
            let gap = next_start - p_end;
            let tk = pick_non_repeating(&TransitionKind::ALL, &format!("{seed}:{p_idx}:transition"), prev_trans);
            prev_trans = Some(tk);
            let dur = (if gap > 0.0 { gap * 0.5 } else { 0.2 }).clamp(0.16, 0.30);
            Some(TransitionOut {
                kind: tk,
                start_time: (next_start - dur).max(p_start),
                end_time: next_start,
            })
        } else {
            None
        };

        paragraphs.push(Paragraph {
            id: format!("sonnet-p{p_idx}"),
            kind: p_kind,
            start_time: p_start,
            lines: p_lines.clone(),
            shots,
            transition_out,
        });
    }

    Program { seed: seed.to_string(), paragraphs }
}

pub fn active_paragraph_index(program: &Program, t: f32) -> usize {
    for i in (0..program.paragraphs.len()).rev() {
        if t >= program.paragraphs[i].start_time {
            return i;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::build_song_from_lrc;

    #[test]
    fn shot_seed_and_camera_match_web_utf16_vectors() {
        // Captured from the pinned JS hash + camera formula (folia-major 20381e2).
        assert_eq!(hash_str("春天:0:0:小路上的雨"), 2_248_364_357);
        assert_eq!(hash_str("track:0:0:hello"), 2_850_844_810);
        assert_eq!(hash_str("👩‍💻"), 3_160_425_882);
        let song = build_song_from_lrc(r#"{"lines":[{"t":0,"d":5000,"x":"小路上的雨"}]}"#, 6000).unwrap();
        assert_eq!(compile_song(&song).seed, "sonnet");
        let seeded = build_song_from_lrc(r#"{"sonnetSeed":"春天","lines":[{"t":0,"d":5000,"x":"小路上的雨"}]}"#, 6000).unwrap();
        let program = compile_song(&seeded);
        assert_eq!(program.seed, "春天");
        let shot = &program.paragraphs[0].shots[0];
        assert_eq!(shot.kind, ShotKind::TypeImpact);
        assert_eq!(hash_str("春天:0:0:camera"), 1_055_423_220);
        let c = shot.camera;
        for (actual, js) in [(c.x, 0.0822352941), (c.y, -0.0030196078),
            (c.zoom, 1.4565490196), (c.rotation, -0.0205490196)] {
            assert!((actual - js).abs() < 1e-6, "{actual} != {js}");
        }
    }

    #[test]
    fn full_line_clusters_and_offsets_preserve_independently_timed_words() {
        // "Hello" is one display word, but its two parser words are sung far apart.
        // Spaces and trailing punctuation are displayed although absent from timed words.
        let input = r#"{"wordTimed":true,"lines":[{"t":0,"d":2400,"x":"Hello é👨‍👩‍👧‍👦!",
            "w":[{"t":100,"d":100,"x":"He"},{"t":900,"d":300,"x":"llo"},
                 {"t":1500,"d":100,"x":"é"},{"t":1800,"d":200,"x":"👨‍👩‍👧‍👦"}]}]}"#;
        let song = build_song_from_lrc(input, 3000).unwrap();
        let words = &song.source.lines[0].words;
        assert_eq!(words.len(), 4);
        let parts = build_segments(&song.source.lines[0]);
        assert_eq!(parts.iter().map(|s| s.text.as_str()).collect::<String>(), song.lines[0].full_text);
        assert_eq!(parts.last().unwrap().end_offset, 20); // JS UTF-16, not bytes or code points
        for pair in parts.windows(2) { assert_eq!(pair[0].end_offset, pair[1].start_offset); }
        let got: Vec<_> = parts.iter().flat_map(|p| &p.graphemes)
            .map(|g| (g.ch.as_str(), (g.start_time*1000.).round() as i32, (g.end_time*1000.).round() as i32))
            .collect();
        assert_eq!(got, [("H",100,150),("e",150,200),("l",900,1000),("l",1000,1100),
            ("o",1100,1200),(" ",1500,1500),("é",1500,1600),("👨‍👩‍👧‍👦",1800,2000),("!",2000,2000)]);
    }
}
