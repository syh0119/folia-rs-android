// Multi-pass wgpu renderer for official Folia Sonnet:
//   Pass 1: instanced primitives + glyphs -> fg_tex (Rgba16Float, premultiplied)
//   Pass 2: separable Gaussian blur (H + V) -> glow_tex (half-res Rgba16Float)
//   Pass 3: sonnet_post.wgsl (mono-glitch + lens distortion/dispersion + Screen glow + vignette + grain) -> swap_view

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::decor::PrimInstance;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct PrimUniforms {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct BlurUniforms {
    texel_dir: [f32; 2],
    radius: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct PostUniforms {
    pub resolution: [f32; 2],
    pub time: f32,
    pub distortion: f32,
    pub dispersion: f32,
    pub glow_alpha: f32,
    pub glitch_amount: f32,
    pub glitch_seed: f32,
    pub blur_amount: f32,
    pub vignette: f32,
    pub grain: f32,
    pub scene_alpha: f32,
}

struct Targets {
    width: u32,
    height: u32,
    fg_view: wgpu::TextureView,
    glow_a_view: wgpu::TextureView,
    glow_b_view: wgpu::TextureView,
    glow_w: u32,
    glow_h: u32,
}

impl Targets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let mk = |label: &str, w: u32, h: u32| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            tex.create_view(&wgpu::TextureViewDescriptor::default())
        };
        let gw = (width / 2).max(1);
        let gh = (height / 2).max(1);
        Self {
            width,
            height,
            fg_view: mk("sonnet-fg", width, height),
            glow_a_view: mk("sonnet-glow-a", gw, gh),
            glow_b_view: mk("sonnet-glow-b", gw, gh),
            glow_w: gw,
            glow_h: gh,
        }
    }
}

pub struct SonnetGpu {
    prim_pipe: wgpu::RenderPipeline,
    overlay_pipe: wgpu::RenderPipeline,
    prim_bgl: wgpu::BindGroupLayout,
    prim_ubuf: wgpu::Buffer,
    inst_buf: wgpu::Buffer,
    inst_cap: usize,

    blur_pipe: wgpu::RenderPipeline,
    blur_bgl: wgpu::BindGroupLayout,
    blur_h_ubuf: wgpu::Buffer,
    blur_v_ubuf: wgpu::Buffer,

    post_pipe: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_ubuf: wgpu::Buffer,

    sampler: wgpu::Sampler,
    targets: Option<Targets>,
}

