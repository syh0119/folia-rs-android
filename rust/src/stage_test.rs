//! Exercise the same frame builder, atlas, swapchain pipeline and subtitle pass as Android.
use crate::{
    fonts::GlyphAtlas,
    lyrics::{LyricSong, build_song_from_lrc},
    modes::{MotionOptions, VisualMode},
    quad::{MAX_QUADS, QuadStage},
    stability::PlaybackClock,
    stage::Stage,
    translation_overlay::TranslationLayer,
    vulkan_test::{fidelity_target, readback_rgba},
};
use folia_core::AudioFrame;

const TEST: &str = include_str!("../tests/lyrics.json");
fn fixture_duration(mode: VisualMode) -> u64 {
    if mode == VisualMode::Tune {
        40_000
    } else {
        25_000
    }
}

fn sample(t: f32) -> AudioFrame {
    let level = (t * 9.).sin() * 85. + 100.;
    AudioFrame {
        power: level,
        bass: level,
        mid: 110.,
        low_mid: level * 0.8,
        treble: 140.,
        vocal: level,
        has_spectrum: true,
        ..AudioFrame::SILENT
    }
}
fn timeline(mode: VisualMode) {
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut stage = Stage::default();
    let mut quads = Vec::new();
    let song = build_song_from_lrc(TEST, fixture_duration(mode)).unwrap();
    for (w, h) in [(896., 512.), (512., 896.), (320., 320.)] {
        let mut peak = 0;
        for i in 0..=600 {
            let t = i as f32 / 30.;
            let color = stage.prepare(
                mode,
                &song,
                t,
                MotionOptions::default(),
                w,
                h,
                &sample(t),
                &mut atlas,
                &mut quads,
            );
            peak = peak.max(quads.len());
            assert!(color.iter().all(|v| v.is_finite()));
            assert!(quads.len() < MAX_QUADS, "stage overflow at {t}");
            assert!(
                bytemuck::cast_slice::<_, f32>(&quads)
                    .iter()
                    .all(|n| n.is_finite())
            );
            assert!(
                quads
                    .iter()
                    .all(|q| q.half_size[0] > 0. && q.half_size[1] > 0.)
            );
        }
        eprintln!("{mode:?} {w}x{h} 601 frames, peak {peak} instances");
        assert!(peak > 5);
    }
}

#[derive(Clone, Copy)]
enum History<'a> {
    Seek,
    Live,
    TuneCase {
        case: &'a serde_json::Value,
        player: bool,
    },
    Tick {
        dt: f32,
        paused: bool,
    },
}

