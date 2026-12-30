//! Metaphor (隐喻) 1:1 upstream port (`VisualizerMetaphor.js` + `createMetaphorRuntime.js`).

mod camera;
pub mod diagrams;
pub mod gpu;
pub mod hash;
pub mod palette;
pub mod program;
pub mod typography;

use std::collections::HashMap;
use std::f32::consts::PI;

use folia_core::{AnimationIntensity, AudioFrame, Theme};
use glam::{Mat4, Vec3};

use crate::fonts::GlyphAtlas;
use crate::lyrics::LyricSong;
use crate::metaphor_upstream::diagrams::{
    build_ambient_blobs, build_collisions, build_cue_diagrams, build_page_decor, pack_frame_shapes,
    join_shapes, AnimatedShape, CollisionEvent, ShapeInstance, SingingOrbiterTarget, COLLISION_APPROACH_SEC,
};
use crate::metaphor_upstream::gpu::{
    DevelopUniform, GlyphUniform, MetaphorCueGpu, MetaphorGpu, ShapeFrameUniform,
};
use crate::metaphor_upstream::hash::SeedRng;
use crate::metaphor_upstream::palette::{
    resolve_token_tints, MetaphorPalette, MetaphorTuning,
};
use crate::metaphor_upstream::program::{
    active_cue_index, active_shot, compile_program, cue_loop_time, cue_melt, cue_reveal,
    flood_amount, static_camera, CameraLayoutRef, CameraPose, MetaphorCue,
    MetaphorProgram, ProgramConfig,
};
use crate::metaphor_upstream::typography::{
    build_cue_atlas, build_glyph_mesh_buffers, build_typography_layout, split_diagram_notes,
    tokenize_lyric_line, tokenize_plain_text, GlyphVertex, MetaphorGlyphCache, MetaphorLayout,
    PlacedGlyph,
};
use crate::modes::MotionOptions;
use crate::upstream_glow::{intensity_from_i32, theme_for};

const BASE_WOBBLE: f32 = 0.05; // Yn
const PREBUILD_LEAD_SEC: f32 = 2.5; // Xn
const HALFTONE_DOT_PX: f32 = 7.0; // Zn

pub struct CueSceneSet {
    pub layout: MetaphorLayout,
    pub camera_ref: CameraLayoutRef,
    camera_track: camera::CameraTrack,
    pub shapes: Vec<AnimatedShape>,
    pub collisions: Vec<CollisionEvent>,
    pub orbiters: Vec<SingingOrbiterTarget>,
    pub glyphs: Vec<PlacedGlyph>,
    pub glyph_verts: Vec<GlyphVertex>,
    pub glyph_indices: Vec<u32>,
    pub atlas: Option<crate::metaphor_upstream::typography::BuiltAtlas>,
    pub gpu: Option<MetaphorCueGpu>,
}

pub struct MetaphorCpuState {
    song_revision: u64,
    pub seed: String,
    pub title: String,
    pub tuning: MetaphorTuning,
    pub intensity: AnimationIntensity,
    pub theme: Theme,
    pub palette: MetaphorPalette,
    pub program: MetaphorProgram,
    pub glyph_cache: MetaphorGlyphCache,
    pub sets: HashMap<usize, CueSceneSet>,
    pub layout_aspect: f32,
    pub audio_smooth: f32,
    pub audio_raw: bool,
    pub shape_instances: Vec<ShapeInstance>,
}

