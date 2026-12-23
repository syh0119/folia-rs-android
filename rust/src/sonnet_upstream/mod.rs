// Complete native Rust + wgpu port of official Folia `Sonnet` visualizer
// (`VisualizerSonnet` + `sonnetMotion` + `sonnetDebug` layout/MG/decor + `createSonnetPixiRuntime` + `sonnetPostProcess`).

mod cluster;
pub mod decor;
pub mod gpu;
pub mod layout;
pub mod motion;
pub mod program;

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;
use cluster::ClusterShape;
use decor::{PrimInstance, Transform2D};
use gpu::{PostUniforms, SonnetGpu};
use layout::{PlacedGlyph, Placement, Role};
use motion::{
    ShotKind, camera_breath, clamp01, ease_in_out_sonnet, focus_weights, glyph_settle, hash_str,
    reveal_blend, shot_camera_motion, smooth_focus_point,
};
use program::{Program, TransitionKind, active_paragraph_index};

struct CachedShot {
    p_idx: usize,
    s_idx: usize,
    width: u32,
    height: u32,
    base_font: f32,
    placements: Vec<Placement>,
    glyphs: Vec<PlacedGlyph>,
    seg_focus_ranges: Vec<(f32, f32)>,
    seg_glyph_spans: Vec<(usize, usize)>,
    reveal_done: f32,
    para_seed: u32,
    base_pivot: (f32, f32),
}

struct TransitionState {
    alpha: f32,
    blur: f32,
    glitch: f32,
    glitch_seed: f32,
}

impl Default for TransitionState {
    fn default() -> Self {
        Self { alpha: 1.0, blur: 0.0, glitch: 0.0, glitch_seed: 0.0 }
    }
}

fn eval_transition(kind: TransitionKind, is_exit: bool, p: f32, seed: u32) -> TransitionState {
    let i = clamp01(p);
    let a = ease_in_out_sonnet(i);
    let o = if is_exit { a } else { 1.0 - a };
    match kind {
        TransitionKind::FastBlur => TransitionState {
            alpha: if is_exit { 1.0 - o } else { 1.0 - o * 0.82 },
            blur: o * 14.0,
            glitch: 0.0,
            glitch_seed: 0.0,
        },
        TransitionKind::MonoGlitch => {
            let step = (i * 14.0).floor();
            TransitionState {
                alpha: if is_exit && i > 0.86 { 1.0 - (i - 0.86) / 0.14 } else { 1.0 },
                blur: 0.0,
                glitch: o,
                glitch_seed: (seed as f32) * 1e-4 + step * 0.173,
            }
        }
        TransitionKind::CameraPull => TransitionState {
            alpha: if is_exit { 1.0 - o } else { 1.0 - o * 0.72 },
            blur: 0.0,
            glitch: 0.0,
            glitch_seed: 0.0,
        },
    }
}

pub struct UpstreamSonnetEngine {
    gpu: SonnetGpu,
    program: Program,
    song_key: u64,
    cached_shot: Option<CachedShot>,
    instances: Vec<PrimInstance>,
    elapsed: f32,
    logical_viewport: [f32; 2],
}

impl UpstreamSonnetEngine {
    pub fn new(device: &wgpu::Device, swap_format: wgpu::TextureFormat) -> Self {
        Self {
            gpu: SonnetGpu::new(device, swap_format),
            program: Program::default(),
            song_key: 0,
            cached_shot: None,
            instances: Vec::with_capacity(2048),
            elapsed: 0.0,
            logical_viewport: [1280.0, 720.0],
        }
    }

    fn sync_song(&mut self, song: &LyricSong) {
        let key = song.revision;
        if key == self.song_key && !self.program.paragraphs.is_empty() {
            return;
        }
        self.song_key = key;
        // VisualizerSonnet.tsx defaults to "sonnet" without a caller-supplied
        // geometry seed. The Android library is not given the Web player's song ID.
        self.program = program::compile_song(song);
        self.cached_shot = None;
    }

