//! Registry, layout and Vulkan readback regressions; rendering is not proof of upstream pixel parity.
//! Run with: cargo test --test styles --target x86_64-pc-windows-msvc
#![allow(dead_code)]

#[path = "../src/cadenza_upstream.rs"]
mod cadenza_upstream;
#[path = "../src/cappella_upstream/mod.rs"]
mod cappella_upstream;
#[path = "../src/claddagh_upstream.rs"]
mod claddagh_upstream;
#[path = "../src/fonts.rs"]
mod fonts;
#[path = "../src/classic.rs"]
mod classic;
#[path = "../src/lumiere_upstream/core.rs"]
pub mod classic_core;
mod lumiere_upstream { pub use crate::classic_core as core; }
#[path = "../src/hanabi_upstream/mod.rs"]
mod hanabi_upstream;
#[path = "../src/lyrics.rs"]
mod lyrics;
#[path = "../src/machi_upstream/mod.rs"]
mod machi_upstream;
#[path = "../src/metaphor_upstream/mod.rs"]
mod metaphor_upstream;
#[path = "../src/modes.rs"]
mod modes;
#[path = "../src/monet_portrait.rs"]
mod monet_portrait;
#[path = "../src/monet_upstream.rs"]
mod monet_upstream;
#[path = "../src/partita_upstream.rs"]
mod partita_upstream;
#[path = "../src/quad.rs"]
mod quad;
#[path = "../src/shaders.rs"]
mod shaders;
#[path = "../src/still_upstream.rs"]
mod still_upstream;
#[path = "../src/tempera_upstream/mod.rs"]
mod tempera_upstream;
#[path = "../src/tilt_upstream.rs"]
mod tilt_upstream;
#[path = "../src/upstream_glow.rs"]
mod upstream_glow;

use cadenza_upstream::{CadenzaCache, Status, Timing, WordMotion, char_glow, motion as cadenza_motion, status as cadenza_status, timing_of};
use claddagh_upstream::{BandSpring, CladdaghCache, Mark, adjust as claddagh_adjust, ring_angle, unit as claddagh_unit, visual_length};
use fonts::GlyphAtlas;
use classic::build_classic_frame;
use modes::{MotionOptions, VisualMode};
use monet_portrait::MonetPortraitStage;
use monet_upstream::{
    AudioStyle, MonetCache, MonetTuning, PortraitSource, PortraitStyle, SCALE_DAMPING, SCALE_MASS,
    SCALE_STIFFNESS, SCROLL_DAMPING, SCROLL_MASS, SCROLL_STIFFNESS, compute_layout,
    sample_spectrum_profile, spring_mass, tone_for,
};
use partita_upstream::PartitaCache;
use quad::QuadInstance;
use still_upstream::{StillCache, current_index};
use tilt_upstream::{TiltCache, TiltColorScheme, char_pulse, line_count, visible_row_count};
use std::collections::HashSet;

fn fixture() -> lyrics::LyricSong {
    let json = include_str!("lyrics.json");
    lyrics::build_song_from_lrc(json, 25000).unwrap()
}

#[test]
fn only_native_modes_are_registered() {
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    for &(m, name) in VisualMode::ALL {
        assert_eq!(Some(m), VisualMode::named(name));
        assert_eq!(m, VisualMode::from_i32(m as i32));
        assert!(names.insert(name) && ids.insert(m as i32));
    }
    for (i, name) in [
        "sonnet", "lumiere", "classic", "nebbia", "still", "partita", "tilt", "cadenza",
        "claddagh", "monet", "tempera", "hanabi", "machi", "metaphor", "cappella",
        "fume",
        "pendolo",
        "miro",
        "diorama",
        "tune",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(VisualMode::named(name).unwrap() as usize, i);
    }
    assert_eq!(names.len(), 20);

    // Every unported / non-1:1 style must return None so SodaPulse falls back to WebView.
    for unported in [
        "huajian",
        "cinerama",
        "wavelight",
        "stardrift",
        "not-native",
    ] {
        assert_eq!(
            VisualMode::named(unported),
            None,
            "{unported} must not be registered until a native path exists"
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
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }
}

#[test]
fn still_upstream_matches_spec_caches_within_line_and_has_zero_jitter() {
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let mut cache = StillCache::default();

    // Upstream current_index: before first line starts -> Some(0), mid-song -> exact active line.
    assert_eq!(current_index(&song.source, 0.0), Some(0));
    assert_eq!(current_index(&song.source, 8.16), Some(2));
    assert_eq!(current_index(&song.source, 11.70), Some(3));
    assert_eq!(current_index(&song.source, 20.0), Some(4));

    let night = MotionOptions::default();
    let (q0, bg_night) = cache.prepare(&song, 8.16, night, 512.0, 896.0, &mut atlas);
    assert!((bg_night[0] - 9.0 / 255.0).abs() < 1e-6);
    // First quad is the full-screen analytical elliptical vignette (kind=6, alpha=0.65).
    assert_eq!(q0[0].params[1], 6.0);
    assert!((q0[0].color[3] - 0.65).abs() < 1e-6);
    assert!(q0.len() > 12, "still must emit vignette + prev/cur/next + translations");

    // Verify alpha tiers match upstream: current text=1.0, current sub=0.8, surrounding=0.3.
    let has_alpha = |target: f32| {
        q0[1..]
            .iter()
            .any(|q| (q.color[3] - target).abs() < 1e-4)
    };
    assert!(has_alpha(1.0), "missing current lyric alpha 1.0");
    assert!(has_alpha(0.8), "missing current translation alpha 0.8");
    assert!(has_alpha(0.3), "missing surrounding line alpha 0.3");
    let snapshot: Vec<u8> = bytemuck::cast_slice(q0).to_vec();
    assert_eq!(cache.builds, 1);
    assert_eq!(cache.hits, 0);

    // Continuous 60fps frames within the same lyric line must hit cache and be bit-identical (zero jitter).
    for step in 1..=60 {
        let t = 6.6 + step as f32 * (1.0 / 60.0);
        let (q, _) = cache.prepare(&song, t, night, 512.0, 896.0, &mut atlas);
        assert_eq!(bytemuck::cast_slice::<QuadInstance, u8>(q), snapshot.as_slice());
    }
    assert_eq!(cache.builds, 1);
    assert_eq!(cache.hits, 60);

    // Seeking to next line rebuilds cleanly and produces a different frame.
    let (q_next, _) = cache.prepare(&song, 11.70, night, 512.0, 896.0, &mut atlas);
    assert_ne!(bytemuck::cast_slice::<QuadInstance, u8>(q_next), snapshot.as_slice());
    assert_eq!(cache.builds, 2);

    // Daylight mode: background #f5f5f4, vignette alpha 0.30, and hiding translation removes 0.80 tier.
    let day_no_tr = MotionOptions {
        daylight: true,
        translation: false,
        ..Default::default()
    };
    let (q_day, bg_day) = cache.prepare(&song, 8.16, day_no_tr, 896.0, 512.0, &mut atlas);
    assert!((bg_day[0] - 245.0 / 255.0).abs() < 1e-6);
    assert!((q_day[0].color[3] - 0.30).abs() < 1e-6);
    assert!(
        !q_day[1..].iter().any(|q| (q.color[3] - 0.8).abs() < 1e-4),
        "translation must be hidden when options.translation=false"
    );
    for q in q_day {
        for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
            assert!(n.is_finite(), "non-finite still quad: {q:?}");
        }
        assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
    }
}

#[test]
fn still_vulkan_offscreen_render_verifies_vignette_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())).ok()
    else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = StillCache::default();
    let song = fixture();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("still_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("still_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let (q, bg) = cache.prepare(&song, t, opts, width as f32, height as f32, &mut atlas);
            quads_stage.upload_atlas(&queue, &mut atlas);
            let n = quads_stage.prepare(&queue, width as f32, height as f32, q);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap(&mut pass, n);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let out = slice.get_mapped_range().to_vec();
            readback.unmap();
            out
        };

        let f1 = render_bytes(8.16, MotionOptions::default());
        let f2 = render_bytes(11.70, MotionOptions::default());
        assert_ne!(f1, f2, "still must update on lyric seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 180)
            .count();
        assert!(lit > 100, "still night frame looks blank ({width}x{height}): lit={lit}");

        // Daylight mode: corner darkened by ~30% vignette relative to #f5f5f4 (~245 -> ~172).
        let day = render_bytes(
            8.16,
            MotionOptions {
                daylight: true,
                ..Default::default()
            },
        );
        let corner_r = day[0];
        assert!(
            (155..=190).contains(&corner_r),
            "expected daylight corner vignette ~172, got {corner_r}"
        );
        let dark_ink = day
            .chunks_exact(4)
            .filter(|px| px[0] < 80 && px[1] < 80 && px[2] < 80)
            .count();
        assert!(dark_ink > 100, "still daylight ink missing ({width}x{height}): dark_ink={dark_ink}");
    }
}


