//! Folia dioramaSceneConstants.ts, dee99ca4. Exponential response and opacity bands.

pub fn opacity(offset: f64) -> f64 {
    if offset == -1.0 {
        0.3
    } else if offset == -2.0 {
        0.1
    } else if offset == 1.0 {
        0.34
    } else if offset == 2.0 {
        0.16
    } else if offset == 3.0 {
        0.06
    } else {
        0.0
    }
}

pub fn outgoing(offset: f64) -> f64 {
    if offset == 0.0 {
        0.7
    } else if offset.abs() <= 2.0 {
        0.45
    } else {
        0.25
    }
}

pub fn envelope(current: f64, target: f64, attack: f64, release: f64, delta: f64) -> f64 {
    let rate = if target > current { attack } else { release };
    // V8 uses the fdlibm reduction and returns the rounded constant at +1.
    // The platform's exp can differ by an ulp even for frame deltas.
    let x = -rate * delta;
    let decay = if x == 1. {
        std::f64::consts::E
    } else {
        js_exp(x)
    };
    current + (target - current) * (1.0 - decay)
}

pub fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

// Binary64 range reduction adapted from FreeBSD msun e_exp.c (libm 0.2.16).
// Copyright (C) 2004 by Sun Microsystems, Inc. All rights reserved.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
//
// Rust's platform exp is not bit-compatible with Math.exp on Windows.
// Keep both halves of ln 2 and the evaluation order through reconstruction.
fn js_exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_1 {
        return 0.;
    }
    let high = x.abs().to_bits() >> 32;
    if high < 0x3e30_0000 {
        return 1. + x;
    }
    let k = if high <= 0x3fd6_2e42 {
        0
    } else if high < 0x3ff0_a2b2 {
        if x.is_sign_negative() { -1 } else { 1 }
    } else {
        (x * std::f64::consts::LOG2_E + 0.5_f64.copysign(x)) as i32
    };
    let hi = x - f64::from(k) * f64::from_bits(0x3fe62e42fee00000);
    let lo = f64::from(k) * f64::from_bits(0x3dea39ef35793c76);
    let r = hi - lo;
    let z = r * r;
    let poly = 1.666_666_666_666_660_2e-1
        + z * (-2.777_777_777_701_559_3e-3
            + z * (6.613_756_321_437_934e-5
                + z * (-1.653_390_220_546_525_2e-6 + z * 4.138_136_797_057_238_5e-8)));
    let c = r - z * poly;
    let y = 1. + (r * c / (2. - c) - lo + hi);
    let pow2 = |n: i32| f64::from_bits(((n + 1023) as u64) << 52);
    match k {
        1024 => (y * 2.) * pow2(1023),
        ..=-1023 => (y * pow2(k + 1000)) * pow2(-1000),
        _ => y * pow2(k),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_bands_and_edges() {
        assert_eq!(opacity(-2.), 0.1);
        assert_eq!(opacity(2.), 0.16);
        assert_eq!(opacity(0.), 0.);
        assert_eq!(outgoing(-0.), 0.7);
        assert_eq!(outgoing(2.001), 0.25);
        assert_eq!(outgoing(f64::NAN), 0.25);
    }
    #[test]
    fn rising_and_releasing() {
        assert!(envelope(0., 1., 16., 2., 0.1) > 0.75);
        assert!(envelope(1., 0., 16., 2., 0.1) > 0.8);
        assert_eq!(
            envelope(100., 9007199254740992., -1., f64::NAN, -0.30000000000000004),
            2334501929518150.
        );
        assert_eq!(envelope(0., 1., -1., 2., 1.), 1. - std::f64::consts::E);
        assert_eq!(smooth(-1.), 5.);
        assert_eq!(smooth(0.5), 0.5);
    }
}
