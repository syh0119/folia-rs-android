//! Multi-pass wgpu GPU backend for Hanabi (花火):
//!   - Sky vertical gradient pass (`sky_pipe`)
//!   - Premultiplied 2D vector triangles (`tri_pipe`, `tri_swap_pipe`)
//!   - Instanced sprite atlas (`sprite_premul_pipe`, `sprite_add_pipe`)
//!   - Instanced R8 glyph atlas (`glyph_pipe`, `glyph_swap_pipe`)
//!   - Exact 5-level Kawase/Mip Bloom (`bloomFilter-1R5hcVoI.js`) for fireworks & chorus screen bloom
//!   - Layer blur-blit composite (`blur_blit_pipe`, `blur_blit_swap_pipe`)

use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use super::fireworks::SpriteInstance;
use super::geom::TriVertex;
use super::textures::{SPRITE_ATLAS_H as ATLAS_H, SPRITE_ATLAS_W as ATLAS_W, generate_sprite_atlas};
use super::typography::HanabiGlyphInstance;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ViewUniforms {
    pub viewport: [f32; 2],
    pub cam_center: [f32; 2],
    pub cam_offset: [f32; 2],
    pub _pad: [f32; 2],
    pub cam_xform: [f32; 4], // [scale, cos_rot, sin_rot, alpha_mul]
}

impl ViewUniforms {
    pub fn identity(width: u32, height: u32) -> Self {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        Self {
            viewport: [w, h],
            cam_center: [w * 0.5, h * 0.5],
            cam_offset: [0.0, 0.0],
            _pad: [0.0, 0.0],
            cam_xform: [1.0, 1.0, 0.0, 1.0],
        }
    }