impl MetaphorCpuState {
    pub fn new(song: &LyricSong, options: MotionOptions, aspect: f32) -> Self {
        let tuning = MetaphorTuning::default();
        let intensity = intensity_from_i32(options.intensity);
        let theme = theme_for(options.daylight);
        let palette = MetaphorPalette::build(&theme, tuning.flip);
        let seed = format!(
            "{}:{}",
            song.source.title.as_deref().unwrap_or("metaphor"),
            song.source.artist.as_deref().unwrap_or("")
        );
        let title = song.source.title.as_deref().unwrap_or("").to_string();
        let program = compile_program(
            &song.source.lines,
            &ProgramConfig {
                seed: &seed,
                title: &title,
                cut_pace: tuning.cut_pace,
                negative: tuning.negative,
                transitions: tuning.transitions,
                intensity,
            },
        );
        Self {
            song_revision: song.revision,
            seed,
            title,
            tuning,
            intensity,
            theme,
            palette,
            program,
            glyph_cache: MetaphorGlyphCache::new(),
            sets: HashMap::new(),
            layout_aspect: aspect.max(0.25),
            audio_smooth: 0.0,
            audio_raw: false,
            shape_instances: Vec::with_capacity(512),
        }
    }

    pub fn update_song_and_options(&mut self, song: &LyricSong, options: MotionOptions, aspect: f32) {
        let new_seed = format!(
            "{}:{}",
            song.source.title.as_deref().unwrap_or("metaphor"),
            song.source.artist.as_deref().unwrap_or("")
        );
        let new_title = song.source.title.as_deref().unwrap_or("").to_string();
        let new_theme = theme_for(options.daylight);
        let new_intensity = intensity_from_i32(options.intensity);
        let new_pal = MetaphorPalette::build(&new_theme, self.tuning.flip);
        let new_aspect = aspect.max(0.25);

        let aspect_changed = (new_aspect / self.layout_aspect).ln().abs() > 0.25;
        let song_changed = self.song_revision != song.revision;
        let prog_changed = song_changed || new_seed != self.seed
            || new_title != self.title
            || new_intensity != self.intensity;
        let pal_changed = new_pal != self.palette;

        self.song_revision = song.revision;
        self.seed = new_seed;
        self.title = new_title;
        self.intensity = new_intensity;
        self.theme = new_theme;
        self.palette = new_pal;
        if aspect_changed {
            self.layout_aspect = new_aspect;
        }
        if prog_changed {
            self.program = compile_program(
                &song.source.lines,
                &ProgramConfig {
                    seed: &self.seed,
                    title: &self.title,
                    cut_pace: self.tuning.cut_pace,
                    negative: self.tuning.negative,
                    transitions: self.tuning.transitions,
                    intensity: self.intensity,
                },
            );
            self.sets.clear();
        } else if pal_changed || aspect_changed {
            self.sets.clear();
        }
    }

    fn collision_times(&self, cue: &MetaphorCue, layout: &MetaphorLayout, rng: &mut SeedRng) -> Vec<f32> {
        if cue.line_index.is_some() {
            let mut times: Vec<f32> = layout.words.iter().map(|w| w.t0).collect();
            times.sort_by(|a, b| a.total_cmp(b));
            times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            let r = (rng.next_f32() * times.len().min(3) as f32).floor() as usize;
            return times
                .into_iter()
                .enumerate()
                .filter(|(idx, _)| *idx >= r && (*idx - r) % 3 == 0)
                .map(|(_, t)| t)
                .take(3)
                .collect();
        }
        let mut out = Vec::new();
        let end = if cue.loop_dur > 0.0 {
            cue.start + cue.loop_dur
        } else {
            cue.end
        };
        let mut t = cue.start + COLLISION_APPROACH_SEC;
        while t < end - 6.5 && out.len() < 12 {
            out.push(t);
            t += 5.0 + rng.next_f32() * 4.0;
        }
        out
    }

