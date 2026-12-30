//! Folia miroTiming.ts and strokeWriteTiming.ts, in playback seconds.
fn min(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x < y || (x == y && x.is_sign_negative()) {
        x
    } else {
        y
    }
}
fn max(x: f64, y: f64) -> f64 {
    -min(-x, -y)
}
pub fn page(start: f64, end: f64, next: f64) -> Vec<f64> {
    let until = if next <= end + 0.6 { next } else { end };
    let span = max(0., until - start);
    vec![
        until,
        min(1. / 6., span * 0.3),
        min(0.16, span * 0.22),
        max(0.001, min(next, end) - start),
    ]
}
pub fn window_end(start: f64, end: f64) -> f64 {
    start + (end - start).clamp(0.3, 1.)
}
#[allow(clippy::too_many_arguments)]
pub fn writing(a: f64, b: f64, next: f64, n: f64, i: f64, timed: bool, s: f64, e: f64) -> Vec<f64> {
    let p = page(a, b, next);
    let end = min(b, next);
    let span = max(0., end - a);
    let finish = min(
        end - min(0.08, span * 0.12),
        p[0] - p[2] - min(0.04, span * 0.05),
    );
    let latest = finish - min(0.12, span * 0.4);
    let overlap = max(1.35, n * 0.22);
    let step = min(span * 0.84, finish - a) / (n - 1. + overlap);
    let start = if timed {
        max(a, min(s, latest))
    } else {
        a + i * step
    };
    let write = if timed {
        max(window_end(start, e) - start, min(1., span * overlap / n))
    } else {
        step * overlap
    };
    vec![start, max(0.001, min(write, finish - start))]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps_and_deadlines() {
        assert_eq!(page(0., 1., 1.6)[0], 1.6);
        assert_eq!(page(0., 1., 1.60001)[0], 1.);
        assert_eq!(page(0., 1., 0.), [0., 0., 0., 0.001]);
        let late = writing(0., 1., 3., 3., 2., true, 0.99, 1.);
        assert!((late[0] + late[1] - 0.8).abs() < 1e-9);
        assert!(writing(0., 1., 3., 3., 1., false, 0., 0.)[0] > 0.);
    }
}