#[test]
fn centered_glyphs_use_the_font_baseline_at_each_device_scale() {
    use fonts::FontStyleKind;
    use upstream_glow::{Transform2D, emit_word_quads_sheared};
    let mut atlas = GlyphAtlas::for_migrated_styles();
    for (text, size, style, factor) in [
        ("H", 20., FontStyleKind::SansBold, 1.),
        ("g", 64., FontStyleKind::SerifRegular, 1.),
        ("星", 80., FontStyleKind::SansBold, 2.),
    ] {
        let glyph = atlas.get_or_rasterize(text, size * factor, style);
        assert!(glyph.baseline > 0.0 && glyph.height > 0.0);
        let unit = size / glyph.bucket_px;
        let x = (glyph.left + (glyph.width - glyph.advance) * 0.5) * unit;
        let y = (glyph.baseline - glyph.top + glyph.height * 0.5) * unit;
        let transform = Transform2D::IDENTITY.translate(220., 130.).rotate(0.4);
        let mut quads = Vec::new();
        emit_word_quads_sheared(&mut quads, &mut atlas, text, size, style,
            transform, factor, [1.; 4], 0.25);
        assert_eq!(quads.len(), 1);
        let (px, py) = transform.apply_point(x - y * 0.25, y);
        assert!((quads[0].center[0] / factor - px).abs() < 0.001);
        assert!((quads[0].center[1] / factor - py).abs() < 0.001);
        // The shaped text path places its own baseline and must not add it twice.
        let shape = atlas.classic_word(text, fonts::classic::TextStyle {
            serif: style == FontStyleKind::SerifRegular, bold: style == FontStyleKind::SansBold, rtl: false,
        });
        let from_run = shape.baseline / fonts::classic::EM;
        assert!((glyph.baseline / glyph.bucket_px - from_run).abs() < 0.03);
        assert_eq!(atlas.classic_glyph(shape.glyphs[0].cache_key).unwrap().baseline, 0.0);
    }
}

#[test]
fn partita_upstream_matches_spec_guides_springs_and_overlap_fit() {
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let mut cache = PartitaCache::default();
    let mut quads = Vec::new();

    // Verify all 3 intensities, portrait & landscape, daylight & avoid_overlap modes produce finite quads.
    for (w, h, intensity, daylight, avoid_overlap) in [
        (512.0, 896.0, 0, false, false),
        (512.0, 896.0, 1, false, false),
        (896.0, 512.0, 2, true, true),
    ] {
        cache.tuning.avoid_overlap = avoid_overlap;
        let opts = MotionOptions {
            intensity,
            daylight,
            ..Default::default()
        };
        for t in [1.2, 4.5, 8.16, 11.70, 14.8] {
            let bg = cache.build_frame(&song, t, opts, w, h, &mut atlas, &mut quads);
            assert!(bg.iter().all(|c| c.is_finite()));
            assert!(!quads.is_empty(), "partita emitted no quads at t={t}");
            // Must emit both corner guide line segments (kind=1) and glyphs (kind=0).
            let guides = quads.iter().filter(|q| q.params[1] == 1.0).count();
            let glyphs = quads.iter().filter(|q| q.params[1] == 0.0).count();
            assert!(guides >= 2, "partita missing corner guide lines at t={t}");
            assert!(glyphs >= 4, "partita missing lyric glyphs at t={t}");
            for q in &quads {
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite partita quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }

    // Continuous 60fps check: smooth progression without sudden NaN/explosion or synthetic beat jump.
    cache.tuning.avoid_overlap = false;
    let opts = MotionOptions::default();
    let mut prev_count = 0usize;
    for step in 0..90 {
        let t = 6.55 + step as f32 * (1.0 / 60.0);
        cache.build_frame(&song, t, opts, 512.0, 896.0, &mut atlas, &mut quads);
        assert!(!quads.is_empty());
        assert!(quads.len() < quad::MAX_QUADS);
        prev_count = prev_count.max(quads.len());
    }
    assert!(prev_count > 10);
}

#[test]
fn partita_vulkan_offscreen_render_verifies_orientations_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())).ok()
    else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage =
        quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = PartitaCache::default();
    let mut quads = Vec::new();
    let song = fixture();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("partita_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("partita_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let bg = cache.build_frame(
                &song,
                t,
                opts,
                width as f32,
                height as f32,
                &mut atlas,
                &mut quads,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let n = quads_stage.prepare(&queue, width as f32, height as f32, &quads);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap(&mut pass, n);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let out = slice.get_mapped_range().to_vec();
            readback.unmap();
            out
        };

        let f1 = render_bytes(8.16, MotionOptions::default());
        let f2 = render_bytes(11.70, MotionOptions::default());
        assert_ne!(f1, f2, "partita must update on seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 140)
            .count();
        assert!(lit > 100, "partita frame looks blank ({width}x{height}): lit={lit}");
    }
}

#[test]
fn tilt_upstream_matches_spec_arrangement_pulse_and_synthetic_shear() {
    // 1. Upstream char_pulse: 0 before start, sin(pi/2)=1 at midpoint, 0.25 afterglow floor.
    assert_eq!(char_pulse(0.9, 1.0, 1.4), 0.0);
    assert!((char_pulse(1.2, 1.0, 1.4) - 1.0).abs() < 1e-6);
    assert!((char_pulse(3.0, 1.0, 1.4) - 0.25).abs() < 1e-6);
    // 2. Upstream line_count stays in 1..=4.
    for len in [2, 8, 20, 48] {
        let rows = line_count(len, 6.5, 0.75);
        assert!((1..=4).contains(&rows));
    }
    // 3. Row reveal lead is 0.25s before segment start.
    assert_eq!(visible_row_count(&[1.0, 2.0], 0.8, 0.5, 3.0), 1);
    assert_eq!(visible_row_count(&[1.0, 2.0], 1.76, 0.5, 3.0), 2);
    assert_eq!(visible_row_count(&[1.0, 2.0], 3.5, 0.5, 3.0), 0);

    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let mut cache = TiltCache::default();
    // Force tilt_style_probability = 1.0 on one pass to guarantee slanted shear quads are exercised.
    cache.tuning.tilt_style_probability = 1.0;
    let mut quads = Vec::new();

    for (w, h, daylight, scheme) in [
        (512.0, 896.0, false, TiltColorScheme::Default),
        (896.0, 512.0, true, TiltColorScheme::Swap),
    ] {
        cache.tuning.color_scheme = scheme;
        let opts = MotionOptions {
            daylight,
            ..Default::default()
        };
        for t in [1.2, 4.5, 8.16, 11.70, 14.8] {
            let bg = cache.build_frame(&song, t, opts, w, h, &mut atlas, &mut quads);
            assert!(bg.iter().all(|c| c.is_finite()));
            assert!(!quads.is_empty(), "tilt emitted no quads at t={t}");
            let sheared = quads.iter().filter(|q| q.params[2] > 0.2).count();
            assert!(sheared > 0, "tilt missing 14deg synthetic italic shear quads at t={t}");
            for q in &quads {
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite tilt quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }
}

#[test]
fn tilt_vulkan_offscreen_render_verifies_orientations_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())).ok()
    else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = TiltCache::default();
    cache.tuning.tilt_style_probability = 1.0;
    let mut quads = Vec::new();
    let song = fixture();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tilt_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tilt_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let bg = cache.build_frame(&song, t, opts, width as f32, height as f32, &mut atlas, &mut quads);
            quads_stage.upload_atlas(&queue, &mut atlas);
            let n = quads_stage.prepare(&queue, width as f32, height as f32, &quads);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap(&mut pass, n);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let out = slice.get_mapped_range().to_vec();
            readback.unmap();
            out
        };

        let f1 = render_bytes(8.16, MotionOptions::default());
        let f2 = render_bytes(11.70, MotionOptions::default());
        assert_ne!(f1, f2, "tilt must update on seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 140)
            .count();
        assert!(lit > 100, "tilt frame looks blank ({width}x{height}): lit={lit}");
    }
}

