//! Offscreen smoke test of the four player pipelines. No Android surface or APK required.
use crate::{
    classic::build_classic_frame,
    fonts::GlyphAtlas,
    lumiere_upstream::UpstreamLumiereEngine,
    lyrics::build_song_from_lrc,
    modes::{MotionOptions, VisualMode},
    nebbia_upstream::UpstreamNebbiaEngine,
    quad::QuadStage,
    sonnet_upstream::UpstreamSonnetEngine,
};
use folia_core::AudioFrame;
use std::hash::{DefaultHasher, Hash, Hasher};

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn player_pipelines_render_after_seek() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    eprintln!("Vulkan: {}", adapter.get_info().name);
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
    let quad = QuadStage::new(&device, &sampler, format, format);
    let mut atlas = GlyphAtlas::new();
    let mut glyphs = Vec::new();
    let options = MotionOptions::default();
    let song = build_song_from_lrc(include_str!("../tests/lyrics.json"), 25000).unwrap();
    let mut lum = UpstreamLumiereEngine::new(&device, &queue, format);
    let mut neb = UpstreamNebbiaEngine::new(&device, &queue, format);
    let mut son = UpstreamSonnetEngine::new(&device, format);
    let dt = 1.0 / 60.0;

    for (width, height) in [(512, 896), (896, 512)] {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = |format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let dst = texture(format);
        let target = dst.create_view(&Default::default());
        let hdr = texture(wgpu::TextureFormat::Rgba16Float).create_view(&Default::default());
        let pixels = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(width * height * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut hashes = std::collections::HashSet::new();
        // The original four have this parity fixture; each migrated style has its own Vulkan readback in tests/styles.rs.
        for (mode, name) in [(VisualMode::Sonnet, "sonnet"), (VisualMode::Lumiere, "lumiere"),
                             (VisualMode::Classic, "classic"), (VisualMode::Nebbia, "nebbia")] {
            for t in [8.16, 11.7] {
                let mut enc = device.create_command_encoder(&Default::default());
                match mode {
                    VisualMode::Classic => {
                        glyphs.clear();
                        build_classic_frame(
                            &song,
                            t,
                            0.,
                            options,
                            width as f32,
                            height as f32,
                            &mut atlas,
                            &mut glyphs,
                        );
                        quad.upload_atlas(&queue, &mut atlas);
                        let n = quad.prepare(&queue, width as f32, height as f32, &glyphs);
                        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &target,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            ..Default::default()
                        });
                        quad.draw(&mut pass, n);
                    }
                    VisualMode::Sonnet => {
                        let post = son.prepare_frame(width, height, &song, &mut atlas, t, dt, 0., options);
                        quad.upload_atlas(&queue, &mut atlas);
                        let view = quad.atlas_tex.create_view(&Default::default());
                        son.render_gpu(&device, &queue, &mut enc, &hdr, &target, &view, width, height, post);
                    }
                    VisualMode::Lumiere => lum.render(
                        &device,
                        &queue,
                        &mut enc,
                        &target,
                        width,
                        height,
                        &song,
                        t,
                        AudioFrame::SILENT,
                        false, options,
                    ),
                    VisualMode::Nebbia => {
                        neb.render(&device, &queue, &mut enc, &target, width, height, &song, t, dt, 0., 1.,
                            crate::nebbia_upstream::NebbiaState::unanalysed(&crate::lumiere_upstream::core::Theme::MIDNIGHT, f64::from(t)))
                    }
                    _ => unreachable!("four-style legacy fixture"),
                }
                enc.copy_texture_to_buffer(
                    dst.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &pixels,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width * 4),
                            rows_per_image: Some(height),
                        },
                    },
                    size,
                );
                queue.submit([enc.finish()]);
                let slice = pixels.slice(..);
                slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
                device.poll(wgpu::PollType::Wait).unwrap();
                {
                    let bytes = slice.get_mapped_range();
                    let lit = bytes
                        .chunks_exact(4)
                        .filter(|px| px[..3].iter().any(|&c| c > 112))
                        .count();
                    assert!(lit > 80, "blank: {name} {width} t={t} lit={lit}");
                    let mut hash = DefaultHasher::new();
                    bytes.hash(&mut hash);
                    assert!(hashes.insert(hash.finish()), "duplicate: {name} {width} t={t}");
                    eprintln!("{width}x{height} {name} {t}s lit={lit}");
                }
                pixels.unmap();
            }
        }
    }
}

