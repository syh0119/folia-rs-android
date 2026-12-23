//! Hanabi typography layout engine (`Nn`, `Mn`, `On`), 11 animated block styles (`cn`),
//! 17 enter / 7 exit / 8 sing kinetic glyph animations (`Ut`, `Wt`, `Gt`),
//! hard shadows, outlines, halos, RGB chromatic split, flip/split halves, wipe clip, type cursor, underline,
//! and outro credits (`er`, `Zn`, `Qn`).
//! Ported 1:1 from `createHanabiPixiRuntime.js`.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use super::fireworks::SpriteInstance;
use super::geom::{
    TriVertex, Xform2D, push_circle, push_polyline, push_quad_pts, push_rect, push_round_rect,
    push_ticket,
};
use super::hash::{
    SeedRng, clamp01, ease_in_back, ease_in_out_cubic, ease_out_back, ease_out_cubic,
    ease_out_expo, ease_out_quart, exp_cos_ring, exp_sin_ring, hash_u32_pair, lerp, smoothstep,
};
use super::palette::{
    HanabiPalette, LIGHT_INK, darken_u32, fallback_bg_for_paper, mix_u32, resolve_ink_tints,
    rgb_u32_to_rgba,
};
use super::program::{
    BlockStyle, EnterAnim, ExitAnim, LayoutKind, RectBox, SingAnim, TextSpec,
};
use super::textures::SpriteId;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct HanabiGlyphInstance {
    pub center_px: [f32; 2],
    pub half_size_px: [f32; 2],
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    pub rot_skew_scale: [f32; 4], // [glyph rotation, skew_x, holder cos, holder sin]
    pub clip_min: [f32; 2],       // screen-space clip min (pixel coords)
    pub clip_max: [f32; 2],       // screen-space clip max (pixel coords)
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphAnchor {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub sung_at: f32,
    pub sung_end: f32,
    pub landed_at: f32,
    pub alpha: f32,
    pub blank: bool,
}

#[derive(Clone, Copy, Debug)]
struct GlyphPose {
    dx: f32,
    dy: f32,
    scale_x: f32,
    scale_y: f32,
    rotation: f32,
    alpha: f32,
    skew: f32,
    scramble: i32,
    rgb_split: f32,
    blur: f32,
    split: f32,
    backside: bool,
    reveal: f32,
}

impl Default for GlyphPose {
    fn default() -> Self {
        Self {
            dx: 0.0,
            dy: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            alpha: 1.0,
            skew: 0.0,
            scramble: -1,
            rgb_split: 0.0,
            blur: 0.0,
            split: 0.0,
            backside: false,
            reveal: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SingPose {
    dx: f32,
    dy: f32,
    scale: f32,
    scale_x: f32,
    scale_y: f32,
    rotation: f32,
    flash: f32,
    glow: f32,
    color: f32,
}

impl SingPose {
    fn one() -> Self {
        Self {
            scale: 1.0,
            scale_x: 1.0,
            scale_y: 1.0,
            ..Default::default()
        }
    }
}

#[inline]
fn enter_dur(e: EnterAnim) -> f32 {
    match e {
        EnterAnim::Pop => 0.45,
        EnterAnim::Drop => 0.62,
        EnterAnim::Rise => 0.60,
        EnterAnim::Spin => 0.62,
        EnterAnim::Wipe => 0.42,
        EnterAnim::Type => 0.12,
        EnterAnim::Scramble => 0.75,
        EnterAnim::Stretch => 0.55,
        EnterAnim::Elastic => 0.85,
        EnterAnim::Split => 0.50,
        EnterAnim::Spiral => 0.85,
        EnterAnim::Flip => 0.55,
        EnterAnim::Glitch => 0.60,
        EnterAnim::Stamp => 0.50,
        EnterAnim::Wave => 0.75,
        EnterAnim::Zoom => 0.60,
        EnterAnim::Burst => 0.75,
    }
}

#[inline]
fn block_lag(e: EnterAnim) -> f32 {
    match e {
        EnterAnim::Drop => 0.40,
        EnterAnim::Rise => 0.30,
        EnterAnim::Spin => 0.20,
        EnterAnim::Stretch | EnterAnim::Elastic => 0.10,
        EnterAnim::Split | EnterAnim::Wave | EnterAnim::Burst => 0.30,
        EnterAnim::Spiral => 0.45,
        EnterAnim::Flip => 0.15,
        EnterAnim::Stamp => 0.35,
        EnterAnim::Zoom => 0.25,
        _ => 0.0,
    }
}

#[inline]
fn stagger_mul(e: EnterAnim) -> f32 {
    match e {
        EnterAnim::Burst => 0.35,
        EnterAnim::Zoom => 0.60,
        EnterAnim::Stamp => 1.35,
        _ => 1.0,
    }
}

#[inline]
fn is_cjk_char(ch: char) -> bool {
    let cp = ch as u32;
    (0x1100..=0x11FF).contains(&cp)
        || (0x2E80..=0x2FFF).contains(&cp)
        || (0x3000..=0x303F).contains(&cp)
        || (0x3040..=0x30FF).contains(&cp)
        || (0x3100..=0x31FF).contains(&cp)
        || (0x3200..=0x9FFF).contains(&cp)
        || (0xAC00..=0xD7AF).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE30..=0xFE4F).contains(&cp)
        || (0xFF00..=0xFFEF).contains(&cp)
        || (0x20000..=0x3134F).contains(&cp)
}

#[inline]
fn is_vertical_rot_punct(ch: char) -> bool {
    matches!(ch, 'ー' | '—' | '―' | '─' | '～' | '〜' | '…' | '‥' | '－' | '-' | '_' | '=' | '~')
}

#[derive(Clone, Copy, Debug)]
struct BlockMetrics {
    tracking: f32,
    word_gap: f32,
    line_height: f32,
    min_advance: f32,
    stair_step: f32,
    padding: f32,
}

fn block_metrics(style: BlockStyle, hard_shadow: bool) -> BlockMetrics {
    let mut m = match style {
        BlockStyle::None => BlockMetrics { tracking: 0.02, word_gap: 0.12, line_height: 1.12, min_advance: 0.0, stair_step: 0.0, padding: 0.10 },
        BlockStyle::Tile => BlockMetrics { tracking: 0.14, word_gap: 0.12, line_height: 1.30, min_advance: 0.86, stair_step: 0.0, padding: 0.10 },
        BlockStyle::Band => BlockMetrics { tracking: 0.04, word_gap: 0.14, line_height: 1.42, min_advance: 0.0, stair_step: 0.0, padding: 0.30 },
        BlockStyle::Slant => BlockMetrics { tracking: 0.04, word_gap: 0.72, line_height: 1.42, min_advance: 0.0, stair_step: 0.0, padding: 0.36 },
        BlockStyle::Double => BlockMetrics { tracking: 0.04, word_gap: 0.68, line_height: 1.50, min_advance: 0.0, stair_step: 0.0, padding: 0.40 },
        BlockStyle::Pill => BlockMetrics { tracking: 0.04, word_gap: 0.60, line_height: 1.42, min_advance: 0.0, stair_step: 0.0, padding: 0.40 },
        BlockStyle::Split => BlockMetrics { tracking: 0.04, word_gap: 0.58, line_height: 1.42, min_advance: 0.0, stair_step: 0.0, padding: 0.30 },
        BlockStyle::Ticket => BlockMetrics { tracking: 0.05, word_gap: 0.72, line_height: 1.48, min_advance: 0.0, stair_step: 0.0, padding: 0.45 },
        BlockStyle::Marker => BlockMetrics { tracking: 0.03, word_gap: 0.14, line_height: 1.30, min_advance: 0.0, stair_step: 0.0, padding: 0.14 },
        BlockStyle::Outline => BlockMetrics { tracking: 0.04, word_gap: 0.30, line_height: 1.55, min_advance: 0.0, stair_step: 0.0, padding: 0.32 },
        BlockStyle::Circle => BlockMetrics { tracking: 0.24, word_gap: 0.14, line_height: 1.40, min_advance: 0.95, stair_step: 0.0, padding: 0.12 },
        BlockStyle::Stair => BlockMetrics { tracking: 0.06, word_gap: 0.12, line_height: 1.60, min_advance: 0.82, stair_step: 0.16, padding: 0.30 },
    };
    if hard_shadow {
        m.padding += 0.08;
    }
    m
}

struct WordItem {
    text: String,
    start: usize,
    end: usize,
    blank: bool,
    space: bool,
    scale: f32,
}

fn is_function_word(s: &str) -> bool {
    if s.chars().count() == 1 {
        let ch = s.chars().next().unwrap();
        if "的了在把是我你他她它们和与也就都着过吗呢吧啊呀哦被让给从向到这那之而又很のはがをにでともへやねよかな".contains(ch) {
            return true;
        }
    }
    matches!(
        s.to_ascii_lowercase().as_str(),
        "a" | "an" | "the" | "of" | "to" | "in" | "on" | "at" | "me" | "my" | "with" | "and" | "or" | "is" | "i" | "you" | "it" | "by" | "for"
    )
}

fn segment_line_words(line: &crate::lyrics::LyricLine, chars: &[(char, f32, f32)]) -> Vec<WordItem> {
    let mut out = Vec::new();
    let mut c_cursor = 0usize;
    if !line.segments.is_empty() {
        for w in &line.segments {
            let wlen = w.text.chars().count();
            if wlen == 0 {
                continue;
            }
            let space = w.text.trim().is_empty();
            let has_alnum = w.text.chars().any(|c| c.is_alphanumeric());
            out.push(WordItem {
                text: w.text.clone(),
                start: c_cursor,
                end: c_cursor + wlen,
                blank: space || !has_alnum,
                space,
                scale: 1.0,
            });
            c_cursor += wlen;
        }
    }
    if c_cursor != chars.len() {
        out.clear();
        for (idx, &(ch, _, _)) in chars.iter().enumerate() {
            let space = ch.is_whitespace();
            out.push(WordItem {
                text: ch.to_string(),
                start: idx,
                end: idx + 1,
                blank: space || !ch.is_alphanumeric(),
                space,
                scale: 1.0,
            });
        }
    }
    out
}

fn compute_word_scales(words: &mut [WordItem], emphasis: f32, seed: &str) {
    let mut rng = SeedRng::from_seed(&format!("{seed}:word-scale"));
    let i = clamp01(emphasis);
    let mut hero_idx: Option<usize> = None;
    let mut hero_len = 0usize;
    for (idx, w) in words.iter().enumerate() {
        if !(w.blank || is_function_word(&w.text)) {
            let clen = w.text.chars().count();
            if hero_idx.is_none() || clen >= hero_len {
                hero_idx = Some(idx);
                hero_len = clen;
            }
        }
    }
    let non_blank = words.iter().filter(|w| !w.blank).count();
    for (idx, w) in words.iter_mut().enumerate() {
        let r = rng.next_f32();
        w.scale = if w.space {
            1.0
        } else if w.blank {
            1.0 - 0.2 * i
        } else if non_blank <= 1 {
            1.0
        } else if Some(idx) == hero_idx {
            1.0 + 0.8 * i
        } else if is_function_word(&w.text) {
            (1.0 - 0.32 * i).max(0.6)
        } else {
            1.0 + (r - 0.5) * 0.45 * i
        };
    }
}

/// Min-max balanced line wrapper matching `Mn` (`createHanabiPixiRuntime.js` L3771).
fn dp_wrap_runs(lengths: &[f32], spaces: &[bool], gaps: &[f32], max_lines: usize, pen: Option<&[f32]>) -> Vec<Vec<usize>> {
    let n = lengths.len();
    if n == 0 {
        return Vec::new();
    }
    let non_sp = spaces.iter().filter(|&&s| !s).count().max(1);
    let max_k = max_lines.clamp(1, non_sp);
    let seg_len = |a: usize, b: usize| -> f32 {
        let mut l = a;
        let mut r = b;
        while l <= r && spaces[l] {
            l += 1;
        }
        while r >= l && spaces[r] {
            r -= 1;
        }
        let mut sum = 0.0;
        for i in l..=r {
            sum += lengths[i] + if i > l { gaps[i] } else { 0.0 };
        }
        sum
    };
    let mut dp = vec![vec![f32::INFINITY; n + 1]; max_k + 1];
    let mut prev = vec![vec![0usize; n + 1]; max_k + 1];
    dp[0][0] = 0.0;
    for k in 1..=max_k {
        for j in 1..=n {
            for i in (k - 1)..j {
                if !dp[k - 1][i].is_finite() {
                    continue;
                }
                if !(i..j).any(|idx| !spaces[idx]) {
                    continue;
                }
                let p_cost = if i > 0 { pen.and_then(|p| p.get(i).copied()).unwrap_or(0.0) } else { 0.0 };
                let cand = dp[k - 1][i].max(seg_len(i, j - 1) + p_cost);
                if cand < dp[k][j] - 1e-6 {
                    dp[k][j] = cand;
                    prev[k][j] = i;
                }
            }
        }
    }
    let mut k = max_k;
    while k > 1 && !dp[k][n].is_finite() {
        k -= 1;
    }
    let mut out = Vec::with_capacity(k);
    let mut cur = n;
    for row in (1..=k).rev() {
        let p = prev[row][cur];
        out.push((p..cur).collect());
        cur = p;
    }
    out.reverse();
    out
}

#[derive(Clone, Debug)]
struct PlacedGlyph {
    char_str: String,
    x: f32,
    y: f32,
    size: f32,
    advance: f32,
    angle: f32,
    rotation: f32,
    box_w: f32,
    box_h: f32,
    row: usize,
    word: usize,
    blank: bool,
}

#[derive(Clone, Debug)]
struct StripPoint {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    s: f32,
}

#[derive(Clone, Debug)]
struct GroupRect {
    cx: f32,
    cy: f32,
    angle: f32,
    length: f32,
    thickness: f32,
    curved: bool,
    points: Vec<StripPoint>,
}

fn compute_group_rect(glyphs: &[PlacedGlyph], indices: &[usize], pad_l: f32, pad_t: f32) -> Option<GroupRect> {
    let items: Vec<&PlacedGlyph> = indices.iter().map(|&i| &glyphs[i]).filter(|g| !g.blank).collect();
    if items.is_empty() {
        return None;
    }
    let mut s_sum = 0.0f32;
    let mut c_sum = 0.0f32;
    for g in &items {
        s_sum += g.angle.sin();
        c_sum += g.angle.cos();
    }
    let s = s_sum.atan2(c_sum);
    let (ls, cs) = s.sin_cos();
    let nx = -ls;
    let ny = cs;
    let f = items[0];
    let mut min_u = f32::INFINITY;
    let mut max_u = f32::NEG_INFINITY;
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut curved = false;
    for g in &items {
        let diff = (g.angle - s).sin().atan2((g.angle - s).cos()).abs();
        if diff > 0.08 {
            curved = true;
        }
        let dx = g.x - f.x;
        let dy = g.y - f.y;
        let u = dx * cs + dy * ls;
        let v = dx * nx + dy * ny;
        min_u = min_u.min(u - g.advance * 0.5);
        max_u = max_u.max(u + g.advance * 0.5);
        min_v = min_v.min(v - g.size * 0.56);
        max_v = max_v.max(v + g.size * 0.56);
    }
    let cu = (min_u + max_u) * 0.5;
    let cv = (min_v + max_v) * 0.5;
    let mut rect = GroupRect {
        cx: f.x + cs * cu + nx * cv,
        cy: f.y + ls * cu + ny * cv,
        angle: s,
        length: max_u - min_u + pad_l * 2.0,
        thickness: max_v - min_v + pad_t * 2.0,
        curved,
        points: Vec::new(),
    };
    if curved {
        let edge_pt = |g: &PlacedGlyph, sign: f32, pad: f32| -> StripPoint {
            StripPoint {
                x: g.x + g.angle.cos() * (g.advance * 0.5 + pad) * sign,
                y: g.y + g.angle.sin() * (g.advance * 0.5 + pad) * sign,
                nx: -g.angle.sin(),
                ny: g.angle.cos(),
                s: 0.0,
            }
        };
        let mut pts = Vec::with_capacity(items.len() + 1);
        pts.push(edge_pt(items[0], -1.0, pad_l));
        for k in 1..items.len() {
            let a = edge_pt(items[k - 1], 1.0, 0.0);
            let b = edge_pt(items[k], -1.0, 0.0);
            pts.push(StripPoint {
                x: (a.x + b.x) * 0.5,
                y: (a.y + b.y) * 0.5,
                nx: (a.nx + b.nx) * 0.5,
                ny: (a.ny + b.ny) * 0.5,
                s: 0.0,
            });
        }
        pts.push(edge_pt(items[items.len() - 1], 1.0, pad_l));
        let mut arc = 0.0f32;
        for k in 0..pts.len() {
            if k > 0 {
                arc += (pts[k].x - pts[k - 1].x).hypot(pts[k].y - pts[k - 1].y);
            }
            let nlen = pts[k].nx.hypot(pts[k].ny).max(1.0);
            pts[k].nx /= nlen;
            pts[k].ny /= nlen;
            pts[k].s = arc;
        }
        rect.points = pts;
    }
    Some(rect)
}

#[derive(Clone, Debug)]
struct BlockNode {
    style: BlockStyle,
    anchor_mode: u8, // 0=center, 1=start, 2=bottom
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    thickness: f32,
    unit: f32,
    enter_start: f32,
    enter_dur: f32,
    exit_start: f32,
    exit_end: f32,
    primary_color: u32,
    secondary_color: u32,
    rand: [f32; 4],
    to_center_x: f32,
    to_center_y: f32,
    curved_pts: Vec<StripPoint>,
    double_ox: f32,
    double_oy: f32,
}

#[derive(Clone, Debug)]
struct GlyphNode {
    index: usize,
    char_str: String,
    x: f32,
    y: f32,
    size: f32,
    rotation: f32,
    angle: f32,
    advance: f32,
    tint: u32,
    sung_tint: u32,
    flash_tint: u32,
    back_tint: u32,
    shadow_tint: u32,
    outline_tint: u32,
    enter_start: f32,
    landed: f32,
    exit_start: f32,
    exit_end: f32,
    sung_at: f32,
    sung_end: f32,
    rand: [f32; 4],
    to_center_x: f32,
    to_center_y: f32,
    dir_x: f32,
    dir_y: f32,
}

#[derive(Clone, Debug)]
struct UnderlineBar {
    member_indices: Vec<usize>,
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    thick: f32,
    from: f32,
    to: f32,
    color: u32,
}

pub struct BuiltText {
    pub bounds: RectBox,
    pub font_px: f32,
    pub vertical: bool,
    pub spec: TextSpec,
    pub glow_color: u32,
    pub accent_color: u32,
    enter_dur_val: f32,
    enter_min: f32,
    enter_max: f32,
    motion: f32,
    slide_distance: f32,
    stamp_times: Vec<f32>,
    stamp_amp: f32,
    scramble_pool: Vec<String>,
    blocks: Vec<BlockNode>,
    glyphs: Vec<GlyphNode>,
    underlines: Vec<UnderlineBar>,
    font_style: FontStyleKind,
    total_glyph_slots: usize,
    slot_timings: Vec<(f32, f32, f32)>, // (sung_at, sung_end, landed_at)
}

fn eval_enter_anim(
    kind: EnterAnim,
    t_norm: f32,
    elapsed: f32,
    rand: [f32; 4],
    to_cx: f32,
    to_cy: f32,
    dx_dir: f32,
    dy_dir: f32,
    motion: f32,
) -> GlyphPose {
    let mut r = GlyphPose::default();
    if t_norm >= 1.0 {
        return r;
    }
    let i = clamp01(t_norm);
    let [a, o, s, _] = rand;
    match kind {
        EnterAnim::Pop => {
            let e = ease_out_back(i, 2.4);
            r.scale_y = e * (1.0 + 0.14 * exp_sin_ring(i, 14.0, 3.0));
            r.scale_x = e * (1.0 - 0.10 * exp_sin_ring(i, 14.0, 3.0));
            r.rotation = (a - 0.5) * 0.7 * (1.0 - ease_out_cubic(i));
            r.dy = 0.25 * (1.0 - ease_out_cubic(i));
            r.alpha = clamp01(i * 6.0);
        }
        EnterAnim::Drop => {
            if i < 0.48 {
                let e = i / 0.48;
                r.dy = -2.4 * (1.0 - e * e);
                r.scale_y = 1.0 + 0.3 * e;
                r.scale_x = 1.0 - 0.12 * e;
            } else {
                let e = (i - 0.48) / 0.52;
                r.dy = -0.32 * (e * PI * 2.0).sin().abs() * (-3.0 * e).exp() * (1.0 - e);
                r.scale_y = 1.0 - 0.3 * exp_cos_ring(e, 16.0, 4.0);
                r.scale_x = 1.0 + 0.22 * exp_cos_ring(e, 16.0, 4.0);
            }
            r.alpha = clamp01(i * 7.0);
        }
        EnterAnim::Rise => {
            let e = ease_out_cubic(clamp01(i / 0.58));
            r.dy = 1.7 * (1.0 - e);
            if i < 0.58 {
                r.scale_y = 1.0 + 0.55 * (1.0 - e);
                r.scale_x = 1.0 - 0.28 * (1.0 - e);
            } else {
                let k = (i - 0.58) / 0.42;
                r.scale_y = 1.0 - 0.2 * exp_sin_ring(k, 11.0, 2.5);
                r.scale_x = 1.0 + 0.16 * exp_sin_ring(k, 11.0, 2.5);
                r.dy += 0.08 * exp_sin_ring(k, 11.0, 2.5);
            }
            r.alpha = clamp01(i * 4.0);
        }
        EnterAnim::Spin => {
            let e = ease_out_back(i, 1.9);
            r.rotation = -2.6 * (1.0 - e) * if a < 0.5 { 1.0 } else { -1.0 };
            let sc = 0.15 + 0.85 * e;
            r.scale_x = sc;
            r.scale_y = sc;
            r.dx = -0.7 * (1.0 - ease_out_cubic(i)) * dx_dir;
            r.dy = -0.7 * (1.0 - ease_out_cubic(i)) * dy_dir - 0.3 * (PI * i).sin() * (1.0 - i);
            r.alpha = clamp01(i * 4.0);
        }
        EnterAnim::Wipe => {
            let e = ease_out_cubic(i);
            r.reveal = ease_out_cubic(clamp01(i / 0.8));
            r.dx = -0.35 * (1.0 - e) * dx_dir;
            r.dy = -0.35 * (1.0 - e) * dy_dir;
            r.skew = -0.3 * (1.0 - e);
            r.alpha = clamp01(i * 8.0);
        }
        EnterAnim::Type => {
            r.alpha = if i > 0.0 { 1.0 } else { 0.0 };
            let sc = 1.0 + 0.3 * (1.0 - clamp01(i / 0.6)).powi(2);
            r.scale_x = sc;
            r.scale_y = sc;
        }
        EnterAnim::Scramble => {
            r.alpha = clamp01(i * 8.0);
            if i < 0.72 {
                let tick = (elapsed * 22.0).floor() as i32;
                let seed_a = (a * 1e6).floor() as i32;
                let seed_o = (o * 1e6).floor() as i32;
                r.scramble = (hash_u32_pair(tick, seed_a) * 1e6).floor() as i32;
                r.dy = (hash_u32_pair(tick + 7, seed_o) - 0.5) * 0.12;
                r.alpha *= 0.75 + 0.25 * hash_u32_pair(tick + 13, 1);
            } else {
                let sc = 1.0 + 0.16 * (1.0 - (i - 0.72) / 0.28).powi(2);
                r.scale_x = sc;
                r.scale_y = sc;
            }
        }
        EnterAnim::Stretch => {
            let e = (1.0 - i).powi(3);
            r.scale_x = 1.0 + 2.0 * e - 0.16 * exp_sin_ring(i, 13.0, 3.0);
            r.scale_y = 1.0 - 0.72 * e + 0.12 * exp_sin_ring(i, 13.0, 3.0);
            r.dx = -1.4 * e * dx_dir;
            r.dy = -1.4 * e * dy_dir;
            r.alpha = clamp01(i * 5.0);
        }
        EnterAnim::Elastic => {
            let ang = a * TAU;
            let amp = (-4.2 * i).exp() * (i * PI * 4.5).cos() * (1.0 - i);
            r.dx = ang.cos() * 1.6 * amp;
            r.dy = ang.sin() * 1.6 * amp;
            r.rotation = (o - 0.5) * 0.8 * amp;
            r.scale_x = 1.0 + 0.18 * amp.abs();
            r.scale_y = 1.0 - 0.12 * amp.abs();
            r.alpha = clamp01(i * 5.0);
        }
        EnterAnim::Split => {
            r.split = 1.0 - ease_out_expo(clamp01(i / 0.8));
            if i > 0.8 {
                let k = (i - 0.8) / 0.2;
                r.scale_x = 1.0 + 0.1 * exp_sin_ring(k, 10.0, 2.0);
                r.scale_y = 1.0 - 0.08 * exp_sin_ring(k, 10.0, 2.0);
            }
            r.alpha = clamp01(i * 5.0);
        }
        EnterAnim::Spiral => {
            let e = ease_out_cubic(i);
            let rad = 3.4 * (1.0 - e);
            let ang = a * TAU + PI * 2.5 * (1.0 - e);
            r.dx = ang.cos() * rad;
            r.dy = ang.sin() * rad * 0.8;
            r.rotation = -TAU * (1.0 - e) * if o < 0.5 { 1.0 } else { -1.0 };
            let sc = 0.25 + 0.75 * ease_out_back(i, 1.5);
            r.scale_x = sc;
            r.scale_y = sc;
            r.alpha = clamp01(i * 3.0);
        }
        EnterAnim::Flip => {
            let e = PI * 2.5 * (1.0 - ease_out_cubic(i));
            r.scale_x = e.cos();
            r.backside = r.scale_x < 0.0;
            r.scale_y = 1.0 + 0.08 * e.sin();
            r.dy = -0.3 * (PI * i).sin() * (1.0 - i);
            r.alpha = clamp01(i * 6.0);
        }
        EnterAnim::Glitch => {
            if i < 0.8 {
                let tick = (elapsed * 24.0).floor() as i32;
                let sa = (a * 1e6).floor() as i32;
                let w = 1.0 - i / 0.8;
                let r0 = hash_u32_pair(tick, sa);
                let r1 = hash_u32_pair(tick, sa + 1);
                let r2 = hash_u32_pair(tick, sa + 2);
                let r3 = hash_u32_pair(tick, sa + 3);
                r.dx = if r1 > 0.35 { (r0 - 0.5) * 0.9 * w } else { 0.0 };
                r.rgb_split = (0.05 + 0.13 * r2) * w;
                r.skew = if r3 > 0.7 { (r0 - 0.5) * 0.9 * w } else { 0.0 };
                r.scale_x = if r1 > 0.82 { 1.0 + 0.4 * w } else { 1.0 };
                r.alpha = clamp01(i * 10.0) * if hash_u32_pair(tick, sa + 4) > 0.18 { 1.0 } else { 0.25 };
            }
        }
        EnterAnim::Stamp => {
            if i < 0.5 {
                let k = i / 0.5;
                let sc = 2.6 - 1.6 * (k * k);
                r.scale_x = sc;
                r.scale_y = sc;
                r.rotation = (a - 0.5) * 0.35 * (1.0 - k);
                r.alpha = clamp01(k * 2.2);
            } else {
                let k = (i - 0.5) / 0.5;
                r.scale_x = 1.0 + 0.22 * exp_cos_ring(k, 17.0, 4.0);
                r.scale_y = 1.0 - 0.22 * exp_cos_ring(k, 17.0, 4.0);
            }
        }
        EnterAnim::Wave => {
            let e = (1.0 - i).powf(1.5);
            r.dy = 1.1 * e * (i * PI * 3.0).cos();
            r.rotation = 0.4 * e * (i * PI * 3.0).sin();
            r.scale_y = 1.0 + 0.18 * e * (i * PI * 3.0 + 0.6).sin();
            r.alpha = clamp01(i * 4.0);
        }
        EnterAnim::Zoom => {
            let e = 1.8 * (1.0 - ease_out_expo(i));
            let sc = 1.0 + e * 1.5;
            r.scale_x = sc;
            r.scale_y = sc;
            r.dx = -to_cx * e;
            r.dy = -to_cy * e;
            r.blur = (1.0 - i).powf(1.4);
            r.alpha = clamp01(i * 3.5);
        }
        EnterAnim::Burst => {
            let e = ease_out_back(i, 1.8);
            r.dx = to_cx * (1.0 - e);
            r.dy = to_cy * (1.0 - e);
            let sc = 0.2 + 0.8 * ease_out_back(clamp01(i * 1.3), 1.6);
            r.scale_x = sc;
            r.scale_y = sc;
            r.rotation = (s - 0.5) * 4.0 * (1.0 - ease_out_cubic(i));
            r.alpha = clamp01(i * 6.0);
        }
    }
    if (motion - 1.0).abs() > 1e-4 {
        r.dx *= motion;
        r.dy *= motion;
        r.rotation *= motion;
        r.skew *= motion;
        r.rgb_split *= motion;
        r.scale_x = 1.0 + (r.scale_x - 1.0) * motion;
        r.scale_y = 1.0 + (r.scale_y - 1.0) * motion;
    }
    r
}

fn eval_exit_anim(
    kind: ExitAnim,
    t_norm: f32,
    elapsed: f32,
    rand: [f32; 4],
    to_cx: f32,
    to_cy: f32,
    dx_dir: f32,
    dy_dir: f32,
    slide_distance: f32,
    motion: f32,
) -> GlyphPose {
    let mut r = GlyphPose::default();
    if t_norm <= 0.0 {
        return r;
    }
    let i = clamp01(t_norm);
    let [a, o, s, _] = rand;
    match kind {
        ExitAnim::Ascend => {
            let e = i * i * i;
            let bump = if i < 0.22 { ((i / 0.22) * PI).sin() * 0.12 } else { 0.0 };
            r.dy = bump - 2.8 * e;
            r.dx = (a - 0.5) * 0.7 * e;
            r.rotation = (o - 0.5) * 0.5 * e;
            r.scale_y = 1.0 + 0.45 * e;
            r.scale_x = 1.0 - 0.22 * e;
            r.alpha = 1.0 - i * i;
        }
        ExitAnim::Scatter => {
            let mut ex = -to_cx + (a - 0.5) * 2.0;
            let mut ey = -to_cy + (o - 0.5) * 2.0;
            let hyp = ex.hypot(ey).max(1.0);
            ex /= hyp;
            ey /= hyp;
            let l = ease_out_cubic(i);
            let u = 2.4 + s * 1.8;
            r.dx = ex * u * l;
            r.dy = ey * u * l;
            r.rotation = (o - 0.5) * 3.2 * l;
            let sc = 1.0 - 0.65 * l;
            r.scale_x = sc;
            r.scale_y = sc;
            r.alpha = 1.0 - i.powf(1.6);
        }
        ExitAnim::Shrink => {
            let sc = if i < 0.2 {
                1.0 + 0.16 * (i / 0.2 * FRAC_PI_2).sin()
            } else {
                1.16 * (1.0 - ease_in_back((i - 0.2) / 0.8, 1.4))
            }
            .max(0.0);
            r.scale_x = sc;
            r.scale_y = sc;
            r.rotation = (a - 0.5) * 0.9 * i;
            r.alpha = if i > 0.8 { (1.0 - i) / 0.2 } else { 1.0 };
        }
        ExitAnim::Slide => {
            let e = ease_in_back(i, 1.6);
            r.dx = dx_dir * slide_distance * e;
            r.dy = dy_dir * slide_distance * e;
            r.scale_x = 1.0 + 0.45 * (i * i) * dx_dir.abs();
            r.scale_y = 1.0 + 0.45 * (i * i) * dy_dir.abs();
            r.skew = -0.45 * (i * i) * if dx_dir.abs() < 1e-4 { 1.0 } else { dx_dir.signum() };
            r.alpha = 1.0 - clamp01((i - 0.45) / 0.55).powf(1.5);
        }
        ExitAnim::Dissolve => {
            let jitter = hash_u32_pair((elapsed * 20.0).floor() as i32, (a * 1e6).floor() as i32);
            r.alpha = (1.0 - i).powf(1.3) * (1.0 - 0.45 * i * jitter);
            let sc = 1.0 + 0.14 * (1.0 - (1.0 - i) * (1.0 - i));
            r.scale_x = sc;
            r.scale_y = sc;
            r.dy = -0.35 * (1.0 - (1.0 - i) * (1.0 - i));
            r.blur = i;
        }
        ExitAnim::Fall => {
            let e = i * i;
            r.dy = 3.0 * e;
            r.dx = 0.28 * (i * TAU + a * 6.0).sin() * i;
            r.rotation = (o - 0.5) * 1.2 * e;
            r.scale_y = 1.0 + 0.4 * e;
            r.scale_x = 1.0 - 0.25 * e;
            r.alpha = 1.0 - i.powf(1.6);
        }
        ExitAnim::Blink => {
            let on = i < 0.14
                || (0.24..0.40).contains(&i)
                || (0.50..0.60).contains(&i)
                || (0.70..0.76).contains(&i)
                || (0.82..0.85).contains(&i);
            r.alpha = if on && i < 1.0 { 1.0 } else { 0.0 };
            let sc = 1.0 + if on { 0.05 * i } else { 0.0 };
            r.scale_x = sc;
            r.scale_y = sc;
        }
    }
    if i >= 1.0 {
        r.alpha = 0.0;
    }
    if (motion - 1.0).abs() > 1e-4 {
        r.dx *= motion;
        r.dy *= motion;
        r.rotation *= motion;
        r.skew *= motion;
        r.rgb_split *= motion;
        r.scale_x = 1.0 + (r.scale_x - 1.0) * motion;
        r.scale_y = 1.0 + (r.scale_y - 1.0) * motion;
    }
    r
}

fn eval_sing_anim(kind: SingAnim, dt: f32, sung_dur: f32, r3: f32, motion: f32) -> SingPose {
    let mut a = SingPose::one();
    if dt < 0.0 || kind == SingAnim::None {
        return a;
    }
    let o = sung_dur.max(0.12);
    let s = clamp01(dt / 0.08) * (1.0 - clamp01((dt - o) / 0.35));
    match kind {
        SingAnim::None => {}
        SingAnim::Bounce => {
            let e = 0.30;
            if dt < e {
                a.dy = -0.26 * ((dt / e) * PI).sin();
                a.scale_y = 1.0 + 0.08 * ((dt / e) * PI).sin();
            } else if dt < 0.46 {
                a.dy = -0.06 * (((dt - e) / 0.16) * PI).sin();
            }
            let n = dt - e;
            if (0.0..0.3).contains(&n) {
                let k = n / 0.3;
                a.scale_y = 1.0 - 0.14 * exp_cos_ring(k, 14.0, 3.0);
                a.scale_x = 1.0 + 0.10 * exp_cos_ring(k, 14.0, 3.0);
            }
        }
        SingAnim::Flash => {
            a.flash = (-dt / 0.16).exp();
            a.scale = 1.0 + 0.2 * (-dt / 0.1).exp() * clamp01(dt / 0.03);
        }
        SingAnim::Swell => {
            a.scale = 1.0 + 0.24 * ease_out_back(clamp01(dt / 0.18), 2.0) * (1.0 - clamp01((dt - o) / 0.35));
        }
        SingAnim::Shake => {
            let e = (-(dt - o).max(0.0) / 0.08).exp();
            let n = clamp01(dt / 0.04) * e * if dt < o + 0.4 { 1.0 } else { 0.0 };
            a.dx = 0.06 * (dt * 61.0 + r3 * 9.0).sin() * n;
            a.dy = 0.04 * (dt * 47.0 + r3 * 5.0).sin() * n;
            a.rotation = 0.08 * (dt * 53.0 + r3 * 7.0).sin() * n;
        }
        SingAnim::Jump => {
            let e = 0.42;
            if dt < e {
                let n = dt / e;
                a.dy = -0.5 * (n * PI).sin();
                a.rotation = if r3 < 0.5 { 1.0 } else { -1.0 } * 0.22 * (n * TAU).sin() * (1.0 - n);
                a.scale_y = 1.0 + 0.2 * (n * PI).sin() * (1.0 - n);
                a.scale_x = 1.0 - 0.12 * (n * PI).sin() * (1.0 - n);
            } else if dt < 0.77 {
                let n = (dt - e) / 0.35;
                a.scale_y = 1.0 - 0.2 * exp_cos_ring(n, 13.0, 3.0);
                a.scale_x = 1.0 + 0.16 * exp_cos_ring(n, 13.0, 3.0);
            }
        }
        SingAnim::Glow => {
            a.glow = s;
            a.flash = 0.35 * s;
            a.scale = 1.0 + 0.07 * s;
        }
        SingAnim::Underline => {
            a.dy = -0.05 * s;
        }
        SingAnim::Color => {
            a.color = clamp01(dt / 0.1);
            a.scale = 1.0 + 0.14 * (-dt / 0.12).exp() * clamp01(dt / 0.03);
        }
    }
    if (motion - 1.0).abs() > 1e-4 {
        a.dx *= motion;
        a.dy *= motion;
        a.rotation *= motion;
        a.scale = 1.0 + (a.scale - 1.0) * motion;
        a.scale_x = 1.0 + (a.scale_x - 1.0) * motion;
        a.scale_y = 1.0 + (a.scale_y - 1.0) * motion;
    }
    a
}

#[inline]
fn combine_poses(a: &GlyphPose, b: &GlyphPose) -> GlyphPose {
    GlyphPose {
        dx: a.dx + b.dx,
        dy: a.dy + b.dy,
        scale_x: a.scale_x * b.scale_x,
        scale_y: a.scale_y * b.scale_y,
        rotation: a.rotation + b.rotation,
        alpha: a.alpha * b.alpha,
        skew: a.skew + b.skew,
        scramble: if a.scramble >= 0 { a.scramble } else { b.scramble },
        rgb_split: a.rgb_split + b.rgb_split,
        blur: a.blur.max(b.blur),
        split: a.split.max(b.split),
        backside: a.backside || b.backside,
        reveal: a.reveal.min(b.reveal),
    }
}

pub fn build_shot_text(
    line: &crate::lyrics::LyricLine,
    width: f32,
    height: f32,
    region_w: f32,
    region_h: f32,
    spec: TextSpec,
    pal: &HanabiPalette,
    seed: &str,
    enter_at: f32,
    exit_at: f32,
    exit_duration: f32,
    motion: f32,
    atlas: &mut GlyphAtlas,
    font_style: FontStyleKind,
) -> BuiltText {
    let mut rng_text = SeedRng::from_seed(&format!("{seed}:text"));
    let mut rng_layout = SeedRng::from_seed(&format!("{seed}:layout"));

    // Per-grapheme timings (`a(d)`): distribute words smoothly over chars
    let mut char_timings: Vec<(char, f32, f32)> = Vec::new();
    let total_line_chars = line.full_text.chars().count();
    for seg in &line.segments {
        for c in &seg.chars {
            if let Some(ch) = c.ch.chars().next() {
                char_timings.push((ch, c.start, c.end));
            }
        }
    }
    if char_timings.len() != total_line_chars || char_timings.is_empty() {
        char_timings.clear();
        if !line.segments.is_empty() {
            for w in &line.segments {
                let cs: Vec<char> = w.text.chars().collect();
                let cnt = cs.len().max(1);
                let dur = (w.end - w.start).max(0.01);
                for (i, ch) in cs.into_iter().enumerate() {
                    let s0 = w.start + dur * (i as f32 / cnt as f32);
                    let s1 = w.start + dur * ((i + 1) as f32 / cnt as f32);
                    char_timings.push((ch, s0, s1));
                }
            }
        }
        if char_timings.len() != total_line_chars {
            char_timings.clear();
            let cs: Vec<char> = line.full_text.chars().collect();
            let cnt = cs.len().max(1);
            let dur = (line.end - line.start).max(0.05);
            for (i, ch) in cs.into_iter().enumerate() {
                let s0 = line.start + dur * (i as f32 / cnt as f32);
                let s1 = line.start + dur * ((i + 1) as f32 / cnt as f32);
                char_timings.push((ch, s0, s1));
            }
        }
    }

    let mut words = segment_line_words(line, &char_timings);
    compute_word_scales(&mut words, spec.emphasis, seed);

    let mut char_to_word = vec![0usize; char_timings.len()];
    for (wi, w) in words.iter().enumerate() {
        for idx in w.start..w.end.min(char_to_word.len()) {
            char_to_word[idx] = wi;
        }
    }

    // Measure advance per glyph using real GlyphAtlas at 100px bucket
    let advances_norm: Vec<f32> = char_timings
        .iter()
        .map(|&(ch, _, _)| {
            if ch.is_whitespace() {
                0.30
            } else {
                let mut b = [0u8; 4];
                let s = ch.encode_utf8(&mut b);
                let g = atlas.get_or_rasterize(s, 100.0, font_style);
                let ratio = g.advance / g.bucket_px;
                if ratio.is_finite() && ratio > 0.05 {
                    ratio
                } else if is_cjk_char(ch) {
                    1.0
                } else {
                    0.6
                }
            }
        })
        .collect();

    let metrics = block_metrics(spec.block, spec.hard_shadow);
    let vertical = matches!(spec.layout, LayoutKind::Vertical | LayoutKind::VerticalSplit);
    let o_px = spec.hero_size * width.min(height);

    let mut g_sizes = Vec::with_capacity(char_timings.len());
    let mut g_rot_v = Vec::with_capacity(char_timings.len());
    let mut g_advs = Vec::with_capacity(char_timings.len());
    for (idx, &(ch, _, _)) in char_timings.iter().enumerate() {
        let w_scale = words.get(char_to_word[idx]).map(|w| w.scale).unwrap_or(1.0);
        let sz = o_px * w_scale;
        let rot_v = vertical && (!is_cjk_char(ch) || is_vertical_rot_punct(ch));
        let adv = if ch.is_whitespace() {
            advances_norm[idx] * sz
        } else if vertical && !rot_v {
            sz * (1.0 + metrics.tracking * 0.6)
        } else {
            let min_a = if vertical { 0.0 } else { metrics.min_advance };
            (advances_norm[idx].max(min_a) + metrics.tracking) * sz
        };
        g_sizes.push(sz);
        g_rot_v.push(rot_v);
        g_advs.push(adv);
    }

    let mut placed: Vec<PlacedGlyph> = (0..char_timings.len())
        .map(|idx| {
            let ch = char_timings[idx].0;
            let blank = ch.is_whitespace();
            PlacedGlyph {
                char_str: ch.to_string(),
                x: 0.0,
                y: 0.0,
                size: g_sizes[idx],
                advance: g_advs[idx],
                angle: 0.0,
                rotation: 0.0,
                box_w: 0.0,
                box_h: 0.0,
                row: 0,
                word: char_to_word[idx],
                blank,
            }
        })
        .collect();

    // Build `m` runs (`jn`)
    let mut word_groups: Vec<(Vec<usize>, bool)> = Vec::new();
    for (wi, w) in words.iter().enumerate() {
        if w.end <= w.start {
            continue;
        }
        let blank_non_sp = w.blank && !w.space;
        if let Some(last) = word_groups.last_mut()
            && blank_non_sp
            && !last.1
        {
            last.0.push(wi);
        } else {
            word_groups.push((vec![wi], w.space));
        }
    }
    if word_groups.len() > 1 && !word_groups[0].1 && word_groups[0].0.iter().all(|&wi| words[wi].blank) {
        let first = word_groups.remove(0);
        let mut combined = first.0;
        combined.extend_from_slice(&word_groups[0].0);
        word_groups[0].0 = combined;
        word_groups[0].1 = false;
    }

    struct RunUnit {
        glyphs: Vec<usize>,
        space: bool,
        length: f32,
        thickness: f32,
    }
    let runs: Vec<RunUnit> = word_groups
        .into_iter()
        .map(|(ws, space)| {
            let mut g_idx = Vec::new();
            for wi in ws {
                for ci in words[wi].start..words[wi].end.min(char_timings.len()) {
                    g_idx.push(ci);
                }
            }
            let length = g_idx.iter().map(|&ci| g_advs[ci]).sum();
            let thickness = g_idx
                .iter()
                .filter(|&&ci| !placed[ci].blank)
                .map(|&ci| g_sizes[ci])
                .fold(0.0f32, f32::max);
            RunUnit {
                glyphs: g_idx,
                space,
                length,
                thickness: if thickness > 0.0 { thickness } else { o_px },
            }
        })
        .collect();

    let run_gaps: Vec<f32> = (0..runs.len())
        .map(|i| {
            if i > 0 && !runs[i].space && !runs[i - 1].space {
                metrics.word_gap * o_px
            } else {
                0.0
            }
        })
        .collect();

    let run_pens: Vec<f32> = runs
        .iter()
        .map(|r| {
            let ch = r
                .glyphs
                .first()
                .and_then(|&ci| char_timings.get(ci))
                .map(|c| c.0)
                .unwrap_or(' ');
            if is_cjk_char(ch) || matches!(ch, '、' | '。' | '，' | '．' | '！' | '？') {
                o_px * 1.2
            } else {
                0.0
            }
        })
        .collect();

    let run_lengths: Vec<f32> = runs.iter().map(|r| r.length).collect();
    let run_spaces: Vec<bool> = runs.iter().map(|r| r.space).collect();
    let non_space_runs = runs.iter().filter(|r| !r.space).count();

    let run_len_fn = |line_runs: &[usize]| -> f32 {
        let mut l = 0isize;
        let mut r = line_runs.len() as isize - 1;
        while l <= r && runs[line_runs[l as usize]].space {
            l += 1;
        }
        while r >= l && runs[line_runs[r as usize]].space {
            r -= 1;
        }
        let mut sum = 0.0f32;
        if l <= r {
            for k in l..=r {
                let ri = line_runs[k as usize];
                sum += runs[ri].length + if k > l { run_gaps[ri] } else { 0.0 };
            }
        }
        sum
    };
    let run_thick_fn = |line_runs: &[usize]| -> f32 {
        let t = line_runs
            .iter()
            .filter(|&&ri| !runs[ri].space)
            .map(|&ri| runs[ri].thickness)
            .fold(0.0f32, f32::max);
        if t > 0.0 { t } else { o_px }
    };

    let choose_wrap = |lo: usize, hi: usize, max_w: f32, max_h: f32, lh: f32| -> Vec<Vec<usize>> {
        let mut best: Vec<Vec<usize>> = Vec::new();
        let mut best_fit = -1.0f32;
        for s in lo..=hi {
            let lines = dp_wrap_runs(&run_lengths, &run_spaces, &run_gaps, s, Some(&run_pens));
            if lines.len() < s.min(lo) {
                continue;
            }
            let mw = lines.iter().map(|l| run_len_fn(l)).fold(1.0f32, f32::max);
            let mh = lines.iter().map(|l| run_thick_fn(l) * lh).sum::<f32>().max(1.0);
            let fit = (max_w / mw).min(max_h / mh).min(1.0);
            if fit > best_fit * 1.08 || best.is_empty() {
                best_fit = fit;
                best = lines;
            }
            if fit >= 1.0 {
                break;
            }
        }
        best
    };

    let mut rows_out: Vec<Vec<usize>> = Vec::new();
    let place_row = |line_runs: &[usize], row_idx: usize, rows_out: &mut Vec<Vec<usize>>, placed: &mut [PlacedGlyph], cb: &mut dyn FnMut(&mut [PlacedGlyph], usize, f32, f32)| -> f32 {
        let mut l = 0isize;
        let mut r = line_runs.len() as isize - 1;
        while l <= r && runs[line_runs[l as usize]].space {
            l += 1;
        }
        while r >= l && runs[line_runs[r as usize]].space {
            r -= 1;
        }
        let thick = run_thick_fn(line_runs);
        let mut d = 0.0f32;
        let mut row_glyphs = Vec::new();
        for (o, &ri) in line_runs.iter().enumerate() {
            let oi = o as isize;
            let trimmed = oi < l || oi > r;
            if oi > l && oi <= r {
                d += run_gaps[ri];
            }
            let mut prev_w: isize = -1;
            let mut ch_in_word = 0usize;
            for &ci in &runs[ri].glyphs {
                let sz = g_sizes[ci];
                let adv = if trimmed { 0.0 } else { g_advs[ci] };
                let wi = placed[ci].word as isize;
                if wi != prev_w {
                    prev_w = wi;
                    ch_in_word = 0;
                }
                let baseline_off = if vertical { 0.0 } else { (thick - sz) * 0.42 };
                let stair_off = if placed[ci].blank {
                    0.0
                } else {
                    -metrics.stair_step * sz * (ch_in_word % 3) as f32
                };
                if !placed[ci].blank {
                    ch_in_word += 1;
                }
                placed[ci].row = row_idx;
                placed[ci].advance = adv;
                cb(placed, ci, d + adv * 0.5, baseline_off + stair_off);
                d += adv;
                row_glyphs.push(ci);
            }
        }
        while rows_out.len() <= row_idx {
            rows_out.push(Vec::new());
        }
        rows_out[row_idx] = row_glyphs;
        thick
    };

    let cluster_runs = || -> Vec<Vec<usize>> {
        let mut chunks: Vec<Vec<usize>> = Vec::new();
        for (ri, r_unit) in runs.iter().enumerate() {
            if r_unit.space {
                continue;
            }
            let ch_cnt = r_unit.glyphs.len();
            let first_ch = r_unit.glyphs.first().and_then(|&ci| char_timings.get(ci)).map(|c| c.0).unwrap_or(' ');
            let is_kana_one = ch_cnt == 1
                && matches!(first_ch as u32, 0x3040..=0x309F | 0x30A0..=0x30FF)
                || first_ch == 'ー';
            let cur_len = chunks.last().map(|c| c.iter().map(|&idx| runs[idx].glyphs.len()).sum::<usize>()).unwrap_or(0);
            if !chunks.is_empty() && is_kana_one && cur_len < 5 {
                chunks.last_mut().unwrap().push(ri);
            } else {
                chunks.push(vec![ri]);
            }
        }
        chunks
    };

    match spec.layout {
        LayoutKind::Center | LayoutKind::Left | LayoutKind::Right | LayoutKind::Stagger | LayoutKind::Diagonal => {
            let mut min_r = 1usize;
            let mut max_r = if spec.layout == LayoutKind::Diagonal { 2 } else { 3 };
            if spec.layout == LayoutKind::Stagger {
                min_r = non_space_runs.min(if non_space_runs >= 5 { 3 } else { 2 }).max(1);
                max_r = non_space_runs.min(3).max(min_r);
            }
            let diag_ang = if spec.layout == LayoutKind::Diagonal {
                -(region_h * 0.7).atan2(region_w.max(1.0)).clamp(0.2, 0.42)
            } else {
                0.0
            };
            let w_cap = if spec.layout == LayoutKind::Diagonal { region_w * 0.95 } else { region_w };
            let lines = choose_wrap(min_r, max_r, w_cap, region_h, metrics.line_height);
            let lh = if spec.layout == LayoutKind::Stagger {
                metrics.line_height * 0.94
            } else {
                metrics.line_height
            };
            let row_lens: Vec<f32> = lines.iter().map(|l| run_len_fn(l)).collect();
            let max_len = row_lens.iter().copied().fold(1.0f32, f32::max);
            let h_off = o_px * (0.9 + rng_layout.next_f32() * 0.6);
            let mut y_cur = 0.0f32;
            for (t, line_runs) in lines.iter().enumerate() {
                let n = run_thick_fn(line_runs);
                if t > 0 {
                    y_cur += n * lh * 0.5;
                }
                let i = row_lens[t];
                let a_start = match spec.layout {
                    LayoutKind::Left => 0.0,
                    LayoutKind::Right => -i,
                    LayoutKind::Stagger => {
                        let e = ((max_len - i) * 0.5).max(0.0);
                        let dir = if t % 2 == 0 { -1.0 } else { 1.0 };
                        let mult = if lines.len() == 1 { 0.0 } else { 1.0 };
                        -i * 0.5 + dir * h_off.max(e * 0.9) * mult
                    }
                    _ => -i * 0.5,
                };
                let o_y = y_cur;
                place_row(line_runs, t, &mut rows_out, &mut placed, &mut |placed, ci, lx, ly| {
                    if spec.layout == LayoutKind::Diagonal {
                        let rx = a_start + lx;
                        placed[ci].x = rx;
                        placed[ci].y = o_y + ly + (rx - (a_start + i * 0.5)) * diag_ang.tan();
                        placed[ci].row = t;
                        placed[ci].advance /= diag_ang.cos();
                        placed[ci].angle = diag_ang;
                        placed[ci].rotation = diag_ang * 0.3;
                    } else {
                        placed[ci].x = a_start + lx;
                        placed[ci].y = o_y + ly;
                        placed[ci].row = t;
                    }
                });
                y_cur += n * lh * 0.5;
            }
        }
        LayoutKind::Arc => {
            let lines = choose_wrap(1, 2, region_w * 0.95, region_h, metrics.line_height);
            let lens: Vec<f32> = lines.iter().map(|l| run_len_fn(l)).collect();
            let max_len = lens.iter().copied().fold(1.0f32, f32::max);
            let o_rad = (max_len / 1.3).max(region_w * 0.62);
            let mut s = 0.0f32;
            for (row_idx, line_runs) in lines.iter().enumerate() {
                let a = run_thick_fn(line_runs);
                if row_idx > 0 {
                    s += a * metrics.line_height * 0.5;
                }
                let c = (o_rad - s).max(max_len / 2.6);
                let l = lens[row_idx];
                place_row(line_runs, row_idx, &mut rows_out, &mut placed, &mut |placed, ci, lx, ly| {
                    let ang = (lx - l * 0.5) / c;
                    let r = c - ly;
                    placed[ci].x = r * ang.sin();
                    placed[ci].y = o_rad - r * ang.cos();
                    placed[ci].angle = ang;
                    placed[ci].rotation = ang;
                });
                s += a * metrics.line_height * 0.5;
            }
        }
        LayoutKind::Vertical => {
            let lines = choose_wrap(1, 4, region_h, region_w, metrics.line_height);
            let mut x_cur = 0.0f32;
            for (row_idx, line_runs) in lines.iter().enumerate() {
                let i = run_thick_fn(line_runs);
                if row_idx > 0 {
                    x_cur -= i * metrics.line_height * 0.5;
                }
                let col_x = x_cur;
                place_row(line_runs, row_idx, &mut rows_out, &mut placed, &mut |placed, ci, lx, ly| {
                    placed[ci].x = col_x - ly;
                    placed[ci].y = lx;
                    placed[ci].angle = FRAC_PI_2;
                    placed[ci].rotation = if g_rot_v[ci] { FRAC_PI_2 } else { 0.0 };
                });
                x_cur -= i * metrics.line_height * 0.5;
            }
        }
        LayoutKind::VerticalSplit => {
            let chunks = cluster_runs();
            let c_lens: Vec<f32> = chunks.iter().map(|c| run_len_fn(c)).collect();
            let est_h = |cols: usize| -> f32 {
                let per = chunks.len().div_ceil(cols);
                (0..cols)
                    .map(|col| {
                        let a = col * per;
                        let b = ((col + 1) * per).min(c_lens.len());
                        c_lens[a..b].iter().map(|v| v * 0.6).sum::<f32>()
                    })
                    .fold(1.0f32, f32::max)
            };
            let mut cols = 1usize;
            while cols < 3 && est_h(cols) > region_h && chunks.len() > cols * 2 {
                cols += 1;
            }
            let per_col = chunks.len().div_ceil(cols).max(1);
            let mut x_cur = 0.0f32;
            let mut row_seq = 0usize;
            for col in 0..cols {
                let a = col * per_col;
                let b = ((col + 1) * per_col).min(chunks.len());
                if a >= b {
                    continue;
                }
                let col_chunks = &chunks[a..b];
                let col_lens = &c_lens[a..b];
                let u = col_chunks.iter().map(|c| run_thick_fn(c)).fold(0.0f32, f32::max) * metrics.line_height;
                if col > 0 {
                    x_cur -= u * 1.1;
                }
                let mut starts = Vec::with_capacity(col_chunks.len());
                let mut ends = Vec::with_capacity(col_chunks.len());
                for t in 0..col_chunks.len() {
                    let sign = if t % 2 == 0 { 0.5 } else { -0.5 };
                    let mut y_st = 0.0f32;
                    if t >= 1 {
                        y_st = y_st.max(starts[t - 1] + col_lens[t - 1] * 0.5);
                    }
                    if t >= 2 {
                        y_st = y_st.max(ends[t - 2] + o_px * 0.2);
                    }
                    starts.push(y_st);
                    ends.push(y_st + col_lens[t]);
                    let sx = x_cur + sign * u * if col_chunks.len() > 1 { 1.0 } else { 0.0 } - u * 0.5;
                    place_row(&col_chunks[t], row_seq, &mut rows_out, &mut placed, &mut |placed, ci, lx, ly| {
                        placed[ci].x = sx - ly;
                        placed[ci].y = y_st + lx;
                        placed[ci].angle = FRAC_PI_2;
                        placed[ci].rotation = if g_rot_v[ci] { FRAC_PI_2 } else { 0.0 };
                    });
                    row_seq += 1;
                }
                x_cur -= u;
            }
        }
        LayoutKind::Scatter => {
            let chunks = cluster_runs();
            let t_pad = metrics.padding * o_px;
            let r_scales: Vec<f32> = (0..chunks.len()).map(|_| 0.8 + rng_layout.next_f32() * 0.5).collect();
            let r_rots: Vec<f32> = (0..chunks.len()).map(|_| (rng_layout.next_f32() - 0.5) * 0.16).collect();
            let r_gaps: Vec<f32> = (0..chunks.len()).map(|_| o_px * (0.35 + rng_layout.next_f32() * 0.8)).collect();
            let r_jit: Vec<f32> = (0..chunks.len()).map(|_| rng_layout.next_f32() * 2.0 - 1.0).collect();

            struct BoxDims {
                aabb_w: f32,
                aabb_h: f32,
            }
            let dims: Vec<BoxDims> = chunks
                .iter()
                .enumerate()
                .map(|(i, ch)| {
                    let bw = run_len_fn(ch) * r_scales[i] + t_pad * 2.0;
                    let bh = run_thick_fn(ch) * r_scales[i] * (1.12 + metrics.stair_step * 4.0) + t_pad * 2.0;
                    let ca = r_rots[i].cos().abs();
                    let sa = r_rots[i].sin().abs();
                    BoxDims {
                        aabb_w: bw * ca + bh * sa,
                        aabb_h: bw * sa + bh * ca,
                    }
                })
                .collect();

            let m_len = chunks.len();
            let box_w_arr: Vec<f32> = dims.iter().map(|d| d.aabb_w).collect();
            let box_sp_arr = vec![false; m_len];
            let box_gaps: Vec<f32> = (0..m_len).map(|i| if i > 0 { r_gaps[i - 1] } else { 0.0 }).collect();

            let mut best_rows: Vec<Vec<usize>> = Vec::new();
            let mut best_score = f32::NEG_INFINITY;
            for k in 1..=m_len.clamp(1, 4) {
                let rows = dp_wrap_runs(&box_w_arr, &box_sp_arr, &box_gaps, k, None);
                let mw = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .enumerate()
                            .map(|(ni, &ti)| dims[ti].aabb_w + if ni > 0 { r_gaps[ti - 1] } else { 0.0 })
                            .sum::<f32>()
                    })
                    .fold(1.0f32, f32::max);
                let th: f32 = rows
                    .iter()
                    .map(|row| row.iter().map(|&ti| dims[ti].aabb_h).fold(0.0f32, f32::max) * 1.5)
                    .sum();
                let mut sc = (region_w / mw).min(region_h / th.max(1.0)).min(1.0);
                if m_len >= 3 && rows.len() >= 2 {
                    sc += 0.08;
                }
                if rows.len() == m_len.min(3) {
                    sc += 0.04;
                }
                if sc > best_score {
                    best_score = sc;
                    best_rows = rows;
                }
            }

            let row_hs: Vec<f32> = best_rows
                .iter()
                .map(|row| row.iter().map(|&ti| dims[ti].aabb_h).fold(0.0f32, f32::max))
                .collect();
            let row_ws: Vec<f32> = best_rows
                .iter()
                .map(|row| {
                    row.iter()
                        .enumerate()
                        .map(|(ni, &ti)| dims[ti].aabb_w + if ni > 0 { r_gaps[ti - 1] } else { 0.0 })
                        .sum::<f32>()
                })
                .collect();
            let max_rw = row_ws.iter().copied().fold(1.0f32, f32::max);
            let mut y_cur = 0.0f32;
            for (ni, row) in best_rows.iter().enumerate() {
                let row_h = row_hs[ni];
                let a = row_h * 0.22;
                if ni > 0 {
                    y_cur += row_hs[ni - 1] * 0.5 + row_h * 0.5 + (row_hs[ni - 1] * 0.22 + a) + o_px * 0.1;
                }
                let slack = (max_rw - row_ws[ni]).max(0.0);
                let mut x_cur = -row_ws[ni] * 0.5
                    + (rng_layout.next_f32() - 0.5) * (slack + o_px * 1.2) * if best_rows.len() > 1 { 1.0 } else { 0.0 };
                for (mi, &ti) in row.iter().enumerate() {
                    if mi > 0 {
                        x_cur += r_gaps[ti - 1];
                    }
                    let d = &dims[ti];
                    let cx_chunk = x_cur + d.aabb_w * 0.5;
                    let cy_chunk = y_cur + r_jit[ti] * (a + (row_h - d.aabb_h) * 0.5);
                    x_cur += d.aabb_w;
                    let chunk = &chunks[ti];
                    let base_len = run_len_fn(chunk) * r_scales[ti];
                    let rot_c = r_rots[ti];
                    let (sr, cr) = rot_c.sin_cos();
                    place_row(chunk, ti, &mut rows_out, &mut placed, &mut |placed, ci, lx, ly| {
                        let px = lx * r_scales[ti] - base_len * 0.5;
                        let py = ly * r_scales[ti];
                        placed[ci].x = cx_chunk + px * cr - py * sr;
                        placed[ci].y = cy_chunk + px * sr + py * cr;
                        placed[ci].angle = rot_c;
                        placed[ci].rotation = rot_c;
                        placed[ci].size = g_sizes[ci] * r_scales[ti];
                        placed[ci].advance *= r_scales[ti];
                    });
                }
            }
        }
    }

    if matches!(spec.layout, LayoutKind::Scatter | LayoutKind::VerticalSplit) {
        for r_unit in &runs {
            if r_unit.space {
                for &ci in &r_unit.glyphs {
                    let prev_i = ci.saturating_sub(1);
                    placed[ci].x = placed[prev_i].x;
                    placed[ci].y = placed[prev_i].y;
                    placed[ci].angle = placed[prev_i].angle;
                    placed[ci].rotation = placed[prev_i].rotation;
                    placed[ci].advance = 0.0;
                    placed[ci].row = placed[prev_i].row;
                }
            }
        }
    }

    for (t, g) in placed.iter_mut().enumerate() {
        let vert_upright = vertical && !g_rot_v[t];
        g.box_w = if vert_upright { g.size * 1.12 } else { g.advance.max(0.01) };
        g.box_h = if vert_upright { g.advance.max(0.01) } else { g.size * 1.12 };
        if spec.layout == LayoutKind::Diagonal {
            g.box_w = (g.advance * g.angle.cos()).max(0.01);
        }
    }

    if spec.tilt.abs() > 1e-4 {
        let (st, ct) = spec.tilt.sin_cos();
        for g in &mut placed {
            let nx = g.x * ct - g.y * st;
            let ny = g.x * st + g.y * ct;
            g.x = nx;
            g.y = ny;
            g.angle += spec.tilt;
            g.rotation += spec.tilt;
        }
    }

    let compute_aabb = |list: &[PlacedGlyph]| -> (f32, f32, f32, f32) {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for g in list {
            if g.blank {
                continue;
            }
            let c = metrics.padding * g.size;
            let hw = g.box_w * 0.5 + c;
            let hh = g.box_h * 0.5 + c;
            let cr = g.rotation.cos().abs();
            let sr = g.rotation.sin().abs();
            let ax = hw * cr + hh * sr;
            let ay = hw * sr + hh * cr;
            min_x = min_x.min(g.x - ax);
            max_x = max_x.max(g.x + ax);
            min_y = min_y.min(g.y - ay);
            max_y = max_y.max(g.y + ay);
        }
        if min_x.is_finite() {
            (min_x, min_y, max_x, max_y)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        }
    };

    let mut bb = compute_aabb(&placed);
    let fit = (region_w / (bb.2 - bb.0).max(1e-6))
        .min(region_h / (bb.3 - bb.1).max(1e-6))
        .min(1.0);
    if fit < 1.0 {
        for g in &mut placed {
            g.x *= fit;
            g.y *= fit;
            g.size *= fit;
            g.advance *= fit;
            g.box_w *= fit;
            g.box_h *= fit;
        }
        bb = compute_aabb(&placed);
    }

    let shift_x = match spec.layout {
        LayoutKind::Left => -region_w * 0.5 - bb.0,
        LayoutKind::Right => region_w * 0.5 - bb.2,
        _ => -(bb.0 + bb.2) * 0.5,
    };
    let shift_y = -(bb.1 + bb.3) * 0.5;
    for g in &mut placed {
        g.x += shift_x;
        g.y += shift_y;
    }

    let font_px = o_px * fit;
    let bounds = RectBox {
        x: bb.0 + shift_x,
        y: bb.1 + shift_y,
        w: bb.2 - bb.0,
        h: bb.3 - bb.1,
    };
    let b_cx = bounds.x + bounds.w * 0.5;
    let b_cy = bounds.y + bounds.h * 0.5;

    // Timings: enter stagger order & exit stagger order
    let non_blank_indices: Vec<usize> = placed
        .iter()
        .enumerate()
        .filter(|(_, g)| !g.blank)
        .map(|(i, _)| i)
        .collect();
    let nb_count = non_blank_indices.len();
    let mut order_seq: Vec<f32> = (0..nb_count).map(|i| i as f32).collect();
    match spec.enter {
        EnterAnim::Scramble | EnterAnim::Glitch => {
            for e in (1..nb_count).rev() {
                let p = ((rng_text.next_f32() * (e + 1) as f32).floor() as usize).min(e);
                order_seq.swap(e, p);
            }
            let mut inv = vec![0.0f32; nb_count];
            for (pos, &orig) in order_seq.iter().enumerate() {
                inv[orig as usize] = pos as f32;
            }
            order_seq = inv;
        }
        EnterAnim::Zoom | EnterAnim::Burst => {
            let mid = (nb_count as f32 - 1.0) * 0.5;
            for v in &mut order_seq {
                *v = (((*v - mid).abs() * 2.0).round()) * 0.5;
            }
        }
        _ => {}
    }

    let mut enter_slots = vec![-1.0f32; placed.len()];
    for (k_i, &gi) in non_blank_indices.iter().enumerate() {
        enter_slots[gi] = order_seq[k_i];
    }
    let first_sung = non_blank_indices
        .iter()
        .map(|&gi| char_timings[gi].1)
        .fold(f32::INFINITY, f32::min);
    let land_cap = if first_sung.is_finite() { first_sung } else { line.start };

    let max_ord = enter_slots.iter().copied().fold(0.0f32, f32::max);
    let mut s_step = spec.stagger.max(0.0) * stagger_mul(spec.enter);
    let mut e_dur = enter_dur(spec.enter);
    let avail = land_cap - enter_at;
    if s_step * max_ord + e_dur > avail {
        s_step = if max_ord > 0.0 {
            ((avail - e_dur) / max_ord).clamp(0.0, s_step)
        } else {
            0.0
        };
        if s_step * max_ord + e_dur > avail {
            let k = avail.max(0.0) / (s_step * max_ord + e_dur);
            s_step *= k;
            e_dur = (e_dur * k).max(0.1);
            if s_step * max_ord + e_dur > avail {
                s_step = if max_ord > 0.0 {
                    ((avail - e_dur) / max_ord).max(0.0)
                } else {
                    0.0
                };
            }
        }
    }
    let mut enter_starts = vec![f32::NAN; placed.len()];
    let mut enter_landeds = vec![f32::NAN; placed.len()];
    for i in 0..placed.len() {
        if enter_slots[i] >= 0.0 {
            let st = enter_at + enter_slots[i] * s_step;
            enter_starts[i] = st;
            enter_landeds[i] = st + e_dur;
        }
    }

    let mut exit_seq: Vec<f32> = (0..nb_count).map(|i| i as f32).collect();
    if matches!(spec.exit, ExitAnim::Scatter | ExitAnim::Dissolve) {
        let mut ex_rng = SeedRng::from_seed(&format!("{seed}:exit-order"));
        for e in (1..nb_count).rev() {
            let p = ((ex_rng.next_f32() * (e + 1) as f32).floor() as usize).min(e);
            exit_seq.swap(e, p);
        }
        let mut inv = vec![0.0f32; nb_count];
        for (pos, &orig) in exit_seq.iter().enumerate() {
            inv[orig as usize] = pos as f32;
        }
        exit_seq = inv;
    }
    let mut exit_slots = vec![-1.0f32; placed.len()];
    for (k_i, &gi) in non_blank_indices.iter().enumerate() {
        exit_slots[gi] = exit_seq[k_i];
    }
    let max_ex_ord = exit_slots.iter().copied().fold(0.0f32, f32::max);
    let dur_ex = exit_duration.max(0.001);
    let ex_step = if max_ex_ord > 0.0 {
        (0.05f32).min((dur_ex * 0.4) / max_ex_ord)
    } else {
        0.0
    };
    let ex_per = dur_ex - ex_step * max_ex_ord;
    let mut exit_starts = vec![f32::NAN; placed.len()];
    let mut exit_ends = vec![f32::NAN; placed.len()];
    for i in 0..placed.len() {
        if exit_slots[i] >= 0.0 {
            let st = exit_at + exit_slots[i] * ex_step;
            exit_starts[i] = st;
            exit_ends[i] = st + ex_per;
        }
    }

    // Build background blocks (`cn`) & per-glyph block color mapping
    let mut block_nodes = Vec::new();
    let mut glyph_block_color: Vec<Option<u32>> = vec![None; placed.len()];
    let mut blk_rng = SeedRng::from_seed(&format!("{seed}:blocks"));
    let blk_pal = if pal.blocks.is_empty() {
        vec![pal.accent]
    } else {
        pal.blocks.clone()
    };
    let blk_col = |i: usize| blk_pal[i % blk_pal.len()];
    let blk_col2 = |i: usize| {
        if blk_pal.len() > 1 {
            blk_pal[(i + 1) % blk_pal.len()]
        } else {
            darken_u32(blk_pal[i % blk_pal.len()], 0.35)
        }
    };

    let span_for_indices = |idxs: &[usize]| -> Option<(f32, f32, f32, f32)> {
        let mut a = f32::INFINITY;
        let mut b = f32::NEG_INFINITY;
        let mut c = f32::INFINITY;
        let mut d = f32::NEG_INFINITY;
        for &i in idxs {
            let es = enter_starts[i];
            if es.is_finite() {
                a = a.min(es);
                b = b.max(es);
                c = c.min(exit_starts[i]);
                d = d.max(exit_ends[i]);
            }
        }
        a.is_finite().then_some((a, b, c, d))
    };

    let _lag = block_lag(spec.enter);
    let make_bnode = |style: BlockStyle,
                      anchor_mode: u8,
                      x: f32,
                      y: f32,
                      angle: f32,
                      length: f32,
                      thickness: f32,
                      unit_v: f32,
                      es: f32,
                      ed: f32,
                      xs: f32,
                      xe: f32,
                      p_col: u32,
                      s_col: u32,
                      rng: &mut SeedRng,
                      pts: Vec<StripPoint>,
                      ox: f32,
                      oy: f32| {
        BlockNode {
            style,
            anchor_mode,
            x,
            y,
            angle,
            length,
            thickness,
            unit: unit_v,
            enter_start: es,
            enter_dur: ed,
            exit_start: xs,
            exit_end: xe,
            primary_color: p_col,
            secondary_color: s_col,
            rand: [rng.next_f32(), rng.next_f32(), rng.next_f32(), rng.next_f32()],
            to_center_x: (b_cx - x) / unit_v.max(1.0),
            to_center_y: (b_cy - y) / unit_v.max(1.0),
            curved_pts: pts,
            double_ox: ox,
            double_oy: oy,
        }
    };

    if matches!(spec.block, BlockStyle::Tile | BlockStyle::Circle | BlockStyle::Stair | BlockStyle::Marker) {
        let mut stair_offsets: Vec<f32> = vec![0.0; placed.len()];
        if spec.block == BlockStyle::Stair {
            let mut groups: Vec<Vec<usize>> = Vec::new();
            let mut keys: Vec<(usize, usize)> = Vec::new();
            for (gi, g) in placed.iter().enumerate() {
                if g.blank {
                    continue;
                }
                let k = (g.row, g.word);
                if let Some(pos) = keys.iter().position(|&ek| ek == k) {
                    groups[pos].push(gi);
                } else {
                    keys.push(k);
                    groups.push(vec![gi]);
                }
            }
            for grp in groups {
                let t0 = &placed[grp[0]];
                let nx = -t0.angle.sin();
                let ny = t0.angle.cos();
                let mut bottoms = Vec::with_capacity(grp.len());
                let mut max_b = f32::NEG_INFINITY;
                for &gi in &grp {
                    let item = &placed[gi];
                    let b = (item.x - t0.x) * nx + (item.y - t0.y) * ny + item.size * 0.56;
                    bottoms.push(b);
                    max_b = max_b.max(b);
                }
                for (k, &gi) in grp.iter().enumerate() {
                    stair_offsets[gi] = max_b - bottoms[k];
                }
            }
        }
        let mut seq = 0usize;
        for (i, g) in placed.iter().enumerate() {
            if g.blank || !enter_starts[i].is_finite() {
                continue;
            }
            let col = blk_col(if spec.block == BlockStyle::Marker { g.word } else { seq });
            seq += 1;
            glyph_block_color[i] = Some(col);
            let es = enter_starts[i] - if spec.block == BlockStyle::Marker { 0.0 } else { 0.05 };
            let ed = if spec.block == BlockStyle::Marker { 0.28 } else { 0.34 };
            let xs = exit_starts[i];
            let xe = exit_ends[i];
            let c = g.size;
            match spec.block {
                BlockStyle::Tile | BlockStyle::Circle => {
                    block_nodes.push(make_bnode(
                        spec.block, 0, g.x, g.y, g.rotation, g.box_w, g.box_h, c,
                        es, ed, xs, xe, col, col, &mut blk_rng, Vec::new(), 0.0, 0.0,
                    ));
                }
                BlockStyle::Stair => {
                    let e = c * 1.12;
                    let off = c * 0.3 + stair_offsets[i];
                    let nx = -g.angle.sin();
                    let ny = g.angle.cos();
                    block_nodes.push(make_bnode(
                        BlockStyle::Stair, 2,
                        g.x + nx * (e * 0.5 + off),
                        g.y + ny * (e * 0.5 + off),
                        g.angle, g.advance, e + off, c,
                        es, ed, xs, xe, col, col, &mut blk_rng, Vec::new(), 0.0, 0.0,
                    ));
                }
                BlockStyle::Marker => {
                    let len = g.advance + c * 0.08;
                    let (sa, ca) = g.angle.sin_cos();
                    block_nodes.push(make_bnode(
                        BlockStyle::Marker, 1,
                        g.x - ca * len * 0.5,
                        g.y - sa * len * 0.5,
                        g.angle, len, c * 0.5, c,
                        es, ed, xs, xe, col, col, &mut blk_rng, Vec::new(), 0.0, 0.0,
                    ));
                }
                _ => {}
            }
        }
    } else if matches!(
        spec.block,
        BlockStyle::Slant | BlockStyle::Double | BlockStyle::Pill | BlockStyle::Split | BlockStyle::Ticket
    ) {
        let mut word_chunks: Vec<(Vec<usize>, usize)> = Vec::new();
        for (gi, g) in placed.iter().enumerate() {
            if g.blank {
                continue;
            }
            let w_blank = words.get(g.word).map(|w| w.blank).unwrap_or(false);
            let same_row = word_chunks
                .last()
                .and_then(|c| c.0.last())
                .map(|&li| placed[li].row == g.row)
                .unwrap_or(false);
            if same_row && (word_chunks.last().unwrap().1 == g.word || w_blank) {
                word_chunks.last_mut().unwrap().0.push(gi);
            } else {
                word_chunks.push((vec![gi], g.word));
            }
        }
        let pad_l = font_px * if spec.block == BlockStyle::Pill { 0.26 } else { 0.20 };
        let pad_t = font_px * 0.10;
        for (t, (indices, _)) in word_chunks.iter().enumerate() {
            let Some(rect) = compute_group_rect(&placed, indices, pad_l, pad_t) else {
                continue;
            };
            let Some((first_e, last_e, xs, xe)) = span_for_indices(indices) else {
                continue;
            };
            let col = blk_col(t);
            let col2 = blk_col2(t);
            for &gi in indices {
                glyph_block_color[gi] = Some(col);
            }
            let anchor_start = matches!(spec.block, BlockStyle::Slant | BlockStyle::Double);
            let (sx, sy, am) = if anchor_start {
                (
                    rect.cx - rect.angle.cos() * rect.length * 0.5,
                    rect.cy - rect.angle.sin() * rect.length * 0.5,
                    1u8,
                )
            } else {
                (rect.cx, rect.cy, 0u8)
            };
            let ed = if anchor_start { last_e - first_e + 0.42 } else { 0.44 };
            let dox = rect.thickness * 0.13;
            block_nodes.push(make_bnode(
                spec.block, am, sx, sy, rect.angle, rect.length, rect.thickness, rect.thickness / 1.3,
                first_e - 0.08, ed, xs, xe, col, col2, &mut blk_rng, Vec::new(), dox, dox * 1.1,
            ));
        }
    } else if matches!(spec.block, BlockStyle::Band | BlockStyle::Outline) {
        let r_pad = font_px * if spec.block == BlockStyle::Band { 0.32 } else { 0.26 };
        let t_pad = font_px * if spec.block == BlockStyle::Band { 0.12 } else { 0.16 };
        for (t, row_indices) in rows_out.iter().enumerate() {
            let Some(rect) = compute_group_rect(&placed, row_indices, r_pad, t_pad) else {
                continue;
            };
            let Some((first_e, last_e, xs, xe)) = span_for_indices(row_indices) else {
                continue;
            };
            let col = blk_col(t);
            let col2 = blk_col2(t);
            for &gi in row_indices {
                if !placed[gi].blank {
                    glyph_block_color[gi] = Some(col);
                }
            }
            if spec.block == BlockStyle::Band && rect.curved {
                block_nodes.push(make_bnode(
                    BlockStyle::Band, 0, 0.0, 0.0, 0.0, rect.length, rect.thickness, rect.thickness / 1.3,
                    first_e - 0.1, last_e - first_e + 0.45, xs, xe, col, col2, &mut blk_rng, rect.points, 0.0, 0.0,
                ));
            } else if spec.block == BlockStyle::Band {
                block_nodes.push(make_bnode(
                    BlockStyle::Band, 1,
                    rect.cx - rect.angle.cos() * rect.length * 0.5,
                    rect.cy - rect.angle.sin() * rect.length * 0.5,
                    rect.angle, rect.length, rect.thickness, rect.thickness / 1.3,
                    first_e - 0.1, last_e - first_e + 0.45, xs, xe, col, col2, &mut blk_rng, Vec::new(), 0.0, 0.0,
                ));
            } else {
                block_nodes.push(make_bnode(
                    BlockStyle::Outline, 0,
                    rect.cx, rect.cy, rect.angle, rect.length, rect.thickness, rect.thickness / 1.3,
                    first_e - 0.1, last_e - first_e + 0.45, xs, xe, col, col2, &mut blk_rng, Vec::new(), 0.0, 0.0,
                ));
            }
        }
    }

    // Resolve ink colors & glyph nodes (`pe` in `createHanabiPixiRuntime.js`)
    let ink_pref = if matches!(spec.block, BlockStyle::None | BlockStyle::Outline | BlockStyle::Marker) {
        pal.paper
    } else {
        pal.ink
    };
    let le = pal.blocks.first().copied().unwrap_or(pal.accent);
    let ue = fallback_bg_for_paper(pal.paper);
    let slide_distance = (region_w.max(region_h) * 0.8) / font_px.max(1.0) + 3.0;

    let mut glyph_nodes = Vec::with_capacity(nb_count);
    let mut seen_stamp_words = Vec::new();
    let mut stamp_times = Vec::new();
    let mut slot_timings = vec![(0.0f32, 0.0f32, enter_at); placed.len()];

    for &gi in &non_blank_indices {
        let p = &placed[gi];
        let blk_c = glyph_block_color[gi];
        let tints = resolve_ink_tints(pal, ink_pref, blk_c.unwrap_or(ue));
        let outline_col = if tints.ink == pal.paper || blk_c == Some(pal.paper) {
            le
        } else {
            pal.paper
        };
        let shadow_col = match blk_c {
            None => {
                if spec.outline && outline_col == le {
                    pal.blocks.get(1).copied().unwrap_or_else(|| darken_u32(le, 0.45))
                } else {
                    le
                }
            }
            Some(bc) => darken_u32(bc, 0.42),
        };
        if spec.enter == EnterAnim::Stamp && !seen_stamp_words.contains(&p.word) {
            seen_stamp_words.push(p.word);
            stamp_times.push(enter_starts[gi] + e_dur * 0.5);
        }
        let landed = enter_landeds[gi];
        let sung_at = char_timings[gi].1;
        let sung_end = char_timings[gi].2;
        slot_timings[gi] = (sung_at, sung_end, landed);

        glyph_nodes.push(GlyphNode {
            index: gi,
            char_str: p.char_str.clone(),
            x: p.x,
            y: p.y,
            size: p.size,
            rotation: p.rotation,
            angle: p.angle,
            advance: p.advance,
            tint: tints.ink,
            sung_tint: tints.sung,
            flash_tint: tints.flash,
            back_tint: tints.back,
            shadow_tint: shadow_col,
            outline_tint: outline_col,
            enter_start: enter_starts[gi],
            landed,
            exit_start: exit_starts[gi],
            exit_end: exit_ends[gi],
            sung_at,
            sung_end,
            rand: [rng_text.next_f32(), rng_text.next_f32(), rng_text.next_f32(), rng_text.next_f32()],
            to_center_x: (b_cx - p.x) / p.size.max(1.0),
            to_center_y: (b_cy - p.y) / p.size.max(1.0),
            dir_x: p.angle.cos(),
            dir_y: p.angle.sin(),
        });
    }

    // Underline word bars (`ve`)
    let mut underlines = Vec::new();
    if spec.sing == SingAnim::Underline {
        let mut word_groups: Vec<Vec<usize>> = Vec::new();
        let mut w_ids: Vec<usize> = Vec::new();
        for g in &glyph_nodes {
            let w_id = placed[g.index].word;
            if let Some(pos) = w_ids.iter().position(|&w| w == w_id) {
                let first_row = placed[word_groups[pos][0]].row;
                if first_row == placed[g.index].row {
                    word_groups[pos].push(g.index);
                }
            } else {
                w_ids.push(w_id);
                word_groups.push(vec![g.index]);
            }
        }
        for grp in word_groups {
            let Some(rect) = compute_group_rect(&placed, &grp, 0.0, 0.0) else {
                continue;
            };
            let members: Vec<usize> = grp
                .iter()
                .filter_map(|&gi| glyph_nodes.iter().position(|gn| gn.index == gi))
                .collect();
            if members.is_empty() {
                continue;
            }
            let avg_sz = members.iter().map(|&mi| glyph_nodes[mi].size).sum::<f32>() / members.len() as f32;
            let thick = (avg_sz * 0.15).max(3.0);
            let p_off = rect.thickness * 0.5 + thick * 0.4;
            let (sa, ca) = rect.angle.sin_cos();
            let nx = -sa;
            let ny = ca;
            let from = members.iter().map(|&mi| glyph_nodes[mi].sung_at).fold(f32::INFINITY, f32::min);
            let to = members.iter().map(|&mi| glyph_nodes[mi].sung_end).fold(f32::NEG_INFINITY, f32::max);
            let color = glyph_nodes[members[0]].sung_tint;
            underlines.push(UnderlineBar {
                member_indices: members,
                x: rect.cx - ca * rect.length * 0.5 + nx * p_off,
                y: rect.cy - sa * rect.length * 0.5 + ny * p_off,
                angle: rect.angle,
                length: rect.length,
                thick,
                from,
                to,
                color,
            });
        }
    }

    // Scramble replacement chars
    let mut scramble_pool = Vec::new();
    if spec.enter == EnterAnim::Scramble {
        let has_cjk = line.full_text.chars().any(is_cjk_char);
        let mut pool: Vec<char> = if has_cjk {
            "アイウエオカキクケコサシスセソタチツテトナニヌネハヒフヘホマミムメモヤユヨラリルレロワヲン＃％＆＊？！◆※"
        } else {
            "ABCDEFGHJKLMNPQRSTUVWXYZ0123456789#%&*?!<>/+="
        }
        .chars()
        .collect();
        let mut srng = SeedRng::from_seed(&format!("{seed}:scramble"));
        while scramble_pool.len() < 14 && !pool.is_empty() {
            let idx = ((srng.next_f32() * pool.len() as f32).floor() as usize) % pool.len();
            scramble_pool.push(pool.remove(idx).to_string());
        }
    }

    let enter_min = glyph_nodes.iter().map(|g| g.enter_start).fold(f32::INFINITY, f32::min);
    let enter_max = glyph_nodes.iter().map(|g| g.landed).fold(f32::NEG_INFINITY, f32::max);

    BuiltText {
        bounds,
        font_px,
        vertical,
        spec,
        glow_color: pal.glow,
        accent_color: pal.accent,
        enter_dur_val: e_dur,
        enter_min,
        enter_max,
        motion,
        slide_distance,
        stamp_times,
        stamp_amp: font_px * 0.05 * motion,
        scramble_pool,
        blocks: block_nodes,
        glyphs: glyph_nodes,
        underlines,
        font_style,
        total_glyph_slots: placed.len(),
        slot_timings,
    }
}

impl BuiltText {
    fn eval_glyph(&self, g: &GlyphNode, t: f32, dt_off: f32, with_sing: bool) -> (bool, GlyphPose, SingPose) {
        let a = t - dt_off;
        if !(a >= g.enter_start) || a >= g.exit_end {
            return (
                false,
                GlyphPose {
                    alpha: 0.0,
                    ..Default::default()
                },
                SingPose::one(),
            );
        }
        let ent = eval_enter_anim(
            self.spec.enter,
            (a - g.enter_start) / self.enter_dur_val.max(0.001),
            a - g.enter_start,
            g.rand,
            g.to_center_x,
            g.to_center_y,
            g.dir_x,
            g.dir_y,
            self.motion,
        );
        let ex_span = g.exit_end - g.exit_start;
        let ext = eval_exit_anim(
            self.spec.exit,
            if ex_span > 0.0 { (a - g.exit_start) / ex_span } else { 0.0 },
            a - g.exit_start,
            g.rand,
            g.to_center_x,
            g.to_center_y,
            g.dir_x,
            g.dir_y,
            self.slide_distance,
            self.motion,
        );
        let pose = combine_poses(&ent, &ext);
        let sing = if with_sing && a >= g.landed {
            eval_sing_anim(self.spec.sing, a - g.sung_at, g.sung_end - g.sung_at, g.rand[3], self.motion)
        } else {
            SingPose::one()
        };
        (pose.alpha > 0.002, pose, sing)
    }

    fn stamp_shake(&self, t: f32) -> (f32, f32) {
        if self.stamp_times.is_empty() {
            return (0.0, 0.0);
        }
        let mut sx = 0.0f32;
        let mut sy = 0.0f32;
        for (a, &st) in self.stamp_times.iter().enumerate() {
            let o = t - st;
            if (0.0..=0.45).contains(&o) {
                let s = self.stamp_amp * (-o / 0.085).exp();
                sx += s * (o * 96.0 + a as f32 * 1.7).sin();
                sy += s * 0.8 * (o * 77.0 + a as f32 * 2.3 + 1.0).sin();
            }
        }
        (sx, sy)
    }

    pub fn anchors(&self, t: f32, ox: f32, oy: f32) -> Vec<GlyphAnchor> {
        let mut out = Vec::with_capacity(self.total_glyph_slots);
        let (shx, shy) = self.stamp_shake(t);
        for slot in 0..self.total_glyph_slots {
            if let Some(g) = self.glyphs.iter().find(|gn| gn.index == slot) {
                let (vis, pose, sing) = self.eval_glyph(g, t, 0.0, true);
                let sc = ((pose.scale_x * sing.scale_x).abs() + (pose.scale_y * sing.scale_y).abs()) * 0.5 * sing.scale;
                out.push(GlyphAnchor {
                    x: ox + g.x + (pose.dx + sing.dx) * g.size + shx,
                    y: oy + g.y + (pose.dy + sing.dy) * g.size + shy,
                    size: g.size * sc,
                    sung_at: g.sung_at,
                    sung_end: g.sung_end,
                    landed_at: g.landed,
                    alpha: if vis { clamp01(pose.alpha) } else { 0.0 },
                    blank: false,
                });
            } else {
                let (sa, se, la) = self.slot_timings[slot];
                out.push(GlyphAnchor {
                    x: ox + shx,
                    y: oy + shy,
                    size: self.font_px,
                    sung_at: sa,
                    sung_end: se,
                    landed_at: la,
                    alpha: 0.0,
                    blank: true,
                });
            }
        }
        out
    }

    pub fn emit(
        &self,
        t: f32,
        ox: f32,
        oy: f32,
        alpha_mul: f32,
        block_opacity: f32,
        show_text: bool,
        atlas: &mut GlyphAtlas,
        tris_out: &mut Vec<TriVertex>,
        glyphs_out: &mut Vec<HanabiGlyphInstance>,
    ) {
        if !show_text || alpha_mul <= 0.002 {
            return;
        }
        let (shx, shy) = self.stamp_shake(t);
        let bx_off = ox + shx;
        let by_off = oy + shy;

        // 1. Background text blocks (`cn.update`)
        if block_opacity > 0.002 {
            let mut back_tris = Vec::new();
            let mut front_tris = Vec::new();
            for b in &self.blocks {
                let part_configs: &[(f32, f32, f32, f32, bool)] = match b.style {
                    BlockStyle::Double => &[(0.09, b.double_ox, b.double_oy, 0.0, true), (0.0, 0.0, 0.0, 0.0, false)],
                    BlockStyle::Split => &[(0.0, 0.0, 0.0, -1.0, false), (0.0, 0.0, 0.0, 1.0, false)],
                    _ => &[(0.0, 0.0, 0.0, 0.0, false)],
                };
                for (p_idx, &(lag_t, dox, doy, slide_sgn, is_back)) in part_configs.iter().enumerate() {
                    let o = t - lag_t;
                    if o < b.enter_start || o >= b.exit_end {
                        continue;
                    }
                    let s = clamp01((o - b.enter_start) / b.enter_dur.max(0.001));
                    let c = if b.exit_end > b.exit_start {
                        clamp01((o - b.exit_start) / (b.exit_end - b.exit_start))
                    } else {
                        0.0
                    };
                    let mut sx = 1.0f32;
                    let mut sy = 1.0f32;
                    let mut rot = 0.0f32;
                    let mut alpha = 1.0f32;
                    let mut h_off = 0.0f32;
                    let mut g_off = 0.0f32;
                    let mut u0 = 0.0f32;
                    let mut u1 = 1.0f32;
                    let (sa, ca) = b.angle.sin_cos();

                    match b.style {
                        BlockStyle::Tile => {
                            let e = ease_out_back(s, 2.2);
                            sx = e;
                            sy = e;
                            rot = (b.rand[0] - 0.5) * 0.6 * (1.0 - ease_out_cubic(s));
                            alpha = clamp01(s * 5.0);
                        }
                        BlockStyle::Circle => {
                            let e = if s >= 1.0 { 1.0 } else { 1.0 - (s * PI * 3.5).cos() * (-5.0 * s).exp() * (1.0 - s) };
                            sx = e;
                            sy = e;
                            alpha = clamp01(s * 5.0);
                        }
                        BlockStyle::Stair => {
                            sy = ease_out_back(s, 1.8).max(0.0);
                            alpha = clamp01(s * 6.0);
                        }
                        BlockStyle::Marker => {
                            u1 = ease_out_cubic(s);
                        }
                        BlockStyle::Band => {
                            u1 = ease_out_quart(s);
                            sy = if s < 0.22 {
                                0.14
                            } else {
                                0.14 + 0.86 * ease_out_back((s - 0.22) / 0.78, 1.8)
                            };
                        }
                        BlockStyle::Slant | BlockStyle::Double => {
                            u1 = ease_out_expo(s);
                        }
                        BlockStyle::Outline => {
                            u1 = ease_in_out_cubic(s);
                        }
                        BlockStyle::Pill => {
                            sx = 0.2 + 0.8 * ease_out_back(s, 1.4);
                            sy = ease_out_back(clamp01(s * 1.5), 2.2).max(0.0);
                            alpha = clamp01(s * 4.0);
                        }
                        BlockStyle::Split => {
                            let e = ease_out_expo(s);
                            h_off = ca * slide_sgn * (1.0 - e) * b.length * 0.7;
                            g_off = sa * slide_sgn * (1.0 - e) * b.length * 0.7;
                            alpha = clamp01(s * 4.0);
                        }
                        BlockStyle::Ticket => {
                            sy = ease_out_back(s, 2.5).max(0.0);
                            sx = 0.7 + 0.3 * ease_out_cubic(s);
                            rot = -0.25 * (1.0 - ease_out_cubic(s));
                            alpha = clamp01(s * 4.0);
                        }
                        BlockStyle::None => {}
                    }

                    if c > 0.0 {
                        let is_wipe_style = matches!(
                            b.style,
                            BlockStyle::Band | BlockStyle::Slant | BlockStyle::Double | BlockStyle::Marker | BlockStyle::Outline
                        );
                        if is_wipe_style {
                            u0 = u0.max(ease_in_out_cubic(c));
                            if matches!(self.spec.exit, ExitAnim::Blink | ExitAnim::Dissolve) {
                                let ext = eval_exit_anim(
                                    self.spec.exit,
                                    c,
                                    o - b.exit_start,
                                    b.rand,
                                    b.to_center_x,
                                    b.to_center_y,
                                    ca,
                                    sa,
                                    7.0,
                                    self.motion,
                                );
                                alpha *= ext.alpha;
                            } else {
                                alpha *= 1.0 - clamp01((c - 0.85) / 0.15);
                            }
                        } else {
                            let ext = eval_exit_anim(
                                self.spec.exit,
                                c,
                                o - b.exit_start,
                                b.rand,
                                b.to_center_x,
                                b.to_center_y,
                                ca,
                                sa,
                                7.0,
                                self.motion,
                            );
                            h_off += ext.dx * b.unit;
                            g_off += ext.dy * b.unit;
                            let per_glyph = matches!(
                                b.style,
                                BlockStyle::Tile | BlockStyle::Circle | BlockStyle::Stair | BlockStyle::Marker
                            );
                            rot += ext.rotation * if per_glyph { 1.0 } else { 0.4 };
                            sx *= ext.scale_x;
                            sy *= ext.scale_y;
                            alpha *= ext.alpha;
                        }
                    }

                    if u1 <= u0 || alpha <= 0.001 {
                        continue;
                    }
                    let fin_alpha = alpha * clamp01(block_opacity) * alpha_mul;
                    let col = if p_idx == 1 && b.style == BlockStyle::Split {
                        b.secondary_color
                    } else if is_back {
                        b.primary_color
                    } else if b.style == BlockStyle::Double {
                        b.secondary_color
                    } else {
                        b.primary_color
                    };
                    let rgba = rgb_u32_to_rgba(col, fin_alpha);
                    let target = if is_back { &mut back_tris } else { &mut front_tris };

                    if !b.curved_pts.is_empty() {
                        // Curved band strip (`band && curved`)
                        let total_s = b.curved_pts.last().map(|p| p.s).unwrap_or(1.0).max(1.0);
                        let s_lo = u0 * total_s;
                        let s_hi = u1 * total_s;
                        let sample_pt = |target_s: f32| -> StripPoint {
                            let mut n = 1usize;
                            while n + 1 < b.curved_pts.len() && b.curved_pts[n].s < target_s {
                                n += 1;
                            }
                            let p0 = &b.curved_pts[n - 1];
                            let p1 = &b.curved_pts[n];
                            let frac = if p1.s > p0.s { clamp01((target_s - p0.s) / (p1.s - p0.s)) } else { 0.0 };
                            StripPoint {
                                x: lerp(p0.x, p1.x, frac),
                                y: lerp(p0.y, p1.y, frac),
                                nx: lerp(p0.nx, p1.nx, frac),
                                ny: lerp(p0.ny, p1.ny, frac),
                                s: target_s,
                            }
                        };
                        let mut span_pts = Vec::with_capacity(b.curved_pts.len() + 2);
                        span_pts.push(sample_pt(s_lo));
                        for pt in &b.curved_pts {
                            if pt.s > s_lo && pt.s < s_hi {
                                span_pts.push(pt.clone());
                            }
                        }
                        span_pts.push(sample_pt(s_hi));
                        let hw = b.thickness * 0.5 * sy;
                        let xf = Xform2D {
                            tx: bx_off + b.x + h_off,
                            ty: by_off + b.y + g_off,
                            rot: b.angle + rot,
                            sx,
                            sy: 1.0,
                        };
                        for w in span_pts.windows(2) {
                            let a = &w[0];
                            let bpt = &w[1];
                            let q0 = xf.apply(a.x - a.nx * hw, a.y - a.ny * hw);
                            let q1 = xf.apply(bpt.x - bpt.nx * hw, bpt.y - bpt.ny * hw);
                            let q2 = xf.apply(bpt.x + bpt.nx * hw, bpt.y + bpt.ny * hw);
                            let q3 = xf.apply(a.x + a.nx * hw, a.y + a.ny * hw);
                            push_quad_pts(target, q0, q1, q2, q3, rgba);
                        }
                        continue;
                    }

                    if b.style == BlockStyle::Outline {
                        let xf = Xform2D {
                            tx: bx_off + b.x + h_off,
                            ty: by_off + b.y + g_off,
                            rot: b.angle + rot,
                            sx,
                            sy,
                        };
                        let stroke_w = (b.thickness * 0.07).max(1.5);
                        let l_p = b.length;
                        let th_p = b.thickness;
                        let perim = 2.0 * (l_p + th_p);
                        let corners = [
                            [-l_p * 0.5, -th_p * 0.5],
                            [l_p * 0.5, -th_p * 0.5],
                            [l_p * 0.5, th_p * 0.5],
                            [-l_p * 0.5, th_p * 0.5],
                        ];
                        for &start_c in &[0usize, 2] {
                            let seg_lo = u0 * 0.5;
                            let seg_hi = u1 * 0.5;
                            let mut acc = 0.0f32;
                            let mut poly = Vec::new();
                            for step in 0..4 {
                                if acc >= seg_hi * perim {
                                    break;
                                }
                                let p_a = corners[(start_c + step) % 4];
                                let p_b = corners[(start_c + step + 1) % 4];
                                let edge_l = (p_b[0] - p_a[0]).hypot(p_b[1] - p_a[1]).max(1e-4);
                                let d0 = (seg_lo * perim).max(acc);
                                let d1 = (seg_hi * perim).min(acc + edge_l);
                                if d1 > d0 {
                                    let f0 = (d0 - acc) / edge_l;
                                    let f1 = (d1 - acc) / edge_l;
                                    if poly.is_empty() {
                                        poly.push([lerp(p_a[0], p_b[0], f0), lerp(p_a[1], p_b[1], f0)]);
                                    }
                                    poly.push([lerp(p_a[0], p_b[0], f1), lerp(p_a[1], p_b[1], f1)]);
                                }
                                acc += edge_l;
                            }
                            if poly.len() >= 2 {
                                push_polyline(target, &xf, &poly, stroke_w, false, rgba);
                            }
                        }
                        continue;
                    }

                    let mut tx = bx_off + b.x + h_off + dox;
                    let mut ty = by_off + b.y + g_off + doy;
                    let mut eff_sx = sx;
                    if b.anchor_mode == 1 {
                        tx += ca * b.length * u0;
                        ty += sa * b.length * u0;
                        eff_sx *= u1 - u0;
                    }
                    let xf = Xform2D {
                        tx,
                        ty,
                        rot: b.angle + rot,
                        sx: eff_sx,
                        sy,
                    };
                    match b.style {
                        BlockStyle::Tile => {
                            let t_pad = b.unit * 0.035;
                            push_round_rect(
                                target, &xf,
                                -b.length * 0.5 + t_pad, -b.thickness * 0.5,
                                b.length - t_pad * 2.0, b.thickness,
                                b.unit * 0.06, rgba,
                            );
                        }
                        BlockStyle::Circle => {
                            let r = (b.unit * 0.64).max(b.length.max(b.thickness) * 0.5);
                            push_circle(target, &xf, 0.0, 0.0, r, rgba);
                        }
                        BlockStyle::Stair => {
                            push_rect(target, &xf, -b.length * 0.5, -b.thickness, b.length, b.thickness, rgba);
                            let cap = rgb_u32_to_rgba(LIGHT_INK, 0.45 * fin_alpha);
                            push_rect(target, &xf, -b.length * 0.5, -b.thickness, b.length, b.unit * 0.07, cap);
                        }
                        BlockStyle::Marker => {
                            let s0 = b.unit * 0.06;
                            let y0 = b.unit * 0.06;
                            let y1 = b.unit * 0.58;
                            let l_m = b.length;
                            let q0 = xf.apply(s0, y0 + s0 * 0.5);
                            let q1 = xf.apply(l_m, y0);
                            let q2 = xf.apply(l_m - s0, y1);
                            let q3 = xf.apply(0.0, y1 - s0 * 0.4);
                            let mr_col = rgb_u32_to_rgba(col, fin_alpha * 0.92);
                            push_quad_pts(target, q0, q1, q2, q3, mr_col);
                        }
                        BlockStyle::Slant => {
                            let sh = b.thickness * 0.36;
                            let l_s = b.length;
                            let th = b.thickness;
                            let q0 = xf.apply(sh * 0.5, -th * 0.5);
                            let q1 = xf.apply(l_s + sh * 0.5, -th * 0.5);
                            let q2 = xf.apply(l_s - sh * 0.5, th * 0.5);
                            let q3 = xf.apply(-sh * 0.5, th * 0.5);
                            push_quad_pts(target, q0, q1, q2, q3, rgba);
                        }
                        BlockStyle::Double => {
                            push_rect(target, &xf, 0.0, -b.thickness * 0.5, b.length, b.thickness, rgba);
                        }
                        BlockStyle::Pill => {
                            push_round_rect(
                                target, &xf,
                                -b.length * 0.5, -b.thickness * 0.5,
                                b.length, b.thickness, b.thickness * 0.5, rgba,
                            );
                        }
                        BlockStyle::Split => {
                            if p_idx == 0 {
                                push_rect(target, &xf, -b.length * 0.5, -b.thickness * 0.5, b.length, b.thickness * 0.5 + 0.5, rgba);
                            } else {
                                push_rect(target, &xf, -b.length * 0.5, 0.0, b.length, b.thickness * 0.5, rgba);
                            }
                        }
                        BlockStyle::Ticket => {
                            push_ticket(target, &xf, b.length, b.thickness, rgba);
                        }
                        BlockStyle::Band => {
                            push_rect(target, &xf, 0.0, -b.thickness * 0.5, b.length, b.thickness, rgba);
                            if b.secondary_color != b.primary_color {
                                let stripe = rgb_u32_to_rgba(b.secondary_color, fin_alpha);
                                push_rect(
                                    target, &xf,
                                    0.0, b.thickness * 0.5 - b.thickness * 0.1,
                                    b.length, b.thickness * 0.1, stripe,
                                );
                            }
                        }
                        BlockStyle::None | BlockStyle::Outline => {}
                    }
                }
            }
            tris_out.extend_from_slice(&back_tris);
            tris_out.extend_from_slice(&front_tris);
        }

        // 2. Active glyphs layered: shadow -> outline -> halo -> fx -> main
        let mut sh_list = Vec::new();
        let mut out_list = Vec::new();
        let mut halo_list = Vec::new();
        let mut fx_list = Vec::new();
        let mut main_list = Vec::new();

        for g in &self.glyphs {
            let (vis, pose, sing) = self.eval_glyph(g, t, 0.0, true);
            if !vis {
                continue;
            }
            let sz = g.size;
            let gx = bx_off + g.x + (pose.dx + sing.dx) * sz;
            let gy = by_off + g.y + (pose.dy + sing.dy) * sz;
            let grot = g.rotation + pose.rotation + sing.rotation;
            let gsx = pose.scale_x * sing.scale * sing.scale_x;
            let gsy = pose.scale_y * sing.scale * sing.scale_y;
            let is_scramble = pose.scramble >= 0 && !self.scramble_pool.is_empty();
            let draw_ch = if is_scramble {
                self.scramble_pool[(pose.scramble as usize) % self.scramble_pool.len()].as_str()
            } else {
                g.char_str.as_str()
            };
            let eff_px = (sz * gsx.abs().max(gsy.abs())).clamp(8.0, 280.0);
            let ag = atlas.get_or_rasterize(draw_ch, eff_px, self.font_style);
            if ag.width <= 0.5 || ag.height <= 0.5 {
                continue;
            }
            let unit = sz / ag.bucket_px;
            let hw = ag.width * unit * 0.5;
            let hh = ag.height * unit * 0.5;
            let mut tint = mix_u32(g.tint, g.sung_tint, sing.color);
            tint = mix_u32(tint, g.flash_tint, sing.flash);
            if pose.backside {
                tint = g.back_tint;
            }

            let wipe_bounds = if self.spec.enter == EnterAnim::Wipe && t >= self.enter_min && t < self.enter_max {
                let (sa, ca) = g.angle.sin_cos();
                let u_lo = -(g.advance + sz * 0.4) * 0.5;
                let u_hi = u_lo + (g.advance + sz * 0.4) * pose.reveal;
                let cx_w = bx_off + g.x + pose.dx * sz;
                let cy_w = by_off + g.y + pose.dy * sz;
                let mut x0 = f32::INFINITY;
                let mut x1 = f32::NEG_INFINITY;
                let mut y0 = f32::INFINITY;
                let mut y1 = f32::NEG_INFINITY;
                for (u, v) in [(u_lo, -sz * 0.85), (u_hi, -sz * 0.85), (u_hi, sz * 0.85), (u_lo, sz * 0.85)] {
                    let px = cx_w + ca * u - sa * v;
                    let py = cy_w + sa * u + ca * v;
                    x0 = x0.min(px);
                    x1 = x1.max(px);
                    y0 = y0.min(py);
                    y1 = y1.max(py);
                }
                ([x0, y0], [x1, y1])
            } else {
                ([-1e6, -1e6], [1e6, 1e6])
            };

            let push_g = |dst: &mut Vec<HanabiGlyphInstance>, cx: f32, cy: f32, sx_m: f32, sy_m: f32, rot: f32, skew: f32, col: u32, al: f32, uv: [f32; 4], clip: ([f32; 2], [f32; 2])| {
                if al <= 0.002 {
                    return;
                }
                dst.push(HanabiGlyphInstance {
                    center_px: [cx, cy],
                    half_size_px: [hw * sx_m, hh * sy_m],
                    uv_rect: uv,
                    color: rgb_u32_to_rgba(col, al * alpha_mul),
                    rot_skew_scale: [rot, skew, 1.0, 0.0],
                    clip_min: clip.0,
                    clip_max: clip.1,
                });
            };
            let uv = [ag.u0, ag.v0, ag.u1, ag.v1];
            let has_split = pose.split > 0.001;
            let main_fade = if has_split { 1.0 - clamp01(pose.split * 3.0) } else { 1.0 };

            if self.spec.hard_shadow {
                let (s_vis, sp, _) = self.eval_glyph(g, t, 0.045, false);
                let sh_pose = if s_vis { sp } else { pose };
                let sx_pos = bx_off + g.x + (sh_pose.dx + sing.dx) * sz + 0.07 * sz;
                let sy_pos = by_off + g.y + (sh_pose.dy + sing.dy) * sz + 0.085 * sz;
                push_g(
                    &mut sh_list, sx_pos, sy_pos,
                    sh_pose.scale_x * sing.scale * sing.scale_x * 1.06,
                    sh_pose.scale_y * sing.scale * sing.scale_y * 1.06,
                    g.rotation + sh_pose.rotation + sing.rotation,
                    sh_pose.skew, g.shadow_tint,
                    pose.alpha.min(sh_pose.alpha) * main_fade, uv, wipe_bounds,
                );
            }

            if self.spec.outline {
                // Multi-offset outline halo using glyph bitmap (`fat` variant equivalent)
                let thick = sz * 0.055;
                for (ox_o, oy_o) in [(-thick, 0.0), (thick, 0.0), (0.0, -thick), (0.0, thick)] {
                    push_g(&mut out_list, gx + ox_o, gy + oy_o, gsx * 1.05, gsy * 1.05, grot, pose.skew, g.outline_tint, pose.alpha * main_fade, uv, wipe_bounds);
                }
            }

            if self.spec.sing == SingAnim::Glow && sing.glow > 0.002 {
                let gt = 1.0 + 0.14 * sing.glow;
                push_g(&mut halo_list, gx, gy, gsx * gt * 1.15, gsy * gt * 1.15, grot, 0.0, self.glow_color, pose.alpha * sing.glow * 0.95, uv, wipe_bounds);
            }

            if has_split {
                let t_sp = pose.split;
                let (sr, cr) = grot.sin_cos();
                let (d_a, f_a) = if self.vertical { (-0.45 * t_sp, -1.3 * t_sp) } else { (-1.3 * t_sp, -0.45 * t_sp) };
                let off_x = (d_a * cr - f_a * sr) * sz;
                let off_y = (d_a * sr + f_a * cr) * sz;
                if self.vertical {
                    let mid_v = (ag.v0 + ag.v1) * 0.5;
                    push_g(&mut fx_list, gx + off_x, gy + off_y - hh * 0.5, gsx, gsy * 0.5, grot, pose.skew, g.tint, pose.alpha, [ag.u0, ag.v0, ag.u1, mid_v], wipe_bounds);
                    push_g(&mut fx_list, gx - off_x, gy - off_y + hh * 0.5, gsx, gsy * 0.5, grot, pose.skew, g.tint, pose.alpha, [ag.u0, mid_v, ag.u1, ag.v1], wipe_bounds);
                } else {
                    let mid_u = (ag.u0 + ag.u1) * 0.5;
                    push_g(&mut fx_list, gx + off_x - hw * 0.5, gy + off_y, gsx * 0.5, gsy, grot, pose.skew, g.tint, pose.alpha, [ag.u0, ag.v0, mid_u, ag.v1], wipe_bounds);
                    push_g(&mut fx_list, gx - off_x + hw * 0.5, gy - off_y, gsx * 0.5, gsy, grot, pose.skew, g.tint, pose.alpha, [mid_u, ag.v0, ag.u1, ag.v1], wipe_bounds);
                }
            } else if pose.rgb_split > 0.001 {
                let d_sp = pose.rgb_split * sz;
                push_g(&mut fx_list, gx - d_sp, gy, gsx, gsy, grot, pose.skew, 16_722_000, pose.alpha * 0.9, uv, wipe_bounds);
                push_g(&mut fx_list, gx + d_sp, gy + d_sp * 0.2, gsx, gsy, grot, pose.skew, 2_156_799, pose.alpha * 0.9, uv, wipe_bounds);
            } else if pose.blur > 0.01 {
                let t1 = 1.0 + 0.16 * pose.blur;
                let t2 = 1.0 + 0.38 * pose.blur;
                push_g(&mut fx_list, gx, gy, gsx * t1, gsy * t1, grot, pose.skew, tint, pose.alpha * 0.4 * pose.blur, uv, wipe_bounds);
                push_g(&mut fx_list, gx, gy, gsx * t2, gsy * t2, grot, pose.skew, tint, pose.alpha * 0.22 * pose.blur, uv, wipe_bounds);
            }

            if !has_split {
                push_g(&mut main_list, gx, gy, gsx, gsy, grot, pose.skew, tint, pose.alpha, uv, wipe_bounds);
            }
        }

        glyphs_out.extend_from_slice(&sh_list);
        glyphs_out.extend_from_slice(&out_list);
        glyphs_out.extend_from_slice(&halo_list);
        glyphs_out.extend_from_slice(&fx_list);
        glyphs_out.extend_from_slice(&main_list);

        // 3. Typewriter cursor (`_e`) & Sing underlines (`ve`)
        if self.spec.enter == EnterAnim::Type {
            let mut latest: Option<&GlyphNode> = None;
            for g in &self.glyphs {
                if t >= g.enter_start && latest.map(|c| g.enter_start >= c.enter_start).unwrap_or(true) {
                    latest = Some(g);
                }
            }
            let target_g = latest.or_else(|| self.glyphs.first());
            if let Some(d) = target_g {
                let start_cursor = self.glyphs.iter().map(|g| g.enter_start).fold(f32::INFINITY, f32::min) - 0.25;
                let first_ex = self.glyphs.iter().map(|g| g.exit_start).fold(f32::INFINITY, f32::min);
                let end_cursor = (self.enter_max + 1.2).min(first_ex);
                let blink_on = t < self.enter_max || (((t - self.enter_max) / 0.28).floor() as i32) % 2 == 0;
                if t >= start_cursor && t < end_cursor && blink_on {
                    let sign = if latest.is_some() { 1.0 } else { -1.0 };
                    let a_off = (d.advance * 0.5 + d.size * 0.1) * sign;
                    let xf = Xform2D {
                        tx: bx_off + d.x + d.angle.cos() * a_off,
                        ty: by_off + d.y + d.angle.sin() * a_off,
                        rot: d.angle,
                        sx: (d.size * 0.09).max(2.0),
                        sy: d.size * 0.95,
                    };
                    push_rect(tris_out, &xf, -0.5, -0.5, 1.0, 1.0, rgb_u32_to_rgba(self.accent_color, alpha_mul));
                }
            }
        }

        for u in &self.underlines {
            let all_landed = u.member_indices.iter().all(|&mi| t >= self.glyphs[mi].landed);
            let r = clamp01((t - u.from) / (u.to - u.from).max(0.12));
            let i = clamp01((t - u.to - 0.12) / 0.28);
            let a = 1.0 - (1.0 - r).powi(3);
            let o = i.powi(3);
            let mut s = 1.0f32;
            for &mi in &u.member_indices {
                let gn = &self.glyphs[mi];
                let (vis, pose, _) = self.eval_glyph(gn, t, 0.0, false);
                s = s.min(if vis { pose.alpha } else { 0.0 });
            }
            if !all_landed || t < u.from || a <= o || s <= 0.002 {
                continue;
            }
            let xf = Xform2D {
                tx: bx_off + u.x + u.angle.cos() * u.length * o,
                ty: by_off + u.y + u.angle.sin() * u.length * o,
                rot: u.angle,
                sx: u.length * (a - o),
                sy: u.thick * (1.0 + 0.5 * (1.0 - clamp01((t - u.from) / 0.12))),
            };
            push_rect(tris_out, &xf, 0.0, -0.5, 1.0, 1.0, rgb_u32_to_rgba(u.color, s * alpha_mul));
        }
    }
}

/// Draw centered single line of glyphs (used by credits, labels, headlines).
pub fn emit_centered_text_glyphs(
    text: &str,
    cx: f32,
    cy: f32,
    font_px: f32,
    tracking_em: f32,
    rotation: f32,
    color_u32: u32,
    alpha: f32,
    style: FontStyleKind,
    atlas: &mut GlyphAtlas,
    glyphs_out: &mut Vec<HanabiGlyphInstance>,
) {
    if text.trim().is_empty() || alpha <= 0.002 {
        return;
    }
    let eff_px = font_px.clamp(8.0, 240.0);
    let mut items = Vec::new();
    let mut total_w = 0.0f32;
    let chars: Vec<char> = text.chars().collect();
    for (idx, ch) in chars.iter().enumerate() {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        let ag = atlas.get_or_rasterize(s, eff_px, style);
        let unit = font_px / ag.bucket_px;
        let adv = ag.advance * unit + if idx + 1 < chars.len() { font_px * tracking_em } else { 0.0 };
        items.push((ag, unit, adv));
        total_w += adv;
    }
    let (sr, cr) = rotation.sin_cos();
    let mut cursor = -total_w * 0.5;
    let rgba = rgb_u32_to_rgba(color_u32, alpha);
    for (ag, unit, adv) in items {
        let lx = cursor + adv * 0.5;
        cursor += adv;
        if ag.width <= 0.5 || ag.height <= 0.5 {
            continue;
        }
        glyphs_out.push(HanabiGlyphInstance {
            center_px: [cx + lx * cr, cy + lx * sr],
            half_size_px: [ag.width * unit * 0.5, ag.height * unit * 0.5],
            uv_rect: [ag.u0, ag.v0, ag.u1, ag.v1],
            color: rgba,
            rot_skew_scale: [rotation, 0.0, 1.0, 0.0],
            clip_min: [-1e6, -1e6],
            clip_max: [1e6, 1e6],
        });
    }
}

// ---------------------------------------------------------------------------
// Outro Credits (`Zn`, `Qn`, `er`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct CreditsTiming {
    pub active: bool,
    pub lyric_alpha: f32,
    pub lyric_blur: f32,
    pub poster_alpha: f32,
}

