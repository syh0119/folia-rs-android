//! Deterministic hashes, Mulberry32 PRNG, and easing functions ported 1:1 from
//! `visualizerSeedHash-B_9OLhx6.js`, `VisualizerHanabi.js`, and `createHanabiPixiRuntime.js`.

use std::f32::consts::TAU;

/// UTF-16 FNV-1a hash matching `Dt(e)` / `visualizerSeedHash.r`.
pub fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for unit in s.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Integer coordinate hash matching `visualizerSeedHash.i`.
#[inline]
pub fn hash_i32(e: f64, t: u32) -> u32 {
    ((e.trunc() as i64 as u32) ^ t).wrapping_mul(2_654_435_761)
}

/// 2D deterministic float hash in `[0, 1)` matching `visualizerSeedHash.a` / `B(e, t)`.
#[inline]
pub fn hash_2d(e: i32, t: f64) -> f32 {
    let idx = (e as f64) + (t + 1.0) * 97.0;
    // Also supports integer seed variants directly matching `B(e, t)`:
    let _ = idx;
    // Wait: JS `n=(e,n,r)=>t(e+Math.imul(n+1,97),r)/4294967296` vs `B` in createHanabiPixiRuntime:
    // Notice in VisualizerHanabi.js L10: `visualizerSeedHash` exports:
    // t=mulberry(s), r=fnv1a, a=n(seed, idx, salt), i=hashInt.
    // Wait in createHanabiPixiRuntime L3: `import { r as n } from visualizerSeedHash`, L28: `b as B` from VisualizerHanabi (`Et` = fract(sin(e*127.1 + t*311.7)*43758.5453123))!
    let s = (e as f64) * 127.1 + t * 311.7;
    let v = (s.sin() * 43_758.545_312_3).fract();
    (if v < 0.0 { v + 1.0 } else { v }) as f32
}

/// Exact `Et(e, t)` from `VisualizerHanabi.js` L2267.
#[inline]
pub fn pseudo_noise(e: f32, t: f32) -> f32 {
    let v = ((e as f64 * 127.1 + t as f64 * 311.7).sin() * 43_758.545_312_3).fract();
    (if v < 0.0 { v + 1.0 } else { v }) as f32
}

/// Deterministic integer hash `Rt(e, t)` from `createHanabiPixiRuntime.js` L2234.
#[inline]
pub fn hash_u32_pair(e: i32, t: i32) -> f32 {
    let mut n = ((e ^ -1_640_531_527_i32).wrapping_mul(-2_048_144_789_i32 as i32))
        ^ (t.wrapping_add(1_663_821_227).wrapping_mul(-1_028_477_387_i32));
    let mut u = n as u32;
    u ^= u >> 15;
    u = u.wrapping_mul(739_982_445);
    u ^= u >> 12;
    u = u.wrapping_mul(695_872_825);
    u ^= u >> 15;
    let _ = &mut n;
    (u as f64 / 4_294_967_296.0) as f32
}

/// Mulberry32 seeded PRNG matching `visualizerSeedHash.t` (`Te` / `E`).
#[derive(Clone, Debug)]
pub struct SeedRng {
    state: i32,
}

impl SeedRng {
    pub fn from_seed(seed: &str) -> Self {
        Self {
            state: hash_str(seed) as i32,
        }
    }

    pub fn from_u32(seed: u32) -> Self {
        Self { state: seed as i32 }
    }

    pub fn next_f32(&mut self) -> f32 {
        self.state = self.state.wrapping_add(1_831_565_813);
        let s = self.state as u32;
        let mut e = (s ^ (s >> 15)).wrapping_mul(s | 1);
        e = (e.wrapping_add((e ^ (e >> 7)).wrapping_mul(e | 61))) ^ e;
        let out = e ^ (e >> 14);
        (out as f64 / 4_294_967_296.0) as f32
    }

    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(1_831_565_813);
        let s = self.state as u32;
        let mut e = (s ^ (s >> 15)).wrapping_mul(s | 1);
        e = (e.wrapping_add((e ^ (e >> 7)).wrapping_mul(e | 61))) ^ e;
        let out = e ^ (e >> 14);
        out as f64 / 4_294_967_296.0
    }
}

