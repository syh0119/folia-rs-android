use super::*;
use crate::{
    fonts::GlyphAtlas,
    lyrics::build_song_from_lrc,
    modes::{MotionOptions, VisualMode},
    stage::Stage,
};
use folia_core::AudioFrame;

#[test]
fn glyphs_and_normalization() {
    assert!(text::bitmap('风').is_some());
    assert!(text::bitmap('힣').is_some());
    assert_eq!(text::normalize("e\u{301}か\u{3099}가힣"), "éが가힣");
    assert_eq!(
        pet::keywords("明星 星期一 上海 小心 雨夜"),
        [pet::Trick::Umbrella, pet::Trick::Yawn]
    );
    assert_eq!(
        pet::keywords("theatre tea time 猫 raincoat STAR"),
        [pet::Trick::Drink, pet::Trick::PetCat, pet::Trick::Stargaze]
    );
}

#[test]
fn settings_parse_keeps_scene_character_colours_and_beats() {
    let settings = Settings::parse(
        r#"{"seed":0,"tuneTuning":{"character":"glm","scene":"snow","keywordColors":false,"beatStrength":1.75,"actorBeat":true},"nebbiaAnalysis":{"beats":[{"time":0.25,"downbeat":true},{"time":0.75,"downbeat":false} ]}}"#,
    );
    assert_eq!(settings.character, Character::Glm);
    assert_eq!(settings.scene, Some(3));
    assert!(!settings.keyword_colors);
    assert_eq!(settings.seed.as_deref(), Some("0"));
    assert_eq!(settings.beats, [(0.25, true), (0.75, false)]);
    assert_eq!(settings.lift, 1.75);
}

#[test]
fn malformed_settings_fall_back_without_inventing_a_seed() {
    let settings = Settings::parse("{this is not json");
    assert_eq!(settings.character, Character::Original);
    assert_eq!(settings.scene, None);
    assert!(settings.keyword_colors);
    assert!(settings.seed.is_none());
    assert!(settings.beats.is_empty());
}

#[test]
fn keyword_colors_reach_only_matching_banner_glyphs() {
    let song = build_song_from_lrc(
        r##"{"lines":[{"t":0,"d":5000,"x":"星光"}],"wordColors":[{"word":"星","color":"#00ff00"}]}"##,
        5000,
    ).unwrap();
    let mut stage = Stage::default();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut quads = vec![];
    for enabled in [true, false, true] {
        stage.tune.settings.keyword_colors = enabled;
        stage.prepare(
            VisualMode::Tune,
            &song,
            2.,
            MotionOptions::default(),
            896.,
            512.,
            &AudioFrame::SILENT,
            &mut atlas,
            &mut quads,
        );
        let colors: Vec<_> = quads
            .iter()
            .filter(|q| q.params[1] == 27.)
            .map(|q| &q.color[..3])
            .collect();
        let ink = crate::stage::rgb(0xf4f4f5).to_array();
        assert_eq!(colors.len(), 2);
        assert_eq!(colors[0], if enabled { [0., 1., 0.] } else { ink });
        assert_eq!(colors[1], ink);
    }
}

#[test]
fn explicit_downbeat_drives_jump_height() {
    let motion_at =
        |strength: f64, down: bool| {
            let settings = Settings::parse(&serde_json::json!({
            "tuneTuning": {"actorBeat":true, "beatStrength":strength},
            "nebbiaAnalysis":{"beats":[{"time":5.5},{"time":6.,"downbeat":down},{"time":6.5}]}
        }).to_string());
            let mut mood = Mood::default();
            let mut motion = Motion::default();
            for frame in 0..=124 {
                let now = frame as f64 / 20.;
                let audio = AudioFrame {
                    power: if now < 4.5 { 10. } else { 180. },
                    has_spectrum: true,
                    ..AudioFrame::SILENT
                };
                motion = mood.step(
                    Hearing {
                        now,
                        dt: 0.05,
                        audio: &audio,
                        calm: false,
                        settings: &settings,
                    },
                    &[],
                    math::Act::Listen,
                );
            }
            motion
        };
    assert_eq!(motion_at(1., true).pose.air, 3);
    assert_eq!(motion_at(1.75, true).pose.air, 5);
    assert_eq!(motion_at(1., false).pose.air, 0);
    assert_eq!(motion_at(0., true).pose.air, 0);
}

