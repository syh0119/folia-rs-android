// Verbatim port of official Folia `sonnetDebug-BpY2OW5X.js` 7-shot layout engine & glyph timing.

use std::f32::consts::PI;

use crate::fonts::GlyphAtlas;
use super::cluster::ClusterShape;
use super::motion::{ShotKind, hash_str, support_normal_offset};
use super::program::{ParagraphKind, Segment};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Hero,
    SemiHero,
    Support,
    Decoration,
}

impl Role {
    pub(super) fn weight(self) -> u16 {
        match self {
            Role::Hero | Role::SemiHero => 900,
            Role::Support => 700,
            Role::Decoration => 300,
        }
    }

    pub fn is_hero_like(self) -> bool {
        matches!(self, Role::Hero | Role::SemiHero)
    }
}

#[derive(Clone, Debug)]
pub struct Placement {
    pub segment_index: usize,
    pub text: String,
    pub role: Role,
    pub frame_hash: u32,
    pub word_like: bool,
    pub font_scale: f32,
    pub measured_width: f32,
    pub measured_height: f32,
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub enter_x: f32,
    pub enter_y: f32,
    pub vertical: bool,
    pub vertical_dir: bool,
    pub timing_phase: f32,
}

pub struct PlacedGlyph {
    pub(super) shape: ClusterShape,
    pub ch: String,
    pub base_x: f32,
    pub base_y: f32,
    pub enter_x: f32,
    pub enter_y: f32,
    pub entry_rotation: f32,
    pub final_rotation: f32,
    pub start_time: f32,
    pub settle_time: f32,
    pub font_px: f32,
    pub role: Role,
    pub z_depth: f32,
    pub ghost_dir: (f32, f32),
    pub ghost_dur: f32,
    pub ca_offset: f32,
    pub segment_index: usize,
}

#[inline]
fn is_cjk(c: char) -> bool {
    let u = c as u32;
    (0x4E00..=0x9FFF).contains(&u)
        || (0x3040..=0x30FF).contains(&u)
        || (0x3400..=0x4DBF).contains(&u)
        || (0xAC00..=0xD7AF).contains(&u)
}

fn has_cjk(s: &str) -> bool {
    s.chars().any(is_cjk)
}

fn non_space_grapheme_count(seg: &Segment) -> usize {
    seg.graphemes.iter().filter(|g| !g.ch.trim().is_empty()).count()
}

fn segment_score(seg: &Segment) -> f64 {
    let c = non_space_grapheme_count(seg).min(8) as f64;
    let d = (seg.end_time - seg.start_time).clamp(0.0, 2.5);
    c * 14.0 + d * 18.0
}

fn pick_hero_index(segs: &[&Segment]) -> usize {
    let mut best_idx = segs.iter().position(|s| s.is_word_like).unwrap_or(0);
    let mut best_score = f64::NEG_INFINITY;
    for (i, seg) in segs.iter().enumerate() {
        if !seg.is_word_like || non_space_grapheme_count(seg) == 0 {
            continue;
        }
        let sc = segment_score(seg);
        if sc > best_score {
            best_score = sc;
            best_idx = i;
        }
    }
    best_idx
}

fn pick_semi_heroes(segs: &[&Segment], hero_idx: usize) -> Vec<usize> {
    let Some(hero) = segs.get(hero_idx) else {
        return Vec::new();
    };
    let word_count = segs.iter().filter(|s| s.is_word_like && non_space_grapheme_count(s) > 0).count();
    if word_count < 4 {
        return Vec::new();
    }
    let min_score = segment_score(hero) * 0.35;
    let cands: Vec<(usize, &Segment)> = segs
        .iter()
        .enumerate()
        .filter(|&(i, s)| {
            i != hero_idx
                && s.is_word_like
                && non_space_grapheme_count(s) >= 2
                && i.abs_diff(hero_idx) >= 2
                && segment_score(s) >= min_score
        })
        .map(|(i, &s)| (i, s))
        .collect();
    if cands.is_empty() {
        return Vec::new();
    }
    let hero_left = (hero_idx as f32) <= ((segs.len().saturating_sub(1)) as f32) * 0.5;
    let primary_side: Vec<(usize, &Segment)> = cands
        .iter()
        .copied()
        .filter(|&(i, _)| if hero_left { i > hero_idx } else { i < hero_idx })
        .collect();
    let other_side: Vec<(usize, &Segment)> = cands
        .iter()
        .copied()
        .filter(|&(i, _)| if hero_left { i < hero_idx } else { i > hero_idx })
        .collect();
    let best_of = |list: &[(usize, &Segment)]| -> Option<usize> {
        list.iter()
            .rev()
            .max_by(|a, b| segment_score(a.1).total_cmp(&segment_score(b.1)))
            .map(|(i, _)| *i)
    };
    let mut out = Vec::new();
    if let Some(first) = best_of(&primary_side).or_else(|| best_of(&other_side)) {
        out.push(first);
        if word_count >= 9 {
            let filtered: Vec<(usize, &Segment)> =
                other_side.into_iter().filter(|&(i, _)| i.abs_diff(first) >= 2).collect();
            if let Some(second) = best_of(&filtered) {
                out.push(second);
            }
        }
    }
    out.sort_unstable();
    out
}

#[derive(Clone)]
struct BoxItem {
    index: usize,
    is_hero: bool,
    is_semi_hero: bool,
    text: String,
    font_scale: f32,
    vertical: bool,
    vertical_dir: bool,
    rotation: f32,
    w: f32,
    h: f32,
    v_w: Option<f32>,
    v_h: Option<f32>,
    v_scale: Option<f32>,
    timing_phase: f32,
    role_override: Option<Role>,
    x: f32,
    y: f32,
    enter_x: f32,
    enter_y: f32,
}