#[test]
fn cadenza_upstream_matches_spec_envelopes_collision_and_seek() {
    let song = fixture();
    let line = &song.source.lines[2]; // 6.5..10.1s with 5 timed words
    let timing: Timing = timing_of(line);
    assert_eq!(cadenza_status(6.6, &timing, 7.23, 8.33), Status::Waiting);
    assert_eq!(cadenza_status(7.10, &timing, 7.23, 8.33), Status::Active); // 0.18s normal lookahead
    assert_eq!(cadenza_status(8.50, &timing, 7.23, 8.33), Status::Passed);

    // Closed-form chase smoothly converges without discontinuity.
    let wm = WordMotion {
        scale: 1.46,
        passed_rotate: 4.5,
        drift_x: 6.0,
        drift_y: -3.0,
        start: 7.23,
        end: 8.33,
        line_start: line.start,
        motion_amount: 1.0,
    };
    let waiting_pose = cadenza_motion(&wm, 6.7, &timing, folia_core::AnimationIntensity::Normal);
    let active_pose = cadenza_motion(&wm, 7.6, &timing, folia_core::AnimationIntensity::Normal);
    let passed_pose = cadenza_motion(&wm, 9.2, &timing, folia_core::AnimationIntensity::Normal);
    assert!(active_pose.alpha > waiting_pose.alpha);
    assert!(active_pose.scale > waiting_pose.scale);
    assert!(active_pose.glow > 0.5);
    assert!(passed_pose.drift_x.abs() > 0.0);
    assert!((0.0..=1.0).contains(&char_glow(7.4, 8.33, 7.23, 7.7)));

    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = CadenzaCache::default();
    let mut quads = Vec::new();
    for (w, h, intensity, daylight, motion_mul) in [
        (512.0, 896.0, 0, false, 0.0),
        (512.0, 896.0, 1, false, 1.0),
        (896.0, 512.0, 2, true, 1.0),
    ] {
        let opts = MotionOptions {
            intensity,
            daylight,
            motion: motion_mul,
            ..Default::default()
        };
        for t in [1.2, 4.5, 8.16, 11.70, 14.8] {
            let bg = cache.build_frame(&song, t, 1.0 / 60.0, false, 0.45, opts, w, h, &mut atlas, &mut quads);
            assert!(bg.iter().all(|c| c.is_finite()));
            assert!(!quads.is_empty(), "cadenza emitted no quads at t={t}");
            for q in &quads {
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite cadenza quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }

    // Before first line starts (0.1s), active_line is None -> emits 0 quads cleanly.
    let _ = cache.build_frame(&song, 0.1, 1.0 / 60.0, false, 0.0, MotionOptions::default(), 512.0, 896.0, &mut atlas, &mut quads);
    assert!(quads.is_empty());

    // Continuous 60fps progression check.
    let opts = MotionOptions::default();
    for step in 0..90 {
        let t = 6.55 + step as f32 * (1.0 / 60.0);
        cache.build_frame(&song, t, 1.0 / 60.0, false, 0.35, opts, 512.0, 896.0, &mut atlas, &mut quads);
        assert!(!quads.is_empty());
        assert!(quads.len() < quad::MAX_QUADS);
    }
}

#[test]
fn cadenza_vulkan_offscreen_render_verifies_orientations_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())).ok()
    else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = CadenzaCache::default();
    let mut quads = Vec::new();
    let song = fixture();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cadenza_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cadenza_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let bg = cache.build_frame(
                &song,
                t,
                1.0 / 60.0,
                false,
                0.4,
                opts,
                width as f32,
                height as f32,
                &mut atlas,
                &mut quads,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let n = quads_stage.prepare(&queue, width as f32, height as f32, &quads);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap(&mut pass, n);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let out = slice.get_mapped_range().to_vec();
            readback.unmap();
            out
        };

        let f1 = render_bytes(8.16, MotionOptions::default());
        let f2 = render_bytes(11.70, MotionOptions::default());
        assert_ne!(f1, f2, "cadenza must update on seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 140)
            .count();
        assert!(lit > 100, "cadenza frame looks blank ({width}x{height}): lit={lit}");
    }
}

#[test]
fn claddagh_upstream_matches_spec_ring_springs_axis_and_seek() {
    // Timeline adjustment borrows from neighbors so zero-duration gaps get at least 60ms.
    let mut marks = vec![
        Mark { text: "a".into(), start: 1.0, end: 1.5 },
        Mark { text: " ".into(), start: 1.5, end: 1.5 },
        Mark { text: "b".into(), start: 1.5, end: 2.0 },
    ];
    claddagh_adjust(&mut marks, 1.0, 2.0);
    assert!((marks[1].end - marks[1].start) >= 0.059);
    assert!((marks[0].end - marks[0].start) >= 0.04);
    assert!((marks[2].end - marks[2].start) >= 0.04);

    // Visual length rule: CJK=1.0, Latin/space=0.5.
    assert!((visual_length("星光ab") - 3.0).abs() < 1e-6);

    // BandSpring matches underdamped step and unit clamping.
    let mut spring = BandSpring::new(150.0, 25.0);
    for _ in 0..90 {
        spring.step(200.0, 1.0 / 60.0);
    }
    assert!((claddagh_unit(spring.value()) - (200.0 / 255.0)).abs() < 0.03);
    assert_eq!(claddagh_unit(f32::NAN), 0.0);

    let mut song = fixture();
    song.source.lines[2].is_chorus = true;
    assert_eq!(ring_angle(&song.source.lines, 0.0), 0.0);
    assert!(ring_angle(&song.source.lines, 7.5) > std::f64::consts::PI);

    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = CladdaghCache::default();
    let mut quads = Vec::new();
    let active_audio = folia_core::AudioFrame {
        power: 160.0,
        bass: 185.0,
        vocal: 150.0,
        has_spectrum: true,
        ..folia_core::AudioFrame::SILENT
    };

    for (w, h, intensity, daylight, show_trans) in [
        (512.0, 896.0, 0, false, false),
        (512.0, 896.0, 1, false, true),
        (896.0, 512.0, 2, true, true),
    ] {
        cache.tuning.show_translation = show_trans;
        let opts = MotionOptions {
            intensity,
            daylight,
            translation: true,
            ..Default::default()
        };
        for t in [1.2, 4.5, 7.8, 11.70, 14.8] {
            let bg = cache.build_frame(
                &song,
                t,
                1.0 / 60.0,
                &active_audio,
                false,
                opts,
                w,
                h,
                &mut atlas,
                &mut quads,
            );
            assert!(bg.iter().all(|c| c.is_finite()));
            assert!(!quads.is_empty(), "claddagh emitted no quads at t={t}");
            // Must emit linear-gradient center axis (kind=7) and rotated/blurred glyphs (kind=0).
            assert!(quads.iter().any(|q| (q.params[1] - 7.0).abs() < 1e-4));
            assert!(quads.iter().any(|q| (q.params[1] - 0.0).abs() < 1e-4));
            for q in &quads {
                for n in bytemuck::cast_slice::<QuadInstance, f32>(std::slice::from_ref(q)) {
                    assert!(n.is_finite(), "non-finite claddagh quad at t={t}: {q:?}");
                }
                assert!(q.half_size[0] > 0.0 && q.half_size[1] > 0.0);
            }
        }
    }

    // Continuous 60fps check stays well within MAX_QUADS and smoothly animates.
    cache.tuning.show_translation = true;
    let opts = MotionOptions::default();
    for step in 0..90 {
        let t = 6.55 + step as f32 * (1.0 / 60.0);
        cache.build_frame(
            &song,
            t,
            1.0 / 60.0,
            &active_audio,
            false,
            opts,
            512.0,
            896.0,
            &mut atlas,
            &mut quads,
        );
        assert!(!quads.is_empty());
        assert!(quads.len() < quad::MAX_QUADS, "quad overflow: {}", quads.len());
    }
}

