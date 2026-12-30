//! Multi-pass wgpu Vulkan backend for Machi (町景):
//!   1. Directional shadow depth pass (`1024x1024` Depth32Float, `vs_shadow` / `vs_shadow_inst`)
//!   2. Mirrored reflection pass (`0.5x` Rgba16Float + Depth32Float) for wet asphalt puddles
//!   3. Main 3D HDR scene pass (`Rgba16Float` + `Depth32Float`):
//!      Sky, Toon meshes, Instanced props/bulbs, Wet road/puddles, HDR Glow, Glass,
//!      Textured signs (`SignAtlas`, `StationPylon`, `LyricScreen`, `LedTicker`, `Hologram`, `NoboriFlag`),
//!      Light pools, Volumetric light cones, Steam puffs, Rain/Splashes/Drips/Snow
//!   4. Post-process (`Hr`):
//!      Atmosphere + Depth-edge Ink -> 5-mip Dual Bloom -> 1/4-res Streak Blur ->
//!      4-level Separable Bokeh DoF -> Lens Chromatic Aberration / Stars / Vignette / Grain / Neutral ToneMapping

use bytemuck::{Pod, Zeroable};

use crate::machi_upstream::geom3d::{GeometryBuilder, MeshInstance, MeshVertex};
use crate::machi_upstream::scene_common::{BuiltMachiStage, TexturedKind};
use crate::machi_upstream::text_atlas::{
    RgbaCanvas, generate_light_pool_texture, generate_spill_strip_texture,
};

const SHADER_WGSL: &str = include_str!("shaders/machi.wgsl");
const SHADOW_SIZE: u32 = 1024;
const BLOOM_MIPS: usize = 5;
const DOF_LEVELS: usize = 5;
const BATCH_ALIGN: usize = 256;
const POST_ALIGN: usize = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SceneGlobalsUniform {
    pub view_proj: [[f32; 4]; 4],
    pub view_mat: [[f32; 4]; 4],
    pub shadow_vp: [[f32; 4]; 4],
    pub reflect_mat: [[f32; 4]; 4],
    pub sun_dir_int: [f32; 4],
    pub moon_color: [f32; 4],
    pub hemi_sky: [f32; 4],
    pub hemi_ground: [f32; 4],
    pub snow_params: [f32; 4],
    pub snow_color: [f32; 4],
    pub view_up: [f32; 4],
    pub sky_bottom: [f32; 4],
    pub puddle_wind: [f32; 4],
    pub kick_center_half: [f32; 4],
    pub kick_age: [f32; 4],
    pub kick_amp: [f32; 4],
    pub roofs: [[f32; 4]; 4],
    pub roof_y: [f32; 4],
    pub glints: [[f32; 4]; 3],
    pub weather_params: [f32; 4],
    pub weather_color0: [f32; 4],
    pub weather_color1: [f32; 4],
    pub weather_color2: [f32; 4],
    pub weather_color3: [f32; 4],
    pub weather_color4: [f32; 4],
    pub light_count: [u32; 4],
    pub lights_pos: [[f32; 4]; 16],
    pub lights_dir: [[f32; 4]; 16],
    pub lights_col: [[f32; 4]; 16],
}