    pub fn ensure_set(
        &mut self,
        cue_idx: usize,
        song: &LyricSong,
        glyph_atlas: &mut GlyphAtlas,
    ) -> &mut CueSceneSet {
        if !self.sets.contains_key(&cue_idx) {
            let cue = &self.program.cues[cue_idx];
            let mut rng = SeedRng::from_seed(&format!("metaphor:{}:{cue_idx}", self.seed));
            let line_opt = cue.line_index.and_then(|li| song.source.lines.get(li));
            let tokens = if let (Some(line), Some(index)) = (line_opt, cue.line_index) {
                tokenize_lyric_line(line, song.source_timing.get(index))
            } else if !cue.text.is_empty() {
                tokenize_plain_text(&cue.text, cue.start - 10.0)
            } else {
                Vec::new()
            };

            let has_visible = tokens.iter().any(|t| !t.space);
            let layout = if has_visible {
                let raw_toks: Vec<(String, bool)> =
                    tokens.iter().map(|t| (t.text.clone(), t.space)).collect();
                let tints = if line_opt.is_some() {
                    resolve_token_tints(&raw_toks, &self.theme, self.tuning.keyword_colors)
                } else {
                    vec![None; raw_toks.len()]
                };
                build_typography_layout(
                    &tokens,
                    cue.composition,
                    &mut self.glyph_cache,
                    glyph_atlas,
                    &mut rng,
                    &tints,
                )
            } else {
                MetaphorLayout {
                    composition: crate::metaphor_upstream::program::Composition::Block,
                    glyphs: Vec::new(),
                    words: Vec::new(),
                    camera_glyphs: Vec::new(),
                    bounds: Default::default(),
                }
            };

            let interlude = cue.line_index.is_none();
            let blobs = build_ambient_blobs(layout.bounds, &mut rng, self.tuning.blobs, interlude);
            let col_times = self.collision_times(cue, &layout, &mut rng);
            let collisions =
                build_collisions(layout.bounds, &mut rng, &col_times, self.tuning.blobs, interlude);
            let page = build_page_decor(
                layout.bounds,
                &mut rng,
                self.tuning.blobs,
                interlude,
                cue.line_index.map_or(0, |i| i + 1),
                cue.sing_start,
            );
            let diag = build_cue_diagrams(
                layout.bounds,
                &mut rng,
                self.tuning.blobs,
                interlude,
                self.layout_aspect,
            );

            let shapes = join_shapes([page.0, blobs, diag.0]);

            let mut all_notes = page.1;
            all_notes.extend(diag.1);
            let split_notes = split_diagram_notes(
                &all_notes,
                &mut self.glyph_cache,
                glyph_atlas,
                cue.start,
                &mut rng,
            );

            let mut combined_glyphs = layout.glyphs.clone();
            combined_glyphs.extend(split_notes);

            let (glyph_verts, glyph_indices, built_atlas) = if combined_glyphs.is_empty() {
                (Vec::new(), Vec::new(), None)
            } else {
                let keys: Vec<String> = combined_glyphs.iter().map(|g| g.key.clone()).collect();
                let ba = build_cue_atlas(&mut self.glyph_cache, glyph_atlas, &keys);
                let (v, i) = build_glyph_mesh_buffers(&combined_glyphs, &ba, &self.palette);
                (v, i, Some(ba))
            };

            let orbiters: Vec<SingingOrbiterTarget> = layout
                .glyphs
                .iter()
                .map(|g| SingingOrbiterTarget {
                    x: g.x,
                    y: g.y,
                    size: g.size,
                    t0: g.t0,
                    accent: g.accent,
                    seed: g.seed,
                })
                .collect();

            let camera_ref = CameraLayoutRef {
                bounds: layout.bounds,
                words: layout.words.clone(),
                glyphs: layout.camera_glyphs.clone(),
            };

            self.sets.retain(|&k, _| (k as isize - cue_idx as isize).abs() <= 1);
            self.sets.insert(
                cue_idx,
                CueSceneSet {
                    layout,
                    camera_ref,
                    camera_track: camera::CameraTrack::default(),
                    shapes,
                    collisions,
                    orbiters,
                    glyphs: combined_glyphs,
                    glyph_verts,
                    glyph_indices,
                    atlas: built_atlas,
                    gpu: None,
                },
            );
        }
        self.sets.get_mut(&cue_idx).unwrap()
    }