#[test]
fn claddagh_vulkan_offscreen_render_verifies_orientations_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())).ok()
    else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    }))
    .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = CladdaghCache::default();
    let mut quads = Vec::new();
    let song = fixture();
    let audio = folia_core::AudioFrame {
        power: 150.0,
        bass: 170.0,
        vocal: 140.0,
        has_spectrum: true,
        ..folia_core::AudioFrame::SILENT
    };

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("claddagh_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("claddagh_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let bg = cache.build_frame(
                &song,
                t,
                1.0 / 60.0,
                &audio,
                false,
                opts,
                width as f32,
                height as f32,
                &mut atlas,
                &mut quads,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let n = quads_stage.prepare(&queue, width as f32, height as f32, &quads);
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: bg[0],
                                g: bg[1],
                                b: bg[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap(&mut pass, n);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let out = slice.get_mapped_range().to_vec();
            readback.unmap();
            out
        };

        let f1 = render_bytes(8.16, MotionOptions::default());
        let f2 = render_bytes(11.70, MotionOptions::default());
        assert_ne!(f1, f2, "claddagh must update on seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 140)
            .count();
        assert!(lit > 100, "claddagh frame looks blank ({width}x{height}): lit={lit}");
    }
}

#[test]
fn monet_upstream_matches_spec_layout_springs_spectrum_and_seek() {
    let tuning = MonetTuning::default();
    assert!((tuning.font_scale - 1.2).abs() < 1e-6);
    assert!(!tuning.mirror_layout);
    assert!(tuning.keyword_coloring_enabled);
    assert_eq!(tuning.portrait_source, PortraitSource::Cover);
    assert_eq!(tuning.portrait_style, PortraitStyle::Square);
    assert_eq!(tuning.audio_style, AudioStyle::Bar);

    let narrow = compute_layout(512.0, 896.0, tuning, 1.0, true);
    assert!(!narrow.shows_portrait);
    assert!(narrow.rail.w > 400.0);

    let wide_sq = compute_layout(1280.0, 720.0, tuning, 1.0, true);
    assert!(wide_sq.shows_portrait);
    assert!(wide_sq.show_hanger);
    assert!((wide_sq.portrait_frame.w - wide_sq.portrait_frame.h).abs() < 0.01);
    assert!(wide_sq.portrait_frame.x > wide_sq.rail.x + wide_sq.rail.w);

    let mut rect_tuning = tuning;
    rect_tuning.portrait_style = PortraitStyle::Rectangular;
    let wide_rect = compute_layout(1280.0, 720.0, rect_tuning, 1.0, true);
    assert!((wide_rect.portrait_frame.h / wide_rect.portrait_frame.w - 1.351_351_4).abs() < 0.01);
    assert!((wide_rect.portrait_frame.w - wide_rect.portrait_inner.w - 14.0).abs() < 0.01);

    let mut mirrored_tuning = tuning;
    mirrored_tuning.mirror_layout = true;
    let wide_mir = compute_layout(1280.0, 720.0, mirrored_tuning, 1.0, true);
    assert!(wide_mir.mirrored);
    assert!(wide_mir.portrait_frame.x < wide_mir.rail.x);

    // Mass-spring stability & exact convergence with zero oscillation blow-up.
    let s0 = spring_mass(0.0, 100.0, 0.0, SCROLL_STIFFNESS, SCROLL_DAMPING, SCROLL_MASS);
    let s_mid = spring_mass(0.0, 100.0, 0.18, SCROLL_STIFFNESS, SCROLL_DAMPING, SCROLL_MASS);
    let s_settled = spring_mass(0.0, 100.0, 3.0, SCROLL_STIFFNESS, SCROLL_DAMPING, SCROLL_MASS);
    assert!(s0.abs() < 1e-4);
    assert!(s_mid > 30.0 && s_mid < 130.0);
    assert!((s_settled - 100.0).abs() < 0.05);
    let sc_settled = spring_mass(0.88, 1.0, 3.0, SCALE_STIFFNESS, SCALE_DAMPING, SCALE_MASS);
    assert!((sc_settled - 1.0).abs() < 0.01);

    assert_eq!(tone_for(0).z, 3);
    assert!(tone_for(-1).blur > 1.0 && tone_for(2).blur > 2.0);

    let mut loud = folia_core::AudioFrame::SILENT;
    loud.has_spectrum = true;
    loud.bass = 200.0;
    loud.low_mid = 180.0;
    loud.mid = 160.0;
    loud.treble = 120.0;
    loud.spectrum[4] = 210;
    loud.spectrum[16] = 180;
    assert!(
        sample_spectrum_profile(&loud, 16, 72, 1000.0)
            > sample_spectrum_profile(&folia_core::AudioFrame::SILENT, 16, 72, 1000.0)
    );

    let song = fixture();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = MonetCache::default();
    let mut q1 = Vec::new();
    let mut q2 = Vec::new();

    let out_a = cache.build_frame(&song, 7.6, &loud, MotionOptions::default(), 1280.0, 720.0, &mut atlas, &mut q1);
    assert!(out_a.portrait.is_some());
    assert!(out_a.portrait_overlay_idx > 0);
    assert!(out_a.before_rail_count >= out_a.portrait_overlay_idx);
    assert!(out_a.rail_end_count > out_a.before_rail_count);
    assert!(out_a.total_count > out_a.rail_end_count);
    assert!(q1.iter().any(|q| (q.params[1] - 9.0).abs() < 0.1), "expected vertical gradient rule (kind 9)");
    assert!(q1.iter().any(|q| (q.params[1] - 10.0).abs() < 0.1), "expected ERFC shadow/chorus glow (kind 10)");
    assert!(q1.iter().any(|q| (q.params[1] - 8.0).abs() < 0.1), "expected soft-front sweep glyph (kind 8)");

    // Second build at different t reuses prepared layout cache; seeking back matches deterministically.
    let _out_b = cache.build_frame(&song, 11.2, &loud, MotionOptions::default(), 1280.0, 720.0, &mut atlas, &mut q2);
    assert_eq!(cache.builds, 1);
    assert_eq!(cache.hits, 1);

    let mut q1_seek_back = Vec::new();
    let _out_c = cache.build_frame(&song, 7.6, &loud, MotionOptions::default(), 1280.0, 720.0, &mut atlas, &mut q1_seek_back);
    assert_eq!(q1.len(), q1_seek_back.len());
    for (a, b) in q1.iter().zip(&q1_seek_back) {
        assert_eq!(bytemuck::bytes_of(a), bytemuck::bytes_of(b));
    }
}

fn check_cover_placeholder_sequence(mut upload: impl FnMut(&[u8], u32, u32) -> bool) {
    let sentinel = [31, 29, 46, 255];
    assert!(!upload(&sentinel, 1, 1), "initial placeholder is no artwork");
    assert!(upload(&[31, 29, 47, 255], 1, 1), "different opaque pixel is artwork");
    assert!(!upload(&sentinel, 1, 1), "placeholder must clear previous artwork");
    assert!(upload(&[31, 29, 46, 254], 1, 1), "different alpha is artwork");
    assert!(upload(&sentinel.repeat(4), 2, 2), "solid artwork is not a placeholder");
}

#[test]
fn monet_vulkan_offscreen_render_verifies_portrait_landscape_and_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut portrait_stage = MonetPortraitStage::new(&device, &queue, format);
    check_cover_placeholder_sequence(|rgba, w, h| {
        portrait_stage.set_cover_art(&device, &queue, rgba, w, h);
        portrait_stage.has_cover()
    });
    let mut cover_rgba = vec![0u8; 64 * 64 * 4];
    for y in 0..64 {
        for x in 0..64 {
            let idx = (y * 64 + x) * 4;
            cover_rgba[idx] = (80 + x * 2) as u8;
            cover_rgba[idx + 1] = 110;
            cover_rgba[idx + 2] = (140 + y) as u8;
            cover_rgba[idx + 3] = 255;
        }
    }
    portrait_stage.set_cover_art(&device, &queue, &cover_rgba, 64, 64);

    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = MonetCache::default();
    let mut quads = Vec::new();
    let song = fixture();
    let mut audio = folia_core::AudioFrame {
        power: 165.0,
        bass: 185.0,
        low_mid: 155.0,
        mid: 150.0,
        vocal: 170.0,
        treble: 120.0,
        has_spectrum: true,
        ..folia_core::AudioFrame::SILENT
    };
    audio.spectrum[5] = 205;
    audio.spectrum[18] = 175;

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("monet_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("monet_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, opts: MotionOptions| -> Vec<u8> {
            let out = cache.build_frame(
                &song,
                t,
                &audio,
                opts,
                width as f32,
                height as f32,
                &mut atlas,
                &mut quads,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let total = quads_stage.prepare(&queue, width as f32, height as f32, &quads) as u32;
            quads_stage.prepare_clip(&queue, width as f32, height as f32, out.rail_clip_phys);
            if let Some(p) = out.portrait {
                portrait_stage.prepare(&queue, width as f32, height as f32, p);
            }
            let overlay = out.portrait_overlay_idx.min(total);
            let before_rail = out.before_rail_count.min(total).max(overlay);
            let rail_end = out.rail_end_count.min(total).max(before_rail);

            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: out.clear_rgb[0],
                                g: out.clear_rgb[1],
                                b: out.clear_rgb[2],
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                quads_stage.draw_swap_range(&mut pass, 0..overlay, false);
                if out.portrait.is_some() {
                    portrait_stage.draw(&mut pass);
                }
                quads_stage.draw_swap_range(&mut pass, overlay..before_rail, false);
                quads_stage.draw_swap_range(&mut pass, before_rail..rail_end, true);
                quads_stage.draw_swap_range(&mut pass, rail_end..total, false);
            }
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            data
        };

        let f1 = render_bytes(7.80, MotionOptions::default());
        let f2 = render_bytes(11.40, MotionOptions::default());
        assert_ne!(f1, f2, "monet must update on seek ({width}x{height})");
        let lit = f1
            .chunks_exact(4)
            .filter(|px| px[0].max(px[1]).max(px[2]) > 140)
            .count();
        assert!(lit > 100, "monet frame looks blank ({width}x{height}): lit={lit}");
    }
}

