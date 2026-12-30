//! Song-seeded idle and lyric-triggered activities. Keep keyword, cooldown
//! and recent-action order independent of frame rate and map iteration order.
pub use super::tables::Trick;
use super::{
    Character,
    math::Act,
    mood::{Arms, Kind, Motion},
    tables::{LIST, SPECS, WORDS},
    text::normalize,
};
use Trick::*;
use swash::text::{Codepoint, Script};
#[derive(PartialEq, Clone, Copy)]
pub enum Need {
    Head,
    Free,
    Feet,
}
pub struct Spec {
    pub need: Need,
    pub seconds: (f64, f64),
    pub cooldown: f64,
    pub weight: f64,
    pub calm: bool,
}
pub const EDGE: f64 = 0.3;
#[derive(Clone, Copy, Debug)]
pub struct Doing {
    pub id: Trick,
    pub age: f64,
    pub clock: f64,
    pub length: f64,
    pub keyword: bool,
    pub variant: f64,
}
impl Doing {
    pub fn on(self) -> bool {
        self.age >= EDGE && self.length - self.age >= EDGE
    }
}
fn letter(c: char) -> bool {
    c.script() == Script::Latin || (13..=20).contains(&(c.category() as u8))
}
pub fn keywords(line: &str) -> Vec<Trick> {
    let s = normalize(line).to_lowercase().replace('ſ', "s");
    let mut found = Vec::new();
    for &(id, words, except) in WORDS {
        let mut first = usize::MAX;
        for &word in words {
            let at = if word.chars().any(|c| {
                matches!(
                    c.script(),
                    Script::Han | Script::Hiragana | Script::Katakana
                )
            }) {
                let mut blank = std::borrow::Cow::Borrowed(s.as_str());
                for &common in except {
                    if common.contains(word) && blank.contains(common) {
                        blank = std::borrow::Cow::Owned(
                            blank.replace(common, &"\0".repeat(common.len())),
                        )
                    }
                }
                blank.find(word)
            } else {
                s.match_indices(word)
                    .find(|(at, _)| {
                        !s[..*at].chars().next_back().is_some_and(letter)
                            && !s[*at + word.len()..].chars().next().is_some_and(letter)
                    })
                    .map(|(i, _)| i)
            };
            if let Some(i) = at {
                first = first.min(i)
            }
        }
        if first < usize::MAX {
            found.push((first, id))
        }
    }
    found.sort_by_key(|x| x.0);
    found.into_iter().map(|(_, id)| id).collect()
}
impl Trick {
    fn spec(self) -> &'static Spec {
        &SPECS[self as usize]
    }
    fn preference(self, ch: Character) -> f64 {
        use Character::*;
        match (ch, self) {
            (Claude, Read | Scratch)
            | (Chatgpt, PaperPlane)
            | (Deepseek, Bubbles)
            | (Gemini, Spin)
            | (Folia, Hum)
            | (Original, KickStone | Yoyo) => 3.,
            (Gemini, Stargaze) => 2.,
            _ => 1.,
        }
    }
    fn weight(self, ch: Character) -> f64 {
        let p = self.preference(ch);
        let w = self.spec().weight;
        if w > 0. {
            w * p
        } else if p > 1. {
            0.5 * p
        } else {
            0.
        }
    }
    fn allows(self, act: Act, standing: bool) -> bool {
        let need = self.spec().need;
        act != Act::Walk && (need == Need::Head || act.free() && (need == Need::Free || standing))
    }
}
pub struct Pet {
    seed: u32,
    clock: f64,
    doing: Option<Doing>,
    wait: f64,
    ended: [f64; 31],
    triggered: [f64; 31],
    last_keyword: f64,
    recent: Vec<Trick>,
    seen: Option<usize>,
    pending: Vec<Trick>,
}
impl Default for Pet {
    fn default() -> Self {
        Self::new(1)
    }
}
pub struct Input<'a> {
    pub act: Act,
    pub left: f64,
    pub motion: Motion,
    pub calm: bool,
    pub character: Character,
    pub line: Option<(usize, &'a str)>,
    pub dt: f64,
}
impl Pet {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            clock: 0.,
            doing: None,
            wait: 3.,
            ended: [f64::NEG_INFINITY; 31],
            triggered: [f64::NEG_INFINITY; 31],
            last_keyword: f64::NEG_INFINITY,
            recent: Vec::new(),
            seen: None,
            pending: Vec::new(),
        }
    }
    fn rand(&mut self) -> f64 {
        self.seed = self.seed.wrapping_add(0x6d2b79f5);
        let mut t = self.seed;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.
    }
    fn put_away(&mut self) {
        if let Some(d) = &mut self.doing
            && d.length - d.age > EDGE
        {
            d.length = d.age + EDGE
        }
    }
    pub fn seek(&mut self) {
        self.put_away();
        self.seen = None;
        self.pending.clear()
    }
    fn fits(&self, id: Trick, i: &Input<'_>, keyword: bool) -> bool {
        let spec = id.spec();
        (!i.calm || spec.calm)
            && id.allows(i.act, i.motion.kind != Kind::Sit)
            && (keyword
                || self.clock - self.ended[id as usize]
                    >= spec.cooldown / id.preference(i.character))
            && i.left > spec.seconds.0 * if i.calm { 1.5 } else { 1. } + EDGE
    }
    fn start(&mut self, id: Trick, i: &Input<'_>, keyword: bool) {
        let (a, b) = id.spec().seconds;
        let length =
            ((a + (b - a) * self.rand()) * if i.calm { 1.5 } else { 1. }).min(i.left - EDGE);
        self.recent.retain(|&x| x != id);
        self.recent.push(id);
        if self.recent.len() > 3 {
            self.recent.remove(0);
        }
        self.doing = Some(Doing {
            id,
            age: 0.,
            clock: 0.,
            length,
            keyword,
            variant: self.rand(),
        });
    }
    fn idle(&mut self, i: &Input<'_>) -> Option<Trick> {
        let mut ids: Vec<_> = LIST
            .iter()
            .copied()
            .filter(|id| self.fits(*id, i, false) && id.weight(i.character) > 0.)
            .collect();
        let fresh = ids.iter().any(|x| !self.recent.contains(x));
        ids.retain(|x| {
            if fresh {
                !self.recent.contains(x)
            } else {
                self.recent.last() != Some(x)
            }
        });
        if ids.is_empty() {
            return None;
        }
        let mut roll = self.rand() * ids.iter().map(|id| id.weight(i.character)).sum::<f64>();
        for &id in &ids {
            roll -= id.weight(i.character);
            if roll <= 0. {
                return Some(id);
            }
        }
        ids.last().copied()
    }
    pub fn step(&mut self, i: Input<'_>) -> Option<Doing> {
        let dt = i.dt.clamp(0., 0.25);
        self.clock += dt;
        let hands = i.act.free();
        let busy = i.motion.pose.air > 0
            || ((hands || i.act == Act::Guitar) && i.motion.kind == Kind::Jump)
            || (hands && (i.motion.kind == Kind::Wave || i.motion.pose.arms == Arms::Point));
        if let Some((index, line)) = i.line {
            if Some(index) != self.seen {
                self.seen = Some(index);
                self.pending.clear();
                if self.clock - self.last_keyword >= 25. {
                    self.pending = keywords(line)
                        .into_iter()
                        .filter(|id| self.clock - self.triggered[*id as usize] >= 90.)
                        .collect()
                }
            }
        } else {
            self.pending.clear()
        }
        if let Some(d) = &mut self.doing {
            d.age += dt;
            d.clock += dt * if i.calm { 0.5 } else { 1. };
            if busy
                || !d.id.allows(i.act, i.motion.kind != Kind::Sit)
                || (i.calm && !d.id.spec().calm)
            {
                self.put_away()
            }
            if let Some(d) = self.doing
                && d.age >= d.length
            {
                self.ended[d.id as usize] = self.clock;
                self.doing = None;
                self.wait = if i.calm {
                    8. + 8. * self.rand()
                } else {
                    4. + 6. * self.rand()
                };
            }
        }
        if busy {
            return self.doing;
        }
        if self.doing.is_none_or(|d| !d.keyword)
            && let Some(id) = self
                .pending
                .iter()
                .copied()
                .find(|id| self.fits(*id, &i, true))
        {
            self.put_away();
            if self.doing.is_none() {
                self.start(id, &i, true);
                self.triggered[id as usize] = self.clock;
                self.last_keyword = self.clock;
                self.pending.clear()
            }
        }
        if self.doing.is_none() {
            self.wait -= dt;
            if self.wait <= 0. {
                if let Some(id) = self.idle(&i) {
                    self.start(id, &i, false)
                } else {
                    self.wait = 1.
                }
            }
        }
        self.doing
    }
}
