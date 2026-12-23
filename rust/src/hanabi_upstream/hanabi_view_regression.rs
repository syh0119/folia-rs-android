use super::*;

#[test]
#[ignore = "requires a Vulkan device and installed fonts"]
fn live_beat_particles_do_not_transform_prepared_lyrics_or_camera() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ..Default::default()
    })).unwrap();
    let song = crate::lyrics::build_song_from_lrc(include_str!("../../tests/lyrics.json"), 25_000).unwrap();
    let options = MotionOptions::default();
    for hz in [30, 60] {
        let dt = 1.0 / hz as f32;
        let mut a = UpstreamHanabiEngine::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
        let mut b = UpstreamHanabiEngine::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
        let mut atlas_a = GlyphAtlas::new();
        let mut atlas_b = GlyphAtlas::new();
        let mut prev_view = Vec::new();
        let mut prev_glyphs = Vec::new();
        let (mut moved_view, mut moved_glyphs, mut extra_particles) = (false, false, false);
        let silence = AudioFrame { has_spectrum: true, ..AudioFrame::SILENT };
        let glyph_values = |engine: &UpstreamHanabiEngine, plan: &HanabiDrawPlan| -> Vec<u32> {
            let mut values = Vec::new();
            for layer in &plan.layers {
                let range = layer.text_glyphs.start as usize..layer.text_glyphs.end as usize;
                values.push(range.len() as u32);
                for glyph in &engine.glyphs[range] {
                    values.extend(glyph.center_px.iter().chain(&glyph.half_size_px)
                        .chain(&glyph.rot_skew_scale).chain(&glyph.clip_min).chain(&glyph.clip_max)
                        .chain(&glyph.color).map(|v| v.to_bits()));
                }
            }
            values
        };
        let view_values = |plan: &HanabiDrawPlan| -> Vec<u8> {
            plan.layers.iter().flat_map(|layer| bytemuck::bytes_of(&layer.view).iter().copied()).collect()
        };
        let particle_count = |plan: &HanabiDrawPlan| -> usize {
            plan.layers.iter().map(|layer| layer.fw_normal_sprites.len() + layer.fw_add_sprites.len()).sum()
        };
        for n in 0..12*hz {
            let t = n as f32 * dt;
            let level = 20.0 + 210.0 * (-((t % 0.5) * 15.0)).exp();
            let audio = AudioFrame { bass: level, power: level * 0.8, has_spectrum: true, ..AudioFrame::SILENT };
            let pa = a.prepare_frame(&song, 512, 288, t, dt, &audio, false, options, &mut atlas_a, false);
            let pb = b.prepare_frame(&song, 512, 288, t, dt, &silence, false, options, &mut atlas_b, false);
            let av = view_values(&pa);
            let ag = glyph_values(&a, &pa);
            assert_eq!(av, view_values(&pb), "{hz}Hz t={t}: live PCM changed camera");
            assert_eq!(ag, glyph_values(&b, &pb), "{hz}Hz t={t}: live PCM changed glyph geometry");
            if n > 0 {
                moved_view |= av != prev_view;
                moved_glyphs |= ag != prev_glyphs;
            }
            prev_view = av;
            prev_glyphs = ag;
            extra_particles |= particle_count(&pa) > particle_count(&pb);
        }
        assert!(moved_view && moved_glyphs, "normal timeline choreography was frozen");
        assert!(extra_particles, "live-onset particles were removed with camera vibration");
    }
}
