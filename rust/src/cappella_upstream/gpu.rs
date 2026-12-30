//! wgpu Vulkan GPU backend for Cappella (群唱):
//! renders rounded bubbles + borders + active shimmer, circular 3x3 cover avatars,
//! and overlays crisp lyric/title/timestamp glyph quads via shared `QuadStage`.

use bytemuck::{Pod, Zeroable};

use crate::fonts::GlyphAtlas;
use crate::quad::{QuadInstance, QuadStage};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct CappellaUniform {
    pub screen_info: [f32; 4], // w, h, scale_factor, swap_is_srgb
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct BubbleInstance {
    pub rect: [f32; 4],       // x, y, w, h (phys px)
    pub fill_col: [f32; 4],   // sRGB rgba
    pub border_col: [f32; 4], // sRGB rgba
    pub corners: [f32; 4],    // tl, tr, br, bl radii (phys px)
    pub glow_cfg: [f32; 4],   // phase (0..1), sweep_alpha, sweep_opacity, shadow_alpha
    pub clip_fade: [f32; 4],  // opacity, border_px, 0, 0
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct AvatarInstance {
    pub center_rad_op: [f32; 4], // cx, cy, radius, opacity
    pub uv_rect: [f32; 4],       // u0, v0, u1, v1
    pub col_a: [f32; 4],
    pub col_b: [f32; 4],
    pub flags: [f32; 4], // source (0=gradient, 1=cover, 2=built-in), border_px, shadow_alpha, sticker
}

const MAX_BUBBLES: usize = 64;
const MAX_AVATARS: usize = 64;

pub struct CappellaGpu {
    shader: wgpu::ShaderModule,
    pl: wgpu::PipelineLayout,
    bgl: wgpu::BindGroupLayout,
    bubble_pipe: wgpu::RenderPipeline,
    avatar_pipe: wgpu::RenderPipeline,
    swap_format: wgpu::TextureFormat,

    ubuf: wgpu::Buffer,
    bubble_buf: wgpu::Buffer,
    avatar_buf: wgpu::Buffer,
    cover_samp: wgpu::Sampler,
    _builtin_tex: wgpu::Texture,
    builtin_view: wgpu::TextureView,
    cover_tex: Option<wgpu::Texture>,
    cover_view: Option<wgpu::TextureView>,
    pub has_cover: bool,

    bg: wgpu::BindGroup,
}

impl CappellaGpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, swap_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cappella_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/cappella.wgsl").into()),
        });

        let cover_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cappella_cover_samp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Keep built-ins available independently of the cover so reactions work
        // even while a custom image is loaded. Each texel is straight sRGB RGBA8.
        use std::io::Read;
        let size = wgpu::Extent3d { width: 576, height: 864, depth_or_array_layers: 1 };
        let mut pixels = vec![0; (size.width * size.height * 4) as usize];
        flate2::read::ZlibDecoder::new(&include_bytes!("builtin.rgba.zlib")[..])
            .read_exact(&mut pixels).expect("embedded Cappella atlas");
        let builtin_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Cappella avatars and reactions"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            builtin_tex.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * 4),
                rows_per_image: Some(size.height),
            },
            size,
        );
        let builtin_view = builtin_tex.create_view(&Default::default());

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cappella_bgl"),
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
            ],
        });

        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cappella_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let (bubble_pipe, avatar_pipe) = Self::mk_pipes(device, &shader, &pl, swap_format);

        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cappella_ubuf"),
            size: std::mem::size_of::<CappellaUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bubble_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cappella_bubbles"),
            size: (MAX_BUBBLES * std::mem::size_of::<BubbleInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let avatar_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cappella_avatars"),
            size: (MAX_AVATARS * std::mem::size_of::<AvatarInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bg = Self::mk_bg(device, &bgl, &ubuf, &builtin_view, &builtin_view, &cover_samp);

        Self {
            shader,
            pl,
            bgl,
            bubble_pipe,
            avatar_pipe,
            swap_format,
            ubuf,
            bubble_buf,
            avatar_buf,
            cover_samp,
            _builtin_tex: builtin_tex,
            builtin_view,
            cover_tex: None,
            cover_view: None,
            has_cover: false,
            bg,
        }
    }

    fn mk_bg(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        ubuf: &wgpu::Buffer,
        cover_view: &wgpu::TextureView,
        builtin_view: &wgpu::TextureView,
        samp: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cappella_bg"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(cover_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(samp),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(builtin_view),
                },
            ],
        })
    }

    fn mk_pipes(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        pl: &wgpu::PipelineLayout,
        swap_format: wgpu::TextureFormat,
    ) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
        let bubble_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cappella_bubble_pipe"),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_bubble"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<BubbleInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 16,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 32,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 48,
                            shader_location: 3,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 64,
                            shader_location: 4,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 80,
                            shader_location: 5,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_bubble"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: swap_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let avatar_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cappella_avatar_pipe"),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_avatar"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<AvatarInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 16,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 32,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 48,
                            shader_location: 3,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 64,
                            shader_location: 4,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_avatar"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: swap_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        (bubble_pipe, avatar_pipe)
    }

    pub fn set_cover_art(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) {
        if crate::modes::is_host_cover_placeholder(rgba, width, height) {
            if self.has_cover {
                self.bg = Self::mk_bg(device, &self.bgl, &self.ubuf, &self.builtin_view, &self.builtin_view, &self.cover_samp);
                self.cover_view = None;
                self.cover_tex = None;
                self.has_cover = false;
            }
            return;
        }
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return;
        }
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cappella_cover_tex"),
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
            &rgba[..(width * height * 4) as usize],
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
        let view = tex.create_view(&Default::default());
        self.bg = Self::mk_bg(device, &self.bgl, &self.ubuf, &view, &self.builtin_view, &self.cover_samp);
        self.cover_view = Some(view);
        self.cover_tex = Some(tex);
        self.has_cover = true;
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        let (bp, ap) = Self::mk_pipes(device, &self.shader, &self.pl, swap_format);
        self.bubble_pipe = bp;
        self.avatar_pipe = ap;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        scale_factor: f32,
        bg_clear: wgpu::Color,
        has_custom_bg: bool,
        bubbles: &[BubbleInstance],
        avatars: &[AvatarInstance],
        quads_data: &[QuadInstance],
        atlas: &mut GlyphAtlas,
        quads: &QuadStage,
        swap_is_srgb: bool,
    ) {
        let u = CappellaUniform {
            screen_info: [
                width.max(1) as f32,
                height.max(1) as f32,
                scale_factor,
                if swap_is_srgb { 1.0 } else { 0.0 },
            ],
        };
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));

        let b_n = bubbles.len().min(MAX_BUBBLES);
        if b_n > 0 {
            queue.write_buffer(&self.bubble_buf, 0, bytemuck::cast_slice(&bubbles[..b_n]));
        }
        let a_n = avatars.len().min(MAX_AVATARS);
        if a_n > 0 {
            queue.write_buffer(&self.avatar_buf, 0, bytemuck::cast_slice(&avatars[..a_n]));
        }

        // Dirty rows are consumed once. Cached glyphs live on the renderer's shared texture.
        quads.upload_atlas(queue, atlas);
        let q_n = quads.prepare(queue, width as f32, height as f32, quads_data);

        let load_op = if has_custom_bg {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(bg_clear)
        };

        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cappella_pass"),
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
            if a_n > 0 {
                rp.set_pipeline(&self.avatar_pipe);
                rp.set_bind_group(0, &self.bg, &[]);
                rp.set_vertex_buffer(0, self.avatar_buf.slice(..));
                rp.draw(0..6, 0..a_n as u32);
            }
            if b_n > 0 {
                rp.set_pipeline(&self.bubble_pipe);
                rp.set_bind_group(0, &self.bg, &[]);
                rp.set_vertex_buffer(0, self.bubble_buf.slice(..));
                rp.draw(0..6, 0..b_n as u32);
            }
            if q_n > 0 {
                quads.draw_swap(&mut rp, q_n);
            }
        }
    }
}
