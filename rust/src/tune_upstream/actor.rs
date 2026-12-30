//! Integer Canvas2D equivalent of actor.ts. Clip and mirror before outlining.
use super::{
    Character, art,
    math::Act::*,
    mood::{Arms, Eyes},
    scene::{Scene, round},
};
pub const ORANGE: u32 = 0xd77757;
pub const DARK: u32 = 0x383838;
pub const CREAM: u32 = 0xf2ebe0;
pub const GRAY: u32 = 0x999999;
pub const BROWN: u32 = 0x8a5a3a;
pub const WHITE: u32 = 0xfff9f5;
pub const SKIN: u32 = 0xffe3d3;
pub struct Body {
    pub top: i32,
    pub eyes: i32,
    pub hand: (i32, i32),
    pub held: (i32, i32),
}
pub struct Sheet {
    pub pixels: Vec<u32>,
    pub anchor: i32,
    flip: bool,
    lift: i32,
    pub clip: bool,
}
impl Default for Sheet {
    fn default() -> Self {
        Self {
            pixels: vec![0; 48 * 48],
            anchor: 0,
            flip: false,
            lift: 16,
            clip: false,
        }
    }
}
impl Scene {
    pub fn base(&self) -> i32 {
        16 + match self.act {
            Fly => 16,
            Type => 18,
            Warm => 26,
            _ => 22,
        }
    }
    pub fn stride(&self) -> i32 {
        if self.act == Walk {
            self.gait
        } else {
            self.pose.step
        }
    }
    pub fn figure(&self, beat: f64) -> i32 {
        let bob = i32::from(beat % 1. < 0.3);
        match self.act {
            Fly => 9 + round((self.t * 1.7).sin() * 1.4) + self.pose.dip,
            Type => 5 + bob,
            Warm => 14 + bob,
            a => {
                12 - self.stride() % 2 - if a == Guitar { bob } else { 0 }
                    + if a.free() || a == Tea {
                        self.pose.dip
                    } else {
                        0
                    }
                    + if a.free() { self.pose.low } else { 0 }
            }
        }
    }
    pub fn glance(&self) -> i32 {
        self.pose.gaze.unwrap_or_else(|| {
            if self.act == Look && !self.pose.up {
                [0, -1, 0, 1][(self.time / 1.2) as usize % 4]
            } else {
                self.dir
            }
        })
    }
    pub fn look_up(&self) -> i32 {
        if self.pose.up {
            1
        } else if self.pose.eyes == Eyes::Down {
            -1
        } else {
            0
        }
    }
    pub fn chin(&self, y: i32) -> i32 {
        y + i32::from(self.pose.low == 2 && self.act.free()) + if self.act == Fly { 5 } else { 3 }
    }
}
impl Sheet {
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        for j in y.min(y + h)..y.max(y + h) {
            if self.clip && j >= 22 {
                continue;
            }
            let row = j + self.lift;
            if !(0..48).contains(&row) {
                continue;
            }
            for i in x..x + w {
                if (0..48).contains(&i) {
                    let col = if self.flip { 47 - i } else { i };
                    self.pixels[(row * 48 + col) as usize] = color | 0xff000000;
                }
            }
        }
    }
    fn outline(&mut self, ink: u32) {
        // A 40% rim passes through Canvas2D's premultiplied 8-bit backing store.
        let channel = |n: u32| ((n * 102 + 127) / 255) * 255 / 102;
        let ink =
            (channel(ink >> 16) << 16) | (channel((ink >> 8) & 255) << 8) | channel(ink & 255);
        for i in 0..self.pixels.len() {
            let solid = |i: usize| self.pixels[i] >> 24 == 255;
            if self.pixels[i] == 0
                && ((i % 48 > 0 && solid(i - 1))
                    || (i % 48 < 47 && solid(i + 1))
                    || (i >= 48 && solid(i - 48))
                    || (i < 47 * 48 && solid(i + 48)))
            {
                self.pixels[i] = ink | 0x66000000
            }
        }
    }
    fn original(&mut self, s: &Scene, y: i32, closed: bool, sip: bool) -> Body {
        self.rect(18, y, 12, 8, ORANGE);
        let gait = s.stride();
        let key = (s.t * 9.) as i32 % 3;
        let raised = if sip {
            3
        } else if s.act == Warm {
            2
        } else {
            i32::from((s.act == Type && key == 1) || gait == 1)
        };
        let side = s.pose.side;
        let mut left = (
            16,
            y + 4 - i32::from(gait == 3) - i32::from(s.act == Type && key == 0),
        );
        let mut link = |x, y| self.rect(x, y, 1, 1, ORANGE);
        let hand = match s.pose.arms {
            Arms::Wave => {
                link(30, y);
                (30 + side, y - 2)
            }
            Arms::Point => {
                link(30, y);
                (31, y - 2)
            }
            Arms::Up => {
                link(30, y);
                link(17, y);
                left = (15, y - 2);
                (31, y - 2)
            }
            Arms::Mouth => (26, y + 4),
            Arms::Eyes => {
                left = (16, y + side);
                (30, y + 1 - side)
            }
            Arms::Head => {
                link(29 + side, y);
                (29 + side, y - 2)
            }
            Arms::Hold => {
                left = (19, y + 5);
                (27, y + 5)
            }
            Arms::Chest => {
                left = (21, y + 4);
                (25, y + 4)
            }
            Arms::Out => {
                link(30, y + 4);
                link(31, y + 4);
                (32, y + 3)
            }
            Arms::Low => {
                link(30, y + 6);
                (31, y + 7)
            }
            Arms::Down => (30, y + 4 - raised),
        };
        let color = if matches!(s.pose.arms, Arms::Mouth | Arms::Hold | Arms::Chest) {
            0xb25d40
        } else {
            ORANGE
        };
        for (x, row) in [left, hand] {
            self.rect(x, row, 2, 2, color)
        }
        let eyes = if closed { 1 } else { 2 };
        for x in [20, 27] {
            self.rect(
                x + s.glance(),
                y + 4 - eyes - s.look_up(),
                1,
                eyes,
                0x1c1c1c,
            )
        }
        if s.pose.mouth {
            self.rect(23, y + 5, 2, 2, 0x1c1c1c)
        }
        Body {
            top: y,
            eyes: y + 2,
            hand,
            held: (24, y + 5),
        }
    }
    pub fn paint(&mut self, s: &Scene, beat: f64, ch: Character, outline: Option<u32>) {
        self.pixels.fill(0);
        self.lift = 16 - s.pose.air;
        self.flip = s.pose.flip;
        self.anchor = s.base();
        let t = s.t;
        let act = s.act;
        let y = s.figure(beat);
        let sip = act == Tea && s.time % 3. > 2.;
        let closed = t % 4.3 > 4.15 || sip || s.pose.eyes == Eyes::Closed;
        let orig = ch == Character::Original;
        let mut body = if orig {
            self.original(s, y, closed, sip)
        } else {
            self.persona(ch, s, y, closed)
        };
        if act == Fly && orig {
            self.rect(18, y, 12, 1, DARK);
            for x in [19, 26] {
                self.rect(x, y - 2, 3, 2, GRAY);
                self.rect(x, y - 2, 1, 1, CREAM)
            }
        }
        if act == Fly {
            for i in 0..6 {
                self.rect(4, y - 1 + i, 2 + i / 2, 1, CREAM)
            }
            self.rect(4, y, 1, 5, ORANGE);
            self.rect(6, y + 5, 36, 6, CREAM);
            self.rect(8, y + 8, 32, 1, ORANGE);
            self.rect(42, y + 6, 2, 4, BROWN);
            self.rect(16, y + 11, 18, 2, 0xcbc1b2);
            self.rect(16, y + 12, 18, 1, DARK);
            let spin = (t * 12.) as i32 % 2;
            self.rect(44, y + 2 + spin * 4, 1, 12 - spin * 8, GRAY);
        } else {
            if orig && s.id == 2 {
                self.rect(17, y - 1, 14, 1, DARK);
                for x in [16, 30] {
                    self.rect(x, y + 1, 2, 3, GRAY)
                }
            } else if orig && s.id == 3 {
                self.rect(19, y - 3, 10, 2, CREAM);
                self.rect(20, y - 4, 8, 1, CREAM);
                self.rect(18, y - 1, 12, 1, GRAY);
                self.rect(23, y - 6, 2, 2, CREAM);
                body.top = y - 6
            }
            if act == Type {
                self.rect(18, 13, 12, 5, GRAY);
                self.rect(18, 13, 12, 1, CREAM);
                self.rect(23, 15, 3, 1, ORANGE);
                self.rect(24, 14, 1, 3, ORANGE)
            } else if orig {
                for (i, x) in [19, 21, 26, 28].into_iter().enumerate() {
                    let len = (if act == Warm { 24 } else { 22 })
                        - y
                        - 8
                        - i32::from(s.stride() == 1 + 2 * (i as i32 % 2));
                    if len > 0 {
                        self.rect(x, y + 8, 1, len, ORANGE)
                    }
                }
                if s.pose.kick != 0 && s.pose.low == 2 {
                    self.rect(if s.pose.kick < 0 { 16 } else { 30 }, 21, 2, 1, ORANGE)
                }
            }
            if matches!(act, Tea | Warm) {
                let mug = (if sip { 29 } else { 32 }) - if orig { 0 } else { 3 };
                let top = y + if orig {
                    2 - i32::from(sip)
                } else if sip {
                    -1
                } else {
                    4
                };
                self.rect(mug, top, 2, 3, CREAM);
                self.rect(mug + 2, top + 1, 1, 1, CREAM)
            }
            if act == Warm {
                self.rect(9, 24, 30, 2, BROWN);
                self.rect(9, 24, 30, 1, CREAM)
            }
            if act == Guitar {
                let shift = if orig { 0 } else { -2 };
                for (i, line) in art::GUITAR.iter().enumerate() {
                    for (j, c) in line.bytes().enumerate() {
                        let color = match c {
                            b'.' => continue,
                            b'b' => CREAM,
                            b'n' => BROWN,
                            b'p' => ORANGE,
                            _ => DARK,
                        };
                        self.rect(16 + j as i32 + shift, y + 4 + i as i32 + shift, 1, 1, color)
                    }
                }
                self.rect(
                    18 + shift,
                    y + 7 + i32::from(beat % 1. < 0.3) + shift,
                    2,
                    1,
                    if orig { ORANGE } else { SKIN },
                )
            }
        }
        if let Some(d) = s.trick {
            self.props(s, d, &body)
        }
        if let Some(ink) = outline {
            self.outline(ink)
        }
    }
}
