//! Exercise the real PCM tap, FFT and visual envelope together at both display rates.
use crate::hanabi_upstream::beat_detector::BeatDetector;

#[test]
fn pcm_pulses_survive_the_real_fft_and_render_envelope() {
    use crate::{
        analyser::{push_samples, Analyser},
        stability::AudioEnvelope,
    };
    use std::f32::consts::TAU;
    for hz in [30, 60] {
        let dt = 1.0 / hz as f32;
        let n_samples = 44_100 / hz;
        let (mut tx, mut fft) = Analyser::pair();
        let mut envelope = AudioEnvelope::default();
        let mut detector = BeatDetector::default();
        let mut times = Vec::new();
        for n in 0..4 * hz {
            let pcm = (0..n_samples)
                .map(|j| {
                    let t = (n * n_samples + j) as f32 / 44_100.0;
                    let kick = if t < 2.0 {
                        0.14 * (-10.0 * (t % 0.5)).exp()
                    } else {
                        0.0
                    };
                    kick * (TAU * 75.0 * t).sin() + 0.25 * (TAU * 445.0 * t).sin()
                })
                .collect::<Vec<_>>();
            push_samples(&mut tx, &pcm);
            let raw = fft.frame(true, n as f64 * 1000.0 / hz as f64);
            let frame = envelope.step(raw, dt, false);
            if detector.step(frame.bass, frame.power, dt).is_some() {
                times.push((n + 1) as f32 * dt);
            }
        }
        assert_eq!(times.len(), 4, "{hz} Hz: {times:?}");
        for (i, t) in times.iter().enumerate() {
            assert!((0.0..0.10).contains(&(t - 0.5 * i as f32)));
        }
    }
}
