#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

pub mod compat;
pub mod core;
pub mod glyphs;
pub mod lyrics_util;
pub mod tuning;

mod art;
mod audio;
mod beams;
mod bloom;
mod catalog;
mod composite;
mod decor;
mod field;
mod gpu;
mod more;
mod palette;
mod profiles;
mod program;
mod text;
mod transitions;

use crate::lyrics::{DemoSong, ParagraphMood};
use compat::{Scene, Size, Typography};
use core::{AudioFrame, Line, Lyrics, Theme, Word};
use field::View;
use glyphs::Batch;
use tuning::Tuning;

#[derive(Default)]
struct FrameCache {
    decor: decor::Store,
    text: text::Text,
    glyphs: Batch,
}

#[derive(Default)]
struct UnitCache {
    index: Option<usize>,
    program: program::Program,
    frame: FrameCache,
}

pub struct UpstreamLumiereEngine {
    gpu: gpu::NativeLumiereGpu,
    seed: u32,
    program: program::Program,
    frame: FrameCache,
    units: [UnitCache; 2],
    transitions: Vec<transitions::Transition>,
    audio: audio::Sampler,
    lyrics: Lyrics,
    lyrics_key: u64,
    theme: Theme,
}

impl UpstreamLumiereEngine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            gpu: gpu::NativeLumiereGpu::new(device, queue, format),
            seed: 0,
            program: program::Program::default(),
            frame: FrameCache::default(),
            units: std::array::from_fn(|_| UnitCache::default()),
            transitions: Vec::new(),
            audio: audio::Sampler::default(),
            lyrics: Lyrics::default(),
            lyrics_key: 0,
            theme: Theme::MIDNIGHT,
        }
    }

    fn sync_song(&mut self, song: &DemoSong) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        song.duration.to_bits().hash(&mut h);
        song.lines.len().hash(&mut h);
        for l in &song.lines {
            l.full_text.hash(&mut h);
            l.start.to_bits().hash(&mut h);
            l.end.to_bits().hash(&mut h);
        }
        let key = h.finish();
        if key == self.lyrics_key && !self.lyrics.lines.is_empty() {
            return;
        }
        self.lyrics_key = key;

        let mut lines = Vec::with_capacity(song.lines.len());
        let mut word_timed = false;
        for l in &song.lines {
            let mut words = Vec::new();
            for seg in &l.segments {
                if !seg.chars.is_empty() {
                    word_timed = true;
                    for ch in &seg.chars {
                        words.push(Word {
                            text: ch.ch.clone(),
                            start: f64::from(ch.start),
                            end: f64::from(ch.end),
                        });
                    }
                }
            }
            lines.push(Line {
                words,
                start: f64::from(l.start),
                end: f64::from(l.end),
                text: l.full_text.clone(),
                translation: None,
                romanization: None,
                song_part: None,
                block_index: None,
                is_chorus: matches!(l.mood, ParagraphMood::Chorus),
                agent_id: None,
                background_vocals: Vec::new(),
            });
        }
        self.lyrics = Lyrics {
            lines,
            title: song.lines.first().map(|l| l.full_text.clone()),
            artist: None,
            word_timed,
        };
        let seed_str = format!(
            "folia:{}:{}",
            song.lines.len(),
            song.lines.first().map(|l| l.full_text.as_str()).unwrap_or("")
        );
        let lyric_seed = program::song_seed(&self.lyrics);
        self.seed = lyric_seed;
        self.program = program::Program::compile(&self.lyrics, &seed_str, Tuning::DEFAULT.seamless);
        // For live Fluid Cloud single/dual-line mode, disable opening IGNITION delay so lines appear immediately
        if self.lyrics.lines.len() <= 2 {
            for span in &mut self.program.spans {
                span.opening = false;
            }
        }
        self.frame.decor.invalidate();
        self.transitions = transitions::compile(&self.program);
        self.units = std::array::from_fn(|_| UnitCache::default());
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        song: &DemoSong,
        t: f32,
        audio_power: f32,
        audio_bass: f32,
        audio_treble: f32,
        has_custom_bg: bool,
    ) {
        self.sync_song(song);

        // Compute logical viewport size (Android high-DPI phone: use density ~2.4 so hero_px/echo/line-art scale identically to desktop 1080p)
        let scale_factor = (width.min(height) as f32 / 540.0).clamp(1.0, 2.6);
        let logical_w = (width as f32 / scale_factor).max(1.0);
        let logical_h = (height as f32 / scale_factor).max(1.0);
        let size = Size::new(logical_w, logical_h);

        let tuning = Tuning::DEFAULT;
        let audio_frame = AudioFrame {
            power: (audio_power * 220.0).clamp(0.0, 255.0),
            bass: (audio_bass * 235.0).clamp(0.0, 255.0),
            low_mid: (audio_power * 180.0).clamp(0.0, 255.0),
            mid: (audio_power * 170.0).clamp(0.0, 255.0),
            vocal: (audio_power * 190.0).clamp(0.0, 255.0),
            treble: (audio_treble * 230.0).clamp(0.0, 255.0),
            spectrum: [0; 1024],
            has_spectrum: true,
        };
        let heard = self.audio.sample(audio::wall_ms(), &audio_frame);
        let seed_str = format!(
            "folia:{}:{}",
            song.lines.len(),
            song.lines.first().map(|l| l.full_text.as_str()).unwrap_or("")
        );
        let time = f64::from(t);
        let scene = Scene {
            lyrics: &self.lyrics,
            time,
            seed: &seed_str,
            theme: &self.theme,
            audio: audio_frame,
            typography: Typography,
            static_mode: false,
        };

        let frames = transitions::frames(&self.program, &self.transitions, time, true);
        let mut base_rgb = [0.005, 0.005, 0.008];
        let mut built_layers: [Option<gpu::Layer>; 2] = [None, None];

        for (slot_idx, layer_opt) in frames.into_iter().enumerate() {
            let Some(layer) = layer_opt else { continue };
            let (unit_program, frame_cache) = if self.program.seamless {
                (&self.program, &mut self.frame)
            } else {
                let unit = &mut self.units[layer.index % 2];
                if unit.index != Some(layer.index) {
                    *unit = UnitCache {
                        index: Some(layer.index),
                        program: self.program.unit(layer.index),
                        ..UnitCache::default()
                    };
                }
                (&unit.program, &mut unit.frame)
            };

            let mut view = field::prepare(unit_program, time, size, &self.theme, tuning, heard);
            base_rgb = view.base;
            for beam in &mut view.beams {
                beam.intensity *= layer.light;
            }
            view.glare[3] *= layer.light;
            view.enter *= layer.light;
            view.exit = layer.light;

            let pass = build_stage_pass(frame_cache, unit_program, self.seed, &scene, &view, tuning, heard, layer.index % 2);
            let front = gpu::FrontPass {
                bytes: pass.bytes,
                decor: pass.decor,
                particles: frame_cache.decor.front(unit_program, &view, time, tuning),
                slot: layer.index % 2,
            };
            built_layers[slot_idx] = Some(gpu::Layer { pass, front, frame: layer });
        }

        self.gpu.render_layers(
            device,
            queue,
            encoder,
            target,
            width,
            height,
            [logical_w, logical_h],
            scale_factor,
            base_rgb,
            has_custom_bg,
            &built_layers,
        );
    }
}