impl Default for CreditsTiming {
    fn default() -> Self {
        Self {
            active: false,
            lyric_alpha: 1.0,
            lyric_blur: 0.0,
            poster_alpha: 0.0,
        }
    }
}

pub fn eval_credits_timing(t: f32, lyric_end: Option<f32>, has_meta: bool) -> CreditsTiming {
    let Some(le) = lyric_end else {
        return CreditsTiming::default();
    };
    if !has_meta {
        return CreditsTiming::default();
    }
    let dt = t - le;
    if dt <= 0.0 {
        return CreditsTiming::default();
    }
    let r = smoothstep(dt / 1.2);
    CreditsTiming {
        active: true,
        lyric_alpha: 1.0 - r,
        lyric_blur: r * 6.0,
        poster_alpha: smoothstep((dt - 0.3) / 0.8),
    }
}

pub fn make_credits_title_line(title: &str) -> crate::lyrics::LyricLine {
    let chars: Vec<char> = title.chars().collect();
    let n = (0.12f32).min(2.0 / chars.len().max(1) as f32);
    let words: Vec<_> = chars
        .iter()
        .enumerate()
        .map(|(t, c)| crate::lyrics::WordSegment {
            text: c.to_string(),
            start: 1.45 + t as f32 * n,
            end: 1.45 + (t + 1) as f32 * n,
            is_word_like: !c.is_whitespace(),
            is_keyword: false,
            chars: Vec::new(),
        })
        .collect();
    crate::lyrics::LyricLine {
        start: 1.45,
        end: 1.45 + n * chars.len() as f32 + 0.4,
        mood: crate::lyrics::ParagraphMood::Outro,
        paragraph_id: 999,
        full_text: title.to_string(),
        segments: words,
    }
}

