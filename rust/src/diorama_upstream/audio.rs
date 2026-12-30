//! Live FFT response, three independent round-robin ripple pools and the elastic scale.
use super::{
    math::envelope,
    path::{hash, ramp, rand},
};
use folia_core::AudioFrame;
use glam::{Vec3, vec3};
#[derive(Default, Clone, Copy)]
struct Band {
    fast: f64,
    floor: f64,
    peak: f64,
    armed: bool,
    cursor: usize,
}
#[derive(Default, Clone, Copy)]
pub(super) struct Wave {
    origin: Vec3,
    start: f32,
    strength: f32,
    speed: f32,
    width: f32,
    k: f32,
}
impl Wave {
    fn new(band: usize, strength: f64, t: f64, n: usize) -> Self {
        let (power, speed, width, k) = [
            (1.45, 0.9, 0.66, 3.4),
            (0.9, 1.6, 0.36, 5.5),
            (0.5, 2.5, 0.22, 9.),
        ][band];
        let seed = hash(&format!("diorama-ripple:{n}"));
        let up = rand(seed + 4.) * 2. - 1.;
        let r = (1. - up * up).sqrt();
        let (s, c) = (rand(seed + 5.) * std::f64::consts::TAU).sin_cos();
        Self {
            origin: vec3((r * c) as f32, up as f32, (r * s) as f32),
            start: t as f32,
            strength: (power * strength * (0.7 + rand(seed + 1.) * 0.6)) as f32,
            speed: (speed * (0.8 + rand(seed + 3.) * 0.45)) as f32,
            width: (width * (0.78 + rand(seed + 2.) * 0.5)) as f32,
            k,
        }
    }
    pub fn at(&self, p: Vec3, time: f32, limit: f32) -> f32 {
        let age = time - self.start;
        if self.strength <= 0. || !(0.0..=5.).contains(&age) {
            return 0.;
        }
        let r = p.distance(self.origin);
        let d = r - age * self.speed;
        if d.abs() > self.width * 3. {
            return 0.;
        }
        self.strength
            * (-d * d / (self.width * self.width) - age * 1.15 - r * 0.35).exp()
            * (d * self.k.min(limit)).sin()
    }
}
#[derive(Default)]
pub(super) struct Sound {
    time: Option<f64>,
    bands: [Band; 3],
    pub count: usize,
    velocity: f64,
    pub waves: [Wave; 9],
    pub flow: f64,
    pub formation: f32,
    pub pulse: f64,
    pub mid: f32,
    pub treble: f32,
    pub power: f64,
    pub high: f64,
}
impl Sound {
    pub fn step(&mut self, t: f64, a: &AudioFrame, gain: f64) {
        let dt = t - self.time.unwrap_or(t);
        if dt == 0. && self.time.is_some() {
            return;
        }
        let reset = self.time.is_none() || !(0.0..=0.5).contains(&dt);
        if reset {
            *self = Self {
                flow: t * 0.28,
                pulse: 1.,
                ..Self::default()
            }
        }
        self.time = Some(t);
        let norm = |x: f32| f64::from(if x.is_finite() { x.clamp(0., 255.) } else { 0. }) / 255.;
        let power = norm(a.power) * gain;
        let high = norm(a.treble) * gain;
        self.power = if reset {
            power
        } else {
            envelope(self.power, power, 18., 3.5, dt)
        };
        self.high = if reset {
            high
        } else {
            envelope(self.high, high, 14., 3.2, dt)
        };
        let mut hit = [0.; 3];
        let mut sustain = [0.; 3];
        for (i, x) in [
            norm(a.bass),
            norm((a.low_mid + a.mid) * 0.5),
            norm(a.treble),
        ]
        .into_iter()
        .enumerate()
        {
            let b = &mut self.bands[i];
            if reset {
                b.fast = x;
                b.floor = x;
                b.peak = x;
            } else {
                b.fast = envelope(b.fast, x, 22., 7., dt);
                b.floor = envelope(b.floor, x, 2.5, 4., dt);
                b.peak = envelope(b.peak, x, 9., 0.28, dt);
            }
            hit[i] = ((b.fast - b.floor) / (b.peak - b.floor).max(0.12)).clamp(0., 1.);
            sustain[i] = (b.fast / b.peak.max(0.22)).clamp(0., 1.);
        }
        if !reset {
            self.flow += dt * (0.3 + 1.25 * sustain[0]);
        }
        for (i, h) in hit.into_iter().enumerate() {
            let b = &mut self.bands[i];
            if !b.armed && h >= 0.42 {
                b.armed = true;
                self.waves[i * 3 + b.cursor] = Wave::new(i, h, self.flow, self.count);
                self.count += 1;
                b.cursor = (b.cursor + 1) % 3;
            } else if h <= 0.2 {
                b.armed = false;
            }
        }
        self.mid = (sustain[1] * gain) as f32;
        self.treble = sustain[2] as f32;
        let target =
            1. + (0.14 * ramp((hit[0] - 0.1) / 0.8) + 0.05 * ramp((hit[1] - 0.15) / 0.8)) * gain;
        let mut left = dt.clamp(0., 0.1);
        while left > 0. {
            let step = left.min(1. / 240.);
            self.velocity += ((target - self.pulse) * 150. - self.velocity * 15.) * step;
            self.pulse += self.velocity * step;
            left -= step;
        }
        self.pulse = self.pulse.clamp(0.9, 1.44);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn onsets_pause_and_backward_jump() {
        let mut state = Sound::default();
        state.step(1., &AudioFrame::SILENT, 1.);
        let beat = AudioFrame {
            bass: 255.,
            mid: 255.,
            low_mid: 255.,
            treble: 255.,
            ..AudioFrame::SILENT
        };
        state.step(1.05, &beat, 1.);
        assert_eq!(state.count, 3);
        let flow = state.flow;
        state.step(1.05, &AudioFrame::SILENT, 1.);
        assert_eq!(flow, state.flow);
        state.step(0.5, &beat, 1.);
        assert_eq!(state.count, 0);
        assert_eq!(state.flow, 0.14);
    }
}
