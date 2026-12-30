//! Folia pendoloTimeline, pendoloClockworkMotion and pendoloClockworkScene.
pub fn opacity(base: f64, rotation: f64, value: f64) -> f64 {
    let d = (base + rotation).abs();
    if d.is_nan() {
        return f64::NAN;
    }
    if d >= 110. {
        0.
    } else {
        value * ((110. - d) / 28.).min(1.)
    }
}
pub fn bass(value: f64) -> f64 {
    let v = if value > 1. { value / 255. } else { value };
    v.clamp(0., 1.) + 0.
}
pub fn axis(radius: f64, lyric: f64) -> f64 {
    if radius.is_nan() {
        return f64::NAN;
    }
    lyric - (radius * 0.025).max(14.)
}
pub fn anchor(count: f64, active: f64, last: f64, seen: bool, time: f64, end: f64) -> f64 {
    if active >= 0. && active < count {
        active
    } else if !seen {
        -1.
    } else if count > 0. && time > end {
        count
    } else {
        last + 0.5
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_edges() {
        assert_eq!(opacity(90., 6., 1.), 0.5);
        assert_eq!(opacity(-110., 0., 1.), 0.);
        assert_eq!(anchor(4., -1., 2., true, 4., 4.), 2.5);
        assert_eq!(bass(1.), 1.);
        assert_eq!(axis(1000., 1100.), 1075.);
    }
}