pub fn credits_bursts_and_launches(
    width: f32,
    height: f32,
    pal: &HanabiPalette,
) -> (Vec<super::fireworks::BurstEvent>, Vec<super::fireworks::LaunchEvent>) {
    use super::fireworks::{BurstEvent, LaunchEvent};
    use super::program::{BurstSpec, FireworkKind};
    let defs = [
        (0.5, 0.34, 1.10, BurstSpec::new(FireworkKind::Kamuro, &[0, 1, 3]).with_count(150).with_radius(0.46).with_duration(4.2), "hanabi:credits:crown", 1.0),
        (0.2, 0.30, 1.65, BurstSpec::new(FireworkKind::Senrin, &[1, 2, 3]), "hanabi:credits:left", 0.8),
        (0.8, 0.27, 1.90, BurstSpec::new(FireworkKind::Senrin, &[2, 3, 0]), "hanabi:credits:right", 0.8),
        (0.5, 0.22, 3.30, BurstSpec::new(FireworkKind::WillowRing, &[3, 0, 1]), "hanabi:credits:finale", 0.9),
    ];
    let mut bursts = Vec::with_capacity(4);
    let mut launches = Vec::with_capacity(4);
    for (idx, (fx, fy, at, spec, seed, scale)) in defs.into_iter().enumerate() {
        let bx = width * fx;
        let by = height * fy;
        bursts.push(BurstEvent {
            x: bx,
            y: by,
            at,
            spec,
            seed: seed.to_string(),
            scale,
            squash: 1.0,
            rotation: 0.0,
        });
        launches.push(LaunchEvent {
            from_x: bx + if idx % 2 == 0 { -1.0 } else { 1.0 } * width * 0.02,
            from_y: height * 1.03,
            to_x: bx,
            to_y: by,
            at: at - 0.45,
            duration: 0.45,
            color: pal.glow,
            seed: format!("hanabi:credits:launch{idx}"),
        });
    }
    (bursts, launches)
}

