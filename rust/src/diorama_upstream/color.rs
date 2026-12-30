//! Three.js ACES filmic transform for the text planes. The particle shader
//! writes sRGB directly and adapts its palette to the blended contrast.
use crate::stage::Palette;
use glam::{Mat3, Vec3, vec3};

pub(super) fn linear(c: Vec3) -> Vec3 {
    Vec3::from_array(c.to_array().map(|v| {
        if v < 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }))
}
pub(super) fn srgb(c: Vec3) -> Vec3 {
    Vec3::from_array(c.to_array().map(|v| {
        if v < 0.0031308 {
            12.92 * v
        } else {
            v.powf(0.41666) * 1.055 - 0.055
        }
    }))
}
pub(super) fn tone(c: Vec3) -> Vec3 {
    let input = Mat3::from_cols(
        vec3(0.59719, 0.07600, 0.02840),
        vec3(0.35458, 0.90834, 0.13383),
        vec3(0.04823, 0.01566, 0.83777),
    );
    let output = Mat3::from_cols(
        vec3(1.60475, -0.10208, -0.00327),
        vec3(-0.53108, 1.10813, -0.07276),
        vec3(-0.07367, -0.00605, 1.07602),
    );
    let v = input * (c / 0.6);
    let fitted = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.432951) + 0.238081);
    srgb((output * fitted).clamp(Vec3::ZERO, Vec3::ONE))
}
pub(super) fn particles(p: Palette) -> [Vec3; 3] {
    let y = vec3(0.2126, 0.7152, 0.0722);
    let bg = linear(p.bg).dot(y);
    let contrast = |c| {
        let displayed = linear(p.bg.lerp(srgb(c * (0.92 * 0.95)), 0.72)).dot(y);
        (bg.max(displayed) + 0.05) / (bg.min(displayed) + 0.05)
    };
    let dark = linear(Vec3::splat(5. / 255.));
    let target = if contrast(Vec3::ONE) >= contrast(dark) {
        Vec3::ONE
    } else {
        dark
    };
    let adapt = |s, limit| {
        let c = linear(s);
        if contrast(c) >= limit {
            return c;
        }
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..10 {
            let mid = (lo + hi) * 0.5;
            if contrast(c.lerp(target, mid)) >= limit {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        c.lerp(target, hi)
    };
    [
        adapt(p.primary, 4.6),
        adapt(p.accent, 4.1),
        adapt(p.secondary, 4.6),
    ]
}
