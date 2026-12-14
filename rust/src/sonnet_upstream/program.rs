// Verbatim port of official Folia `VisualizerSonnet-JLIbaZcW.js` program/paragraph/shot planner.

use crate::lyrics::{DemoSong, ParagraphMood};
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
    pub end_time: f32,
    pub render_end_time: f32,
    pub full_text: String,
    pub is_chorus: bool,
    pub mood: ParagraphMood,
    pub segments: Vec<Segment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParagraphKind {
    Chorus,
    Break,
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
pub struct Cue {
    pub at: f32,
    pub duration: f32,
    pub is_accent: bool,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub id: String,
    pub kind: ShotKind,
    pub start_time: f32,
    pub end_time: f32,
    pub line_indices: Vec<usize>,
    pub cues: Vec<Cue>,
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
    pub end_time: f32,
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

fn is_cjk_char(c: char) -> bool {
    let u = c as u32;
    (0x4E00..=0x9FFF).contains(&u)
        || (0x3040..=0x30FF).contains(&u)
        || (0x3400..=0x4DBF).contains(&u)
        || (0xAC00..=0xD7AF).contains(&u)
}

fn is_word_like_str(s: &str) -> bool {
    s.chars().any(|c| c.is_alphanumeric() || is_cjk_char(c))
}

/// Official `se(line)` word/character segmentation:
/// CJK characters become individual timed segments (matching `Intl.Segmenter` + karaoke per-char timing
/// in official Sonnet PV typography), while Latin/numeric tokens stay grouped as whole words (`QQ`, `NaYo`).
fn build_segments(line: &crate::lyrics::LyricLine) -> Vec<Segment> {
    // Flatten all timed chars from line.segments
    let mut flat_chars: Vec<(char, f32, f32)> = Vec::new();
    for seg in &line.segments {
        if !seg.chars.is_empty() {
            for ch in &seg.chars {
                if let Some(c) = ch.ch.chars().next() {
                    flat_chars.push((c, ch.start, ch.end.max(ch.start + 0.05)));
                }
            }
        } else {
            let cs: Vec<char> = seg.text.chars().collect();
            let n = cs.len().max(1) as f32;
            let dur = (seg.end - seg.start).max(0.12);
            for (i, c) in cs.into_iter().enumerate() {
                flat_chars.push((c, seg.start + dur * (i as f32) / n, seg.start + dur * ((i + 1) as f32) / n));
            }
        }
    }
    if flat_chars.is_empty() && !line.full_text.trim().is_empty() {
        let cs: Vec<char> = line.full_text.trim().chars().collect();
        let n = cs.len().max(1) as f32;
        let dur = (line.end - line.start).max(0.2);
        for (i, c) in cs.into_iter().enumerate() {
            flat_chars.push((c, line.start + dur * (i as f32) / n, line.start + dur * ((i + 1) as f32) / n));
        }
    }

    let mut segs: Vec<Segment> = Vec::new();
    let mut offset = 0usize;
    let mut i = 0usize;
    while i < flat_chars.len() {
        let (c, st, en) = flat_chars[i];
        if c.is_whitespace() {
            offset += c.len_utf8();
            i += 1;
            continue;
        }
        if is_cjk_char(c) {
            let s = c.to_string();
            let len = s.len();
            segs.push(Segment {
                text: s.clone(),
                start_offset: offset,
                end_offset: offset + len,
                start_time: st,
                end_time: en.max(st + 0.06),
                is_word_like: true,
                graphemes: vec![Grapheme { ch: s, start_time: st, end_time: en }],
            });
            offset += len;
            i += 1;
        } else if c.is_alphanumeric() || c == '\'' || c == '-' {
            let start_off = offset;
            let mut text = String::new();
            let mut graphemes = Vec::new();
            let first_t = st;
            let mut last_t = en;
            while i < flat_chars.len() {
                let (cc, cst, cen) = flat_chars[i];
                if cc.is_alphanumeric() || cc == '\'' || cc == '-' {
                    text.push(cc);
                    graphemes.push(Grapheme { ch: cc.to_string(), start_time: cst, end_time: cen });
                    last_t = last_t.max(cen);
                    offset += cc.len_utf8();
                    i += 1;
                } else {
                    break;
                }
            }
            segs.push(Segment {
                text,
                start_offset: start_off,
                end_offset: offset,
                start_time: first_t,
                end_time: last_t.max(first_t + 0.06),
                is_word_like: true,
                graphemes,
            });
        } else {
            // Punctuation: attach to previous segment if present (official se() behavior)
            let s = c.to_string();
            let len = s.len();
            if let Some(prev) = segs.last_mut() {
                prev.text.push(c);
                prev.end_offset += len;
                prev.end_time = prev.end_time.max(en);
                prev.graphemes.push(Grapheme { ch: s, start_time: st, end_time: en });
            } else {
                segs.push(Segment {
                    text: s.clone(),
                    start_offset: offset,
                    end_offset: offset + len,
                    start_time: st,
                    end_time: en.max(st + 0.06),
                    is_word_like: false,
                    graphemes: vec![Grapheme { ch: s, start_time: st, end_time: en }],
                });
            }
            offset += len;
            i += 1;
        }
    }
    segs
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

/// Official `ue(lines, seed)` program builder
pub fn build_program(song: &DemoSong, seed: &str) -> Program {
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
            end_time: line.end.max(line.start + 0.12),
            render_end_time: render_end,
            full_text: line.full_text.clone(),
            is_chorus: matches!(line.mood, ParagraphMood::Chorus),
            mood: line.mood,
            segments: build_segments(line),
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

            let all_segs: Vec<&Segment> = s_lines
                .iter()
                .flat_map(|l| l.segments.iter())
                .filter(|s| !s.text.is_empty())
                .collect();
            let seg_len = all_segs.len();
            let cues = all_segs
                .iter()
                .enumerate()
                .map(|(i, s)| Cue {
                    at: s.start_time,
                    duration: (s.end_time - s.start_time).max(0.08),
                    is_accent: i + 1 == seg_len,
                })
                .collect();

            shots.push(Shot {
                id: format!("p{p_idx}-s{s_idx}"),
                kind,
                start_time: s_lines[0].start_time,
                end_time: s_lines.last().unwrap().render_end_time,
                line_indices: s_lines.iter().map(|l| l.source_index).collect(),
                cues,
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
            end_time: p_end,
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