#[test]
fn tempera_upstream_matches_spec_all_121_shots_director_palette_and_seek() {
    use tempera_upstream::palette::{ColorMode, TemperaTuning, build_palette};
    use tempera_upstream::program::{CameraPose, DecorSpec, MotifKind, Shot, ShotKind, build_program};
    use tempera_upstream::scenes::build_shot_blocks;

    let tuning = TemperaTuning::default();
    assert!((tuning.camera_intensity - 1.0).abs() < 1e-6);
    assert!((tuning.glyph_motion - 1.0).abs() < 1e-6);
    assert!(!tuning.whole_line_lyrics);
    assert!((tuning.glyph_settle_stretch - 0.5).abs() < 1e-6);
    assert_eq!(tuning.color_mode, ColorMode::Duo);
    assert!(tuning.text_inversion);
    assert!(tuning.enable_transitions);
    assert!(tuning.post_process_enabled);
    assert!((tuning.post_process_grain - 0.2).abs() < 1e-6);
    assert!((tuning.post_process_vignette - 0.85).abs() < 1e-6);
    assert!((tuning.post_process_lens_distortion - 0.3).abs() < 1e-6);

    assert_eq!(ShotKind::ALL.len(), 121);

    let song = fixture();
    let theme = upstream_glow::theme_for(false);
    for daylight in [false, true] {
        let th = upstream_glow::theme_for(daylight);
        for mode in [ColorMode::Duo, ColorMode::Mono, ColorMode::Gradient] {
            let mut cfg = TemperaTuning::default();
            cfg.color_mode = mode;
            let pal = build_palette(&th, &cfg, &[]);
            assert!(
                (pal.paper_lum - pal.ink_lum).abs() > 0.25,
                "palette contrast too low for daylight={daylight} {mode:?}: paper={} ink={}",
                pal.paper_lum,
                pal.ink_lum
            );
        }
    }

    let program = build_program(&song, "蓝色车站|夜航", false);
    assert!(!program.paragraphs.is_empty());
    let total_shots: usize = program.paragraphs.iter().map(|p| p.shots.len()).sum();
    assert!(total_shots >= song.lines.len());

    // Build geometric blocks for every single one of the 121 Tempera shot kinds.
    let pal = build_palette(&theme, &tuning, &[]);
    for (idx, &kind) in ShotKind::ALL.iter().enumerate() {
        let dummy_shot = Shot {
            id: format!("shot-{idx}"),
            kind,
            start_time: 1.0,
            end_time: 4.0,
            lyric_end_time: 3.6,
            slices: Vec::new(),
            is_bridge: false,
            camera: CameraPose {
                x: 0.0,
                y: 0.0,
                zoom: 1.06,
                rotation: 0.0,
            },
            camera_end: CameraPose {
                x: 0.04,
                y: -0.03,
                zoom: 1.12,
                rotation: 0.02,
            },
            flow_angle: 0.45,
            decor: DecorSpec {
                motif: MotifKind::Diamonds,
                hatch_angle: 0.65,
                cross_count: 2,
                scribble_seed: (idx as u32).wrapping_mul(2654435761),
                fragments: Vec::new(),
                watermark: None,
            },
        };
        let blocks = build_shot_blocks(&dummy_shot, 720.0, 1280.0, idx as u32 + 1, true, &pal);
        let tri_verts: usize = blocks.iter().map(|b| b.tris.len()).sum();
        assert!(
            tri_verts > 0 && tri_verts % 3 == 0,
            "Tempera shot {:?} produced invalid geometry (verts={tri_verts})",
            kind
        );
    }
}