#[test]
fn paused_resize_round_trip_preserves_the_live_scene() {
    let song = build_song_from_lrc(include_str!("../../tests/lyrics.json"), 40_000).unwrap();
    let mut stage = Stage::default();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut quads = vec![];
    let mut draw = |stage: &mut Stage, at, paused, w, h| {
        stage.tune.tick(1. / 60., paused);
        let audio = AudioFrame {
            power: 100.,
            bass: 90.,
            has_spectrum: !paused,
            ..AudioFrame::SILENT
        };
        stage.prepare(
            VisualMode::Tune,
            &song,
            at,
            MotionOptions::default(),
            w,
            h,
            &audio,
            &mut atlas,
            &mut quads,
        );
        for kind in [25., 26., 27.] {
            assert!(
                quads.iter().any(|q| q.params[1] == kind),
                "missing {kind} at {w}x{h}"
            );
        }
    };
    for frame in 0..=60 {
        draw(&mut stage, 7. + frame as f32 / 60., false, 896., 512.);
    }
    draw(&mut stage, 8., true, 896., 512.);
    let clocks = (stage.tune.elapsed, stage.tune.walk);
    assert!(clocks.0 > 0.);
    let grid = stage.tune.grid.data.clone();
    let actor = stage.tune.sheet.pixels.clone();
    for (w, h) in [(512., 896.), (320., 320.), (896., 512.)] {
        draw(&mut stage, 8., true, w, h);
        assert_eq!((stage.tune.elapsed, stage.tune.walk), clocks);
    }
    assert!(
        stage.tune.grid.data == grid,
        "grid changed after rotating back"
    );
    assert!(
        stage.tune.sheet.pixels == actor,
        "actor changed after rotating back"
    );
}

#[test]
fn scene_cadence_depends_on_frame_rate() {
    let song = build_song_from_lrc("[00:00.00]first", 5000).unwrap();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut quads = vec![];
    for (fps, expected) in [(60, 30), (50, 25), (30, 30), (20, 20)] {
        let mut stage = Stage::default();
        let mut updates = 0;
        for frame in 0..=fps {
            let previous = stage.tune.elapsed;
            stage.tune.tick(1. / fps as f32, false);
            stage.prepare(
                VisualMode::Tune,
                &song,
                frame as f32 / fps as f32,
                MotionOptions::default(),
                320.,
                320.,
                &AudioFrame::SILENT,
                &mut atlas,
                &mut quads,
            );
            if stage.tune.elapsed > previous {
                updates += 1;
            }
        }
        assert_eq!(updates, expected, "input {fps} fps");
        assert!((stage.tune.elapsed - 1.).abs() < 1e-6);
    }
}

#[test]
fn scene_wipe_switches_actor_at_midpoint_and_finishes_at_800ms() {
    let first = build_song_from_lrc("[00:00.00]first", 5000).unwrap();
    let second = build_song_from_lrc("[00:00.00]second", 5000).unwrap();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut quads = vec![];
    let mut draw = |stage: &mut Stage, song: &LyricSong, frame: i32, paused: bool, motion: f32| {
        stage
            .tune
            .tick(if frame == 0 { 0. } else { 1. / 60. }, paused);
        stage.prepare(
            VisualMode::Tune,
            song,
            frame as f32 / 60.,
            MotionOptions {
                motion,
                ..Default::default()
            },
            320.,
            320.,
            &AudioFrame::SILENT,
            &mut atlas,
            &mut quads,
        );
    };
    let mut stage = Stage::default();
    stage.tune.settings.scene = Some(1);
    draw(&mut stage, &first, 0, false, 1.);
    draw(&mut stage, &second, 0, false, 1.);
    assert_eq!(stage.tune.wipe, None);
    stage.tune.settings.scene = Some(2);
    for frame in 0..=48 {
        draw(&mut stage, &first, frame, false, 1.);
        let tune = &stage.tune;
        assert_eq!(tune.wipe, (frame < 48).then_some((1, 0.)), "frame {frame}");
        assert_eq!(
            tune.actor.unwrap().id,
            if frame < 24 { 1 } else { 2 },
            "frame {frame}"
        );
        if frame == 24 {
            assert!((tune.elapsed - 0.4).abs() < 1e-6);
            // The last row still belongs to the outgoing scene.
            let row = tune.grid.data.len() - tune.grid.cols as usize;
            assert_eq!(tune.grid.data[row..], tune.back.data[row..]);
            assert!(tune.grid.data != tune.back.data);
        }
    }
    assert!((stage.tune.elapsed - 0.8).abs() < 1e-6);
    for (paused, motion) in [(true, 1.), (false, 0.)] {
        stage.tune.settings.scene = Some(1);
        draw(&mut stage, &second, 0, false, 1.);
        assert!(stage.tune.wipe.is_some());
        draw(&mut stage, &second, 0, paused, motion);
        assert_eq!(stage.tune.wipe, None);
        assert_eq!(stage.tune.actor.unwrap().id, 1);
        stage.tune.settings.scene = Some(2);
        draw(&mut stage, &first, 0, paused, motion);
        assert_eq!(stage.tune.wipe, None);
    }
}

