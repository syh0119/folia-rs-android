use super::{
    actor::{BROWN, Body, CREAM, Sheet, WHITE},
    art,
    mood::Arms,
    pet::{Doing, Trick::*},
    scene::{Scene, round},
};
impl Sheet {
    fn prop(&mut self, x: i32, y: i32, rows: &[&str]) {
        for (i, row) in rows.iter().enumerate() {
            for (j, c) in row.bytes().enumerate() {
                let color = match c {
                    b'k' => 0x2b2b33,
                    b'w' => WHITE,
                    b'b' => BROWN,
                    b'c' => CREAM,
                    b'r' => 0xe0605a,
                    b'y' => 0xf6c945,
                    b'g' => 0x5fae5a,
                    b'p' => 0xf29bc0,
                    b'u' => 0x5b8fd6,
                    b'o' => 0xe8964a,
                    b's' => 0x9a9a9a,
                    b'l' => 0xd8ecff,
                    _ => continue,
                };
                self.rect(x + j as i32, y + i as i32, 1, 1, color)
            }
        }
    }
    pub fn props(&mut self, s: &Scene, d: Doing, body: &Body) {
        let on = d.on();
        let c = d.clock;
        let (hx, hy) = body.hand;
        let (mx, my) = body.held;
        let ground = 22;
        let approach =
            |span: f64| round((1. - (d.age / span).min((d.length - d.age) / span).min(1.)) * 14.);
        match d.id {
            Read | Doze if on && s.pose.arms == Arms::Hold => {
                self.prop(
                    mx - 5,
                    (my - 1).min(ground - art::BOOK.len() as i32 - 1),
                    art::BOOK,
                );
                if d.id == Read && c % 3. > 2.6 {
                    self.prop(mx - 4, my - 4, art::PAGE)
                }
            }
            Drink if on && s.pose.arms != Arms::Down => {
                let (x, y) = if s.pose.arms == Arms::Mouth {
                    (hx - 1, hy - 1)
                } else {
                    (mx - 2, my - 1)
                };
                self.prop(x, y, art::CUP)
            }
            Yoyo if on => {
                let n = (3 + round(6. * (c * 3.).sin().abs())).min((ground - 3 - hy).max(2));
                for i in 1..n {
                    self.rect(hx + 1, hy + 1 + i, 1, 1, CREAM)
                }
                self.rect(hx, hy + n, 3, 2, 0xe0605a)
            }
            Juggle if on => {
                for offset in [0., 0.5] {
                    let u = (c * 0.9 + offset) % 1.;
                    let x =
                        round((mx - 5) as f64 + 10. * if u < 0.5 { u * 2. } else { 2. - u * 2. });
                    let y = round(
                        (my - 2) as f64
                            - (my - body.top + 5) as f64 * (u * std::f64::consts::PI).sin(),
                    );
                    self.rect(x, y, 2, 2, if offset > 0. { 0xf6c945 } else { 0xe0605a })
                }
            }
            PaperPlane if on && c < 0.9 => self.prop(mx - 2, my - 2, art::PLANE),
            KickStone => {
                let x = 33 + round((c - 1.).max(0.) * 22.);
                let hop = if c < 1. {
                    0
                } else {
                    round(3. * ((c - 1.) * 6.).sin().max(0.) * (1. - c).exp())
                };
                if x < 47 {
                    self.prop(x, ground - 2 - hop, art::STONE)
                }
            }
            Tinker if !s.near(2, 0.53) && !s.near(1, 0.52) && !s.near(3, 0.7) && d.age > 0.1 => {
                let poked = s.pose.arms == Arms::Out;
                self.prop(
                    34 + i32::from(poked),
                    ground - 4,
                    art::SPROUT[usize::from(poked && (c * 8.) as i32 % 2 != 0)],
                )
            }
            Umbrella if on => {
                self.prop(14, body.top - 8, art::UMBRELLA);
                for y in body.top - 4..hy {
                    self.rect(hx + 1, y, 1, 1, 0x2b2b33)
                }
            }
            SmellFlower if on => self.prop(hx - 2, hy - 4, art::FLOWER),
            PetCat => {
                let x = 33 + approach(0.6);
                if x < 46 {
                    self.prop(x, ground - 6, art::CAT[(c * 3.) as usize % 2])
                }
            }
            CatchSnow if on && c % 2. > 1.2 => self.rect(hx + 1, hy - 1, 1, 1, 0xd8ecff),
            Kite if on => {
                for i in (1..12).step_by(2) {
                    self.rect(hx + 1 + i, hy - round(i as f64 * 0.9), 1, 1, CREAM)
                }
            }
            Sunglasses if on => {
                self.prop(19, body.eyes, art::SHADES);
                if c % 2.5 < 0.25 {
                    self.rect(21, body.eyes, 1, 1, WHITE)
                }
            }
            BirdOnHead => {
                let away = approach(0.5);
                let hop = i32::from((c * 2.5) as i32 % 3 == 0);
                self.prop(
                    22 + away,
                    body.top - 4 - hop - away,
                    art::BIRD[usize::from((c * 5.) as i32 % 2 != 0 && away != 0)],
                )
            }
            Fish if on => self.prop(mx - 4, my - 2, art::FISH[(c * 6.) as usize % 2]),
            _ => {}
        }
    }
}