#[test]
fn tempera_vulkan_offscreen_render_verifies_orientations_inversion_and_seek() {
    use tempera_upstream::UpstreamTemperaEngine;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .unwrap();

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut engine = UpstreamTemperaEngine::new(&device, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tempera_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32, daylight: bool| -> (Vec<u8>, usize, usize) {
            let ranges = engine.prepare_frame(
                &song,
                width,
                height,
                t,
                MotionOptions { daylight, ..Default::default() },
                &mut atlas,
                false,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let mut enc = device.create_command_encoder(&Default::default());
            engine.draw_prepared(
                &device,
                &queue,
                &mut enc,
                &view,
                &quads_stage.atlas_tex,
                width,
                height,
                &ranges,
                false,
            );
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            (data, engine.vertex_count(), engine.glyph_count())
        };

        let (f1, v1, g1) = render_bytes(7.80, false);
        let (f2, v2, g2) = render_bytes(11.40, false);
        let (f3, v3, g3) = render_bytes(19.50, false);
        assert_ne!(f1, f2, "tempera must update on seek ({width}x{height})");
        assert_ne!(f2, f3, "tempera credits/outro must update ({width}x{height})");
        assert!(v1 > 0 && v2 > 0, "tempera geometry vertices empty ({v1}, {v2})");
        assert!(g1 > 0 && g2 > 0 && (g3 > 0 || v3 > 0), "tempera glyphs/credits empty");

        // Verify non-uniform output (both bright paper & ink/accent regions present).
        let unique_bins: std::collections::HashSet<u8> = f1
            .chunks_exact(4)
            .step_by(31)
            .map(|px| px[0] / 32)
            .collect();
        assert!(
            unique_bins.len() >= 2,
            "tempera frame lacks multi-tone variation ({width}x{height})"
        );

        // Seek back to 7.80 must match f1 byte-for-byte.
        let (f1_back, _, _) = render_bytes(7.80, false);
        assert_eq!(f1, f1_back, "tempera seek-back determinism failed ({width}x{height})");

        // Changing the theme while paused must rebuild the same scene as a fresh seek.
        let night = render_bytes(8.16, false).0;
        let toggled = render_bytes(8.16, true).0;
        assert!(night != toggled);
        render_bytes(11.40, true);
        let fresh = render_bytes(8.16, true).0;
        assert!(toggled == fresh, "Tempera kept stale night colours at {width}x{height}");
        assert!(night == render_bytes(8.16, false).0);
    }
}

#[test]
fn hanabi_upstream_matches_spec_all_50_profiles_14_fireworks_and_seek() {
    use hanabi_upstream::fireworks::{BurstEvent, build_firework_burst};
    use hanabi_upstream::palette::{ColorMode, HanabiTuning, PaletteId, build_palette};
    use hanabi_upstream::program::{
        BurstSpec, FireworkKind, OrnamentKind, ShotFamily, all_profiles, build_program,
        build_timeline, eval_chorus_factor, eval_screen_bloom, resolve_frame_layers,
    };
    use hanabi_upstream::textures::SpriteId;

    let profiles = all_profiles();
    assert_eq!(profiles.len(), 50, "Hanabi upstream must expose exact 50 shot profiles");

    // Verify all 10 shot families appear
    let families = [
        ShotFamily::Uchiage,
        ShotFamily::Kiku,
        ShotFamily::Botan,
        ShotFamily::Yanagi,
        ShotFamily::Senrin,
        ShotFamily::Hoshikuzu,
        ShotFamily::Obi,
        ShotFamily::Senko,
        ShotFamily::Senkohanabi,
        ShotFamily::Shakudama,
    ];
    for fam in families {
        assert!(
            profiles.iter().any(|p| p.family == fam),
            "Missing shot family {fam:?} in 50 Hanabi profiles"
        );
    }

    // Verify all 14 firework shell physics build cleanly & non-empty
    let pal = build_palette(PaletteId::Gold, &folia_core::Theme::MIDNIGHT, ColorMode::Mixed, true);
    let kinds = [
        FireworkKind::Kiku,
        FireworkKind::Botan,
        FireworkKind::Yanagi,
        FireworkKind::Kamuro,
        FireworkKind::Senrin,
        FireworkKind::Ring,
        FireworkKind::Heart,
        FireworkKind::Star,
        FireworkKind::Palm,
        FireworkKind::Crossette,
        FireworkKind::Strobe,
        FireworkKind::Hachi,
        FireworkKind::WillowRing,
        FireworkKind::Mine,
    ];
    for (i, &kind) in kinds.iter().enumerate() {
        let ev = BurstEvent {
            x: 0.0,
            y: 0.0,
            at: 1.0,
            spec: BurstSpec::new(kind, &[0, 1, 2, 3]),
            seed: format!("test_fw:{i}"),
            scale: 1.0,
            squash: 1.0,
            rotation: 0.0,
        };
        let plan = build_firework_burst(&ev, &pal, 512.0, 1.0);
        assert!(
            !plan.stars.is_empty(),
            "FireworkKind::{kind:?} must produce star particles"
        );
    }

    // Verify all 21 OrnamentKind + 27 SpriteId atlas rects exist inside [0, 1]^2
    let orn_count: std::collections::HashSet<OrnamentKind> = profiles
        .iter()
        .flat_map(|p| p.ornaments.iter().map(|o| o.kind))
        .collect();
    assert!(
        orn_count.len() >= 15,
        "Expected wide OrnamentKind coverage across 50 profiles, got {}",
        orn_count.len()
    );
    for id in [
        SpriteId::Dot, SpriteId::Glow, SpriteId::Star4, SpriteId::Streak, SpriteId::Ring,
        SpriteId::Square, SpriteId::Triangle, SpriteId::Petal,
        SpriteId::StickerHeart, SpriteId::StickerStar, SpriteId::StickerSparkle,
        SpriteId::StickerFlower, SpriteId::StickerCloud, SpriteId::StickerRibbon,
        SpriteId::StickerCat, SpriteId::StickerBubble,
        SpriteId::TapeStripe, SpriteId::TapeDot, SpriteId::TapeCheck,
        SpriteId::StripFilm, SpriteId::StripCut, SpriteId::StripLace,
        SpriteId::Scissors, SpriteId::PatGrid, SpriteId::PatDots, SpriteId::PatGingham,
        SpriteId::UnitDots,
    ] {
        let r = id.rect();
        assert!(r.uv_min[0] < r.uv_max[0] && r.uv_min[1] < r.uv_max[1]);
        assert!(r.uv_max[0] <= 1.0 && r.uv_max[1] <= 1.0);
    }

    // Verify HanabiProgram, Timeline, Layer transitions, Screen bloom, and a non-vibrating camera
    let song = fixture();
    let prog = build_program(&song, &profiles);
    assert!(!prog.paragraphs.is_empty());
    let tuning = HanabiTuning::default();
    let tl = build_timeline(
        &prog.paragraphs[0],
        &profiles,
        &prog.seed,
        896.0,
        tuning.rise_speed,
        tuning.spin,
        prog.spin_direction,
    );
    assert!(!tl.shots.is_empty());
    let r_a = tl.rise(2.0);
    let r_b = tl.rise(5.0);
    assert!(r_a.is_finite() && r_b.is_finite());
    assert!(!resolve_frame_layers(&prog, 7.5, false).is_empty());
    assert!(eval_screen_bloom(tuning.bloom, tuning.chorus_bloom, eval_chorus_factor(&prog.chorus, 7.5)) >= 0.0);
    // Even a profile that declares a roll/punch is rendered with no wobble.
    // Exercise the complete shot sequence including the intro/entry windows.
    for paragraph in &prog.paragraphs {
        let mut timeline = build_timeline(paragraph, &profiles, &prog.seed,
            896.0, tuning.rise_speed, tuning.spin, prog.spin_direction);
        if timeline.shots.is_empty() { continue; }
        for cam in &mut timeline.cams {
            cam.roll = 1.0;
            cam.punch = 1.0;
            cam.push = 0.06;
        }
        let first = timeline.shots[0].start;
        let end = timeline.shots.last().unwrap().end;
        let mut min_scale = f32::INFINITY;
        let mut max_scale = f32::NEG_INFINITY;
        for frame in 0..=((end-first+1.0)*120.0).ceil() as u32 {
            let cam = timeline.camera(first - 0.5 + frame as f32 / 120.0);
            assert_eq!((cam.dx, cam.dy, cam.rotation), (0.0, 0.0, 0.0));
            assert!((1.0..=1.06001).contains(&cam.scale),
                "Only authored push, not the shot-entry scale impulse: {cam:?}");
            min_scale = min_scale.min(cam.scale);
            max_scale = max_scale.max(cam.scale);
        }
        assert!(max_scale-min_scale > 0.01, "The smooth push was lost");
        assert!((timeline.spin(end)-timeline.spin(first)).abs() > 1e-4,
            "World spin should remain animated");
    }
}

#[test]
fn hanabi_vulkan_offscreen_render_verifies_orientations_bloom_and_seek() {
    use folia_core::AudioFrame;
    use hanabi_upstream::UpstreamHanabiEngine;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .expect("Vulkan device request failed");

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads_stage = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut engine = UpstreamHanabiEngine::new(&device, &queue, format);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let audio = AudioFrame::default();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hanabi_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hanabi_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32| -> (Vec<u8>, (usize, usize, usize)) {
            let plan = engine.prepare_frame(
                &song,
                width,
                height,
                t,
                1.0 / 60.0,
                &audio,
                false,
                MotionOptions::default(),
                &mut atlas,
                false,
            );
            quads_stage.upload_atlas(&queue, &mut atlas);
            let mut enc = device.create_command_encoder(&Default::default());
            engine.draw_prepared(
                &device,
                &queue,
                &mut enc,
                &view,
                &quads_stage.atlas_tex,
                width,
                height,
                &plan,
                false,
            );
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            (data, engine.last_counts())
        };

        let (f1, (v1, s1, g1)) = render_bytes(7.40);
        let (f2, (v2, s2, g2)) = render_bytes(11.30);
        let (f3, (v3, s3, g3)) = render_bytes(19.60);
        assert_ne!(f1, f2, "hanabi must update on seek ({width}x{height})");
        assert_ne!(f2, f3, "hanabi outro/credits must update ({width}x{height})");
        assert!(v1 > 0 && s1 > 0 && g1 > 0, "hanabi shot 1 missing draw data: {v1},{s1},{g1}");
        assert!(v2 > 0 && s2 > 0 && g2 > 0, "hanabi shot 2 missing draw data: {v2},{s2},{g2}");
        assert!(v3 > 0 || s3 > 0 || g3 > 0, "hanabi outro missing draw data");

        let unique_bins: std::collections::HashSet<u8> = f1
            .chunks_exact(4)
            .step_by(31)
            .map(|px| px[0] / 24)
            .collect();
        assert!(
            unique_bins.len() >= 2,
            "hanabi frame lacks sky/firework/text tonal variation ({width}x{height})"
        );

        let (f1_back, _) = render_bytes(7.40);
        assert_eq!(f1, f1_back, "hanabi seek-back determinism failed ({width}x{height})");
    }
}

#[test]
fn machi_paused_board_changes_are_immediate_and_retiming_refreshes_the_screen() {
    use machi_upstream::MachiCpuState;
    let song = fixture();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let opts = MotionOptions::default();
    let mut cpu = MachiCpuState::new(&song, opts, &mut atlas);
    let mut draw = |song: &lyrics::LyricSong, t, paused| {
        let result = cpu.prepare(song, 960, 540, t, 1. / 60., &folia_core::AudioFrame::default(),
            paused, opts, &mut atlas, false, false);
        (cpu.switch_elapsed, result.6.is_some(), cpu.chorus)
    };
    let initial = draw(&song, 1.65, true);
    assert!(initial.0 >= 0.30 && initial.1);
    let switched = draw(&song, 8.16, true);
    assert!(switched.0 >= 0.30 && switched.1);
    assert_eq!(draw(&song, 8.16, true), (switched.0, false, switched.2));
    let retimed = lyrics::build_song_from_lrc(
        &include_str!("lyrics.json").replace("7230", "7250"), 25000,
    ).unwrap();
    assert!(draw(&retimed, 8.16, true).1, "stale word timings on the board");
    assert!(draw(&retimed, 11.40, false).0 < 0.30);
}

#[test]
fn machi_all_three_scenes_and_beat_stability() {
    use folia_core::AudioFrame;
    use machi_upstream::MachiCpuState;
    use machi_upstream::geom3d::MachiCamera;
    use machi_upstream::palette::{MachiPalette, MachiTuning, ResolvedScene, eval_lens_params};
    use machi_upstream::scene_konbini::build_konbini_stage;
    use machi_upstream::scene_kowloon::build_kowloon_stage;
    use machi_upstream::scene_station::build_station_stage;
    use machi_upstream::text_atlas::build_sign_atlas;

    let song = fixture();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let theme = upstream_glow::theme_for(false);

    for scene in [ResolvedScene::Konbini, ResolvedScene::Station, ResolvedScene::Kowloon] {
        let pal = MachiPalette::build(&theme, "test-seed", scene);
        let (sign_canvas, uvs) = build_sign_atlas(
            &mut atlas,
            fonts::FontStyleKind::SansBold,
            &pal,
            &song,
            scene,
            "test-seed",
        );
        assert_eq!(sign_canvas.width, 2048);
        let expected_height = match scene {
            ResolvedScene::Kowloon => 764,
            ResolvedScene::Konbini | ResolvedScene::Station => 1024,
        };
        assert_eq!(sign_canvas.height, expected_height);
        let stage = match scene {
            ResolvedScene::Konbini => build_konbini_stage("test-seed", &song.lines, &uvs),
            ResolvedScene::Station => build_station_stage("test-seed", &uvs),
            ResolvedScene::Kowloon => build_kowloon_stage("test-seed", &uvs),
        };
        assert!(!stage.toon_batches.is_empty(), "scene {scene:?} has empty toon_batches");
        assert!(!stage.wet_surfaces.is_empty(), "scene {scene:?} has empty wet_surfaces");
        assert!(!stage.lights.is_empty(), "scene {scene:?} has empty lights");
        let cam = MachiCamera::from_framing(&stage.framing_points, stage.default_view.clone(), 9.0 / 16.0, false, 0.0);
        let lens = eval_lens_params(&MachiTuning::default(), 1.0, 896.0, cam.focus_distance);
        assert!(cam.focus_distance.is_finite() && cam.focus_distance > 1.0);
        assert!(lens.coc_radius_px.is_finite());
    }

    let mut cpu = MachiCpuState::new(&song, MotionOptions::default(), &mut atlas);
    let audio = AudioFrame::default();
    for frame in 0..90 {
        let t = 4.0 + frame as f32 / 60.0;
        let (plan, _, beat, cam, _, _, _, _, _, _) = cpu.prepare(
            &song,
            512,
            896,
            t,
            1.0 / 60.0,
            &audio,
            false,
            MotionOptions::default(),
            &mut atlas,
            false,
            false,
        );
        assert!(cam.zoom.is_finite() && cam.zoom > 0.1);
        assert!(beat.neon.is_finite() && beat.warm.is_finite() && beat.bloom.is_finite());
        assert!(plan.main_globals.view_proj[0][0].is_finite());
    }
}

