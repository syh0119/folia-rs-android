//! Tempera (凝彩) — native port of upstream Web `VisualizerTempera.js` & `createTemperaPixiRuntime.js`.
//!
//! 121 procedural architectural/monolithic/organic shot compositions, paragraph/han-word/bridge
//! timeline director, 7 kinetic glyph reveal styles with depth parallax & echoes,
//! GPU 5-tap difference-inversion text contrast, hexagonal block-wipe transitions, outro credits poster,
//! and lens/vignette/grain post-processing. Zero invented beat-shake vibration.

pub mod geom;
pub mod gpu;
pub mod hash;
pub mod palette;
pub mod program;
pub mod scenes;
pub mod scenes_a;
pub mod scenes_b;
pub mod scenes_c;
pub mod typography;

use std::f32::consts::TAU;

use crate::fonts::{FontStyleKind, GlyphAtlas};
use crate::lyrics::LyricSong;
use crate::modes::MotionOptions;
use crate::upstream_glow::{font_style_for, theme_for};

use geom::{Mark2D, dot_grid_marks, rect_poly, triangulate_with_holes};
use gpu::{
    InversionUniforms, PostUniforms, TemperaDrawRanges, TemperaGlyphInstance, TemperaGpu,
    TemperaGpuVertex,
};
use hash::{clamp01, hash_str};
use palette::{TemperaPalette, TemperaTuning, build_palette};
use program::{
    TemperaProgram, TransitionKind, active_paragraph_index, active_shot_index, build_program,
};
use scenes::{BlockNode, TriVertex, build_shot_blocks, eval_block_pose};
use typography::{
    GlyphPlacement, TransitionFrame, build_shot_glyphs, emit_centered_line_glyphs,
    emit_corner_marks, emit_credits_scene, emit_wipe_curtain, eval_camera, eval_camera_breath,
    eval_credits_timing, eval_glyph_pose, eval_transition,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct ShotCacheKey {
    para_idx: usize,
    shot_idx: usize,
    width: u32,
    height: u32,
    scale_bits: u32,
    main_style: FontStyleKind,
    daylight: bool,
    color_mode: palette::ColorMode,
    show_decor: bool,
    settle_bits: u32,
}

struct CachedShotScene {
    key: ShotCacheKey,
    blocks: Vec<BlockNode>,
    glyphs: Vec<GlyphPlacement>,
    reveal_done: f32,
    id_hash: u32,
    bleed_step: f32,
}

pub struct UpstreamTemperaEngine {
    pub tuning: TemperaTuning,
    gpu: TemperaGpu,
    program: TemperaProgram,
    song_rev: u64,
    cached_shot: Option<CachedShotScene>,
    paper_dots: Vec<Mark2D>,
    paper_dots_size: (u32, u32),
    verts: Vec<TemperaGpuVertex>,
    glyphs: Vec<TemperaGlyphInstance>,
    cover_colors: Vec<[f32; 4]>,
}

const PARALLAX_DIRS: [(f32, f32); 4] = [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)];

impl UpstreamTemperaEngine {
    pub fn new(device: &wgpu::Device, swap_format: wgpu::TextureFormat) -> Self {
        Self {
            tuning: TemperaTuning::default(),
            gpu: TemperaGpu::new(device, swap_format),
            program: TemperaProgram::default(),
            song_rev: 0,
            cached_shot: None,
            paper_dots: Vec::new(),
            paper_dots_size: (0, 0),
            verts: Vec::with_capacity(4096),
            glyphs: Vec::with_capacity(1024),
            cover_colors: Vec::new(),
        }
    }

    pub fn set_cover_palette(&mut self, colors: Vec<[f32; 4]>) {
        self.cover_colors = colors;
        self.cached_shot = None;
    }

