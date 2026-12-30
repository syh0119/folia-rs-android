//! Folia 0.8.6 grid.ts, stage.ts and lyrics.ts (dee99ca4).
//! The same functions run under the standalone TypeScript comparison.
fn low(x: f64) -> u32 {
    // Math.imul converts through ToUint32, not a saturating integer cast.
    if x.abs() < 2147483648. {
        x as i32 as u32
    } else {
        (x % 4294967296.) as i64 as u32
    }
}
pub fn spatial(x: f64, y: f64) -> f64 {
    let n = low(x)
        .wrapping_mul(374761393)
        .wrapping_add(low(y).wrapping_mul(668265263));
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    f64::from(n ^ (n >> 16)) / 4294967296.
}
pub fn height_at(x: f64, seed: f64) -> f64 {
    let i = x.floor();
    let f = x - i;
    let a = spatial(i, seed);
    a + (spatial(i + 1., seed) - a) * f * f * (3. - 2. * f)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Walk,
    Type,
    Listen,
    Tea,
    Guitar,
    Look,
    Warm,
    Fly,
}
pub const SPEED: f64 = 0.09;
pub type Stop = (f64, Act, f64);
const HILLS: &[Stop] = &[
    (0.2, Act::Guitar, 14.),
    (0.52, Act::Look, 9.),
    (0.68, Act::Listen, 10.),
    (0.84, Act::Guitar, 12.),
];
const ROOM: &[Stop] = &[
    (0.3, Act::Type, 12.),
    (0.53, Act::Listen, 11.),
    (0.75, Act::Tea, 7.),
    (0.91, Act::Guitar, 12.),
    (0.13, Act::Look, 9.),
];
const SNOW: &[Stop] = &[
    (0.32, Act::Warm, 14.),
    (0.5, Act::Listen, 9.),
    (0.7, Act::Look, 9.),
    (0.12, Act::Look, 8.),
];
pub(crate) fn actor_at(scene: f64, t: f64) -> (f64, Act, f64, f64, f64) {
    if scene == 0. {
        return (0., Act::Fly, 0., t, f64::INFINITY);
    }
    let (stops, world) = if scene == 1. {
        (HILLS, 3.)
    } else if scene == 2. {
        (ROOM, 3.)
    } else {
        (SNOW, 2.6)
    };
    let walk = |i: usize| (stops[(i + 1) % stops.len()].0 - stops[i].0) * world / SPEED;
    let duration = stops
        .iter()
        .enumerate()
        .fold(0., |sum, (i, s)| sum + s.2 + walk(i).abs());
    let mut time = (t % duration + duration) % duration;
    for (i, &(x, act, stay)) in stops.iter().enumerate() {
        if time < stay {
            return (x * world, act, 0., time, stay - time);
        }
        time -= stay;
        let dir = walk(i).signum();
        if time < walk(i).abs() {
            return (
                x * world + dir * SPEED * time,
                Act::Walk,
                dir,
                time,
                walk(i).abs() - time,
            );
        }
        time -= walk(i).abs();
    }
    (stops[0].0 * world, stops[0].1, 0., 0., stops[0].2)
}
// Numeric adapter for the standalone verification bridge.
#[cfg(test)]
pub fn route(scene: f64, walk: f64) -> Vec<f64> {
    let id = if scene == 1. || scene == 2. {
        scene
    } else {
        3.
    };
    let (x, act, dir, time, left) = actor_at(id, walk);
    vec![x, act as u8 as f64, dir, time, left]
}
fn maximum(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}
pub(crate) fn margin(cols: f64) -> f64 {
    maximum(2., (cols * 0.04).round())
}
pub(crate) fn late(start: f64, spawn: f64, width: f64, cols: f64, speed: f64) -> f64 {
    let m = margin(cols);
    maximum(
        0.,
        cols - (start - spawn) * speed - maximum(m, cols - width - m),
    )
}
pub fn glide(start: f64, spawn: f64, width: f64, now: f64, cols: f64, speed: f64) -> f64 {
    let late = late(start, spawn, width, cols, speed);
    let glide = maximum(0.6, late / cols * 0.75);
    let k = ((now - start + glide) / glide).clamp(0., 1.);
    late * (k * k * (3. - 2. * k))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_cells() {
        assert_eq!(spatial(-1.9, 4.), spatial(4294967295., 4.));
        assert_eq!(height_at(-3., 5.), spatial(-3., 5.));
        assert_eq!(spatial(f64::INFINITY, 2.), spatial(0., 2.));
    }
    #[test]
    fn walking() {
        assert_eq!(route(1., 0.)[1], 4.);
        assert_eq!(route(2., 12.)[2], 1.);
        assert_eq!(actor_at(3., -0.5).1, Act::Walk);
        assert_eq!(actor_at(3., f64::NAN).1, Act::Warm);
        assert_eq!(actor_at(0., 1.).1, Act::Fly);
    }
    #[test]
    fn late_entry() {
        assert_eq!(glide(2., 2., 50., 2., 100., 10.), 54.);
        assert_eq!(glide(2., 2., 50., 1., 100., 10.), 0.);
        assert!(glide(2., 2., 50., 1., f64::NAN, 10.).is_nan());
    }
}