/// Uses a real render attachment and maps its pixels, not a command-count surrogate.
pub(super) fn readback_rgba(device: &wgpu::Device, queue: &wgpu::Queue, dst: &wgpu::Texture,
                 mut enc: wgpu::CommandEncoder) -> Vec<u8> {
    let size = dst.size();
    let row_bytes = size.width * dst.format().block_copy_size(None).unwrap();
    let stride = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: u64::from(stride * size.height), mapped_at_creation: false,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    enc.copy_texture_to_buffer(dst.as_image_copy(), wgpu::TexelCopyBufferInfo {
        buffer: &buf, layout: wgpu::TexelCopyBufferLayout {
            offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(size.height),
        },
    }, size);
    queue.submit([enc.finish()]);
    let slice = buf.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::Wait).unwrap();
    let bytes = slice.get_mapped_range().chunks_exact(stride as usize)
        .flat_map(|row| row[..row_bytes as usize].iter().copied()).collect();
    buf.unmap();
    bytes
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn nebbia_composes_actual_cover_and_freezes_until_a_paused_seek() {
    use crate::backgrounds_upstream::{BgMode, UpstreamBackgroundsEngine};
    use crate::lumiere_upstream::core::Theme;
    use crate::nebbia_upstream::{NebbiaInputs, NebbiaState};
    let (device, queue, dst) = fidelity_target();
    let target = dst.create_view(&Default::default());
    let (w,h) = (dst.width(), dst.height());
    let fmt = dst.format();
    let mut bg = UpstreamBackgroundsEngine::new(&device, &queue, fmt);
    let mut neb = UpstreamNebbiaEngine::new(&device, &queue, fmt);
    // The first two seek positions precede the line. The third crosses into
    // visible ink. Load its strokes before comparing paused frames.
    let song = build_song_from_lrc(
        r#"{"lines":[{"x":"星光","t":40000,"d":3000}]}"#, 70000
    ).unwrap();
    crate::nebbia_upstream::wait_for_ink(&song.source);
    let analysis = NebbiaInputs::default();
    let mut draw = |t: f32, mode, day, cover: [u8; 4], vocal, paused| {
        let theme = Theme::for_options(MotionOptions { daylight: day, ..Default::default() });
        let mut enc = device.create_command_encoder(&Default::default());
        bg.set_cover_art(&device, &queue, &cover, 1, 1);
        bg.render(&queue, &mut enc, &target, w, h, mode, 0.0, &AudioFrame::SILENT, true, day);
        let mut smart = analysis.at(f64::from(t));
        // Glass hits are legitimately lyric-timed. Isolate ink and the outside clock.
        smart.rain_strength = 0.;
        neb.render(&device, &queue, &mut enc, &target, w, h, &song, t, 0.05, vocal, 1.0,
            NebbiaState { theme: &theme, daylight: day, shared_background: mode != BgMode::Off,
                paused, smart });
        readback_rgba(&device, &queue, &dst, enc)
    };
    let red = [252, 5, 5, 255]; let blue = [5, 5, 252, 255];
    let first = draw(5.0, BgMode::Monet, false, red, 0., true);
    let same = draw(5.0, BgMode::Monet, false, red, 255., true);
    assert!(first == same, "paused heartbeat advanced pixels");
    let second = draw(5.0, BgMode::Monet, false, blue, 0., true);
    // The actual cover, not just a background option bit, must be visible behind the glass.
    let redder = first.chunks_exact(4).zip(second.chunks_exact(4)).filter(|(r,b)| r[0] > b[0] && b[2] > r[2]).count();
    assert!(redder > (w*h/10) as usize, "no cover visible through glass: {redder}");
    let light = draw(5.0, BgMode::Monet, true, blue, 0., true);
    assert!(light != second, "theme did not change the real output");
    let latent = draw(5.0, BgMode::Latent, true, blue, 0., true);
    assert!(light != latent, "shared background modes rendered identically");
    let street = draw(5.0, BgMode::Off, false, blue, 0., true);
    let before_ink = draw(15.0, BgMode::Off, false, blue, 0., true);
    assert!(street == before_ink, "paused seek moved the street before any ink");
    let written = draw(42.0, BgMode::Off, false, blue, 0., true);
    assert!(written != before_ink, "paused seek did not reveal the lyric");
    let rewind = draw(5.0, BgMode::Off, false, blue, 0., true);
    assert!(rewind == street, "paused rewind did not restore the street");
    let resumed = draw(5.0, BgMode::Off, false, blue, 0., false);
    assert!(resumed != street, "resuming did not advance the street");
    assert!(resumed == draw(5.0, BgMode::Off, false, blue, 0., true));
    eprintln!("Nebbia cover-dependent pixels: {redder}/{}", w*h);
}

