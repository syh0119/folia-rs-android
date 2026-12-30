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
                "still" | "machi" | "metaphor" | "tune" => BgMode::Off,
                _ => requested,
            };
            assert_eq!(r.effective_bg_mode(), expected, "{name}");
            assert_eq!(r.bg_mode, requested);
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
    r.stage.tune.tick(1. / 60., r.paused);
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
