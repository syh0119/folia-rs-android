#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

pub mod tuning_shim;

mod aquarium;
mod beats;
mod cache;
mod condensation;
mod drops;
mod gpu;
mod ink;
mod layout;
mod palette;
mod particles;
mod place;
mod scene;
mod snow;
mod strokes;
mod tuning;

use std::cell::Cell;

use crate::lumiere_upstream::compat::Size;
use crate::lumiere_upstream::core::{Line, Lyrics, SmartBeat, Theme, Word};
use crate::lyrics::{DemoSong, ParagraphMood};
use tuning_shim::Values;

pub fn vocal_energy(floor: f32, peak: f32, raw: f32, dt: f32) -> (f32, f32, f32) {
    let k = 1.0 - (-dt / 3.0).exp();
    let peak = raw.max(peak + (raw - peak) * k * 0.5);
    let floor = raw.min(floor + (raw - floor) * k * 0.3);
    let span = (peak - floor).max(8.0);
    let value = ((raw - floor) / span).clamp(0.0, 1.0).powf(1.2);
    (value, floor, peak)
}

pub struct UpstreamNebbiaEngine {
    renderer: gpu::Renderer,
    paint: place::Paint,
    voice: beats::VocalRain,
    motion: beats::Motion,
    floor: f32,
    peak: f32,
    elapsed: f32,
    lyrics: Lyrics,
    lyrics_key: u64,
    theme: Theme,
    tuning: Values,
}

impl UpstreamNebbiaEngine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: gpu::Renderer::new(device, queue, format),
            paint: place::Paint::default(),
            voice: beats::VocalRain::default(),
            motion: beats::Motion::default(),
            floor: 0.0,
            peak: 1.0,
            elapsed: 0.0,
            lyrics: Lyrics::default(),
            lyrics_key: 0,
            theme: Theme::MIDNIGHT,
            tuning: Values::default(),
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
        dt: f32,
        audio_power: f32,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        self.sync_song(song);

        let step_dt = dt.clamp(0.0, 0.1);
        self.elapsed += step_dt;
        let raw_vocal = (audio_power * 210.0).clamp(0.0, 255.0);
        let (energy, floor, peak) = vocal_energy(self.floor, self.peak, raw_vocal, step_dt.max(1.0 / 60.0));
        self.floor = floor;
        self.peak = peak;

        let scale_factor = (width.min(height) as f32 / 540.0).clamp(1.0, 2.4);
        let logical_w = (width as f32 / scale_factor).max(1.0);
        let logical_h = (height as f32 / scale_factor).max(1.0);
        let size = Size::new(logical_w, logical_h);

        let pass = gpu::frame_in(
            gpu::FrameIn {
                render_scale: 1.0,
                static_mode: false,
                lyrics: &self.lyrics,
                time: f64::from(t),
                size,
                theme: &self.theme,
                font_scale: 1.0,
                tuning: &self.tuning,
                energy,
                elapsed: self.elapsed,
                publish_blur: false,
                see_through: false,
                daylight: false,
                smart: SmartBeat::default(),
                voice: &mut self.voice,
                motion: &mut self.motion,
            },
            &mut self.paint,
        );
        self.renderer.prepare(device, queue, &pass, [0.0, 0.0, width as f32, height as f32], scale_factor);
        self.renderer.render(encoder, target, [0, 0, width, height]);
    }
}

/// mulberry32, the original `createVisualizerRng`.
#[derive(Clone, Copy)]
pub(crate) struct Rng(pub(crate) u32);

impl Rng {
    pub(crate) fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let state = self.0 as i32;
        let mixed = ((state as u32) ^ ((state as u32) >> 15)) as i32;
        let mut t = mixed.wrapping_mul(1 | state);
        let bits = t as u32;
        t = t.wrapping_add(((bits ^ (bits >> 7)) as i32).wrapping_mul(61 | t)) ^ t;
        f64::from((t as u32) ^ ((t as u32) >> 14)) / 4_294_967_296.0
    }

    pub(crate) fn unit(&mut self) -> f32 {
        self.next() as f32
    }
}

/// Smoothstep of `t` clamped to 0..1.
pub(crate) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