#[test]
fn machi_vulkan_offscreen_render_verifies_orientations_and_seek() {
    use folia_core::AudioFrame;
    use machi_upstream::UpstreamMachiEngine;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .expect("Vulkan device request failed");

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let mut engine = UpstreamMachiEngine::new(&device, &queue, format, &song, MotionOptions::default(), &mut atlas);
    let audio = AudioFrame::default();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32), (512u32, 288u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("machi_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32| -> Vec<u8> {
            let mut enc = device.create_command_encoder(&Default::default());
            engine.render(
                &device,
                &queue,
                &mut enc,
                &view,
                width,
                height,
                &song,
                t,
                1.0 / 60.0,
                &audio,
                false,
                MotionOptions::default(),
                &mut atlas,
                false,
                false,
            );
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            data
        };

        let f1 = render_bytes(7.40);
        let f2 = render_bytes(11.30);
        assert_ne!(f1, f2, "machi must update across seeks ({width}x{height})");

        if (width, height) == (512, 288) {
            // Zero-normal NaNs previously spread through bloom. On this fixture
            // the frame could still animate in a narrow uncorrupted strip.
            for frame in [&f1, &f2] {
                let visible = frame.chunks_exact(4).filter(|p| p[..3] != [0, 0, 0]).count();
                assert!(visible > (width * height / 2) as usize, "mostly black: {visible}");
            }
        }
        let unique_bins: std::collections::HashSet<u8> = f1
            .chunks_exact(4)
            .step_by(31)
            .map(|px| px[0] / 16)
            .collect();
        assert!(
            unique_bins.len() >= 2,
            "machi frame lacks tonal variation ({width}x{height})"
        );
    }
}

#[test]
fn metaphor_all_19_diagrams_compositions_and_stability() {
    use folia_core::AudioFrame;
    use metaphor_upstream::diagrams::{
        build_ambient_blobs, build_cue_diagrams, build_page_decor, draw_diagram, ALL_DIAGRAMS,
    };
    use metaphor_upstream::hash::SeedRng;
    use metaphor_upstream::program::{Bounds2D, Composition};
    use metaphor_upstream::typography::{
        build_typography_layout, tokenize_lyric_line, MetaphorGlyphCache,
    };
    use metaphor_upstream::MetaphorCpuState;

    let mut rng = SeedRng::from_seed("metaphor-diagram-test");
    for &kind in &ALL_DIAGRAMS {
        let bounds = Bounds2D::default();
        let (diag_shapes, _) = build_cue_diagrams(bounds, &mut rng, 1.0, false, 1.6);
        assert!(!diag_shapes.is_empty(), "diagrams empty for {kind:?}");
        let blobs = build_ambient_blobs(bounds, &mut rng, 1.0, false);
        assert!(!blobs.is_empty());
        let (page_shapes, _) = build_page_decor(bounds, &mut rng, 1.0, false, 1, 4.0);
        assert!(!page_shapes.is_empty());
        let _ = draw_diagram;
    }

    let song = fixture();
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cache = MetaphorGlyphCache::new();
    let line = &song.source.lines[2];
    let toks = tokenize_lyric_line(line, song.source_timing.get(2));
    for comp in [
        Composition::Block,
        Composition::Justify,
        Composition::Stair,
        Composition::Hero,
        Composition::Column,
        Composition::Scatter,
    ] {
        let mut lrng = SeedRng::from_seed("comp-test");
        let tints = vec![None; toks.len()];
        let layout =
            build_typography_layout(&toks, comp, &mut cache, &mut atlas, &mut lrng, &tints);
        assert!(!layout.glyphs.is_empty(), "layout {comp:?} produced 0 glyphs");
        assert!(layout.bounds.x0.is_finite() && layout.bounds.x1 > layout.bounds.x0);
    }

    let mut cpu = MetaphorCpuState::new(&song, MotionOptions::default(), 9.0 / 16.0);
    let audio = AudioFrame::default();
    for frame in 0..90 {
        let t = 4.0 + frame as f32 / 60.0;
        let (_, cam, shape_u, glyph_u, dev_u) = cpu.evaluate_frame(
            &song,
            t,
            1.0 / 60.0,
            &audio,
            false,
            MotionOptions::default(),
            512,
            896,
            &mut atlas,
            false,
        );
        assert!(cam.distance.is_finite() && cam.distance > 0.1);
        assert!(shape_u.view_proj[0][0].is_finite());
        assert!(glyph_u.timing[0].is_finite());
        assert!(dev_u.res_dpr_time[0].is_finite());
        assert!(cpu.shape_instances.len() <= 512);
    }
}

#[test]
fn metaphor_tokens_preserve_mixed_graphemes_gaps_and_title_time() {
    use metaphor_upstream::typography::{tokenize_lyric_line, tokenize_plain_text};
    let input = r#"{"wordTimed":true,"lines":[{"t":0,"d":2400,"x":"Hello, é月!",
        "w":[{"t":100,"d":100,"x":"He"},{"t":900,"d":300,"x":"llo"},
             {"t":1500,"d":100,"x":"é"},{"t":1800,"d":200,"x":"月"}]}]}"#;
    let song = lyrics::build_song_from_lrc(input, 3000).unwrap();
    let tokens = tokenize_lyric_line(&song.source.lines[0], song.source_timing.first());
    let parts: Vec<_> = tokens.iter().map(|s| (s.text.as_str(), s.word_like, s.space)).collect();
    assert_eq!(parts, [("Hello",true,false), (",",false,false), (" ",false,true),
        ("e\u{301}",true,false), ("月",true,false), ("!",false,false)]);
    let times: Vec<_> = tokens.iter().flat_map(|s| &s.chars).map(|g| (g.t0, g.t1)).collect();
    assert_eq!(times, [(0.1,0.15), (0.15,0.2), (0.9,1.), (1.,1.1), (1.1,1.2),
        (1.5,1.5), (1.5,1.5), (1.5,1.6), (1.8,2.), (2.,2.)]);
    assert!(tokenize_plain_text("", -10.).is_empty());
    assert!(tokenize_plain_text("  ", -10.).iter().all(|t| t.space));
    let title = tokenize_plain_text("Sea 月", -10.);
    assert_eq!(title.iter().flat_map(|t| &t.chars).count(), 5);
    assert!(title.iter().flat_map(|t| &t.chars).all(|g| (g.t0, g.t1) == (-10., -10.)));
}

#[test]
fn metaphor_and_tempera_keep_authored_syllables_after_an_empty_row() {
    use metaphor_upstream::MetaphorCpuState;
    let input = r#"{"wordTimed":true,"lines":[{"t":0,"d":100,"x":" "},
        {"t":200,"d":2200,"x":"Moon, 月!","w":[
            {"t":200,"d":1200,"x":"Moon","syllables":[{"x":"Mo","t":200,"d":200},
                {"x":"on","t":1000,"d":400}]},{"t":1800,"d":400,"x":"月"}]}]}"#;
    let song = lyrics::build_song_from_lrc(input, 3000).unwrap();
    let mut state = MetaphorCpuState::new(&song, MotionOptions::default(), 1.);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let cue = state.program.cues.iter().position(|c| c.line_index == Some(0)).unwrap();
    let glyphs = &state.ensure_set(cue, &song, &mut atlas).layout.glyphs;
    let actual: Vec<_> = glyphs.iter().map(|g| (g.key.as_str(), g.t0, g.t1)).collect();
    assert_eq!(actual, [("M",0.2,0.3), ("o",0.3,0.4), ("o",1.,1.2), ("n",1.2,1.4),
        (",",1.8,1.8), ("月",1.8,2.2), ("!",2.2,2.2)]);
    let p = tempera_upstream::program::build_program(&song, "test", false);
    let segments = &p.paragraphs[0].lines[0].segments;
    assert_eq!(segments[0].text, "Moon,");
    let times: Vec<_> = segments[0].graphemes.iter().map(|g| (g.1, g.2)).collect();
    assert_eq!(times, [(0.2,0.3), (0.3,0.4), (1.,1.2), (1.2,1.4), (1.4,1.4)]);
}