fn fit_scale_loop(boxes: &mut [BoxItem], width: f32, height: f32, mut run: impl FnMut(&mut [BoxItem], f32)) {
    let orig: Vec<(f32, f32, f32)> = boxes.iter().map(|b| (b.font_scale, b.w, b.h)).collect();
    let max_x = width * 0.48;
    let max_y = height * 0.46;
    for s in [1.0f32, 0.92, 0.84, 0.76, 0.68, 0.60, 0.52] {
        for (b, &(fs, w, h)) in boxes.iter_mut().zip(orig.iter()) {
            b.font_scale = fs * s;
            b.w = w * s;
            b.h = h * s;
        }
        run(boxes, s);
        if boxes.iter().all(|b| b.x.abs() + b.w * 0.5 <= max_x + 0.5 && b.y.abs() + b.h * 0.5 <= max_y + 0.5) {
            return;
        }
    }
}

fn layout_quiet_tableau(boxes: &mut [BoxItem], hero_idx: usize, width: f32, height: f32, stack_gap: f32, variant: usize) {
    let horiz = variant == 2 || variant == 3;
    for b in boxes.iter_mut() {
        b.vertical_dir = !horiz;
    }
    let half_h = height * 0.46;
    fit_scale_loop(boxes, width, height, |boxes, _| {
        boxes[hero_idx].x = 0.0;
        boxes[hero_idx].y = if horiz { 0.0 } else { -height * 0.1 };
        let hero_x = boxes[hero_idx].x;
        let hero_y = boxes[hero_idx].y;
        let hero_w = boxes[hero_idx].w;
        let hero_h = boxes[hero_idx].h;
        let extra = if variant == 3 { 70.0 } else { 0.0 };
        let col_step = boxes.iter().map(|b| b.w).fold(0.0f32, f32::max) + stack_gap + extra;
        let col_x = |w: f32, idx: usize| -> f32 {
            if variant == 1 {
                hero_x - hero_w * 0.5 + w * 0.5
            } else if variant == 3 {
                hero_x + if idx % 2 == 0 { 35.0 } else { -35.0 }
            } else {
                hero_x
            }
        };

        let mut col = 0i32;
        let mut cur_y = hero_y - hero_h * 0.5 - stack_gap;
        for i in (0..hero_idx).rev() {
            let bw = boxes[i].w;
            let bh = boxes[i].h;
            if cur_y - bh < -half_h {
                col += 1;
                cur_y = half_h;
            }
            boxes[i].x = col_x(bw, i) + (col as f32) * col_step;
            boxes[i].y = cur_y - bh * 0.5;
            cur_y -= bh + stack_gap;
            if variant == 1 {
                boxes[i].enter_x = 20.0;
                boxes[i].enter_y = 0.0;
            } else if variant == 3 {
                boxes[i].enter_x = if boxes[i].x > hero_x { 30.0 } else { -30.0 };
                boxes[i].enter_y = 0.0;
            } else {
                boxes[i].enter_x = 0.0;
                boxes[i].enter_y = 20.0;
            }
        }

        col = 0;
        cur_y = hero_y + hero_h * 0.5 + stack_gap;
        for i in (hero_idx + 1)..boxes.len() {
            let bw = boxes[i].w;
            let bh = boxes[i].h;
            if cur_y + bh > half_h {
                col += 1;
                cur_y = -half_h;
            }
            boxes[i].x = col_x(bw, i) - (col as f32) * col_step;
            boxes[i].y = cur_y + bh * 0.5;
            cur_y += bh + stack_gap;
            if variant == 1 {
                boxes[i].enter_x = -20.0;
                boxes[i].enter_y = 0.0;
            } else if variant == 3 {
                boxes[i].enter_x = if boxes[i].x > hero_x { 30.0 } else { -30.0 };
                boxes[i].enter_y = 0.0;
            } else {
                boxes[i].enter_x = 0.0;
                boxes[i].enter_y = -20.0;
            }
        }
    });
}

fn layout_tracking_ribbon(boxes: &mut [BoxItem], hero_idx: usize, width: f32, height: f32, flow_gap: f32, variant: usize) {
    for b in boxes.iter_mut() {
        b.vertical_dir = false;
    }
    fit_scale_loop(boxes, width, height, |boxes, _| {
        boxes[hero_idx].x = 0.0;
        boxes[hero_idx].y = 0.0;
        let hero_h = boxes[hero_idx].h;
        let hero_w = boxes[hero_idx].w;
        let row_y = |bh: f32, idx: usize| -> f32 {
            if variant == 1 {
                hero_h * 0.5 - bh * 0.5
            } else if variant == 2 {
                -hero_h * 0.5 + bh * 0.5
            } else if idx % 2 == 0 {
                10.0
            } else {
                -10.0
            }
        };
        let ex = if variant == 2 { 20.0 } else { 30.0 };
        let mut cx = -hero_w * 0.5 - flow_gap;
        for i in (0..hero_idx).rev() {
            let bw = boxes[i].w;
            let bh = boxes[i].h;
            boxes[i].x = cx - bw * 0.5;
            boxes[i].y = row_y(bh, i);
            cx -= bw + flow_gap;
            boxes[i].enter_x = ex;
            boxes[i].enter_y = 0.0;
        }
        cx = hero_w * 0.5 + flow_gap;
        for i in (hero_idx + 1)..boxes.len() {
            let bw = boxes[i].w;
            let bh = boxes[i].h;
            boxes[i].x = cx + bw * 0.5;
            boxes[i].y = row_y(bh, i);
            cx += bw + flow_gap;
            boxes[i].enter_x = -ex;
            boxes[i].enter_y = 0.0;
        }
    });
}