fn readback(mode: VisualMode, name: &str, subtitle: bool, force_fade: bool, require_ink: bool) {
    let (device, queue, example) = fidelity_target();
    let format = example.format();
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quad = QuadStage::new(&device, &sampler, format, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut stage = Stage::default();
    // The upstream reference runs without the optional font-stroke service.
    stage.miro.force_fade = force_fade;
    let mut layer = None;
    let mut quads = Vec::new();
    let duration = fixture_duration(mode);
    let song = build_song_from_lrc(TEST, duration).unwrap();
    let edited = build_song_from_lrc(
        &TEST.replace("星光", "山谷").replace("海面", "湖畔"),
        duration,
    )
    .unwrap();
    for (w, h) in [(896, 512), (512, 896), (320, 320)] {
        if w == h && mode != VisualMode::Tune {
            continue;
        }
        if mode == VisualMode::Tune {
            // The seek/restore baseline needs the same elapsed time, mood and
            // character at every size, regardless of the optional exports.
            stage = Stage::default();
        }
        let dst = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stage-readback"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            format,
            dimension: wgpu::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            view_formats: &[],
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        });
        let view = dst.create_view(&Default::default());
        let mut saw_ink = false;
        let mut capture = |s: &LyricSong,
                           t: f32,
                           translation: bool,
                           audio: AudioFrame,
                           daylight: bool,
                           history: History<'_>| {
            let options = MotionOptions {
                translation,
                daylight,
                ..Default::default()
            };
            if let History::TuneCase { case, player } = history {
                assert!(
                    (0.0..=s.duration).contains(&t),
                    "sample outside track: {case}"
                );
                stage = Stage::default();
                let tuning = serde_json::json!({"tuneTuning":case});
                stage.tune.settings = crate::tune_upstream::Settings::parse(&tuning.to_string());
                let mut clock = PlaybackClock::new(0.);
                let mut previous = 0.;
                let mut advance = |stage: &mut Stage, at: f32| {
                    if !player {
                        return at;
                    }
                    let dt = (at - previous).clamp(0., 0.05);
                    previous = at;
                    let position = clock.advance(dt, s.duration, false);
                    stage.tune.tick(dt, false);
                    position
                };
                for k in 0..(t * 60.).ceil() as i32 {
                    let at = k as f32 / 60.;
                    if at < t {
                        let position = advance(&mut stage, at);
                        stage.prepare(
                            mode,
                            s,
                            position,
                            options,
                            w as f32,
                            h as f32,
                            &sample(at),
                            &mut atlas,
                            &mut quads,
                        );
                    }
                }
                assert_eq!(advance(&mut stage, t), t, "playhead missed {case}");
            }
            if let History::Tick { dt, paused } = history {
                stage.tune.tick(dt, paused);
            }
            if let History::Live = history {
                // Match the history of the upstream WebGL run. Retain the
                // separate cold seeks above for deterministic replay checks.
                stage = Stage::default();
                let frame = t * 60.;
                let start = (frame.floor() as i32 - 360).max(0);
                for k in start + 1..frame.ceil() as i32 {
                    let at = k as f32 / 60.;
                    stage.prepare(
                        mode,
                        s,
                        at,
                        options,
                        w as f32,
                        h as f32,
                        &sample(at),
                        &mut atlas,
                        &mut quads,
                    );
                }
            }
            let [r, g, b] = stage.prepare(
                mode, s, t, options, w as f32, h as f32, &audio, &mut atlas, &mut quads,
            );
            if let History::TuneCase { case, player } = history {
                let suffix = case["name"].as_str().unwrap();
                let dir = std::env::var_os("FOLIA_FRAME_DIR").unwrap();
                let prefix = if player { "tune-player" } else { "tune" };
                let dest = std::path::Path::new(&dir).join(format!("{prefix}-{w}x{h}-{suffix}"));
                stage.tune.dump(&dest);
            }
            saw_ink |= quads.iter().any(|q| q.params[1] == 21.);
            quad.upload_atlas(&queue, &mut atlas);
            let n = quad.prepare(&queue, w as f32, h as f32, &quads);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1. }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quad.draw_swap(&mut pass, n);
            }
            TranslationLayer::append(
                &mut layer, &device, &queue, &mut enc, &view, format, w, h, mode, s, t, options,
                &mut atlas,
            );
            readback_rgba(&device, &queue, &dst, enc)
        };
        let mut draw = |s: &LyricSong, t, translation, audio, daylight| {
            capture(s, t, translation, audio, daylight, History::Seek)
        };
        let t = 8.16;
        let first = draw(&song, t, false, sample(t), false);
        let frozen = draw(&song, t, false, AudioFrame::SILENT, false);
        assert!(first == frozen, "paused {mode:?}");
        let translated = draw(&song, t, true, sample(t), false);
        if subtitle {
            assert!(translated != first, "translation {mode:?}");
        }
        let next = draw(&song, 11.7, false, sample(11.7), false);
        assert!(next != first, "seek {mode:?}");
        let back = draw(&song, t, false, sample(t), false);
        assert!(back == first, "rewind {mode:?}");
        let hot = draw(&edited, t, false, sample(t), false);
        assert!(hot != first, "same-track update {mode:?}");
        let restored = draw(&song, t, false, sample(t), false);
        assert!(restored == first, "restore {mode:?} {w}x{h}");
        let day = draw(&song, t, false, sample(t), true);
        if mode == VisualMode::Miro {
            let mut payload: serde_json::Value = serde_json::from_str(TEST).unwrap();
            payload["miroTuning"] = serde_json::json!({"transparent": true});
            let transparent = build_song_from_lrc(&payload.to_string(), duration).unwrap();
            for (daylight, paper) in [(false, &first), (true, &day)] {
                let overlay = draw(&transparent, t, false, sample(t), daylight);
                // With shared layers off, the strip between the lyric and footer
                // must show only the clear colour, including where the waves were.
                let bg = crate::stage::Palette::new(daylight).bg;
                let [r, g, b] = (bg * 255.).round().to_array().map(|c| c as u8);
                let row = |y: u32| (y * w * 4) as usize;
                let strip = row(h * 7 / 10)..row(h * 8 / 10);
                assert!(
                    overlay[strip.clone()]
                        .chunks_exact(4)
                        .all(|p| p == [r, g, b, 255]),
                    "paper visible in transparent Miro {w}x{h} daylight={daylight}"
                );
                assert!(
                    overlay[strip.clone()] != paper[strip],
                    "paper missing by default"
                );
                assert!(
                    overlay != draw(&transparent, t, true, sample(t), daylight),
                    "transparent Miro lost its subtitle"
                );
                assert!(
                    draw(&song, t, false, sample(t), daylight) == *paper,
                    "failed to restore paper"
                );
            }
        }
        let overview = draw(&song, 18., false, sample(18.), false);
        drop(draw);
        let [first, next, day, overview] =
            if mode == VisualMode::Diorama && std::env::var_os("FOLIA_FRAME_DIR").is_some() {
                let live =
                    [(t, false), (11.7, false), (t, true), (18., false)].map(|(at, daylight)| {
                        capture(&song, at, false, sample(at), daylight, History::Live)
                    });
                assert!(
                    live[0] != first,
                    "continuous audio must change particle motion"
                );
                live
            } else {
                [first, next, day, overview]
            };
        if mode == VisualMode::Tune {
            assert!(day != first, "daylight {w}x{h}");
            let mut clock = PlaybackClock::new(t);
            let mut step = |paused| {
                let dt = 1. / 30.;
                let at = clock.advance(dt, song.duration, paused);
                capture(
                    &song,
                    at,
                    false,
                    sample(at),
                    false,
                    History::Tick { dt, paused },
                )
            };
            let stopped = step(true);
            assert!(step(true) == stopped, "pause {w}x{h}");
            let resumed = step(false);
            assert!(resumed != stopped, "resume {w}x{h}");
            assert!(step(true) == resumed, "pause after resuming {w}x{h}");
            assert!(clock.song_time > t);
        }
        let mut extra = Vec::new();
        if mode == VisualMode::Tune
            && w != h
            && let Some(dir) = std::env::var_os("FOLIA_FRAME_DIR")
        {
            std::fs::create_dir_all(&dir).unwrap();
            let cases: Vec<serde_json::Value> =
                serde_json::from_str(include_str!("../../tools/folia_tune_cases.json")).unwrap();
            for case in &cases {
                let at = case["at"].as_f64().unwrap() as f32;
                let suffix = case["name"].as_str().unwrap();
                for player in [false, true] {
                    let pixels = capture(
                        &song,
                        at,
                        false,
                        sample(at),
                        suffix == "day",
                        History::TuneCase { case, player },
                    );
                    if suffix == "first" {
                        assert!(pixels != first, "scene clock must advance");
                    }
                    let prefix = if player { "tune-player" } else { "tune" };
                    std::fs::write(
                        std::path::Path::new(&dir).join(format!("{prefix}-{w}x{h}-{suffix}.rgba")),
                        pixels,
                    )
                    .unwrap();
                }
                extra.push(suffix.to_owned());
            }
        }
        drop(capture);
        if require_ink {
            assert!(saw_ink, "real stroke mask {mode:?} {w}x{h}");
        }
        let range = |pixels: &[u8]| {
            pixels
                .chunks_exact(4)
                .map(|p| p[0])
                .fold((255u8, 0u8), |(lo, hi), r| (lo.min(r), hi.max(r)))
        };
        let (lo, hi) = range(&first);
        assert!(hi - lo > 40, "flat {mode:?} {lo}..{hi}");
        eprintln!("{name} {w}x{h} R={lo}..{hi}, pause, seek, hot reload OK");
        if let Some(dir) = std::env::var_os("FOLIA_FRAME_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            for (suffix, pixels) in [
                ("first", first),
                ("next", next),
                ("translated", translated),
                ("day", day),
                ("end", overview),
            ] {
                let dest = std::path::Path::new(&dir).join(format!("{name}-{w}x{h}-{suffix}.rgba"));
                if !extra.iter().any(|id| id == suffix) {
                    std::fs::write(dest, pixels).unwrap();
                }
            }
        }
    }
}
#[test]
fn fume_timeline() {
    timeline(VisualMode::Fume);
}
#[test]
#[ignore = "requires Vulkan and fonts"]
fn fume_readback() {
    readback(VisualMode::Fume, "fume", true, false, false);
}