    fn ensure_shot_cache(&mut self, p_idx: usize, s_idx: usize, width: u32, height: u32) {
        if let Some(c) = &self.cached_shot {
            if c.p_idx == p_idx && c.s_idx == s_idx && c.width == width && c.height == height {
                return;
            }
        }
        let Some(para) = self.program.paragraphs.get(p_idx) else {
            return;
        };
        let Some(shot) = para.shots.get(s_idx) else {
            return;
        };

        let w = width as f32;
        let h = height as f32;
        let line_segs: Vec<Vec<&program::Segment>> = shot
            .line_indices
            .iter()
            .filter_map(|&idx| para.lines.iter().find(|l| l.source_index == idx))
            .map(|l| l.segments.iter().filter(|s| !s.text.trim().is_empty()).collect::<Vec<_>>())
            .filter(|v| !v.is_empty())
            .collect();
        let flat_segs: Vec<&program::Segment> = line_segs.iter().flat_map(|v| v.iter().copied()).collect();
        let word_count = flat_segs.iter().filter(|s| s.is_word_like).count().max(1) as f32;
        let kind_mul = match shot.kind {
            ShotKind::TypeImpact => 1.55,
            ShotKind::QuietTableau => 0.82,
            _ => 1.0,
        };
        // Official: clamp(24, 112, width / max(7, wordCount * 2.15) * kindMul)
        let base_font = (w / (word_count * 2.15).max(7.0) * kind_mul).clamp(24.0, 112.0);
        let placements = layout::compute_shot_layout(&line_segs, shot.kind, para.kind, w, h, base_font);

        let mut glyphs = Vec::new();
        let mut seg_focus_ranges = Vec::new();
        let mut seg_glyph_spans = Vec::new();
        let mut reveal_done = shot.end_time;
        for pl in &placements {
            if let Some(seg) = flat_segs.get(pl.segment_index) {
                let mut gs = layout::expand_placement_glyphs(seg, pl, base_font, shot.start_time, shot.end_time);
                let span_start = glyphs.len();
                let is_focus = pl.role != Role::Decoration && !gs.is_empty();
                let first_t = gs.first().map_or(shot.start_time, |g| g.start_time);
                let last_t = gs.last().map_or(shot.end_time, |g| g.start_time);
                glyphs.append(&mut gs);
                let span_end = glyphs.len();
                if is_focus {
                    seg_focus_ranges.push((first_t, last_t));
                    seg_glyph_spans.push((span_start, span_end));
                    if last_t > reveal_done {
                        reveal_done = last_t;
                    }
                }
            }
        }
        let para_seed = hash_str(&format!("{}:{}", self.program.seed, para.id)).wrapping_add((s_idx as u32) * 97);

        let base_pivot = if shot.kind == ShotKind::PosterBlocks {
            (0.0, 0.0)
        } else if let Some(hero) = placements.iter().find(|p| p.role == Role::Hero) {
            (hero.x, hero.y)
        } else {
            (0.0, 0.0)
        };

        self.cached_shot = Some(CachedShot {
            p_idx,
            s_idx,
            width,
            height,
            base_font,
            placements,
            glyphs,
            seg_focus_ranges,
            seg_glyph_spans,
            reveal_done,
            para_seed,
            base_pivot,
        });
    }

