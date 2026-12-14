// Folia-rust 8ad439f, monet_background.rs (AGPL-3.0)
/// Original sampled drift. Values are translation as fractions of the box and its uniform scale.
pub struct Drift([[f64; 3]; 157]);

impl Default for Drift {
    fn default() -> Self {
        let mut samples = [[0.0; 3]; 157];
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = 76.0 * i as f64 / 156.0;
            for (channel, seed) in [12.9898, 78.233, 39.425].into_iter().enumerate() {
                sample[channel] =
                    (noise(t, 76.0, seed) * 0.68 + noise(t * 2.0, 152.0, seed + 17.31) * 0.32) * 2.0 - 1.0;
            }
        }
        for channel in 0..3 {
            let peak = samples.iter().map(|p| p[channel].abs()).fold(0.0, f64::max);
            for sample in &mut samples {
                sample[channel] /= peak.max(f64::EPSILON);
            }
        }
        Self(samples)
    }
}

impl Drift {
    pub fn at(&self, seconds: f64, strength: f32) -> [f32; 3] {
        let phase = seconds.rem_euclid(240.0) / 240.0 * 156.0;
        let index = phase.floor() as usize;
        let blend = phase.fract();
        let sample: [f64; 3] =
            std::array::from_fn(|i| self.0[index][i] + (self.0[index + 1][i] - self.0[index][i]) * blend);
        let strength = strength.clamp(0.0, 1.0);
        [
            sample[0] as f32 * 0.034 * strength,
            sample[1] as f32 * 0.034 * strength,
            1.01 + 0.068 * strength + 0.035 * strength * (sample[2] as f32 + 1.0) / 2.0,
        ]
    }
}

fn noise(t: f64, points: f64, seed: f64) -> f64 {
    let hash = |cell: f64| {
        let value = (cell.rem_euclid(points) * 127.1 + seed * 311.7).sin() * 43758.5453;
        value - value.floor()
    };
    let f = t.fract();
    hash(t.floor()) + (hash(t.floor() + 1.0) - hash(t.floor())) * f * f * (3.0 - 2.0 * f)
}
