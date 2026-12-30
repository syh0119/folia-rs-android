mod analysis;
mod aquarium;
mod beats;
mod cache;
mod condensation;
mod drops;
mod gpu;
mod ink;
#[cfg(test)]
pub(crate) use ink::stroke_count;
#[cfg(all(test, not(target_os = "android")))]
pub(crate) fn wait_for_ink(lyrics: &Lyrics) {
    ink::warm(lyrics);
    let start = std::time::Instant::now();
    while ink::strokes_epoch() == 0
        || !lyrics.lines.iter().flat_map(|l| l.text.chars())
            .chain(lyrics.title.as_deref().into_iter().flat_map(str::chars))
            .filter(|c| !c.is_whitespace()).all(|c| ink::glyph(c).is_some())
    {
        assert!(start.elapsed().as_secs() < 60, "glyphs not ready");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
pub(crate) use ink::{Ink, start_stroke_load, stroke_ink};
mod layout;
mod palette;
mod particles;
mod place;
#[cfg(all(test, not(target_os = "android")))]
mod reference_capture;
mod scene;
mod snow;
mod strokes;
mod tuning;

use crate::lumiere_upstream::compat::Size;
use crate::lumiere_upstream::core::{Lyrics, SmartBeat, Theme};
use crate::lyrics::LyricSong;
#[cfg(any(target_os = "android", test))]
pub(crate) use analysis::NebbiaAnalysis;
use tuning::Values;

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
        Self {
            theme,
            daylight: false,
            shared_background: false,
            paused: false,
            smart: SmartBeat {
                heard,
                rain_strength: 1.0,
                ..Default::default()
            },
        }
    }
}

/// NebbiaSceneClock advances the view outside the glass, independently of
/// the lyric cursor. Accumulate in f64 until writing the GPU uniform.
#[derive(Clone, Copy, Default)]
struct SceneClock {
    time: f64,
    elapsed: f32,
}

impl SceneClock {
    fn tick(&mut self, dt: f32, paused: bool) {
        let step = if paused || !dt.is_finite() {
            0.0
        } else {
            f64::from(dt).clamp(0.0, 0.1)
        };
        self.time = (self.time + step) % 3600.0;
        self.elapsed = step as f32;
    }

    fn song_changed(&mut self) {
        if self.time > 1000.0 {
            self.time = 0.0;
        }
    }
}

struct Weather {
    floor: f32,
    peak: f32,
    energy: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            floor: 0.0,
            peak: 1.0,
            energy: 0.0,
        }
    }
}

impl Weather {
    /// Heartbeat presents and paused seek redraws must not integrate wall time or PCM.
    fn advance(&mut self, raw: f32, step: f32) {
        if step > 0.0 {
            (self.energy, self.floor, self.peak) =
                vocal_energy(self.floor, self.peak, raw.clamp(0.0, 255.0), step);
        }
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
    clock: SceneClock,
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
            clock: SceneClock::default(),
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
        // The host can replace the lyrics while keeping the same track.
        if self.lyrics.title != song.source.title || self.lyrics.artist != song.source.artist
            || (song.source.title.is_none() && song.source.artist.is_none())
        {
            self.clock.song_changed();
        }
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

        self.clock.tick(dt, state.paused);
        self.weather.advance(vocal, self.clock.elapsed);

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
                lyric_time: f64::from(t),
                clock: self.clock,
                size,
                theme: state.theme,
                font_scale,
                tuning: &self.tuning,
                energy: self.weather.energy,
                see_through: state.shared_background,
                daylight: state.daylight,
                smart: state.smart,
                voice: &mut self.voice,
                motion: &mut self.motion,
            },
            &mut self.paint,
        );
        self.renderer.prepare(
            device,
            queue,
            &pass,
            [0.0, 0.0, width as f32, height as f32],
            scale_factor,
        );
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
        let mut clock = SceneClock::default();
        clock.tick(1.0 / 120.0, false);
        weather.advance(160., clock.elapsed);
        let before = clock.time;
        let held = (weather.energy, weather.floor, weather.peak);
        for _ in 0..60 {
            clock.tick(0.5, true);
            weather.advance(0., clock.elapsed);
            assert_eq!(clock.elapsed, 0.);
            assert_eq!(clock.time, before);
        }
        assert_eq!((weather.energy, weather.floor, weather.peak), held);
        clock.tick(1.0 / 60.0, false);
        weather.advance(24., clock.elapsed);
        assert!((clock.time - before - 1. / 60.).abs() < 1e-8);
        assert_ne!(weather.energy, held.0);
    }

    #[test]
    fn paused_seek_keeps_street_and_aquarium_on_the_scene_clock() {
        let lyrics = Lyrics::default();
        let analysis = NebbiaAnalysis::from_payload(
            r#"{"nebbiaAnalysis":{"beats":[{"time":1.5,"downbeat":true}]}}"#,
        );
        for behind in ["night", "aquarium"] {
            let tuning = Values { behind, ..Default::default() };
            let mut clock = SceneClock::default();
            let mut motion = beats::Motion::default();
            let mut voice = beats::VocalRain::default();
            let mut paint = place::Paint::default();
            let mut draw = |lyric_time, paused| {
                clock.tick(1. / 60., paused);
                gpu::frame_in(
                    gpu::FrameIn {
                        render_scale: 1.,
                        static_mode: false,
                        paused,
                        lyrics: &lyrics,
                        lyric_time,
                        clock,
                        size: Size::new(960., 540.),
                        theme: &Theme::MIDNIGHT,
                        font_scale: 1.,
                        tuning: &tuning,
                        energy: 0.,
                        see_through: false,
                        daylight: false,
                        smart: analysis.at(lyric_time),
                        voice: &mut voice,
                        motion: &mut motion,
                    },
                    &mut paint,
                )
            };
            let first = draw(1.45, false);
            for time in [1.45, 1.55, 85., 0.2, 0.2] {
                let sought = draw(time, true);
                assert_eq!(sought.elapsed, 0.);
                assert_eq!(sought.uniforms.time, first.uniforms.time);
                assert_eq!(sought.uniforms.jelly, first.uniforms.jelly);
                assert_eq!(sought.uniforms.bursts, first.uniforms.bursts);
            }
            let resumed = draw(0.22, false);
            assert_eq!(resumed.elapsed, 1. / 60.);
            assert!((resumed.uniforms.time - first.uniforms.time - 1. / 60.).abs() < 1e-6);
            let playing_seek = draw(125., false);
            assert!((playing_seek.uniforms.time - 3. / 60.).abs() < 1e-6);
        }
    }

    #[test]
    fn scene_clock_bounds_long_frames_and_only_resets_long_sessions_on_song_change() {
        let mut clock = SceneClock::default();
        for dt in [f32::NAN, f32::INFINITY, -1., 0.] {
            clock.tick(dt, false);
            assert_eq!(clock.time, 0.);
        }
        clock.tick(3., false);
        assert_eq!(clock.time, 0.1);
        clock.time = 1000.;
        clock.song_changed();
        assert_eq!(clock.time, 1000.);
        clock.tick(0.01, false);
        clock.song_changed();
        assert_eq!(clock.time, 0.);
        clock.time = 3599.95;
        clock.tick(0.5, false);
        assert!((clock.time - 0.05).abs() < 1e-9);
    }
}