fn layout_editorial_column(
    boxes: &mut [BoxItem],
    hero_idx: usize,
    width: f32,
    height: f32,
    flow_gap: f32,
    stack_gap: f32,
    variant: usize,
    second_hero: Option<usize>,
) {
    match variant {
        0 => {
            for b in boxes.iter_mut() {
                b.vertical_dir = true;
            }
            fit_scale_loop(boxes, width, height, |boxes, _| {
                boxes[hero_idx].x = -width * 0.15;
                boxes[hero_idx].y = 0.0;
                let lx = boxes[hero_idx].x;
                let lw = boxes[hero_idx].w;
                let lh = boxes[hero_idx].h;
                let mut cy = -lh * 0.5 + stack_gap * 0.5;
                for i in 0..hero_idx {
                    boxes[i].x = lx + lw * 0.5 + flow_gap + boxes[i].w * 0.5;
                    boxes[i].y = cy + boxes[i].h * 0.5;
                    cy += boxes[i].h + stack_gap;
                    boxes[i].enter_x = -20.0;
                    boxes[i].enter_y = 0.0;
                }
                cy = -lh * 0.5 + stack_gap * 0.5;
                for i in (hero_idx + 1)..boxes.len() {
                    boxes[i].x = lx - lw * 0.5 - flow_gap - boxes[i].w * 0.5;
                    boxes[i].y = cy + boxes[i].h * 0.5;
                    cy += boxes[i].h + stack_gap;
                    boxes[i].enter_x = 20.0;
                    boxes[i].enter_y = 0.0;
                }
            });
        }
        1 => {
            for b in boxes.iter_mut() {
                b.vertical_dir = true;
            }
            fit_scale_loop(boxes, width, height, |boxes, _| {
                let rx = width * 0.28;
                let half_h = height * 0.46;
                let col_w = boxes.iter().map(|b| b.w).fold(0.0f32, f32::max) + stack_gap;
                let sum_h: f32 = boxes.iter().map(|b| b.h).sum();
                let total_h = sum_h + stack_gap * (boxes.len().saturating_sub(1) as f32);
                if sum_h * 0.52 + stack_gap * (boxes.len().saturating_sub(1) as f32) <= half_h * 2.0 {
                    let mut cy = -total_h * 0.5;
                    for b in boxes.iter_mut() {
                        b.x = rx - b.w * 0.5;
                        b.y = cy + b.h * 0.5;
                        cy += b.h + stack_gap;
                        b.enter_x = 20.0;
                        b.enter_y = 0.0;
                    }
                    return;
                }
                let mut col = 0i32;
                let mut cy = -half_h;
                for b in boxes.iter_mut() {
                    if cy + b.h > half_h {
                        col += 1;
                        cy = -half_h;
                    }
                    b.x = rx - (col as f32) * col_w - b.w * 0.5;
                    b.y = cy + b.h * 0.5;
                    cy += b.h + stack_gap;
                    b.enter_x = 20.0;
                    b.enter_y = 0.0;
                }
            });
        }
        2 => {
            for b in boxes.iter_mut() {
                b.vertical_dir = false;
            }
            fit_scale_loop(boxes, width, height, |boxes, _| {
                boxes[hero_idx].x = 0.0;
                boxes[hero_idx].y = -height * 0.25;
                let hy = boxes[hero_idx].y;
                let hw = boxes[hero_idx].w;
                let hh = boxes[hero_idx].h;
                if hero_idx > 0 {
                    let top_h = boxes[..hero_idx].iter().map(|b| b.h).fold(0.0f32, f32::max);
                    let top_w: f32 =
                        boxes[..hero_idx].iter().map(|b| b.w).sum::<f32>() + flow_gap * ((hero_idx - 1) as f32);
                    let ty = hy - hh * 0.5 - stack_gap - top_h * 0.5;
                    let mut cx = -top_w * 0.5;
                    for b in &mut boxes[..hero_idx] {
                        b.x = cx + b.w * 0.5;
                        b.y = ty;
                        cx += b.w + flow_gap;
                        b.enter_x = 0.0;
                        b.enter_y = -20.0;
                    }
                }
                let left_x = -hw * 0.25 - flow_gap;
                let right_x = hw * 0.25 + flow_gap;
                let mut cy = hy + hh * 0.5 + stack_gap;
                let mut i = hero_idx + 1;
                while i < boxes.len() {
                    let h1 = boxes[i].h;
                    let h2 = boxes.get(i + 1).map_or(0.0, |b| b.h);
                    let row_h = h1.max(h2);
                    boxes[i].x = left_x - boxes[i].w * 0.5;
                    boxes[i].y = cy + h1 * 0.5;
                    boxes[i].enter_x = -20.0;
                    boxes[i].enter_y = 0.0;
                    if let Some(b2) = boxes.get_mut(i + 1) {
                        b2.x = right_x + b2.w * 0.5;
                        b2.y = cy + h2 * 0.5;
                        b2.enter_x = 20.0;
                        b2.enter_y = 0.0;
                    }
                    cy += row_h + stack_gap;
                    i += 2;
                }
            });
        }
        3 => {
            for b in boxes.iter_mut() {
                b.vertical_dir = false;
            }
            let split = hero_idx.min(second_hero.unwrap_or(hero_idx));
            fit_scale_loop(boxes, width, height, |boxes, _| {
                let top_h = boxes[..=split].iter().map(|b| b.h).fold(0.0f32, f32::max);
                let bot_h = boxes.get(split + 1..).map_or(0.0, |s| s.iter().map(|b| b.h).fold(0.0f32, f32::max));
                let tot_h = top_h + stack_gap + bot_h;
                let ty = -tot_h * 0.5 + top_h * 0.5;
                let by = ty + top_h * 0.5 + stack_gap + bot_h * 0.5;

                let top_w: f32 = boxes[..=split].iter().map(|b| b.w).sum::<f32>() + flow_gap * (split as f32);
                let mut cx = -top_w * 0.5;
                for b in &mut boxes[..=split] {
                    b.x = cx + b.w * 0.5;
                    b.y = ty;
                    b.enter_x = 30.0;
                    b.enter_y = 0.0;
                    cx += b.w + flow_gap;
                }

                let bot_len = boxes.len().saturating_sub(split + 1);
                let bot_w: f32 = if bot_len > 0 {
                    boxes[split + 1..].iter().map(|b| b.w).sum::<f32>() + flow_gap * ((bot_len - 1) as f32)
                } else {
                    0.0
                };
                let mut cx2 = -bot_w * 0.5;
                for b in &mut boxes[split + 1..] {
                    b.x = cx2 + b.w * 0.5;
                    b.y = by;
                    b.enter_x = -30.0;
                    b.enter_y = 0.0;
                    cx2 += b.w + flow_gap;
                }
                let shift = top_w.max(bot_w) * 0.12;
                for b in &mut boxes[..=split] {
                    b.x -= shift;
                }
                for b in &mut boxes[split + 1..] {
                    b.x += shift;
                }
            });
        }
        _ => {
            for (i, b) in boxes.iter_mut().enumerate() {
                b.vertical_dir = i == hero_idx;
            }
            fit_scale_loop(boxes, width, height, |boxes, _| {
                let hero_last = hero_idx + 1 == boxes.len();
                let left_bound = -width * 0.4;
                let right_bound = width * 0.4;
                let mut cy = -height * 0.34;
                let mut cx = left_bound;
                let mut line_h = 0.0f32;
                for i in 0..hero_idx {
                    if cx > left_bound && cx + boxes[i].w > right_bound {
                        cy += line_h + stack_gap;
                        cx = left_bound;
                        line_h = 0.0;
                    }
                    boxes[i].x = cx + boxes[i].w * 0.5;
                    boxes[i].y = cy + boxes[i].h * 0.5;
                    boxes[i].enter_x = if hero_last { -25.0 } else { 25.0 };
                    boxes[i].enter_y = 0.0;
                    cx += boxes[i].w + flow_gap;
                    line_h = line_h.max(boxes[i].h);
                }
                if hero_idx > 0 {
                    cy += line_h;
                }
                cy += stack_gap;
                let hero_w = boxes[hero_idx].w;
                let hero_h = boxes[hero_idx].h;
                let hx0 = if hero_last { right_bound - hero_w } else { left_bound };
                boxes[hero_idx].x = hx0 + hero_w * 0.5;
                boxes[hero_idx].y = cy + hero_h * 0.5;
                let hero_bottom = cy + hero_h + stack_gap;
                let wrap_l = if hero_last { left_bound } else { hx0 + hero_w + flow_gap };
                let wrap_r = if hero_last { hx0 - flow_gap } else { right_bound };

                let (mut cur_l, mut cur_r) = if cy < hero_bottom - 0.5 { (wrap_l, wrap_r) } else { (left_bound, right_bound) };
                cx = cur_l;
                line_h = 0.0;
                for i in (hero_idx + 1)..boxes.len() {
                    if cx > cur_l && cx + boxes[i].w > cur_r {
                        cy += line_h + stack_gap;
                        let bounds = if cy < hero_bottom - 0.5 { (wrap_l, wrap_r) } else { (left_bound, right_bound) };
                        cur_l = bounds.0;
                        cur_r = bounds.1;
                        cx = cur_l;
                        line_h = 0.0;
                    }
                    boxes[i].x = cx + boxes[i].w * 0.5;
                    boxes[i].y = cy + boxes[i].h * 0.5;
                    boxes[i].enter_x = if hero_last { -25.0 } else { 25.0 };
                    boxes[i].enter_y = 0.0;
                    cx += boxes[i].w + flow_gap;
                    line_h = line_h.max(boxes[i].h);
                }
            });
        }
    }
}

