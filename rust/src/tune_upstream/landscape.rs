//! Halo, hills and the snow camp. World coordinates keep the noise anchored.
use super::{
    math::height_at as terrain,
    scene::{Grid, Scene, noise, round},
};
use std::f64::consts::PI;
impl Grid {
    fn halo(&mut self, t: f64) {
        let r = (self.cols as f64 * 0.21).min(self.rows as f64 * 0.174);
        let horizon = self.horizon as f64;
        for y in (horizon - 1.2 * r).floor() as i32..(horizon + r).ceil() as i32 {
            for x in 0..self.cols {
                let dx = (x as f64 - self.cols as f64 / 2.) / (2. * r);
                let d = dx.hypot((y as f64 - horizon) / r);
                let k = if dx < 0. { x + y } else { x - y };
                if d < 0.58 {
                    self.put(
                        x,
                        y,
                        if noise(x + (t * 2.).floor() as i32, y) > 0.93 {
                            b'~'
                        } else {
                            b' '
                        },
                        0.24,
                    )
                } else if d < 1. && dx.abs() < 0.8 {
                    self.put(
                        x,
                        y,
                        if noise(x, y) > 0.97 { b'^' } else { b'V' },
                        0.85 - 0.4 * d,
                    )
                } else if d < 1.16 && k % (if d < 1. { 3 } else { 4 }) == 0 {
                    self.put(x, y, if dx < 0. { b'/' } else { b'\\' }, 0.44)
                }
            }
        }
        for i in 0..6 {
            let x = ((noise(i, 22) * self.cols as f64 + t * (1.5 + i as f64 * 0.6))
                % (self.cols + 18) as f64)
                .floor() as i32;
            let y = (horizon - r * (0.62 + i as f64 * 0.06)).floor() as i32;
            for j in 0..5 + (noise(i, 21) * 13.) as i32 {
                self.put(x - 18 + j, y, b'-', 0.84)
            }
        }
    }
    fn tree(&mut self, x: i32, base: i32, size: i32, pine: bool) {
        if x < -size || x > self.cols + size {
            return;
        }
        for i in 0..size {
            let w = if pine {
                i as f64 * 0.66 - (i % 3) as f64 * 0.4
            } else {
                size as f64 * 0.65 * (PI * i as f64 / size as f64).sin()
            }
            .floor() as i32;
            for dx in -w..=w {
                let n = noise(dx, i);
                if n > 0.1 {
                    self.put(
                        x + dx,
                        base - size + i - 2,
                        (if pine { b"/\\A^" } else { b"%@#x" })[(n * 4.) as usize],
                        0.65 - i as f64 / size as f64 * 0.43,
                    )
                }
            }
            if i * 2 < size {
                self.put(x, base - i, b'|', 0.43)
            }
        }
    }
    fn camp(&mut self, s: &Scene) {
        let cabin = (s.world * 0.7).floor() as i32 - s.cam + 6;
        self.art(
            cabin - 9,
            self.floor,
            &[
                "        /\\____||___",
                "       /%%\\%%%%%%%%\\",
                "      /%%%%\\%%%%%%%%\\",
                "     /______\\________\\",
                "     | .--. | []  [] |",
                "     | | o| |        |",
                "_____|_|__|_|________|",
            ],
            0.65,
        );
        for i in 0..7 {
            self.put(
                cabin + 5 + round((s.t + i as f64).sin()),
                self.floor - 7 - i,
                b'~',
                0.6 - i as f64 / 14.,
            )
        }
        let fire = (s.world * 0.32).floor() as i32 - s.cam + 18;
        self.art(
            fire - 4,
            self.floor,
            &["  ( ( )", " ( ^ ) )", "  )(( (", "==XXXXX=="],
            0.92,
        );
        for k in 0..17 {
            let h = (s.t * 4. + noise(k, 1) * 10.) % 10.;
            self.put(
                fire + round((h + k as f64).sin() * 2.),
                self.floor - 1 - h.floor() as i32,
                if h > 4. { b'*' } else { b'^' },
                1. - h / 10.,
            )
        }
        for i in 0..self.cols {
            let y = ((noise(i, 21) * self.rows as f64 + s.t * (2 + i % 4) as f64)
                % self.rows as f64)
                .floor() as i32;
            if y as f64 > self.rows as f64 * 0.36 {
                self.put(
                    ((i as f64 + 4. * (i as f64 + s.t).sin()) % self.cols as f64).floor() as i32,
                    y,
                    if i % 4 != 0 { b'.' } else { b'*' },
                    0.83,
                )
            }
        }
    }
    pub fn landscape(&mut self, s: &Scene) {
        let (flight, snow) = (s.id == 0, s.id == 3);
        let scroll = if flight {
            s.t * self.cols as f64 * 0.04
        } else {
            s.cam as f64
        };
        let rows = self.rows as f64;
        if flight {
            self.halo(s.t)
        } else {
            self.art(
                (self.cols as f64 * 0.79 - s.cam as f64 * 0.08).floor() as i32,
                (rows * 0.44).floor() as i32,
                &[" ,--.", "/@@( ", "|@@( ", " \\@@) ", "  -- "],
                0.92,
            )
        }
        for x in 0..self.cols {
            let wx = x + scroll.floor() as i32;
            let far = x + (scroll * 0.35).floor() as i32;
            let ground = if s.id == 1 { self.hill(wx) } else { self.floor };
            let ridge = (self.horizon as f64 + rows * if flight { 0.07 } else { 0.02 }
                - rows
                    * ((if snow { 0.16 } else { 0.08 }) * terrain(far as f64 / 26., 1.)
                        + 0.035 * terrain(far as f64 / 7., 2.)))
            .floor() as i32;
            let near = (self.horizon as f64
                + rows * (0.13 - terrain((x as f64 + scroll * 0.65) / 18., 3.) * 0.06))
                .floor() as i32;
            for y in ridge..self.rows {
                let n = noise(if y >= near { wx } else { far }, y);
                if y < near {
                    self.put(
                        x,
                        y,
                        if y == ridge {
                            b'^'
                        } else {
                            b"xXo=#%/\\|"[(n * 9.) as usize]
                        },
                        (if snow && y - ridge < 3 { 0.78 } else { 0.46 })
                            - (y - ridge) as f64 * 0.017,
                    )
                } else if y < ground || flight {
                    self.put(
                        x,
                        y,
                        if y == near {
                            b'A'
                        } else {
                            b" /\\|,  #"[(n * 7.) as usize]
                        },
                        0.27 + n * 0.22,
                    )
                } else {
                    let glow = if snow {
                        0.5 * (-(wx as f64 - s.world * 0.32 - 18.).hypot((2 * (y - ground)) as f64)
                            / 16.)
                            .exp()
                    } else {
                        0.
                    };
                    self.put(
                        x,
                        y,
                        if y == ground {
                            b'_'
                        } else {
                            b"  .,:~"[(n * 6.) as usize]
                        },
                        0.22 + glow + n * 0.25,
                    )
                }
            }
            if s.id == 1 && wx % 7 == 0 {
                self.art(x, ground, &["|------", "|      "], 0.55)
            }
        }
        if flight {
            return;
        }
        for p in [0.04, 0.09, 0.23, 0.44, 0.61, 0.79, 0.95] {
            let x = (p * s.world).floor() as i32;
            self.tree(
                x - s.cam,
                if snow { self.floor } else { self.hill(x) },
                (rows * (0.15 + noise(x, 4) * 0.11)).floor() as i32,
                snow,
            );
        }
        if snow {
            self.camp(s)
        } else {
            let x = (s.world * 0.52).floor() as i32 + 9;
            self.art(
                x - s.cam,
                self.hill(x),
                &[" _ ", "(o)", " | ", " | ", " | ", " | ", " | ", "_|_"],
                0.94,
            )
        }
    }
}