    pub fn sample_audio(&mut self, audio: &AudioFrame, paused: bool, dt: f32) -> f32 {
        let raw = audio.power;
        if raw > 1.0 {
            self.audio_raw = true;
        }
        let target = if paused || !raw.is_finite() {
            0.0
        } else {
            let v = if self.audio_raw { raw / 255.0 } else { raw };
            v.clamp(0.0, 1.0)
        };
        let step_dt = dt.clamp(0.0, 0.1).max(1e-4);
        let tau = if target > self.audio_smooth { 0.3 } else { 0.9 };
        self.audio_smooth += (target - self.audio_smooth) * (1.0 - (-step_dt / tau).exp());
        self.audio_smooth
    }

    pub fn evaluate_frame(
        &mut self,
        song: &LyricSong,
        t: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        width: u32,
        height: u32,
        glyph_atlas: &mut GlyphAtlas,
        swap_is_srgb: bool,
    ) -> (usize, CameraPose, ShapeFrameUniform, GlyphUniform, DevelopUniform) {
        let aspect = (width.max(1) as f32) / (height.max(1) as f32);
        self.update_song_and_options(song, options, aspect);

        let a = if t.is_finite() { t.max(0.0) } else { 0.0 };
        let cue_idx = active_cue_index(&self.program, a);
        let had_cue = self.sets.contains_key(&cue_idx);
        let _ = self.ensure_set(cue_idx, song, glyph_atlas);
        if !had_cue && cue_idx + 1 < self.program.cues.len() {
            let nxt_start = self.program.cues[cue_idx + 1].start;
            if nxt_start - a < PREBUILD_LEAD_SEC && !self.sets.contains_key(&(cue_idx + 1)) {
                let _ = self.ensure_set(cue_idx + 1, song, glyph_atlas);
            }
        }

        let cue = &self.program.cues[cue_idx];
        let local_t = cue_loop_time(cue, a);
        let shot = active_shot(cue, local_t);
        let flood = flood_amount(&self.program, cue_idx, a);
        let reveal = cue_reveal(cue, a);
        let melt = cue_melt(cue, a);
        let cue_start = cue.start;

        let static_mode = options.motion <= 0.01;
        let show_text = true;
        let cam = {
            let set = self.sets.get_mut(&cue_idx).unwrap();
            if static_mode {
                static_camera(&set.camera_ref, aspect)
            } else {
                set.camera_track.pose(&shot, &set.camera_ref, local_t, aspect, self.tuning.camera_motion)
            }
        };

        let y_time = if static_mode { cue_start } else { a };
        let b = if static_mode {
            0.0
        } else {
            self.sample_audio(audio, paused, dt)
        };

        let set = self.sets.get(&cue_idx).unwrap();
        pack_frame_shapes(
            &set.shapes,
            y_time,
            b,
            self.tuning.flow,
            if static_mode {
                f32::INFINITY
            } else {
                a - cue_start
            },
            static_mode,
            show_text,
            &set.orbiters,
            &set.collisions,
            local_t,
            &mut self.shape_instances,
        );

        let proj = Mat4::perspective_rh((cam.fov * PI / 180.0).max(0.1), aspect.max(0.2), 0.05, 400.0);
        let view = Mat4::from_rotation_z(-cam.roll) * Mat4::from_translation(Vec3::new(-cam.x, -cam.y, -cam.distance));
        let vp = (proj * view).to_cols_array_2d();

        let t_8hz = (y_time * 8.0).floor() / 8.0;
        let wobble = BASE_WOBBLE * self.tuning.flow;
        let shape_u = ShapeFrameUniform {
            view_proj: vp,
            accent_wobble: [
                self.palette.accent[0],
                self.palette.accent[1],
                self.palette.accent[2],
                wobble,
            ],
            params: [t_8hz, 0.0, 0.0, 0.0],
        };
        let glyph_u = GlyphUniform {
            view_proj: vp,
            timing: [
                a,
                reveal,
                melt,
                if static_mode { 0.0 } else { 1.0 },
            ],
            shake: [t_8hz, wobble, 0.0, 0.0],
        };

        // Desktop/offscreen uses logical pixels. On Android the host supplies only
        // surface dimensions, so estimate density from the short side as in Sonnet.
        let dpr = if cfg!(target_os = "android") {
            (width.min(height) as f32 / 540.0).clamp(1.0, 2.0)
        } else {
            1.0
        };
        let dev_u = DevelopUniform {
            res_dpr_time: [width.max(1) as f32, height.max(1) as f32, dpr, y_time],
            flow_grain_dot_ang: [
                if static_mode {
                    self.tuning.flow * 0.5
                } else {
                    self.tuning.flow * (1.0 + b * 0.6)
                },
                self.tuning.grain,
                HALFTONE_DOT_PX * self.tuning.halftone,
                if static_mode {
                    30.0 * PI / 180.0
                } else {
                    shot.screen_angle
                },
            ],
            fx: [
                if static_mode { 0.0 } else { flood },
                if !static_mode && shot.invert { 1.0 } else { 0.0 },
                if static_mode { 0.37 } else { shot.seed },
                if self.tuning.see_through { 1.0 } else { 0.0 },
            ],
            paper: [
                self.palette.paper[0],
                self.palette.paper[1],
                self.palette.paper[2],
                if swap_is_srgb { 1.0 } else { 0.0 },
            ],
            ink: [self.palette.ink[0], self.palette.ink[1], self.palette.ink[2], 1.0],
            accent: [
                self.palette.accent[0],
                self.palette.accent[1],
                self.palette.accent[2],
                1.0,
            ],
            tone: [self.palette.tone[0], self.palette.tone[1], self.palette.tone[2], 1.0],
        };

        (cue_idx, cam, shape_u, glyph_u, dev_u)
    }
}

