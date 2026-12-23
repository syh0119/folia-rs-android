//! Multi-pass wgpu renderer for Tempera (凝彩):
//!   Pass 1 (`backdrop_tex`): paper + grid dots + shot geometric blocks + watermarks + fragments + glyph shadows
//!   Pass 2 (`text_tex`):     primary lyric glyphs (premultiplied white coverage)
//!   Pass 3 (`scene_tex`):    `tempera-difference-inversion` composite + echoes + keyword glyphs + credits + corner marks + block-wipe
//!   Pass 4 (`swap_view`):    `An` post-process (shape-carry blur + lens distortion + rgbShift + contrast + vignette + film grain)

use std::ops::Range;

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TemperaGpuVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct TemperaGlyphInstance {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    pub rot_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct TriUniforms {
    viewport: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InversionUniforms {
    pub resolution: [f32; 2],
    pub ink_lum: f32,
    pub paper_lum: f32,
    pub ink_color: [f32; 4],
    pub paper_color: [f32; 4],
    pub tint_a: [f32; 4],
    pub tint_b: [f32; 4],
    pub tint_c: [f32; 4],
    pub tint_d: [f32; 4],
    pub tint_amount: f32,
    pub inversion_enabled: f32,
    pub bias: f32,
    pub _pad: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PostUniforms {
    pub resolution: [f32; 2],
    pub time: f32,
    pub blur_amount: f32,
    pub distortion: f32,
    pub rgb_shift: f32,
    pub contrast: f32,
    pub vignette: f32,
    pub grain: f32,
    pub scene_alpha: f32,
    pub has_custom_bg: f32,
    pub _pad: f32,
}

pub struct TemperaDrawRanges {
    pub clear_paper: [f64; 4],
    pub back_tris: Range<u32>,
    pub over_tris: Range<u32>,
    pub back_glyphs: Range<u32>,
    pub main_glyphs: Range<u32>,
    pub over_glyphs: Range<u32>,
    pub inversion: InversionUniforms,
    pub post: PostUniforms,
}

struct Targets {
    width: u32,
    height: u32,
    backdrop_view: wgpu::TextureView,
    text_view: wgpu::TextureView,
    scene_view: wgpu::TextureView,
}

impl Targets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let mk = |label: &str| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            tex.create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            width,
            height,
            backdrop_view: mk("tempera_backdrop"),
            text_view: mk("tempera_text"),
            scene_view: mk("tempera_scene"),
        }
    }
}

pub struct TemperaGpu {
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,

    tri_bgl: wgpu::BindGroupLayout,
    tri_pipe: wgpu::RenderPipeline,
    tri_ubuf: wgpu::Buffer,
    tri_bind: wgpu::BindGroup,
    tri_vbuf: wgpu::Buffer,
    tri_cap: usize,

    glyph_bgl: wgpu::BindGroupLayout,
    glyph_pipe: wgpu::RenderPipeline,
    glyph_ibuf: wgpu::Buffer,
    glyph_cap: usize,

    inv_bgl: wgpu::BindGroupLayout,
    inv_pipe: wgpu::RenderPipeline,
    inv_ubuf: wgpu::Buffer,

    post_bgl: wgpu::BindGroupLayout,
    post_pl: wgpu::PipelineLayout,
    post_pipe: wgpu::RenderPipeline,
    post_ubuf: wgpu::Buffer,
    swap_format: wgpu::TextureFormat,

    targets: Option<Targets>,
    inv_bind: Option<wgpu::BindGroup>,
    post_bind: Option<wgpu::BindGroup>,
}