    pub fn from_xform(width: u32, height: u32, dx: f32, dy: f32, scale: f32, rot: f32, alpha: f32) -> Self {
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let (s, c) = rot.sin_cos();
        Self {
            viewport: [w, h],
            cam_center: [w * 0.5, h * 0.5],
            cam_offset: [dx, dy],
            _pad: [0.0, 0.0],
            cam_xform: [scale, c, s, alpha],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SkyUniforms {
    pub stop0: [f32; 4],
    pub stop1: [f32; 4],
    pub stop2: [f32; 4],
    pub stop3: [f32; 4],
    pub alpha_pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BloomUniforms {
    pub src_texel: [f32; 4],
    pub params: [f32; 4],
    pub tint: [f32; 4],
}

pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    pub view: wgpu::TextureView,
}

pub struct HanabiTargets {
    pub width: u32,
    pub height: u32,
    pub scene_view: wgpu::TextureView,
    pub layer_view: wgpu::TextureView,
    pub fw_view: wgpu::TextureView,
    pub fw_out_view: wgpu::TextureView,
    pub dummy_view: wgpu::TextureView,
    pub down_mips: Vec<MipLevel>,
    pub up_mips: Vec<MipLevel>,
}

impl HanabiTargets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let mk = |label: &str, tw: u32, th: u32| -> wgpu::TextureView {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: tw.max(1),
                    height: th.max(1),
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

        let mut down_mips = Vec::with_capacity(5);
        let mut up_mips = Vec::with_capacity(4);
        let mut mw = w;
        let mut mh = h;
        for i in 0..5 {
            mw = (mw / 2).max(1);
            mh = (mh / 2).max(1);
            if mw.min(mh) < 2 && i > 0 {
                break;
            }
            down_mips.push(MipLevel {
                width: mw,
                height: mh,
                view: mk(&format!("hanabi_down_{i}"), mw, mh),
            });
        }
        for i in 0..down_mips.len().saturating_sub(1) {
            let m = &down_mips[i];
            up_mips.push(MipLevel {
                width: m.width,
                height: m.height,
                view: mk(&format!("hanabi_up_{i}"), m.width, m.height),
            });
        }

        Self {
            width: w,
            height: h,
            scene_view: mk("hanabi_scene", w, h),
            layer_view: mk("hanabi_layer", w, h),
            fw_view: mk("hanabi_fw", w, h),
            fw_out_view: mk("hanabi_fw_out", w, h),
            dummy_view: mk("hanabi_dummy", 2, 2),
            down_mips,
            up_mips,
        }
    }
}

pub struct HanabiLayerDraws {
    pub view: ViewUniforms,
    pub pose_blur: f32,
    pub pose_alpha: f32,
    pub has_fireworks: bool,
    pub fw_normal_sprites: Range<u32>,
    pub fw_add_sprites: Range<u32>,
    pub back_sprites: Range<u32>,
    pub back_tris: Range<u32>,
    pub text_tris: Range<u32>,
    pub text_glyphs: Range<u32>,
    pub front_tris: Range<u32>,
    pub front_sprites: Range<u32>,
    pub front_glyphs: Range<u32>,
}

pub struct HanabiDrawPlan {
    pub clear_sky_color: [f64; 4],
    pub draw_sky: bool,
    pub sky: SkyUniforms,
    pub fw_bloom_strength: f32,
    pub screen_bloom_strength: f32,
    pub layers: Vec<HanabiLayerDraws>,
    pub credits_active: bool,
    pub credits_view: ViewUniforms,
    pub credits_fw_normal: Range<u32>,
    pub credits_fw_add: Range<u32>,
    pub credits_tris: Range<u32>,
    pub credits_sprites: Range<u32>,
    pub credits_glyphs: Range<u32>,
    pub overlay_tris: Range<u32>,
    pub overlay_glyphs: Range<u32>,
}

struct ViewSlot {
    ubuf: wgpu::Buffer,
    view_only_bg: wgpu::BindGroup,
    sprite_bg: wgpu::BindGroup,
}

pub struct HanabiGpu {
    swap_format: wgpu::TextureFormat,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,

    _sprite_tex: wgpu::Texture,
    sprite_view: wgpu::TextureView,

    view_only_bgl: wgpu::BindGroupLayout,
    tex_bgl: wgpu::BindGroupLayout,
    sky_bgl: wgpu::BindGroupLayout,
    bloom_bgl: wgpu::BindGroupLayout,

    sky_pipe: wgpu::RenderPipeline,
    sky_ubuf: wgpu::Buffer,
    sky_bg: wgpu::BindGroup,

    tri_pipe: wgpu::RenderPipeline,
    tri_swap_pipe: wgpu::RenderPipeline,
    sprite_premul_pipe: wgpu::RenderPipeline,
    sprite_add_pipe: wgpu::RenderPipeline,
    glyph_pipe: wgpu::RenderPipeline,
    glyph_swap_pipe: wgpu::RenderPipeline,

    bloom_down_pipe: wgpu::RenderPipeline,
    bloom_up_pipe: wgpu::RenderPipeline,
    bloom_combine_off_pipe: wgpu::RenderPipeline,
    bloom_combine_swap_pipe: wgpu::RenderPipeline,
    blur_blit_off_pipe: wgpu::RenderPipeline,
    blur_blit_swap_pipe: wgpu::RenderPipeline,

    tri_vbuf: wgpu::Buffer,
    tri_cap: usize,
    sprite_ibuf: wgpu::Buffer,
    sprite_cap: usize,
    glyph_ibuf: wgpu::Buffer,
    glyph_cap: usize,

    view_slots: Vec<ViewSlot>,
    bloom_slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    targets: Option<HanabiTargets>,
}

const MAX_VIEW_SLOTS: usize = 12;
const MAX_BLOOM_SLOTS: usize = 32;

impl HanabiGpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, swap_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hanabi_wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/hanabi.wgsl").into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hanabi_lin_samp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        // Upload 1024x512 sprite atlas once
        let atlas_rgba = generate_sprite_atlas();
        let sprite_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hanabi_sprite_atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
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
                texture: &sprite_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_W * 4),
                rows_per_image: Some(ATLAS_H),
            },
            wgpu::Extent3d {
                width: ATLAS_W,
                height: ATLAS_H,
                depth_or_array_layers: 1,
            },
        );
        let sprite_view = sprite_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let ubuf_entry = |binding: u32, vis: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let samp_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };

        let view_only_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hanabi_view_only_bgl"),
            entries: &[ubuf_entry(0, wgpu::ShaderStages::VERTEX)],
        });
        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hanabi_tex_bgl"),
            entries: &[
                ubuf_entry(0, wgpu::ShaderStages::VERTEX),
                tex_entry(1),
                samp_entry(2),
            ],
        });
        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hanabi_sky_bgl"),
            entries: &[ubuf_entry(0, wgpu::ShaderStages::FRAGMENT)],
        });
        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hanabi_bloom_bgl"),
            entries: &[
                ubuf_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1),
                tex_entry(2),
                samp_entry(3),
            ],
        });

        let sky_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_sky_pl"),
            bind_group_layouts: &[&sky_bgl],
            push_constant_ranges: &[],
        });
        let view_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_view_pl"),
            bind_group_layouts: &[&view_only_bgl],
            push_constant_ranges: &[],
        });
        let tex_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_tex_pl"),
            bind_group_layouts: &[&tex_bgl],
            push_constant_ranges: &[],
        });
        let bloom_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_bloom_pl"),
            bind_group_layouts: &[&bloom_bgl],
            push_constant_ranges: &[],
        });

        let sky_pipe = Self::mk_full_pipe(device, &shader, &sky_pl, "fs_sky", wgpu::TextureFormat::Rgba8Unorm, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));

        let tri_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 1 },
        ];
        let tri_buf_layout = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<TriVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &tri_attrs,
        }];
        let tri_pipe = Self::mk_geom_pipe(device, &shader, &view_pl, "vs_tri", "fs_tri", &tri_buf_layout, wgpu::TextureFormat::Rgba8Unorm, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let tri_swap_pipe = Self::mk_geom_pipe(device, &shader, &view_pl, "vs_tri", "fs_tri", &tri_buf_layout, swap_format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);

        let sprite_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 4 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 5 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 64, shader_location: 6 },
        ];
        let sprite_buf_layout = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SpriteInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &sprite_attrs,
        }];
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let sprite_premul_pipe = Self::mk_geom_pipe(device, &shader, &tex_pl, "vs_sprite", "fs_sprite", &sprite_buf_layout, wgpu::TextureFormat::Rgba8Unorm, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let sprite_add_pipe = Self::mk_geom_pipe(device, &shader, &tex_pl, "vs_sprite", "fs_sprite", &sprite_buf_layout, wgpu::TextureFormat::Rgba8Unorm, additive_blend);

        let glyph_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 64, shader_location: 5 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 72, shader_location: 6 },
        ];
        let glyph_buf_layout = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<HanabiGlyphInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &glyph_attrs,
        }];
        let glyph_pipe = Self::mk_geom_pipe(device, &shader, &tex_pl, "vs_glyph", "fs_glyph", &glyph_buf_layout, wgpu::TextureFormat::Rgba8Unorm, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let glyph_swap_pipe = Self::mk_geom_pipe(device, &shader, &tex_pl, "vs_glyph", "fs_glyph", &glyph_buf_layout, swap_format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);

        let bloom_down_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_bloom_down", wgpu::TextureFormat::Rgba8Unorm, None);
        let bloom_up_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_bloom_up", wgpu::TextureFormat::Rgba8Unorm, None);
        let bloom_combine_off_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_bloom_combine", wgpu::TextureFormat::Rgba8Unorm, None);
        let bloom_combine_swap_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_bloom_combine", swap_format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let blur_blit_off_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_blur_blit", wgpu::TextureFormat::Rgba8Unorm, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let blur_blit_swap_pipe = Self::mk_full_pipe(device, &shader, &bloom_pl, "fs_blur_blit", swap_format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));

        let sky_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hanabi_sky_ubuf"),
            size: std::mem::size_of::<SkyUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hanabi_sky_bg"),
            layout: &sky_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sky_ubuf.as_entire_binding(),
            }],
        });

        let tri_cap = 8192;
        let tri_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hanabi_tri_vbuf"),
            size: (tri_cap * std::mem::size_of::<TriVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sprite_cap = 16384;
        let sprite_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hanabi_sprite_ibuf"),
            size: (sprite_cap * std::mem::size_of::<SpriteInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glyph_cap = 4096;
        let glyph_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hanabi_glyph_ibuf"),
            size: (glyph_cap * std::mem::size_of::<HanabiGlyphInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut view_slots = Vec::with_capacity(MAX_VIEW_SLOTS);
        for i in 0..MAX_VIEW_SLOTS {
            let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("hanabi_view_u_{i}")),
                size: std::mem::size_of::<ViewUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let view_only_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("hanabi_vo_bg_{i}")),
                layout: &view_only_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                }],
            });
            let sprite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("hanabi_sp_bg_{i}")),
                layout: &tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sprite_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            view_slots.push(ViewSlot { ubuf, view_only_bg, sprite_bg });
        }

        let mut bloom_slots = Vec::with_capacity(MAX_BLOOM_SLOTS);
        for i in 0..MAX_BLOOM_SLOTS {
            let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("hanabi_bloom_u_{i}")),
                size: std::mem::size_of::<BloomUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("hanabi_bloom_dummy_bg_{i}")),
                layout: &bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sprite_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&sprite_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            bloom_slots.push((ubuf, bg));
        }

        Self {
            swap_format,
            shader,
            sampler,
            _sprite_tex: sprite_tex,
            sprite_view,
            view_only_bgl,
            tex_bgl,
            sky_bgl,
            bloom_bgl,
            sky_pipe,
            sky_ubuf,
            sky_bg,
            tri_pipe,
            tri_swap_pipe,
            sprite_premul_pipe,
            sprite_add_pipe,
            glyph_pipe,
            glyph_swap_pipe,
            bloom_down_pipe,
            bloom_up_pipe,
            bloom_combine_off_pipe,
            bloom_combine_swap_pipe,
            blur_blit_off_pipe,
            blur_blit_swap_pipe,
            tri_vbuf,
            tri_cap,
            sprite_ibuf,
            sprite_cap,
            glyph_ibuf,
            glyph_cap,
            view_slots,
            bloom_slots,
            targets: None,
        }
    }

    fn mk_geom_pipe(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        vs: &str,
        fs: &str,
        buffers: &[wgpu::VertexBufferLayout<'_>],
        format: wgpu::TextureFormat,
        blend: wgpu::BlendState,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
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

    fn mk_full_pipe(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        layout: &wgpu::PipelineLayout,
        fs: &str,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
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

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        let view_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_view_pl_re"),
            bind_group_layouts: &[&self.view_only_bgl],
            push_constant_ranges: &[],
        });
        let tex_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_tex_pl_re"),
            bind_group_layouts: &[&self.tex_bgl],
            push_constant_ranges: &[],
        });
        let bloom_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hanabi_bloom_pl_re"),
            bind_group_layouts: &[&self.bloom_bgl],
            push_constant_ranges: &[],
        });
        let tri_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 8, shader_location: 1 },
        ];
        self.tri_swap_pipe = Self::mk_geom_pipe(
            device, &self.shader, &view_pl, "vs_tri", "fs_tri",
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TriVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &tri_attrs,
            }],
            swap_format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        );
        let glyph_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 2 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 3 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 48, shader_location: 4 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 64, shader_location: 5 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 72, shader_location: 6 },
        ];
        self.glyph_swap_pipe = Self::mk_geom_pipe(
            device, &self.shader, &tex_pl, "vs_glyph", "fs_glyph",
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<HanabiGlyphInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &glyph_attrs,
            }],
            swap_format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
        );
        self.bloom_combine_swap_pipe = Self::mk_full_pipe(
            device, &self.shader, &bloom_pl, "fs_bloom_combine",
            swap_format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        self.blur_blit_swap_pipe = Self::mk_full_pipe(
            device, &self.shader, &bloom_pl, "fs_blur_blit",
            swap_format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_prepared(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        glyph_atlas_tex: &wgpu::Texture,
        width: u32,
        height: u32,
        verts: &[TriVertex],
        sprites: &[SpriteInstance],
        glyphs: &[HanabiGlyphInstance],
        plan: &HanabiDrawPlan,
        has_custom_bg: bool,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        let need_alloc = self
            .targets
            .as_ref()
            .is_none_or(|t| t.width != w || t.height != h);
        if need_alloc {
            self.targets = Some(HanabiTargets::new(device, w, h));
        }
        let targets = self.targets.as_ref().unwrap();

        // Grow GPU vertex/instance buffers if needed
        if verts.len() > self.tri_cap {
            self.tri_cap = verts.len().next_power_of_two();
            self.tri_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hanabi_tri_vbuf"),
                size: (self.tri_cap * std::mem::size_of::<TriVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if sprites.len() > self.sprite_cap {
            self.sprite_cap = sprites.len().next_power_of_two();
            self.sprite_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hanabi_sprite_ibuf"),
                size: (self.sprite_cap * std::mem::size_of::<SpriteInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if glyphs.len() > self.glyph_cap {
            self.glyph_cap = glyphs.len().next_power_of_two();
            self.glyph_ibuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("hanabi_glyph_ibuf"),
                size: (self.glyph_cap * std::mem::size_of::<HanabiGlyphInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !verts.is_empty() {
            queue.write_buffer(&self.tri_vbuf, 0, bytemuck::cast_slice(verts));
        }
        if !sprites.is_empty() {
            queue.write_buffer(&self.sprite_ibuf, 0, bytemuck::cast_slice(sprites));
        }
        if !glyphs.is_empty() {
            queue.write_buffer(&self.glyph_ibuf, 0, bytemuck::cast_slice(glyphs));
        }
        queue.write_buffer(&self.sky_ubuf, 0, bytemuck::bytes_of(&plan.sky));

        let glyph_atlas_view = glyph_atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());

        // Helper closure to prepare a ViewSlot + glyph bind group
        let mut next_view_slot = 0usize;
        let bloom_bgl = &self.bloom_bgl;
        let sampler = &self.sampler;
        let bloom_slots = &mut self.bloom_slots;
        let mut next_bloom_slot = 0usize;

        let mut push_view = |vu: ViewUniforms| -> usize {
            let idx = next_view_slot.min(self.view_slots.len() - 1);
            next_view_slot += 1;
            queue.write_buffer(&self.view_slots[idx].ubuf, 0, bytemuck::bytes_of(&vu));
            idx
        };

        let mk_glyph_bg = |slot_idx: usize| -> wgpu::BindGroup {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("hanabi_glyph_bg"),
                layout: &self.tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.view_slots[slot_idx].ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&glyph_atlas_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            })
        };

        let alloc_bloom = |slots: &mut [(wgpu::Buffer, wgpu::BindGroup)],
                           cursor: &mut usize,
                           src: &wgpu::TextureView,
                           add: &wgpu::TextureView,
                           u: BloomUniforms|
         -> usize {
            let idx = (*cursor).min(slots.len() - 1);
            *cursor += 1;
            let (ubuf, bg) = &mut slots[idx];
            queue.write_buffer(ubuf, 0, bytemuck::bytes_of(&u));
            *bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("hanabi_bloom_bg"),
                layout: bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(add) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(sampler) },
                ],
            });
            idx
        };

        let run_mip_chain = |encoder: &mut wgpu::CommandEncoder,
                             src_view: &wgpu::TextureView,
                             src_w: u32,
                             src_h: u32,
                             threshold: f32,
                             knee: f32,
                             slots: &mut [(wgpu::Buffer, wgpu::BindGroup)],
                             cursor: &mut usize|
         -> Option<(usize, u32, u32)> {
            if targets.down_mips.is_empty() {
                return None;
            }
            let mut cur_w = src_w;
            let mut cur_h = src_h;
            let mut cur_view = src_view;
            for (lvl, mip) in targets.down_mips.iter().enumerate() {
                let u = BloomUniforms {
                    src_texel: [1.0 / cur_w as f32, 1.0 / cur_h as f32, 0.0, 0.0],
                    params: [threshold, knee, if lvl == 0 { 1.0 } else { 0.0 }, 0.0],
                    tint: [1.0; 4],
                };
                let b_idx = alloc_bloom(slots, cursor, cur_view, &targets.dummy_view, u);
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_bloom_down"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &mip.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.bloom_down_pipe);
                rp.set_bind_group(0, &slots[b_idx].1, &[]);
                rp.draw(0..3, 0..1);
                cur_w = mip.width;
                cur_h = mip.height;
                cur_view = &mip.view;
            }
            if targets.up_mips.is_empty() {
                return Some((targets.down_mips.len() - 1, cur_w, cur_h));
            }
            let mut up_is_down = true;
            let mut up_idx = targets.down_mips.len() - 1;
            for t_idx in (0..targets.down_mips.len() - 1).rev() {
                let src_ref = if up_is_down { &targets.down_mips[up_idx] } else { &targets.up_mips[up_idx] };
                let same_ref = &targets.down_mips[t_idx];
                let dst_ref = &targets.up_mips[t_idx];
                let u = BloomUniforms {
                    src_texel: [
                        1.0 / src_ref.width as f32,
                        1.0 / src_ref.height as f32,
                        1.0 / same_ref.width as f32,
                        1.0 / same_ref.height as f32,
                    ],
                    params: [0.85, 0.0, 0.0, 0.0], // spread = 0.85
                    tint: [1.0; 4],
                };
                let b_idx = alloc_bloom(slots, cursor, &src_ref.view, &same_ref.view, u);
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_bloom_up"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &dst_ref.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.bloom_up_pipe);
                rp.set_bind_group(0, &slots[b_idx].1, &[]);
                rp.draw(0..3, 0..1);
                up_is_down = false;
                up_idx = t_idx;
            }
            let top = &targets.up_mips[up_idx];
            Some((up_idx, top.width, top.height))
        };

        // Pass 0: Clear `scene_view` (sky color or transparent if custom bg) + optional sky gradient
        {
            let clear = if has_custom_bg {
                wgpu::Color::TRANSPARENT
            } else {
                wgpu::Color {
                    r: plan.clear_sky_color[0],
                    g: plan.clear_sky_color[1],
                    b: plan.clear_sky_color[2],
                    a: plan.clear_sky_color[3],
                }
            };
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hanabi_scene_sky"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.scene_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if plan.draw_sky {
                rp.set_pipeline(&self.sky_pipe);
                rp.set_bind_group(0, &self.sky_bg, &[]);
                rp.draw(0..3, 0..1);
            }
        }

        // Helper for fireworks pass -> `fw_out_view`, then composite onto `dst_view`
        let render_fireworks_onto = |encoder: &mut wgpu::CommandEncoder,
                                     dst_view: &wgpu::TextureView,
                                     slot_idx: usize,
                                     fw_norm: &Range<u32>,
                                     fw_add: &Range<u32>,
                                     bloom_strength: f32,
                                     slots: &mut [(wgpu::Buffer, wgpu::BindGroup)],
                                     cursor: &mut usize| {
            if fw_norm.is_empty() && fw_add.is_empty() {
                return;
            }
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_fw_raw"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.fw_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if !fw_norm.is_empty() {
                    rp.set_pipeline(&self.sprite_premul_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].sprite_bg, &[]);
                    rp.set_vertex_buffer(0, self.sprite_ibuf.slice(..));
                    rp.draw(0..6, fw_norm.clone());
                }
                if !fw_add.is_empty() {
                    rp.set_pipeline(&self.sprite_add_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].sprite_bg, &[]);
                    rp.set_vertex_buffer(0, self.sprite_ibuf.slice(..));
                    rp.draw(0..6, fw_add.clone());
                }
            }
            let src_for_scene: &wgpu::TextureView = if bloom_strength > 0.002 {
                if let Some((top_idx, tw, th)) = run_mip_chain(
                    encoder, &targets.fw_view, w, h, 0.2, 0.25, slots, cursor,
                ) {
                    let add_view = if targets.up_mips.is_empty() {
                        &targets.down_mips[top_idx].view
                    } else {
                        &targets.up_mips[top_idx].view
                    };
                    let u = BloomUniforms {
                        src_texel: [1.0 / w as f32, 1.0 / h as f32, 1.0 / tw as f32, 1.0 / th as f32],
                        params: [bloom_strength, 0.0, 0.0, 0.0],
                        tint: [1.0, 0.96, 0.9, 1.0],
                    };
                    let b_idx = alloc_bloom(slots, cursor, &targets.fw_view, add_view, u);
                    let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("hanabi_fw_combine"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.fw_out_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    rp.set_pipeline(&self.bloom_combine_off_pipe);
                    rp.set_bind_group(0, &slots[b_idx].1, &[]);
                    rp.draw(0..3, 0..1);
                    &targets.fw_out_view
                } else {
                    &targets.fw_view
                }
            } else {
                &targets.fw_view
            };
            let u = BloomUniforms {
                src_texel: [1.0 / w as f32, 1.0 / h as f32, 0.0, 0.0],
                params: [0.0, 0.0, 1.0, 0.0],
                tint: [1.0; 4],
            };
            let b_idx = alloc_bloom(slots, cursor, src_for_scene, &targets.dummy_view, u);
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hanabi_fw_onto_dst"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst_view,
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
            rp.set_pipeline(&self.blur_blit_off_pipe);
            rp.set_bind_group(0, &slots[b_idx].1, &[]);
            rp.draw(0..3, 0..1);
        };

        // Pass 1: Paragraph Layers (`ActiveLayer`) -> `layer_view` -> `scene_view`
        for layer in &plan.layers {
            let slot_idx = push_view(layer.view);
            let glyph_bg = mk_glyph_bg(slot_idx);
            let use_layer_tex = layer.pose_blur > 0.15 || layer.pose_alpha < 0.998;
            let draw_target = if use_layer_tex {
                // Clear `layer_view`
                let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_layer_clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.layer_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                &targets.layer_view
            } else {
                &targets.scene_view
            };

            // Back sprites + back tris (back ambient + back collage + back ornaments)
            if !layer.back_sprites.is_empty() || !layer.back_tris.is_empty() {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_layer_back"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: draw_target,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if !layer.back_sprites.is_empty() {
                    rp.set_pipeline(&self.sprite_premul_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].sprite_bg, &[]);
                    rp.set_vertex_buffer(0, self.sprite_ibuf.slice(..));
                    rp.draw(0..6, layer.back_sprites.clone());
                }
                if !layer.back_tris.is_empty() {
                    rp.set_pipeline(&self.tri_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].view_only_bg, &[]);
                    rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                    rp.draw(layer.back_tris.clone(), 0..1);
                }
            }

            // Fireworks + bloom
            if layer.has_fireworks {
                render_fireworks_onto(
                    encoder, draw_target, slot_idx,
                    &layer.fw_normal_sprites, &layer.fw_add_sprites,
                    plan.fw_bloom_strength,
                    bloom_slots, &mut next_bloom_slot,
                );
            }

            // Text blocks + glyphs + front ornaments + front collage + front ambient
            if !layer.text_tris.is_empty()
                || !layer.text_glyphs.is_empty()
                || !layer.front_tris.is_empty()
                || !layer.front_sprites.is_empty()
                || !layer.front_glyphs.is_empty()
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_layer_front"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: draw_target,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if !layer.text_tris.is_empty() {
                    rp.set_pipeline(&self.tri_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].view_only_bg, &[]);
                    rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                    rp.draw(layer.text_tris.clone(), 0..1);
                }
                if !layer.text_glyphs.is_empty() {
                    rp.set_pipeline(&self.glyph_pipe);
                    rp.set_bind_group(0, &glyph_bg, &[]);
                    rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                    rp.draw(0..6, layer.text_glyphs.clone());
                }
                if !layer.front_tris.is_empty() {
                    rp.set_pipeline(&self.tri_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].view_only_bg, &[]);
                    rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                    rp.draw(layer.front_tris.clone(), 0..1);
                }
                if !layer.front_sprites.is_empty() {
                    rp.set_pipeline(&self.sprite_premul_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].sprite_bg, &[]);
                    rp.set_vertex_buffer(0, self.sprite_ibuf.slice(..));
                    rp.draw(0..6, layer.front_sprites.clone());
                }
                if !layer.front_glyphs.is_empty() {
                    rp.set_pipeline(&self.glyph_pipe);
                    rp.set_bind_group(0, &glyph_bg, &[]);
                    rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                    rp.draw(0..6, layer.front_glyphs.clone());
                }
            }

            if use_layer_tex {
                let u = BloomUniforms {
                    src_texel: [1.0 / w as f32, 1.0 / h as f32, 0.0, 0.0],
                    params: [0.0, layer.pose_blur, layer.pose_alpha, 0.0],
                    tint: [1.0; 4],
                };
                let b_idx = alloc_bloom(bloom_slots, &mut next_bloom_slot, &targets.layer_view, &targets.dummy_view, u);
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_layer_merge"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.scene_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.blur_blit_off_pipe);
                rp.set_bind_group(0, &bloom_slots[b_idx].1, &[]);
                rp.draw(0..3, 0..1);
            }
        }

        // Pass 2: Credits Poster (`er`) onto `scene_view`
        if plan.credits_active {
            let slot_idx = push_view(plan.credits_view);
            let glyph_bg = mk_glyph_bg(slot_idx);
            render_fireworks_onto(
                encoder, &targets.scene_view, slot_idx,
                &plan.credits_fw_normal, &plan.credits_fw_add,
                plan.fw_bloom_strength,
                bloom_slots, &mut next_bloom_slot,
            );
            if !plan.credits_tris.is_empty() || !plan.credits_sprites.is_empty() || !plan.credits_glyphs.is_empty() {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_credits_draw"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.scene_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if !plan.credits_tris.is_empty() {
                    rp.set_pipeline(&self.tri_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].view_only_bg, &[]);
                    rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                    rp.draw(plan.credits_tris.clone(), 0..1);
                }
                if !plan.credits_sprites.is_empty() {
                    rp.set_pipeline(&self.sprite_premul_pipe);
                    rp.set_bind_group(0, &self.view_slots[slot_idx].sprite_bg, &[]);
                    rp.set_vertex_buffer(0, self.sprite_ibuf.slice(..));
                    rp.draw(0..6, plan.credits_sprites.clone());
                }
                if !plan.credits_glyphs.is_empty() {
                    rp.set_pipeline(&self.glyph_pipe);
                    rp.set_bind_group(0, &glyph_bg, &[]);
                    rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                    rp.draw(0..6, plan.credits_glyphs.clone());
                }
            }
        }

        // Pass 3: Screen Bloom + Blit `scene_view` -> `swap_view`
        let swap_load = if has_custom_bg {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
        };
        if plan.screen_bloom_strength > 0.002 {
            if let Some((top_idx, tw, th)) = run_mip_chain(
                encoder, &targets.scene_view, w, h, 0.5, 0.3, bloom_slots, &mut next_bloom_slot,
            ) {
                let add_view = if targets.up_mips.is_empty() {
                    &targets.down_mips[top_idx].view
                } else {
                    &targets.up_mips[top_idx].view
                };
                let u = BloomUniforms {
                    src_texel: [1.0 / w as f32, 1.0 / h as f32, 1.0 / tw as f32, 1.0 / th as f32],
                    params: [plan.screen_bloom_strength, 0.0, 0.0, 0.0],
                    tint: [1.0, 0.95, 0.98, 1.0],
                };
                let b_idx = alloc_bloom(bloom_slots, &mut next_bloom_slot, &targets.scene_view, add_view, u);
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hanabi_screen_bloom_swap"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: swap_view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: swap_load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rp.set_pipeline(&self.bloom_combine_swap_pipe);
                rp.set_bind_group(0, &bloom_slots[b_idx].1, &[]);
                rp.draw(0..3, 0..1);
            }
        } else {
            let u = BloomUniforms {
                src_texel: [1.0 / w as f32, 1.0 / h as f32, 0.0, 0.0],
                params: [0.0, 0.0, 1.0, 0.0],
                tint: [1.0; 4],
            };
            let b_idx = alloc_bloom(bloom_slots, &mut next_bloom_slot, &targets.scene_view, &targets.dummy_view, u);
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hanabi_scene_to_swap"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: swap_load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(&self.blur_blit_swap_pipe);
            rp.set_bind_group(0, &bloom_slots[b_idx].1, &[]);
            rp.draw(0..3, 0..1);
        }

        // Pass 4: Overlay Frame (`Bi`) directly on `swap_view`
        if !plan.overlay_tris.is_empty() || !plan.overlay_glyphs.is_empty() {
            let slot_idx = push_view(ViewUniforms::identity(w, h));
            let glyph_bg = mk_glyph_bg(slot_idx);
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hanabi_overlay_swap"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !plan.overlay_tris.is_empty() {
                rp.set_pipeline(&self.tri_swap_pipe);
                rp.set_bind_group(0, &self.view_slots[slot_idx].view_only_bg, &[]);
                rp.set_vertex_buffer(0, self.tri_vbuf.slice(..));
                rp.draw(plan.overlay_tris.clone(), 0..1);
            }
            if !plan.overlay_glyphs.is_empty() {
                rp.set_pipeline(&self.glyph_swap_pipe);
                rp.set_bind_group(0, &glyph_bg, &[]);
                rp.set_vertex_buffer(0, self.glyph_ibuf.slice(..));
                rp.draw(0..6, plan.overlay_glyphs.clone());
            }
        }
    }
}