#[test]
fn instrumental_song_keeps_identity_and_duration_but_has_no_lines() {
    let song = crate::diorama_upstream::instrumental(r#"{"lines":[]}"#, 2_000).unwrap();
    let empty = instrumental(&song);
    assert!(!song.source.lines.is_empty());
    assert_eq!(empty.revision, song.revision);
    assert_eq!(empty.duration, song.duration);
    assert!(empty.source.lines.is_empty());
    assert!(empty.lines.is_empty());
}

impl Tune {
    pub(crate) fn dump(&self, path: &std::path::Path) {
        let actor = self.actor.unwrap();
        if path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .ends_with("first")
        {
            std::fs::write(path.with_file_name("tune.atlas"), &self.display.ascii).unwrap();
        }
        std::fs::write(
            path.with_extension("grid"),
            bytemuck::cast_slice::<_, u8>(&self.grid.data),
        )
        .unwrap();
        let pixels: Vec<_> = self
            .sheet
            .pixels
            .iter()
            .flat_map(|p| {
                [
                    (*p >> 16) as u8,
                    (*p >> 8) as u8,
                    *p as u8,
                    (*p >> 24) as u8,
                ]
            })
            .collect();
        std::fs::write(path.with_extension("actor"), pixels).unwrap();
        let p = actor.pose;
        let details = serde_json::json!({
            "scene":actor.id, "x":actor.x, "y":actor.y, "cam":actor.cam, "t":actor.t,
            "act":format!("{:?}",actor.act), "trick":actor.trick.map(|d|format!("{:?}",d.id)),
            "cols":self.grid.cols, "rows":self.grid.rows, "speed":self.plan.speed,
            "lanes":self.plan.lanes, "walk":self.walk,
            "pose":{
                "air":p.air, "dip":p.dip, "low":p.low, "step":p.step,
                "arms":format!("{:?}",p.arms), "side":p.side, "up":p.up, "halt":p.halt,
                "eyes":format!("{:?}",p.eyes), "gaze":p.gaze, "mouth":p.mouth,
                "kick":p.kick, "flip":p.flip
            }
        });
        std::fs::write(path.with_extension("json"), details.to_string()).unwrap();
    }
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes
        .into_iter()
        .fold(2166136261, |v, b| (v ^ b as u32).wrapping_mul(16777619))
}
#[test]
fn action_sheets() {
    use Character::*;
    let mut sheet = actor::Sheet::default();
    let mut rows = Vec::new();
    for ch in [
        Original, Chatgpt, Claude, Deepseek, Gemini, Folia, Kimi, Glm,
    ] {
        for id in tables::LIST {
            for age in [0.1, 0.55, 1.05, 1.73, 2.82, 4.85] {
                let trick = Some(pet::Doing {
                    id,
                    age,
                    clock: age,
                    length: 5.,
                    keyword: false,
                    variant: 0.73,
                });
                let pose = tricks::perform(Pose::default(), trick, true);
                let mut g = Grid::new(120, 60);
                let s = g.stage(1, 26.125, 26.125, pose, trick);
                assert!(s.act.free());
                g.decorate(&s, ch);
                g.effects(&s, ch, 2.15);
                sheet.paint(&s, 2.15, ch, None);
                assert!(sheet.pixels.iter().any(|&p| p != 0));
                let grid_hash = fnv(g.data.iter().flatten().copied());
                let actor_hash = fnv(sheet.pixels.iter().flat_map(|p| {
                    [
                        (*p >> 16) as u8,
                        (*p >> 8) as u8,
                        *p as u8,
                        (*p >> 24) as u8,
                    ]
                }));
                rows.push(serde_json::json!([
                    format!("{ch:?}"),
                    format!("{id:?}"),
                    age,
                    sheet.anchor,
                    grid_hash,
                    actor_hash
                ]));
            }
        }
    }
    assert_eq!(rows.len(), 1488);
    // Pinned WebGL actionChecks() at dee99ca4, in character/trick/age order.
    // Pack each anchor and the two FNV32 digests as little-endian u32 values.
    let digest = fnv(rows.iter().flat_map(|row| {
        (3..=5).flat_map(move |i| (row[i].as_u64().unwrap() as u32).to_le_bytes())
    }));
    assert_eq!(
        digest, 0x7018_f4e0,
        "Tune action anchors or pixel digests changed"
    );
    if let Some(dir) = std::env::var_os("FOLIA_FRAME_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join("tune.actions.json"),
            serde_json::to_vec(&rows).unwrap(),
        )
        .unwrap();
    }
}
