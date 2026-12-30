use crate::{
    fonts::GlyphAtlas,
    lyrics::LyricSong,
    modes::{MotionOptions, VisualMode},
};
use cosmic_text::{Align, Attrs, Buffer, Color, Family, Metrics, Shaping, Weight, Wrap};

fn supported(mode: VisualMode) -> bool {
    matches!(
        mode,
        VisualMode::Sonnet
            | VisualMode::Lumiere
            | VisualMode::Classic
            | VisualMode::Nebbia
            | VisualMode::Cappella
            | VisualMode::Diorama
            | VisualMode::Tune
            | VisualMode::Fume
            | VisualMode::Claddagh
            | VisualMode::Hanabi
            | VisualMode::Machi
            | VisualMode::Metaphor
            | VisualMode::Tempera
    )
}

/// The Web overlay uses activeLine ?? recentCompletedLine. No title, original,
/// upcoming line or inferred language is ever passed off as a translation.
fn selection(song: &LyricSong, t: f32, mode: VisualMode) -> Option<(usize, &str)> {
    if !t.is_finite() {
        return None;
    }
    let t = f64::from(t);
    let lines = &song.source.lines;
    let end = lines.partition_point(|l| l.start <= t);
    let last = end.checked_sub(1)?;
    let active = folia_lyrics::active_line(&lines[..end], t);
    // Hanabi and Tempera explicitly suppress recentCompletedLine == finalLine
    // during their credits, instead of repeating the last translation forever.
    if active.is_none()
        && last + 1 == lines.len()
        && matches!(mode, VisualMode::Hanabi | VisualMode::Tempera)
    {
        return None;
    }
    let idx = active.unwrap_or(last);
    let text = folia_core::SubtitleContentMode::Translation
        .single(&lines[idx])?
        .trim();
    text.chars()
        .any(char::is_alphanumeric)
        .then_some((idx, text))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    song: u64,
    line: usize,
    w: u32,
    h: u32,
    scale: u32,
    serif: bool,
    bold: bool,
    day: bool,
    mode: i32,
}
struct Pixels {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
    x: u32,
    y: u32,
}

