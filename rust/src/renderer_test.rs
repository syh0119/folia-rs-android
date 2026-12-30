//! Run the Android renderer's real command handlers without creating a native window.
use super::*;
use folia_core::AudioFrame;

const EMPTY: &str = r#"{"lines":[],"sonnetSeed":"host","tuneTuning":{"scene":"room"}}"#;
const LYRICS: &str = include_str!("../tests/lyrics.json");

fn renderer() -> FoliaRenderer {
    let (_pcm, analyser) = crate::analyser::Analyser::pair();
    FoliaRenderer::new(analyser)
}

#[test]
fn background_policy_preserves_the_host_choice_across_style_switches() {
    let mut r = renderer();
    for requested in [BgMode::Monet, BgMode::Latent, BgMode::Off] {
        r.set_mode(VisualMode::Still);
        r.set_bg_mode(requested);
        for &(mode, name) in VisualMode::ALL {
            r.set_mode(mode);
            let expected = match name {
                "still" | "machi" | "metaphor" | "tune" | "nebbia" | "miro" => BgMode::Off,
                _ => requested,
            };
            assert_eq!(r.effective_bg_mode(), expected, "{name}");
            assert_eq!(r.bg_mode, requested);
        }
    }
}

#[test]
fn miro_background_requires_boolean_true_and_resets_with_the_lyrics() {
    let mut r = renderer();
    let mut payload: serde_json::Value = serde_json::from_str(LYRICS).unwrap();
    payload["miroTuning"] = serde_json::json!({"transparent": true});
    let enabled = payload.to_string();
    let load = |r: &mut FoliaRenderer, source: &str| {
        r.set_lyrics(source, "", "", 8.16, 25_000, false);
        assert!(r.song.is_some());
    };
    let check_paper = |r: &mut FoliaRenderer, expected: bool| {
        draw(r);
        let has = |kind| r.quads_scratch.iter().any(|q| q.params[1] == kind);
        assert!(has(0.), "missing text");
        assert_eq!(has(19.), expected, "paper gradient");
        assert_eq!(has(20.), expected, "paper waves");
    };
    for mode in [BgMode::Latent, BgMode::Monet, BgMode::Off] {
        r.set_bg_mode(mode);
        r.set_mode(VisualMode::Fume);
        load(&mut r, &enabled);
        r.set_mode(VisualMode::Miro);
        assert_eq!(r.effective_bg_mode(), mode);
        check_paper(&mut r, false);
        r.set_mode(VisualMode::Nebbia);
        assert_eq!(r.effective_bg_mode(), BgMode::Off);
        r.set_mode(VisualMode::Miro);
        assert_eq!(r.effective_bg_mode(), mode);
        check_paper(&mut r, false);
        load(&mut r, LYRICS);
        assert_eq!(r.effective_bg_mode(), BgMode::Off);
        check_paper(&mut r, true);
        r.set_mode(VisualMode::Fume);
        assert_eq!(r.effective_bg_mode(), mode);
    }
    r.set_mode(VisualMode::Miro);
    r.set_bg_mode(BgMode::Monet);
    for value in [false.into(), "true".into(), 1.into(), serde_json::Value::Null] {
        payload["miroTuning"]["transparent"] = value;
        load(&mut r, &payload.to_string());
        assert_eq!(r.effective_bg_mode(), BgMode::Off);
        check_paper(&mut r, true);
    }
    load(&mut r, &enabled);
    assert_eq!(r.effective_bg_mode(), BgMode::Monet);
    load(&mut r, "[00:00.00]Back to paper");
    assert_eq!(r.effective_bg_mode(), BgMode::Off);
    check_paper(&mut r, true);
}

