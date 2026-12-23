//! Optional local replay of the six historical Rust reference frames. Does not execute
//! upstream code. Input: a JSON data file {title:string, lines:[[start_seconds,end_seconds,text], ...]}
//! from the pinned test/visualizer/lib.rs nebbia_song fixture. Output: six 1920x1080 RGBA8 files.
//! Set FOLIA_NEBBIA_SONG and FOLIA_NEBBIA_CAPTURE; compare against the original PNGs separately.
use super::*;
use crate::lumiere_upstream::core::{Line, Word};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn song() -> Lyrics {
    let bytes = std::fs::read(std::env::var_os("FOLIA_NEBBIA_SONG").expect("set FOLIA_NEBBIA_SONG")).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let lines = value["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let (start, end, text) = (row[0].as_f64().unwrap(), row[1].as_f64().unwrap(), row[2].as_str().unwrap());
            let step = (end - start) / text.chars().count() as f64;
            let words = text
                .chars()
                .enumerate()
                .map(|(i, ch)| Word {
                    text: ch.to_string(),
                    start: start + step * i as f64,
                    end: start + step * (i + 1) as f64,
                })
                .collect();
            Line { start, end, text: text.to_owned(), words, ..Default::default() }
        })
        .collect();
    Lyrics { lines, title: Some(value["title"].as_str().unwrap().to_owned()), word_timed: true, ..Default::default() }
}

#[test]
#[ignore = "manual hardware Vulkan capture; needs pinned reference fixture and an empty output directory"]
fn capture_six_reference_frames() {
    let dest = PathBuf::from(std::env::var_os("FOLIA_NEBBIA_CAPTURE").expect("set FOLIA_NEBBIA_CAPTURE"));
    std::fs::create_dir_all(&dest).unwrap();
    assert!(dest.read_dir().unwrap().next().is_none(), "use an empty output directory");
    let instance =
        wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    eprintln!("Nebbia adapter: {:?}", adapter.get_info());
    assert_ne!(adapter.get_info().device_type, wgpu::DeviceType::Cpu);
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let (width, height) = (1920, 1080);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        format,
        dimension: wgpu::TextureDimension::D2,
        mip_level_count: 1,
        sample_count: 1,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    let pixels = device.create_buffer(&wgpu::BufferDescriptor {
        size: u64::from(width * height * 4),
        label: None,
        mapped_at_creation: false,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    let mut renderer = gpu::Renderer::new(&device, &queue, format);
    let tuning = Values::default();
    for (prefix, lyrics) in [("", Lyrics::default()), ("song-", song())] {
        if !lyrics.lines.is_empty() {
            ink::warm(&lyrics);
            let start = Instant::now();
            while ink::strokes_epoch() == 0
                || !lyrics
                    .lines
                    .iter()
                    .flat_map(|l| l.text.chars())
                    .chain(lyrics.title.as_deref().into_iter().flat_map(str::chars))
                    .filter(|c| !c.is_whitespace())
                    .all(|c| ink::glyph(c).is_some())
            {
                assert!(start.elapsed() < Duration::from_secs(60), "glyphs not ready");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        for (suffix, time) in [("06", 6.), ("10", 10.5), ("15", 15.)] {
            let mut pass = gpu::frame_in(
                gpu::FrameIn {
                    render_scale: 1.,
                    static_mode: false,
                    paused: false,
                    lyrics: &lyrics,
                    time,
                    size: Size::new(width as f32, height as f32),
                    theme: &Theme::MIDNIGHT,
                    font_scale: 1.,
                    tuning: &tuning,
                    energy: 0.9,
                    elapsed: 0.,
                    see_through: false,
                    daylight: false,
                    smart: NebbiaAnalysis::default().at(time),
                    voice: &mut Default::default(),
                    motion: &mut Default::default(),
                },
                &mut Default::default(),
            );
            if prefix.is_empty() {
                pass.uniforms.spot_i = 0.7;
                pass.uniforms.spot_r = 0.13;
                pass.uniforms.spot_tgt = [0.8, 0.4];
                pass.uniforms.lobes[0] = [width as f32 * 0.4, height as f32 * 0.35, 260., 120.];
                pass.uniforms.lobe_sd[0] = [0.7, 0.4, 0., 0.];
            }
            for i in 0..6 {
                renderer.prepare(&device, &queue, &pass, [0., 0., width as f32, height as f32], 1.);
                let mut enc = device.create_command_encoder(&Default::default());
                renderer.render(&mut enc, &target, [0, 0, width, height]);
                if i == 5 {
                    enc.copy_texture_to_buffer(
                        texture.as_image_copy(),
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
                }
                queue.submit([enc.finish()]);
            }
            let slice = pixels.slice(..);
            slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
            device.poll(wgpu::PollType::Wait).unwrap();
            let bytes = slice.get_mapped_range();
            assert!(bytes.chunks_exact(4).all(|pixel| pixel[3] == 255));
            std::fs::write(dest.join(format!("main-{prefix}{suffix}.rgba")), &*bytes).unwrap();
            drop(bytes);
            pixels.unmap();
        }
    }
}