#[test]
fn fume_estimation_and_keyword_boundaries() {
    use crate::stage::{keyword, rgb, words};
    let s = build_song_from_lrc(
        r##"{"wordTimed":true,"lines":[
      {"t":0,"d":1000,"x":"甲乙"},
      {"t":1000,"d":1000,"x":"甲乙","w":[{"t":1000,"d":900,"x":"甲"},{"t":1900,"d":100,"x":"乙"}]},
      {"t":2000,"d":100,"x":"甲，👩‍💻。乙"},
      {"t":3000,"d":1000,"x":"𝄞 go"}],
      "wordColors":[{"word":"甲龥龦","color":"#ff0000"},{"word":"blue Sky","color":"#0000ff"}]}"##,
        5000,
    )
    .unwrap();
    let row = words(&s, 0);
    assert_eq!((row[1].start, row[1].end), (0.45, 0.9));
    assert_eq!(s.source.lines[0].words[1].start, 0.5);
    assert_eq!(words(&s, 1)[1].start, 1.9);
    let row = words(&s, 2);
    assert_eq!(row.len(), 5);
    assert_eq!(row[2].text, "👩‍💻");
    assert_eq!(row[4].end, 2.1);
    assert_eq!(words(&s, 3)[1].start, 3.45);
    let col = |t| keyword(t, &s, rgb(0));
    assert_eq!(col("龥"), rgb(0xff0000));
    assert_eq!(col("龦"), rgb(0));
    assert_eq!(col("sky!"), rgb(0xff));
    assert_eq!(col("  "), rgb(0));
}