#[allow(clippy::too_many_arguments)]
pub fn emit_credits_text_and_collage(
    local_t: f32,
    poster_alpha: f32,
    width: f32,
    height: f32,
    pal: &HanabiPalette,
    title: &str,
    artist: &str,
    title_built: Option<&BuiltText>,
    collage_enabled: bool,
    atlas: &mut GlyphAtlas,
    font_style: FontStyleKind,
    tris_out: &mut Vec<TriVertex>,
    sprites_out: &mut Vec<SpriteInstance>,
    glyphs_out: &mut Vec<HanabiGlyphInstance>,
) {
    if poster_alpha <= 0.002 {
        return;
    }
    let t = local_t.max(0.0);
    if let Some(bt) = title_built {
        bt.emit(t, width * 0.5, height * 0.5, poster_alpha, 1.0, true, atlas, tris_out, glyphs_out);
    }
    if !artist.trim().is_empty() {
        let c_t = 1.45 + 2.0f32.min(0.12 * title.chars().count() as f32);
        let delay = if !title.trim().is_empty() { c_t } else { 1.2 };
        let a = smoothstep((t - delay) / 0.9);
        if a > 0.002 {
            let sz = (height * 0.03).max(13.0);
            let y_pos = height * 0.66 + (1.0 - a) * height * 0.02;
            emit_centered_text_glyphs(
                &artist.to_uppercase(),
                width * 0.5,
                y_pos,
                sz,
                0.3,
                0.0,
                pal.paper,
                a * 0.92 * poster_alpha,
                font_style,
                atlas,
                glyphs_out,
            );
        }
    }
    if collage_enabled {
        let tc = if t < 8.0 { t } else { 2.4 + (t - 2.4) % 5.6 };
        let unit = width.min(height);
        let diag = width.hypot(height) * 1.25;
        let items = [
            super::program::CollageItem::Strip {
                style: super::program::StripStyle::Film,
                x: width * 0.5,
                y: height * 0.85,
                length: diag,
                thickness: (unit * 0.075).max(18.0),
                rotation: 0.06,
                color: super::palette::KAWAII_STICKER_RING[0],
                speed: -unit * 0.12,
                from: -1.0,
                at: 1.85,
                exit_at: 1e6,
                exit_duration: 1.0,
            },
            super::program::CollageItem::Strip {
                style: super::program::StripStyle::Lace,
                x: width * 0.5,
                y: height * 0.13,
                length: diag,
                thickness: (unit * 0.06).max(18.0),
                rotation: -0.05,
                color: super::palette::KAWAII_STICKER_RING[3],
                speed: unit * 0.05,
                from: 1.0,
                at: 2.15,
                exit_at: 1e6,
                exit_duration: 1.0,
            },
            super::program::CollageItem::Pop {
                x: width * 0.72,
                y: height * 0.22,
                color: super::palette::POP_ICON_RING[0],
                size: unit * 0.12,
                rotation: 0.16,
                at: 1.14,
                duration: 1.4,
            },
        ];
        for it in &items {
            super::ornaments::emit_collage_item(
                it, tc, 0.0, 0.0, poster_alpha, unit, pal, atlas, font_style, tris_out, sprites_out, glyphs_out,
            );
        }
        let shapes = [
            super::program::StickerShape::Heart,
            super::program::StickerShape::Star,
            super::program::StickerShape::Ribbon,
            super::program::StickerShape::Sparkle,
        ];
        for (idx, &sh) in shapes.iter().enumerate() {
            let st = super::program::CollageItem::Sticker {
                shape: sh,
                x: width * 0.5 + if idx == 0 || idx == 3 { -1.0 } else { 1.0 } * (width * 0.38).min(unit * 0.62),
                y: height * 0.5 + if idx < 2 { -1.0 } else { 1.0 } * unit * 0.1,
                size: unit * 0.08,
                rotation: if idx % 2 == 0 { -1.0 } else { 1.0 } * 0.25,
                color: super::palette::KAWAII_STICKER_RING[(idx + 3) % 6],
                label: None,
                back_layer: false,
                at: 1.95 + idx as f32 * 0.12,
                exit_at: 1e6,
                exit_duration: 1.0,
            };
            super::ornaments::emit_collage_item(
                &st, tc, 0.0, 0.0, poster_alpha, unit, pal, atlas, font_style, tris_out, sprites_out, glyphs_out,
            );
        }
        for e in 0..6 {
            let fl = super::program::CollageItem::Floater {
                shape: shapes[e % 4],
                x: width * (0.12 + ((e as f32 * 0.37) % 1.0) * 0.76),
                y: height * 1.08,
                rise: height * 1.3,
                size: unit * (0.05 + (e % 3) as f32 * 0.012),
                color: super::palette::KAWAII_STICKER_RING[e % 6],
                at: 2.4 + e as f32 * 0.9,
                duration: 4.2,
                sway: unit * 0.03,
            };
            super::ornaments::emit_collage_item(
                &fl, tc, 0.0, 0.0, poster_alpha, unit, pal, atlas, font_style, tris_out, sprites_out, glyphs_out,
            );
        }
        let _ = SpriteId::Scissors;
    }
}