#[test]
fn nebbia_background_requires_an_explicit_backdrop_for_each_payload() {
    let mut r = renderer();
    r.set_mode(VisualMode::Nebbia);
    assert_eq!(r.effective_bg_mode(), BgMode::Off);
    for mode in [BgMode::Latent, BgMode::Monet, BgMode::Off] {
        r.set_bg_mode(mode);
        for (behind, expected) in [
            ("backdrop", mode), ("night", BgMode::Off), ("snowNight", BgMode::Off),
            ("aquarium", BgMode::Off), ("unknown", BgMode::Off), ("backdrop", mode),
        ] {
            let payload = serde_json::json!({
                "lines": [{"t": 0, "d": 5000, "x": "test"}],
                "nebbiaTuning": {"behind": behind}
            });
            r.set_lyrics(&payload.to_string(), "", "", 0., 5000, false);
            assert_eq!(r.effective_bg_mode(), expected, "{behind}");
            assert_eq!(r.bg_mode, mode);
        }
        r.set_lyrics(LYRICS, "", "", 0., 25000, false);
        assert_eq!(r.effective_bg_mode(), BgMode::Off);
        r.set_mode(VisualMode::Classic);
        assert_eq!(r.effective_bg_mode(), mode);
        r.set_mode(VisualMode::Nebbia);
    }
}

#[test]
fn placeholder_clears_shared_uploads_but_still_reaches_private_layers() {
    let mut r = renderer();
    r.set_cover_art(vec![31, 29, 46, 254], 1, 1);
    assert!(r.cached_cover.is_some() && r.pending_cover.is_some() && r.pending_cover_hdr.is_some());
    r.set_cover_art(vec![31, 29, 46, 255], 1, 1);
    r.set_bg_mode(BgMode::Off);
    r.set_mode(VisualMode::Classic);
    r.set_bg_mode(BgMode::Monet);
    r.set_mode(VisualMode::Monet);
    assert!(r.cached_cover.is_none() && r.pending_cover.is_none() && r.pending_cover_hdr.is_none());
    for pending in [&r.pending_cover_monet, &r.pending_cover_cappella] {
        let (rgba, w, h) = pending.as_ref().unwrap();
        assert!(crate::modes::is_host_cover_placeholder(rgba, *w, *h));
    }
    r.set_cover_art([31, 29, 46, 255].repeat(4), 2, 2);
    assert!(r.cached_cover.is_some() && r.pending_cover.is_some() && r.pending_cover_hdr.is_some());
}

