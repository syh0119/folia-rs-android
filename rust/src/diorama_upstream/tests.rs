use super::*;
use crate::{fonts::GlyphAtlas, lyrics::build_song_from_lrc, modes::MotionOptions, stage::Palette};
use folia_core::AudioFrame;
use path::Shot;
const TEST: &str = include_str!("../../tests/lyrics.json");

fn scene(src: &str, size: Vec2) -> Scene {
    let song = build_song_from_lrc(src, 25000).unwrap();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut instances = vec![];
    let mut frame = Frame {
        song: &song,
        time: 0.,
        size,
        options: MotionOptions::default(),
        palette: Palette::new(false),
        audio: &AudioFrame::SILENT,
        atlas: &mut atlas,
        quads: &mut instances,
    };
    let key = Key {
        revision: song.revision,
        size,
        font: 1.,
        serif: false,
        bold: true,
        intensity: 1,
    };
    Scene::build(&mut frame, key)
}

#[test]
fn reference_camera_and_rewind() {
    for (size, expected) in [
        (
            vec2(896., 512.),
            [
                [2.6751998804, -2.2541206204, -9.2845003943],
                [5.0882372019, -5.1749278837, -16.4393922389],
                [11.4900291989, -5.3108803526, -23.4013892917],
            ],
        ),
        (
            vec2(512., 896.),
            [
                [3.2167811628, -2.2541206204, -9.1031312777],
                [5.6407521665, -5.1749278837, -16.2996142026],
                [10.1911918798, -5.3108803526, -23.6201994783],
            ],
        ),
    ] {
        let s = scene(TEST, size);
        let mut c = Camera::default();
        let start = c.sample(&s, 0., size);
        assert_eq!(start.eye, V::new(0., 0.6, 9.));
        for (n, t) in [8.16, 11.7, 18.].into_iter().enumerate() {
            let i = s.index(t);
            let view = c.sample(&s, t, size);
            let error = view.eye.distance(V::from(expected[n]));
            eprintln!(
                "camera {size} t={t} {:?} width={} eye={} error={error:.7} q={}",
                s.rails[i].shot,
                s.lines[i].width,
                view.eye,
                view.inv.conjugate()
            );
            assert_eq!(s.rails[i].shot, [Shot::Glide, Shot::Track, Shot::Crane][n]);
            assert!(error < 1e-8);
            assert!(view.inv.is_normalized());
            assert_eq!(c.sample(&s, t, size).eye, view.eye);
        }
        let back = c.sample(&s, 8.16, size);
        let cold = Camera::default().sample(&s, 8.16, size);
        assert_eq!((back.eye, back.inv), (cold.eye, cold.inv));
        assert!(
            s.rails
                .windows(2)
                .all(|p| (p[1].origin.distance(p[0].origin) - 8.).abs() < 1e-10)
        );
    }
}
#[test]
fn interlude_words_and_end_hold() {
    let s = scene(
        r#"{"lines":[{"t":500,"d":2000,"x":"唱abc●","w":[{"x":"唱","t":500,"d":500},{"x":"abc","t":1000,"d":1000},{"x":"●","t":2000,"d":500}]},{"t":2600,"d":10000,"x":"......"},{"t":14000,"d":2000,"x":"歌"}]}"#,
        vec2(896., 512.),
    );
    for t in [0., 1., 2.6, 9., 13.999] {
        assert_eq!(s.index(t), 0);
    }
    assert_eq!(s.index(14.), 2);
    assert_eq!(s.index(60.), 2);
    let first = &s.lines[0];
    assert_eq!(first.revealed(0.), 0.);
    assert_eq!(first.revealed(3.), 1.);
    assert_eq!(first.units.len(), 5);
    for u in &first.units[1..4] {
        assert_eq!((u.start, u.end), (1., 2.));
    }
    assert_eq!(first.units[4].start, 2.);
    let mut c = Camera::default();
    let v = c.sample(&s, 12., s.key.size);
    assert!(v.local(s.rails[0].center).z < -4.);
}

#[test]
fn explicit_instrumental_only() {
    for s in ["", "bad", "{}", r#"{"lines":[{}]}"#] {
        assert!(instrumental(s, 123000).is_none());
    }
    let song = instrumental(r#"{"lines":[],"sonnetSeed":"instrumental"}"#, 123000).unwrap();
    assert_eq!(song.duration, 123.);
    assert_eq!(song.source.lines.len(), 96);
    assert!(song.source.lines[8].is_chorus);
    assert_eq!(song.source.lines[95].end, 480.);
    assert!(song.source.lines.iter().all(|l| l.text.is_empty()));
    let mut stage = crate::stage::Stage::default();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut instances = Vec::new();
    for t in [0., 5., 40.5, 121.] {
        stage.prepare(
            crate::modes::VisualMode::Diorama,
            &song,
            t,
            MotionOptions::default(),
            896.,
            512.,
            &AudioFrame::SILENT,
            &mut atlas,
            &mut instances,
        );
        assert!(instances.iter().any(|q| q.params[1] == 22.));
        assert!(!instances.iter().any(|q| q.params[1] == 0.));
    }
}

#[test]
fn departure_rebase_loop_and_cleanup() {
    let a = build_song_from_lrc(TEST, 25000).unwrap();
    let mut b = a.clone();
    b.revision = crate::lyrics::revision();
    b.sonnet_seed = Some("换歌🌙".into());
    let size = vec2(896., 512.);
    let mut d = Diorama::default();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut quads = Vec::new();
    let mut draw = |d: &mut Diorama, song: &crate::lyrics::LyricSong, time| {
        quads.clear();
        atlas.begin_classic_frame();
        d.draw(&mut Frame {
            song,
            time,
            size,
            options: MotionOptions::default(),
            palette: Palette::new(false),
            audio: &AudioFrame::SILENT,
            atlas: &mut atlas,
            quads: &mut quads,
        });
        assert!(quads.len() < crate::quad::MAX_QUADS);
        assert!(
            bytemuck::cast_slice::<_, f32>(&quads)
                .iter()
                .all(|v| v.is_finite())
        );
        bytemuck::cast_slice::<_, u8>(&quads).to_vec()
    };
    draw(&mut d, &a, 18.);
    let initial = draw(&mut d, &b, 0.);
    let leaving = d.leaving.as_ref().unwrap();
    let anchor = leaving.previous.as_ref().unwrap().rails[4].origin;
    assert!(((leaving.shift - anchor).length() - 46.).abs() < 1e-9);
    assert_eq!(initial, draw(&mut d, &b, 0.));
    let mut cleared = false;
    for tick in 1..=240 {
        let time = tick as f32 / 60.;
        draw(&mut d, &b, time);
        if tick == 96 {
            assert!(d.camera.in_flight() && d.sound.formation < 0.02);
        }
        if tick == 210 {
            cleared = d.leaving.is_none() && !d.camera.in_flight();
        }
    }
    assert!(cleared && d.sound.formation > 0.4);
    draw(&mut d, &b, 16.);
    draw(&mut d, &b, 0.5);
    assert_eq!(d.epoch, 2);
    assert!(d.leaving.as_ref().unwrap().previous.is_none());
    assert!(d.camera.in_flight());
    draw(&mut d, &b, 14.);
    assert!(d.leaving.is_none());
}