fn layout_fragment_collage(boxes: &mut [BoxItem], hero_idx: usize, width: f32, height: f32, flow_gap: f32, stack_gap: f32, variant: usize) {
    for (i, b) in boxes.iter_mut().enumerate() {
        if i != hero_idx {
            if ((b.rotation / (PI * 0.5)).round() as i32).abs() % 2 == 1 {
                std::mem::swap(&mut b.w, &mut b.h);
            }
            b.rotation = 0.0;
        }
    }
    fit_scale_loop(boxes, width, height, |boxes, scale| {
        boxes[hero_idx].x = 0.0;
        boxes[hero_idx].y = 0.0;
        let base_r = boxes[hero_idx].w.hypot(boxes[hero_idx].h) * 0.5 + stack_gap;
        let total = boxes.len().saturating_sub(1).max(1) as f32;
        let squash = 0.65f32;
        let mut placed: Vec<[f32; 4]> = vec![[
            -boxes[hero_idx].w * 0.5,
            boxes[hero_idx].w * 0.5,
            -boxes[hero_idx].h * 0.5,
            boxes[hero_idx].h * 0.5,
        ]];
        let mut angle = PI * 0.25;
        let mut p = 0usize;
        for i in 0..boxes.len() {
            if i == hero_idx {
                continue;
            }
            let bw = boxes[i].w;
            let bh = boxes[i].h;
            let extra = match variant {
                1 => (35.0 + (p as f32 / total) * 150.0) * scale,
                2 => (if p % 2 == 1 { 140.0 } else { 50.0 }) * scale,
                _ => (45.0 + ((p * 23) % 90) as f32) * scale,
            };
            p += 1;
            let mut r = base_r + extra;
            let mut g = angle;
            let mut found = false;
            let mut rect = [0.0f32; 4];
            for ring in 0..14 {
                for _ in 0..400 {
                    let cx = g.cos() * r;
                    let cy = g.sin() * r * squash;
                    rect = [cx - bw * 0.5, cx + bw * 0.5, cy - bh * 0.5, cy + bh * 0.5];
                    let ok = placed.iter().all(|o| {
                        let sep_x = (o[0] - rect[1]).max(rect[0] - o[1]);
                        let sep_y = (o[2] - rect[3]).max(rect[2] - o[3]);
                        sep_x.max(sep_y) >= flow_gap
                    });
                    if ok {
                        found = true;
                        break;
                    }
                    g += 0.07;
                }
                if found {
                    break;
                }
                r += (36.0 + (ring as f32) * 12.0) * scale;
            }
            angle = g + 0.02;
            placed.push(rect);
            boxes[i].x = g.cos() * r;
            boxes[i].y = g.sin() * r * squash;
            boxes[i].vertical_dir = g.cos().abs() >= g.sin().abs();
            boxes[i].enter_x = g.cos() * -60.0;
            boxes[i].enter_y = g.sin() * -60.0;
        }
    });
}