#[test]
fn pendolo_timeline() {
    timeline(VisualMode::Pendolo);
}
#[test]
#[ignore = "requires Vulkan and fonts"]
fn pendolo_readback() {
    readback(VisualMode::Pendolo, "pendolo", true, false, false);
}

#[test]
fn miro_timeline() {
    timeline(VisualMode::Miro);
}
#[test]
#[ignore = "requires Vulkan and fonts"]
fn miro_readback() {
    readback(VisualMode::Miro, "miro", true, true, false);
}

#[test]
#[ignore = "requires Vulkan, fonts and embedded stroke medians"]
fn miro_ink_readback() {
    crate::nebbia_upstream::start_stroke_load();
    for _ in 0..500 {
        if crate::nebbia_upstream::stroke_count('光').is_some() {
            readback(VisualMode::Miro, "miro-ink", true, false, true);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("embedded medians did not load for 光");
}

#[test]
fn diorama_timeline() {
    timeline(VisualMode::Diorama);
}
#[test]
#[ignore = "requires Vulkan and fonts"]
fn diorama_readback() {
    readback(VisualMode::Diorama, "diorama", true, false, false);
}

#[test]
fn tune_timeline() {
    timeline(VisualMode::Tune);
}
#[test]
#[ignore = "requires Vulkan and fonts"]
fn tune_readback() {
    readback(VisualMode::Tune, "tune", true, false, false);
}
