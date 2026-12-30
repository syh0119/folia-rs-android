//! Folia fumeMath, fumeCamera and fumeReveal. Keep JS precision through the timing decisions.
pub fn seed(text: String) -> f64 {
    seed_raw(text.encode_utf16())
}
fn seed_raw(units: impl Iterator<Item = u16>) -> f64 {
    let hash = units.fold(2166136261u32, |hash, code| {
        (hash ^ u32::from(code)).wrapping_mul(16777619)
    });
    f64::from(hash % 10000) / 10000.0
}

pub fn scale(height: f64, width: f64, line: f64) -> f64 {
    if height.is_nan() || width.is_nan() || line.is_nan() {
        return f64::NAN;
    }
    let px = (height.min(width).max(1.) * 0.115).clamp(64., 124.);
    (px / line.max(1.)).clamp(0.88, 2.2)
}

pub fn visual(start: f64, duration: f64, time: f64, cutoff: f64) -> f64 {
    if start.is_nan() || duration.is_nan() || cutoff.is_nan() {
        return f64::NAN;
    }
    let nominal = start + duration.max(0.001);
    if nominal.is_nan() {
        return f64::NAN;
    }
    let end = (start + 0.001).max(nominal.min(cutoff));
    let span = end - start;
    if span.is_nan() {
        return f64::NAN;
    }
    ((time - start) / span.max(0.001)).clamp(0., 1.) + 0.0 // Normalize negative zero as Math.max does.
}

pub fn printed(start: f64, end: f64, length: f64, time: f64) -> f64 {
    if length <= 0. || time < start {
        return 0.;
    }
    if end.is_nan() {
        return f64::NAN;
    }
    let p = if end <= start {
        if time >= end { 1. } else { 0. }
    } else {
        ((time - start) / (end - start).max(0.08)).clamp(0., 1.)
    };
    if p >= 1. {
        return length;
    }
    if (p * length).is_nan() {
        return f64::NAN;
    }
    (p * length + 0.2)
        .floor()
        .min(length)
        .max(if p > 0. { 1. } else { 0. })
}

/// A word may have nonuniform syllable durations. Spaces glued to it appear at word end.
pub fn timed_printed(start: f64, end: f64, length: f64, time: f64, starts: &[f64]) -> f64 {
    if length <= 0. || time < start {
        return 0.;
    }
    if starts.is_empty() || length.is_nan() {
        return printed(start, end, length, time);
    }
    if time >= end {
        return length;
    }
    let last = starts
        .iter()
        .take(length.ceil() as usize)
        .enumerate()
        .filter(|(_, s)| time >= **s)
        .map(|(i, _)| i + 1)
        .next_back()
        .unwrap_or(0);
    (last as f64).min(length)
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn raw_utf16_and_syllables() {
        for (unit, v) in [(55296, 0.7567), (57343, 0.6318), (65533, 0.2456)] {
            assert_eq!(seed_raw([unit].into_iter()), v);
        }
        let n = |t| timed_printed(0., 1., 5., t, &[0., 0.1, 0.2, 0.9]);
        assert_eq!([n(0.), n(0.2), n(0.95), n(1.)], [1., 3., 4., 5.]);
    }
}
