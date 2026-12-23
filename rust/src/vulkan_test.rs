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
    let stride = (size.width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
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
        .flat_map(|row| row[..size.width as usize * 4].iter().copied()).collect();
    buf.unmap();
    bytes
}

#[test]
#[ignore = "requires a Vulkan device and system fonts"]
fn nebbia_composes_actual_cover_and_freezes_until_a_paused_seek() {
    use crate::backgrounds_upstream::{BgMode, UpstreamBackgroundsEngine};
    use crate::lumiere_upstream::core::Theme;
    use crate::nebbia_upstream::{NebbiaAnalysis, NebbiaState};
    let (device, queue, dst) = fidelity_target();
    let target = dst.create_view(&Default::default());
    let (w,h) = (dst.width(), dst.height());
    let fmt = dst.format();
    let mut bg = UpstreamBackgroundsEngine::new(&device, &queue, fmt);
    let mut neb = UpstreamNebbiaEngine::new(&device, &queue, fmt);
    // The line is in the future during these draws: no asynchronously warmed
    // stroke can land mid-comparison. These checks isolate weather/background state.
    let song = build_song_from_lrc("[00:40.00]Rain", 70000).unwrap();
    let analysis = NebbiaAnalysis::default();
    let mut draw = |t: f32, mode, day, cover: [u8; 4], vocal| {
        let theme = Theme::for_options(MotionOptions { daylight: day, ..Default::default() });
        let mut enc = device.create_command_encoder(&Default::default());
        bg.set_cover_art(&device, &queue, &cover, 1, 1);
        bg.render(&queue, &mut enc, &target, w, h, mode, 0.0, &AudioFrame::SILENT, true, day);
        neb.render(&device, &queue, &mut enc, &target, w, h, &song, t, 0.05, vocal, 1.0,
            NebbiaState { theme: &theme, daylight: day, shared_background: mode != BgMode::Off,
                paused: true, smart: analysis.at(f64::from(t)) });
        readback_rgba(&device, &queue, &dst, enc)
    };
    let red = [252, 5, 5, 255]; let blue = [5, 5, 252, 255];
    let first = draw(5.0, BgMode::Monet, false, red, 0.);
    let same = draw(5.0, BgMode::Monet, false, red, 255.);
    assert!(first == same, "paused heartbeat advanced pixels");
    let second = draw(5.0, BgMode::Monet, false, blue, 0.);
    // The actual cover, not just a background option bit, must be visible behind the glass.
    let redder = first.chunks_exact(4).zip(second.chunks_exact(4)).filter(|(r,b)| r[0] > b[0] && b[2] > r[2]).count();
    assert!(redder > (w*h/10) as usize, "no cover visible through glass: {redder}");
    let light = draw(5.0, BgMode::Monet, true, blue, 0.);
    assert!(light != second, "theme did not change the real output");
    let latent = draw(5.0, BgMode::Latent, true, blue, 0.);
    assert!(light != latent, "shared background modes rendered identically");
    let sought = draw(15.0, BgMode::Latent, true, blue, 0.);
    assert!(sought != latent, "paused seek did not update scene");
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