    pub fn sync_song(&mut self, song: &LyricSong) {
        if self.song_rev == song.revision && !self.program.paragraphs.is_empty() {
            return;
        }
        self.song_rev = song.revision;
        let seed = song
            .source
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| song.lines.first().map(|l| l.full_text.as_str()))
            .unwrap_or("tempera");
        self.program = build_program(song, seed, self.tuning.whole_line_lyrics);
        self.cached_shot = None;
    }

    fn effective_tuning(&self, options: MotionOptions) -> TemperaTuning {
        let mut t = self.tuning;
        if options.decor <= 0.01 {
            t.show_decor = false;
            t.show_corner_marks = false;
        }
        if options.motion <= 0.01 {
            t.camera_intensity = 0.0;
            t.glyph_motion = 0.0;
        } else {
            t.camera_intensity *= options.motion;
            t.glyph_motion *= options.motion;
        }
        t
    }

    fn intensity_mul(options: MotionOptions) -> f32 {
        match options.intensity {
            0 => 0.65,
            2 => 1.35,
            _ => 1.0,
        }
    }

    fn ensure_shot_cache(
        &mut self,
        p_idx: usize,
        s_idx: usize,
        width: u32,
        height: u32,
        options: MotionOptions,
        palette: &TemperaPalette,
        atlas: &mut GlyphAtlas,
        main_style: FontStyleKind,
    ) {
        let eff = self.effective_tuning(options);
        // Blocks bake the palette into vertices. Glyph placement also depends
        // on the selected face, even when the viewport and scale are unchanged.
        let key = ShotCacheKey {
            para_idx: p_idx,
            shot_idx: s_idx,
            width,
            height,
            scale_bits: options.font_scale.to_bits(),
            main_style,
            daylight: options.daylight,
            color_mode: eff.color_mode,
            show_decor: eff.show_decor,
            settle_bits: eff.glyph_settle_stretch.to_bits(),
        };
        if self.cached_shot.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let Some(para) = self.program.paragraphs.get(p_idx) else {
            return;
        };
        let Some(shot) = para.shots.get(s_idx) else {
            return;
        };
        let w = width.max(320) as f32;
        let h = height.max(240) as f32;
        let seed = hash_str(&self.program.seed).wrapping_add((p_idx as u32) * 197 + (s_idx as u32) * 97);
        let blocks = build_shot_blocks(shot, w, h, seed, eff.show_decor, palette);
        let (glyphs, reveal_done) = build_shot_glyphs(
            shot,
            para,
            w,
            h,
            options.font_scale,
            eff.glyph_settle_stretch,
            seed,
            palette.tone4,
            atlas,
            main_style,
        );
        self.cached_shot = Some(CachedShotScene {
            key,
            blocks,
            glyphs,
            reveal_done,
            id_hash: hash_str(&shot.id),
            bleed_step: w.max(h) * 0.09,
        });
    }

    fn compute_para_transition(&self, p_idx: usize, time: f32, enabled: bool) -> TransitionFrame {
        if !enabled {
            return TransitionFrame::default();
        }
        let Some(para) = self.program.paragraphs.get(p_idx) else {
            return TransitionFrame::default();
        };
        if p_idx > 0
            && let Some(prev_tr) = self.program.paragraphs[p_idx - 1].transition_out
        {
            let p_dur = (prev_tr.end_time - prev_tr.start_time).clamp(0.35, 1.0);
            if prev_tr.kind == TransitionKind::BlockWipe
                && time >= para.start_time
                && time <= para.start_time + p_dur
            {
                let angle = para.shots.first().map_or(0.0, |s| s.flow_angle);
                return eval_transition(TransitionKind::BlockWipe, false, (time - para.start_time) / p_dur, angle);
            }
            if prev_tr.kind != TransitionKind::BlockWipe
                && time >= prev_tr.start_time
                && time <= prev_tr.end_time
            {
                let angle = para.shots.first().map_or(0.0, |s| s.flow_angle);
                return eval_transition(
                    prev_tr.kind,
                    false,
                    (time - prev_tr.start_time) / (prev_tr.end_time - prev_tr.start_time).max(0.001),
                    angle,
                );
            }
        }
        if let Some(tr) = para.transition_out
            && time >= tr.start_time
        {
            let angle = para.shots.last().map_or(0.0, |s| s.flow_angle);
            return eval_transition(
                tr.kind,
                true,
                (time - tr.start_time) / (tr.end_time - tr.start_time).max(0.001),
                angle,
            );
        }
        TransitionFrame::default()
    }

    /// Build CPU vertex & glyph arrays for one frame (without requiring a Vulkan queue yet; also usable in host unit tests).
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_frame(
        &mut self,
        song: &LyricSong,
        width: u32,
        height: u32,
        time: f32,
        options: MotionOptions,
        atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
    ) -> TemperaDrawRanges {
        self.sync_song(song);
        self.verts.clear();
        self.glyphs.clear();

        let eff = self.effective_tuning(options);
        let theme = theme_for(options.daylight);
        let palette = build_palette(&theme, &eff, &self.cover_colors);
        let main_style = font_style_for(options, true);
        let sub_style = font_style_for(options, false);

        let w = width.max(64) as f32;
        let h = height.max(64) as f32;

        let p_idx = active_paragraph_index(&self.program, time);
        let s_idx = self
            .program
            .paragraphs
            .get(p_idx)
            .map_or(0, |p| active_shot_index(p, time));

        if !self.program.paragraphs.is_empty() {
            self.ensure_shot_cache(p_idx, s_idx, width, height, options, &palette, atlas, main_style);
        }

        if self.paper_dots_size != (width, height) {
            let step = (w * h / 6000.0).sqrt().max(26.0);
            self.paper_dots = dot_grid_marks(w, h, step, 1.6);
            self.paper_dots_size = (width, height);
        }

        // Paper base tint + micro dot texture (`y`, `Ce` in `jn`)
        if eff.show_blocks {
            for pt in triangulate_with_holes(&rect_poly(0.0, 0.0, w, h), &[]) {
                self.verts.push(TemperaGpuVertex {
                    pos: pt,
                    color: [palette.paper[0], palette.paper[1], palette.paper[2], 0.35],
                });
            }
            for d in &self.paper_dots {
                let hs = d.size * 0.5;
                let r = rect_poly(d.x - hs, d.y - hs, d.size, d.size);
                for pt in [r[0], r[1], r[2], r[0], r[2], r[3]] {
                    self.verts.push(TemperaGpuVertex {
                        pos: pt,
                        color: [palette.tone4[0], palette.tone4[1], palette.tone4[2], 0.05],
                    });
                }
            }
        }

        let last_end = self
            .program
            .paragraphs
            .last()
            .map_or(f32::INFINITY, |p| p.end_time);
        let credits = eval_credits_timing(time, last_end);
        let is_last_para = !self.program.paragraphs.is_empty() && p_idx + 1 == self.program.paragraphs.len();
        let para_alpha_mul = if is_last_para && (last_end.is_finite()) {
            credits.lyric_alpha
        } else {
            1.0
        };

        let tr = self.compute_para_transition(p_idx, time, eff.enable_transitions);
        let int_mul = Self::intensity_mul(options);
        let cam_mul = eff.camera_intensity * int_mul;
        let glyph_mul = eff.glyph_motion * int_mul;

        let mut cam_shift_x = 0.0_f32;
        let mut cam_shift_y = 0.0_f32;
        let mut shot_cam_scale = 1.0_f32;
        let mut shot_cam_rot = 0.0_f32;
        let mut shot_alpha = 1.0_f32;
        let mut watermark_spec = None;
        let mut frag_specs = Vec::new();
        let mut cached_glyphs: Vec<GlyphPlacement> = Vec::new();
        let mut dof_back_dx = 0.0_f32;
        let mut dof_back_dy = 0.0_f32;

        if let (Some(para), Some(cached)) = (self.program.paragraphs.get(p_idx), self.cached_shot.as_ref())
            && let Some(shot) = para.shots.get(s_idx)
        {
            let dur = (shot.end_time - shot.start_time).max(0.001);
            let prog = (time - shot.start_time) / dur;
            let mut cam = eval_camera(shot, time);
            let breath_mix = clamp01((time - cached.reveal_done) / 1.2);
            if breath_mix > 0.0 {
                let phase = ((cached.id_hash % 1024) as f32 / 1024.0) * TAU;
                let br = eval_camera_breath(time, phase);
                cam.x += br.x * breath_mix;
                cam.y += br.y * breath_mix;
                cam.scale += br.scale * breath_mix;
                cam.rotation += br.rotation * breath_mix;
            }
            let exit_dur = (dur * 0.3).clamp(0.4, 1.1);
            let exit_p = hash::ease_in_out_h(clamp01((time - shot.end_time) / exit_dur));
            let enter_p = ease_out_m_val((time - shot.start_time) / (exit_dur * 0.8));
            let drift_along = exit_p * w.max(h) * 0.55 - (1.0 - enter_p) * w.max(h) * 0.32;
            let (px_dir, py_dir) = PARALLAX_DIRS[((cached.id_hash >> 5) as usize) % 4];
            let depth_pan = ((1.0 - ease_out_m_val((time - shot.start_time) / 0.9)) * 0.2
                + (0.5 - clamp01(prog)) * 0.18)
                * h
                * cam_mul
                * eff.depth_pan;

            cam_shift_x = cam.x * w * cam_mul + shot.flow_angle.cos() * drift_along - px_dir * depth_pan;
            cam_shift_y = cam.y * h * cam_mul + shot.flow_angle.sin() * drift_along - py_dir * depth_pan;
            shot_cam_scale = (1.0 + (cam.scale - 1.0) * cam_mul) * (1.0 - exit_p * 0.08);
            shot_cam_rot = cam.rotation * cam_mul;
            shot_alpha = (1.0 - exit_p) * tr.alpha * para_alpha_mul;

            dof_back_dx = cam_shift_x * (-0.45 * eff.depth_of_field);
            dof_back_dy = cam_shift_y * (-0.45 * eff.depth_of_field);

            if eff.show_blocks && shot_alpha > 0.002 {
                let scx = w * 0.5 + tr.x * w;
                let scy = h * 0.5 + tr.y * h;
                let (pt_sn, pt_cs) = tr.rotation.sin_cos();
                let (sc_sn, sc_cs) = shot_cam_rot.sin_cos();

                for node in &cached.blocks {
                    let (n_alpha, lx, ly, sx, sy, lrot) = eval_block_pose(
                        &node.anim,
                        time,
                        shot.start_time,
                        shot.end_time,
                        shot.lyric_end_time,
                        shot.flow_angle,
                        cached.bleed_step,
                    );
                    if n_alpha <= 0.002 {
                        continue;
                    }
                    let (lsn, lcs) = lrot.sin_cos();
                    let final_a = n_alpha * shot_alpha;

                    for tv in &node.tris {
                        // Local scale -> local rotate -> local translate
                        let x0 = lx + (tv.x * sx) * lcs - (tv.y * sy) * lsn;
                        let y0 = ly + (tv.x * sx) * lsn + (tv.y * sy) * lcs;
                        // Optional group transform
                        let (gx, gy) = if let Some((grot, gpx, gpy)) = node.group {
                            let (gsn, gcs) = grot.sin_cos();
                            (gpx + x0 * gcs - y0 * gsn, gpy + x0 * gsn + y0 * gcs)
                        } else {
                            (x0, y0)
                        };
                        // Shot container transform around (w/2, h/2)
                        let dx = (gx - w * 0.5) * shot_cam_scale;
                        let dy = (gy - h * 0.5) * shot_cam_scale;
                        let sx_pos = (w * 0.5 + cam_shift_x) + (dx * sc_cs - dy * sc_sn);
                        let sy_pos = (h * 0.5 + cam_shift_y) + (dx * sc_sn + dy * sc_cs);
                        // Paragraph transition transform
                        let pdx = (sx_pos - w * 0.5) * tr.scale;
                        let pdy = (sy_pos - h * 0.5) * tr.scale;
                        let fx = scx + pdx * pt_cs - pdy * pt_sn;
                        let fy = scy + pdx * pt_sn + pdy * pt_cs;

                        self.verts.push(TemperaGpuVertex {
                            pos: [fx, fy],
                            color: [tv.color[0], tv.color[1], tv.color[2], tv.color[3] * final_a],
                        });
                    }
                }
            }

            if eff.show_decor {
                watermark_spec = shot.decor.watermark.clone();
                frag_specs = shot.decor.fragments.clone();
            }
            cached_glyphs = cached.glyphs.clone();
        }

        let back_tri_end = self.verts.len() as u32;

        // Pass 1 glyphs: Watermark (`te` in back layer) + Fragments + Drop shadows (`shadow`)
        let map_pt = |gx: f32, gy: f32| -> (f32, f32) {
            let dx = (gx - w * 0.5) * shot_cam_scale;
            let dy = (gy - h * 0.5) * shot_cam_scale;
            let (sc_sn, sc_cs) = shot_cam_rot.sin_cos();
            let sx = w * 0.5 + cam_shift_x + dx * sc_cs - dy * sc_sn;
            let sy = h * 0.5 + cam_shift_y + dx * sc_sn + dy * sc_cs;
            let pdx = (sx - w * 0.5) * tr.scale;
            let pdy = (sy - h * 0.5) * tr.scale;
            let (pt_sn, pt_cs) = tr.rotation.sin_cos();
            (w * 0.5 + tr.x * w + pdx * pt_cs - pdy * pt_sn, h * 0.5 + tr.y * h + pdx * pt_sn + pdy * pt_cs)
        };

        if let Some(wm) = watermark_spec
            && shot_alpha > 0.005
        {
            let font_sz = (wm.scale * 44.0 * options.font_scale).max(48.0);
            let mut emits = Vec::new();
            emit_centered_line_glyphs(
                &wm.text,
                wm.x * w + dof_back_dx,
                wm.y * h + dof_back_dy,
                font_sz,
                main_style,
                atlas,
                [palette.tone4[0], palette.tone4[1], palette.tone4[2], 0.16 * shot_alpha],
                &mut emits,
            );
            for mut em in emits {
                let (cx, cy) = map_pt(em.center[0], em.center[1]);
                em.center = [cx, cy];
                em.half_size[0] *= shot_cam_scale * tr.scale;
                em.half_size[1] *= shot_cam_scale * tr.scale;
                self.glyphs.push(TemperaGlyphInstance {
                    center: em.center,
                    half_size: em.half_size,
                    uv_rect: em.uv_rect,
                    color: em.color,
                    rot_pad: [wm.rotation + shot_cam_rot + tr.rotation, 0.0, 0.0, 0.0],
                });
            }
        }

        for fr in frag_specs {
            if shot_alpha <= 0.005 {
                break;
            }
            let fpx = (fr.scale * 42.0 * options.font_scale).max(12.0);
            let ag = atlas.get_or_rasterize(&fr.ch, fpx.clamp(8.0, 260.0), main_style);
            if ag.width <= 0.5 || ag.height <= 0.5 {
                continue;
            }
            let u = fpx / ag.bucket_px;
            let (cx, cy) = map_pt(fr.x * w, fr.y * h);
            self.glyphs.push(TemperaGlyphInstance {
                center: [cx, cy],
                half_size: [ag.width * u * 0.5 * shot_cam_scale * tr.scale, ag.height * u * 0.5 * shot_cam_scale * tr.scale],
                uv_rect: [ag.u0, ag.v0, ag.u1, ag.v1],
                color: [palette.ink[0], palette.ink[1], palette.ink[2], 0.42 * shot_alpha],
                rot_pad: [fr.rotation + shot_cam_rot + tr.rotation, 0.0, 0.0, 0.0],
            });
        }

        let max_glyph_disp = w.min(h) * 0.07;
        struct ActiveGlyphDraw {
            ag: crate::fonts::AtlasGlyph,
            unit: f32,
            center: [f32; 2],
            sx: f32,
            sy: f32,
            rot: f32,
            alpha: f32,
            echo_alpha: f32,
            echo_pos_0: [f32; 2],
            echo_pos_1: [f32; 2],
            kw_color: Option<[f32; 4]>,
            shadow_pos: [f32; 2],
        }
        let mut active_draws = Vec::with_capacity(cached_glyphs.len());

        for g in &cached_glyphs {
            let pose = eval_glyph_pose(g, time, glyph_mul);
            if !pose.visible || pose.alpha <= 0.002 || shot_alpha <= 0.002 {
                continue;
            }
            let depth_factor = (g.depth * 0.9 - 0.4) * eff.glyph_depth;
            let px_off = (cam_shift_x * depth_factor).clamp(-max_glyph_disp, max_glyph_disp);
            let py_off = (cam_shift_y * depth_factor).clamp(-max_glyph_disp, max_glyph_disp);
            let depth_alpha = (1.0 - 0.5 * (1.0 - g.depth) * eff.glyph_depth).max(0.2);

            let eff_px = (g.font_size * shot_cam_scale * tr.scale).clamp(8.0, 300.0);
            let ag = atlas.get_or_rasterize(&g.ch, eff_px, main_style);
            if ag.width <= 0.5 || ag.height <= 0.5 {
                continue;
            }
            let unit = g.font_size / ag.bucket_px;
            let (cx, cy) = map_pt(g.x + pose.x + px_off, g.y + pose.y + py_off);
            let (sx_pos, sy_pos) = map_pt(
                g.x + pose.x + px_off + g.font_size * 0.06,
                g.y + pose.y + py_off + g.font_size * 0.08,
            );
            let (e0x, e0y) = map_pt(g.x + px_off + pose.echo_x, g.y + py_off + pose.echo_y);
            let (e1x, e1y) = map_pt(g.x + px_off + pose.echo_x * 1.85, g.y + py_off + pose.echo_y * 1.85);

            let d_alpha = pose.alpha * depth_alpha * shot_alpha;
            if eff.show_decor {
                self.glyphs.push(TemperaGlyphInstance {
                    center: [sx_pos, sy_pos],
                    half_size: [
                        ag.width * unit * 0.5 * pose.scale_x * shot_cam_scale * tr.scale,
                        ag.height * unit * 0.5 * pose.scale_y * shot_cam_scale * tr.scale,
                    ],
                    uv_rect: [ag.u0, ag.v0, ag.u1, ag.v1],
                    color: [palette.ink[0], palette.ink[1], palette.ink[2], d_alpha * 0.34],
                    rot_pad: [pose.rotation + shot_cam_rot + tr.rotation, 0.0, 0.0, 0.0],
                });
            }

            active_draws.push(ActiveGlyphDraw {
                ag,
                unit,
                center: [cx, cy],
                sx: pose.scale_x * shot_cam_scale * tr.scale,
                sy: pose.scale_y * shot_cam_scale * tr.scale,
                rot: pose.rotation + shot_cam_rot + tr.rotation,
                alpha: d_alpha,
                echo_alpha: pose.echo_alpha * depth_alpha * shot_alpha,
                echo_pos_0: [e0x, e0y],
                echo_pos_1: [e1x, e1y],
                kw_color: g.keyword_color,
                shadow_pos: [sx_pos, sy_pos],
            });
        }

        let back_glyph_end = self.glyphs.len() as u32;

        // Pass 2 glyphs: Main non-keyword glyphs (white coverage, colored + difference-inverted by fs_inversion)
        for d in &active_draws {
            let _ = d.shadow_pos;
            if d.kw_color.is_some() {
                continue;
            }
            self.glyphs.push(TemperaGlyphInstance {
                center: d.center,
                half_size: [d.ag.width * d.unit * 0.5 * d.sx, d.ag.height * d.unit * 0.5 * d.sy],
                uv_rect: [d.ag.u0, d.ag.v0, d.ag.u1, d.ag.v1],
                color: [1.0, 1.0, 1.0, d.alpha],
                rot_pad: [d.rot, 0.0, 0.0, 0.0],
            });
        }
        let main_glyph_end = self.glyphs.len() as u32;

        // Pass 3b glyphs & triangles: Echoes + keyword glyphs + credits + corner marks + block-wipe
        let echo_count = if eff.show_decor { 2 } else { 0 };
        for d in &active_draws {
            if d.echo_alpha > 0.004 && echo_count > 0 {
                let ec = d.kw_color.unwrap_or(palette.tone4);
                let positions = [d.echo_pos_0, d.echo_pos_1];
                for ei in 0..echo_count {
                    self.glyphs.push(TemperaGlyphInstance {
                        center: positions[ei],
                        half_size: [d.ag.width * d.unit * 0.5 * d.sx, d.ag.height * d.unit * 0.5 * d.sy],
                        uv_rect: [d.ag.u0, d.ag.v0, d.ag.u1, d.ag.v1],
                        color: [ec[0], ec[1], ec[2], (d.echo_alpha / (ei as f32 + 1.4)).min(1.0)],
                        rot_pad: [d.rot, 0.0, 0.0, 0.0],
                    });
                }
            }
        }
        for d in &active_draws {
            if let Some(kc) = d.kw_color {
                self.glyphs.push(TemperaGlyphInstance {
                    center: d.center,
                    half_size: [d.ag.width * d.unit * 0.5 * d.sx, d.ag.height * d.unit * 0.5 * d.sy],
                    uv_rect: [d.ag.u0, d.ag.v0, d.ag.u1, d.ag.v1],
                    color: [kc[0], kc[1], kc[2], d.alpha],
                    rot_pad: [d.rot, 0.0, 0.0, 0.0],
                });
            }
        }

        let mut over_tris: Vec<TriVertex> = Vec::new();
        if credits.active && last_end.is_finite() {
            let mut c_glyphs = Vec::new();
            emit_credits_scene(
                song.source.title.as_deref().unwrap_or(""),
                song.source.artist.as_deref().unwrap_or(""),
                w,
                h,
                time - last_end,
                eff.show_decor,
                options.font_scale,
                &palette,
                atlas,
                main_style,
                sub_style,
                &mut over_tris,
                &mut c_glyphs,
                credits,
            );
            for cg in c_glyphs {
                self.glyphs.push(TemperaGlyphInstance {
                    center: cg.center,
                    half_size: cg.half_size,
                    uv_rect: cg.uv_rect,
                    color: cg.color,
                    rot_pad: [cg.rot, 0.0, 0.0, 0.0],
                });
            }
        }

        if eff.show_corner_marks {
            emit_corner_marks(w, h, palette.ink, &mut over_tris);
        }
        if tr.wipe > 0.001 && tr.wipe < 1.999 {
            emit_wipe_curtain(tr.wipe, tr.wipe_angle, w, h, palette.tone3, &mut over_tris);
        }
        for tv in over_tris {
            self.verts.push(TemperaGpuVertex {
                pos: [tv.x, tv.y],
                color: tv.color,
            });
        }
        let over_tri_end = self.verts.len() as u32;
        let over_glyph_end = self.glyphs.len() as u32;

        let tgrad = palette.text_gradient;
        let (ta, tb, tc, td, t_amt) = match tgrad {
            Some(g) => (g[0], g[1], g[2], g[3], 1.0_f32),
            None => (palette.ink, palette.ink, palette.ink, palette.ink, 0.0),
        };

        let pp_on = eff.post_process_enabled;
        TemperaDrawRanges {
            clear_paper: [
                f64::from(palette.paper[0]),
                f64::from(palette.paper[1]),
                f64::from(palette.paper[2]),
                1.0,
            ],
            back_tris: 0..back_tri_end,
            over_tris: back_tri_end..over_tri_end,
            back_glyphs: 0..back_glyph_end,
            main_glyphs: back_glyph_end..main_glyph_end,
            over_glyphs: main_glyph_end..over_glyph_end,
            inversion: InversionUniforms {
                resolution: [w, h],
                ink_lum: palette.ink_lum,
                paper_lum: palette.paper_lum,
                ink_color: palette.ink,
                paper_color: palette.paper,
                tint_a: ta,
                tint_b: tb,
                tint_c: tc,
                tint_d: td,
                tint_amount: t_amt,
                inversion_enabled: if eff.text_inversion { 1.0 } else { 0.0 },
                bias: 0.0,
                _pad: 0.0,
            },
            post: PostUniforms {
                resolution: [w, h],
                time,
                blur_amount: tr.blur,
                distortion: if pp_on { eff.post_process_lens_distortion } else { 0.0 },
                rgb_shift: if pp_on { eff.post_process_rgb_shift } else { 0.0 },
                contrast: if pp_on { eff.post_process_contrast * 0.5 } else { 0.0 },
                vignette: if pp_on { eff.post_process_vignette } else { 0.0 },
                grain: if pp_on { eff.post_process_grain * 0.35 } else { 0.0 },
                scene_alpha: 1.0,
                has_custom_bg: if has_custom_bg { 1.0 } else { 0.0 },
                _pad: 0.0,
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_prepared(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        atlas_tex: &wgpu::Texture,
        width: u32,
        height: u32,
        ranges: &TemperaDrawRanges,
        has_custom_bg: bool,
    ) {
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.gpu.render(
            device,
            queue,
            encoder,
            swap_view,
            &atlas_view,
            width,
            height,
            &self.verts,
            &self.glyphs,
            ranges,
            has_custom_bg,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        atlas: &mut GlyphAtlas,
        atlas_tex: &wgpu::Texture,
        width: u32,
        height: u32,
        song: &LyricSong,
        time: f32,
        options: MotionOptions,
        has_custom_bg: bool,
    ) {
        let ranges = self.prepare_frame(song, width, height, time, options, atlas, has_custom_bg);
        self.draw_prepared(
            device,
            queue,
            encoder,
            swap_view,
            atlas_tex,
            width,
            height,
            &ranges,
            has_custom_bg,
        );
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        self.gpu.rebuild_swap_pipeline(device, swap_format);
    }

    pub fn program(&self) -> &TemperaProgram {
        &self.program
    }

    pub fn vertex_count(&self) -> usize {
        self.verts.len()
    }

    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }
}

#[inline]
fn ease_out_m_val(t: f32) -> f32 {
    hash::ease_out_m(clamp01(t))
}