fn layout_cross_impact(boxes: &mut [BoxItem], hero_idx: usize, width: f32, height: f32, flow_gap: f32, stack_gap: f32) {
    let top_count = hero_idx / 2;
    let right_total = boxes.len().saturating_sub(1 + hero_idx);
    let right_count = (right_total + 1) / 2;
    fit_scale_loop(boxes, width, height, |boxes, _| {
        boxes[hero_idx].x = 0.0;
        boxes[hero_idx].y = 0.0;
        let hw = boxes[hero_idx].w;
        let hh = boxes[hero_idx].h;

        let mut cx = -hw * 0.5 - stack_gap;
        for i in (top_count..hero_idx).rev() {
            boxes[i].vertical_dir = false;
            boxes[i].x = cx - boxes[i].w * 0.5;
            boxes[i].y = if i % 2 == 0 { 10.0 } else { -10.0 };
            cx -= boxes[i].w + flow_gap;
            boxes[i].enter_x = -30.0;
            boxes[i].enter_y = 0.0;
        }
        let mut cy = -hh * 0.5 - stack_gap;
        for i in (0..top_count).rev() {
            boxes[i].vertical_dir = true;
            boxes[i].x = if i % 2 == 0 { 15.0 } else { -15.0 };
            boxes[i].y = cy - boxes[i].h * 0.5;
            cy -= boxes[i].h + stack_gap;
            boxes[i].enter_x = 0.0;
            boxes[i].enter_y = -30.0;
        }
        cx = hw * 0.5 + stack_gap;
        let right_end = (hero_idx + right_count).min(boxes.len().saturating_sub(1));
        for i in (hero_idx + 1)..=right_end {
            boxes[i].vertical_dir = false;
            boxes[i].x = cx + boxes[i].w * 0.5;
            boxes[i].y = if i % 2 == 0 { 10.0 } else { -10.0 };
            cx += boxes[i].w + flow_gap;
            boxes[i].enter_x = 30.0;
            boxes[i].enter_y = 0.0;
        }
        cy = hh * 0.5 + stack_gap;
        for i in (right_end + 1)..boxes.len() {
            boxes[i].vertical_dir = true;
            boxes[i].x = if i % 2 == 0 { 15.0 } else { -15.0 };
            boxes[i].y = cy + boxes[i].h * 0.5;
            cy += boxes[i].h + stack_gap;
            boxes[i].enter_x = 0.0;
            boxes[i].enter_y = 30.0;
        }
    });
}

fn layout_poster_blocks(boxes: &mut [BoxItem], width: f32, height: f32, base_font: f32, seed: u32) {
    let gap = (base_font * 0.35).clamp(16.0, 40.0);
    let v_gap = gap * 1.15;
    let frame_w = width * 0.84;
    let frame_h = height * 0.80;
    let frame_x = -width * 0.42;
    let frame_y = -height * 0.40;
    let horiz = seed % 2 == 0;
    let max_u = if horiz { frame_w } else { frame_h };
    let max_v = if horiz { frame_h } else { frame_w };

    let emphasis = |b: &BoxItem| b.is_hero || b.is_semi_hero;
    let mut best_rects = Vec::with_capacity(boxes.len());
    let mut best_v_total = 0.0;
    for scale in [1.0f32, 0.92, 0.84, 0.76, 0.68, 0.60, 0.52] {
        best_rects.clear();
        let measure = |b: &BoxItem| {
            let vertical = !horiz && b.v_w.is_some();
            let (w, h, size) = if vertical {
                (b.v_w.unwrap(), b.v_h.unwrap(), b.v_scale.unwrap())
            } else { (b.w, b.h, b.font_scale) };
            let (u, v) = if horiz { (w, h) } else { (h, w) };
            (u * scale, v * scale, size * scale, vertical)
        };
        let mut v = 0.0f32;
        let mut flip = ((seed >> 1) & 1) == 1;
        let mut i = 0;
        // Each emphasis zone can share one band with the following support
        // group. Only that group wraps beside it. The next zone clears both.
        while i < boxes.len() {
            let mut reserved = 0.;
            let mut bottom = v;
            if emphasis(&boxes[i]) {
                let (u_size, v_size, size, vertical) = measure(&boxes[i]);
                let beside = boxes.get(i + 1).is_some_and(|b| !emphasis(b));
                let limit = if beside { 0.62 } else { 0.9 };
                let shrink = (max_u * limit / u_size).min(max_v * 0.66 / v_size).min(1.);
                let (uw, vh) = (u_size * shrink, v_size * shrink);
                let u = if boxes.len() == 1 { (max_u - uw) * 0.5 }
                    else if !beside && flip { max_u - uw } else { 0. };
                best_rects.push((u, v, uw, vh, size * shrink, vertical));
                i += 1;
                bottom = v + vh + v_gap;
                if !beside {
                    v = bottom;
                    flip = !flip;
                    continue;
                }
                reserved = uw + gap;
            }
            let capacity = (max_u - reserved).max(gap * 2.);
            while i < boxes.len() && !emphasis(&boxes[i]) {
                let start = i;
                let mut used = 0.;
                let mut line_height = 0.0f32;
                while i < boxes.len() && !emphasis(&boxes[i]) {
                    let (uw, vh, size, vertical) = measure(&boxes[i]);
                    if i > start && used + gap + uw > capacity { break; }
                    let shrink = (capacity / uw).clamp(0.5, 1.);
                    if i > start { used += gap; }
                    best_rects.push((reserved + used, v, uw * shrink, vh * shrink, size * shrink, vertical));
                    line_height = line_height.max(vh * shrink);
                    used += uw * shrink;
                    i += 1;
                }
                if i > start + 1 {
                    let spread = ((capacity - used) / (i - start - 1) as f32).clamp(0., gap * 2.5);
                    for (n, rect) in best_rects[start..i].iter_mut().enumerate() {
                        rect.0 += n as f32 * spread;
                    }
                }
                v += line_height + v_gap;
            }
            v = v.max(bottom);
        }
        best_v_total = best_rects.iter().map(|r| r.1 + r.3).fold(0., f32::max);
        if best_v_total <= max_v + 0.5 { break; }
    }

    let final_fit = if best_v_total > max_v && best_v_total > 1.0 { max_v / best_v_total } else { 1.0 };
    let v_offset = ((max_v - best_v_total * final_fit) * 0.5).max(0.0);
    for (b, &(u, v, uw, vh, sc, use_v)) in boxes.iter_mut().zip(best_rects.iter()) {
        let u = u * final_fit;
        let v = v * final_fit + v_offset;
        let uw = uw * final_fit;
        let vh = vh * final_fit;
        let (rx, ry, rw, rh) = if horiz {
            (frame_x + u, frame_y + v, uw, vh)
        } else {
            (frame_x + frame_w - v - vh, frame_y + u, vh, uw)
        };
        b.font_scale = sc * final_fit;
        b.w = rw;
        b.h = rh;
        b.x = rx + rw * 0.5;
        b.y = ry + rh * 0.5;
        b.rotation = 0.0;
        b.vertical = use_v;
        b.vertical_dir = !horiz;
        if horiz {
            b.enter_x = (if b.x < 0.0 { -1.0 } else { 1.0 }) * (base_font * 0.45).min(28.0);
            b.enter_y = (base_font * 0.25).min(18.0);
        } else {
            b.enter_x = (base_font * 0.25).min(18.0);
            b.enter_y = (if b.y < 0.0 { -1.0 } else { 1.0 }) * (base_font * 0.45).min(28.0);
        }
    }
}

