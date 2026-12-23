use folia_core::AudioFrame;

/// Exponential attack/release low-pass envelope + monotonic `dt` phase integrator.
/// Eliminates frame-to-frame FFT spikes before any visual parameter reads audio energy.
#[derive(Clone, Debug)]
pub struct AudioEnvelope {
    pub power: f32,
    pub bass: f32,
    pub low_mid: f32,
    pub mid: f32,
    pub vocal: f32,
    pub treble: f32,
    pub phase: f32,
}

impl Default for AudioEnvelope {
    fn default() -> Self {
        Self {
            power: 0.0,
            bass: 0.0,
            low_mid: 0.0,
            mid: 0.0,
            vocal: 0.0,
            treble: 0.0,
            phase: 0.0,
        }
    }
}

impl AudioEnvelope {
    const ATTACK_TAU: f32 = 0.085;
    const RELEASE_TAU: f32 = 0.28;

    #[inline]
    fn smooth(current: f32, target: f32, dt: f32) -> f32 {
        let tau = if target > current {
            Self::ATTACK_TAU
        } else {
            Self::RELEASE_TAU
        };
        let alpha = 1.0 - (-dt / tau).exp();
        current + (target - current) * alpha
    }

    #[inline]
    fn norm(v: f32) -> f32 {
        if v.is_finite() && v > 0.0 {
            (v / 255.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advance the low-pass filter by clamped `dt` seconds and return a smoothed `AudioFrame`.
    pub fn step(&mut self, raw: &AudioFrame, dt: f32, paused: bool) -> AudioFrame {
        let dt = dt.clamp(0.0, 0.05);
        let (t_power, t_bass, t_low_mid, t_mid, t_vocal, t_treble) = if paused || !raw.has_spectrum {
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        } else {
            (
                Self::norm(raw.power),
                Self::norm(raw.bass),
                Self::norm(raw.low_mid),
                Self::norm(raw.mid),
                Self::norm(raw.vocal),
                Self::norm(raw.treble),
            )
        };

        self.power = Self::smooth(self.power, t_power, dt);
        self.bass = Self::smooth(self.bass, t_bass, dt);
        self.low_mid = Self::smooth(self.low_mid, t_low_mid, dt);
        self.mid = Self::smooth(self.mid, t_mid, dt);
        self.vocal = Self::smooth(self.vocal, t_vocal, dt);
        self.treble = Self::smooth(self.treble, t_treble, dt);

        // Monotonic phase integration: speed is always >= 0 so phase never steps backwards.
        let speed = if paused { 0.08 } else { 0.35 + self.power * 0.65 };
        self.phase += dt * speed;

        AudioFrame {
            power: self.power * 255.0,
            bass: self.bass * 255.0,
            low_mid: self.low_mid * 255.0,
            mid: self.mid * 255.0,
            vocal: self.vocal * 255.0,
            treble: self.treble * 255.0,
            spectrum: raw.spectrum,
            has_spectrum: raw.has_spectrum && !paused,
        }
    }
}

/// Strictly monotonic playback clock with gentle exponential PLL convergence.
/// Prevents Media3/ExoPlayer 100-250ms position jitter from snapping lyrics backwards ("闪回").
#[derive(Clone, Debug)]
pub struct PlaybackClock {
    pub song_time: f32,
    pub clock_error: f32,
}

impl PlaybackClock {
    const HARD_SEEK_THRESHOLD_SEC: f32 = 0.45;
    const DEADBAND_SEC: f32 = 0.025;
    const PLL_TAU_SEC: f32 = 0.25;

    pub fn new(initial_sec: f32) -> Self {
        Self {
            song_time: initial_sec.max(0.0),
            clock_error: 0.0,
        }
    }

    pub fn hard_set(&mut self, sec: f32) {
        self.song_time = sec.max(0.0);
        self.clock_error = 0.0;
    }

    /// Sync against host player position. Returns `true` if a genuine seek/pause hard-snapped.
    pub fn sync(&mut self, position_sec: f32, duration: f32, is_playing: bool) -> bool {
        let clamped = position_sec.clamp(0.0, duration.max(0.5));
        let err = clamped - self.song_time;
        if !is_playing || err.abs() >= Self::HARD_SEEK_THRESHOLD_SEC {
            self.song_time = clamped;
            self.clock_error = 0.0;
            true
        } else if err.abs() <= Self::DEADBAND_SEC {
            self.clock_error = 0.0;
            false
        } else {
            self.clock_error = err;
            false
        }
    }

    /// Advance by clamped `dt` seconds. While playing, `song_time` is strictly
    /// non-decreasing (never steps backwards even when `clock_error < 0`).
    pub fn advance(
        &mut self,
        dt: f32,
        duration: f32,
        paused: bool,
    ) -> f32 {
        let dt = dt.clamp(0.0, 0.05);
        if paused {
            return self.song_time;
        }
        let raw_corr = if self.clock_error.abs() > Self::DEADBAND_SEC {
            self.clock_error * (1.0 - (-dt / Self::PLL_TAU_SEC).exp())
        } else {
            0.0
        };
        // Bound correction rate so clock only gently slows down or speeds up, never reverses.
        let corr = raw_corr.clamp(-dt * 0.20, dt * 0.30);
        self.clock_error -= corr;
        let step = (dt + corr).max(0.0);
        let next = self.song_time + step;
        self.song_time = next.min(duration.max(0.5));
        self.song_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backgrounds_upstream::motion::Motion as BgMotion;
    use crate::fonts::GlyphAtlas;
    use crate::classic::build_classic_frame;
    use crate::lyrics::build_song_from_lrc;
    use crate::modes::MotionOptions;
    use crate::sonnet_upstream::motion::{ShotKind, camera_breath, shot_camera_motion};

    #[test]
    fn audio_envelope_low_pass_and_monotonic_phase_under_hostile_spikes() {
        let mut env = AudioEnvelope::default();
        let dt = 1.0 / 60.0;
        let mut prev_power = 0.0f32;
        let mut prev_bass = 0.0f32;
        let mut prev_phase = 0.0f32;

        for frame in 0..120 {
            let v = if frame % 2 == 0 { 255.0 } else { 0.0 };
            let raw = AudioFrame {
                power: v,
                bass: v,
                low_mid: v,
                mid: v,
                vocal: v,
                treble: v,
                has_spectrum: true,
                ..AudioFrame::SILENT
            };
            let out = env.step(&raw, dt, false);
            assert!(out.power.is_finite() && out.bass.is_finite());
            let d_power = (env.power - prev_power).abs();
            let d_bass = (env.bass - prev_bass).abs();
            assert!(
                d_power <= 0.19,
                "frame {frame}: power jumped by {d_power:.4} under 0/255 spike"
            );
            assert!(
                d_bass <= 0.19,
                "frame {frame}: bass jumped by {d_bass:.4} under 0/255 spike"
            );
            assert!(
                env.phase >= prev_phase,
                "frame {frame}: phase reversed ({} < {})",
                env.phase,
                prev_phase
            );
            prev_power = env.power;
            prev_bass = env.bass;
            prev_phase = env.phase;
        }
    }

    #[test]
    fn playback_clock_never_snaps_backwards_under_sync_jitter() {
        let mut clock = PlaybackClock::new(2.0);
        let dur = 180.0;
        let dt = 1.0 / 60.0;
        let mut prev_t = clock.song_time;

        for frame in 0..120 {
            // Simulate Media3 reporting position every 15 frames (250ms) with +/-90ms jitter.
            if frame % 15 == 0 {
                let jitter = if (frame / 15) % 2 == 0 { -0.09 } else { 0.09 };
                let host_pos = 2.0 + frame as f32 * dt + jitter;
                let snapped = clock.sync(host_pos, dur, true);
                assert!(!snapped, "frame {frame}: routine 90ms jitter must not hard-snap");
            }
            let t = clock.advance(dt, dur, false);
            assert!(
                t >= prev_t - 1e-6,
                "frame {frame}: clock snapped backwards ({t:.4} < {prev_t:.4})"
            );
            assert!(
                t - prev_t <= dt * 1.35 + 1e-4,
                "frame {frame}: clock jumped too fast ({:.4}s)",
                t - prev_t
            );
            prev_t = t;
        }
    }

    #[test]
    fn player_clock_stops_at_track_end_until_the_player_seeks() {
        let mut clock = PlaybackClock::new(3.99);
        for _ in 0..90 {
            assert_eq!(clock.advance(0.02, 4., false), 4.);
        }
        assert!(clock.sync(0.0, 4., false));
        assert_eq!(clock.advance(0.02, 4., true), 0.);
    }

    #[test]
    fn background_motion_is_monotonic_and_smooth_under_spikes() {
        let motion = BgMotion::default();
        let mut prev_mesh = 0.0f32;
        let mut prev_dither = 0.0f32;
        let mut prev_bass = 0.0f32;

        for frame in 0..120 {
            let v = if frame % 2 == 0 { 255.0 } else { 0.0 };
            let raw = AudioFrame {
                power: v,
                bass: v,
                low_mid: v,
                mid: v,
                vocal: v,
                treble: v,
                has_spectrum: true,
                ..AudioFrame::SILENT
            };
            let now_ms = (frame as f64 + 1.0) * (1000.0 / 60.0);
            let driven = motion.drive(&raw, false, now_ms, false);
            assert!(driven.mesh_time >= prev_mesh, "frame {frame}: mesh_time reversed");
            assert!(driven.dither_time >= prev_dither, "frame {frame}: dither_time reversed");
            let d_bass = (driven.bass - prev_bass).abs();
            assert!(
                d_bass <= 0.14,
                "frame {frame}: background bass jumped by {d_bass:.4}"
            );
            prev_mesh = driven.mesh_time;
            prev_dither = driven.dither_time;
            prev_bass = driven.bass;
        }
    }

    #[test]
    fn classic_style_90_frames_glyph_center_and_scale_stability() {
        let song = build_song_from_lrc(
            r#"{"lines":[{"t":0,"d":5000,"x":"风","w":[{"t":0,"d":5000,"x":"风"}]}]}"#,
            5000,
        ).unwrap();
        let mut atlas = GlyphAtlas::new();
        let mut env = AudioEnvelope::default();
        let mut quads = Vec::with_capacity(512);
        let opts = MotionOptions::default();
        let dt = 1.0 / 60.0;

        // Step 90 frames across the settled portion of line 0 (t = 1.60s .. 3.10s)
        // under hostile alternating 0/255 audio spikes.
        let mut prev_centroid: Option<(f32, f32)> = None;
        let mut prev_avg_size: Option<f32> = None;
        let mut prev_bloom: Option<f32> = None;
        let mut prev_count: usize = 0;

        for frame in 0..90 {
            let t = 1.60 + frame as f32 * dt;
            let v = if frame % 2 == 0 { 255.0 } else { 0.0 };
            let raw = AudioFrame {
                power: v,
                bass: v,
                low_mid: v,
                mid: v,
                vocal: v,
                treble: v,
                has_spectrum: true,
                ..AudioFrame::SILENT
            };
            let _ = env.step(&raw, dt, false);
            quads.clear();
            let out = build_classic_frame(
                &song,
                t,
                env.power,
                opts,
                1920.0,
                1080.0,
                &mut atlas,
                &mut quads,
            );
            if let Some(pb) = prev_bloom {
                let db = (out.bloom_strength - pb).abs();
                assert!(db <= 0.045, "frame {frame}: bloom_strength jittered by {db:.4}");
            }
            prev_bloom = Some(out.bloom_strength);

            assert!(!quads.is_empty(), "missing glyphs at frame {frame}");
            {
                let n = quads.len() as f32;
                let cx = quads.iter().map(|q| q.center[0]).sum::<f32>() / n;
                let cy = quads.iter().map(|q| q.center[1]).sum::<f32>() / n;
                let avg_sz = quads.iter().map(|q| q.half_size[0] + q.half_size[1]).sum::<f32>() / n;

                // When the visible glyph set is unchanged (no word entering/exiting),
                // centroid & scale must vary smoothly with zero jitter.
                if quads.len() == prev_count {
                    if let (Some((px, py)), Some(ps)) = (prev_centroid, prev_avg_size) {
                        let dist = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
                        let scale_ratio = (avg_sz / ps.max(1.0) - 1.0).abs();
                        assert!(
                            dist <= 18.0,
                            "frame {frame} (t={t:.2}s): centroid jumped by {dist:.2}px"
                        );
                        assert!(
                            scale_ratio <= 0.08,
                            "frame {frame} (t={t:.2}s): scale jumped by {scale_ratio:.4}"
                        );
                    }
                }
                prev_centroid = Some((cx, cy));
                prev_avg_size = Some(avg_sz);
                prev_count = quads.len();
            }
        }
    }

    #[test]
    fn sonnet_camera_120_frames_zero_jitter_and_smooth_trajectory() {
        let dt = 1.0 / 60.0;
        let w = 1280.0f32;
        let h = 720.0f32;
        for &kind in &ShotKind::ALL {
            let mut prev_pos: Option<(f32, f32)> = None;
            let mut prev_scale: Option<f32> = None;
            for frame in 0..120 {
                let p = frame as f32 / 119.0;
                let t = frame as f32 * dt;
                let cam = shot_camera_motion(kind, p);
                let br = camera_breath(t, 1.23);
                let ox = w * 0.5 + (cam.x + br.x) * w * 0.85;
                let oy = h * 0.48 + (cam.y + br.y) * h * 0.85;
                let sc = 1.0 + (cam.scale + br.scale - 1.0) * 0.85;
                if let (Some((px, py)), Some(ps)) = (prev_pos, prev_scale) {
                    let dist = ((ox - px).powi(2) + (oy - py).powi(2)).sqrt();
                    let dsc = (sc - ps).abs();
                    assert!(
                        dist <= 14.0,
                        "kind={kind:?} frame={frame}: camera center jumped {dist:.2}px"
                    );
                    let max_dsc = if frame < 6 { 0.06 } else { 0.01 };
                    assert!(
                        dsc <= max_dsc,
                        "kind={kind:?} frame={frame}: camera scale jumped {dsc:.4} (limit {max_dsc})"
                    );
                }
                prev_pos = Some((ox, oy));
                prev_scale = Some(sc);
            }
        }
    }
}