#[test]
#[ignore = "requires a Vulkan device"]
fn shared_background_placeholder_restores_empty_pixels_on_swap_and_hdr() {
    use crate::vulkan_test::{fidelity_target, readback_rgba};
    let (device, queue, swap) = fidelity_target();
    let hdr = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("background-hdr-readback"),
        size: swap.size(),
        format: wgpu::TextureFormat::Rgba16Float,
        dimension: wgpu::TextureDimension::D2,
        mip_level_count: 1,
        sample_count: 1,
        usage: swap.usage(),
        view_formats: &[],
    });
    let placeholder = [31, 29, 46, 255];
    for dst in [&swap, &hdr] {
        let mut r = renderer();
        let is_hdr = dst.format() == hdr.format();
        let slot = if is_hdr { &mut r.upstream_bg_hdr } else { &mut r.upstream_bg };
        *slot = Some(UpstreamBackgroundsEngine::new(&device, &queue, dst.format()));
        let view = dst.create_view(&Default::default());
        for mode in [BgMode::Latent, BgMode::Monet] {
            for day in [false, true] {
                let draw = |r: &mut FoliaRenderer| {
                    let (bg, pending) = if is_hdr {
                        (&mut r.upstream_bg_hdr, &mut r.pending_cover_hdr)
                    } else {
                        (&mut r.upstream_bg, &mut r.pending_cover)
                    };
                    let bg = bg.as_mut().unwrap();
                    if let Some((rgba, w, h)) = pending.take() {
                        bg.set_cover_art(&device, &queue, &rgba, w, h);
                    }
                    let mut enc = device.create_command_encoder(&Default::default());
                    bg.render(&queue, &mut enc, &view, dst.width(), dst.height(), mode,
                        0., &AudioFrame::SILENT, true, day);
                    readback_rgba(&device, &queue, dst, enc)
                };
                let empty = draw(&mut r);
                let bytes = dst.format().block_copy_size(None).unwrap() as usize;
                if mode == BgMode::Monet {
                    assert!(empty.chunks_exact(bytes).any(|p| p != &empty[..bytes]), "missing Monet gradient");
                    // Daylight uses the same accent with or without artwork. A transparent
                    // poster exposes the gradient and readability overlay in the cover shader.
                    if day {
                        r.set_cover_art(vec![240, 30, 18, 0], 1, 1);
                        assert!(empty == draw(&mut r), "Monet gradient differs between pipelines");
                    }
                }
                r.set_cover_art(vec![240, 30, 18, 255], 1, 1);
                let art = draw(&mut r);
                assert!(art != empty, "valid 1x1 cover was ignored");
                r.set_cover_art(placeholder.to_vec(), 1, 1);
                let cleared = draw(&mut r);
                let changed = empty.chunks_exact(bytes).zip(cleared.chunks_exact(bytes))
                    .filter(|(a, b)| a != b).count();
                eprintln!("{:?} {mode:?} day={day} cleared vs empty: {changed}/{}", dst.format(), dst.width() * dst.height());
                assert_eq!(changed, 0);
                r.set_cover_art(vec![240, 30, 18, 255], 1, 1);
                assert!(art == draw(&mut r), "cover did not return after clearing");
                // A direct engine upload must also respect the sentinel.
                for bg in [&mut r.upstream_bg, &mut r.upstream_bg_hdr].into_iter().flatten() {
                    bg.set_cover_art(&device, &queue, &placeholder, 1, 1);
                }
                assert!(empty == draw(&mut r), "direct clear retained artwork");
            }
        }
    }
}

#[test]
fn tune_instrumental_load_order() {
    for first in [true, false] {
        for playing in [true, false] {
            let mut r = renderer();
            if first {
                r.set_mode(VisualMode::Tune);
            }
            r.set_lyrics(EMPTY, "", "", 8.16, 25_000, playing);
            if !first {
                assert_eq!(r.song_duration(), 0.);
                r.set_mode(VisualMode::Tune);
            }
            assert_eq!(r.song_duration(), 25.);
            assert_eq!(r.song_time(), 8.16, "mode first={first}");
            assert_eq!(r.paused, !playing);
            let song = r.tune_instrumental.as_ref().unwrap();
            assert!(song.source.lines.is_empty() && song.lines.is_empty());
            assert_eq!(song.sonnet_seed.as_deref(), Some("host"));
        }
    }
}

#[test]
fn tune_instrumental_sync_while_inactive() {
    let mut r = renderer();
    r.set_lyrics(EMPTY, "", "", 8.16, 25_000, false);
    r.sync_playback(8.2, true);
    r.set_mode(VisualMode::Tune);
    assert_eq!((r.song_time(), r.paused), (8.2, false));
    r.clock.advance(0.04, 25., false);
    let progress = r.song_time();
    r.set_mode(VisualMode::Diorama);
    assert_eq!((r.song_time(), r.paused), (progress, false));
    r.set_mode(VisualMode::Fume);
    assert_eq!((r.song_duration(), r.song_time(), r.paused), (0., 0., true));
    r.set_paused(true);
    r.set_mode(VisualMode::Tune);
    assert_eq!((r.song_time(), r.paused), (progress, true));
    r.set_mode(VisualMode::Fume);
    r.sync_playback(30., false);
    r.set_mode(VisualMode::Tune);
    assert_eq!(
        (r.song_duration(), r.song_time(), r.paused),
        (25., 25., true)
    );
    for (source, duration) in [("{}", 25_000), ("{bad", 25_000), (EMPTY, 0)] {
        r.set_lyrics(source, "", "", 1., duration, true);
        r.sync_playback(10., true);
        r.set_mode(VisualMode::Fume);
        r.set_mode(VisualMode::Tune);
        assert_eq!((r.song_duration(), r.song_time(), r.paused), (0., 0., true));
    }
}

