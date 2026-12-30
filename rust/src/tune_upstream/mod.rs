//! 调谐 / Tune. Native counterpart of Folia 0.8.6, revision dee99ca4.
//! The scene and walk clocks survive song swaps. Only banners use the playhead.
mod actor;
mod art;
mod color;
mod display;
mod effects;
mod landscape;
mod lyrics;
mod math;
mod mood;
mod pet;
mod portraits;
mod props;
mod scene;
mod tables;
#[cfg(test)]
mod tests;
mod text;
mod tricks;
use crate::{lyrics::LyricSong, stage::Frame};
use math::actor_at;
use mood::{Hearing, Mood, Motion, Pose};
use scene::{Grid, Scene};
use serde_json::Value;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Character {
    #[default]
    Original,
    Chatgpt,
    Claude,
    Deepseek,
    Gemini,
    Folia,
    Kimi,
    Glm,
}
fn space(c: char) -> bool {
    c == '\u{feff}' || c != '\u{85}' && c.is_whitespace()
}
fn hash(seed: &str) -> u32 {
    seed.encode_utf16()
        .fold(2166136261, |h, c| (h ^ c as u32).wrapping_mul(16777619))
}
pub(crate) struct Settings {
    character: Character,
    scene: Option<u8>,
    keyword_colors: bool,
    seed: Option<String>,
    beats: Vec<(f64, bool)>,
    lift: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            character: Character::Original,
            scene: None,
            keyword_colors: true,
            seed: None,
            beats: vec![],
            lift: 1.,
        }
    }
}
impl Settings {
    pub(crate) fn parse(source: &str) -> Self {
        if source.len() > 8 * 1024 * 1024
            || !source.trim_start().starts_with('{')
            || !["\"tuneTuning\"", "\"seed\"", "\"nebbiaAnalysis\""]
                .iter()
                .any(|k| source.contains(k))
        {
            return Self::default();
        }
        let Ok(json) = serde_json::from_str::<Value>(source) else {
            return Self::default();
        };
        let opts = &json["tuneTuning"];
        let character = match opts["character"].as_str() {
            Some("chatgpt") => Character::Chatgpt,
            Some("claude") => Character::Claude,
            Some("deepseek") => Character::Deepseek,
            Some("gemini") => Character::Gemini,
            Some("folia") => Character::Folia,
            Some("kimi") => Character::Kimi,
            Some("glm") => Character::Glm,
            _ => Character::Original,
        };
        let scene = ["flight", "hills", "room", "snow"]
            .iter()
            .position(|&name| Some(name) == opts["scene"].as_str())
            .map(|id| id as u8);
        let keyword_colors = opts["keywordColors"].as_bool().unwrap_or(true);
        let seed = match &json["seed"] {
            Value::String(s) if s.len() <= 1024 => Some(s.clone()),
            Value::Number(n) => n
                .as_f64()
                .map(|v| if v == 0. { "0".into() } else { v.to_string() }),
            _ => None,
        };
        let lift = opts["beatStrength"]
            .as_f64()
            .filter(|v| v.is_finite())
            .unwrap_or(1.);
        let mut beats = vec![];
        if opts["actorBeat"] != false
            && let Some(rows) = json["nebbiaAnalysis"]["beats"]
                .as_array()
                .filter(|r| r.len() > 1 && r.len() <= 65536)
        {
            let mut previous = 0.;
            for row in rows {
                let Some(t) = row["time"]
                    .as_f64()
                    .filter(|&t| t.is_finite() && t >= previous)
                else {
                    beats.clear();
                    break;
                };
                beats.push((t, row["downbeat"] == true));
                previous = t
            }
        }
        Self {
            character,
            scene,
            keyword_colors,
            seed,
            beats,
            lift,
        }
    }
}
/// Reuse the renderer's explicit empty-payload/duration validation.
/// Diorama alone needs synthetic lyric planes. Tune needs an empty timeline.
pub(crate) fn instrumental(validated: &LyricSong) -> LyricSong {
    LyricSong {
        revision: validated.revision,
        sonnet_seed: validated.sonnet_seed.clone(),
        duration: validated.duration,
        source: Default::default(),
        row_starts: vec![],
        source_timing: vec![],
        classic_word_colors: vec![],
        miro_transparent: false,
        lines: vec![],
    }
}
#[derive(Default)]
pub(crate) struct Tune {
    pub(crate) settings: Settings,
    revision: Option<u64>,
    theme: Option<(bool, bool, Character)>,
    elapsed: f64,
    walk: f64,
    holding: bool,
    since: f64,
    last: Option<f64>,
    scene: u8,
    wipe: Option<(u8, f64)>,
    tick: Option<(f64, bool)>,
    mood: Mood,
    cues: Vec<mood::Cue>,
    pet: pet::Pet,
    pet_now: f64,
    grid: Grid,
    back: Grid,
    plan: lyrics::Plan,
    actor: Option<Scene>,
    sheet: actor::Sheet,
    display: display::Display,
}
impl Tune {
    /// Reset the scene clocks on re-entry, but keep the track's settings and
    /// the atlas allocation. Display checks the atlas epoch before reusing UVs.
    pub(super) fn take_resources(&mut self) -> Self {
        Self {
            settings: std::mem::take(&mut self.settings),
            display: std::mem::take(&mut self.display),
            ..Self::default()
        }
    }