    fn compute_transition(&self, p_idx: usize, s_idx: usize, t: f32) -> TransitionState {
        let Some(para) = self.program.paragraphs.get(p_idx) else {
            return TransitionState::default();
        };
        let seed = hash_str(&format!("{}:{}:transition-frame", self.program.seed, para.id));

        if para.shots.len() >= 2 {
            let cur = &para.shots[s_idx];
            if s_idx > 0 {
                let prev = &para.shots[s_idx - 1];
                let dur = ((cur.start_time - prev.start_time) * 0.18).clamp(0.14, 0.24);
                if t <= cur.start_time + dur {
                    let tk = TransitionKind::ALL[((seed ^ ((s_idx as u32).wrapping_mul(2654435761))) as usize) % 3];
                    return eval_transition(tk, false, (t - cur.start_time) / dur.max(0.001), seed + (s_idx as u32) * 97);
                }
            }
            if let Some(next) = para.shots.get(s_idx + 1) {
                let dur = ((next.start_time - cur.start_time) * 0.18).clamp(0.14, 0.24);
                let exit_start = next.start_time - dur;
                if t >= exit_start {
                    let tk = TransitionKind::ALL[((seed ^ (((s_idx + 1) as u32).wrapping_mul(2654435761))) as usize) % 3];
                    return eval_transition(tk, true, (t - exit_start) / dur.max(0.001), seed + ((s_idx + 1) as u32) * 97);
                }
            }
        }

        if p_idx > 0 {
            if let Some(prev_out) = self.program.paragraphs[p_idx - 1].transition_out {
                let dur = (prev_out.end_time - prev_out.start_time).clamp(0.16, 0.30);
                if t >= para.start_time && t <= para.start_time + dur {
                    return eval_transition(prev_out.kind, false, (t - para.start_time) / dur, seed);
                }
            }
        }

        if let Some(out) = para.transition_out {
            if t >= out.start_time {
                let dur = (out.end_time - out.start_time).max(0.001);
                return eval_transition(out.kind, true, (t - out.start_time) / dur, seed);
            }
        }

        TransitionState::default()
    }

    fn emit_text_line_screen(
        instances: &mut Vec<PrimInstance>,
        atlas: &mut GlyphAtlas,
        text: &str,
        cx: f32,
        cy: f32,
        font_px: f32,
        scale_factor: f32,
        rot: f32,
        letter_spacing: f32,
        style: FontStyleKind,
        color: [f32; 3],
        alpha: f32,
    ) {
        if alpha <= 0.005 || text.trim().is_empty() {
            return;
        }
        use unicode_segmentation::UnicodeSegmentation;
        let mut advances = Vec::new();
        let mut total_w = 0.0f32;
        for ch in text.graphemes(true) {
            let shape = ClusterShape::new(atlas, ch, (font_px * scale_factor).clamp(16.0, 220.0), style);
            let adv = (shape.advance_em() * font_px).max(font_px * 0.28) + letter_spacing;
            advances.push((shape, adv));
            total_w += adv;
        }
        let mut cursor = -total_w * 0.5;
        let (cs, sn) = (rot.cos(), rot.sin());
        for (shape, adv) in advances {
            let lx = cursor + adv * 0.5;
            cursor += adv;
            shape.draw(atlas, font_px, |ag, ratio, dx, dy| instances.push(PrimInstance {
                center: [cx + (lx + dx) * cs - dy * sn, cy + (lx + dx) * sn + dy * cs],
                half_size: [ag.width * ratio * 0.5, ag.height * ratio * 0.5],
                uv_rect: [ag.u0, ag.v0, ag.u1, ag.v1],
                color: [color[0], color[1], color[2], alpha],
                params: [rot, 0.0, 0.0, 0.0],
            }));
        }
    }