/// Official `se(...)` 7-shot layout solver
pub fn compute_shot_layout(
    atlas: &mut GlyphAtlas,
    lines: &[Vec<&Segment>],
    shot_kind: ShotKind,
    _paragraph_kind: ParagraphKind,
    width: f32,
    height: f32,
    base_font: f32,
) -> Vec<Placement> {
    let flat: Vec<&Segment> = lines.iter().flat_map(|l| l.iter().copied()).collect();
    if flat.is_empty() {
        return Vec::new();
    }
    let mut hero_indices = Vec::new();
    let mut semi_indices = Vec::new();
    let mut offset = 0usize;
    for line in lines {
        let h = pick_hero_index(line);
        hero_indices.push(offset + h);
        for sh in pick_semi_heroes(line, h) {
            semi_indices.push(offset + sh);
        }
        offset += line.len();
    }
    let main_hero = pick_hero_index(&flat);

    let mids: Vec<f32> = flat.iter().map(|s| ((s.start_time + s.end_time) * 0.5) as f32).collect();
    let min_m = mids.iter().copied().fold(f32::INFINITY, f32::min);
    let max_m = mids.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span_m = max_m - min_m;
    let phases: Vec<f32> = mids
        .iter()
        .enumerate()
        .map(|(i, &m)| if span_m > 0.001 { (m - min_m) / span_m } else { i as f32 / flat.len().saturating_sub(1).max(1) as f32 })
        .collect();

    let char_sum: usize = flat.iter().map(|s| s.text.trim().encode_utf16().count().max(1)).sum::<usize>() + flat.len();
    let joined_seed = hash_str(&flat.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\u{241F}"));
    let mut edit_var = char_sum % 5;
    let ribbon_var = char_sum % 3;
    let quiet_var = char_sum % 4;
    let collage_var = char_sum % 3;
    let mut second_hero = None;
    if edit_var == 3 && flat.len() > 2 {
        let mut best_sc = f64::NEG_INFINITY;
        for (i, seg) in flat.iter().enumerate() {
            if i == main_hero || !seg.is_word_like || non_space_grapheme_count(seg) == 0 {
                continue;
            }
            let bonus = if i.abs_diff(main_hero) > 1 { 50.0 } else { 0.0 };
            let sc = segment_score(seg) + bonus;
            if sc > best_sc {
                best_sc = sc;
                second_hero = Some(i);
            }
        }
        if second_hero.is_none() {
            edit_var = 0;
        }
    } else if edit_var == 3 {
        edit_var = 0;
    } else if edit_var == 4 && flat.len() < 2 {
        edit_var = 2;
    }

    let mut boxes: Vec<BoxItem> = flat
        .iter()
        .enumerate()
        .map(|(i, seg)| {
            let is_hero = hero_indices.contains(&i) || (shot_kind == ShotKind::EditorialColumn && edit_var == 3 && second_hero == Some(i));
            let is_semi = semi_indices.contains(&i) && !is_hero;
            let is_hl = is_hero || is_semi;
            let (p_scale, m_scale, mut vert): (f32, f32, bool) = match shot_kind {
                ShotKind::EditorialColumn => match edit_var {
                    3 => (3.8, 1.3, false),
                    4 => (4.2, 1.25, is_hl),
                    2 => (3.2, 1.2, false),
                    _ => (4.0, 1.2, is_hl),
                },
                ShotKind::TypeImpact => (5.5, 1.5, false),
                ShotKind::FragmentCollage => (3.2, 1.35, is_semi || i % 4 == 0),
                ShotKind::TrackingRibbon => (3.5, 1.5, false),
                ShotKind::MaskReveal => (4.5, 1.6, is_hl),
                ShotKind::PosterBlocks => (4.4, 1.15, false),
                ShotKind::QuietTableau => (3.0, 1.15, is_hl && (quiet_var == 0 || quiet_var == 1)),
            };
            let mut fscale = if is_hero { p_scale } else if is_semi { (m_scale * 1.35).max(p_scale * 0.72) } else { m_scale };
            let mut rot = 0.0f32;
            let rotate_latin = vert && non_space_grapheme_count(seg) > 1 && !has_cjk(&seg.text);
            if rotate_latin {
                vert = false;
                rot += PI * 0.5;
            }
            let mut fpx = base_font * fscale;
            let role = if is_hero { Role::Hero } else if is_semi { Role::SemiHero } else { Role::Support };
            let measure = |atlas: &mut GlyphAtlas, text: &str| {
                ClusterShape::new(atlas, text, fpx, role.weight()).advance_em() * fpx
            };
            let text_w = if rotate_latin {
                seg.graphemes.iter().filter(|g| !g.ch.trim().is_empty())
                    .map(|g| measure(atlas, &g.ch).max(fpx * 0.2)).sum()
            } else {
                measure(atlas, &seg.text)
            };
            let mut bw = if rotate_latin { fpx * 1.2 } else { text_w };
            let mut bh = if rotate_latin { text_w } else { fpx * 1.2 };
            let column = vert || (shot_kind == ShotKind::PosterBlocks && has_cjk(&seg.text));
            let column_em = if column {
                seg.graphemes.iter().map(|g| measure(atlas, &g.ch) / fpx).reduce(f32::max).unwrap_or(1.).max(0.2)
            } else { 1. };
            if vert {
                let gcount = seg.graphemes.len().max(1);
                bw = column_em * fpx;
                bh = (gcount as f32) * fpx * 0.9;
            }
            let max_w = width * 0.82;
            let max_h = height * 0.82;
            let shrink = (max_w / bw.max(1.0)).min(max_h / bh.max(1.0)).min(1.0);
            if shrink < 1.0 {
                fpx *= shrink;
                fscale *= shrink;
                bw *= shrink;
                bh *= shrink;
            }
            let (v_w, v_h, v_scale) = if shot_kind == ShotKind::PosterBlocks && has_cjk(&seg.text) {
                let gcount = seg.graphemes.len().max(1);
                let rw = column_em * fpx;
                let rh = (gcount as f32) * fpx * 0.9;
                let a = (max_w / rw.max(1.0)).min(max_h / rh.max(1.0)).min(1.0);
                (Some(rw * a), Some(rh * a), Some(fscale * a))
            } else {
                (None, None, None)
            };
            BoxItem {
                index: i,
                is_hero,
                is_semi_hero: is_semi,
                text: seg.text.clone(),
                font_scale: fscale,
                vertical: vert,
                vertical_dir: false,
                rotation: rot,
                w: bw,
                h: bh,
                v_w,
                v_h,
                v_scale,
                timing_phase: phases[i],
                role_override: None,
                x: 0.0,
                y: 0.0,
                enter_x: 0.0,
                enter_y: 0.0,
            }
        })
        .collect();

    if main_hero < boxes.len() {
        let flow_gap = (base_font * 0.35).clamp(16.0, 40.0);
        let stack_gap = (flow_gap * 1.35).max(24.0);
        match shot_kind {
            ShotKind::PosterBlocks => layout_poster_blocks(&mut boxes, width, height, base_font, joined_seed),
            ShotKind::QuietTableau => layout_quiet_tableau(&mut boxes, main_hero, width, height, stack_gap, quiet_var),
            ShotKind::TrackingRibbon => layout_tracking_ribbon(&mut boxes, main_hero, width, height, flow_gap, ribbon_var),
            ShotKind::EditorialColumn => {
                layout_editorial_column(&mut boxes, main_hero, width, height, flow_gap, stack_gap, edit_var, second_hero)
            }
            ShotKind::FragmentCollage => {
                layout_fragment_collage(&mut boxes, main_hero, width, height, flow_gap, stack_gap, collage_var)
            }
            ShotKind::TypeImpact | ShotKind::MaskReveal => {
                layout_cross_impact(&mut boxes, main_hero, width, height, flow_gap, stack_gap)
            }
        }
        boxes[main_hero].enter_x = 0.0;
        boxes[main_hero].enter_y = height * 0.15;

        // Official giant hollow decorative background text (`role: decoration`)
        if !matches!(shot_kind, ShotKind::QuietTableau | ShotKind::PosterBlocks) {
            let mut decors = Vec::new();
            let heroes: Vec<BoxItem> = boxes.iter().filter(|b| b.is_hero).cloned().collect();
            for (n, hb) in heroes.iter().enumerate() {
                let mut d = hb.clone();
                d.is_hero = false;
                d.role_override = Some(Role::Decoration);
                d.font_scale = (hb.font_scale * 3.5).min(5.5).max(2.8);
                d.vertical = false;
                d.x = hb.x - width * (0.10 - (n as f32) * 0.03);
                d.y = hb.y - height * (0.05 - (n as f32) * 0.02);
                d.rotation = -0.15 + if n % 2 == 0 { 0.0 } else { 0.05 };
                d.enter_x = -width * 0.05;
                d.enter_y = -height * 0.05;
                decors.push(d);
            }
            if boxes.len() > 1 && !heroes.is_empty() {
                let last_pick = if boxes.last().unwrap().is_hero { &boxes[0] } else { boxes.last().unwrap() };
                let mut d = last_pick.clone();
                d.is_hero = false;
                d.role_override = Some(Role::Decoration);
                d.font_scale = (heroes[0].font_scale * 2.2).min(3.5).max(1.8);
                d.vertical = false;
                d.x = heroes[0].x + width * 0.25;
                d.y = heroes[0].y + height * 0.15;
                d.rotation = 0.08;
                d.enter_x = width * 0.05;
                d.enter_y = height * 0.05;
                decors.push(d);
            }
            decors.extend(boxes);
            boxes = decors;
        }
    }

    boxes
        .into_iter()
        .map(|b| Placement {
            segment_index: b.index,
            frame_hash: hash_str(&format!("{}:{}:{}:frame-decor", b.text,
                flat[b.index].start_offset, flat[b.index].end_offset)),
            word_like: flat[b.index].is_word_like,
            text: b.text,
            role: b.role_override.unwrap_or(if b.is_hero {
                Role::Hero
            } else if b.is_semi_hero {
                Role::SemiHero
            } else {
                Role::Support
            }),
            font_scale: b.font_scale,
            measured_width: b.w,
            measured_height: b.h,
            x: b.x,
            y: b.y,
            rotation: b.rotation,
            enter_x: b.enter_x,
            enter_y: b.enter_y,
            vertical: b.vertical,
            vertical_dir: b.vertical_dir,
            timing_phase: b.timing_phase,
        })
        .collect()
}

/// Official `le(...)` per-glyph position & settle timing
pub fn expand_placement_glyphs(
    atlas: &mut GlyphAtlas,
    seg: &Segment,
    placement: &Placement,
    base_font: f32,
    shot_start: f32,
    shot_end: f32,
) -> Vec<PlacedGlyph> {
    let font_px = base_font * placement.font_scale;
    let h = hash_str(&format!("{}:{}:{}:{}:normal-offset", seg.text, seg.start_offset, seg.end_offset, placement.segment_index));
    let r01 = (h as f32) / 4_294_967_295.0;
    let (nox, noy) = support_normal_offset(
        placement.role == Role::Support,
        placement.vertical_dir,
        placement.rotation,
        font_px,
        r01,
    );
    let px = placement.x + nox;
    let py = placement.y + noy;

    let shot_dur = (shot_end - shot_start).max(0.001);
    let settle_dur = (shot_dur * 0.42).clamp(0.65, 1.8).min(shot_dur * 0.72);

    let z_depth = if placement.role == Role::Decoration {
        let sign = if (h & 1) == 0 { 1.0 } else { -1.0 };
        sign * (0.5 + (((h >> 8) & 255) as f32 / 255.0) * 0.8)
    } else {
        0.0
    };

    // Normal direction for semi-hero ghosting
    let (nx, ny) = if placement.vertical_dir { (1.0f32, 0.0f32) } else { (0.0f32, 1.0f32) };
    let (cs_n, sn_n) = ((-placement.rotation).cos(), (-placement.rotation).sin());
    let g_sign = if (h % 2) == 0 { 1.0 } else { -1.0 };
    let ghost_dir = (
        (nx * cs_n - ny * sn_n) * g_sign * font_px * 0.85,
        (nx * sn_n + ny * cs_n) * g_sign * font_px * 0.85,
    );
    let ghost_dur = (shot_dur * 0.12 + 0.1).clamp(0.4, 0.7);
    let ca_offset = if placement.role == Role::Decoration {
        0.0
    } else if placement.role.is_hero_like() {
        font_px * 0.025
    } else {
        font_px * 0.010
    };

    let shapes: Vec<_> = seg.graphemes.iter().map(|g| {
        let shape = ClusterShape::new(atlas, &g.ch, font_px, placement.role.weight());
        let advance = if placement.vertical { 0.9 } else { shape.advance_em().max(0.2) };
        (shape, advance * font_px)
    }).collect();
    let total: f32 = shapes.iter().map(|(_, w)| w).sum();
    let mut cursor = -total * 0.5;
    let (cs, sn) = (placement.rotation.cos(), placement.rotation.sin());

    seg.graphemes
        .iter()
        .zip(shapes)
        .enumerate()
        .map(|(idx, (g, (shape, w)))| {
            let lx = if placement.vertical { 0.0 } else { cursor + w * 0.5 };
            let ly = if placement.vertical { cursor + w * 0.5 } else { 0.0 };
            cursor += w;
            let sign = if idx % 2 == 0 { -1.0 } else { 1.0 };
            let start_t = g.start_time;
            PlacedGlyph {
                shape,
                ch: g.ch.clone(),
                base_x: px + lx * cs - ly * sn,
                base_y: py + lx * sn + ly * cs,
                enter_x: placement.enter_x + if placement.vertical { sign * font_px * 0.28 } else { 0.0 },
                enter_y: placement.enter_y + if placement.vertical { 0.0 } else { sign * font_px * 0.24 },
                entry_rotation: sign * if placement.role.is_hero_like() { 0.055 } else { 0.035 },
                final_rotation: placement.rotation,
                start_time: start_t,
                settle_time: (start_t + settle_dur).max(start_t + 0.08),
                font_px,
                role: placement.role,
                z_depth,
                ghost_dir,
                ghost_dur,
                ca_offset,
                segment_index: placement.segment_index,
            }
        })
        .collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::lyrics::build_song_from_lrc;
    use super::super::program::compile_song;

    #[test]
    fn combining_marks_and_joiners_do_not_add_layout_cells() {
        let song = build_song_from_lrc(r#"{"lines":[{"t":100,"d":1200,"x":"q́👨‍👩‍👧‍👦"}]}"#, 1700).unwrap();
        let program = compile_song(&song);
        let line = &program.paragraphs[0].lines[0];
        let mut atlas = GlyphAtlas::new();
        let lines = vec![line.segments.iter().collect()];
        let placements = compute_shot_layout(&mut atlas, &lines, ShotKind::PosterBlocks,
            program.paragraphs[0].kind, 960., 540., 80.);
        let glyphs: Vec<_> = placements.iter().flat_map(|p| {
            expand_placement_glyphs(&mut atlas, &line.segments[p.segment_index], p, 80., 0.1, 1.3)
        }).collect();
        assert_eq!(glyphs.iter().map(|g| g.ch.as_str()).collect::<Vec<_>>(), ["q\u{301}", "👨‍👩‍👧‍👦"]);
    }

    #[test]
    fn hero_selection_and_justified_poster_match_double_precision_layout() {
        let song = build_song_from_lrc(include_str!("../../tests/lyrics.json"), 25000).unwrap();
        let program = compile_song(&song);
        let lines: Vec<_> = program.paragraphs.iter().flat_map(|p| &p.lines)
            .map(|l| l.segments.iter().filter(|s| !s.text.trim().is_empty()).collect::<Vec<_>>()).collect();
        assert_eq!(lines[0][pick_hero_index(&lines[0])].text, "电车");
        assert_eq!(lines[3][pick_hero_index(&lines[3])].text, "morning");
        let out = compute_shot_layout(&mut GlyphAtlas::new(), &lines[..1],
            ShotKind::PosterBlocks, program.paragraphs[0].kind, 960., 540., 112.);
        assert_eq!(out.len(), 3);
        for (p, (x, y)) in out.iter().zip([(-325.92, -155.38), (-72.8, -155.38), (181.8, 68.908)]) {
            assert!((p.x - x).abs() < 0.05 && (p.y - y).abs() < 0.05, "{p:?}");
        }
    }
}
