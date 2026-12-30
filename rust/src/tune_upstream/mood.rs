//! Scene-rate music envelope and gesture state (Folia mood.ts).
use super::{Settings, math::Act, scene::round};
use folia_core::AudioFrame;
use std::collections::HashMap;
use swash::text::Codepoint;
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Arms {
    #[default]
    Down,
    Wave,
    Point,
    Up,
    Mouth,
    Eyes,
    Head,
    Hold,
    Chest,
    Out,
    Low,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Eyes {
    #[default]
    Auto,
    Closed,
    Down,
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pose {
    pub air: i32,
    pub dip: i32,
    pub low: i32,
    pub step: i32,
    pub arms: Arms,
    pub side: i32,
    pub up: bool,
    pub halt: bool,
    pub eyes: Eyes,
    pub gaze: Option<i32>,
    pub mouth: bool,
    pub kick: i32,
    pub flip: bool,
}
impl Act {
    pub fn free(self) -> bool {
        matches!(self, Self::Listen | Self::Look)
    }
}
pub struct Cue {
    start: f64,
    end: f64,
    hook: bool,
}
pub fn cues(lines: &[folia_core::Line]) -> Vec<Cue> {
    let keys: Vec<_> = lines
        .iter()
        .map(|l| {
            l.text
                .to_lowercase()
                .chars()
                .filter(|&c| !super::space(c) && !(21..=33).contains(&(c.category() as u8)))
                .collect::<String>()
        })
        .collect();
    let mut counts = HashMap::new();
    for k in &keys {
        if k.encode_utf16().count() >= 2 {
            *counts.entry(k).or_insert(0) += 1
        }
    }
    let mut cues: Vec<_> = lines
        .iter()
        .zip(&keys)
        .filter(|(l, k)| !k.is_empty() && l.end > l.start)
        .map(|(l, k)| Cue {
            start: l.start,
            end: l.end,
            hook: counts.get(k).is_some_and(|&n| n >= 2),
        })
        .collect();
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    #[default]
    Idle,
    Nod,
    Step,
    Jump,
    Wave,
    Sit,
}
#[derive(Default, Clone, Copy)]
pub struct Motion {
    pub pose: Pose,
    pub beat: f64,
    pub kind: Kind,
}
#[derive(Default)]
pub struct Mood {
    fast: f64,
    mean: f64,
    heard: f64,
    last_bass: f64,
    slow: f64,
    quiet_for: f64,
    quiet: bool,
    loud: f64,
    soft: f64,
    hype: bool,
    index: i32,
    at: f64,
    period: f64,
    down: bool,
    onsets: Vec<f64>,
    last: Option<f64>,
    kind: Kind,
    since: f64,
    low: i32,
    low_since: f64,
    jump_at: f64,
    jump_for: f64,
    hold: f64,
}
fn ease(value: f64, target: f64, dt: f64, tau: f64) -> f64 {
    value + (target - value) * (1. - (-dt / tau).exp())
}
pub struct Hearing<'a> {
    pub now: f64,
    pub dt: f64,
    pub audio: &'a AudioFrame,
    pub calm: bool,
    pub settings: &'a Settings,
}
impl Mood {
    fn restart(&mut self) {
        self.down = false;
        self.index = -1;
        self.at = f64::NEG_INFINITY;
        self.period = 0.5;
        self.onsets.clear();
        self.kind = Kind::Idle;
        self.since = 0.;
        self.hold = 0.;
        self.jump_at = f64::NEG_INFINITY;
        self.jump_for = 0.4;
    }
    fn hear(&mut self, h: &Hearing<'_>, power: f64, rise: f64) -> bool {
        let beats = &h.settings.beats;
        if beats.len() > 1 {
            let Some(i) = beats.partition_point(|b| b.0 <= h.now).checked_sub(1) else {
                return false;
            };
            if let Some(next) = beats.get(i + 1)
                && next.0 > beats[i].0
            {
                self.period = (next.0 - beats[i].0).clamp(0.25, 1.2)
            }
            let fresh = i as i32 != self.index;
            self.index = i as i32;
            self.at = beats[i].0;
            self.down = beats[i].1;
            return fresh;
        }
        if rise > 24f64.max(self.slow * 0.25) && h.now - self.at > 0.28 && power > 8. {
            if self.at.is_finite() && h.now - self.at < 1.5 {
                if self.onsets.len() == 8 {
                    self.onsets.remove(0);
                }
                self.onsets.push(h.now - self.at)
            }
            if self.onsets.len() >= 3 {
                let mut sorted = self.onsets.clone();
                sorted.sort_by(f64::total_cmp);
                self.period = sorted[sorted.len() / 2].clamp(0.3, 1.2)
            }
            self.index += 1;
            self.at = h.now;
            self.down = self.index % 2 == 0;
            true
        } else {
            false
        }
    }
    pub fn step(&mut self, h: Hearing<'_>, cues: &[Cue], act: Act) -> Motion {
        use Kind::*;
        let now = h.now;
        let dt = h.dt.clamp(0., 0.25);
        if self
            .last
            .is_none_or(|last| now < last - 0.5 || now > last + 3.)
        {
            self.restart()
        }
        self.last = Some(now);
        let signal = h.audio.has_spectrum;
        let power = if signal { h.audio.power as f64 } else { 0. };
        let bass = if signal { h.audio.bass as f64 } else { 0. };
        self.fast = ease(self.fast, power, dt, 0.3);
        if signal {
            self.heard += dt;
            self.mean = ease(self.mean, power, dt, self.heard.clamp(0.5, 20.))
        }
        self.slow = ease(self.slow, bass, dt, 0.45);
        let rise = if dt > 0. { bass - self.last_bass } else { 0. };
        self.last_bass = bass;
        self.quiet_for = if signal && self.fast < 6f64.max(self.mean * 0.3) {
            self.quiet_for + dt
        } else {
            0.
        };
        if self.quiet_for > 1.2 {
            self.quiet = true
        } else if !signal || self.fast > 10f64.max(self.mean * 0.45) {
            self.quiet = false
        }
        self.loud = if self.fast > 60f64.max(self.mean * 1.18) {
            self.loud + dt
        } else {
            0.
        };
        self.soft = if self.fast < self.mean * 1.02 {
            self.soft + dt
        } else {
            0.
        };
        if self.loud > 1. {
            self.hype = true
        } else if self.soft > 1.5 {
            self.hype = false
        }
        let fresh = self.hear(&h, power, rise);
        let phase = if self.at.is_finite() {
            ((now - self.at) / self.period).clamp(0., 1.)
        } else {
            0.
        };
        let beat = self.index.max(0) as f64 + phase;
        let n = cues.partition_point(|line| line.start <= now);
        let before = cues[..n].last();
        let line = before.filter(|l| now < l.end);
        let age = line.map_or(f64::INFINITY, |l| now - l.start);
        let up = age < 1.2;
        let gap = !cues.is_empty()
            && line.is_none()
            && cues.get(n).is_none_or(|l| l.start - now > 4.5)
            && before.is_none_or(|l| now - l.end > 1.);
        let marked = h.settings.beats.len() > 1;
        let lift = if marked { h.settings.lift } else { 1. };
        let want = if self.quiet || (gap && !self.hype) {
            Sit
        } else if self.hype {
            if h.calm || lift <= 0. { Step } else { Jump }
        } else if line.is_some_and(|l| l.hook) {
            if h.calm { Nod } else { Wave }
        } else if self.fast > 20. {
            if self.fast > self.mean * 0.9 {
                Step
            } else {
                Nod
            }
        } else {
            Idle
        };
        self.since += dt;
        let on_beat = fresh || now - self.at > 1.2;
        let airborne = (0. ..self.jump_for).contains(&(now - self.jump_at));
        if want != self.kind && self.since >= 1.5 && on_beat && !airborne {
            self.kind = want;
            self.since = 0.
        }
        let kind = self.kind;
        let target = if kind == Sit { 2 } else { 0 };
        self.low_since += dt;
        if self.low != target && self.low_since >= 0.16 {
            self.low += (target - self.low).signum();
            self.low_since = 0.
        }
        if kind == Jump && fresh && (self.down || !marked) && self.low == 0 {
            self.jump_at = now;
            self.jump_for = 0.45f64.min(self.period * 0.85)
        }
        let flight = (now - self.jump_at) / self.jump_for;
        let height = round(3. * lift).clamp(1, 5);
        let air = if (0. ..1.).contains(&flight) {
            round(height as f64 * 4. * flight * (1. - flight))
        } else {
            0
        };
        let landing = flight >= 1. && flight < 1. + 0.16 / self.jump_for;
        let dip = i32::from(
            self.fast > 20. && !self.quiet && kind != Sit && self.low == 0 && phase < 0.3,
        );
        if act != Act::Walk || !self.quiet {
            self.hold = 0.
        } else {
            self.hold += dt
        }
        if !act.free() {
            let halt = act == Act::Walk && self.quiet && self.hold < 12.;
            return Motion {
                pose: Pose {
                    up,
                    dip: if matches!(act, Act::Walk | Act::Type) {
                        0
                    } else {
                        dip
                    },
                    air: if act == Act::Guitar && kind == Jump {
                        air
                    } else {
                        0
                    },
                    halt,
                    ..Pose::default()
                },
                beat,
                kind,
            };
        }
        let pointing = age < 1.6
            && line.is_some_and(|l| {
                n == 1 || cues[n - 2].end < l.start - 3. || (l.hook && !cues[n - 2].hook)
            });
        let side = beat.floor() as i32 % 2;
        Motion {
            beat,
            kind,
            pose: Pose {
                air: if kind == Jump { air } else { 0 },
                dip: if matches!(kind, Nod | Wave) { dip } else { 0 },
                low: if self.low > 0 {
                    self.low
                } else {
                    i32::from(kind == Jump && ((marked && phase > 0.8) || landing))
                },
                step: if kind == Step && self.low == 0 && phase < 0.5 {
                    if side != 0 { 1 } else { 3 }
                } else {
                    0
                },
                arms: if self.low == 2 {
                    Arms::Down
                } else if pointing && kind != Jump {
                    Arms::Point
                } else if kind == Wave {
                    Arms::Wave
                } else {
                    Arms::Down
                },
                side,
                up: up || pointing,
                ..Pose::default()
            },
        }
    }
}
