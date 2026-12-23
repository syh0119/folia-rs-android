// Folia-rust 8ad439f latent.rs, default enhanced tuning (AGPL-3.0)
use super::AudioFrame;
use std::cell::Cell;
pub struct Motion {
    last_ms: Cell<f64>,
    mesh_time: Cell<f32>,
    dither_time: Cell<f32>,
    playing: Cell<f32>,
    power: Cell<f32>,
    bass: Cell<f32>,
    mid: Cell<f32>,
    energy: Cell<f32>,
    onset: Cell<f32>,
    beat_speed: Cell<f32>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            last_ms: Cell::new(0.0),
            mesh_time: Cell::new(0.0),
            dither_time: Cell::new(0.0),
            playing: Cell::new(0.0),
            power: Cell::new(0.0),
            bass: Cell::new(0.0),
            mid: Cell::new(0.0),
            energy: Cell::new(0.0),
            onset: Cell::new(0.0),
            beat_speed: Cell::new(0.0),
        }
    }
}

pub struct Driven {
    pub(crate) mesh_time: f32,
    pub(crate) dither_time: f32,
    pub(crate) power: f32,
    pub(crate) bass: f32,
    pub(crate) mid: f32,
}

impl Motion {
    /// Advances in 16ms frames. A gap is several of those frames, not one jump.
    pub(crate) fn drive(&self, audio: &AudioFrame, paused: bool, now: f64, still: bool) -> Driven {
        let previous = self.last_ms.get();
        let first = previous == 0.0;
        if first {
            self.playing.set(if paused { 0.0 } else { 1.0 });
        }
        let elapsed = if first { 16.0 } else { (now - previous).max(0.0) };
        self.last_ms.set(now);
        if !first && elapsed == 0.0 {
            return self.snapshot();
        }
        let frames = ((elapsed / 16.0).round() as u32).clamp(1, 180);
        let slice = elapsed / f64::from(frames);
        for _ in 0..frames {
            self.step(audio, paused, slice, still);
        }
        self.snapshot()
    }

    fn step(&self, audio: &AudioFrame, paused: bool, dt_ms: f64, still: bool) {
        let dt = ((dt_ms / 1000.0) as f32).clamp(0.0, 0.05);
        let pause_step = 1.0 - (-dt / 0.30).exp();
        let playing = ease(self.playing.get(), if paused { 0.0 } else { 1.0 }, pause_step);
        self.playing.set(playing);
        let level = |value: f32| if paused { 0.0 } else { (value / 255.0).clamp(0.0, 1.0) };
        let lpf = |cur: f32, target: f32, tau_atk: f32, tau_rel: f32| {
            let tau = if target > cur { tau_atk } else { tau_rel };
            ease(cur, target, 1.0 - (-dt / tau).exp())
        };
        let power = lpf(self.power.get(), level(audio.power), 0.12, 0.30);
        let bass = lpf(self.bass.get(), level(audio.bass), 0.14, 0.32);
        let mid = lpf(self.mid.get(), level(audio.mid.max(audio.vocal)), 0.13, 0.30);
        self.power.set(power);
        self.bass.set(bass);
        self.mid.set(mid);
        let broadband = if paused {
            0.0
        } else {
            (bass * 0.22
                + level(audio.low_mid) * 0.18
                + mid * 0.50
                + level(audio.treble) * 0.10)
                .clamp(0.0, 1.0)
                .powf(0.55)
        };
        let prev_e = self.energy.get();
        let energy = lpf(prev_e, broadband, 0.10, 0.25);
        let rise = ((energy - prev_e) * 2.5).clamp(0.0, 1.0);
        let onset = lpf(self.onset.get(), rise, 0.08, 0.28);
        self.energy.set(energy);
        self.onset.set(onset);
        let target = (energy * 0.45 + onset * 0.45).clamp(0.0, 1.0);
        let beat_speed = lpf(self.beat_speed.get(), target, 0.12, 0.30);
        self.beat_speed.set(beat_speed);
        let mesh_speed =
            if still { 0.0 } else { shader_speed(0.3, 1.6, beat_speed, playing) };
        let dither_speed =
            if still { 0.0 } else { shader_speed(0.1, 1.0, beat_speed, playing) };
        self.mesh_time.set(self.mesh_time.get() + dt * mesh_speed);
        self.dither_time.set(self.dither_time.get() + dt * dither_speed);
    }

    pub(super) fn snapshot(&self) -> Driven {
        Driven {
            mesh_time: self.mesh_time.get(),
            dither_time: self.dither_time.get(),
            power: self.power.get(),
            bass: self.bass.get(),
            mid: self.mid.get(),
        }
    }
}

fn ease(current: f32, target: f32, amount: f32) -> f32 {
    current + (target - current) * amount
}

fn shader_speed(base: f32, audio: f32, amount: f32, playing: f32) -> f32 {
    let running = base + (audio - base) * amount;
    let paused = base * 0.12;
    (paused + (running - paused) * playing).clamp(0.0, 2.0)
}

