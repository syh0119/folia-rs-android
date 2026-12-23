//! wgpu Vulkan MRT + Fullscreen Halftone Develop pipeline for Metaphor (`createMetaphorRuntime.js`).

use bytemuck::{Pod, Zeroable};

use crate::metaphor_upstream::diagrams::{ShapeInstance, MAX_GPU_SHAPES};
use crate::metaphor_upstream::typography::{BuiltAtlas, GlyphVertex};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ShapeFrameUniform {
    pub view_proj: [[f32; 4]; 4],
    pub accent_wobble: [f32; 4], // xyz = accent, w = wobble
    pub params: [f32; 4],        // x = time_8hz
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct GlyphUniform {
    pub view_proj: [[f32; 4]; 4],
    pub timing: [f32; 4], // x = time, y = reveal, z = melt, w = pop
    pub shake: [f32; 4],  // x = time_8hz, y = wobble
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct DevelopUniform {
    pub res_dpr_time: [f32; 4],       // w, h, dpr, time
    pub flow_grain_dot_ang: [f32; 4], // flow, grain, dot, angle
    pub fx: [f32; 4],                 // flood, invert, seed, see_through
    pub paper: [f32; 4],              // xyz = paper, w = swap_is_srgb
    pub ink: [f32; 4],
    pub accent: [f32; 4],
    pub tone: [f32; 4],
}

pub struct MetaphorCueGpu {
    pub vbuf: wgpu::Buffer,
    pub ibuf: wgpu::Buffer,
    pub index_count: u32,
    pub _atlas_tex: wgpu::Texture,
    pub atlas_view: wgpu::TextureView,
    pub bg: wgpu::BindGroup,
}

struct FieldTargets {
    width: u32,
    height: u32,
    _field_tex: wgpu::Texture,
    field_view: wgpu::TextureView,
    _tint_tex: wgpu::Texture,
    tint_view: wgpu::TextureView,
    dev_bg: wgpu::BindGroup,
}

pub struct MetaphorGpu {
    shader: wgpu::ShaderModule,
    shape_pipe: wgpu::RenderPipeline,
    glyph_pipe: wgpu::RenderPipeline,
    dev_pl: wgpu::PipelineLayout,
    dev_pipe_opaque: wgpu::RenderPipeline,
    dev_pipe_cutout: wgpu::RenderPipeline,
    swap_format: wgpu::TextureFormat,

    glyph_bgl: wgpu::BindGroupLayout,
    dev_bgl: wgpu::BindGroupLayout,
    linear_samp: wgpu::Sampler,
    glyph_samp: wgpu::Sampler,

    quad_vbuf: wgpu::Buffer,
    quad_ibuf: wgpu::Buffer,
    shape_inst_buf: wgpu::Buffer,

    shape_ubuf: wgpu::Buffer,
    shape_bg: wgpu::BindGroup,
    glyph_ubuf: wgpu::Buffer,
    dev_ubuf: wgpu::Buffer,

    targets: Option<FieldTargets>,
}

const ADDITIVE_ONE_ONE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

impl MetaphorGpu {
    pub fn new(device: &wgpu::Device, _queue: &wgpu::Queue, swap_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("metaphor_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/metaphor.wgsl").into()),
        });

        let linear_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("metaphor_linear_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let glyph_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("metaphor_glyph_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let shape_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("metaphor_shape_bgl"),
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

        let glyph_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("metaphor_glyph_bgl"),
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

        let dev_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("metaphor_dev_bgl"),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shape_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("metaphor_shape_pl"),
            bind_group_layouts: &[&shape_bgl],
            push_constant_ranges: &[],
        });

        let glyph_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("metaphor_glyph_pl"),
            bind_group_layouts: &[&glyph_bgl],
            push_constant_ranges: &[],
        });

        let dev_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("metaphor_dev_pl"),
            bind_group_layouts: &[&dev_bgl],
            push_constant_ranges: &[],
        });

        let mrt_targets = [
            Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: Some(ADDITIVE_ONE_ONE),
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: Some(ADDITIVE_ONE_ONE),
                write_mask: wgpu::ColorWrites::ALL,
            }),
        ];

        let shape_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("metaphor_shape_pipe"),
            layout: Some(&shape_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shape"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        }],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<ShapeInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x2,
                                offset: 0,
                                shader_location: 1,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x2,
                                offset: 8,
                                shader_location: 2,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x2,
                                offset: 16,
                                shader_location: 3,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x2,
                                offset: 24,
                                shader_location: 4,
                            },
                            wgpu::VertexAttribute {
                                format: wgpu::VertexFormat::Float32x2,
                                offset: 32,
                                shader_location: 5,
                            },
                        ],
                    },
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_shape"),
                targets: &mrt_targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let glyph_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("metaphor_glyph_pipe"),
            layout: Some(&glyph_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_glyph"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlyphVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 8,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 16,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 24,
                            shader_location: 3,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 32,
                            shader_location: 4,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 44,
                            shader_location: 5,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 52,
                            shader_location: 6,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_glyph"),
                targets: &mrt_targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let (dev_pipe_opaque, dev_pipe_cutout) =
            Self::mk_dev_pipes(device, &shader, &dev_pl, swap_format);

        let quad_verts: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let quad_idx: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let quad_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_quad_vb"),
            size: std::mem::size_of_val(&quad_verts) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        _queue.write_buffer(&quad_vbuf, 0, bytemuck::cast_slice(&quad_verts));

        let quad_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_quad_ib"),
            size: std::mem::size_of_val(&quad_idx) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        _queue.write_buffer(&quad_ibuf, 0, bytemuck::cast_slice(&quad_idx));

        let shape_inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_shape_inst"),
            size: (MAX_GPU_SHAPES * std::mem::size_of::<ShapeInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shape_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_shape_ubuf"),
            size: std::mem::size_of::<ShapeFrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shape_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("metaphor_shape_bg"),
            layout: &shape_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: shape_ubuf.as_entire_binding(),
            }],
        });

        let glyph_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_glyph_ubuf"),
            size: std::mem::size_of::<GlyphUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let dev_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_dev_ubuf"),
            size: std::mem::size_of::<DevelopUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            shader,
            shape_pipe,
            glyph_pipe,
            dev_pl,
            dev_pipe_opaque,
            dev_pipe_cutout,
            swap_format,
            glyph_bgl,
            dev_bgl,
            linear_samp,
            glyph_samp,
            quad_vbuf,
            quad_ibuf,
            shape_inst_buf,
            shape_ubuf,
            shape_bg,
            glyph_ubuf,
            dev_ubuf,
            targets: None,
        }
    }

    fn mk_dev_pipes(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        pl: &wgpu::PipelineLayout,
        swap_format: wgpu::TextureFormat,
    ) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
        let mk = |blend: Option<wgpu::BlendState>, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pl),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_full"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs_develop"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: swap_format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        (
            mk(Some(wgpu::BlendState::REPLACE), "metaphor_dev_opaque"),
            mk(Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), "metaphor_dev_cutout"),
        )
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        let (op, cut) = Self::mk_dev_pipes(device, &self.shader, &self.dev_pl, swap_format);
        self.dev_pipe_opaque = op;
        self.dev_pipe_cutout = cut;
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if let Some(ref t) = self.targets {
            if t.width == w && t.height == h {
                return;
            }
        }
        let mk_mrt = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let field_tex = mk_mrt("metaphor_field");
        let field_view = field_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let tint_tex = mk_mrt("metaphor_tint");
        let tint_view = tint_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let dev_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("metaphor_dev_bg"),
            layout: &self.dev_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.dev_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&field_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&tint_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.linear_samp),
                },
            ],
        });
        self.targets = Some(FieldTargets {
            width: w,
            height: h,
            _field_tex: field_tex,
            field_view,
            _tint_tex: tint_tex,
            tint_view,
            dev_bg,
        });
    }

    pub fn upload_cue_mesh(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        verts: &[GlyphVertex],
        indices: &[u32],
        atlas: &BuiltAtlas,
    ) -> MetaphorCueGpu {
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_glyph_vb"),
            size: (verts.len().max(1) * std::mem::size_of::<GlyphVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !verts.is_empty() {
            queue.write_buffer(&vbuf, 0, bytemuck::cast_slice(verts));
        }

        let ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("metaphor_glyph_ib"),
            size: (indices.len().max(1) * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !indices.is_empty() {
            queue.write_buffer(&ibuf, 0, bytemuck::cast_slice(indices));
        }

        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("metaphor_glyph_atlas"),
            size: wgpu::Extent3d {
                width: atlas.width.max(1),
                height: atlas.height.max(1),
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
                texture: &atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width * 4),
                rows_per_image: Some(atlas.height),
            },
            wgpu::Extent3d {
                width: atlas.width.max(1),
                height: atlas.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("metaphor_cue_bg"),
            layout: &self.glyph_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.glyph_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.glyph_samp),
                },
            ],
        });

        MetaphorCueGpu {
            vbuf,
            ibuf,
            index_count: indices.len() as u32,
            _atlas_tex: atlas_tex,
            atlas_view,
            bg,
        }
    }

    pub fn render_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        shape_u: &ShapeFrameUniform,
        glyph_u: &GlyphUniform,
        dev_u: &DevelopUniform,
        shapes: &[ShapeInstance],
        cue_gpu: Option<&MetaphorCueGpu>,
        show_text: bool,
        has_custom_bg: bool,
    ) {
        self.ensure_targets(device, width, height);
        queue.write_buffer(&self.shape_ubuf, 0, bytemuck::bytes_of(shape_u));
        queue.write_buffer(&self.glyph_ubuf, 0, bytemuck::bytes_of(glyph_u));
        queue.write_buffer(&self.dev_ubuf, 0, bytemuck::bytes_of(dev_u));

        let inst_n = shapes.len().min(MAX_GPU_SHAPES);
        if inst_n > 0 {
            queue.write_buffer(&self.shape_inst_buf, 0, bytemuck::cast_slice(&shapes[..inst_n]));
        }

        let targets = self.targets.as_ref().unwrap();
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("metaphor_field_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &targets.field_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &targets.tint_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if inst_n > 0 {
                rp.set_pipeline(&self.shape_pipe);
                rp.set_bind_group(0, &self.shape_bg, &[]);
                rp.set_vertex_buffer(0, self.quad_vbuf.slice(..));
                rp.set_vertex_buffer(1, self.shape_inst_buf.slice(..));
                rp.set_index_buffer(self.quad_ibuf.slice(..), wgpu::IndexFormat::Uint16);
                rp.draw_indexed(0..6, 0, 0..inst_n as u32);
            }
            if show_text {
                if let Some(cg) = cue_gpu {
                    if cg.index_count > 0 {
                        rp.set_pipeline(&self.glyph_pipe);
                        rp.set_bind_group(0, &cg.bg, &[]);
                        rp.set_vertex_buffer(0, cg.vbuf.slice(..));
                        rp.set_index_buffer(cg.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        rp.draw_indexed(0..cg.index_count, 0, 0..1);
                    }
                }
            }
        }

        let use_cutout = has_custom_bg || dev_u.fx[3] > 0.5;
        let load_op = if use_cutout {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
        };
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("metaphor_develop_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: swap_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rp.set_pipeline(if use_cutout {
            &self.dev_pipe_cutout
        } else {
            &self.dev_pipe_opaque
        });
        rp.set_bind_group(0, &targets.dev_bg, &[]);
        rp.draw(0..3, 0..1);
    }
}