    /// Build all Sonnet primitives & rasterize needed glyphs into `atlas` BEFORE atlas GPU upload.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_frame(
        &mut self,
        width: u32,
        height: u32,
        song: &LyricSong,
        atlas: &mut GlyphAtlas,
        t: f32,
        dt: f32,
        audio_power: f32,
        options: crate::modes::MotionOptions,
    ) -> PostUniforms {
        self.elapsed += dt.clamp(0.0, 0.1);
        self.sync_song(song);
        self.instances.clear();
        atlas.begin_classic_frame(); // release a full shared complex-glyph atlas between frames

        // Official CSS logical pixel coordinate space (matching browser host.clientWidth/Height & Nebbia scale_factor)
        let phys_w = width.max(64) as f32;
        let phys_h = height.max(64) as f32;
        let scale_factor = (phys_w.min(phys_h) / 540.0).clamp(1.0, 2.6);
        let w = (phys_w / scale_factor).max(320.0);
        let h = (phys_h / scale_factor).max(240.0);
        let lw_u32 = w.round() as u32;
        let lh_u32 = h.round() as u32;
        self.logical_viewport = [w, h];

        let primary = [0.96f32, 0.94, 0.91];
        let secondary = [0.78f32, 0.80, 0.86];
        let accent = [0.98f32, 0.58, 0.34];

        if self.program.paragraphs.is_empty() {
            decor::emit_outer_frame(&mut self.instances, w, h, primary);
            return PostUniforms {
                resolution: [phys_w, phys_h],
                time: self.elapsed,
                distortion: 0.0,
                dispersion: 0.0,
                glow_alpha: 0.36,
                glitch_amount: 0.0,
                glitch_seed: 0.0,
                blur_amount: 0.0,
                vignette: 0.0,
                grain: 0.0,
                scene_alpha: 1.0,
            };
        }

        let p_idx = active_paragraph_index(&self.program, t);
        let para = &self.program.paragraphs[p_idx];
        let mut s_idx = 0usize;
        for i in (0..para.shots.len()).rev() {
            if t >= para.shots[i].start_time {
                s_idx = i;
                break;
            }
        }

        self.ensure_shot_cache(p_idx, s_idx, lw_u32, lh_u32);
        let trans = self.compute_transition(p_idx, s_idx, t);

        let para = &self.program.paragraphs[p_idx];
        let shot = &para.shots[s_idx];
        let cache = self.cached_shot.as_ref().unwrap();

        // 1. Official camera trajectory + overtime drift + dual-frequency breath + 5-tap Gaussian pivot tracking
        let shot_p = clamp01((t - shot.start_time) / (shot.end_time - shot.start_time).max(0.001));
        let mut cam = shot_camera_motion(shot.kind, shot_p);
        let over = (t - shot.end_time).max(0.0);
        if over > 0.0 {
            let ref_cam = shot_camera_motion(shot.kind, 0.8);
            let drift = (1.0 - (-over * 0.4).exp()) * 2.0;
            cam.x += (cam.x - ref_cam.x) * drift;
            cam.y += (cam.y - ref_cam.y) * drift;
            cam.scale += (cam.scale - ref_cam.scale) * drift;
            cam.rotation += (cam.rotation - ref_cam.rotation) * drift;
        }

        let breath_w = reveal_blend(t, cache.reveal_done, 1.2);
        if breath_w > 0.0 {
            let phase = ((hash_str(&shot.id) % 1024) as f32 / 1024.0) * TAU;
            let br = camera_breath(t, phase);
            cam.x += br.x * breath_w;
            cam.y += br.y * breath_w;
            cam.scale += br.scale * breath_w;
            cam.rotation += br.rotation * breath_w;
        }

        let (piv_x, piv_y) = if !cache.seg_focus_ranges.is_empty() {
            let eval = |sample_t: f32| -> (f32, f32) {
                let weights = focus_weights(&cache.seg_focus_ranges, sample_t, 0.35);
                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                for (idx, &(span_start, span_end)) in cache.seg_glyph_spans.iter().enumerate() {
                    let wt = weights[idx];
                    if wt <= 1e-4 || span_start >= span_end {
                        continue;
                    }
                    let seg_gs = &cache.glyphs[span_start..span_end];
                    let first = &seg_gs[0];
                    let last = &seg_gs[seg_gs.len() - 1];
                    let mid_x = (first.base_x + last.base_x) * 0.5;
                    let mid_y = (first.base_y + last.base_y) * 0.5;
                    let mut gx = first.base_x;
                    let mut gy = first.base_y;
                    if sample_t >= last.start_time {
                        gx = last.base_x;
                        gy = last.base_y;
                    } else if sample_t > first.start_time {
                        for pair in seg_gs.windows(2) {
                            if sample_t >= pair[0].start_time && sample_t <= pair[1].start_time {
                                let frac = (sample_t - pair[0].start_time) / (pair[1].start_time - pair[0].start_time).max(0.001);
                                gx = pair[0].base_x + (pair[1].base_x - pair[0].base_x) * frac;
                                gy = pair[0].base_y + (pair[1].base_y - pair[0].base_y) * frac;
                                break;
                            }
                        }
                    }
                    sx += (mid_x + (gx - mid_x) * 0.5) * wt;
                    sy += (mid_y + (gy - mid_y) * 0.5) * wt;
                }
                (sx, sy)
            };
            smooth_focus_point(t.clamp(shot.start_time, shot.end_time), shot.start_time, shot.end_time, eval, 0.12, 96.0)
        } else {
            cache.base_pivot
        };

        let cam_h = 0.85f32 * options.motion;
        let base_origin_x = w * if shot.kind == ShotKind::PosterBlocks { 0.5 } else { 0.5 + shot.camera.x };
        let base_origin_y = h
            * if shot.kind == ShotKind::PosterBlocks {
                0.5
            } else {
                0.48 + shot.camera.y + if s_idx % 2 == 1 { 0.025 } else { -0.025 }
            };
        let shot_xf = Transform2D {
            origin_x: base_origin_x + cam.x * w * cam_h,
            origin_y: base_origin_y + cam.y * h * cam_h,
            pivot_x: cache.base_pivot.0 + (piv_x - cache.base_pivot.0) * cam_h,
            pivot_y: cache.base_pivot.1 + (piv_y - cache.base_pivot.1) * cam_h,
            scale: shot.camera.zoom * (1.0 + (cam.scale - 1.0) * cam_h),
            rot: (shot.camera.rotation + cam.rotation) * cam_h,
        };

        // 2. MG geometric background (`bgMG` + `ut` + `fixedGeo`) & parallax decor particles (`Pt`)
        let para_seed = cache.para_seed;
        decor::emit_mg_geometry(
            &mut self.instances,
            shot.kind,
            para_seed,
            w,
            h,
            shot_p,
            &shot_xf,
            primary,
            secondary,
            accent,
        );
        decor::emit_decor_particles(
            &mut self.instances,
            shot.kind,
            para_seed,
            w,
            h,
            (t - shot.start_time).max(0.0),
            (cam.x * w * cam_h, cam.y * h * cam_h),
            primary,
            secondary,
            accent,
        );

        // 3. Word-behind geometric shapes (`xt`), all 4 dynamic frame decors (`he`), and bezier light guides (`Et`)
        let is_chorus = para.kind == program::ParagraphKind::Chorus;
        for pl in &cache.placements {
            let fpx = cache.base_font * pl.font_scale;
            let first_t = cache
                .glyphs
                .iter()
                .find(|g| g.segment_index == pl.segment_index && g.role != Role::Decoration)
                .map_or(shot.start_time, |g| g.start_time);
            let seg_dur = (shot.end_time - shot.start_time).max(0.3);
            if t >= first_t {
                decor::emit_word_bg_shape(
                    &mut self.instances,
                    pl,
                    &pl.text,
                    fpx,
                    w,
                    is_chorus,
                    &shot_xf,
                    primary,
                    secondary,
                    accent,
                );
            }
            decor::emit_segment_frame_decor(
                &mut self.instances,
                pl,
                &pl.text,
                fpx,
                t,
                first_t,
                shot.end_time,
                &shot_xf,
                primary,
            );
            decor::emit_segment_guide(
                &mut self.instances,
                pl,
                fpx,
                t,
                first_t,
                seg_dur,
                &shot_xf,
                accent,
                secondary,
            );
        }

        for instance in &mut self.instances {
            instance.color[3] = (instance.color[3] * options.decor).min(1.0);
        }

        // 4. Glyphs (Official bold Sans-Serif typography + accent drop-shadow glow + CA entry + semi-hero ghosts)
        for g in &cache.glyphs {
            if g.ch.trim().is_empty() || t < g.start_time {
                continue;
            }
            let s = glyph_settle(g.start_time, g.settle_time, t);
            let inv = 1.0 - s;
            let alpha = 0.16 + s * 0.84;
            let base_scale = if g.role.is_hero_like() && shot.kind == ShotKind::TypeImpact {
                0.52 + s * 0.48
            } else {
                0.86 + s * 0.14
            };
            let para_x = cam.x * w * cam_h * g.z_depth * 2.5;
            let para_y = cam.y * h * cam_h * g.z_depth * 2.5;
            let z_scale = 1.0 + g.z_depth * 0.45;
            let gx = g.base_x + g.enter_x * inv + para_x;
            let gy = g.base_y + g.enter_y * inv + para_y;
            let grot = g.final_rotation + g.entry_rotation * inv;
            let gscale = base_scale * z_scale;

            // Official Sonnet uses Bold Sans-Serif (`SansBold` for hero/semi-hero/support, `SansRegular` for decor)
            let style = match g.role {
                Role::Decoration => FontStyleKind::SansRegular,
                _ => FontStyleKind::SansBold,
            };
            let target_px = (g.font_px * gscale * shot_xf.scale * scale_factor).clamp(18.0, 220.0);
            let shape = ClusterShape::new(atlas, &g.ch, target_px, style);
            let (cx, cy) = shot_xf.apply(gx, gy);
            let world_rot = shot_xf.rot + grot;
            let (sn, cs) = world_rot.sin_cos();
            shape.draw(atlas, g.font_px * gscale * shot_xf.scale, |ag, ratio, dx, dy| {
            let (wx, wy) = (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs);
            let half_w = ag.width * ratio * 0.5;
            let half_h = ag.height * ratio * 0.5;
            let uv = [ag.u0, ag.v0, ag.u1, ag.v1];

            if g.role == Role::Decoration {
                self.instances.push(PrimInstance {
                    center: [wx, wy],
                    half_size: [half_w, half_h],
                    uv_rect: uv,
                    color: [accent[0], accent[1], accent[2], alpha * 0.14],
                    params: [world_rot, 0.0, 0.0, 0.0],
                });
                return;
            }

            // Cyan/Red chromatic aberration during entry settle (collapses cleanly to 0 as s -> 1)
            if g.ca_offset > 0.1 && inv > 0.05 {
                let n = options.ca * g.ca_offset * (1.0 - ease_in_out_sonnet(s) * 0.8) * shot_xf.scale;
                let ca_a = alpha * inv * if g.role.is_hero_like() { 0.45 } else { 0.25 };
                self.instances.push(PrimInstance {
                    center: [wx - n, wy + n * 0.5],
                    half_size: [half_w, half_h],
                    uv_rect: uv,
                    color: [0.0, 1.0, 1.0, ca_a],
                    params: [world_rot, 0.0, 0.0, 0.0],
                });
                self.instances.push(PrimInstance {
                    center: [wx + n, wy - n * 0.5],
                    half_size: [half_w, half_h],
                    uv_rect: uv,
                    color: [1.0, 0.0, 0.27, ca_a],
                    params: [world_rot, 0.0, 0.0, 0.0],
                });
            }

            // Semi-hero dual directional ghost echoes
            if g.role == Role::SemiHero && g.ghost_dur > 0.01 {
                let ge = clamp01((t - g.start_time) / g.ghost_dur);
                if ge > 0.0 && ge < 1.0 {
                    let g_fade = if ge <= 0.2 { ge / 0.2 } else { (1.0 - (ge - 0.2) / 0.8).powi(2) };
                    let spread = 1.0 - (1.0 - ge).powi(3);
                    for &(mult, base_a) in &[(1.0f32, 0.30f32), (1.7f32, 0.16f32)] {
                        let ox = g.ghost_dir.0 * mult * spread * shot_xf.scale;
                        let oy = g.ghost_dir.1 * mult * spread * shot_xf.scale;
                        self.instances.push(PrimInstance {
                            center: [wx + ox, wy + oy],
                            half_size: [half_w, half_h],
                            uv_rect: uv,
                            color: [accent[0], accent[1], accent[2], g_fade * base_a],
                            params: [world_rot, 0.0, 0.0, 0.0],
                        });
                    }
                }
            }

            // Main bold glyph
            let col = if g.role.is_hero_like() { primary } else { secondary };
            let glow_boost = if g.role == Role::Hero { 0.22 } else { 0.08 };
            self.instances.push(PrimInstance {
                center: [wx, wy],
                half_size: [half_w, half_h],
                uv_rect: uv,
                color: [col[0], col[1], col[2], alpha],
                params: [world_rot, 0.0, 0.0, glow_boost],
            });
            });
        }

        // 5. Screen corner editorial frame (`Xt`) + left vertical `[ THEME ] SONNET BUILT-IN` label
        decor::emit_outer_frame(&mut self.instances, w, h, primary);
        Self::emit_text_line_screen(
            &mut self.instances,
            atlas,
            "[ THEME ] SONNET BUILT-IN",
            16.0,
            h * 0.62,
            12.0,
            scale_factor,
            -FRAC_PI_2,
            3.0,
            FontStyleKind::SansBold,
            primary,
            0.22,
        );

        // 6. Official subtle bottom subtitle preview overlay (active line + next line)
        let active_idx = song
            .lines
            .iter()
            .rposition(|l| t >= l.start)
            .unwrap_or(0);
        let sub_px = (h * 0.032).clamp(13.0, 20.0);
        if let Some(cur_l) = song.lines.get(active_idx) {
            Self::emit_text_line_screen(
                &mut self.instances,
                atlas,
                cur_l.full_text.trim(),
                w * 0.5,
                h * 0.72,
                sub_px,
                scale_factor,
                0.0,
                0.8,
                FontStyleKind::SansRegular,
                primary,
                0.38,
            );
        }
        if let Some(next_l) = song.lines.get(active_idx + 1) {
            Self::emit_text_line_screen(
                &mut self.instances,
                atlas,
                next_l.full_text.trim(),
                w * 0.5,
                h * 0.72 + sub_px * 1.55,
                sub_px * 0.92,
                scale_factor,
                0.0,
                0.6,
                FontStyleKind::SansRegular,
                secondary,
                0.24,
            );
        }

        // Official default: postProcessEnabled = false (distortion=0, dispersion=0, vignette=0, grain=0)
        // Only Screen glowLayer + transition blur/mono-glitch are active by default!
        PostUniforms {
            resolution: [phys_w, phys_h],
            time: self.elapsed,
            distortion: 0.0,
            dispersion: 0.0,
            glow_alpha: (0.36 + audio_power.clamp(0.0, 1.0) * 0.16).min(0.62),
            glitch_amount: trans.glitch,
            glitch_seed: trans.glitch_seed,
            blur_amount: trans.blur,
            vignette: 0.0,
            grain: 0.0,
            scene_alpha: trans.alpha,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_gpu(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        bg_view: &wgpu::TextureView,
        swap_view: &wgpu::TextureView,
        atlas_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        post: PostUniforms,
    ) {
        self.gpu.draw(
            device,
            queue,
            encoder,
            bg_view,
            swap_view,
            atlas_view,
            width,
            height,
            self.logical_viewport,
            &self.instances,
            post,
        );
    }
}