pub struct UpstreamMetaphorEngine {
    pub cpu: MetaphorCpuState,
    pub gpu: MetaphorGpu,
}

impl UpstreamMetaphorEngine {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        swap_format: wgpu::TextureFormat,
        song: &LyricSong,
        options: MotionOptions,
        aspect: f32,
    ) -> Self {
        Self {
            cpu: MetaphorCpuState::new(song, options, aspect),
            gpu: MetaphorGpu::new(device, queue, swap_format),
        }
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        self.gpu.rebuild_swap_pipeline(device, swap_format);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        song: &LyricSong,
        t: f32,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        options: MotionOptions,
        glyph_atlas: &mut GlyphAtlas,
        has_custom_bg: bool,
        swap_is_srgb: bool,
    ) {
        let (cue_idx, _cam, shape_u, glyph_u, dev_u) = self.cpu.evaluate_frame(
            song,
            t,
            dt,
            audio,
            paused,
            options,
            width,
            height,
            glyph_atlas,
            swap_is_srgb,
        );
        if let Some(set) = self.cpu.sets.get_mut(&cue_idx) {
            if set.gpu.is_none() {
                if let Some(ref ba) = set.atlas {
                    set.gpu = Some(self.gpu.upload_cue_mesh(
                        device,
                        queue,
                        &set.glyph_verts,
                        &set.glyph_indices,
                        ba,
                    ));
                }
            }
        }
        let cue_gpu = self.cpu.sets.get(&cue_idx).and_then(|s| s.gpu.as_ref());
        let show_text = true;
        self.gpu.render_frame(
            device,
            queue,
            encoder,
            swap_view,
            width,
            height,
            &shape_u,
            &glyph_u,
            &dev_u,
            &self.cpu.shape_instances,
            cue_gpu,
            show_text,
            has_custom_bg,
        );
    }
}
