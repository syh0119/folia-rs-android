// Complete native Rust + wgpu port of official Folia `Sonnet` visualizer
// (`VisualizerSonnet` + `sonnetMotion` + `sonnetDebug` layout/MG/decor + `createSonnetPixiRuntime` + `sonnetPostProcess`).

mod cluster;
mod credits;
pub mod decor;
pub mod gpu;
pub mod layout;
pub mod motion;
pub mod program;

use std::f32::consts::TAU;
use crate::lumiere_upstream::core::{Rgb, Theme};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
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
    font_scale: f32,
    base_font: f32,
    placements: Vec<Placement>,
    glyphs: Vec<PlacedGlyph>,
    seg_focus_ranges: Vec<(f32, f32)>,
    seg_glyph_spans: Vec<(usize, usize)>,
    reveal_done: f32,
    para_seed: u32,
    base_pivot: (f32, f32),
}

fn reveal_end(focus: &[(f32, f32)], shot_end: f32) -> f32 {
    focus.iter().map(|&(_, last)| last).reduce(f32::max).unwrap_or(shot_end)
}

fn animation_scale(options: crate::modes::MotionOptions) -> f32 {
    options.motion * match options.intensity {
        0 => 0.65,
        2 => 1.35,
        _ => 1.,
    }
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
    overlay_start: usize,
    poster: Option<credits::Poster>,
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
            overlay_start: 0,
            poster: None,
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
        self.poster = None;
    }

    fn ensure_shot_cache(&mut self, atlas: &mut GlyphAtlas, p_idx: usize, s_idx: usize, width: u32, height: u32, font_scale: f32) {
        if let Some(c) = &self.cached_shot {
            if c.p_idx == p_idx && c.s_idx == s_idx && c.width == width && c.height == height && c.font_scale == font_scale {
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
        // Official: clamp(24, 112, width / max(7, wordCount * 2.15) * kindMul * lyricsFontScale)
        let base_font = (w / (word_count * 2.15).max(7.0) * kind_mul * font_scale).clamp(24.0, 112.0);
        let placements = layout::compute_shot_layout(atlas, &line_segs, shot.kind, para.kind, w, h, base_font);

        let mut glyphs = Vec::new();
        let mut seg_focus_ranges = Vec::new();
        let mut seg_glyph_spans = Vec::new();
        let mut has_lyrics = false;
        let mut baselines = std::collections::HashMap::new();
        for pl in &placements {
            if let Some(seg) = flat_segs.get(pl.segment_index) {
                let mut gs = layout::expand_placement_glyphs(atlas, seg, pl, base_font, shot.start_time, shot.end_time);
                let weight = pl.role.weight();
                let baseline = *baselines.entry(weight)
                    .or_insert_with(|| cluster::ClusterShape::text_metrics(atlas, weight).0);
                for g in &mut gs { g.shape.set_baseline(baseline); }
                let span_start = glyphs.len();
                // Track decorative segments only in shots without semantic text.
                if !gs.is_empty() && pl.role != Role::Decoration && !has_lyrics {
                    seg_focus_ranges.clear();
                    seg_glyph_spans.clear();
                    has_lyrics = true;
                }
                let is_focus = !gs.is_empty() && (!has_lyrics || pl.role != Role::Decoration);
                let first_t = gs.first().map_or(shot.start_time, |g| g.start_time);
                let last_t = gs.last().map_or(shot.end_time, |g| g.start_time);
                glyphs.append(&mut gs);
                let span_end = glyphs.len();
                if is_focus {
                    seg_focus_ranges.push((first_t, last_t));
                    seg_glyph_spans.push((span_start, span_end));
                }
            }
        }
        let reveal_done = reveal_end(&seg_focus_ranges, shot.end_time);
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
            font_scale,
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
        _audio_power: f32,
        options: crate::modes::MotionOptions,
    ) -> PostUniforms {
        self.elapsed += dt.clamp(0.0, 0.1);
        self.sync_song(song);
        self.instances.clear();
        self.overlay_start = 0;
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

        let theme = Theme::for_options(options);
        let rgb = |c: Rgb| [c.r, c.g, c.b].map(|v| f32::from(v) / 255.);
        let primary = rgb(theme.primary);
        let secondary = rgb(theme.secondary);
        let accent = rgb(theme.accent);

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

        self.ensure_shot_cache(atlas, p_idx, s_idx, lw_u32, lh_u32, options.font_scale);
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

        let cam_h = animation_scale(options);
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
        let draw_duration = ((shot.end_time - shot.start_time) * 0.95)
            .max(cache.reveal_done - shot.start_time)
            .min(shot.end_time - shot.start_time).max(1.);
        let draw_progress = clamp01((t - shot.start_time) / draw_duration);
        decor::emit_mg_geometry(
            &mut self.instances,
            shot.kind,
            para_seed,
            w,
            h,
            draw_progress,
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
                    (cam.x * w * cam_h, cam.y * h * cam_h),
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
            let gx = g.base_x + g.enter_x * inv * cam_h + para_x;
            let gy = g.base_y + g.enter_y * inv * cam_h + para_y;
            let grot = g.final_rotation + g.entry_rotation * inv * cam_h;
            let gscale = base_scale * z_scale;

            let (cx, cy) = shot_xf.apply(gx, gy);
            let world_rot = shot_xf.rot + grot;
            let (sn, cs) = world_rot.sin_cos();
            let glow_color = if g.role.is_hero_like() { primary } else { accent };
            let value = glow_color.into_iter().fold(0_f32, f32::max) * 255.;
            let strength = clamp01((value - 110.) / 50.);
            let glow = 0.8 * strength * strength * (3. - 2. * strength);
            let world_scale = gscale * shot_xf.scale;
            if glow > 0. && g.role != Role::Decoration
                && let Some(mask) = g.shape.glow(atlas, g.font_px)
            {
                let [dx, dy] = mask.center.map(|v| v * world_scale);
                self.instances.push(PrimInstance {
                    center: [cx + dx * cs - dy * sn, cy + dx * sn + dy * cs],
                    half_size: mask.half.map(|v| v * world_scale),
                    uv_rect: mask.uv,
                    color: [glow_color[0], glow_color[1], glow_color[2], glow * alpha],
                    params: [world_rot, 0., 0., 0.],
                });
            }
            g.shape.draw(atlas, g.font_px * gscale * shot_xf.scale, |ag, ratio, dx, dy| {
            let (wx, wy) = (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs);
            let half_w = ag.width * ratio * 0.5;
            let half_h = ag.height * ratio * 0.5;
            let uv = [ag.u0, ag.v0, ag.u1, ag.v1];

            // Pixi draws a transparent fill with a centered 0.006 em outline.
            // The fragment shader samples in atlas texels, before world scaling.
            let radius = (g.font_px * 0.006).clamp(1., 8.) * 0.5
                * (gscale * shot_xf.scale) / ratio.max(0.001);
            if g.role == Role::Decoration {
                self.instances.push(PrimInstance {
                    center: [wx, wy],
                    half_size: [half_w, half_h],
                    uv_rect: uv,
                    color: [accent[0], accent[1], accent[2], alpha * 0.2 * options.decor],
                    params: [world_rot, 5.0, radius, 0.0],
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
                            color: [primary[0], primary[1], primary[2], alpha * g_fade * base_a],
                            params: [world_rot, 5.0, radius, 0.0],
                        });
                    }
                }
            }

            // Main bold glyph
            let col = primary;
            self.instances.push(PrimInstance {
                center: [wx, wy],
                half_size: [half_w, half_h],
                uv_rect: uv,
                color: [col[0], col[1], col[2], alpha],
                params: [world_rot, 0.0, 0.0, 0.],
            });
            });
        }

        self.overlay_start = self.instances.len();
        let title = song.source.title.as_deref().unwrap_or("").trim();
        let artist = song.source.artist.as_deref().unwrap_or("").trim();
        let end = self.program.paragraphs.last().and_then(|p| p.lines.last())
            .map_or(f32::INFINITY, |l| l.render_end_time);
        let outro = credits::frame(t - end, !title.is_empty() || !artist.is_empty());
        if outro.enter > 0. {
            let viewport = self.logical_viewport;
            if !self.poster.as_ref().is_some_and(|p| p.matches(title, artist, viewport, options.font_scale)) {
                self.poster = Some(credits::Poster::new(atlas, title, artist, viewport, options.font_scale));
            }
            if let Some(poster) = &self.poster {
                poster.emit(atlas, &mut self.instances, outro.enter, [primary, secondary, accent]);
            }
        }

        // The original frame only adds a corner ornament here. The common
        // translation pass follows compositing and owns the bottom text.
        decor::emit_outer_frame(&mut self.instances, w, h, primary);

        // Official default: postProcessEnabled = false (distortion=0, dispersion=0, vignette=0, grain=0)
        // Glyph shadows are local. Do not bloom every shape and letter a second time.
        PostUniforms {
            resolution: [phys_w, phys_h],
            time: self.elapsed,
            distortion: 0.0,
            dispersion: 0.0,
            glow_alpha: 0.,
            glitch_amount: trans.glitch,
            glitch_seed: trans.glitch_seed,
            blur_amount: trans.blur.max(outro.blur),
            vignette: 0.0,
            grain: 0.0,
            scene_alpha: trans.alpha * outro.lyric_alpha,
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
            self.overlay_start,
            post,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::MotionOptions;

    #[test]
    fn reveal_ends_at_last_tracked_onset_or_empty_shot_end() {
        assert_eq!(reveal_end(&[(2., 4.), (1., 2.5)], 8.), 4.);
        assert_eq!(reveal_end(&[], 8.), 8.);
    }

    #[test]
    fn intensity_scales_both_motion_and_tracking_without_overriding_zero() {
        for (intensity, expected) in [(0, 0.65), (1, 1.), (2, 1.35)] {
            let options = MotionOptions { intensity, ..Default::default() };
            assert_eq!(animation_scale(options), expected);
            assert_eq!(animation_scale(MotionOptions { motion: 0., ..options }), 0.);
            assert_eq!(animation_scale(MotionOptions { motion: 1.5, ..options }), 1.5 * expected);
        }
    }
}