#[test]
fn metaphor_song_revision_rebuilds_held_cue_for_word_and_timing_changes() {
    use metaphor_upstream::MetaphorCpuState;
    let song = |last: &str, split: u32| {
        let payload = serde_json::json!({"title":"Twin", "artist":"Group", "wordTimed":true,
            "lines":[{"t":300,"d":2400,"x":format!("MINT {last}"),"w":[
                {"t":300,"d":split,"x":"MINT "},{"t":300+split,"d":2400-split,"x":last}]}]});
        lyrics::build_song_from_lrc(&payload.to_string(), 5000).unwrap()
    };
    let a = song("STAR", 1000);
    let b = song("MOON", 1000);
    let c = song("MOON", 300);
    let opts = MotionOptions::default();
    let mut state = MetaphorCpuState::new(&a, opts, 1.6);
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let cue_glyphs = |state: &mut MetaphorCpuState, song: &lyrics::LyricSong, atlas: &mut GlyphAtlas| {
        state.update_song_and_options(song, opts, 1.6);
        let i = state.program.cues.iter().position(|c| c.line_index == Some(0)).unwrap();
        state.ensure_set(i, song, atlas).layout.glyphs.iter()
            .map(|g| (g.key.clone(), g.t0.to_bits(), g.t1.to_bits())).collect::<Vec<_>>()
    };
    let first = cue_glyphs(&mut state, &a, &mut atlas);
    for (changed, previous) in [(&b, &a), (&c, &b)] {
        let before = cue_glyphs(&mut state, previous, &mut atlas);
        let hot = cue_glyphs(&mut state, changed, &mut atlas);
        let mut cold = MetaphorCpuState::new(changed, opts, 1.6);
        assert_eq!(hot, cue_glyphs(&mut cold, changed, &mut atlas));
        assert_ne!(hot, before);
    }
    assert!(!first.is_empty());
}

#[test]
fn metaphor_vulkan_offscreen_render_verifies_orientations_and_seek() {
    use folia_core::AudioFrame;
    use metaphor_upstream::UpstreamMetaphorEngine;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("Vulkan device request failed");

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let mut engine = UpstreamMetaphorEngine::new(
        &device,
        &queue,
        format,
        &song,
        MotionOptions::default(),
        9.0 / 16.0,
    );
    let audio = AudioFrame::default();

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("metaphor_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32| -> Vec<u8> {
            let mut enc = device.create_command_encoder(&Default::default());
            engine.render(
                &device,
                &queue,
                &mut enc,
                &view,
                width,
                height,
                &song,
                t,
                1.0 / 60.0,
                &audio,
                false,
                MotionOptions::default(),
                &mut atlas,
                false,
                false,
            );
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            data
        };

        let f1 = render_bytes(7.40);
        let f2 = render_bytes(11.30);
        assert_ne!(f1, f2, "metaphor must update across seeks ({width}x{height})");

        let unique_bins: std::collections::HashSet<u8> = f1
            .chunks_exact(4)
            .step_by(31)
            .map(|px| px[0] / 16)
            .collect();
        assert!(
            unique_bins.len() >= 2,
            "metaphor frame lacks tonal variation ({width}x{height})"
        );
    }
}

#[test]
fn cappella_sequencing_timings_and_stability() {
    use cappella_upstream::{
        active_line_index_at, build_message_sequence, intensity_preset, CappellaCpuState,
        MessageKind, Side,
    };
    use folia_core::AnimationIntensity;

    let song = fixture();
    let preset = intensity_preset(AnimationIntensity::Normal);
    let msgs = build_message_sequence(&song, "蓝色车站", &preset.sequencing);
    assert!(msgs.len() >= song.lines.len() + 1);
    assert!(matches!(msgs[0].kind, MessageKind::Title));
    assert_eq!(msgs[0].side, Side::Right);

    // Multi-role assignment check when two distinct agent_ids exist
    let mut multi_song = song.clone();
    if multi_song.source.lines.len() >= 2 {
        multi_song.source.lines[0].agent_id = Some("lead".to_string());
        multi_song.source.lines[1].agent_id = Some("duet".to_string());
        let mm = build_message_sequence(&multi_song, "Title", &preset.sequencing);
        assert_eq!(mm[1].side, Side::Right);
        assert_eq!(mm[2].side, Side::Left);
    }

    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut cpu = CappellaCpuState::new(&song, MotionOptions::default());
    for frame in 0..90 {
        let t = 4.0 + frame as f32 / 60.0;
        let (bg, scale) = cpu.build_frame(&song, t, MotionOptions::default(), 512.0, 896.0, &mut atlas, false);
        assert!(bg[0].is_finite() && scale >= 1.0);
        assert!(!cpu.bubbles_scratch.is_empty());
        assert_eq!(cpu.bubbles_scratch.len(), cpu.avatars_scratch.len());
        assert!(active_line_index_at(&song.lines, 10.5).is_some());
    }
}

#[test]
fn cappella_vulkan_offscreen_render_verifies_orientations_and_seek() {
    use cappella_upstream::UpstreamCappellaEngine;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("Vulkan device request failed");

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = fixture();
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let quads = quad::QuadStage::new(&device, &sampler, wgpu::TextureFormat::Rgba16Float, format);
    let mut engine =
        UpstreamCappellaEngine::new(&device, &queue, format, &song, MotionOptions::default());

    check_cover_placeholder_sequence(|rgba, w, h| {
        engine.set_cover_art(&device, &queue, rgba, w, h);
        engine.gpu.has_cover
    });
    // Upload synthetic cover so 3x3 avatar grid path is exercised on GPU too
    let cover_rgba = vec![180u8; 64 * 64 * 4];
    engine.set_cover_art(&device, &queue, &cover_rgba, 64, 64);

    for (width, height) in [(512u32, 896u32), (896u32, 512u32)] {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cappella_test_target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cappella_readback"),
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut render_bytes = |t: f32| -> Vec<u8> {
            let mut enc = device.create_command_encoder(&Default::default());
            engine.render(
                &queue,
                &mut enc,
                &view,
                width,
                height,
                &song,
                t,
                MotionOptions::default(),
                &mut atlas,
                &quads,
                false,
                false,
            );
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            queue.submit([enc.finish()]);
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            data
        };

        let f1 = render_bytes(7.40);
        let f2 = render_bytes(11.30);
        assert_ne!(f1, f2, "cappella must update across seeks ({width}x{height})");

        let unique_bins: std::collections::HashSet<u8> = f1
            .chunks_exact(4)
            .step_by(31)
            .map(|px| px[0] / 16)
            .collect();
        assert!(
            unique_bins.len() >= 2,
            "cappella frame lacks tonal variation ({width}x{height})"
        );
    }
}

#[test]
fn changing_families_invalidates_texture_generation_and_preserves_registry_contract() {
    for (i, &(mode, _)) in VisualMode::ALL.iter().enumerate() {
        assert_eq!(mode.uses_migrated_fonts(), i >= 4);
    }
    let mut atlas = GlyphAtlas::new();
    let initial = atlas.epoch;
    atlas.switch_style_family(true);
    assert_ne!(atlas.epoch, initial);
    assert!(atlas.dirty && atlas.dirty_min_y == 0 && atlas.dirty_max_y == fonts::ATLAS_SIZE);
    let imported = atlas.epoch;
    atlas.switch_style_family(false);
    assert_ne!(atlas.epoch, imported);
}

#[test]
fn imported_caption_segments_keep_extended_graphemes_and_word_boundaries() {
    let payload = r#"{"wordTimed":true,"lines":[{"x":"é👨‍👩‍👧‍👦","t":100,"d":1000,"w":[{"x":"é","t":100,"d":250},{"x":"👨‍👩‍👧‍👦","t":350,"d":750}]}]}"#;
    let song = lyrics::build_song_from_lrc(payload, 2000).unwrap();
    let seg = &song.lines[0].segments;
    assert_eq!(seg.len(), 2);
    assert_eq!(seg[0].chars.len(), 1);
    assert_eq!(seg[1].chars.len(), 1);
    assert_eq!(seg[1].chars[0].ch, "👨‍👩‍👧‍👦");
    assert!((seg[0].end - 0.350).abs() < 0.00001);
    assert!((seg[1].start - seg[0].end).abs() < 0.00001);
}
