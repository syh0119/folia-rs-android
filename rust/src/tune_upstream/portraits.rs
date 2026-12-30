//! Alternate character sheets and hand positions from portraits.ts.
use super::{
    Character::{self, *},
    actor::{Body, SKIN, Sheet, WHITE},
    art::*,
    math::Act::*,
    mood::Arms::*,
    scene::{Scene, round},
};
const INK: u32 = 0x27232b;
type Rows = &'static [&'static str];
type Arm = (i32, i32, Rows, bool);
fn arms(s: &Scene, chin: i32, top: i32) -> (Option<Arm>, Option<Arm>, (i32, i32)) {
    let side = s.pose.side;
    let one = |x, y, rows, hand| (Some((x, y, rows, false)), None, hand);
    match if s.act == Fly { Down } else { s.pose.arms } {
        Wave => one(
            30,
            chin - 8,
            if side != 0 { WAVE1 } else { WAVE0 },
            (33 + side * 2, chin - 8),
        ),
        Point => one(30, chin - 8, POINT, (37, chin - 8)),
        Up => (
            Some((30, chin - 8, WAVE0, false)),
            Some((13, chin - 8, WAVE0, true)),
            (33, chin - 8),
        ),
        Mouth => one(25, chin - 2, TO_MOUTH, (25, chin - 2)),
        Eyes => (
            Some((26, chin - 5 + side, TO_EYE, false)),
            Some((18, chin - 4 - side, TO_EYE, true)),
            (26, chin - 5),
        ),
        Head => one(29 + side, top - 1, TO_HEAD, (29 + side, top - 1)),
        Hold => one(20, chin + 2, HELD, (26, chin + 2)),
        Chest => one(21, chin + 1, TOGETHER, (24, chin + 1)),
        Out => one(28, chin + 1, OUTWARD, (31, chin + 1)),
        Low => one(28, chin + 1, DOWNWARD, (30, chin + 3)),
        Down => (None, None, (28, chin + 1)),
    }
}
impl Sheet {
    pub fn persona(&mut self, id: Character, s: &Scene, y: i32, closed: bool) -> Body {
        let (hair, accent, white, ink, outfit) = match id {
            Chatgpt => (WHITE, 0xc8a8e6, WHITE, INK, CHATGPT),
            Claude => (0xf58440, 0xffda66, 0xfff0d7, INK, CLAUDE),
            Deepseek => (0x5076bd, 0x65c5ef, WHITE, 0x384d84, DEEPSEEK),
            Folia => (0xd1dcf6, 0x659fff, WHITE, 0x383342, FOLIA),
            Kimi => (0xd9d3f7, 0xa0baf3, WHITE, 0x292954, KIMI),
            Glm => (0x49455b, 0x577ec5, WHITE, 0x242331, GLM),
            Gemini => (0x8980de, 0x73e2f3, WHITE, 0x47317a, GEMINI),
            Original => unreachable!(),
        };
        let sleeve = if matches!(id, Deepseek | Gemini) {
            "kk"
        } else {
            "ww"
        };
        let sitting = s.pose.low == 2 && s.act.free();
        self.clip = sitting;
        let chin = s.chin(y);
        let top = chin - 12;
        let (a, b, hand) = arms(s, chin, top);
        let body = Body {
            top,
            eyes: top + 7,
            hand,
            held: (24, chin + 2),
        };
        let stamp = |sheet: &mut Sheet, x: i32, y: i32, rows: &[&str], mirror: bool| {
            for (i, row) in rows.iter().enumerate() {
                for (j, c) in row.bytes().enumerate() {
                    let col = match c {
                        b'h' => hair,
                        b'a' => accent,
                        b'w' => white,
                        b's' => SKIN,
                        b'k' => ink,
                        b'c' => {
                            if sleeve == "kk" {
                                ink
                            } else {
                                white
                            }
                        }
                        b'r' => 0xff7064,
                        b'y' => 0xffe267,
                        b'b' => {
                            if id == Glm {
                                0xaabbdb
                            } else {
                                0x44dfbf
                            }
                        }
                        b'p' => 0xef9ad5,
                        _ => continue,
                    };
                    let dx = if mirror { row.len() - 1 - j } else { j };
                    sheet.rect(x + dx as i32, y + i as i32, 1, 1, col)
                }
            }
        };
        let fly = s.act == Fly;
        let listening =
            id == Folia && (fly || s.act.free()) && s.pose.arms == Down && s.trick.is_none();
        let sway = round((s.t * 2.).sin());
        let gait = s.stride();
        if !fly {
            for right in [false, true] {
                let (x, locks) = match id {
                    Kimi => ((if right { 29 } else { 14 }) + sway, SILVER_LOCKS),
                    Glm => (if right { 29 } else { 15 }, DARK_LOCKS),
                    Folia => (if right { 28 } else { 15 }, FOLIA_LOCKS),
                    _ => ((if right { 29 } else { 14 }) + sway, LOCKS),
                };
                stamp(self, x, chin - 2, locks, right);
                if id == Chatgpt {
                    stamp(self, if right { 28 } else { 13 }, chin + 1, WINGS, right)
                }
                if sitting {
                    if s.pose.kick == if right { 1 } else { -1 } {
                        self.rect(if right { 29 } else { 16 }, 20, 3, 1, WHITE)
                    } else {
                        self.rect(if right { 28 } else { 17 }, 21, 3, 1, WHITE)
                    }
                } else if !matches!(s.act, Type | Warm) {
                    let lift = i32::from(gait == if right { 3 } else { 1 });
                    let spread = if gait % 2 == 0 && s.act == Walk {
                        if right { 1 } else { -1 }
                    } else {
                        0
                    };
                    self.rect(
                        (if right { 25 } else { 21 }) + spread,
                        chin + 5,
                        2,
                        17 - chin - lift,
                        WHITE,
                    )
                }
            }
            match id {
                Glm => stamp(self, 29, chin - 1 + sway, TAIL, false),
                Deepseek => stamp(
                    self,
                    28,
                    chin + 1 + sway,
                    &["..hh..hh", "...hhhh.", "....hh..", "...hh...", "hhhh...."],
                    false,
                ),
                Gemini => stamp(
                    self,
                    28,
                    chin + 2 + sway,
                    &["......h", ".....hh", "h..hhhh", "hhhhhh.", ".hhhh.."],
                    false,
                ),
                _ => {}
            }
            stamp(self, 19, chin, outfit, false);
            let typing = (s.t * 9.) as i32 % 2;
            let left = if s.act == Type {
                typing
            } else {
                i32::from(gait == 3)
            };
            let right = if s.act == Type {
                1 - typing
            } else {
                i32::from(gait == 1)
            };
            if !listening {
                if !matches!(s.pose.arms, Up | Eyes | Hold | Chest) {
                    stamp(self, 19, chin + 1 - left, &[sleeve, "ss"], false)
                }
                if a.is_none() {
                    stamp(self, 28, chin + 1 - right, &[sleeve, "ss"], false)
                }
            }
        }
        stamp(self, 16, top, HEAD, false);
        let mut put = |x, y, rows: &[&str], mirror| stamp(self, x, top + y, rows, mirror);
        match id {
            Chatgpt => {
                for r in [false, true] {
                    put(
                        if r { 27 } else { 17 },
                        -3,
                        &[".hh.", "hh..", "hh..", "hhh.", ".hhh"],
                        r,
                    );
                    put(if r { 30 } else { 14 }, 7, &["sss", ".ss"], r)
                }
                put(22, -2, &[".hh", "hh."], false);
                put(
                    27,
                    2,
                    &[
                        ".aaa.", "aawwa", "awawa", "awwaa", ".aaa.", "..a..", "..a..",
                    ],
                    false,
                )
            }
            Claude => {
                put(29, 3, &["kkk.", "kkk.", "kkww", ".k.w", "...w"], false);
                put(27, 0, &["a.a.a", ".aaa.", "aahaa", ".aaa.", "a.a.a"], false)
            }
            Deepseek => {
                put(18, -3, &["..hhh.", ".h...h", ".h....", "..h..."], false);
                put(
                    17,
                    -1,
                    &[
                        "....ww.ww.....",
                        "..wwwwwwwwww..",
                        ".wwwhhhhhhhww.",
                        "wwhhhhhhhhhhww",
                        "whhhhhhhhhhhhw",
                    ],
                    false,
                );
                put(29, 2, &["a..a", "aaaa", "a..a"], false);
                for r in [false, true] {
                    put(if r { 31 } else { 13 }, 7, &["..h", ".hh", "www"], r)
                }
            }
            Kimi => {
                put(
                    17,
                    -2,
                    &[
                        "....ww.ww.....",
                        "..wwwwwwwww...",
                        ".wwaaaaaaaaww.",
                        "wwahhhhhhhhaww",
                        "wahhhhhhhhhhha",
                    ],
                    false,
                );
                put(
                    28,
                    3,
                    &["kk..kk", "kkwwkk", ".kkkk.", ".k..k.", "k...kk"],
                    false,
                );
                put(
                    26,
                    -1,
                    &[
                        "...w......",
                        "..wkw..rrr",
                        ".wkkkw.yyy",
                        "wkkkkkwbbb",
                        "wwwwwww...",
                    ],
                    false,
                );
                put(31, 5, &["a", "a", "a", "ww", "ww"], false)
            }
            Glm => {
                for r in [false, true] {
                    put(
                        if r { 29 } else { 12 },
                        0,
                        &["....hhh", "..hhhhh", "hhhhhhh", ".hwwwhh", "...wwhh"],
                        r,
                    )
                }
                put(
                    18,
                    -2,
                    &[
                        "...ww..ww...",
                        ".wwwwwwwwww.",
                        "wwkkkkkkkkww",
                        "wkkkkkkkkkkw",
                        "wkbkkbbkkbkw",
                        ".kkbbkkbbkk.",
                        "..www..www..",
                    ],
                    false,
                );
                put(
                    30,
                    3,
                    &["aw.", "a.w", "a..", "a..", "bb.", "bw.", "b.."],
                    false,
                )
            }
            Folia => {
                put(23, -3, &["hh.", ".hh", ".h."], false);
                for r in [false, true] {
                    put(
                        if r { 27 } else { 17 },
                        -2,
                        &["w...", "www.", "wwww", ".www"],
                        r,
                    );
                    put(
                        if r { 29 } else { 14 },
                        4,
                        &[
                            "..hkh", ".hhkh", ".hkhh", ".hkkk", "hhkkk", "hhkkk", ".hkkh", ".hhhh",
                        ],
                        r,
                    );
                    if listening {
                        put(
                            if r { 27 } else { 16 },
                            9,
                            &[".s...", ".ss..", "..ss.", "...sw", "...ww"],
                            r,
                        )
                    }
                }
                put(
                    17,
                    0,
                    &[
                        "....hhhhhh....",
                        "..kkkkkkkkkk..",
                        ".kkhhhhhhhhkk.",
                        "kkhhhhhhhhhhkk",
                        "khhhhhhhhhhhhk",
                    ],
                    false,
                );
                put(28, 3, &["aaa", "a..", "aaa", "a..", "a.."], false);
                if listening {
                    put(20, 8, &["kkk..kkk"], false);
                    self.clip = false;
                    return body;
                }
            }
            Gemini => {
                for r in [false, true] {
                    put(
                        if r { 27 } else { 17 },
                        -2,
                        &["ph..", "pph.", "ppph", "pphh", "phhh"],
                        r,
                    )
                }
                put(22, -3, &[".hhh", "hh..", "h..."], false);
                put(27, 2, &["..a..", "..a..", "aaaaa", "..a..", "..a.."], false);
                for r in [false, true] {
                    put(if r { 30 } else { 15 }, 5, &[".hh", "hhh", "hhh", ".hh"], r)
                }
            }
            Original => unreachable!(),
        }
        for (x, row, rows, mirror) in [a, b].into_iter().flatten() {
            stamp(self, x, row, rows, mirror)
        }
        for r in [false, true] {
            let eye = if id == Gemini {
                if r { 0xf6bb10 } else { 0xca3889 }
            } else {
                INK
            };
            self.rect(
                (if r { 26 } else { 21 }) + s.glance(),
                top + (if closed { 9 } else { 7 }) - s.look_up(),
                if closed { 2 } else { 1 },
                if closed { 1 } else { 3 },
                eye,
            )
        }
        if s.pose.mouth {
            self.rect(23, top + 10, 2, 2, INK)
        }
        self.clip = false;
        body
    }
}
