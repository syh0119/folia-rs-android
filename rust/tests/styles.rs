//! Host regression tests for the verified 1:1 upstream baseline (Sonnet, Lumiere, Classic, Nebbia).
//! Run with: cargo test --test styles --target x86_64-pc-windows-msvc
#![allow(dead_code)]

#[path = "../src/fonts.rs"]
mod fonts;
#[path = "../src/layout_extra.rs"]
mod layout_extra;
#[path = "../src/lyrics.rs"]
mod lyrics;
#[path = "../src/modes.rs"]
mod modes;
#[path = "../src/quad.rs"]
mod quad;
#[path = "../src/shaders.rs"]
mod shaders;

use fonts::GlyphAtlas;
use layout_extra::build_classic_frame;
use modes::{MotionOptions, VisualMode};
use quad::QuadInstance;
use std::collections::HashSet;

fn fixture() -> lyrics::DemoSong {
    let json = r#"{"title":"蓝色车站","artist":"夜航","wordTimed":true,"lines":[
        {"t":450,"d":3000,"x":"今夜的电车","tr":"The night train"},
        {"t":3500,"d":3000,"x":"绕过一条蓝色的河","tr":"Around a river of blue"},
        {"t":6500,"d":3600,"x":"风把星光吹向海面","tr":"Starlight across the sea","w":[
           {"t":6500,"d":450,"x":"风"},{"t":6950,"d":280,"x":"把"},
           {"t":7230,"d":1100,"x":"星光"},{"t":8330,"d":780,"x":"吹向"},{"t":9110,"d":990,"x":"海面"}]},
        {"t":10100,"d":3500,"x":"I hear the morning calling","tr":"我听见清晨的呼唤"},
        {"t":13700,"d":3800,"x":"朝焼けに手を振る","tr":"向朝霞挥手"}
    ]}"#;
    lyrics::build_song_from_lrc(json, 25000).unwrap()
}

#[test]
fn only_verified_upstream_modes_are_registered() {
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    for &(m, name) in VisualMode::ALL {
        assert_eq!(Some(m), VisualMode::named(name));
        assert_eq!(m, VisualMode::from_i32(m as i32));
        assert!(names.insert(name) && ids.insert(m as i32));
    }
    for (i, name) in ["sonnet", "lumiere", "classic", "nebbia"].into_iter().enumerate() {
        assert_eq!(VisualMode::named(name).unwrap() as usize, i);
    }
    assert_eq!(names.len(), 4);

    // Every unported / non-1:1 style must return None so SodaPulse falls back to WebView.
    for unported in [
        "cappella",
        "diorama",
        "partita",
        "still",
        "cadenza",
        "tilt",
        "claddagh",
        "monet",
        "tempera",
        "hanabi",
        "machi",
        "metaphor",
        "fume",
        "pendolo",
        "huajian",
        "cinerama",
        "wavelight",
        "stardrift",
        "not-native",
    ] {
        assert_eq!(
            VisualMode::named(unported),
            None,
            "{unported} must not be registered until 1:1 upstream port is complete"
        );
    }
}

#[test]
fn classic_frames_are_finite_and_smooth_across_seeks_and_intensities() {
    let mut atlas = GlyphAtlas::new();
    let song = fixture();
    let mut quads: Vec<QuadInstance> = Vec::new();
    for (w, h, scale, intensity) in [
        (540.0, 1100.0, 1.0, 1),
        (1000.0, 540.0, 0.85, 0),
        (720.0, 720.0, 1.4, 2),
    ] {
        let options = MotionOptions {
            intensity,
            font_scale: scale,
            ..Default::default()
        };
        for t in [0.6, 1.5, 4.0, 7.6, 8.5, 11.2, 14.5] {
            quads.clear();
            let out = build_classic_frame(&song, t, 0.4, options, w, h, &mut atlas, &mut quads);
            assert!(out.bloom_strength.is_finite());
            assert!(!quads.is_empty(), "classic emitted no glyphs at t={t}");
            assert!(quads.len() < quad::MAX_QUADS);
            for q in &quads {
                assert_eq!(&q.params[1..], &[0.0; 3], "glyph-only quad at t={t}");
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }
}