pub(super) fn fidelity_target() -> (wgpu::Device, wgpu::Queue, wgpu::Texture) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN, ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()), ..Default::default()
    })).unwrap();
    let dst = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("fidelity-readback"), size: wgpu::Extent3d { width: 512, height: 288, depth_or_array_layers: 1 },
        format: wgpu::TextureFormat::Rgba8Unorm, dimension: wgpu::TextureDimension::D2,
        mip_level_count: 1, sample_count: 1, view_formats: &[],
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    });
    (device, queue, dst)
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn lumiere_card_uses_title_and_artist_only_after_the_final_lyric() {
    let (device, queue, dst) = fidelity_target();
    let target = dst.create_view(&Default::default());
    let mut lum = UpstreamLumiereEngine::new(&device, &queue, dst.format());
    let mut draw = |t: f32, title: &str, artist: &str| {
        let mut song = build_song_from_lrc(
            r#"{"lines":[{"t":1000,"d":4500,"x":"Blue sky"}]}"#, 30000).unwrap();
        song.fill_track_labels(title, artist);
        let mut enc = device.create_command_encoder(&Default::default());
        lum.render(&device, &queue, &mut enc, &target, dst.width(), dst.height(), &song,
            t, AudioFrame::SILENT, false, MotionOptions::default());
        readback_rgba(&device, &queue, &dst, enc)
    };
    let during = draw(3., "Track A", "Artist A");
    assert!(during == draw(3., "Track B", "Artist B"), "metadata leaked into lyric scene");
    let title_a = draw(15., "Track A", "Artist A");
    let title_b = draw(15., "Track B", "Artist A");
    let artist_b = draw(15., "Track A", "Artist B");
    let changed = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4))
        .filter(|(p,q)| p != q).count();
    let delta_title = changed(&title_a, &title_b);
    let delta_artist = changed(&title_a, &artist_b);
    assert!(delta_title > 5 && delta_artist > 5, "metadata card unchanged: {delta_title}/{delta_artist}");
    // Rendering another song must invalidate the poster, including when returning to A.
    assert!(title_a == draw(15., "Track A", "Artist A"));
    eprintln!("Lumiere pixels changed by title only: {delta_title}; artist only: {delta_artist}");
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn machi_three_scenes_redraw_lyrics_in_the_projected_screen() {
    use crate::machi_upstream::{UpstreamMachiEngine, palette::ResolvedScene::*};
    let (device, queue, _) = fidelity_target();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("machi lyric screens"),
        size: wgpu::Extent3d { width: 960, height: 540, depth_or_array_layers: 1 },
        format, dimension: wgpu::TextureDimension::D2,
        mip_level_count: 1, sample_count: 1, view_formats: &[],
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    });
    let view = tex.create_view(&Default::default());
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let opts = MotionOptions { translation: false, ..Default::default() };
    // The titles pick the three scenes by seed. Keep the clock, weather, camera
    // and audio identical, and change only the current lyric (including words).
    for (title, scene, rain) in [
        ("蓝色车站 8", Konbini, 0.),
        ("蓝色车站 2", Station, 0.),
        ("蓝色车站", Kowloon, 1.),
    ] {
        let input = include_str!("../tests/lyrics.json").replace("蓝色车站", title);
        let alt = input.replace('风', "雪").replace('把', "映").replace("星光", "灯火")
            .replace("吹向", "照亮").replace("海面", "街道");
        let a = build_song_from_lrc(&input, 25_000).unwrap();
        let b = build_song_from_lrc(&alt, 25_000).unwrap();
        let mut engine = UpstreamMachiEngine::new(&device, &queue, format, &a, opts, &mut atlas);
        assert_eq!(engine.cpu.scene, scene);
        assert_eq!((engine.cpu.env.daylight, engine.cpu.env.rain), (0., rain));
        // Project the actual front-facing quadrilateral. In the orthographic
        // view the two local axes are generally oblique, especially on a truck.
        use crate::machi_upstream::{geom3d::MachiCamera, scene_common::TexturedKind};
        use glam::{Mat2, Mat4, Vec2, Vec3};
        let stage = &engine.cpu.stage;
        let cam = MachiCamera::from_framing(&stage.framing_points, stage.default_view.clone(), 960. / 540., false, 0.);
        let screens: Vec<_> = stage.textured_faces.iter().filter(|f| f.kind == TexturedKind::LyricScreen)
            .filter_map(|f| {
                let rotation = Mat4::from_rotation_y(f.rot_y) * Mat4::from_rotation_x(f.lean_x);
                if rotation.transform_vector3(Vec3::Z).dot(cam.pos - cam.target) <= 0. { return None; }
                let project = |delta| {
                    let p = cam.view_proj.project_point3(f.pos + rotation.transform_vector3(delta));
                    Vec2::new((p.x + 1.) * 480., (1. - p.y) * 270.)
                };
                let center = project(Vec3::ZERO);
                let x = project(Vec3::X * f.width * 0.5) - center;
                let y = project(Vec3::Y * f.height * 0.5) - center;
                eprintln!("{scene:?} center={center:?} half_x={x:?} half_y={y:?}");
                Some((center, Mat2::from_cols(x, y).inverse()))
            }).collect();
        // Independent 960 x 540 Three.js projections of Board/face0,
        // Truck/screen and Bar/screen (folia-major dee99ca, default views).
        let (origin, dx, dy) = match scene {
            Konbini => ([498.01174, 196.73366], [154.53288, 0.], [0., -52.88718]),
            Station => ([382.15424, 152.74480], [145.52771, 33.93034], [0., -58.64304]),
            Kowloon => ([612.40210, 320.85706], [95.98519, 27.70854], [0., -41.13651]),
        };
        assert_eq!(screens.len(), 1);
        let (center, inv) = screens[0];
        let axes = inv.inverse();
        for (actual, expected) in [(center, origin), (axes.x_axis, dx), (axes.y_axis, dy)] {
            assert!(actual.distance(Vec2::from(expected)) < 0.01, "{scene:?} {actual:?}");
        }
        let mut draw = |song| {
            let mut enc = device.create_command_encoder(&Default::default());
            engine.render(&device, &queue, &mut enc, &view, 960, 540, song, 8.16, 0.,
                &AudioFrame::default(), true, opts, &mut atlas, false, false);
            readback_rgba(&device, &queue, &tex, enc)
        };
        let first = draw(&a);
        let other = draw(&b);
        let restored = draw(&a);
        let mut inside = 0;
        let mut outside = 0;
        let mut residual = 0;
        for (i, (px, py)) in first.chunks_exact(4).zip(other.chunks_exact(4)).enumerate() {
            let pt = Vec2::new((i % 960) as f32 + 0.5, (i / 960) as f32 + 0.5);
            let in_screen = screens.iter().any(|&(center, inv)| (inv * (pt - center)).abs().max_element() <= 1.);
            if (0..3).any(|k| px[k].abs_diff(py[k]) > 32) {
                if in_screen { inside += 1 } else { outside += 1 }
            }
            if (0..3).any(|k| px[k].abs_diff(restored[4*i+k]) > 32) { residual += 1 }
        }
        eprintln!("{scene:?} screen={inside} outside={outside} residual={residual}");
        assert!(inside > 300, "{scene:?} did not repaint the lyric");
        assert_eq!(outside, 0, "{scene:?} repaint leaked outside the screen");
        assert_eq!(residual, 0, "{scene:?} repaint left remnants");
    }
}


