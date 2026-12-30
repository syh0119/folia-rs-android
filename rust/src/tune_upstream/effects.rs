//! Character motifs and the half-cell art for each activity.
use super::{
    Character::{self, *},
    art::*,
    mood::Arms,
    pet::{EDGE, Trick::*},
    scene::{Grid, Scene, noise, round},
};
use std::f64::consts::PI;
impl Grid {
    fn stamp(&mut self, x: i32, y: i32, rows: &[&str], light: f64) {
        for i in (0..rows.len()).step_by(2) {
            for (j, b) in rows[i].bytes().enumerate() {
                let block = u8::from(b == b'#')
                    + 2 * u8::from(
                        rows.get(i + 1).and_then(|s| s.as_bytes().get(j)) == Some(&b'#'),
                    );
                if block != 0 {
                    self.tint(
                        x + j as i32,
                        y + i as i32 / 2,
                        252 + block,
                        light,
                        1. - i as f64 / rows.len() as f64 * 0.5,
                    )
                }
            }
        }
    }
    pub fn decorate(&mut self, s: &Scene, ch: Character) {
        let (large, small) = match ch {
            Original => return,
            Folia => (MUSIC, NOTE),
            Chatgpt => (KNOT, CRYSTAL),
            Claude => (ICON_BOOK, ICON_FLOWER),
            Deepseek => (WHALE, BUBBLE),
            Gemini => (STAR, PAIR),
            Kimi => (CRESCENT, PRISM),
            Glm => (BELL, SLEEP),
        };
        let cols = self.cols as f64;
        let rows = self.rows as f64;
        let t = s.t;
        let drift = if s.id == 0 {
            t * 1.7
        } else {
            s.cam as f64 * 0.15
        };
        let high = (rows * 0.37).ceil() as i32;
        for i in 0..2 {
            let x = round(cols * if i == 1 { 0.85 } else { 0.15 } - large[0].len() as f64 / 2.);
            let y = high + round(1. + (t * 0.85 + i as f64 * 3.).sin());
            if s.id == 2 {
                for row in high..y + 3 {
                    self.tint(x + 4, row, b'|', 0.58, 1.)
                }
            }
            self.stamp(
                x,
                y + if s.id == 2 { 3 } else { 0 },
                if i == 1 { small } else { large },
                0.76,
            )
        }
        let count = (cols / 26.).ceil();
        for i in 0..count as i32 {
            let x = (((i as f64 + 0.5) / count * cols - drift % cols + cols) % cols).floor() as i32;
            let rise = (noise(i, 45) + t * 0.06) % 1.;
            let y = (rows * (0.79 - 0.26 * rise)).floor() as i32;
            if (x as f64 - s.x).abs() < cols * 0.12 + 6. {
                continue;
            }
            let pulse = 0.5 + 0.16 * (t * 2. + i as f64).sin();
            match ch {
                Claude if s.id != 0 => {
                    let bottom = self.floor + 1;
                    for j in 0..3 {
                        self.tint(x + 4, bottom - j, b'|', 0.45, 1.)
                    }
                    self.stamp(x, bottom - 7, ICON_FLOWER, pulse)
                }
                Folia => self.stamp(
                    x,
                    (rows * (0.56 + noise(i, 2) * 0.1)).floor() as i32
                        + round(2. * (t * 3. + i as f64).sin()),
                    if i % 3 != 0 { NOTE } else { MUSIC },
                    pulse,
                ),
                Glm | Deepseek => self.stamp(x, y, small, (rise * PI).sin() * 0.65),
                _ => self.stamp(
                    x,
                    round(rows * (0.55 + noise(i, 2) * 0.11) + (t + i as f64).sin()),
                    small,
                    pulse,
                ),
            }
        }
    }
    fn spark(&mut self, x: f64, y: f64, c: u8, v: f64) {
        if v >= 0.05 {
            self.tint(round(x), round(y), c, v, 1.)
        }
    }
    fn icon(&mut self, x: f64, y: f64, rows: &[&str], v: f64) {
        if v >= 0.05 {
            self.stamp(round(x), round(y), rows, v)
        }
    }
    pub fn effects(&mut self, s: &Scene, ch: Character, beat: f64) {
        let Some(d) = s.trick else { return };
        let ux = self.cols.min(2 * self.rows) as f64 / 115.;
        let uy = ux / 2.;
        let base = s.base() as f64;
        let x = |a: f64| s.x + (a - 24.) * ux;
        let y = |a: f64| s.y - (base - a) * uy;
        let persona = ch != Original;
        let figure = s.figure(beat);
        let lift = 16 - s.pose.air;
        let head = (lift
            + if persona {
                s.chin(figure) - 12
            } else {
                figure - if s.id == 3 { 6 } else { 0 }
            }) as f64;
        let mouth = (lift
            + if persona {
                s.chin(figure) - 2
            } else {
                figure + 5
            }) as f64;
        let top = y(head);
        let edge = if persona { 37. } else { 31. };
        let right = x(edge);
        let (ox, oy) = (x(33.), y(head + if persona { 13. } else { 3. }));
        let (hx, hy) = (x(34.), y(head + if persona { 4. } else { -2. }));
        let c = d.clock;
        let fade = (d.age / EDGE).min((d.length - d.age) / EDGE).min(1.);
        match d.id {
            Doze => {
                for k in 0..3 {
                    let p = (c * 0.45 + k as f64 / 3.) % 1.;
                    self.spark(
                        right + p * 5.,
                        top - 1. - p * 4.,
                        if p < 0.4 { b'z' } else { b'Z' },
                        0.85 * (p * PI).sin() * fade,
                    )
                }
            }
            Hum => {
                for k in [0., 1.] {
                    let p = (c * 0.5 + k / 2.) % 1.;
                    self.icon(
                        right + 1. + p * 6. + k * 3.,
                        top - 3. - p * 4.,
                        NOTE,
                        0.8 * (p * PI).sin() * fade,
                    )
                }
            }
            Bubbles => {
                for k in [0., 1., 2., 3.] {
                    let p = (c * 0.6 + k / 4.) % 1.;
                    self.spark(
                        x(edge + p * 12. + (p * 6. + k).sin()),
                        y(mouth - p * 16.),
                        if p < 0.3 {
                            b'o'
                        } else if p < 0.88 {
                            b'O'
                        } else {
                            b'*'
                        },
                        0.75 * fade,
                    )
                }
            }
            Scratch | LookAround if d.id == Scratch || (c > 1.2 && c < 2.8) => self.spark(
                right + 1.,
                top - 2.,
                b'?',
                (if (c * 3.) as i32 % 3 != 0 { 0.9 } else { 0.6 }) * fade,
            ),
            PaperPlane if c >= 1.1 => {
                let u = ((c - 1.1) / (d.length - 1.1).max(0.5)).min(1.);
                self.icon(
                    ox + u * self.cols as f64 * 0.3 - 2.,
                    oy - 6. * (u * PI).sin() + u * 3. - 1.,
                    &["##...", ".####", "##...", "....."],
                    0.9 * ((1. - u) * 4.).min(1.),
                )
            }
            Butterfly => {
                let a = c * 1.6 + d.variant * 6.;
                let xx = x(24. + a.cos() * 15.);
                let yy = y(head - 3. + (a * 1.3).sin() * 4.);
                let open = (c * 8.) as i32 % 2 != 0;
                self.spark(xx, yy, if open { b'}' } else { b')' }, 0.9 * fade);
                self.spark(xx + 1., yy, if open { b'{' } else { b'(' }, 0.9 * fade)
            }
            Tinker => self.tinker(s, c, fade),
            Umbrella => {
                let rim = y(head - 4.);
                for k in 0..4 {
                    let p = (c * 1.5 + k as f64 / 4.) % 1.;
                    self.spark(
                        x(if k % 2 != 0 { 35. } else { 13. }),
                        rim + p * (s.y - rim),
                        if p < 0.5 { 39 } else { b',' },
                        0.85 * fade,
                    )
                }
                for k in 0..8 {
                    self.spark(
                        s.x + (k as f64 - 3.5) * 4.,
                        rim - 7. + (c * 8. + k as f64 * 1.7) % 6.,
                        b'/',
                        0.6 * fade,
                    )
                }
            }
            Stargaze => {
                for (k, dx, dy) in [(0., -12., -10.), (2., 10., -14.), (4., 2., -20.)] {
                    self.icon(
                        x(24. + dx) - 1.,
                        y(head + dy),
                        if (c * 2. + k) as i32 % 3 != 0 {
                            &[".#.", "###", ".#.", "..."]
                        } else {
                            &["...", ".#."]
                        },
                        (0.65 + 0.3 * (c * 4. + k).sin()) * fade,
                    )
                }
            }
            MoonGaze => self.icon(s.x + 4., top - 9., CRESCENT, 0.85 * fade),
            CatchSnow => {
                for k in 0..5 {
                    let p = (c * 0.5 + k as f64 * 0.37) % 1.;
                    self.icon(
                        ox + (k as f64 - 2.) * 2. + (c + k as f64).sin(),
                        oy - 8. + p * 8.,
                        if k % 2 != 0 { &["#", "#"] } else { &["#", "."] },
                        0.9 * (p * PI).sin() * fade,
                    )
                }
            }
            Kite => {
                let kx = hx + 12. + (c * 1.2).sin() * 2.;
                let ky = hy - 8. + (c * 1.7).sin();
                let light = 0.9 * fade;
                self.icon(kx - 1., ky - 1., &[".#.", "###", "###", ".#."], light);
                for i in 0..3 {
                    self.spark(
                        kx - 2. - i as f64,
                        ky + 2. + i as f64 * 0.6,
                        if ((c * 4.) as i32 + i) % 2 != 0 {
                            b'~'
                        } else {
                            b'-'
                        },
                        light * 0.8,
                    )
                }
                let n = round((kx - hx).hypot(ky - hy) / 2.).max(2);
                for i in 1..n {
                    self.spark(
                        hx + (kx - hx) * i as f64 / n as f64,
                        hy + (ky + 1. - hy) * i as f64 / n as f64,
                        b'.',
                        0.5 * fade,
                    )
                }
            }
            HeartHands => {
                let p = ((c - 0.3) / 2.).clamp(0., 1.);
                self.icon(
                    s.x - 2.,
                    top - 2. - p * 5.,
                    &[".#.#.", "#####", "#####", ".###.", "..#.."],
                    0.9 * (1. - p * 0.5) * fade,
                )
            }
            Fireflies => {
                for k in 0..6 {
                    let k = k as f64;
                    let a = c * (0.8 + k * 0.15) + k;
                    let pulse = (c * 4. + k * 1.3).sin().max(0.);
                    self.spark(
                        x(24. + a.cos() * 19.),
                        y(head + 10. + a.sin() * 8.),
                        if pulse > 0.6 { b'*' } else { b'.' },
                        (0.35 + 0.6 * pulse) * fade,
                    )
                }
            }
            _ => {}
        }
    }
    fn tinker(&mut self, s: &Scene, c: f64, fade: f64) {
        let poking = s.pose.arms == Arms::Out;
        if s.near(1, 0.52) {
            let x = (s.world * 0.52) as i32 + 9;
            self.tint(
                x - s.cam + 1,
                self.hill(x) - 6,
                if poking && (c * 8.) as i32 % 2 != 0 {
                    b'O'
                } else {
                    b'*'
                },
                0.7 + 0.3 * fade,
                1.,
            );
        } else if s.near(3, 0.7) {
            let cabin = (s.world * 0.7).floor() - s.cam as f64 + 6.;
            for dx in [5., 6., 9., 10.] {
                self.spark(
                    cabin + dx,
                    self.floor as f64 - 2.,
                    b'#',
                    if poking { fade } else { 0.7 * fade },
                )
            }
            for k in 0..3 {
                let p = (c * 0.7 + k as f64 / 3.) % 1.;
                self.spark(
                    cabin + 6. + round(p * 3.) as f64,
                    self.floor as f64 - 9. - round(p * 6.) as f64,
                    b'O',
                    0.6 * (p * PI).sin() * fade,
                )
            }
        } else if s.near(2, 0.53) {
            let deck = (s.world * 0.53).floor() - s.cam as f64 + 8.;
            for k in [0., 1.] {
                let p = (c * 0.6 + k / 2.) % 1.;
                self.icon(
                    deck + 8. + k * 4.,
                    self.floor as f64 - 6. - p * 5.,
                    NOTE,
                    0.8 * (p * PI).sin() * fade,
                )
            }
        }
    }
}
