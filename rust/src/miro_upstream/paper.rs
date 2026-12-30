use crate::stage::Frame;
use glam::vec2;

pub(super) fn draw(f: &mut Frame<'_>) {
    let pal = f.palette;
    let t = f.seconds();
    let center = (pal.bg.lerp(pal.accent, 0.18) * 255.).round() / 255.;
    let half = f.size * 0.5;
    f.push(
        half,
        half,
        [
            pal.bg.x,
            pal.bg.y,
            pal.bg.z,
            800. + 440. * (0.4 * t).cos() as f32,
        ],
        center,
        1.,
        [0., 19., 0., 0.],
    );
    let scale = f.size / vec2(1600., 900.);
    let alpha = if f.options.daylight { 26. } else { 50. } / 255.;
    let amp = 40. * (f.audio.power as f64 / 255.).clamp(0., 1.);
    // Same 10-unit grid as the original Canvas lineTo calls.
    let mut columns = [(0., 0., 0., 0., 0.); 161];
    for (i, col) in columns.iter_mut().enumerate() {
        let x = (i * 10) as f64;
        let (a, b) = (x / 358. + t * 0.74).sin_cos();
        let (c, d) = (x / 197. - t * 0.87).sin_cos();
        *col = (
            a * 125.,
            b * 125.,
            c * 50.,
            d * 50.,
            615. + amp * (x / 200. + t).cos(),
        );
    }
    for k in 0..36 {
        let k = k as f64;
        let (sa, ca) = (k * 0.032).sin_cos();
        let (sb, cb) = (k * 0.045).sin_cos();
        let mut prev = 0.;
        for (i, &(a, b, c, d, e)) in columns.iter().enumerate() {
            let y = (a * ca + b * sa + c * cb + d * sb + e + k * 4.) as f32;
            if i != 0 {
                let dy = (y - prev) * scale.y;
                let width = scale.y * (1. + ((y - prev) * 0.1).powi(2)).sqrt();
                f.push(
                    vec2((i * 10 - 5) as f32, (y + prev) * 0.5) * scale,
                    vec2(5. * scale.x, dy.abs() * 0.5 + width * 0.5 + 1.5),
                    [0.; 4],
                    pal.accent,
                    alpha,
                    [0., 20., dy, width],
                );
            }
            prev = y;
        }
    }
}
