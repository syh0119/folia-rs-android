//! Monet (莫奈) album portrait GPU stage — renders the framed cover art with
//! `object-cover` aspect crop, rounded-rectangle SDF antialiasing, and subtle pendulum sway.

use bytemuck::{Pod, Zeroable};

const PORTRAIT_WGSL: &str = r#"
struct PortraitUniforms {
    screen_size: vec2<f32>,
    center_px: vec2<f32>,
    half_size_px: vec2<f32>,
    radius_px: f32,
    angle_rad: f32,
    opacity: f32,
    cover_aspect: f32,
    has_cover: f32,
    _pad: f32,
    fallback_color: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: PortraitUniforms;
@group(0) @binding(1) var cover_tex: texture_2d<f32>;
@group(0) @binding(2) var cover_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let unit = quad[vid];
    let pad = 2.0;
    let padded_half = u.half_size_px + vec2<f32>(pad, pad);
    let local_px = unit * padded_half;

    let c = cos(u.angle_rad);
    let s = sin(u.angle_rad);
    let rotated = vec2<f32>(
        local_px.x * c - local_px.y * s,
        local_px.x * s + local_px.y * c,
    );
    let screen_px = u.center_px + rotated;
    let ndc = vec2<f32>(
        (screen_px.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (screen_px.y / max(u.screen_size.y, 1.0)) * 2.0,
    );

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_px = local_px;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (u.opacity <= 0.002) {
        discard;
    }

    let r = min(u.radius_px, min(u.half_size_px.x, u.half_size_px.y));
    let q = abs(in.local_px) - (u.half_size_px - vec2<f32>(r, r));
    let dist = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
    let cov = smoothstep(0.75, -0.75, dist);
    if (cov <= 0.002) {
        discard;
    }

    var rgb = u.fallback_color.rgb;
    var base_a = u.fallback_color.a;

    if (u.has_cover >= 0.5) {
        let uv01 = in.local_px / max(u.half_size_px * 2.0, vec2<f32>(1.0, 1.0)) + vec2<f32>(0.5, 0.5);
        let box_aspect = u.half_size_px.x / max(u.half_size_px.y, 1.0);
        let cover_aspect = max(u.cover_aspect, 0.01);
        var uv = uv01;
        if (cover_aspect > box_aspect) {
            let scale_x = box_aspect / cover_aspect;
            uv.x = (uv01.x - 0.5) * scale_x + 0.5;
        } else {
            let scale_y = cover_aspect / box_aspect;
            uv.y = (uv01.y - 0.5) * scale_y + 0.5;
        }
        let texel = textureSampleLevel(cover_tex, cover_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        rgb = texel.rgb;
        base_a = texel.a;
    }

    let alpha = clamp(base_a * cov * u.opacity, 0.0, 1.0);
    if (alpha <= 0.002) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PortraitUniforms {
    screen_size: [f32; 2],
    center_px: [f32; 2],
    half_size_px: [f32; 2],
    radius_px: f32,
    angle_rad: f32,
    opacity: f32,
    cover_aspect: f32,
    has_cover: f32,
    _pad: f32,
    fallback_color: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct MonetPortraitDraw {
    pub center_px: [f32; 2],
    pub half_size_px: [f32; 2],
    pub radius_px: f32,
    pub angle_rad: f32,
    pub opacity: f32,
    pub fallback_color: [f32; 4],
}

pub struct MonetPortraitStage {
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipeline: wgpu::RenderPipeline,
    swap_format: wgpu::TextureFormat,
    uniform_buf: wgpu::Buffer,
    sampler: wgpu::Sampler,
    cover_tex: wgpu::Texture,
    cover_size: (u32, u32),
    has_cover: bool,
    bind_group: wgpu::BindGroup,
}

impl MonetPortraitStage {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, swap_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("monet_portrait_wgsl"),
            source: wgpu::ShaderSource::Wgsl(PORTRAIT_WGSL.into()),
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("monet_portrait_layout"),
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

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("monet_portrait_pipeline_layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let pipeline = Self::build_pipeline(device, &shader, &pipeline_layout, swap_format);

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("monet_portrait_uniform"),
            size: std::mem::size_of::<PortraitUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("monet_portrait_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let cover_tex = Self::alloc_cover_texture(device, queue, &[0, 0, 0, 0], 1, 1);
        let cover_view = cover_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = Self::make_bind_group(device, &layout, &uniform_buf, &cover_view, &sampler);

        Self {
            shader,
            layout,
            pipeline_layout,
            pipeline,
            swap_format,
            uniform_buf,
            sampler,
            cover_tex,
            cover_size: (1, 1),
            has_cover: false,
            bind_group,
        }
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        self.pipeline = Self::build_pipeline(device, &self.shader, &self.pipeline_layout, swap_format);
    }

    pub fn set_cover_art(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) {
        let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() < expected
            || crate::modes::is_host_cover_placeholder(rgba, width, height)
        {
            self.has_cover = false;
            return;
        }
        let pixels = &rgba[..expected];
        if self.cover_size == (width, height) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.cover_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        } else {
            self.cover_tex = Self::alloc_cover_texture(device, queue, pixels, width, height);
            let cover_view = self.cover_tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.bind_group =
                Self::make_bind_group(device, &self.layout, &self.uniform_buf, &cover_view, &self.sampler);
            self.cover_size = (width, height);
        }
        self.has_cover = true;
    }

    pub fn has_cover(&self) -> bool {
        self.has_cover
    }

    pub fn prepare(
        &self,
        queue: &wgpu::Queue,
        screen_w: f32,
        screen_h: f32,
        draw: MonetPortraitDraw,
    ) {
        let uniforms = PortraitUniforms {
            screen_size: [screen_w.max(1.0), screen_h.max(1.0)],
            center_px: draw.center_px,
            half_size_px: draw.half_size_px,
            radius_px: draw.radius_px,
            angle_rad: draw.angle_rad,
            opacity: draw.opacity,
            cover_aspect: self.cover_size.0 as f32 / (self.cover_size.1.max(1) as f32),
            has_cover: if self.has_cover { 1.0 } else { 0.0 },
            _pad: 0.0,
            fallback_color: draw.fallback_color,
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));
    }

    pub fn draw<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.draw(0..6, 0..1);
    }

    fn alloc_cover_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> wgpu::Texture {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("monet_portrait_cover"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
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
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        tex
    }

    fn make_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform_buf: &wgpu::Buffer,
        cover_view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("monet_portrait_bind"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(cover_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn build_pipeline(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("monet_portrait_pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }
}
