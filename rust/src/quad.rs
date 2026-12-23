//! Shared instanced lyric pass used by Classic (流光) and the shared glyph atlas.
use crate::{
    fonts::{ATLAS_SIZE, GlyphAtlas},
    shaders::QUAD_WGSL,
};
use bytemuck::{Pod, Zeroable};

pub const MAX_QUADS: usize = 8192;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct QuadInstance {
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub uv_rect: [f32; 4], // uv_min.x, uv_min.y, uv_max.x, uv_max.y (or mode >= 2.0)
    pub color: [f32; 4],
    pub params: [f32; 4], // rot, kind, softness, glow
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct QuadUniforms {
    screen_size: [f32; 4],
    clip_rect: [f32; 4],
}

pub struct QuadStage {
    quad_pipe: wgpu::RenderPipeline,
    swap_pipe: wgpu::RenderPipeline,
    quad_bgl: wgpu::BindGroupLayout,
    quad_uniform_buf: wgpu::Buffer,
    clip_uniform_buf: wgpu::Buffer,
    quad_instance_buf: wgpu::Buffer,
    quad_bind: wgpu::BindGroup,
    clip_bind: wgpu::BindGroup,
    pub atlas_tex: wgpu::Texture,
}

fn create_quad_pipeline(
    device: &wgpu::Device,
    quad_bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    let quad_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("quad_mod"),
        source: wgpu::ShaderSource::Wgsl(QUAD_WGSL.into()),
    });
    let quad_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[quad_bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&quad_pl),
        vertex: wgpu::VertexState {
            module: &quad_mod,
            entry_point: Some("vs_main"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<QuadInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &[
                    wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x2,
                    },
                    wgpu::VertexAttribute {
                        offset: 8,
                        shader_location: 1,
                        format: wgpu::VertexFormat::Float32x2,
                    },
                    wgpu::VertexAttribute {
                        offset: 16,
                        shader_location: 2,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                    wgpu::VertexAttribute {
                        offset: 32,
                        shader_location: 3,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                    wgpu::VertexAttribute {
                        offset: 48,
                        shader_location: 4,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                ],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &quad_mod,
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
    })
}

impl QuadStage {
    pub fn new(
        device: &wgpu::Device,
        linear_sampler: &wgpu::Sampler,
        hdr_format: wgpu::TextureFormat,
        swap_format: wgpu::TextureFormat,
    ) -> Self {
        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph_atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let quad_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quad_uni"),
            size: std::mem::size_of::<QuadUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clip_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quad_clip_uni"),
            size: std::mem::size_of::<QuadUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let quad_instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quad_inst_buf"),
            size: (MAX_QUADS * std::mem::size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let quad_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("quad_bgl"),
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
        let quad_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("quad_bind"),
            layout: &quad_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: quad_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(linear_sampler),
                },
            ],
        });
        let clip_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("quad_clip_bind"),
            layout: &quad_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: clip_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(linear_sampler),
                },
            ],
        });
        let quad_pipe = create_quad_pipeline(device, &quad_bgl, hdr_format, "quad_pipe_hdr");
        let swap_pipe = create_quad_pipeline(device, &quad_bgl, swap_format, "quad_pipe_swap");

        Self {
            quad_pipe,
            swap_pipe,
            quad_bgl,
            quad_uniform_buf,
            clip_uniform_buf,
            quad_instance_buf,
            quad_bind,
            clip_bind,
            atlas_tex,
        }
    }

    pub fn rebuild_swap_pipeline(
        &mut self,
        device: &wgpu::Device,
        swap_format: wgpu::TextureFormat,
    ) {
        self.swap_pipe = create_quad_pipeline(device, &self.quad_bgl, swap_format, "quad_pipe_swap");
    }

    pub fn upload_atlas(&self, queue: &wgpu::Queue, atlas: &mut GlyphAtlas) {
        if atlas.dirty {
            let y0 = atlas.dirty_min_y.min(ATLAS_SIZE - 1);
            let y1 = atlas.dirty_max_y.clamp(y0 + 1, ATLAS_SIZE);
            let rows = y1 - y0;
            let offset = (y0 * ATLAS_SIZE) as usize;
            let len = (rows * ATLAS_SIZE) as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: y0, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &atlas.data[offset..offset + len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE),
                    rows_per_image: Some(rows),
                },
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: rows,
                    depth_or_array_layers: 1,
                },
            );
            atlas.dirty = false;
            atlas.dirty_min_y = ATLAS_SIZE;
            atlas.dirty_max_y = 0;
        }
    }

    pub fn prepare(
        &self,
        queue: &wgpu::Queue,
        w: f32,
        h: f32,
        instances: &[QuadInstance],
    ) -> usize {
        let quad_u = QuadUniforms {
            screen_size: [w, h, 1.0 / w, 1.0 / h],
            clip_rect: [-1.0e6, 1.0e6, 0.0, 0.0],
        };
        queue.write_buffer(&self.quad_uniform_buf, 0, bytemuck::bytes_of(&quad_u));

        let inst_count = instances.len().min(MAX_QUADS);
        if inst_count > 0 {
            queue.write_buffer(
                &self.quad_instance_buf,
                0,
                bytemuck::cast_slice(&instances[..inst_count]),
            );
        }

        inst_count
    }

    pub fn prepare_clip(
        &self,
        queue: &wgpu::Queue,
        w: f32,
        h: f32,
        clip_rect: [f32; 4],
    ) {
        let clip_u = QuadUniforms {
            screen_size: [w, h, 1.0 / w, 1.0 / h],
            clip_rect,
        };
        queue.write_buffer(&self.clip_uniform_buf, 0, bytemuck::bytes_of(&clip_u));
    }

    pub fn draw(&self, rpass: &mut wgpu::RenderPass<'_>, inst_count: usize) {
        if inst_count > 0 {
            rpass.set_pipeline(&self.quad_pipe);
            rpass.set_bind_group(0, &self.quad_bind, &[]);
            rpass.set_vertex_buffer(0, self.quad_instance_buf.slice(..));
            rpass.draw(0..6, 0..(inst_count as u32));
        }
    }

    pub fn draw_swap(&self, rpass: &mut wgpu::RenderPass<'_>, inst_count: usize) {
        if inst_count > 0 {
            rpass.set_pipeline(&self.swap_pipe);
            rpass.set_bind_group(0, &self.quad_bind, &[]);
            rpass.set_vertex_buffer(0, self.quad_instance_buf.slice(..));
            rpass.draw(0..6, 0..(inst_count as u32));
        }
    }

    pub fn draw_swap_range(
        &self,
        rpass: &mut wgpu::RenderPass<'_>,
        range: std::ops::Range<u32>,
        use_clip: bool,
    ) {
        if range.start < range.end {
            rpass.set_pipeline(&self.swap_pipe);
            rpass.set_bind_group(
                0,
                if use_clip {
                    &self.clip_bind
                } else {
                    &self.quad_bind
                },
                &[],
            );
            rpass.set_vertex_buffer(0, self.quad_instance_buf.slice(..));
            rpass.draw(0..6, range);
        }
    }
}