impl SonnetGpu {
    pub fn new(device: &wgpu::Device, swap_format: wgpu::TextureFormat) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sonnet-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // 1. Primitive + glyph pipeline
        let prim_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sonnet-prim-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sonnet_prim.wgsl").into()),
        });
        let prim_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sonnet-prim-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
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
        let prim_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonnet-prim-pl"),
            bind_group_layouts: &[&prim_bgl],
            push_constant_ranges: &[],
        });
        let inst_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
        ];
        let primitive_pipeline = |format| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sonnet-prim-pipe"),
            layout: Some(&prim_pl),
            vertex: wgpu::VertexState {
                module: &prim_shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PrimInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &inst_attrs,
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &prim_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let prim_pipe = primitive_pipeline(wgpu::TextureFormat::Rgba16Float);
        let overlay_pipe = primitive_pipeline(swap_format);
        let prim_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sonnet-prim-ubuf"),
            contents: bytemuck::bytes_of(&PrimUniforms { viewport: [1280.0, 720.0], _pad: [0.0; 2] }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let inst_cap = 2048usize;
        let inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sonnet-inst-buf"),
            size: (inst_cap * std::mem::size_of::<PrimInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 2. Post + Blur shader module
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sonnet-post-wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sonnet_post.wgsl").into()),
        });

        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sonnet-blur-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
        let blur_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonnet-blur-pl"),
            bind_group_layouts: &[&blur_bgl],
            push_constant_ranges: &[],
        });
        let blur_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sonnet-blur-pipe"),
            layout: Some(&blur_pl),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_full"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_blur"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let blur_h_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sonnet-blur-h"),
            contents: bytemuck::bytes_of(&BlurUniforms { texel_dir: [0.001, 0.0], radius: 1.5, _pad: 0.0 }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let blur_v_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sonnet-blur-v"),
            contents: bytemuck::bytes_of(&BlurUniforms { texel_dir: [0.0, 0.001], radius: 1.5, _pad: 0.0 }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sonnet-post-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sonnet-post-pl"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });
        let post_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sonnet-post-pipe"),
            layout: Some(&post_pl),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_full"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_composite"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: swap_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let post_ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sonnet-post-ubuf"),
            contents: bytemuck::bytes_of(&PostUniforms {
                resolution: [1280.0, 720.0],
                time: 0.0,
                distortion: 0.22,
                dispersion: 0.32,
                glow_alpha: 0.36,
                glitch_amount: 0.0,
                glitch_seed: 0.0,
                blur_amount: 0.0,
                vignette: 0.22,
                grain: 0.035,
                scene_alpha: 1.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            prim_pipe,
            overlay_pipe,
            prim_bgl,
            prim_ubuf,
            inst_buf,
            inst_cap,
            blur_pipe,
            blur_bgl,
            blur_h_ubuf,
            blur_v_ubuf,
            post_pipe,
            post_bgl,
            post_ubuf,
            sampler,
            targets: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        bg_view: &wgpu::TextureView,
        swap_view: &wgpu::TextureView,
        atlas_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        logical_viewport: [f32; 2],
        instances: &[PrimInstance],
        overlay_start: usize,
        post: PostUniforms,
    ) {
        let need_alloc = self.targets.as_ref().is_none_or(|t| t.width != width || t.height != height);
        if need_alloc {
            self.targets = Some(Targets::new(device, width, height));
        }
        let targets = self.targets.as_ref().unwrap();

        if instances.len() > self.inst_cap {
            self.inst_cap = instances.len().next_power_of_two().max(2048);
            self.inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("sonnet-inst-buf"),
                size: (self.inst_cap * std::mem::size_of::<PrimInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !instances.is_empty() {
            queue.write_buffer(&self.inst_buf, 0, bytemuck::cast_slice(instances));
        }

        queue.write_buffer(
            &self.prim_ubuf,
            0,
            bytemuck::bytes_of(&PrimUniforms { viewport: logical_viewport, _pad: [0.0; 2] }),
        );

        // Pass 1: Render foreground primitives & glyphs to transparent fg_view
        let prim_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.prim_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.prim_ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(atlas_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sonnet-fg-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.fg_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if overlay_start > 0 {
                pass.set_pipeline(&self.prim_pipe);
                pass.set_bind_group(0, &prim_bg, &[]);
                pass.set_vertex_buffer(0, self.inst_buf.slice(..));
                pass.draw(0..6, 0..overlay_start as u32);
            }
        }

        // Pass 2: Separable Gaussian blur for Screen glow (and fast-blur transition)
        let blur_rad = 1.6 + (post.blur_amount / 14.0) * 3.8;
        queue.write_buffer(
            &self.blur_h_ubuf,
            0,
            bytemuck::bytes_of(&BlurUniforms {
                texel_dir: [1.0 / targets.glow_w as f32, 0.0],
                radius: blur_rad,
                _pad: 0.0,
            }),
        );
        queue.write_buffer(
            &self.blur_v_ubuf,
            0,
            bytemuck::bytes_of(&BlurUniforms {
                texel_dir: [0.0, 1.0 / targets.glow_h as f32],
                radius: blur_rad,
                _pad: 0.0,
            }),
        );

        let blur_h_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.blur_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.blur_h_ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.fg_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sonnet-blur-h-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.glow_a_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blur_pipe);
            pass.set_bind_group(0, &blur_h_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        let blur_v_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.blur_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.blur_v_ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.glow_a_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sonnet-blur-v-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.glow_b_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.blur_pipe);
            pass.set_bind_group(0, &blur_v_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 3: Official Sonnet PostProcess composite -> swap_view
        queue.write_buffer(&self.post_ubuf, 0, bytemuck::bytes_of(&post));
        let post_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.post_ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bg_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.fg_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.glow_b_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sonnet-post-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.post_pipe);
            pass.set_bind_group(0, &post_bg, &[]);
            pass.draw(0..3, 0..1);
            // The credits and outer frame are siblings of the lyric scene.
            // Draw directly on the composite, without lyric blur or fading.
            if overlay_start < instances.len() {
                pass.set_pipeline(&self.overlay_pipe);
                pass.set_bind_group(0, &prim_bg, &[]);
                pass.set_vertex_buffer(0, self.inst_buf.slice(..));
                pass.draw(0..6, overlay_start as u32..instances.len() as u32);
            }
        }
    }
}
