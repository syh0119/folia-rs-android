//! Whole-cell world coordinates. Round against the unrounded camera once.
use super::{
    math::{Act, SPEED, actor_at, height_at as terrain, spatial},
    mood::Pose,
    pet::{Doing, Trick},
};
pub fn round(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}
pub fn noise(x: i32, y: i32) -> f64 {
    spatial(x as f64, y as f64)
}
#[derive(Default)]
pub struct Grid {
    pub cols: i32,
    pub rows: i32,
    pub floor: i32,
    pub horizon: i32,
    pub data: Vec<[u8; 4]>,
}
#[derive(Clone, Copy)]
pub struct Scene {
    pub id: u8,
    pub t: f64,
    pub world: f64,
    pub cam: i32,
    pub x: f64,
    pub y: f64,
    pub gait: i32,
    pub act: Act,
    pub dir: i32,
    pub time: f64,
    pub spot: f64,
    pub pose: Pose,
    pub trick: Option<Doing>,
}
impl Scene {
    pub fn has(&self, trick: Trick) -> bool {
        self.trick.is_some_and(|d| d.id == trick)
    }
    pub fn near(&self, scene: u8, spot: f64) -> bool {
        self.id == scene && (self.spot - spot).abs() < 0.01
    }
}
impl Grid {
    pub fn new(cols: i32, rows: i32) -> Self {
        Self {
            cols,
            rows,
            floor: (rows as f64 * 0.74) as i32,
            horizon: (rows as f64 * 0.56) as i32,
            data: vec![[0; 4]; (cols * rows) as usize],
        }
    }
    pub fn put(&mut self, x: i32, y: i32, c: u8, light: f64) {
        self.tint(x, y, c, light, 0.)
    }
    pub fn tint(&mut self, x: i32, y: i32, c: u8, light: f64, accent: f64) {
        if x >= 0 && x < self.cols && y >= 0 && y < self.rows {
            self.data[(y * self.cols + x) as usize] =
                [c, (light * 255.) as u8, (accent * 255.) as u8, 255];
        }
    }
    pub fn art(&mut self, x: i32, bottom: i32, lines: &[&str], light: f64) {
        for (j, line) in lines.iter().enumerate() {
            for (i, c) in line.bytes().enumerate() {
                self.put(
                    x + i as i32,
                    bottom + j as i32 + 1 - lines.len() as i32,
                    c,
                    light,
                )
            }
        }
    }
    pub fn wipe(&mut self, old: &Self, progress: f64) {
        for y in 0..self.rows {
            for x in 0..self.cols {
                if noise(x / 3, y) * 0.35 + y as f64 / self.rows as f64 * 0.65 >= progress {
                    let i = (y * self.cols + x) as usize;
                    self.data[i] = old.data[i];
                }
            }
        }
    }
    pub fn hill(&self, x: i32) -> i32 {
        (self.floor as f64
            + self.rows as f64
                * (0.04 - 0.1 * terrain(x as f64 / (self.cols as f64 * 0.45) + 0.3, 5.)))
        .floor() as i32
    }
    pub(super) fn stage(
        &self,
        id: u8,
        t: f64,
        walk: f64,
        pose: Pose,
        trick: Option<Doing>,
    ) -> Scene {
        let cols = self.cols as f64;
        if id == 0 {
            return Scene {
                id,
                t,
                world: cols,
                cam: 0,
                x: cols * (0.5 + (t * 0.21).sin() * 0.12),
                y: self.horizon as f64 + (t * 0.33).sin() * self.rows as f64 * 0.018,
                act: Act::Fly,
                gait: 0,
                dir: 0,
                time: t,
                spot: 0.,
                pose,
                trick,
            };
        }
        let span = if id == 3 { 2.6 } else { 3. };
        let (pos, act, dir, time, _) = actor_at(id as f64, walk);
        let avg = (0..8)
            .map(|i| actor_at(id as f64, walk - 0.2 * i as f64).0 / 8.)
            .sum::<f64>();
        let view = (avg - 0.5).clamp(0., span - 1.) * cols;
        let cam = view.floor() as i32;
        let x = round(pos * cols - view);
        let walked = time * SPEED * cols * 115. / cols.min(2. * self.rows as f64);
        let stride = (walked / 3.).floor() as i32 % 4;
        let gait = if act != Act::Walk {
            0
        } else if pose.halt {
            stride & !1
        } else {
            stride
        };
        let mut y = if id == 1 {
            self.hill(x + cam)
        } else {
            self.floor
        };
        if act == Act::Type {
            y -= 4
        }
        if id == 2 && act == Act::Guitar {
            y -= 3
        }
        Scene {
            id,
            t,
            world: span * cols,
            cam,
            x: x as f64,
            y: y as f64 + 0.85,
            gait,
            act,
            dir: dir as i32,
            time,
            spot: pos / span,
            pose,
            trick,
        }
    }
    pub fn draw(&mut self, id: u8, t: f64, walk: f64, pose: Pose, trick: Option<Doing>) -> Scene {
        let s = self.stage(id, t, walk, pose, trick);
        self.data.fill([0; 4]);
        if id == 2 {
            self.room(&s)
        } else {
            for x in 0..self.cols {
                let wx = x + (s.cam as f64 * 0.12).floor() as i32;
                let cloud = terrain((wx as f64 + t * 2.) / 13., 9.);
                for y in 0..self.horizon + 6 {
                    let n = noise(wx, y);
                    let v = y as f64 / self.rows as f64;
                    if n > 0.984 {
                        self.put(
                            x,
                            y,
                            if n > 0.997 { b'*' } else { b'.' },
                            0.63 + 0.26 * (t * 2. + wx as f64).sin(),
                        )
                    } else if id == 3 && v > 0.32 && v < 0.41 + cloud * 0.09 {
                        self.put(x, y, b"|:."[(n * 3.) as usize], cloud * 0.53)
                    } else if v > 0.4 && (v - 0.49 + cloud * 0.06).abs() < 0.023 && n < cloud {
                        self.put(x, y, b"~-="[(n * 3.) as usize], 0.41)
                    } else if n < v * 0.72 {
                        self.put(x, y, if n < 0.1 { b'.' } else { b':' }, v * 0.6)
                    }
                }
            }
            self.landscape(&s)
        }
        for (y, row) in self.data.chunks_mut(self.cols as usize).enumerate() {
            let fade = if (y as f64) < self.rows as f64 * 0.36 {
                0.28
            } else {
                (1. - (y as f64 / self.rows as f64 - 0.8).max(0.) * 5.).max(0.25)
            };
            if fade < 1. {
                for pixel in row {
                    pixel[1] = (pixel[1] as f64 * fade) as u8
                }
            }
        }
        s
    }
    fn room(&mut self, s: &Scene) {
        let (cam, world, t, f) = (s.cam, s.world, s.t, self.floor);
        let at = |p: f64| (world * p).floor() as i32 - cam;
        let half = self.cols as f64 / 2.;
        for x in 0..self.cols {
            let wx = x + cam;
            let beam = (wx as f64 - world * 0.3 + 12.).abs();
            for y in 0..self.rows {
                let light = 0.17 + 0.47 * (-beam.hypot(((y - f + 6) * 2) as f64) / 16.).exp();
                let code = if y > f {
                    let seam = ((x as f64 - half) / (1. + (y - f) as f64 / 12.) + cam as f64)
                        .floor() as i32
                        % 11
                        == 0;
                    if seam {
                        if x as f64 > half { b'\\' } else { b'/' }
                    } else if y % 4 == 0 {
                        b'_'
                    } else {
                        b'.'
                    }
                } else if y == f || y == f - 5 {
                    b'='
                } else {
                    let wall: &[u8] = if y > f - 5 {
                        b"|   "
                    } else {
                        [b"|   .   ", b"|  .:.  ", b"|   .   ", b"|       "][y as usize % 4]
                    };
                    wall[wx as usize % wall.len()]
                };
                self.put(x, y, code, light)
            }
            let wire = (self.rows as f64 * 0.38 + 1.6 * (wx as f64 / 9.).sin()).floor() as i32;
            self.put(x, wire, b'-', 0.38);
            if wx % 5 == 0 {
                self.put(x, wire + 1, b'*', 0.8 + 0.2 * (wx as f64 + t).sin())
            }
        }
        for dx in -14..=14 {
            for dy in 0..12 {
                let rain = noise(dx, dy - (t * 11.).floor() as i32);
                let pane = if dx % 14 == 0 {
                    b'|'
                } else if dy % 11 == 0 {
                    b'='
                } else if rain > 0.86 {
                    b'/'
                } else {
                    b' '
                };
                self.put(at(0.13) + dx, f - 15 + dy, pane, 0.55)
            }
        }
        self.art(at(0.13) - 9, f - 11, &[" .-. ", "(   )", " '-' "], 0.95);
        self.art(
            at(0.13) - 9,
            f - 1,
            &[
                ".----------------.",
                "||||||||||||||||||",
                "'----------------'",
            ],
            0.65,
        );
        let desk = at(0.3);
        self.art(
            desk - 16,
            f,
            &[
                "________________________________",
                "|                   |__________|",
                "|                   |    o     |",
                "|                   |__________|",
                "|                              |",
            ],
            0.65,
        );
        self.art(
            desk - 15,
            f - 5,
            &[
                "  /__\\ ", "   :\\  ", "  .:.\\ ", " .::./ ", "...:|..", "  _|_  ",
            ],
            0.9,
        );
        self.art(desk + 10, f - 5, &["\\|/", "vYv", "\\_/"], 0.65);
        self.art(
            desk - 7,
            f - 12,
            &[
                "+-------------+",
                "| [] ~~  *  []|",
                "|  ~~~  []  ~ |",
                "+-------------+",
            ],
            0.65,
        );
        let deck = at(0.53) + 8;
        let spin = if s.has(Trick::Tinker) && s.near(2, 0.53) {
            24.
        } else {
            6.
        };
        let record = b"|/-\\"[(t * spin) as usize % 4] as char;
        self.art(
            deck,
            f,
            &[
                "  ___________  ",
                &format!(" |  ( {record} )  o | "),
                " |===========| ",
                " |  [_] [_]  | ",
                " |___________| ",
            ],
            0.65,
        );
        for x in [deck - 5, deck + 16] {
            self.art(x, f, &[".--.", "|()|", "|  |", "|()|", "'--'"], 0.65)
        }
        self.art(
            deck + 2,
            f - 9,
            &[
                "+---------+",
                "|  .-\"-.  |",
                "| ( (@) ) |",
                "|  '-.-'  |",
                "+---------+",
            ],
            0.65,
        );
        let k = at(0.75);
        self.art(
            k - 22,
            f,
            &[
                " ______ ", "|      |", "|    ==|", "|______|", "|      |", "|    ==|", "|      |",
                "|      |", "|______|",
            ],
            0.65,
        );
        self.art(
            k - 12,
            f,
            &[
                "=========================",
                "|     |     |     |     |",
                "|   o |  o  |  o  | o   |",
                "|_____|_____|_____|_____|",
            ],
            0.65,
        );
        self.art(k + 6, f - 4, &["  _  ", " (_)_", "|___|D"], 0.65);
        self.art(
            k - 13,
            f - 10,
            &[
                " ________________________ ",
                "|     |     |     |     |",
                "|   o |  o  |  o  | o   |",
                "|_____|_____|_____|_____|",
            ],
            0.65,
        );
        self.art(
            at(0.91) - 12,
            f,
            &[
                " ______________________ ",
                "/|  .--.        .--.  |\\",
                "||__'--'________'--'__||",
                "|/%%%%%%%%%%%%%%%%%%%%\\|",
                " ||                  || ",
            ],
            0.65,
        );
        self.art(
            at(0.91) + 14,
            f,
            &[
                " ___ ", "/___\\", "  |  ", "  |  ", "  |  ", "  |  ", "  |  ", " _|_ ",
            ],
            0.65,
        );
    }
}
