//! Leading-edge detector for Hanabi's live-PCM fallback. No tempo clock or synthetic hits.
//! The renderer supplies already-smoothed 0..255 bands; all internal levels are 0..1.

#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub strength: f32,
    pub accented: bool,
}

#[derive(Debug)]
pub(crate) struct BeatDetector {
    trough: f32,
    peak: f32,
    last: f32,
    cooldown: f32,
    armed: bool,
    had_signal: bool,
}

impl Default for BeatDetector {
    fn default() -> Self {
        Self {
            trough: 0.0,
            peak: 0.0,
            last: 0.0,
            cooldown: 0.0,
            armed: true,
            had_signal: false,
        }
    }
}

impl BeatDetector {
    /// A stream discontinuity is not a beat. A held note after resume/seek must
    /// first release before its next attack can trigger a hit.
    pub(super) fn interrupt(&mut self) {
        if self.had_signal {
            self.rebase();
        }
    }

    pub(super) fn rebase(&mut self) {
        self.armed = false;
        self.peak = 0.0;
        self.cooldown = 0.0;
    }

    pub(crate) fn step(&mut self, bass_byte: f32, power_byte: f32, dt: f32) -> Option<Hit> {
        if !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        if !bass_byte.is_finite() || !power_byte.is_finite() {
            self.interrupt();
            return None;
        }
        let bass = (bass_byte / 255.0).clamp(0.0, 1.0);
        let power = (power_byte / 255.0).clamp(0.0, 1.0);
        let speed = (bass - self.last) / dt;
        self.last = bass;
        self.had_signal |= bass > 0.025;
        self.cooldown = (self.cooldown - dt).max(0.0);

        if !self.armed {
            self.peak = self.peak.max(bass);
            // Hysteresis: time alone never re-arms a sustained note.
            if bass < 0.025 || self.peak - bass > 0.035 + 0.10 * self.peak {
                self.armed = true;
                self.trough = bass;
            }
            return None;
        }
        self.trough = self.trough.min(bass);
        let prominence = bass - self.trough;
        if self.cooldown > 0.0 || speed < 0.40 || prominence < 0.045 + 0.10 * self.trough {
            return None;
        }
        self.armed = false;
        self.peak = bass;
        self.cooldown = 0.16; // seconds, independent of render frame rate
        let strength =
            (0.12 + 1.3 * prominence + 0.14 * speed.min(3.0) + 0.30 * bass + 0.23 * power)
                .clamp(0.20, 1.0);
        Some(Hit {
            strength,
            accented: bass > 0.62 && power > 0.55,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_attack_per_pulse_at_multiple_render_rates() {
        for hz in [30, 60, 120] {
            let dt = 1.0 / hz as f32;
            let mut d = BeatDetector::default();
            let mut hits = Vec::new();
            // Irregular times and alternating strengths, not a tempo grid.
            let pulses = [(0.15, 0.9), (0.62, 0.28), (1.41, 0.8), (1.76, 0.26)];
            for n in 0..hz * 3 {
                let t = n as f32 * dt;
                let b = pulses
                    .iter()
                    .map(|&(start, amp)| {
                        let a = t - start;
                        if a < 0.0 {
                            0.0
                        } else if a < 0.065 {
                            amp * a / 0.065
                        } else {
                            amp * (-(a - 0.065) / 0.10).exp()
                        }
                    })
                    .fold(0.0, f32::max);
                if let Some(hit) = d.step(b * 255.0, b * 230.0, dt) {
                    hits.push((t, hit.strength));
                }
            }
            assert_eq!(hits.len(), pulses.len(), "{hz} Hz: {hits:?}");
            for (i, (t, _)) in hits.iter().enumerate() {
                assert!((0.0..0.08).contains(&(t - pulses[i].0)));
            }
            assert!(
                hits[0].1 > hits[1].1 && hits[2].1 > hits[3].1,
                "{hz} Hz: {hits:?}"
            );
        }
    }

    #[test]
    fn silence_hold_dropouts_and_resume_do_not_retrigger() {
        for hz in [30, 60] {
            let dt = 1.0 / hz as f32;
            let mut d = BeatDetector::default();
            for _ in 0..hz {
                assert!(d.step(0.0, 0.0, dt).is_none());
            }
            let strong = d.step(230.0, 190.0, dt).unwrap();
            assert!(strong.accented);
            for _ in 0..hz {
                assert!(d.step(230.0, 190.0, dt).is_none());
            }
            d.interrupt(); // pause, seek or spectrum loss
            assert!(d.step(f32::NAN, 190.0, dt).is_none());
            // The live envelope may ramp back up after rendering pause frames.
            for n in 1..=hz {
                assert!(d
                    .step(20.0 + 210.0 * n as f32 / hz as f32, 190.0, dt)
                    .is_none());
            }
            for _ in 0..hz {
                assert!(d.step(0.0, 0.0, dt).is_none());
            }
            assert!(!d.step(40.0, 35.0, dt).unwrap().accented);
        }
    }
}
