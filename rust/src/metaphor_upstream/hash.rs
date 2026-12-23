//! Deterministic UTF-16 FNV-1a hash & Mulberry32 PRNG matching upstream
//! `visualizerSeedHash-B_9OLhx6.js` and `createMetaphorRuntime.js`.

use std::f32::consts::PI;

pub const TAU_F32: f32 = PI * 2.0;

/// UTF-16 FNV-1a hash matching `visualizerSeedHash.r` / `n(...)`.
pub fn hash_str(s: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for unit in s.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Mulberry32 PRNG matching `visualizerSeedHash.t`.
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

    /// Upstream `H(rng, lo, hi)` / `I(rng, lo, hi)`.
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.next_f32() * (hi - lo)
    }

    /// Upstream `L(rng)`.
    #[inline]
    pub fn sign(&mut self) -> f32 {
        if self.next_f32() < 0.5 {
            -1.0
        } else {
            1.0
        }
    }

    /// Upstream `U(rng, slice)`.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        debug_assert!(!items.is_empty());
        let idx = ((self.next_f32() * items.len() as f32).floor() as usize)
            .min(items.len().saturating_sub(1));
        &items[idx]
    }

    /// Upstream `W(rng, slice)`.
    pub fn shuffle<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        let mut out = items.to_vec();
        for t in (1..out.len()).rev() {
            let r = (self.next_f32() * (t + 1) as f32).floor() as usize;
            let r = r.min(t);
            out.swap(t, r);
        }
        out
    }

    /// Upstream `F(rng, weights, exclude)`.
    pub fn pick_weighted<K: Copy + Eq>(&mut self, entries: &[(K, f32)], exclude: Option<K>) -> K {
        let filtered: Vec<(K, f32)> = entries
            .iter()
            .copied()
            .filter(|(k, w)| *w > 0.0 && Some(*k) != exclude)
            .collect();
        let active: Vec<(K, f32)> = if filtered.is_empty() {
            entries.iter().copied().filter(|(_, w)| *w > 0.0).collect()
        } else {
            filtered
        };
        let list = if active.is_empty() {
            entries.to_vec()
        } else {
            active
        };
        let total: f32 = list.iter().map(|(_, w)| *w).sum();
        let mut roll = self.next_f32() * total;
        for (k, w) in &list {
            roll -= *w;
            if roll <= 0.0 {
                return *k;
            }
        }
        list.last().unwrap().0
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

/// Upstream `ot(e) = 1 - (1 - e)^3`.
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