    pub fn tick(&mut self, dt: f32, paused: bool) {
        self.tick = Some((dt as f64, paused))
    }
    fn swap(&mut self, song: &LyricSong) {
        let seed = self
            .settings
            .seed
            .as_deref()
            .or(song.sonnet_seed.as_deref())
            .unwrap_or("tune");
        let next = self
            .settings
            .scene
            .unwrap_or_else(|| (hash(seed) % 4) as u8);
        if next != self.scene {
            if self.revision.is_some() {
                self.wipe = Some((self.scene, self.elapsed))
            }
            self.scene = next
        }
        self.cues = mood::cues(&song.source.lines);
        self.mood = Mood::default();
        self.pet = pet::Pet::new(hash(&format!("{seed}:pet")));
        self.revision = Some(song.revision);
    }
    fn feel(
        &mut self,
        f: &Frame<'_>,
        active: Option<usize>,
        dt: f64,
    ) -> (Motion, Option<pet::Doing>) {
        let now = f.seconds();
        let (_, act, _, _, left) = actor_at(self.scene as f64, self.walk);
        let calm = f.options.intensity == 0;
        if f.options.motion <= 0. {
            return (Motion::default(), None);
        }
        let mut m = self.mood.step(
            Hearing {
                now,
                dt,
                audio: f.audio,
                calm,
                settings: &self.settings,
            },
            &self.cues,
            act,
        );
        if now < self.pet_now - 0.5 || now > self.pet_now + 3. {
            self.pet.seek()
        }
        self.pet_now = now;
        let line = active.and_then(|i| {
            let l = &f.song.source.lines[i];
            (now >= l.start && now < l.end).then_some((i, l.text.as_str()))
        });
        let d = self.pet.step(pet::Input {
            dt,
            act,
            left,
            motion: m,
            calm,
            character: self.settings.character,
            line,
        });
        m.pose = tricks::perform(m.pose, d, act.free());
        (m, d)
    }
    pub fn draw(&mut self, f: &mut Frame<'_>) {
        let now = f.seconds();
        let swapped = self.revision != Some(f.song.revision);
        let (w, h) = (f.size.x as f64, f.size.y as f64);
        let cell = (w / 380.)
            .max(h / 360.)
            .max(w.min(h) * (f.options.font_scale as f64).clamp(0.65, 1.35) / 120.);
        let cols = scene::round(w / cell).max(1);
        let rows = scene::round(h / (2. * cell)).max(1);
        let resize = (self.grid.cols, self.grid.rows) != (cols, rows);
        if resize {
            self.grid = Grid::new(cols, rows);
            self.back = Grid::new(cols, rows)
        }
        if swapped {
            self.swap(f.song)
        }
        let character = self.settings.character;
        let theme = (f.options.daylight, self.settings.keyword_colors, character);
        let refresh = swapped || resize || self.theme != Some(theme);
        if refresh {
            self.plan = lyrics::Plan::build(f, &self.grid, self.settings.keyword_colors);
            self.theme = Some(theme)
        }
        let active = crate::miro_upstream::active_line_index(f.song, now);
        let layout = self.plan.layout(cols as f64, now, active);
        let diff = self.last.map_or(0., |last| now - last);
        let (delta, paused) = self.tick.take().unwrap_or_else(|| {
            (
                if (0. ..=0.25).contains(&diff) {
                    diff
                } else {
                    0.
                },
                self.last.is_some() && diff == 0.,
            )
        });
        let jump = !(0. ..=0.25).contains(&diff);
        if !paused && self.last.is_some() {
            self.since += delta
        }
        let due = self.since >= 1. / 30. - 0.004;
        let cancel_wipe = self.wipe.is_some() && (paused || f.options.motion <= 0.);
        let changed =
            refresh || jump || due || self.actor.is_none() || (paused && diff != 0.) || cancel_wipe;
        self.last = Some(now);
        if changed {
            let dt = if due && !paused { self.since } else { 0. };
            if due {
                self.since = 0.
            }
            if f.options.motion > 0. {
                self.elapsed += dt;
                if !self.holding {
                    self.walk += dt
                }
            }
            if cancel_wipe {
                self.wipe = None
            }
            let (m, trick) = self.feel(f, active, dt);
            self.holding = m.pose.halt;
            let mut s = self
                .grid
                .draw(self.scene, self.elapsed, self.walk, m.pose, trick);
            self.grid.decorate(&s, character);
            self.grid.effects(&s, character, m.beat);
            if let Some((previous, start)) = self.wipe {
                let progress = (self.elapsed - start) / 0.8;
                if progress < 1. {
                    let old =
                        self.back
                            .draw(previous, self.elapsed, self.walk, Pose::default(), None);
                    self.back.decorate(&old, character);
                    self.grid.wipe(&self.back, progress);
                    if progress < 0.5 {
                        s = old
                    }
                } else {
                    self.wipe = None
                }
            }
            self.plan.clear(&mut self.grid, &layout);
            self.sheet.paint(
                &s,
                m.beat,
                character,
                f.options.daylight.then_some(0x1c1917),
            );
            self.actor = Some(s)
        }
        if let Some(s) = &self.actor {
            let owns_pass = f.quads.is_empty();
            let mut emit = |f: &mut Frame<'_>| {
                self.display
                    .draw(f, &self.grid, s, &self.sheet, character, changed);
                self.plan.draw(f, &self.grid, &mut self.display, &layout);
            };
            emit(f);
            // No UVs have reached the GPU. Retry once on a fresh atlas if the
            // scene or a lyric mask ran out of space, without ticking twice.
            if owns_pass && f.atlas.classic_frame_overflowed() {
                f.quads.clear();
                f.atlas.clear();
                emit(f);
            }
        }
    }
}