#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn cappella_reentry_draws_cached_glyphs_after_another_style_uploaded_them() {
    use crate::cappella_upstream::{CappellaCpuState, UpstreamCappellaEngine};
    let (device, queue, dst) = fidelity_target();
    let view = dst.create_view(&Default::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let shared = QuadStage::new(&device, &sampler, dst.format(), dst.format());
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let options = MotionOptions { translation: false, ..Default::default() };
    let song = |word: &str| {
        let json = r#"{"title":"Same","lines":[{"t":0,"d":3000,"x":"TEXT",
            "w":[{"t":0,"d":3000,"x":"TEXT"}]}]}"#.replace("TEXT", word);
        build_song_from_lrc(&json, 5000).unwrap()
    };
    // Equal-width, equal-duration lyrics leave the bubble and avatar unchanged.
    let (a, b) = (song("星光星光"), song("雪山雪山"));
    let (w, h) = (dst.width(), dst.height());
    let t = 2.75;
    for row in [&a, &b] {
        CappellaCpuState::new(row, options).build_frame(
            row, t, options, w as f32, h as f32, &mut atlas, false,
        );
    }
    shared.upload_atlas(&queue, &mut atlas);
    let mut draw = |row: &crate::lyrics::LyricSong| {
        // Leaving Cappella drops its engine, while the renderer keeps the atlas.
        let mut engine = UpstreamCappellaEngine::new(&device, &queue, dst.format(), row, options);
        let mut enc = device.create_command_encoder(&Default::default());
        engine.render(&queue, &mut enc, &view, w, h, row, t, options, &mut atlas, &shared, false, false);
        readback_rgba(&device, &queue, &dst, enc)
    };
    let original = draw(&a);
    let changed = draw(&b);
    let restored = draw(&a);
    let pixels = original.chunks_exact(4).zip(changed.chunks_exact(4))
        .filter(|(x, y)| (0..3).any(|i| x[i].abs_diff(y[i]) > 32)).count();
    eprintln!("Cappella cached lyric pixel changes above 32: {pixels}");
    assert!(pixels > 100, "cached lyrics did not change inside the bubble ({pixels} pixels)");
    assert!(original == restored, "a frame after reentry must retain the same text");
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn hanabi_composites_sky_scene_and_credits_after_surface_format_change() {
    use crate::hanabi_upstream::{UpstreamHanabiEngine, gpu::HanabiDrawPlan};
    let (device, queue, dst) = fidelity_target();
    let view = dst.create_view(&Default::default());
    let (w, h) = (dst.width(), dst.height());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let shared = QuadStage::new(&device, &sampler, dst.format(), dst.format());
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let mut song = build_song_from_lrc(
        r#"{"lines":[{"t":1000,"d":4500,"x":"Blue sky"}]}"#, 30000,
    ).unwrap();
    song.fill_track_labels("Fireworks", "Summer");
    let mut engine = UpstreamHanabiEngine::new(&device, &queue, wgpu::TextureFormat::Bgra8Unorm);
    engine.rebuild_swap_pipeline(&device, dst.format());
    engine.tuning.overlay_frame = false;
    let mut prepare = |engine: &mut UpstreamHanabiEngine, t, daylight, font_scale, custom| {
        let options = MotionOptions { daylight, font_scale, translation: false, ..Default::default() };
        let plan = engine.prepare_frame(
            &song, w, h, t, 0., &AudioFrame::SILENT, true, options, &mut atlas, custom,
        );
        shared.upload_atlas(&queue, &mut atlas);
        plan
    };
    let draw = |engine: &mut UpstreamHanabiEngine, plan: &HanabiDrawPlan, custom| {
        let mut enc = device.create_command_encoder(&Default::default());
        engine.draw_prepared(
            &device, &queue, &mut enc, &view, &shared.atlas_tex, w, h, plan, custom,
        );
        readback_rgba(&device, &queue, &dst, enc)
    };

    // Isolate the sky from the song. Compare with its opaque gradient so that
    // a theme-specific hue change cannot mask a missing host background.
    for (day, base) in [(false, [9., 9., 11.]), (true, [245., 245., 244.])] {
        let mut plan = prepare(&mut engine, 3., day, 1., false);
        assert!(plan.draw_sky && !plan.credits_active && plan.screen_bloom_strength > 0.);
        assert_eq!(plan.sky.alpha_pad[0], 0.85);
        plan.layers.clear();
        let sky = draw(&mut engine, &plan, false);
        plan.screen_bloom_strength = 0.;
        assert!(sky == draw(&mut engine, &plan, false), "empty scene lit up the sky");
        plan.sky.alpha_pad[0] = 1.;
        let opaque = draw(&mut engine, &plan, false);
        assert_ne!(&opaque[..3], &opaque[opaque.len() - 4..][..3]);
        for (pixel, gradient) in sky.chunks_exact(4).zip(opaque.chunks_exact(4)) {
            assert_eq!(pixel[3], 255);
            for c in 0..3 {
                let expected = 0.85 * f32::from(gradient[c]) + 0.15 * base[c];
                assert!((f32::from(pixel[c]) - expected).abs() <= 2., "bad sky blend: {pixel:?}");
            }
        }
        // The previous gradient is a nonuniform, already populated attachment.
        let mut custom = prepare(&mut engine, 3., !day, 1., true);
        assert!(!custom.draw_sky);
        custom.layers.clear();
        assert!(opaque == draw(&mut engine, &custom, true), "custom background was overwritten");
    }

    let main = prepare(&mut engine, 3., false, 1., false);
    assert!(main.layers.iter().any(|layer| !layer.text_glyphs.is_empty()));
    let lyric = draw(&mut engine, &main, false);
    let scaled = prepare(&mut engine, 3., false, 1.25, false);
    assert!(lyric == draw(&mut engine, &scaled, false), "subtitle scale changed the main scene");
    let end = engine.program().lyric_end_time.unwrap();
    let mut tail = prepare(&mut engine, end + 4., false, 1., false);
    assert!(tail.layers.is_empty() && tail.credits_active && !tail.credits_glyphs.is_empty());
    assert!(tail.screen_bloom_strength > 0.);
    let poster = draw(&mut engine, &tail, false);
    tail.screen_bloom_strength = 0.;
    assert!(poster == draw(&mut engine, &tail, false), "scene bloom leaked into the credits");
    tail.credits_active = false;
    let empty = draw(&mut engine, &tail, false);
    assert!(poster != empty && lyric != empty, "missing poster or lyric scene");
    let back = prepare(&mut engine, 3., false, 1., false);
    assert!(lyric == draw(&mut engine, &back, false), "rewind did not restore Hanabi");
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn hanabi_film_strip_stays_at_left_while_the_lyric_world_spins() {
    use crate::hanabi_upstream::UpstreamHanabiEngine;
    let (device, queue, dst) = fidelity_target();
    let view = dst.create_view(&Default::default());
    let (w, h) = (dst.width(), dst.height());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
    let shared = QuadStage::new(&device, &sampler, dst.format(), dst.format());
    let mut atlas = GlyphAtlas::for_migrated_styles();
    let song = build_song_from_lrc(include_str!("../tests/lyrics.json"), 25000).unwrap();
    let mut engine = UpstreamHanabiEngine::new(&device, &queue, dst.format());
    engine.tuning.overlay_frame = false;
    let mut isolate = |spin, show, white| {
        engine.tuning.spin = spin;
        let mut plan = engine.prepare_frame(
            &song, w, h, 11.34, 0., &AudioFrame::SILENT, true, MotionOptions::default(),
            &mut atlas, false,
        );
        assert_eq!(plan.layers.len(), 1);
        let layer = &mut plan.layers[0];
        let sine = layer.view.cam_xform[2];
        // emit_front appends the rail after the foreground particles.
        assert!(!layer.front_sprites.is_empty());
        layer.front_sprites.start = layer.front_sprites.end - u32::from(show);
        layer.has_fireworks = false;
        layer.fw_normal_sprites = 0..0;
        layer.fw_add_sprites = 0..0;
        layer.ambient_sprites = 0..0;
        layer.back_sprites = 0..0;
        layer.back_tris = 0..0;
        layer.back_glyphs = 0..0;
        layer.text_tris = 0..0;
        layer.text_glyphs = 0..0;
        layer.front_tris = 0..0;
        layer.front_glyphs = 0..0;
        if white {
            plan.draw_sky = false;
            plan.background = wgpu::Color::WHITE;
        }
        plan.screen_bloom_strength = 0.;
        shared.upload_atlas(&queue, &mut atlas);
        let mut enc = device.create_command_encoder(&Default::default());
        engine.draw_prepared(
            &device, &queue, &mut enc, &view, &shared.atlas_tex, w, h, &plan, false,
        );
        (sine, readback_rgba(&device, &queue, &dst, enc))
    };
    let (_, sky) = isolate(0., false, false);
    let (still_sine, still) = isolate(0., true, false);
    let (turn_sine, turn) = isolate(1., true, false);
    assert!(still_sine.abs() < 1e-5 && turn_sine.abs() > 0.1);
    let mut affected_rows = 0;
    let mut drift = 0;
    for y in 0..h as usize {
        let mut touched = false;
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            if (0..3).any(|j| still[i + j].abs_diff(sky[i + j]) > 32) {
                assert!(x < w as usize / 8, "film escaped the left edge");
                touched = true;
            }
            if (0..3).any(|j| still[i + j].abs_diff(turn[i + j]) > 8) {
                drift += 1;
            }
        }
        affected_rows += usize::from(touched);
    }
    eprintln!("film readback: {affected_rows}/{h} rows, {drift} changed pixels with spin");
    // Subpixel roundoff can move a sample over a texture boundary.
    assert!(drift < h / 10, "{drift} film pixels moved with the world");

    // The night-sky gradient can be close to the film's own colors. Use a
    // white clear for the coverage check so every row is measured against a
    // stable, high-contrast background.
    let (_, white) = isolate(0., false, true);
    let (_, lit) = isolate(0., true, true);
    let (_, turned) = isolate(1., true, true);
    let mut white_rows = 0;
    let mut white_drift = 0;
    let mut white_edges = (w as usize, 0usize);
    for y in 0..h as usize {
        let mut touched = false;
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            if (0..3).any(|j| lit[i + j].abs_diff(white[i + j]) > 32) {
                assert!(x < w as usize / 8, "film escaped the left edge on white");
                touched = true;
                white_edges.0 = white_edges.0.min(x);
                white_edges.1 = white_edges.1.max(x);
            }
            if (0..3).any(|j| lit[i + j].abs_diff(turned[i + j]) > 8) {
                white_drift += 1;
            }
        }
        white_rows += usize::from(touched);
    }
    eprintln!(
        "film white readback: {white_rows}/{h} rows, x = {white_edges:?}, {white_drift} changed pixels with spin"
    );
    assert!(white_rows > h as usize * 9 / 10, "film strip coverage is incomplete");
    assert!(
        white_drift < h / 10,
        "{white_drift} film pixels moved with the world on white"
    );
}