fn raster(
    atlas: &mut GlyphAtlas,
    text: &str,
    mode: VisualMode,
    w: u32,
    h: u32,
    o: MotionOptions,
) -> Option<Pixels> {
    if w < 8 || h < 8 {
        return None;
    }
    let dpr = (w.min(h) as f32 / 540.).clamp(1., 2.6);
    let vw = w as f32 / dpr;
    let scale = if o.font_scale.is_finite() {
        o.font_scale.clamp(0.5, 3.)
    } else {
        1.
    };
    let sz = match mode {
        VisualMode::Cappella => (16. * scale).max(14.),
        VisualMode::Fume => (0.022 * vw).clamp(16.8 * scale, 19.2 * scale),
        VisualMode::Claddagh => (0.022 * vw).clamp(17.6, 23.2),
        VisualMode::Sonnet | VisualMode::Tempera => (0.022 * vw).clamp(16.8, 20.) * scale,
        _ => (0.026 * vw).clamp(18., 20.) * scale,
    };
    let px = (sz * dpr).min(h as f32 * 0.14).max(1.);
    let pad = (8. * dpr).round() as u32;
    let margin = (16. * dpr).round() as u32;
    let tw = w
        .saturating_sub(margin * 2)
        .max(1)
        .min((896. * dpr) as u32)
        .min(2048);
    let max_text_h = ((h as f32 * 0.32) as u32).max(1).min(640);
    let line_h = (px * 1.24).ceil();
    let family = if o.serif {
        Family::Serif
    } else {
        Family::SansSerif
    };
    let mut buf = Buffer::new(&mut atlas.font_system, Metrics::new(px, line_h));
    buf.set_size(
        &mut atlas.font_system,
        Some(tw as f32),
        Some(max_text_h as f32),
    );
    buf.set_wrap(&mut atlas.font_system, Wrap::WordOrGlyph);
    let attrs = Attrs::new().family(family).weight(if o.bold {
        Weight::SEMIBOLD
    } else {
        Weight::MEDIUM
    });
    // Bound pathological input without splitting a UTF-8 scalar or ever synthesizing text.
    let input = text
        .get(..4096)
        .or_else(|| {
            text.char_indices()
                .find(|(at, _)| *at >= 4096)
                .map(|(at, _)| &text[..at])
        })
        .unwrap_or(text);
    buf.set_text(&mut atlas.font_system, input, &attrs, Shaping::Advanced);
    for line in &mut buf.lines {
        line.set_align(Some(Align::Center));
    }
    buf.shape_until_scroll(&mut atlas.font_system, false);
    let mut inner_h = 0.;
    let mut widest = 0.;
    for run in buf.layout_runs() {
        inner_h = f32::max(inner_h, run.line_top + run.line_height);
        widest = f32::max(widest, run.line_w);
    }
    if widest <= 0. {
        return None;
    }
    let bw = (tw + 2 * pad).min(w);
    let bh = ((inner_h.ceil() as u32).min(max_text_h) + 2 * pad).min(h);
    let (bw_i, bh_i) = (bw as usize, bh as usize);
    let mut mask = vec![0u8; bw_i * bh_i];
    let (dx, dy) = (((bw as i32 - tw as i32) / 2).max(0), pad as i32);
    buf.draw(
        &mut atlas.font_system,
        &mut atlas.swash_cache,
        Color::rgb(255, 255, 255),
        |x, y, _, _, c| {
            let (x, y) = (x + dx, y + dy);
            if x >= 0 && y >= 0 && x < bw as i32 && y < bh as i32 {
                let m = &mut mask[y as usize * bw_i + x as usize];
                *m = (*m).max(c.a());
            }
        },
    );
    if !mask.iter().any(|a| *a != 0) {
        return None;
    }
    let theme = crate::lumiere_upstream::core::Theme::for_options(o);
    let fg = [theme.secondary.r, theme.secondary.g, theme.secondary.b];
    let bg = [theme.background.r, theme.background.g, theme.background.b];
    let mut rgba = vec![0; bw_i * bh_i * 4];
    let rx = (widest * 0.5 + 2. * pad as f32).max(1.);
    let ry = (bh as f32 * 0.6).max(1.);
    for y in 0..bh_i {
        let ey = (y as f32 + 0.5 - bh as f32 * 0.5) / ry;
        for x in 0..bw_i {
            let i = y * bw_i + x;
            let ex = (x as f32 + 0.5 - bw as f32 * 0.5) / rx;
            let a_bg = (1. - ex * ex - ey * ey).clamp(0., 1.) * 0.75;
            let a_fg = mask[i] as f32 / 255.;
            let a = a_fg + a_bg * (1. - a_fg);
            if a > 0. {
                let out = &mut rgba[i * 4..i * 4 + 4];
                for k in 0..3 {
                    out[k] = ((fg[k] as f32 * a_fg + bg[k] as f32 * a_bg * (1. - a_fg)) / a).round()
                        as u8;
                }
                out[3] = (a * 0.60 * 255.).round() as u8;
            }
        }
    }
    let inset = ((h as f32 * 0.045).round() as u32).max(pad).min(h - bh);
    Some(Pixels {
        rgba,
        w: bw,
        h: bh,
        x: (w - bw) / 2,
        y: h - bh - inset,
    })
}

const SHADER: &str = r#"
@group(0) @binding(0) var overlay: texture_2d<f32>;
struct VOut { @builtin(position) p:vec4<f32>, @location(0) uv:vec2<f32> }
@vertex fn vs(@builtin(vertex_index) i:u32) -> VOut {
    let uv=vec2<f32>(f32((i<<1u)&2u),f32(i&2u)); var o:VOut;
    o.p=vec4<f32>(2.*uv.x-1.,1.-2.*uv.y,0.,1.); o.uv=uv;return o;
}
@fragment fn fs(i:VOut)->@location(0) vec4<f32>{
    let size=vec2<i32>(textureDimensions(overlay));
    return textureLoad(overlay,clamp(vec2<i32>(i.uv*vec2<f32>(size)),vec2<i32>(0),size-vec2<i32>(1)),0);
}"#;