#[inline]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn fract_pos(v: f32) -> f32 {
    v - v.floor()
}

/// Positive wrap modulo `L(e, t)` matching `VisualizerHanabi.js` (`e - t * floor(e / t)`).
#[inline]
pub fn wrap_mod(v: f32, period: f32) -> f32 {
    if period <= 0.0 {
        0.0
    } else {
        v - period * (v / period).floor()
    }
}

/// Smoothstep `k` / `Wn`.
#[inline]
pub fn smoothstep(t: f32) -> f32 {
    let x = clamp01(t);
    x * x * (3.0 - 2.0 * x)
}

/// Quintic smoothstep `pe` / `B`: `t^4 * (35 + t*(-84 + t*(70 - 20*t)))` = wait: `pe(t) = t^4*(35-84t+70t^2-20t^3)`.
/// Notice JS `t ** 4 * (35 + t * (-84 + t * (70 - 20 * t)))`.
#[inline]
pub fn smooth5(t: f32) -> f32 {
    let x = clamp01(t);
    let x4 = x * x * x * x;
    x4 * (35.0 + x * (-84.0 + x * (70.0 - 20.0 * x)))
}

/// Chebyshev smootherstep `R` (`ce=4`) from `VisualizerHanabi.js` L132-149.
pub fn cheb_smooth(t: f32) -> f32 {
    // he = [1, -4/3, 6/5, -4/7, 1/9], _e = ge(1) = 1 - 4/3 + 6/5 - 4/7 + 1/9 = 128/315
    const COEFS: [f64; 5] = [1.0, -4.0 / 3.0, 6.0 / 5.0, -4.0 / 7.0, 1.0 / 9.0];
    const NORM: f64 = 1.0 - 4.0 / 3.0 + 6.0 / 5.0 - 4.0 / 7.0 + 1.0 / 9.0;
    let x = 2.0 * (clamp01(t) as f64) - 1.0;
    let x2 = x * x;
    let mut n = x;
    let mut sum = 0.0;
    for &c in &COEFS {
        sum += c * n;
        n *= x2;
    }
    (0.5 + sum / (2.0 * NORM)) as f32
}

/// `me(e) = e^5 * (7 + e*(-14 + e*(10 - 2.5*e)))`.
#[inline]
pub fn spin_blend_integral(t: f32) -> f32 {
    let x = t;
    let x5 = x * x * x * x * x;
    x5 * (7.0 + x * (-14.0 + x * (10.0 - 2.5 * x)))
}

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(3)
}

#[inline]
pub fn ease_in_cubic(t: f32) -> f32 {
    clamp01(t).powi(3)
}

#[inline]
pub fn ease_out_quart(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(4)
}

#[inline]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = clamp01(t);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

#[inline]
pub fn ease_out_expo(t: f32) -> f32 {
    let x = clamp01(t);
    if x >= 1.0 {
        1.0
    } else {
        1.0 - 2.0f32.powf(-10.0 * x)
    }
}

#[inline]
pub fn ease_out_back(t: f32, s: f32) -> f32 {
    let n = clamp01(t) - 1.0;
    1.0 + n * n * ((s + 1.0) * n + s)
}

#[inline]
pub fn ease_in_back(t: f32, s: f32) -> f32 {
    let n = clamp01(t);
    n * n * ((s + 1.0) * n - s)
}

#[inline]
pub fn damped_spring(t: f32, freq_cycles: f32, decay: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else {
        1.0 - (-decay * t).exp() * (TAU * freq_cycles * t).cos()
    }
}

#[inline]
pub fn stepped_bounce(t: f32, scale: f32) -> f32 {
    t.floor() + ease_out_back(fract_pos(t) / scale, 2.2)
}

#[inline]
pub fn exp_cos_ring(t: f32, omega: f32, decay: f32) -> f32 {
    (-decay * t).exp() * (omega * t).cos() * (1.0 - t)
}

#[inline]
pub fn exp_sin_ring(t: f32, omega: f32, decay: f32) -> f32 {
    (-decay * t).exp() * (omega * t).sin() * (1.0 - t)
}
