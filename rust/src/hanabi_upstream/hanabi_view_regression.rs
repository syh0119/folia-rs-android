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

#[test]
fn hanabi_split_preserves_display_gaps_and_never_borrows_the_next_word() {
    let input = r#"{"title":"Test","lines":[
        {"t":10100,"d":3500,"x":"I hear the morning calling"}]}"#;
    let song = crate::lyrics::build_song_from_lrc(input, 25_000).unwrap();
    let program = build_program(&song, &all_profiles());
    let lines: Vec<_> = program.paragraphs.iter().flat_map(|p| &p.shots)
        .filter_map(|s| s.line.as_ref()).collect();
    assert_eq!(lines.len(), 2);
    for (line, expected) in lines.iter().zip(["I hear the ", "morning calling"]) {
        assert_eq!(line.full_text, expected);
        let visible: String = line.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(visible, expected);
        let glyphs: String = line.segments.iter().flat_map(|s| &s.chars).map(|g| g.ch.as_str()).collect();
        assert_eq!(glyphs, expected);
    }
    assert!((lines[0].end - 11.446154).abs() < 1e-5);
    assert!((lines[1].start - 11.580769).abs() < 1e-5);
    assert_eq!(lines[1].segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
        ["morning", " ", "calling"]);
}

#[test]
fn hanabi_display_graphemes_keep_syllables_spaces_and_repeated_words() {
    let input = r#"{"title":"Test","lines":[{"t":0,"d":3000,"x":"áb, áb 👩‍🚀",
        "w":[{"t":0,"d":1000,"x":"áb","syllables":[
                {"t":0,"d":120,"x":"á"},{"t":120,"d":880,"x":"b"}]},
             {"t":1400,"d":800,"x":"áb"},{"t":2500,"d":500,"x":"👩‍🚀"}]}]}"#;
    let song = crate::lyrics::build_song_from_lrc(input, 4_000).unwrap();
    let program = build_program(&song, &all_profiles());
    let row = program.paragraphs.iter().flat_map(|p| &p.shots).find_map(|s| s.line.as_ref()).unwrap();
    let glyphs: Vec<_> = row.segments.iter().flat_map(|s| &s.chars).collect();
    assert_eq!(glyphs.iter().map(|c| c.ch.as_str()).collect::<Vec<_>>(),
        ["á", "b", ",", " ", "á", "b", " ", "👩‍🚀"]);
    assert!((glyphs[1].start - 0.12).abs() < 1e-5);
    assert!((glyphs[4].start - 1.4).abs() < 1e-5);
    assert!((glyphs[7].start - 2.5).abs() < 1e-5);
}

#[test]
fn hanabi_scene_cache_tracks_font_background_and_tuning_but_not_subtitle_scale() {
    let options = MotionOptions::default();
    let tuning = HanabiTuning::default();
    let base = SceneKey::new(960, 540, options, false, &tuning);
    for other in [
        MotionOptions { serif: !options.serif, ..options },
        MotionOptions { bold: !options.bold, ..options },
        MotionOptions { daylight: !options.daylight, ..options },
    ] {
        assert!(base != SceneKey::new(960, 540, other, false, &tuning));
    }
    let subtitle_scale = MotionOptions { font_scale: 1.25, ..options };
    assert!(base == SceneKey::new(960, 540, subtitle_scale, false, &tuning));
    assert!(base != SceneKey::new(960, 540, options, true, &tuning));
    assert!(base != SceneKey::new(960, 540, options, false,
        &HanabiTuning { rise_speed: 0., ..tuning }));
    assert!(base == SceneKey::new(960, 540, options, false, &tuning));
}

#[test]
fn hanabi_rapid_cuts_keep_exit_windows_finite() {
    let song = crate::lyrics::build_song_from_lrc(r#"{"title":"Fast","lines":[
        {"t":0,"d":100,"x":"A"},{"t":100,"d":150,"x":"B"},{"t":250,"d":900,"x":"C"}
    ]}"#, 2000).unwrap();
    let profiles = all_profiles();
    let program = build_program(&song, &profiles);
    let p = &program.paragraphs[0];
    assert_eq!(p.shots.len(), 3);
    let timeline = build_timeline(p, &profiles, "Fast:hanabi-p0", 540., 1., 1., program.spin_direction);
    for (i, t) in timeline.shots.iter().enumerate() {
        assert!(t.exit_at.is_finite() && t.exit_at >= t.enter_at + 0.3);
        if i < 2 {
            assert!((t.exit_at - (t.end - 0.15).max(t.enter_at + 0.3)).abs() < 0.0001);
        }
        assert!(t.exit_duration.is_finite() && t.exit_duration > 0.);
        for q in [t.start, t.end, t.enter_at, t.exit_at] {
            assert!(timeline.camera(q).scale.is_finite());
            assert!(timeline.spin(q).is_finite() && timeline.rise(q).is_finite());
        }
    }
}