fn mote_lift(heard: audio::Heard, tuning: Tuning) -> f32 {
    1.0 + 0.5 * heard.treble.min(1.0) * tuning.audio_response
}

fn make_light<'a>(view: &'a View, tuning: Tuning, intensity: f32) -> text::Light<'a> {
    text::Light {
        beams: &view.beams[..view.count as usize],
        light: view.palette.light,
        lit: view.palette.lit,
        unlit: view.palette.unlit,
        unlit_alpha: tuning.unlit_opacity,
        intensity: intensity * view.exit,
        exit: view.exit,
        hide_trails: tuning.hide_trails,
        camera: &view.camera,
        height: view.height,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_stage_pass(
    cache: &mut FrameCache,
    program: &program::Program,
    seed: u32,
    scene: &Scene<'_>,
    view: &View,
    tuning: Tuning,
    heard: audio::Heard,
    slot: usize,
) -> gpu::Pass {
    let FrameCache { decor, text, glyphs } = cache;
    text.sync(program, scene, seed, view, tuning);
    let light = make_light(view, tuning, text.window_intensity(scene.time));
    let echo = {
        let mut sprites = glyphs.lock();
        sprites.clear();
        text.paint_echo(scene.lyrics, scene.time, &light, &mut sprites);
        let echo = sprites.len() as u32;
        text.paint_window(scene.lyrics, scene.time, &light, &mut sprites);
        echo
    };
    decor.ensure(seed, scene.lyrics, program);
    let bursts = decor.active(scene.time);
    let (lines, particles) = decor.rebuild(program, view, scene.time, tuning, &scene.theme.lyrics_icons);
    let mut decor_bytes = decor::uniform(program, scene.time, tuning, mote_lift(heard, tuning), view.exit);
    for (burst_slot, burst) in bursts.iter().enumerate() {
        let Some(burst) = burst else { continue };
        let Some([x, y, font_px]) = text.glyph_anchor(scene.lyrics, burst.line, burst.grapheme, scene.time) else {
            continue;
        };
        let age = scene.time as f32 - burst.time;
        let at = [x, y + font_px * burst.dy, font_px * burst.size];
        let tint = text.keyword(burst.line, burst.grapheme).map_or(burst.tint, |keyword| {
            let l = self::text::keyword_light(view.palette.light, keyword, 0.7);
            std::array::from_fn(|i| burst.tint[i] + (l[i] - burst.tint[i]) * 0.8)
        });
        decor::stamp(&mut decor_bytes, burst_slot, at, age, tint, view.palette.light);
    }
    gpu::Pass {
        bytes: field::pack(view),
        decor: decor_bytes,
        lines,
        particles,
        split: decor.split(),
        bloom: tuning.bloom,
        text_bloom: tuning.text_bloom,
        glyphs: glyphs.clone(),
        echo,
        text_only: tuning.text_only,
        base: view.base,
        graphics_scale: tuning.graphics_scale(),
        slot,
    }
}
