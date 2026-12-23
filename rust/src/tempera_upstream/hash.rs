//! Deterministic hashes and cubic-bezier easing curves matching upstream
//! `visualizerSeedHash-B_9OLhx6.js`, `main-DmkUcOks.js`, and `VisualizerTempera.js`.

#[inline]
pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
pub fn clamp01_f64(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// FNV-1a 32-bit hash (`e` / `u` in JS bundle). Matches UTF-16 `charCodeAt` for BMP & ASCII;
/// operates identically on UTF-16 code units of Rust `&str`.
pub fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for unit in s.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16777619);
    }
    h
}

/// `l(e, t)` in `visualizerSeedHash.js`: `Math.imul((Math.trunc(e) ^ t) >>> 0, 2654435761) >>> 0`.
#[inline]
pub fn hash_mix(seed: u32, salt: u32) -> u32 {
    (seed ^ salt).wrapping_mul(2654435761)
}

/// `c(e, n, r)` / `i(e, t, n)` in `visualizerSeedHash.js`:
/// `t(e + Math.imul(n + 1, 97), r) / 4294967296`.
#[inline]
pub fn seeded_f32(seed: u32, index: i32, salt: u32) -> f32 {
    let offset = index.wrapping_add(1).wrapping_mul(97) as u32;
    let h = hash_mix(seed.wrapping_add(offset), salt);
    (h as f64 / 4294967296.0) as f32
}

#[inline]
pub fn seeded_f64(seed: u32, index: i32, salt: u32) -> f64 {
    let offset = index.wrapping_add(1).wrapping_mul(97) as u32;
    let h = hash_mix(seed.wrapping_add(offset), salt);
    h as f64 / 4294967296.0
}

#[inline]
fn cubic_sample(a: f32, b: f32, u: f32) -> f32 {
    let r = 1.0 - u;
    3.0 * r * r * u * a + 3.0 * r * u * u * b + u * u * u
}

pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let s = clamp01(x);
    if s <= 0.0 {
        return 0.0;
    }
    if s >= 1.0 {
        return 1.0;
    }
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut u = s;
    for _ in 0..14 {
        if cubic_sample(x1, x2, u) < s {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) * 0.5;
    }
    cubic_sample(y1, y2, u)
}

/// Upstream `m` (`Om = cubicBezier(0.22, 1, 0.36, 1, e)`).
#[inline]
pub fn ease_out_m(t: f32) -> f32 {
    cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// Upstream `h` (`km = cubicBezier(0.62, 0, 0.32, 1, e)`).
#[inline]
pub fn ease_in_out_h(t: f32) -> f32 {
    cubic_bezier(0.62, 0.0, 0.32, 1.0, t)
}

/// Upstream `g` (`Am`: `1 + 2.42*(t-1)^3 + 1.42*(t-1)^2`, back-out overshoot).
#[inline]
pub fn ease_back_g(t: f32) -> f32 {
    let t = clamp01(t);
    let tm1 = t - 1.0;
    1.0 + 2.42 * tm1 * tm1 * tm1 + 1.42 * tm1 * tm1
}

/// Upstream `xr` in `createTemperaPixiRuntime.js`: cubic ease-in-out.
#[inline]
pub fn ease_cubic_inout(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let m = -2.0 * t + 2.0;
        1.0 - (m * m * m) * 0.5
    }
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