#[test]
fn tune_short_instrumental_clamps_sync_and_playback_to_host_duration() {
    let mut r = renderer();
    r.set_lyrics(EMPTY, "", "", 0.1, 120, true);
    r.set_mode(VisualMode::Tune);
    assert_eq!(r.clock.advance(0.05, r.song_duration(), false), 0.12);
    r.sync_playback(0.4, false);
    assert_eq!((r.song_time(), r.paused), (0.12, true));
}

fn draw(r: &mut FoliaRenderer) {
    let song = r.song.as_ref().or(r.tune_instrumental.as_ref()).unwrap();
    if r.mode == VisualMode::Tune {
        r.stage.tune.tick(1. / 60., r.paused);
    }
    r.stage.prepare(
        r.mode,
        song,
        r.song_time(),
        r.options,
        896.,
        512.,
        &AudioFrame::SILENT,
        &mut r.atlas,
        &mut r.quads_scratch,
    );
}

#[test]
fn tune_first_frame_after_repeated_switches() {
    for source in [EMPTY, LYRICS] {
        let mut r = renderer();
        r.set_mode(VisualMode::Tune);
        r.set_lyrics(source, "", "", 8.16, 25_000, false);
        let epoch = r.atlas.epoch;
        for entry in 1..=24 {
            r.set_mode(VisualMode::Fume);
            r.set_mode(VisualMode::Tune);
            for frame in 1..=2 {
                draw(&mut r);
                assert_eq!(
                    r.atlas.epoch, epoch,
                    "unnecessary atlas eviction on entry {entry}"
                );
                let count = |kind| {
                    r.quads_scratch
                        .iter()
                        .filter(|q| q.params[1] == kind)
                        .count()
                };
                assert_eq!(
                    (count(25.), count(26.)),
                    (1, 1),
                    "entry {entry}, frame {frame}"
                );
                assert_eq!(count(27.) != 0, source == LYRICS);
            }
        }
    }
}

#[test]
fn tune_rebuilds_the_entire_pass_if_only_the_banner_overflows() {
    let mut r = renderer();
    r.set_mode(VisualMode::Tune);
    r.set_lyrics(EMPTY, "", "", 8.16, 25_000, false);
    draw(&mut r);
    let epoch = r.atlas.epoch;
    // Keep the existing scene allocation, then leave less than a glyph row.
    r.atlas
        .bitmap_region(2038, 1775, &vec![0; 2038 * 1775])
        .unwrap();
    r.set_lyrics(LYRICS, "", "", 8.16, 25_000, false);
    draw(&mut r);
    assert_eq!(r.atlas.epoch, epoch + 1);
    let first = r.quads_scratch.clone();
    assert!(first.iter().any(|q| q.params[1] == 27.));
    draw(&mut r);
    assert_eq!(r.atlas.epoch, epoch + 1);
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&first),
        bytemuck::cast_slice::<_, u8>(&r.quads_scratch)
    );
}

#[test]
fn tune_recovers_from_a_full_atlas_before_drawing() {
    let mut r = renderer();
    r.set_mode(VisualMode::Tune);
    r.set_lyrics(LYRICS, "", "", 8.16, 25_000, false);
    r.atlas
        .bitmap_region(1800, 1850, &vec![0; 1800 * 1850])
        .unwrap();
    let epoch = r.atlas.epoch;
    draw(&mut r);
    assert_ne!(r.atlas.epoch, epoch);
    let first = r.quads_scratch.clone();
    for kind in [25., 26., 27.] {
        assert!(first.iter().any(|q| q.params[1] == kind));
    }
    r.atlas.clear();
    draw(&mut r);
    assert_eq!(
        bytemuck::cast_slice::<_, u8>(&first),
        bytemuck::cast_slice::<_, u8>(&r.quads_scratch)
    );
}
