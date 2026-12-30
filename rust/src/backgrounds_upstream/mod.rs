#![allow(dead_code, clippy::all)]

// Upstream Techuouo520/Folia-rust shared backgrounds (trimmed to requested 3 modes):
// 0 = Off (暗场)
// 1 = Latent (隐现): Paper mesh-gradient + 4x4 Bayer warp dither with cover-derived 6-color palette
// 2 = Monet (莫奈): album cover with 240s drift, or the shader's gradient without artwork

const LATENT_WGSL: &str = include_str!("shaders/latent.wgsl");
const MONET_WGSL: &str = include_str!("shaders/monet.wgsl");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgMode {
    Off = 0,
    Latent = 1,
    Monet = 2,
}

impl BgMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Latent,
            2 => Self::Monet,
            _ => Self::Off,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LatentUniforms {
    resolution: [f32; 2],
    pixel_ratio: f32,
    mesh_time: f32,
    dither_time: f32,
    distortion: f32,
    swirl: f32,
    dither_size: f32,
    dither_opacity: f32,
    show_mesh: f32,
    show_dither: f32,
    overlay: f32,
    mesh_scale: f32,
    dither_scale: f32,
    saturate: f32,
    brightness: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
    _pad3: f32,
    dither_back: [f32; 4],
    dither_front: [f32; 4],
    overlay_color: [f32; 4],
    mesh: [[f32; 4]; 6],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MonetUniforms {
    size: [f32; 4],
    drift: [f32; 4],
    background: [f32; 4],
    primary: [f32; 4],
    accent: [f32; 4],
    placement: [f32; 4],
}

// The bind group retains the texture. Drop it and its derived colours together.
struct BackgroundCover {
    bind: wgpu::BindGroup,
    size: (u32, u32),
    palette: [[f32; 4]; 6],
}

const DEFAULT_PALETTE: [[f32; 4]; 6] = [
    [0.09, 0.11, 0.24, 1.0],
    [0.24, 0.15, 0.36, 1.0],
    [0.10, 0.22, 0.34, 1.0],
    [0.42, 0.24, 0.22, 1.0],
    [0.14, 0.16, 0.28, 1.0],
    [0.32, 0.28, 0.48, 1.0],
];

pub struct UpstreamBackgroundsEngine {
    latent_pipe: wgpu::RenderPipeline,
    latent_canvas_pipe: wgpu::RenderPipeline,
    latent_buf: wgpu::Buffer,
    latent_bind: wgpu::BindGroup,

    _canvas_tex: wgpu::Texture,
    canvas_view: wgpu::TextureView,

    cover: Option<BackgroundCover>,

    monet_bgl: wgpu::BindGroupLayout,
    monet_sampler: wgpu::Sampler,
    monet_pipe: wgpu::RenderPipeline,
    monet_buf: wgpu::Buffer,
    canvas_bind: wgpu::BindGroup,

    // Monotonic integrated background clocks (never multiply large song_time by fluctuating audio_power!)
    elapsed: f64,
    motion: motion::Motion,
    drift: drift::Drift,
}

impl UpstreamBackgroundsEngine {
    pub fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bg_linear_clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let canvas_format = wgpu::TextureFormat::Rgba8Unorm;
        let canvas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bg_live_canvas"),
            size: wgpu::Extent3d { width: 640, height: 360, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: canvas_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let canvas_view = canvas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let uni_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bg_uni_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uni_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bg_uni_pl"),
            bind_group_layouts: &[&uni_bgl],
            push_constant_ranges: &[],
        });

        let latent_mod = shader(device, "bg_latent", LATENT_WGSL);
        let latent_pipe = fs_pipe(device, &uni_pl, &latent_mod, "vs", "fragment", format, wgpu::BlendState::REPLACE);
        let latent_canvas_pipe =
            fs_pipe(device, &uni_pl, &latent_mod, "vs", "fragment", canvas_format, wgpu::BlendState::REPLACE);
        let latent_buf = uni_buf(device, "bg_latent_uni", std::mem::size_of::<LatentUniforms>() as u64);
        let latent_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg_latent_bg"),
            layout: &uni_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: latent_buf.as_entire_binding() }],
        });

        let monet_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bg_monet_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let monet_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bg_monet_pl"),
            bind_group_layouts: &[&monet_bgl],
            push_constant_ranges: &[],
        });
        let monet_mod = shader(device, "bg_monet", MONET_WGSL);
        let monet_pipe = fs_pipe(device, &monet_pl, &monet_mod, "vs", "fs", format, wgpu::BlendState::REPLACE);
        let monet_buf = uni_buf(device, "bg_monet_uni", std::mem::size_of::<MonetUniforms>() as u64);
        let canvas_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg_monet_bg"),
            layout: &monet_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: monet_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&canvas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&linear_sampler) },
            ],
        });

        Self {
            latent_pipe,
            latent_canvas_pipe,
            latent_buf,
            latent_bind,
            _canvas_tex: canvas_tex,
            canvas_view,
            cover: None,
            monet_bgl,
            monet_sampler: linear_sampler,
            monet_pipe,
            monet_buf,
            canvas_bind,
            elapsed: 0.0,
            motion: Default::default(),
            drift: Default::default(),
        }
    }

    pub(crate) fn clear_cover(&mut self) {
        self.cover = None;
    }

    pub fn set_cover_art(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, rgba: &[u8], width: u32, height: u32) {
        if crate::modes::is_host_cover_placeholder(rgba, width, height) {
            self.clear_cover();
            return;
        }
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return;
        }
        // Sample 6 balanced points from the album cover for Latent (隐现) mesh palette
        let mut palette = [[0.0; 4]; 6];
        let coords = [(0.2, 0.2), (0.8, 0.2), (0.5, 0.5), (0.2, 0.8), (0.8, 0.8), (0.5, 0.25)];
        for (slot, (fx, fy)) in coords.into_iter().enumerate() {
            let x = ((width as f32 * fx) as u32).min(width - 1);
            let y = ((height as f32 * fy) as u32).min(height - 1);
            let idx = ((y * width + x) * 4) as usize;
            let r = (rgba[idx] as f32 / 255.0).clamp(0.06, 0.92);
            let g = (rgba[idx + 1] as f32 / 255.0).clamp(0.06, 0.92);
            let b = (rgba[idx + 2] as f32 / 255.0).clamp(0.06, 0.92);
            palette[slot] = [r, g, b, 1.0];
        }

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bg_album_cover"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba[..(width * height * 4) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg_monet_cover_bg"),
            layout: &self.monet_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.monet_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.monet_sampler) },
            ],
        });
        self.cover = Some(BackgroundCover { bind, size: (width, height), palette });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        mode: BgMode,
        dt: f32,
        audio: &AudioFrame,
        paused: bool,
        daylight: bool,
    ) {
        if mode == BgMode::Off || width == 0 || height == 0 {
            return;
        }
        self.elapsed += f64::from(dt);
        // A zero step is an explicitly frozen compositor frame. Avoid advancing
        // the motion integrator even on the first frame of a paused track.
        let driven = if paused && dt == 0.0 { self.motion.snapshot() }
            else { self.motion.drive(audio, paused, self.elapsed * 1000.0, false) };
        let light = crate::lumiere_upstream::core::Theme::DAYLIGHT;
        let rgba = |c: crate::lumiere_upstream::core::Rgb| {
            [c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0, 1.0]
        };
        let bg = if daylight { rgba(light.background) } else { [0.035, 0.035, 0.045, 1.0] };
        let primary = if daylight { rgba(light.primary) } else { [0.95, 0.95, 0.96, 1.0] };
        // Daylight follows upstream Latent's cover-theme color resolution.
        let cover = self.cover.as_ref();
        let palette = cover.map_or(&DEFAULT_PALETTE, |art| &art.palette);
        let day_primary = if cover.is_some() { palette[0] } else { rgba(light.secondary) };
        let day_secondary = if cover.is_some() { palette[1] } else { primary };
        let day_mesh = [day_primary, day_secondary,
            if cover.is_some() { palette[2] } else { day_primary },
            if cover.is_some() { palette[3] } else { day_secondary },
            bg, rgba(light.accent)];
        let w = width as f32;
        let h = height as f32;

        let make_latent = |rw: f32, rh: f32, for_canvas: bool| LatentUniforms {
            resolution: [rw, rh],
            pixel_ratio: 1.5,
            mesh_time: driven.mesh_time,
            dither_time: driven.dither_time,
            distortion: 0.8 + driven.power * 0.62,
            swirl: 0.1 + driven.mid * 0.38,
            dither_size: (2.5 - driven.bass * 2.5 * 0.34).max(0.5),
            dither_opacity: if for_canvas { 0.0 } else { (0.55 + driven.bass * 0.25).min(1.0) },
            show_mesh: 1.0,
            show_dither: if for_canvas { 0.0 } else { 1.0 },
            overlay: if for_canvas { 0.0 } else { 0.35 },
            mesh_scale: 1.025 + driven.power * 0.018,
            dither_scale: 1.015 + driven.bass * 0.025,
            saturate: 1.04 + driven.mid * 0.34,
            brightness: 0.94 + driven.power * 0.16,
            _pad0: 0.0,
            _pad1: 0.0,
            _pad2: 0.0,
            _pad3: 0.0,
            dither_back: bg,
            dither_front: if daylight { day_primary } else { [0.85, 0.78, 0.96, 1.0] },
            overlay_color: bg,
            mesh: if daylight { day_mesh } else { *palette },
        };

        match mode {
            BgMode::Off => {}
            BgMode::Latent => {
                let u = make_latent(w, h, false);
                queue.write_buffer(&self.latent_buf, 0, bytemuck::bytes_of(&u));
                let mut rpass = clear_pass(encoder, target, "bg_latent_pass", wgpu::Color::BLACK);
                rpass.set_pipeline(&self.latent_pipe);
                rpass.set_bind_group(0, &self.latent_bind, &[]);
                rpass.draw(0..3, 0..1);
            }
            BgMode::Monet => {
                if cover.is_none() {
                    let cu = make_latent(640.0, 360.0, true);
                    queue.write_buffer(&self.latent_buf, 0, bytemuck::bytes_of(&cu));
                    let mut cpass = clear_pass(encoder, &self.canvas_view, "bg_monet_src", wgpu::Color::BLACK);
                    cpass.set_pipeline(&self.latent_canvas_pipe);
                    cpass.set_bind_group(0, &self.latent_bind, &[]);
                    cpass.draw(0..3, 0..1);
                }
                let [dx, dy, sc] = self.drift.at(self.elapsed, 0.5);
                let (cw, ch) = cover.map_or((640, 360), |art| art.size);
                let mu = MonetUniforms {
                    size: [w, h, cw as f32, ch as f32],
                    drift: [dx, dy, sc, 0.74],
                    background: bg, primary,
                    accent: if daylight { rgba(light.accent) } else { palette[3] },
                    placement: [0.0, 0.0, 0.0, f32::from(cover.is_some())],
                };
                queue.write_buffer(&self.monet_buf, 0, bytemuck::bytes_of(&mu));
                let mut rpass = clear_pass(encoder, target, "bg_monet_pass", wgpu::Color::BLACK);
                rpass.set_pipeline(&self.monet_pipe);
                rpass.set_bind_group(0, cover.map_or(&self.canvas_bind, |art| &art.bind), &[]);
                rpass.draw(0..3, 0..1);
            }
        }
    }
}

fn shader(device: &wgpu::Device, label: &str, src: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    })
}

fn uni_buf(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn fs_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    vs: &str,
    fs: &str,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn clear_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    label: &str,
    color: wgpu::Color,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(color), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

mod drift;
pub(crate) mod motion;
use crate::lumiere_upstream::core::AudioFrame;