impl Default for SceneGlobalsUniform {
    fn default() -> Self {
        Self::zeroed()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct BatchUniformData {
    pub model: [[f32; 4]; 4],
    pub color_level: [f32; 4],
    pub gloss_flags: [f32; 4],
    pub uv_rect: [f32; 4],
    pub screen0: [f32; 4],
    pub screen1: [f32; 4],
    pub screen2: [f32; 4],
    pub screen3: [f32; 4],
    pub screen4: [f32; 4],
    pub screen5: [f32; 4],
    pub screen6: [f32; 4],
    pub _pad0: [f32; 4],
    pub _pad1: [f32; 4],
}

impl Default for BatchUniformData {
    fn default() -> Self {
        Self {
            model: glam::Mat4::IDENTITY.to_cols_array_2d(),
            color_level: [1.0; 4],
            gloss_flags: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            screen0: [0.0; 4],
            screen1: [0.0; 4],
            screen2: [0.0; 4],
            screen3: [0.0; 4],
            screen4: [0.0; 4],
            screen5: [0.0; 4],
            screen6: [0.0; 4],
            _pad0: [0.0; 4],
            _pad1: [0.0; 4],
        }
    }
}

// Dynamic offsets index the packed slice uploaded by write_buffer.
const _: () = assert!(std::mem::size_of::<BatchUniformData>() == BATCH_ALIGN);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PostUniformData {
    pub proj_inv: [[f32; 4]; 4],
    pub cam_world: [[f32; 4]; 4],
    pub texel_aspect: [f32; 4],
    pub ink_params: [f32; 4],
    pub ink_thresh: [f32; 4],
    pub mist_color: [f32; 4],
    pub mist_wind: [f32; 4],
    pub haze_range: [f32; 4],
    pub cloud_color: [f32; 4],
    pub light_col: [f32; 4],
    pub glow_a: [f32; 4],
    pub glow_col_a: [f32; 4],
    pub glow_b: [f32; 4],
    pub glow_col_b: [f32; 4],
    pub dof_params: [f32; 4],
    pub dof_extra: [f32; 4],
    pub bokeh_cfg: [f32; 4],
    pub lens_fx: [f32; 4],
    pub blur_dir: [f32; 4],
    pub streak_tint: [f32; 4],
}

impl Default for PostUniformData {
    fn default() -> Self {
        Self::zeroed()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostUniformSlot {
    data: PostUniformData,
    _align: [f32; 24], // 416 + 96 = 512 bytes
}
const _: () = assert!(std::mem::size_of::<PostUniformSlot>() == POST_ALIGN);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SteamInstance {
    source: [f32; 4], // x, y, z, period
    seed: [f32; 2],   // phase, size
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DripInstance {
    drip: [f32; 4],   // x, z, from, to
    timing: [f32; 2], // period, phase
}

#[derive(Clone, Copy, Debug)]
pub struct MeshSlice {
    pub index_start: u32,
    pub index_count: u32,
    pub base_vertex: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureSlot {
    White = 0,
    SignAtlas = 1,
    LyricScreen = 2,
    LedTicker = 3,
    Hologram = 4,
    Pylon = 5,
    PoolRad = 6,
    PoolWedge = 7,
    SpillRound = 8,
    SpillRect = 9,
}

impl TextureSlot {
    pub const COUNT: usize = 10;

    fn format(self) -> wgpu::TextureFormat {
        // Match the Three.js CanvasTexture color space. LED/hologram and
        // procedural light maps carry scalar masks and must remain linear.
        match self {
            Self::SignAtlas | Self::LyricScreen | Self::Pylon => wgpu::TextureFormat::Rgba8UnormSrgb,
            _ => wgpu::TextureFormat::Rgba8Unorm,
        }
    }
}

pub struct DrawCall {
    pub slice: MeshSlice,
    pub batch: BatchUniformData,
    pub tex: TextureSlot,
    pub cast_shadow: bool,
    pub reflect: bool,
}

pub struct InstancedDrawCall {
    pub slice: MeshSlice,
    pub inst_start: u32,
    pub inst_count: u32,
    pub cast_shadow: bool,
    pub reflect: bool,
}

pub struct MachiFramePlan {
    pub main_globals: SceneGlobalsUniform,
    pub mirror_globals: SceneGlobalsUniform,
    pub sky_top_linear: [f32; 3],
    pub sky_bot_linear: [f32; 3],
    pub render_reflection: bool,
    pub update_shadow: bool,
    pub rain_visible: bool,
    pub snow_visible: bool,
    pub drip_visible: bool,
    pub dof_active: bool,
    pub bokeh_level: usize,
    pub bloom_enabled: bool,
    pub streak_enabled: bool,
    pub cutout_mode: bool,
    pub post_base: PostUniformData,
    pub toon_draws: Vec<DrawCall>,
    pub instanced_draws: Vec<InstancedDrawCall>,
    pub wet_draws: Vec<DrawCall>,
    pub glow_draws: Vec<DrawCall>,
    // The glass reflection uses a luminous stand-in; it must not obscure the actual bar.
    pub reflection_window: Option<usize>,
    pub glass_draws: Vec<DrawCall>,
    pub textured_opaque: Vec<DrawCall>,
    pub textured_add: Vec<DrawCall>,
    pub pool_shadow_draws: Vec<DrawCall>,
    pub pool_add_draws: Vec<DrawCall>,
    pub cone_draws: Vec<DrawCall>,
    pub instances_data: Vec<MeshInstance>,
}

struct MachiRenderTargets {
    width: u32,
    height: u32,
    _hdr_tex: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    _lit_tex: wgpu::Texture,
    lit_view: wgpu::TextureView,
    _reflect_tex: wgpu::Texture,
    reflect_view: wgpu::TextureView,
    _reflect_depth: wgpu::Texture,
    reflect_depth_view: wgpu::TextureView,
    reflect_w: u32,
    reflect_h: u32,
    bloom_h: Vec<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    bloom_v: Vec<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    _bloom_comb_tex: wgpu::Texture,
    bloom_comb_view: wgpu::TextureView,
    _streak_a: wgpu::Texture,
    streak_a_view: wgpu::TextureView,
    _streak_b: wgpu::Texture,
    streak_b_view: wgpu::TextureView,
    streak_w: u32,
    streak_h: u32,
    _glow_merged: wgpu::Texture,
    glow_merged_view: wgpu::TextureView,
    dof_chain: Vec<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    dof_work_a: Vec<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
    dof_work_b: Vec<(u32, u32, wgpu::Texture, wgpu::TextureView)>,
}

impl MachiRenderTargets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let w = width.max(2);
        let h = height.max(2);
        let mk_color = |tw: u32, th: u32, fmt: wgpu::TextureFormat, label: &str| {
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
                format: fmt,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let mk_depth = |tw: u32, th: u32, label: &str| {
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
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };

        let hdr = wgpu::TextureFormat::Rgba16Float;
        let (_hdr_tex, hdr_view) = mk_color(w, h, hdr, "machi_hdr");
        let (_depth_tex, depth_view) = mk_depth(w, h, "machi_depth");
        let (_lit_tex, lit_view) = mk_color(w, h, hdr, "machi_lit");

        let reflect_w = (w / 2).max(128);
        let reflect_h = (h / 2).max(128);
        let (_reflect_tex, reflect_view) = mk_color(reflect_w, reflect_h, hdr, "machi_reflect");
        let (_reflect_depth, reflect_depth_view) =
            mk_depth(reflect_w, reflect_h, "machi_reflect_depth");

        // Bloom mip chain (matching Three.js UnrealBloomPass scaling by 2 from half-res)
        let mut bloom_h = Vec::with_capacity(BLOOM_MIPS);
        let mut bloom_v = Vec::with_capacity(BLOOM_MIPS);
        let mut bw = (w / 2).max(2);
        let mut bh = (h / 2).max(2);
        for lv in 0..BLOOM_MIPS {
            let (ht, hv) = mk_color(bw, bh, hdr, &format!("machi_bloom_h_{lv}"));
            let (vt, vv) = mk_color(bw, bh, hdr, &format!("machi_bloom_v_{lv}"));
            bloom_h.push((bw, bh, ht, hv));
            bloom_v.push((bw, bh, vt, vv));
            bw = (bw / 2).max(2);
            bh = (bh / 2).max(2);
        }
        let (_bloom_comb_tex, bloom_comb_view) =
            mk_color((w / 2).max(2), (h / 2).max(2), hdr, "machi_bloom_comb");

        let streak_w = (w / 4).max(2);
        let streak_h = (h / 4).max(2);
        let (_streak_a, streak_a_view) = mk_color(streak_w, streak_h, hdr, "machi_streak_a");
        let (_streak_b, streak_b_view) = mk_color(streak_w, streak_h, hdr, "machi_streak_b");
        let (_glow_merged, glow_merged_view) =
            mk_color((w / 2).max(2), (h / 2).max(2), hdr, "machi_glow_merged");

        let mut dof_chain = Vec::with_capacity(DOF_LEVELS);
        let mut dof_work_a = Vec::with_capacity(DOF_LEVELS);
        let mut dof_work_b = Vec::with_capacity(DOF_LEVELS);
        for lv in 0..DOF_LEVELS {
            let div = 1u32 << (lv + 1);
            let dw = (w / div).max(2);
            let dh = (h / div).max(2);
            let (ct, cv) = mk_color(dw, dh, hdr, &format!("machi_dof_c_{lv}"));
            let (at, av) = mk_color(dw, dh, hdr, &format!("machi_dof_a_{lv}"));
            let (bt, bv) = mk_color(dw, dh, hdr, &format!("machi_dof_b_{lv}"));
            dof_chain.push((dw, dh, ct, cv));
            dof_work_a.push((dw, dh, at, av));
            dof_work_b.push((dw, dh, bt, bv));
        }

        Self {
            width: w,
            height: h,
            _hdr_tex,
            hdr_view,
            _depth_tex,
            depth_view,
            _lit_tex,
            lit_view,
            _reflect_tex,
            reflect_view,
            _reflect_depth,
            reflect_depth_view,
            reflect_w,
            reflect_h,
            bloom_h,
            bloom_v,
            _bloom_comb_tex,
            bloom_comb_view,
            _streak_a,
            streak_a_view,
            _streak_b,
            streak_b_view,
            streak_w,
            streak_h,
            _glow_merged,
            glow_merged_view,
            dof_chain,
            dof_work_a,
            dof_work_b,
        }
    }
}

pub struct UploadedStageMesh {
    pub vbuf: wgpu::Buffer,
    pub ibuf: wgpu::Buffer,
    pub toon_slices: Vec<MeshSlice>,
    pub glass_slice: MeshSlice,
    pub instanced_slices: Vec<MeshSlice>,
    pub glow_slices: Vec<MeshSlice>,
    pub wet_slices: Vec<MeshSlice>,
    pub door_slices: Vec<(MeshSlice, MeshSlice)>,
    pub fan_slices: Vec<MeshSlice>,
    pub bulb_slice: MeshSlice,
    pub light_cone_slices: Vec<MeshSlice>,
    pub unit_plane_slice: MeshSlice,
    pub flag_plane_slice: MeshSlice,
    pub car_body: MeshSlice,
    pub car_cabin: MeshSlice,
    pub car_roof: MeshSlice,
    pub car_taxi_lamp: MeshSlice,
    pub car_headlights: MeshSlice,
    pub car_taillights: MeshSlice,
    pub car_wheel: MeshSlice,
    pub car_shadow: MeshSlice,
    pub car_pool: MeshSlice,
    rain_buf: wgpu::Buffer,
    rain_count: u32,
    splash_buf: wgpu::Buffer,
    splash_count: u32,
    drip_buf: wgpu::Buffer,
    drip_count: u32,
    snow_buf: wgpu::Buffer,
    snow_count: u32,
    steam_buf: wgpu::Buffer,
    steam_count: u32,
}

fn push_mesh(
    verts: &mut Vec<MeshVertex>,
    idxs: &mut Vec<u32>,
    geom: &GeometryBuilder,
) -> MeshSlice {
    let base_vertex = verts.len() as i32;
    let index_start = idxs.len() as u32;
    let index_count = geom.indices.len() as u32;
    verts.extend_from_slice(&geom.vertices);
    idxs.extend_from_slice(&geom.indices);
    MeshSlice {
        index_start,
        index_count,
        base_vertex,
    }
}

fn build_subdivided_plane(seg_x: u32, seg_y: u32) -> GeometryBuilder {
    let mut g = GeometryBuilder::new();
    let nx = seg_x.max(1);
    let ny = seg_y.max(1);
    for iy in 0..=ny {
        let v = iy as f32 / ny as f32;
        for ix in 0..=nx {
            let u = ix as f32 / nx as f32;
            g.vertices.push(MeshVertex {
                pos: [u - 0.5, v - 0.5, 0.0],
                normal: [0.0, 0.0, 1.0],
                uv: [u, v],
            });
        }
    }
    let stride = nx + 1;
    for iy in 0..ny {
        for ix in 0..nx {
            let i0 = iy * stride + ix;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            g.indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
    }
    g
}

fn make_rgba_tex(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    w: u32,
    h: u32,
    data: &[u8],
    format: wgpu::TextureFormat,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    upload_tex(queue, &tex, w, h, data);
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn upload_tex(queue: &wgpu::Queue, tex: &wgpu::Texture, w: u32, h: u32, data: &[u8]) {
    if w == 0 || h == 0 || data.len() < (w * h * 4) as usize {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &data[..(w * h * 4) as usize],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 4),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

pub struct MachiGpu {
    swap_format: wgpu::TextureFormat,
    _shader: wgpu::ShaderModule,

    scene_bgl: wgpu::BindGroupLayout,
    batch_bgl: wgpu::BindGroupLayout,
    post_bgl: wgpu::BindGroupLayout,

    shadow_pipe: wgpu::RenderPipeline,
    shadow_inst_pipe: wgpu::RenderPipeline,
    sky_pipe: wgpu::RenderPipeline,
    toon_pipe: wgpu::RenderPipeline,
    toon_inst_pipe: wgpu::RenderPipeline,
    glow_pipe: wgpu::RenderPipeline,
    glass_pipe: wgpu::RenderPipeline,
    wet_pipe: wgpu::RenderPipeline,
    tex_opaque_pipe: wgpu::RenderPipeline,
    tex_add_pipe: wgpu::RenderPipeline,
    pool_shadow_pipe: wgpu::RenderPipeline,
    pool_add_pipe: wgpu::RenderPipeline,
    cone_pipe: wgpu::RenderPipeline,
    steam_pipe: wgpu::RenderPipeline,
    rain_pipe: wgpu::RenderPipeline,
    splash_pipe: wgpu::RenderPipeline,
    drip_pipe: wgpu::RenderPipeline,
    snow_pipe: wgpu::RenderPipeline,

    // Reflection pass (DoubleSide / None cull because mirror flips winding)
    reflect_sky_pipe: wgpu::RenderPipeline,
    reflect_toon_pipe: wgpu::RenderPipeline,
    reflect_toon_inst_pipe: wgpu::RenderPipeline,
    reflect_glow_pipe: wgpu::RenderPipeline,
    reflect_tex_opaque_pipe: wgpu::RenderPipeline,
    reflect_tex_add_pipe: wgpu::RenderPipeline,

    // Post pipelines (all Rgba16Float except lens -> swap_format)
    atmo_pipe: wgpu::RenderPipeline,
    bloom_bright_pipe: wgpu::RenderPipeline,
    bloom_blur_pipe: wgpu::RenderPipeline,
    bloom_combine_pipe: wgpu::RenderPipeline,
    streak_bright_pipe: wgpu::RenderPipeline,
    streak_blur_pipe: wgpu::RenderPipeline,
    glow_merge_pipe: wgpu::RenderPipeline,
    dof_prefilter_pipe: wgpu::RenderPipeline,
    dof_down_pipe: wgpu::RenderPipeline,
    dof_gather_pipe: wgpu::RenderPipeline,
    dof_tent_pipe: wgpu::RenderPipeline,
    lens_pipe_opaque: wgpu::RenderPipeline,
    lens_pipe_cutout: wgpu::RenderPipeline,

    linear_samp: wgpu::Sampler,
    shadow_samp: wgpu::Sampler,

    _shadow_tex: wgpu::Texture,
    shadow_view: wgpu::TextureView,
    _dummy_shadow: wgpu::Texture,
    dummy_shadow_view: wgpu::TextureView,
    _dummy_reflect: wgpu::Texture,
    dummy_reflect_view: wgpu::TextureView,
    _dummy_black: wgpu::Texture,
    dummy_black_view: wgpu::TextureView,

    scene_main_ubuf: wgpu::Buffer,
    scene_mirror_ubuf: wgpu::Buffer,
    batch_ubuf: wgpu::Buffer,
    batch_capacity: usize,
    post_ubuf: wgpu::Buffer,
    post_capacity: usize,
    inst_buf: wgpu::Buffer,
    inst_capacity: usize,

    tex_slots: Vec<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    batch_bgs: Vec<wgpu::BindGroup>,

    targets: Option<MachiRenderTargets>,
    pub stage_mesh: Option<UploadedStageMesh>,
}

impl MachiGpu {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        swap_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("machi_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER_WGSL.into()),
        });

        let linear_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("machi_linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let shadow_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("machi_shadow_cmp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("machi_scene_bgl"),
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
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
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

        let batch_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("machi_batch_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<BatchUniformData>() as u64,
                        ),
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

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("machi_post_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<PostUniformData>() as u64,
                        ),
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let scene_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("machi_scene_pl"),
            bind_group_layouts: &[&scene_bgl, &batch_bgl],
            push_constant_ranges: &[],
        });
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("machi_post_pl"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });

        let mesh_attrs = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 24,
                shader_location: 2,
            },
        ];
        let mesh_vbl = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<MeshVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &mesh_attrs,
        }];
        let inst_attrs = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 3,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 4,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 32,
                shader_location: 5,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 48,
                shader_location: 6,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 64,
                shader_location: 7,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 80,
                shader_location: 8,
            },
        ];
        let inst_vbl = [
            mesh_vbl[0].clone(),
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<MeshInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &inst_attrs,
            },
        ];

        let shadow_pipe = Self::mk_shadow_pipe(device, &shader, &scene_pl, "vs_shadow", &mesh_vbl);
        let shadow_inst_pipe =
            Self::mk_shadow_pipe(device, &shader, &scene_pl, "vs_shadow_inst", &inst_vbl);

        let hdr = wgpu::TextureFormat::Rgba16Float;
        let additive = wgpu::BlendState {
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

        let mk_3d = |vs: &str,
                     fs: &str,
                     vbl: &[wgpu::VertexBufferLayout<'_>],
                     blend: Option<wgpu::BlendState>,
                     depth_write: bool,
                     cull: Option<wgpu::Face>,
                     label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&scene_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: vbl,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: depth_write,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };

        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("machi_sky_pipe"),
            layout: Some(&scene_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sky"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let toon_pipe = mk_3d("vs_toon", "fs_toon", &mesh_vbl, None, true, Some(wgpu::Face::Back), "machi_toon");
        let toon_inst_pipe = mk_3d("vs_toon_inst", "fs_toon_inst", &inst_vbl, None, true, Some(wgpu::Face::Back), "machi_toon_inst");
        let glow_pipe = mk_3d("vs_toon", "fs_glow", &mesh_vbl, None, true, Some(wgpu::Face::Back), "machi_glow");
        let glass_pipe = mk_3d("vs_toon", "fs_glass", &mesh_vbl, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), false, None, "machi_glass");
        let wet_pipe = mk_3d("vs_toon", "fs_wet", &mesh_vbl, None, true, None, "machi_wet");
        let tex_opaque_pipe = mk_3d("vs_textured", "fs_textured", &mesh_vbl, None, true, None, "machi_tex_opaque");
        let tex_add_pipe = mk_3d("vs_textured", "fs_textured", &mesh_vbl, Some(additive), false, None, "machi_tex_add");
        let pool_shadow_pipe = mk_3d("vs_toon", "fs_light_pool", &mesh_vbl, Some(wgpu::BlendState::ALPHA_BLENDING), false, None, "machi_pool_sh");
        let pool_add_pipe = mk_3d("vs_toon", "fs_light_pool", &mesh_vbl, Some(additive), false, None, "machi_pool_add");
        let cone_pipe = mk_3d("vs_toon", "fs_light_cone", &mesh_vbl, Some(additive), false, None, "machi_cone");

        // Reflection pipelines (Front/None culled)
        let reflect_sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("machi_reflect_sky"),
            layout: Some(&scene_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_sky"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let reflect_toon_pipe = mk_3d("vs_toon", "fs_toon", &mesh_vbl, None, true, None, "machi_r_toon");
        let reflect_toon_inst_pipe = mk_3d("vs_toon_inst", "fs_toon_inst", &inst_vbl, None, true, None, "machi_r_toon_inst");
        let reflect_glow_pipe = mk_3d("vs_toon", "fs_glow", &mesh_vbl, None, true, None, "machi_r_glow");
        let reflect_tex_opaque_pipe = mk_3d("vs_textured", "fs_textured", &mesh_vbl, None, true, None, "machi_r_tex_op");
        let reflect_tex_add_pipe = mk_3d("vs_textured", "fs_textured", &mesh_vbl, Some(additive), false, None, "machi_r_tex_add");

        // Weather pipelines
        let w4_attrs = [wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: 0,
            shader_location: 0,
        }];
        let w4_vbl = [wgpu::VertexBufferLayout {
            array_stride: 16,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &w4_attrs,
        }];
        let w6_attrs = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 16,
                shader_location: 1,
            },
        ];
        let w6_vbl = [wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &w6_attrs,
        }];

        let steam_pipe = mk_3d("vs_steam", "fs_steam", &w6_vbl, Some(additive), false, None, "machi_steam");
        let rain_pipe = mk_3d("vs_rain", "fs_rain", &w4_vbl, Some(additive), false, None, "machi_rain");
        let splash_pipe = mk_3d("vs_splash", "fs_splash", &w4_vbl, Some(additive), false, None, "machi_splash");
        let drip_pipe = mk_3d("vs_drip", "fs_drip", &w6_vbl, Some(additive), false, None, "machi_drip");
        let snow_pipe = mk_3d("vs_snow", "fs_snow", &w4_vbl, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), false, None, "machi_snow");

        // Post pipelines
        let atmo_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_atmosphere", hdr, None);
        let bloom_bright_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_bloom_bright", hdr, None);
        let bloom_blur_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_bloom_blur", hdr, None);
        let bloom_combine_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_bloom_combine", hdr, None);
        let streak_bright_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_streak_bright", hdr, None);
        let streak_blur_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_streak_blur", hdr, None);
        let glow_merge_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_glow_merge", hdr, None);
        let dof_prefilter_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_dof_prefilter", hdr, None);
        let dof_down_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_dof_down", hdr, None);
        let dof_gather_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_dof_gather", hdr, None);
        let dof_tent_pipe = Self::mk_post_pipe(device, &shader, &post_pl, "fs_dof_tent", hdr, None);
        let lens_pipe_opaque = Self::mk_post_pipe(device, &shader, &post_pl, "fs_lens_output", swap_format, None);
        let lens_pipe_cutout = Self::mk_post_pipe(
            device,
            &shader,
            &post_pl,
            "fs_lens_output",
            swap_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("machi_shadow_map"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let dummy_shadow = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("machi_dummy_shadow"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_shadow_view = dummy_shadow.create_view(&wgpu::TextureViewDescriptor::default());

        let (dummy_reflect, dummy_reflect_view) = make_rgba_tex(
            device,
            queue,
            2,
            2,
            &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
            TextureSlot::White.format(),
            "machi_dummy_refl",
        );
        let (dummy_black, dummy_black_view) = make_rgba_tex(
            device,
            queue,
            2,
            2,
            &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
            TextureSlot::White.format(),
            "machi_dummy_blk",
        );

        let scene_main_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_scene_main"),
            size: std::mem::size_of::<SceneGlobalsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let scene_mirror_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_scene_mirror"),
            size: std::mem::size_of::<SceneGlobalsUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let batch_capacity = 512usize;
        let batch_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_batch_ubuf"),
            size: (batch_capacity * BATCH_ALIGN) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let post_capacity = 64usize;
        let post_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_post_ubuf"),
            size: (post_capacity * POST_ALIGN) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inst_capacity = 4096usize;
        let inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("machi_inst_buf"),
            size: (inst_capacity * std::mem::size_of::<MeshInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Build default textures for all TextureSlots
        let pool_rad = generate_light_pool_texture(false);
        let pool_wedge = generate_light_pool_texture(true);
        let spill_round = generate_spill_strip_texture(true);
        let spill_rect = generate_spill_strip_texture(false);
        let slot_defs: [(TextureSlot, u32, u32, &[u8], &str); TextureSlot::COUNT] = [
            (TextureSlot::White, 2, 2, &[255u8; 16], "machi_white"),
            (TextureSlot::SignAtlas, 2, 2, &[255u8; 16], "machi_sign_atlas"),
            (TextureSlot::LyricScreen, 2, 2, &[0u8; 16], "machi_lyric_screen"),
            (TextureSlot::LedTicker, 2, 2, &[0u8; 16], "machi_led_ticker"),
            (TextureSlot::Hologram, 2, 2, &[0u8; 16], "machi_hologram"),
            (TextureSlot::Pylon, 2, 2, &[0u8; 16], "machi_pylon"),
            (TextureSlot::PoolRad, pool_rad.width, pool_rad.height, &pool_rad.data, "machi_pool_rad"),
            (TextureSlot::PoolWedge, pool_wedge.width, pool_wedge.height, &pool_wedge.data, "machi_pool_wedge"),
            (TextureSlot::SpillRound, spill_round.width, spill_round.height, &spill_round.data, "machi_spill_rnd"),
            (TextureSlot::SpillRect, spill_rect.width, spill_rect.height, &spill_rect.data, "machi_spill_rect"),
        ];
        let mut tex_slots = Vec::with_capacity(TextureSlot::COUNT);
        for (slot, tw, th, bytes, label) in slot_defs {
            debug_assert_eq!(slot as usize, tex_slots.len());
            let (tex, view) = make_rgba_tex(device, queue, tw, th, bytes, slot.format(), label);
            tex_slots.push((tex, view, tw, th));
        }

        let batch_bgs = Self::build_batch_bgs(device, &batch_bgl, &batch_ubuf, &tex_slots, &linear_samp);

        Self {
            swap_format,
            _shader: shader,
            scene_bgl,
            batch_bgl,
            post_bgl,
            shadow_pipe,
            shadow_inst_pipe,
            sky_pipe,
            toon_pipe,
            toon_inst_pipe,
            glow_pipe,
            glass_pipe,
            wet_pipe,
            tex_opaque_pipe,
            tex_add_pipe,
            pool_shadow_pipe,
            pool_add_pipe,
            cone_pipe,
            steam_pipe,
            rain_pipe,
            splash_pipe,
            drip_pipe,
            snow_pipe,
            reflect_sky_pipe,
            reflect_toon_pipe,
            reflect_toon_inst_pipe,
            reflect_glow_pipe,
            reflect_tex_opaque_pipe,
            reflect_tex_add_pipe,
            atmo_pipe,
            bloom_bright_pipe,
            bloom_blur_pipe,
            bloom_combine_pipe,
            streak_bright_pipe,
            streak_blur_pipe,
            glow_merge_pipe,
            dof_prefilter_pipe,
            dof_down_pipe,
            dof_gather_pipe,
            dof_tent_pipe,
            lens_pipe_opaque,
            lens_pipe_cutout,
            linear_samp,
            shadow_samp,
            _shadow_tex: shadow_tex,
            shadow_view,
            _dummy_shadow: dummy_shadow,
            dummy_shadow_view,
            _dummy_reflect: dummy_reflect,
            dummy_reflect_view,
            _dummy_black: dummy_black,
            dummy_black_view,
            scene_main_ubuf,
            scene_mirror_ubuf,
            batch_ubuf,
            batch_capacity,
            post_ubuf,
            post_capacity,
            inst_buf,
            inst_capacity,
            tex_slots,
            batch_bgs,
            targets: None,
            stage_mesh: None,
        }
    }

    fn build_batch_bgs(
        device: &wgpu::Device,
        batch_bgl: &wgpu::BindGroupLayout,
        batch_ubuf: &wgpu::Buffer,
        tex_slots: &[(wgpu::Texture, wgpu::TextureView, u32, u32)],
        linear_samp: &wgpu::Sampler,
    ) -> Vec<wgpu::BindGroup> {
        tex_slots
            .iter()
            .enumerate()
            .map(|(i, (_, view, _, _))| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("machi_batch_bg_{i}")),
                    layout: batch_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: batch_ubuf,
                                offset: 0,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<BatchUniformData>() as u64,
                                ),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(linear_samp),
                        },
                    ],
                })
            })
            .collect()
    }

    fn mk_shadow_pipe(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        pl: &wgpu::PipelineLayout,
        vs: &str,
        vbl: &[wgpu::VertexBufferLayout<'_>],
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vs),
                buffers: vbl,
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.5,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        })
    }

    fn mk_post_pipe(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        pl: &wgpu::PipelineLayout,
        fs: &str,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(pl),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_full"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        })
    }

    pub fn rebuild_swap_pipeline(&mut self, device: &wgpu::Device, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("machi_post_pl_rebuild"),
            bind_group_layouts: &[&self.post_bgl],
            push_constant_ranges: &[],
        });
        self.lens_pipe_opaque =
            Self::mk_post_pipe(device, &self._shader, &post_pl, "fs_lens_output", swap_format, None);
        self.lens_pipe_cutout = Self::mk_post_pipe(
            device,
            &self._shader,
            &post_pl,
            "fs_lens_output",
            swap_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
    }

    pub fn update_canvas_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        slot: TextureSlot,
        canvas: &RgbaCanvas,
        label: &str,
    ) {
        let idx = slot as usize;
        let (_, _, tw, th) = self.tex_slots[idx];
        if tw != canvas.width || th != canvas.height {
            let (tex, view) =
                make_rgba_tex(device, queue, canvas.width, canvas.height, &canvas.data, slot.format(), label);
            self.tex_slots[idx] = (tex, view, canvas.width, canvas.height);
            self.batch_bgs = Self::build_batch_bgs(
                device,
                &self.batch_bgl,
                &self.batch_ubuf,
                &self.tex_slots,
                &self.linear_samp,
            );
        } else {
            upload_tex(queue, &self.tex_slots[idx].0, canvas.width, canvas.height, &canvas.data);
        }
    }

    pub fn upload_stage(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, stage: &BuiltMachiStage) {
        let mut verts = Vec::<MeshVertex>::with_capacity(65536);
        let mut idxs = Vec::<u32>::with_capacity(131072);

        let toon_slices: Vec<MeshSlice> = stage
            .toon_batches
            .iter()
            .map(|b| push_mesh(&mut verts, &mut idxs, &b.geom))
            .collect();
        let glass_slice = push_mesh(&mut verts, &mut idxs, &stage.glass_batch);
        let instanced_slices: Vec<MeshSlice> = stage
            .instanced_batches
            .iter()
            .map(|b| push_mesh(&mut verts, &mut idxs, &b.geom))
            .collect();
        let glow_slices: Vec<MeshSlice> = stage
            .glow_batches
            .iter()
            .map(|b| push_mesh(&mut verts, &mut idxs, &b.geom))
            .collect();
        let wet_slices: Vec<MeshSlice> = stage
            .wet_surfaces
            .iter()
            .map(|w| {
                let mut g = GeometryBuilder::new();
                crate::machi_upstream::geom3d::push_ground_rect(&mut g, w.x0, w.x1, w.z0, w.z1, w.y);
                push_mesh(&mut verts, &mut idxs, &g)
            })
            .collect();

        let door_slices: Vec<(MeshSlice, MeshSlice)> = stage
            .doors
            .iter()
            .map(|d| {
                (
                    push_mesh(&mut verts, &mut idxs, &d.geom),
                    push_mesh(&mut verts, &mut idxs, &d.glass_geom),
                )
            })
            .collect();
        let fan_slices: Vec<MeshSlice> = stage
            .fans
            .iter()
            .map(|f| push_mesh(&mut verts, &mut idxs, &f.geom))
            .collect();

        let mut bulb_geom = GeometryBuilder::new();
        crate::machi_upstream::geom3d::push_sphere_arc(
            &mut bulb_geom,
            0.036,
            8,
            6,
            0.0,
            std::f32::consts::TAU,
            0.0,
            std::f32::consts::PI,
            glam::Mat4::IDENTITY,
        );
        let bulb_slice = push_mesh(&mut verts, &mut idxs, &bulb_geom);

        let light_cone_slices: Vec<MeshSlice> = stage
            .light_cones
            .iter()
            .map(|c| {
                let dir = c.target - c.apex;
                let height = dir.length().max(0.1);
                let mut cg = GeometryBuilder::new();
                crate::machi_upstream::geom3d::push_cylinder(
                    &mut cg,
                    // +Y is the lamp apex. The open, wide end faces the ground.
                    0.0,
                    c.radius,
                    height,
                    20,
                    true,
                    0.0,
                    std::f32::consts::TAU,
                    glam::Mat4::IDENTITY,
                );
                let axis = dir / height;
                let rot = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Y, axis);
                let mid = (c.apex + c.target) * 0.5;
                let mut xformed = GeometryBuilder::new();
                xformed.append_transformed(
                    &cg,
                    glam::Mat4::from_rotation_translation(rot, mid),
                );
                push_mesh(&mut verts, &mut idxs, &xformed)
            })
            .collect();

        let unit_plane = build_subdivided_plane(1, 1);
        let unit_plane_slice = push_mesh(&mut verts, &mut idxs, &unit_plane);
        let flag_plane = build_subdivided_plane(12, 4);
        let flag_plane_slice = push_mesh(&mut verts, &mut idxs, &flag_plane);

        let car = crate::machi_upstream::scene_common::build_traffic_geometries();
        let car_body = push_mesh(&mut verts, &mut idxs, &car.body);
        let car_cabin = push_mesh(&mut verts, &mut idxs, &car.cabin);
        let car_roof = push_mesh(&mut verts, &mut idxs, &car.roof);
        let car_taxi_lamp = push_mesh(&mut verts, &mut idxs, &car.taxi_lamp);
        let car_headlights = push_mesh(&mut verts, &mut idxs, &car.headlights);
        let car_taillights = push_mesh(&mut verts, &mut idxs, &car.taillights);
        let car_wheel = push_mesh(&mut verts, &mut idxs, &car.wheel);
        let car_shadow = push_mesh(&mut verts, &mut idxs, &car.shadow_quad);
        let car_pool = push_mesh(&mut verts, &mut idxs, &car.pool_quad);

        if verts.is_empty() {
            verts.push(MeshVertex {
                pos: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0; 2],
            });
            idxs.extend_from_slice(&[0, 0, 0]);
        }

        let mk_buf = |data: &[u8], usage: wgpu::BufferUsages, label: &str| {
            let safe = if data.is_empty() { &[0u8; 32] } else { data };
            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: safe.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buf, 0, safe);
            buf
        };

        let vbuf = mk_buf(
            bytemuck::cast_slice(&verts),
            wgpu::BufferUsages::VERTEX,
            "machi_stage_vbuf",
        );
        let ibuf = mk_buf(
            bytemuck::cast_slice(&idxs),
            wgpu::BufferUsages::INDEX,
            "machi_stage_ibuf",
        );

        let weather = crate::machi_upstream::scene_common::generate_weather_buffers(
            &stage.drips,
            stage.half_extent,
        );
        let mk_inst_init =
            |data: &[u8], label: &str| mk_buf(data, wgpu::BufferUsages::VERTEX, label);

        let rain_buf = mk_inst_init(bytemuck::cast_slice(&weather.rain_seeds), "machi_rain");
        let splash_buf = mk_inst_init(bytemuck::cast_slice(&weather.splash_seeds), "machi_splash");
        let snow_buf = mk_inst_init(bytemuck::cast_slice(&weather.snow_seeds), "machi_snow");
        let drip_insts: Vec<DripInstance> = weather
            .drip_data
            .iter()
            .map(|d| DripInstance {
                drip: [d[0], d[1], d[2], d[3]],
                timing: [d[4], d[5]],
            })
            .collect();
        let drip_buf = mk_inst_init(bytemuck::cast_slice(&drip_insts), "machi_drip");

        let mut steam_insts = Vec::new();
        let mut srng = crate::machi_upstream::palette::SeedRng::from_str("machi:steam");
        for src in &stage.steam_sources {
            for i in 0..src.puffs {
                steam_insts.push(SteamInstance {
                    source: [src.pos.x, src.pos.y, src.pos.z, src.period],
                    seed: [
                        (i as f32 + srng.next_f32() * 0.4) / src.puffs.max(1) as f32,
                        src.size,
                    ],
                });
            }
        }
        let steam_buf = mk_inst_init(bytemuck::cast_slice(&steam_insts), "machi_steam");

        self.stage_mesh = Some(UploadedStageMesh {
            vbuf,
            ibuf,
            toon_slices,
            glass_slice,
            instanced_slices,
            glow_slices,
            wet_slices,
            door_slices,
            fan_slices,
            bulb_slice,
            light_cone_slices,
            unit_plane_slice,
            flag_plane_slice,
            car_body,
            car_cabin,
            car_roof,
            car_taxi_lamp,
            car_headlights,
            car_taillights,
            car_wheel,
            car_shadow,
            car_pool,
            rain_buf,
            rain_count: weather.rain_seeds.len() as u32,
            splash_buf,
            splash_count: weather.splash_seeds.len() as u32,
            drip_buf,
            drip_count: drip_insts.len() as u32,
            snow_buf,
            snow_count: weather.snow_seeds.len() as u32,
            steam_buf,
            steam_count: steam_insts.len() as u32,
        });
    }

    pub fn draw_prepared(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        width: u32,
        height: u32,
        plan: &MachiFramePlan,
    ) {
        if self.stage_mesh.is_none() {
            return;
        }
        if self
            .targets
            .as_ref()
            .is_none_or(|t| t.width != width.max(2) || t.height != height.max(2))
        {
            self.targets = Some(MachiRenderTargets::new(device, width, height));
        }

        // Pack all batch uniforms across the frame into slots
        let mut batch_slots = Vec::<BatchUniformData>::with_capacity(256);
        let push_slot = |slots: &mut Vec<BatchUniformData>, b: BatchUniformData| -> u32 {
            let off = (slots.len() * BATCH_ALIGN) as u32;
            slots.push(b);
            off
        };

        let mut sky_batch = BatchUniformData::default();
        sky_batch.color_level = [
            plan.sky_top_linear[0],
            plan.sky_top_linear[1],
            plan.sky_top_linear[2],
            1.0,
        ];
        sky_batch.screen0 = [
            plan.sky_bot_linear[0],
            plan.sky_bot_linear[1],
            plan.sky_bot_linear[2],
            0.0,
        ];
        let sky_off = push_slot(&mut batch_slots, sky_batch);
        let identity_inst_off = push_slot(&mut batch_slots, BatchUniformData::default());

        let mut toon_offs = Vec::with_capacity(plan.toon_draws.len());
        for d in &plan.toon_draws {
            toon_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut wet_offs = Vec::with_capacity(plan.wet_draws.len());
        for d in &plan.wet_draws {
            wet_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut glow_offs = Vec::with_capacity(plan.glow_draws.len());
        for d in &plan.glow_draws {
            glow_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut glass_offs = Vec::with_capacity(plan.glass_draws.len());
        for d in &plan.glass_draws {
            glass_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut tex_op_offs = Vec::with_capacity(plan.textured_opaque.len());
        for d in &plan.textured_opaque {
            tex_op_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut tex_add_offs = Vec::with_capacity(plan.textured_add.len());
        for d in &plan.textured_add {
            tex_add_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut pool_sh_offs = Vec::with_capacity(plan.pool_shadow_draws.len());
        for d in &plan.pool_shadow_draws {
            pool_sh_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut pool_add_offs = Vec::with_capacity(plan.pool_add_draws.len());
        for d in &plan.pool_add_draws {
            pool_add_offs.push(push_slot(&mut batch_slots, d.batch));
        }
        let mut cone_offs = Vec::with_capacity(plan.cone_draws.len());
        for d in &plan.cone_draws {
            cone_offs.push(push_slot(&mut batch_slots, d.batch));
        }

        if batch_slots.len() > self.batch_capacity {
            self.batch_capacity = batch_slots.len().next_power_of_two();
            self.batch_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("machi_batch_ubuf"),
                size: (self.batch_capacity * BATCH_ALIGN) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.batch_bgs = Self::build_batch_bgs(
                device,
                &self.batch_bgl,
                &self.batch_ubuf,
                &self.tex_slots,
                &self.linear_samp,
            );
        }
        queue.write_buffer(&self.batch_ubuf, 0, bytemuck::cast_slice(&batch_slots));

        if plan.instances_data.len() > self.inst_capacity {
            self.inst_capacity = plan.instances_data.len().next_power_of_two();
            self.inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("machi_inst_buf"),
                size: (self.inst_capacity * std::mem::size_of::<MeshInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !plan.instances_data.is_empty() {
            queue.write_buffer(&self.inst_buf, 0, bytemuck::cast_slice(&plan.instances_data));
        }

        queue.write_buffer(
            &self.scene_main_ubuf,
            0,
            bytemuck::bytes_of(&plan.main_globals),
        );
        queue.write_buffer(
            &self.scene_mirror_ubuf,
            0,
            bytemuck::bytes_of(&plan.mirror_globals),
        );

        let targets = self.targets.as_ref().unwrap();
        let mesh = self.stage_mesh.as_ref().unwrap();

        let scene_main_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("machi_scene_main_bg"),
            layout: &self.scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.scene_main_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_samp),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(if plan.render_reflection {
                        &targets.reflect_view
                    } else {
                        &self.dummy_reflect_view
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.linear_samp),
                },
            ],
        });

        let scene_mirror_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("machi_scene_mirror_bg"),
            layout: &self.scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.scene_mirror_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_samp),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_reflect_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.linear_samp),
                },
            ],
        });

        let scene_shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("machi_scene_shadow_bg"),
            layout: &self.scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.scene_main_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_samp),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_reflect_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.linear_samp),
                },
            ],
        });

        // 1. Directional Shadow Depth Pass
        if plan.update_shadow {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("machi_shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_bind_group(0, &scene_shadow_bg, &[]);
            rp.set_vertex_buffer(0, mesh.vbuf.slice(..));
            rp.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rp.set_pipeline(&self.shadow_pipe);
            for (i, d) in plan.toon_draws.iter().enumerate() {
                if !d.cast_shadow || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[toon_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }
            if !plan.instances_data.is_empty() {
                rp.set_pipeline(&self.shadow_inst_pipe);
                rp.set_vertex_buffer(1, self.inst_buf.slice(..));
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[identity_inst_off]);
                for ic in &plan.instanced_draws {
                    if !ic.cast_shadow || ic.inst_count == 0 || ic.slice.index_count == 0 {
                        continue;
                    }
                    rp.draw_indexed(
                        ic.slice.index_start..ic.slice.index_start + ic.slice.index_count,
                        ic.slice.base_vertex,
                        ic.inst_start..ic.inst_start + ic.inst_count,
                    );
                }
            }
        }

        // 2. Reflection Pass (Half-res mirrored camera)
        if plan.render_reflection {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("machi_reflect_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.reflect_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.reflect_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_bind_group(0, &scene_mirror_bg, &[]);
            if !plan.cutout_mode {
                rp.set_pipeline(&self.reflect_sky_pipe);
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[sky_off]);
                rp.draw(0..3, 0..1);
            }
            rp.set_vertex_buffer(0, mesh.vbuf.slice(..));
            rp.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);

            rp.set_pipeline(&self.reflect_toon_pipe);
            for (i, d) in plan.toon_draws.iter().enumerate() {
                if !d.reflect || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[toon_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            if !plan.instances_data.is_empty() {
                rp.set_pipeline(&self.reflect_toon_inst_pipe);
                rp.set_vertex_buffer(1, self.inst_buf.slice(..));
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[identity_inst_off]);
                for ic in &plan.instanced_draws {
                    if !ic.reflect || ic.inst_count == 0 || ic.slice.index_count == 0 {
                        continue;
                    }
                    rp.draw_indexed(
                        ic.slice.index_start..ic.slice.index_start + ic.slice.index_count,
                        ic.slice.base_vertex,
                        ic.inst_start..ic.inst_start + ic.inst_count,
                    );
                }
            }

            rp.set_pipeline(&self.reflect_glow_pipe);
            for (i, d) in plan.glow_draws.iter().enumerate() {
                if !d.reflect || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[glow_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.reflect_tex_opaque_pipe);
            for (i, d) in plan.textured_opaque.iter().enumerate() {
                if !d.reflect || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[tex_op_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.reflect_tex_add_pipe);
            for (i, d) in plan.textured_add.iter().enumerate() {
                if !d.reflect || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[tex_add_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }
        }

        // 3. Main HDR 3D Pass
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("machi_main_3d_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_bind_group(0, &scene_main_bg, &[]);
            if !plan.cutout_mode {
                rp.set_pipeline(&self.sky_pipe);
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[sky_off]);
                rp.draw(0..3, 0..1);
            }
            rp.set_vertex_buffer(0, mesh.vbuf.slice(..));
            rp.set_index_buffer(mesh.ibuf.slice(..), wgpu::IndexFormat::Uint32);

            rp.set_pipeline(&self.toon_pipe);
            for (i, d) in plan.toon_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[toon_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            if !plan.instances_data.is_empty() {
                rp.set_pipeline(&self.toon_inst_pipe);
                rp.set_vertex_buffer(1, self.inst_buf.slice(..));
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[identity_inst_off]);
                for ic in &plan.instanced_draws {
                    if ic.inst_count == 0 || ic.slice.index_count == 0 {
                        continue;
                    }
                    rp.draw_indexed(
                        ic.slice.index_start..ic.slice.index_start + ic.slice.index_count,
                        ic.slice.base_vertex,
                        ic.inst_start..ic.inst_start + ic.inst_count,
                    );
                }
            }

            rp.set_pipeline(&self.wet_pipe);
            for (i, d) in plan.wet_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[wet_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.glow_pipe);
            for (i, d) in plan.glow_draws.iter().enumerate() {
                if plan.reflection_window == Some(i) || d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[glow_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.tex_opaque_pipe);
            for (i, d) in plan.textured_opaque.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[tex_op_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.tex_add_pipe);
            for (i, d) in plan.textured_add.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[tex_add_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.glass_pipe);
            for (i, d) in plan.glass_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[glass_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.pool_shadow_pipe);
            for (i, d) in plan.pool_shadow_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[pool_sh_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.pool_add_pipe);
            for (i, d) in plan.pool_add_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[d.tex as usize], &[pool_add_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_pipeline(&self.cone_pipe);
            for (i, d) in plan.cone_draws.iter().enumerate() {
                if d.slice.index_count == 0 {
                    continue;
                }
                rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[cone_offs[i]]);
                rp.draw_indexed(
                    d.slice.index_start..d.slice.index_start + d.slice.index_count,
                    d.slice.base_vertex,
                    0..1,
                );
            }

            rp.set_bind_group(1, &self.batch_bgs[TextureSlot::White as usize], &[identity_inst_off]);
            if mesh.steam_count > 0 {
                rp.set_pipeline(&self.steam_pipe);
                rp.set_vertex_buffer(0, mesh.steam_buf.slice(..));
                rp.draw(0..6, 0..mesh.steam_count);
            }
            if plan.rain_visible && mesh.rain_count > 0 {
                rp.set_pipeline(&self.rain_pipe);
                rp.set_vertex_buffer(0, mesh.rain_buf.slice(..));
                rp.draw(0..6, 0..mesh.rain_count);
            }
            if plan.rain_visible && mesh.splash_count > 0 {
                rp.set_pipeline(&self.splash_pipe);
                rp.set_vertex_buffer(0, mesh.splash_buf.slice(..));
                rp.draw(0..6, 0..mesh.splash_count);
            }
            if plan.drip_visible && mesh.drip_count > 0 {
                rp.set_pipeline(&self.drip_pipe);
                rp.set_vertex_buffer(0, mesh.drip_buf.slice(..));
                rp.draw(0..6, 0..mesh.drip_count);
            }
            if plan.snow_visible && mesh.snow_count > 0 {
                rp.set_pipeline(&self.snow_pipe);
                rp.set_vertex_buffer(0, mesh.snow_buf.slice(..));
                rp.draw(0..6, 0..mesh.snow_count);
            }
        }

        // 4. Post-Processing Chain (Atmosphere -> Bloom -> Streak -> Merge -> DoF -> LensOutput)
        let mut post_slots = Vec::<PostUniformSlot>::with_capacity(32);
        let mut post_bgs = Vec::<(u32, wgpu::BindGroup)>::with_capacity(32);

        let mut push_post = |pu: PostUniformData,
                             va: &wgpu::TextureView,
                             vb: &wgpu::TextureView,
                             vc: &wgpu::TextureView| {
            let off = (post_slots.len() * POST_ALIGN) as u32;
            post_slots.push(PostUniformSlot {
                data: pu,
                _align: [0.0; 24],
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.post_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.post_ubuf,
                            offset: 0,
                            size: wgpu::BufferSize::new(
                                std::mem::size_of::<PostUniformData>() as u64,
                            ),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(va),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(vb),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(vc),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&targets.depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.linear_samp),
                    },
                ],
            });
            post_bgs.push((off, bg));
            post_bgs.len() - 1
        };

        // Pass A: Atmosphere (`hdr_view` + `depth_view` -> `lit_view`)
        let atmo_idx = push_post(
            plan.post_base,
            &targets.hdr_view,
            &self.dummy_black_view,
            &self.dummy_black_view,
        );

        // Pass B: Bloom (`Dr`: bright -> 5-mip separable Gaussian -> combine)
        let mut bloom_bright_idx = None;
        let mut bloom_blur_indices = Vec::new();
        let mut bloom_combine_idx = None;
        if plan.bloom_enabled {
            let mut pu = plan.post_base;
            pu.lens_fx[3] = 0.86; // threshold matching Dr(..., 0.86)
            pu.texel_aspect[0] = 4.0 / targets.width as f32;
            pu.texel_aspect[1] = 4.0 / targets.height as f32;
            bloom_bright_idx = Some(push_post(
                pu,
                &targets.lit_view,
                &self.dummy_black_view,
                &self.dummy_black_view,
            ));

            for lv in 0..BLOOM_MIPS {
                let (mw, mh, _, _) = targets.bloom_h[lv];
                let step_mul = 1.0 + lv as f32 * 0.5;
                let mut px = plan.post_base;
                px.blur_dir = [step_mul, 0.0, 1.0 / mw as f32, 1.0 / mh as f32];
                let src_h = if lv == 0 {
                    &targets.bloom_v[0].3
                } else {
                    &targets.bloom_v[lv - 1].3
                };
                // Downsample/copy via X blur then Y blur
                let ix = push_post(px, src_h, &self.dummy_black_view, &self.dummy_black_view);
                let mut py = plan.post_base;
                py.blur_dir = [0.0, step_mul, 1.0 / mw as f32, 1.0 / mh as f32];
                let iy = push_post(
                    py,
                    &targets.bloom_h[lv].3,
                    &self.dummy_black_view,
                    &self.dummy_black_view,
                );
                bloom_blur_indices.push((lv, ix, iy));
            }
            bloom_combine_idx = Some(push_post(
                plan.post_base,
                &targets.bloom_v[0].3,
                &targets.bloom_v[1].3,
                &targets.bloom_v[3].3,
            ));
        }

        // Pass C: Streak (`vr`: 1/4 res bright + horizontal [1, 4, 14] blur)
        let mut streak_bright_idx = None;
        let mut streak_blur_indices = Vec::new();
        if plan.streak_enabled {
            let mut pu = plan.post_base;
            pu.lens_fx[3] = 1.1; // uThreshold = 1.1
            pu.texel_aspect[0] = 1.0 / targets.width as f32;
            pu.texel_aspect[1] = 1.0 / targets.height as f32;
            streak_bright_idx = Some(push_post(
                pu,
                &targets.lit_view,
                if plan.bloom_enabled {
                    &targets.bloom_comb_view
                } else {
                    &self.dummy_black_view
                },
                &self.dummy_black_view,
            ));
            for (si, &step_px) in [1.0f32, 4.0, 14.0].iter().enumerate() {
                let mut ps = plan.post_base;
                ps.blur_dir = [step_px / targets.streak_w as f32, 0.0, 0.0, 0.0];
                let src = if si % 2 == 0 {
                    &targets.streak_a_view
                } else {
                    &targets.streak_b_view
                };
                streak_blur_indices.push((si, push_post(ps, src, &self.dummy_black_view, &self.dummy_black_view)));
            }
        }

        // Merge Bloom + Streak into `glow_merged_view`
        let bloom_final_view = if plan.bloom_enabled {
            &targets.bloom_comb_view
        } else {
            &self.dummy_black_view
        };
        let streak_final_view = if plan.streak_enabled {
            &targets.streak_b_view
        } else {
            &self.dummy_black_view
        };
        let merge_idx = push_post(
            plan.post_base,
            bloom_final_view,
            streak_final_view,
            &self.dummy_black_view,
        );

        // Pass D: DoF Bokeh (`Mr`, `Nr`, `Pr`, `Fr`)
        let mut dof_pref_idx = None;
        let mut dof_down_indices = Vec::new();
        let mut dof_gather_idx = None;
        let mut dof_tent_idx = None;
        if plan.dof_active {
            dof_pref_idx = Some(push_post(
                plan.post_base,
                &targets.lit_view,
                bloom_final_view,
                streak_final_view,
            ));
            let lv_max = plan.bokeh_level.min(DOF_LEVELS - 1);
            for lv in 1..=lv_max {
                let (pw, ph, _, _) = targets.dof_chain[lv - 1];
                let mut pd = plan.post_base;
                pd.blur_dir = [1.0 / pw as f32, 1.0 / ph as f32, 0.0, 0.0];
                dof_down_indices.push((
                    lv,
                    push_post(pd, &targets.dof_chain[lv - 1].3, &self.dummy_black_view, &self.dummy_black_view),
                ));
            }
            let (gw, gh, _, _) = targets.dof_chain[lv_max];
            let mut pg = plan.post_base;
            pg.blur_dir = [1.0 / gw as f32, 1.0 / gh as f32, 0.0, 0.0];
            dof_gather_idx = Some(push_post(
                pg,
                &targets.dof_chain[lv_max].3,
                &self.dummy_black_view,
                &self.dummy_black_view,
            ));
            dof_tent_idx = Some(push_post(
                pg,
                &targets.dof_work_a[lv_max].3,
                &self.dummy_black_view,
                &self.dummy_black_view,
            ));
        }

        let bokeh_view = if plan.dof_active {
            &targets.dof_work_b[plan.bokeh_level.min(DOF_LEVELS - 1)].3
        } else {
            &targets.lit_view
        };
        let lens_idx = push_post(
            plan.post_base,
            &targets.lit_view,
            &targets.glow_merged_view,
            bokeh_view,
        );

        if post_slots.len() > self.post_capacity {
            self.post_capacity = post_slots.len().next_power_of_two();
            self.post_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("machi_post_ubuf"),
                size: (self.post_capacity * POST_ALIGN) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // Rebind newly created post_ubuf is only needed on growth; execute recursive rebuild if grown
            return;
        }
        queue.write_buffer(&self.post_ubuf, 0, bytemuck::cast_slice(&post_slots));

        let run_full = |enc: &mut wgpu::CommandEncoder,
                        pipe: &wgpu::RenderPipeline,
                        dst: &wgpu::TextureView,
                        load: wgpu::LoadOp<wgpu::Color>,
                        bg_idx: usize,
                        label: &str| {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rp.set_pipeline(pipe);
            rp.set_bind_group(0, &post_bgs[bg_idx].1, &[post_bgs[bg_idx].0]);
            rp.draw(0..3, 0..1);
        };

        run_full(
            encoder,
            &self.atmo_pipe,
            &targets.lit_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            atmo_idx,
            "machi_atmo",
        );

        if let Some(bi) = bloom_bright_idx {
            run_full(
                encoder,
                &self.bloom_bright_pipe,
                &targets.bloom_v[0].3,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                bi,
                "machi_bloom_bright",
            );
            for (lv, ix, iy) in bloom_blur_indices {
                run_full(
                    encoder,
                    &self.bloom_blur_pipe,
                    &targets.bloom_h[lv].3,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    ix,
                    "machi_bloom_x",
                );
                run_full(
                    encoder,
                    &self.bloom_blur_pipe,
                    &targets.bloom_v[lv].3,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    iy,
                    "machi_bloom_y",
                );
            }
            if let Some(ci) = bloom_combine_idx {
                run_full(
                    encoder,
                    &self.bloom_combine_pipe,
                    &targets.bloom_comb_view,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    ci,
                    "machi_bloom_combine",
                );
            }
        }

        if let Some(si) = streak_bright_idx {
            run_full(
                encoder,
                &self.streak_bright_pipe,
                &targets.streak_a_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                si,
                "machi_streak_bright",
            );
            for (step_idx, bi) in streak_blur_indices {
                let dst = if step_idx % 2 == 0 {
                    &targets.streak_b_view
                } else {
                    &targets.streak_a_view
                };
                run_full(
                    encoder,
                    &self.streak_blur_pipe,
                    dst,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    bi,
                    "machi_streak_blur",
                );
            }
        }

        run_full(
            encoder,
            &self.glow_merge_pipe,
            &targets.glow_merged_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            merge_idx,
            "machi_glow_merge",
        );

        if let (Some(pi), Some(gi), Some(ti)) = (dof_pref_idx, dof_gather_idx, dof_tent_idx) {
            let lv_max = plan.bokeh_level.min(DOF_LEVELS - 1);
            run_full(
                encoder,
                &self.dof_prefilter_pipe,
                &targets.dof_chain[0].3,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                pi,
                "machi_dof_pref",
            );
            for (lv, di) in dof_down_indices {
                run_full(
                    encoder,
                    &self.dof_down_pipe,
                    &targets.dof_chain[lv].3,
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    di,
                    "machi_dof_down",
                );
            }
            run_full(
                encoder,
                &self.dof_gather_pipe,
                &targets.dof_work_a[lv_max].3,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                gi,
                "machi_dof_gather",
            );
            run_full(
                encoder,
                &self.dof_tent_pipe,
                &targets.dof_work_b[lv_max].3,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                ti,
                "machi_dof_tent",
            );
        }

        if plan.cutout_mode {
            run_full(
                encoder,
                &self.lens_pipe_cutout,
                swap_view,
                wgpu::LoadOp::Load,
                lens_idx,
                "machi_lens_cutout",
            );
        } else {
            run_full(
                encoder,
                &self.lens_pipe_opaque,
                swap_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                lens_idx,
                "machi_lens_opaque",
            );
        }
    }
}

pub fn textured_face_mode(kind: TexturedKind) -> f32 {
    match kind {
        TexturedKind::SignAtlas | TexturedKind::KowloonSign(_) => 0.0,
        TexturedKind::SignAtlasAdditive => 1.0,
        TexturedKind::StationPylon => 2.0,
        TexturedKind::StationVacancy => 3.0,
        TexturedKind::LyricScreen => 4.0,
        TexturedKind::LedTicker => 5.0,
        TexturedKind::HologramPanel => 6.0,
        TexturedKind::HologramBeam => 7.0,
        TexturedKind::NoboriFlag(_) => 8.0,
    }
}