/// Final swapchain pass with private bindings: uploading these pixels can never
/// overwrite scene geometry or glyphs queued earlier in the same command encoder.
pub(crate) struct TranslationLayer {
    fmt: wgpu::TextureFormat,
    pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    key: Option<Key>,
    prepared: Option<(wgpu::BindGroup, [u32; 4])>,
}
impl TranslationLayer {
    fn new(d: &wgpu::Device, fmt: wgpu::TextureFormat) -> Self {
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("translation mask"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let sm = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("translation glyph composite"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("final translation"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &sm,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &sm,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: fmt,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Self {
            fmt,
            pipe,
            layout,
            key: None,
            prepared: None,
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn append(
        slot: &mut Option<Self>,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        fmt: wgpu::TextureFormat,
        w: u32,
        h: u32,
        mode: VisualMode,
        song: &LyricSong,
        t: f32,
        o: MotionOptions,
        atlas: &mut GlyphAtlas,
    ) {
        if !supported(mode) || !o.translation {
            return;
        }
        let Some((line, text)) = selection(song, t, mode) else {
            return;
        };
        let layer = slot.get_or_insert_with(|| Self::new(d, fmt));
        if layer.fmt != fmt {
            *layer = Self::new(d, fmt);
        }
        let key = Key {
            song: song.revision,
            line,
            w,
            h,
            scale: o.font_scale.to_bits(),
            serif: o.serif,
            bold: o.bold,
            day: o.daylight,
            mode: mode as i32,
        };
        if layer.key != Some(key) {
            layer.prepared = raster(atlas, text, mode, w, h, o).map(|p| {
                let size = wgpu::Extent3d {
                    width: p.w,
                    height: p.h,
                    depth_or_array_layers: 1,
                };
                let tex = d.create_texture(&wgpu::TextureDescriptor {
                    label: Some("shaped translation"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: if fmt.is_srgb() {
                        wgpu::TextureFormat::Rgba8UnormSrgb
                    } else {
                        wgpu::TextureFormat::Rgba8Unorm
                    },
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                q.write_texture(
                    tex.as_image_copy(),
                    &p.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * p.w),
                        rows_per_image: Some(p.h),
                    },
                    size,
                );
                let view = tex.create_view(&Default::default());
                (
                    d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &layer.layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        }],
                    }),
                    [p.x, p.y, p.w, p.h],
                )
            });
            layer.key = Some(key);
        }
        if let Some((bind, [x, y, w, h])) = &layer.prepared {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("translation after final scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&layer.pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.set_viewport(*x as f32, *y as f32, *w as f32, *h as f32, 0., 1.);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    use crate::lyrics::build_song_from_lrc;
    use crate::vulkan_test::{fidelity_target, readback_rgba};
    use VisualMode::*;

    #[test]
    fn translation_is_timed_text_not_a_guess_from_the_original() {
        let song=build_song_from_lrc(r#"{"lines":[{"t":1000,"d":1000,"x":"Hello!","tr":"你好"},{"t":4000,"d":1000,"x":"English only"},{"t":6000,"d":1000,"x":"end","tr":"// —"},{"t":9000,"d":1000,"x":"再来","tr":"Again"}]}"#,15000).unwrap();
        assert_eq!(selection(&song, 0.2, Cappella), None);
        assert_eq!(selection(&song, 1.3, Cappella), Some((0, "你好")));
        assert_eq!(selection(&song, 3.7, Cappella), Some((0, "你好")));
        assert_eq!(selection(&song, 4.8, Cappella), None);
        assert_eq!(selection(&song, 6.2, Cappella), None);
        assert_eq!(selection(&song, 9.6, Cappella), Some((3, "Again")));
        assert_eq!(selection(&song, 1.3, Cappella), Some((0, "你好"))); // rewind is not history-dependent
        assert_eq!(selection(&song, 12., Cappella), Some((3, "Again"))); // Web recentCompletedLine
        assert_eq!(selection(&song, 3.7, Hanabi), Some((0, "你好")));
        assert_eq!(selection(&song, 12., Hanabi), None);
        assert_eq!(selection(&song, 12., Tempera), None);
        assert!(selection(&song, f32::NAN, Cappella).is_none());
    }

    #[test]
    fn bounds_wrap_and_reject_empty_images_at_both_aspect_ratios() {
        let mut atlas = GlyphAtlas::new();
        let long = "First line with a long English translation that must wrap at the panel edge.\n这行是真译文，不能跑到屏幕外。";
        for (w, h) in [(512, 288), (288, 512)] {
            let img = raster(&mut atlas, long, Machi, w, h, MotionOptions::default()).unwrap();
            assert!(img.x + img.w <= w && img.y + img.h <= h && img.y > h / 2);
            assert!(img.h > 35 && img.rgba.chunks_exact(4).any(|p| p[3] > 145));
        }
    }

    #[test]
    #[ignore = "requires a Vulkan device and system fonts"]
    fn vulkan_final_passes_translation_on_off_on_and_negative_controls() {
        let (d, q, landscape) = fidelity_target();
        let format = landscape.format();
        let a = build_song_from_lrc(
            r#"{"lines":[{"t":1000,"d":1500,"x":"Original","tr":"Follow the river"}]}"#,
            8000,
        )
        .unwrap();
        let b = build_song_from_lrc(
            r#"{"lines":[{"t":1000,"d":1500,"x":"Original","tr":"换一行真正的翻译"}]}"#,
            8000,
        )
        .unwrap();
        let english = build_song_from_lrc("[00:01.00]Only the English original", 8000).unwrap();
        let mut atlas = GlyphAtlas::new();
        let portrait = d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 288,
                height: 512,
                depth_or_array_layers: 1,
            },
            format,
            dimension: wgpu::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        for dst in [&landscape, &portrait] {
            let target = dst.create_view(&Default::default());
            let (w, h) = (dst.width(), dst.height());
            for mode in [
                Sonnet, Lumiere, Classic, Nebbia, Cappella, Claddagh, Hanabi, Machi, Metaphor,
                Tempera, Diorama, Tune, Fume,
            ] {
                let mut layer = None;
                let mut render = |song: &LyricSong, t, on, mode| {
                    let mut enc = d.create_command_encoder(&Default::default());
                    {
                        let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: None,
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &target,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color {
                                        r: 0.21,
                                        g: 0.26,
                                        b: 0.32,
                                        a: 1.,
                                    }),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            timestamp_writes: None,
                            depth_stencil_attachment: None,
                            occlusion_query_set: None,
                        });
                    }
                    TranslationLayer::append(
                        &mut layer,
                        &d,
                        &q,
                        &mut enc,
                        &target,
                        format,
                        w,
                        h,
                        mode,
                        song,
                        t,
                        MotionOptions {
                            translation: on,
                            ..Default::default()
                        },
                        &mut atlas,
                    );
                    readback_rgba(&d, &q, dst, enc)
                };
                let normal = render(&a, 1.5, true, mode);
                let off = render(&a, 1.5, false, mode);
                let repeat = render(&a, 1.5, true, mode);
                assert!(normal == repeat);
                let other = render(&b, 1.5, true, mode);
                let original_only = render(&english, 1.5, true, mode);
                assert!(original_only == off);
                let no_line = render(&a, 0.5, true, mode);
                assert!(no_line == off);
                assert!(render(&a, 1.5, true, mode) == normal);
                let equal_top = (0..((w * h / 2 * 4) as usize)).all(|i| off[i] == normal[i]);
                let n = normal
                    .chunks_exact(4)
                    .zip(off.chunks_exact(4))
                    .filter(|(p, q)| p != q)
                    .count();
                let glyph = normal
                    .chunks_exact(4)
                    .zip(other.chunks_exact(4))
                    .filter(|(p, q)| p != q)
                    .count();
                assert!(
                    equal_top && n > 40 && glyph > 40,
                    "{mode:?} {w}x{h}: {n}, {glyph}"
                );
                for skip in [Still, Partita, Tilt, Cadenza, Monet, Pendolo, Miro] {
                    assert!(render(&a, 1.5, true, skip) == off);
                }
                eprintln!(
                    "{w}x{h} {mode:?} on/off pixels {n}, different real translations {glyph}"
                );
            }
        }
    }
}
