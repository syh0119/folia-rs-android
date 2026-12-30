//! Tune keyword contrast, in OKLab with chroma reduced only at the gamut edge.
use glam::Vec3;
fn linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn luma(rgb: Vec3) -> f64 {
    let [r, g, b] = rgb.as_dvec3().to_array().map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
fn ratio(color: Vec3, bg: f64) -> f64 {
    let v = luma(color);
    (v.max(bg) + 0.05) / (v.min(bg) + 0.05)
}
fn candidate(l: f64, a: f64, b: f64) -> Vec3 {
    let channels = |scale: f64| {
        let (a, b) = (a * scale, b * scale);
        let x = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
        let y = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
        let z = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
        [
            4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z,
            -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z,
            -0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z,
        ]
    };
    let fits = |scale| {
        channels(scale)
            .iter()
            .all(|v| (-0.0001..=1.0001).contains(v))
    };
    let mut scale = 1.;
    if !fits(1.) {
        let mut hi = 1.;
        scale = 0.;
        for _ in 0..16 {
            let mid = (scale + hi) / 2.;
            if fits(mid) { scale = mid } else { hi = mid }
        }
    }
    Vec3::from_array(channels(scale).map(|v| {
        let v = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (v.clamp(0., 1.) * 255.).round() as f32 / 255.
    }))
}
pub fn readable(color: Vec3, paper: Vec3) -> Vec3 {
    let bg = luma(paper);
    let mut best = color;
    let mut highest = ratio(color, bg);
    if highest >= 3. {
        return color;
    }
    let [r, g, b] = color.as_dvec3().to_array().map(linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let light = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let step = if bg > 0.35 { -0.01 } else { 0.01 };
    for i in 0..=100 {
        let v = (light + step * i as f64).clamp(0., 1.);
        let c = candidate(v, a, b);
        let contrast = ratio(c, bg);
        if contrast >= 3. {
            return c;
        }
        if contrast > highest {
            highest = contrast;
            best = c
        }
        if i > 0 && (v == 0. || v == 1.) {
            break;
        }
    }
    best
}