impl TemperaGpu {
    pub fn new(device: &wgpu::Device, swap_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tempera_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/tempera.wgsl").into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tempera_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // 1. Triangle geometry pipeline (Rgba8Unorm offscreen)
        let tri_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tempera_tri_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let tri_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tempera_tri_pl"),
            bind_group_layouts: &[&tri_bgl],
            push_constant_ranges: &[],
        });
        let tri_attrs = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 8,
                shader_location: 1,
            },
        ];
        let tri_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tempera_tri_pipe"),
            layout: Some(&tri_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_tri"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TemperaGpuVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &tri_attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_tri"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let tri_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_tri_ubuf"),
            size: std::mem::size_of::<TriUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tri_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tempera_tri_bind"),
            layout: &tri_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: tri_ubuf.as_entire_binding(),
            }],
        });
        let tri_cap = 4096usize;
        let tri_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_tri_vbuf"),
            size: (tri_cap * std::mem::size_of::<TemperaGpuVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 2. Instanced glyph pipeline (Rgba8Unorm offscreen)
        let glyph_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tempera_glyph_bgl"),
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
        let glyph_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tempera_glyph_pl"),
            bind_group_layouts: &[&glyph_bgl],
            push_constant_ranges: &[],
        });
        let glyph_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
        ];
        let glyph_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tempera_glyph_pipe"),
            layout: Some(&glyph_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_glyph"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TemperaGlyphInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &glyph_attrs,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_glyph"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let glyph_cap = 2048usize;
        let glyph_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_glyph_ibuf"),
            size: (glyph_cap * std::mem::size_of::<TemperaGlyphInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 3. Difference Inversion composite pipeline (backdrop + text -> scene)
        let inv_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tempera_inv_bgl"),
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
        let inv_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tempera_inv_pl"),
            bind_group_layouts: &[&inv_bgl],
            push_constant_ranges: &[],
        });
        let inv_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tempera_inv_pipe"),
            layout: Some(&inv_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_inversion"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let inv_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_inv_ubuf"),
            size: std::mem::size_of::<InversionUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 4. Post-process pipeline (scene -> swap_view)
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tempera_post_bgl"),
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
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tempera_post_pl"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });
        let post_pipe = Self::build_post_pipe(device, &shader, &post_pl, swap_format);
        let post_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tempera_post_ubuf"),
            size: std::mem::size_of::<PostUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            shader,
            sampler,
            tri_bgl,
            tri_pipe,
            tri_ubuf,
            tri_bind,
            tri_vbuf,
            tri_cap,
            glyph_bgl,
            glyph_pipe,
            glyph_ibuf,
            glyph_cap,
            inv_bgl,
            inv_pipe,
            inv_ubuf,
            post_bgl,
            post_pl,
            post_pipe,
            post_ubuf,
            swap_format,
            targets: None,
            inv_bind: None,
            post_bind: None,
        }
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        self.post_pipe = Self::build_post_pipe(device, &self.shader, &self.post_pl, swap_format);
    }

    fn build_post_pipe(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tempera_post_pipe"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_post"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if let Some(ref t) = self.targets
            && t.width == width
            && t.height == height
        {
            return;
        }
        let t = Targets::new(device, width, height);
        self.inv_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tempera_inv_bind"),
            layout: &self.inv_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.inv_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&t.backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&t.text_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
        self.post_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tempera_post_bind"),
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.post_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&t.scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
        self.targets = Some(t);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        atlas_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        verts: &[TemperaGpuVertex],
        glyphs: &[TemperaGlyphInstance],
        ranges: &TemperaDrawRanges,
        has_custom_bg: bool,
    ) {
        self.ensure_targets(device, width, height);

        if verts.len() > self.tri_cap {
            self.tri_cap = verts.len().next_power_of_two();
            self.tri_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tempera_tri_vbuf"),
                size: (self.tri_cap * std::mem::size_of::<TemperaGpuVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !verts.is_empty() {
            queue.write_buffer(&self.tri_vbuf, 0, bytemuck::cast_slice(verts));
        }

        if glyphs.len() > self.glyph_cap {
            self.glyph_cap = glyphs.len().next_power_of_two();
            self.glyph_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tempera_glyph_ibuf"),
                size: (self.glyph_cap * std::mem::size_of::<TemperaGlyphInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !glyphs.is_empty() {
            queue.write_buffer(&self.glyph_ibuf, 0, bytemuck::cast_slice(glyphs));
        }

        queue.write_buffer(
            &self.tri_ubuf,
            0,
            bytemuck::bytes_of(&TriUniforms {
                viewport: [width.max(1) as f32, height.max(1) as f32],
                _pad: [0.0; 2],
            }),
        );
        queue.write_buffer(&self.inv_ubuf, 0, bytemuck::bytes_of(&ranges.inversion));
        queue.write_buffer(&self.post_ubuf, 0, bytemuck::bytes_of(&ranges.post));

        let glyph_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tempera_glyph_bind"),
            layout: &self.glyph_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.tri_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        let targets = self.targets.as_ref().unwrap();
        let inv_bind = self.inv_bind.as_ref().unwrap();
        let post_bind = self.post_bind.as_ref().unwrap();

        // Pass 1: Backdrop (paper + scene blocks + hatch + watermarks + fragments + shadows)
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tempera_backdrop_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.backdrop_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: ranges.clear_paper[0],
                            g: ranges.clear_paper[1],
                            b: ranges.clear_paper[2],
                            a: if has_custom_bg { 0.86 } else { 1.0 },
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !ranges.back_tris.is_empty() {
                rp.set_pipeline(&self.tri_pipe);
                rp.set_bind_group(0, &self.tri_bind, &[]);
                rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                rp.draw(ranges.back_tris.clone(), 0..1);
            }
            if !ranges.back_glyphs.is_empty() {
                rp.set_pipeline(&self.glyph_pipe);
                rp.set_bind_group(0, &glyph_bind, &[]);
                rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                rp.draw(0..6, ranges.back_glyphs.clone());
            }
        }

        // Pass 2: Main lyric layer for difference-inversion contrast sampling
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tempera_text_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.text_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !ranges.main_glyphs.is_empty() {
                rp.set_pipeline(&self.glyph_pipe);
                rp.set_bind_group(0, &glyph_bind, &[]);
                rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                rp.draw(0..6, ranges.main_glyphs.clone());
            }
        }

        // Pass 3a: Composite backdrop + difference-inverted main text into `scene_view`
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tempera_inv_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.scene_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&self.inv_pipe);
            rp.set_bind_group(0, inv_bind, &[]);
            rp.draw(0..3, 0..1);
        }

        // Pass 3b: Overlay echoes, keyword glyphs, corner marks, block-wipe & credits on `scene_view`
        if !ranges.over_tris.is_empty() || !ranges.over_glyphs.is_empty() {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tempera_overlay_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.scene_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if !ranges.over_glyphs.is_empty() {
                rp.set_pipeline(&self.glyph_pipe);
                rp.set_bind_group(0, &glyph_bind, &[]);
                rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                rp.draw(0..6, ranges.over_glyphs.clone());
            }
            if !ranges.over_tris.is_empty() {
                rp.set_pipeline(&self.tri_pipe);
                rp.set_bind_group(0, &self.tri_bind, &[]);
                rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                rp.draw(ranges.over_tris.clone(), 0..1);
            }
        }

        // Pass 4: Post-process (blur + lens distortion + rgbShift + contrast + vignette + grain) -> swap_view
        {
            let load = if has_custom_bg {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: ranges.clear_paper[0],
                    g: ranges.clear_paper[1],
                    b: ranges.clear_paper[2],
                    a: 1.0,
                })
            };
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tempera_post_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&self.post_pipe);
            rp.set_bind_group(0, post_bind, &[]);
            rp.draw(0..3, 0..1);
        }
    }
}
