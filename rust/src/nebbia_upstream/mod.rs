mod analysis;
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
#[cfg(all(test, not(target_os = "android")))]
mod reference_capture;
mod snow;
mod strokes;
mod tuning;

use crate::lumiere_upstream::compat::Size;
use crate::lumiere_upstream::core::{Lyrics, SmartBeat, Theme};
use crate::lyrics::LyricSong;
use tuning::Values;
#[cfg(any(target_os = "android", test))]
pub(crate) use analysis::NebbiaAnalysis;

/// All per-frame host inputs are borrowed, including any track-scoped analysis.
pub(crate) struct NebbiaState<'a> {
    pub theme: &'a Theme,
    pub daylight: bool,
    /// True only after the host has drawn its shared background into the target.
    pub shared_background: bool,
    pub paused: bool,
    pub smart: SmartBeat<'a>,
}

impl<'a> NebbiaState<'a> {
    #[cfg(test)]
    pub(crate) fn unanalysed(theme: &'a Theme, heard: f64) -> Self {
        Self { theme, daylight: false, shared_background: false, paused: false,
               smart: SmartBeat { heard, rain_strength: 1.0, ..Default::default() } }
    }
}

struct Weather {
    floor: f32,
    peak: f32,
    energy: f32,
}

impl Default for Weather {
    fn default() -> Self { Self { floor: 0.0, peak: 1.0, energy: 0.0 } }
}

impl Weather {
    /// Heartbeat presents and paused seek redraws must not integrate wall time or PCM.
    fn advance(&mut self, raw: f32, dt: f32, paused: bool) -> f32 {
        if paused || !dt.is_finite() || dt <= 0.0 { return 0.0; }
        let step = dt.min(0.1);
        (self.energy, self.floor, self.peak) = vocal_energy(self.floor, self.peak, raw.clamp(0.0, 255.0), step);
        step
    }
}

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
    weather: Weather,
    lyrics: Lyrics,
    lyrics_key: u64,
    tuning: Values,
}

impl UpstreamNebbiaEngine {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: gpu::Renderer::new(device, queue, format),
            paint: place::Paint::default(),
            voice: beats::VocalRain::default(),
            motion: beats::Motion::default(),
            weather: Weather::default(),
            lyrics: Lyrics::default(),
            lyrics_key: 0,
            tuning: Values::default(),
        }
    }

    fn sync_song(&mut self, song: &LyricSong) {
        let key = song.revision;
        if key == self.lyrics_key {
            return;
        }
        self.lyrics_key = key;
        self.weather = Weather::default();
        self.motion = Default::default();
        self.voice = Default::default();

        self.lyrics.clone_from(&song.source);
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
        song: &LyricSong,
        t: f32,
        dt: f32,
        vocal: f32,
        font_scale: f32,
        state: NebbiaState<'_>,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        self.sync_song(song);

        let elapsed = self.weather.advance(vocal, dt, state.paused);

        let scale_factor = (width.min(height) as f32 / 540.0).clamp(1.0, 2.4);
        let logical_w = (width as f32 / scale_factor).max(1.0);
        let logical_h = (height as f32 / scale_factor).max(1.0);
        let size = Size::new(logical_w, logical_h);

        let pass = gpu::frame_in(
            gpu::FrameIn {
                render_scale: 1.0,
                static_mode: false,
                paused: state.paused,
                lyrics: &self.lyrics,
                time: f64::from(t),
                size,
                theme: state.theme,
                font_scale,
                tuning: &self.tuning,
                energy: self.weather.energy,
                elapsed,
                see_through: state.shared_background,
                daylight: state.daylight,
                smart: state.smart,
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

#[cfg(test)]
mod weather_tests {
    use super::*;
    #[test]
    fn paused_presents_freeze_weather_and_resume_uses_one_frame() {
        let mut weather = Weather::default();
        assert_eq!(weather.advance(160.0, 1.0 / 120.0, false), 1.0 / 120.0);
        let held = (weather.energy, weather.floor, weather.peak);
        for _ in 0..60 { assert_eq!(weather.advance(0., 0.5, true), 0.0); }
        assert_eq!((weather.energy, weather.floor, weather.peak), held);
        assert_eq!(weather.advance(24.0, 1.0 / 60.0, false), 1.0 / 60.0);
        assert_ne!(weather.energy, held.0);
        assert_eq!(weather.advance(24.0, 3.0, false), 0.1);
    }
}
