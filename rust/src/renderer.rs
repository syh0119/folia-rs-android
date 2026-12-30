use crate::translation_overlay::TranslationLayer;
use std::time::Instant;

#[cfg(target_os = "android")]
use ndk::native_window::NativeWindow;
#[cfg(target_os = "android")]
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HasDisplayHandle, HasWindowHandle,
    RawDisplayHandle, RawWindowHandle, WindowHandle,
};

use crate::backgrounds_upstream::{BgMode, UpstreamBackgroundsEngine};
use crate::cadenza_upstream::CadenzaCache;
use crate::cappella_upstream::UpstreamCappellaEngine;
use crate::claddagh_upstream::CladdaghCache;
use crate::fonts::GlyphAtlas;
use crate::classic::build_classic_frame;
use crate::lumiere_upstream::UpstreamLumiereEngine;
use crate::lyrics::{build_song_from_lrc, LyricSong};
use crate::lumiere_upstream::core::Theme;
use crate::nebbia_upstream::{NebbiaInputs, NebbiaState, UpstreamNebbiaEngine};
use crate::hanabi_upstream::UpstreamHanabiEngine;
use crate::machi_upstream::UpstreamMachiEngine;
use crate::metaphor_upstream::UpstreamMetaphorEngine;
use crate::monet_portrait::MonetPortraitStage;
use crate::monet_upstream::MonetCache;
use crate::partita_upstream::PartitaCache;
use crate::quad::{QuadInstance, QuadStage};
use crate::shaders::{BLOOM_COMBINE_WGSL, BLOOM_DOWN_WGSL, BLOOM_UP_WGSL};
use crate::sonnet_upstream::UpstreamSonnetEngine;
use crate::still_upstream::StillCache;
use crate::tempera_upstream::UpstreamTemperaEngine;
use crate::tilt_upstream::TiltCache;

const BLOOM_LEVELS: usize = 4;

pub use crate::modes::{MotionOptions, VisualMode};

#[cfg(all(test, not(target_os = "android")))]
#[path = "renderer_test.rs"]
mod tests;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomDownUniforms {
    texel_size: [f32; 4],
    flags: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomUpUniforms {
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CombineUniforms {
    tint_strength: [f32; 4],
}

#[cfg(target_os = "android")]
struct WindowTargetWrapper(AndroidNdkWindowHandle);

#[cfg(target_os = "android")]
impl HasWindowHandle for WindowTargetWrapper {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        unsafe { Ok(WindowHandle::borrow_raw(RawWindowHandle::AndroidNdk(self.0))) }
    }
}

#[cfg(target_os = "android")]
impl HasDisplayHandle for WindowTargetWrapper {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, raw_window_handle::HandleError> {
        unsafe {
            Ok(DisplayHandle::borrow_raw(RawDisplayHandle::Android(
                AndroidDisplayHandle::new(),
            )))
        }
    }
}

struct OffscreenTargets {
    width: u32,
    height: u32,
    _hdr_tex: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    _bloom_down_tex: Vec<wgpu::Texture>,
    bloom_down_views: Vec<wgpu::TextureView>,
    _bloom_up_tex: Vec<wgpu::Texture>,
    bloom_up_views: Vec<wgpu::TextureView>,
    bloom_sizes: Vec<(u32, u32)>,
}

impl OffscreenTargets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let mk_tex = |w: u32, h: u32, label: &str| {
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
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };

        let (_hdr_tex, hdr_view) = mk_tex(width, height, "hdr_scene");

        let mut _bloom_down_tex = Vec::with_capacity(BLOOM_LEVELS);
        let mut bloom_down_views = Vec::with_capacity(BLOOM_LEVELS);
        let mut _bloom_up_tex = Vec::with_capacity(BLOOM_LEVELS);
        let mut bloom_up_views = Vec::with_capacity(BLOOM_LEVELS);
        let mut bloom_sizes = Vec::with_capacity(BLOOM_LEVELS);

        let mut bw = (width / 2).max(2);
        let mut bh = (height / 2).max(2);
        for lv in 0..BLOOM_LEVELS {
            let (dt, dv) = mk_tex(bw, bh, &format!("bloom_down_{lv}"));
            let (ut, uv) = mk_tex(bw, bh, &format!("bloom_up_{lv}"));
            _bloom_down_tex.push(dt);
            bloom_down_views.push(dv);
            _bloom_up_tex.push(ut);
            bloom_up_views.push(uv);
            bloom_sizes.push((bw, bh));
            bw = (bw / 2).max(2);
            bh = (bh / 2).max(2);
        }

        Self {
            width,
            height,
            _hdr_tex,
            hdr_view,
            _bloom_down_tex,
            bloom_down_views,
            _bloom_up_tex,
            bloom_up_views,
            bloom_sizes,
        }
    }
}

struct GpuState {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    linear_sampler: wgpu::Sampler,

    quads: QuadStage,
    monet_portrait: MonetPortraitStage,
    translation: Option<TranslationLayer>,

    bloom_down_pipe: wgpu::RenderPipeline,
    bloom_down_bgl: wgpu::BindGroupLayout,
    bloom_down_bufs: Vec<wgpu::Buffer>,

    bloom_up_pipe: wgpu::RenderPipeline,
    bloom_up_bgl: wgpu::BindGroupLayout,
    bloom_up_bufs: Vec<wgpu::Buffer>,

    combine_swap_pipe: wgpu::RenderPipeline,
    combine_bgl: wgpu::BindGroupLayout,
    combine_buf: wgpu::Buffer,

    swap_format: wgpu::TextureFormat,
}

impl GpuState {
    fn init(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'static>,
        swap_format: wgpu::TextureFormat,
    ) -> Self {
        log::info!("Requesting Vulkan adapter compatible with Android surface...");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(surface),
            force_fallback_adapter: false,
        }))
        .expect("Failed to request Vulkan adapter");

        let info = adapter.get_info();
        log::info!("Vulkan Adapter: {} ({:?})", info.name, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("folia_vk_device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("Failed to create Vulkan device");
        log::info!("Vulkan device created! Compiling WGSL pipelines...");

        let hdr_format = wgpu::TextureFormat::Rgba16Float;

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear_clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let quads = QuadStage::new(&device, &linear_sampler, hdr_format, swap_format);
        let monet_portrait = MonetPortraitStage::new(&device, &queue, swap_format);

        let bloom_down_bgl = create_tex1_bgl(&device, "bloom_down_bgl");
        let bloom_down_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bloom_down_bgl],
            push_constant_ranges: &[],
        });
        let bloom_down_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_down"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_DOWN_WGSL.into()),
        });
        let bloom_down_pipe = create_fullscreen_pipe(
            &device,
            &bloom_down_pl,
            &bloom_down_mod,
            hdr_format,
            None,
            "bloom_down_pipe",
        );
        let bloom_down_bufs = (0..BLOOM_LEVELS)
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("bloom_down_buf"),
                    size: std::mem::size_of::<BloomDownUniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();

        let bloom_up_bgl = create_tex2_bgl(&device, "bloom_up_bgl");
        let bloom_up_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&bloom_up_bgl],
            push_constant_ranges: &[],
        });
        let bloom_up_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_up"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_UP_WGSL.into()),
        });
        let bloom_up_pipe = create_fullscreen_pipe(
            &device,
            &bloom_up_pl,
            &bloom_up_mod,
            hdr_format,
            None,
            "bloom_up_pipe",
        );
        let bloom_up_bufs = (0..BLOOM_LEVELS)
            .map(|_| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("bloom_up_buf"),
                    size: std::mem::size_of::<BloomUpUniforms>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();

        let combine_bgl = create_tex2_bgl(&device, "combine_bgl");
        let combine_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&combine_bgl],
            push_constant_ranges: &[],
        });
        let combine_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_combine"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_COMBINE_WGSL.into()),
        });
        let combine_swap_pipe = create_fullscreen_pipe(
            &device,
            &combine_pl,
            &combine_mod,
            swap_format,
            None,
            "combine_swap_pipe",
        );
        let combine_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("combine_buf"),
            size: std::mem::size_of::<CombineUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        log::info!("All WGSL Vulkan pipelines compiled cleanly!");

        Self {
            adapter,
            device,
            queue,
            linear_sampler,
            quads,
            monet_portrait,
            translation: None,
            bloom_down_pipe,
            bloom_down_bgl,
            bloom_down_bufs,
            bloom_up_pipe,
            bloom_up_bgl,
            bloom_up_bufs,
            combine_swap_pipe,
            combine_bgl,
            combine_buf,
            swap_format,
        }
    }

    fn rebuild_swap_pipelines(&mut self, swap_format: wgpu::TextureFormat) {
        if self.swap_format == swap_format {
            return;
        }
        self.swap_format = swap_format;
        self.quads.rebuild_swap_pipeline(&self.device, swap_format);
        self.monet_portrait.rebuild_swap_pipeline(&self.device, swap_format);
        let combine_pl = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&self.combine_bgl],
            push_constant_ranges: &[],
        });
        let combine_mod = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_combine_rebuild"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_COMBINE_WGSL.into()),
        });
        self.combine_swap_pipe = create_fullscreen_pipe(
            &self.device,
            &combine_pl,
            &combine_mod,
            swap_format,
            None,
            "combine_swap_pipe",
        );
    }
}

type Cover = (std::sync::Arc<Vec<u8>>, u32, u32);

/// Draw onto the same swapchain image as the subsequent transparent foreground.
#[allow(clippy::too_many_arguments)]
fn render_shared_swap_background(
    gpu: &GpuState, background: &mut Option<UpstreamBackgroundsEngine>, pending: &mut Option<Cover>,
    encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, width: u32, height: u32,
    mode: BgMode, dt: f32, audio: &folia_core::AudioFrame, paused: bool, options: MotionOptions,
) -> bool {
    if mode == BgMode::Off { return false; }
    let bg = background.get_or_insert_with(|| UpstreamBackgroundsEngine::new(&gpu.device, &gpu.queue, gpu.swap_format));
    if let Some((rgba, w, h)) = pending.take() {
        bg.set_cover_art(&gpu.device, &gpu.queue, &rgba, w, h);
    }
    bg.render(&gpu.queue, encoder, target, width, height, mode, dt, audio, paused, options.daylight);
    true
}

pub struct FoliaRenderer {
    instance: wgpu::Instance,
    gpu: Option<GpuState>,
    surface: Option<wgpu::Surface<'static>>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    #[cfg(target_os = "android")]
    _window_keep: Option<NativeWindow>,
    targets: Option<OffscreenTargets>,

    atlas: GlyphAtlas,
    song: Option<LyricSong>,
    diorama_instrumental: Option<LyricSong>,
    tune_instrumental: Option<LyricSong>,
    nebbia_inputs: NebbiaInputs,
    quads_scratch: Vec<QuadInstance>,
    upstream_lumiere: Option<UpstreamLumiereEngine>,
    upstream_nebbia: Option<UpstreamNebbiaEngine>,
    upstream_sonnet: Option<UpstreamSonnetEngine>,
    upstream_tempera: Option<UpstreamTemperaEngine>,
    upstream_hanabi: Option<UpstreamHanabiEngine>,
    upstream_machi: Option<UpstreamMachiEngine>,
    upstream_metaphor: Option<UpstreamMetaphorEngine>,
    upstream_cappella: Option<UpstreamCappellaEngine>,
    still_cache: StillCache,
    stage: crate::stage::Stage,
    partita_cache: PartitaCache,
    tilt_cache: TiltCache,
    cadenza_cache: CadenzaCache,
    claddagh_cache: CladdaghCache,
    monet_cache: MonetCache,
    upstream_bg: Option<UpstreamBackgroundsEngine>,
    upstream_bg_hdr: Option<UpstreamBackgroundsEngine>,
    cached_cover: Option<Cover>,
    pending_cover: Option<Cover>,
    pending_cover_hdr: Option<Cover>,
    pending_cover_monet: Option<Cover>,
    pending_cover_cappella: Option<Cover>,

    pub options: MotionOptions,
    pub mode: VisualMode,
    pub bg_mode: BgMode,
    // The clock and host intent survive modes that cannot draw an instrumental.
    // Only the effective pause state is exposed to the render loop.
    host_playing: bool,
    pub(super) paused: bool,
    clock: crate::stability::PlaybackClock,
    audio_env: crate::stability::AudioEnvelope,
    analyser: crate::analyser::Analyser,
    last_pcm: Option<Instant>,
    last_tick: Instant,
    fps_accum: f32,
    fps_frames: u32,
    pub stats_fps: f32,
    pub stats_frame_ms: f32,
}

impl FoliaRenderer {
    pub fn new(analyser: crate::analyser::Analyser) -> Self {
        log::info!("Creating wgpu Vulkan instance...");
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let atlas = GlyphAtlas::new();
        log::info!("FoliaRenderer ready (waiting for ANativeWindow)");

        Self {
            instance,
            gpu: None,
            surface: None,
            surface_cfg: None,
            #[cfg(target_os = "android")]
            _window_keep: None,
            targets: None,
            atlas,
            song: None,
            diorama_instrumental: None,
            tune_instrumental: None,
            stage: Default::default(),
            nebbia_inputs: NebbiaInputs::default(),
            quads_scratch: Vec::with_capacity(2048),
            upstream_lumiere: None,
            upstream_nebbia: None,
            upstream_sonnet: None,
            upstream_tempera: None,
            upstream_hanabi: None,
            upstream_machi: None,
            upstream_metaphor: None,
            upstream_cappella: None,
            still_cache: StillCache::default(),
            partita_cache: PartitaCache::default(),
            tilt_cache: TiltCache::default(),
            cadenza_cache: CadenzaCache::default(),
            claddagh_cache: CladdaghCache::default(),
            monet_cache: MonetCache::default(),
            upstream_bg: None,
            upstream_bg_hdr: None,
            cached_cover: None,
            pending_cover: None,
            pending_cover_hdr: None,
            pending_cover_monet: None,
            pending_cover_cappella: None,
            options: MotionOptions::default(),
            mode: VisualMode::Lumiere,
            bg_mode: BgMode::Latent,
            host_playing: false,
            paused: true,
            clock: crate::stability::PlaybackClock::new(0.0),
            audio_env: crate::stability::AudioEnvelope::default(),
            analyser,
            last_pcm: None,
            last_tick: Instant::now(),
            fps_accum: 0.0,
            fps_frames: 0,
            stats_fps: 0.0,
            stats_frame_ms: 0.0,
        }
    }

    pub fn set_cover_art(&mut self, rgba: Vec<u8>, width: u32, height: u32) {
        if width == 0
            || height == 0
            || width.max(height) > 4096
            || rgba.len() != width as usize * height as usize * 4
        {
            return;
        }
        let rgba = std::sync::Arc::new(rgba);
        let cover = (rgba, width, height);
        // The portrait and Cappella consume their own clear events on the next draw.
        self.pending_cover_monet = Some(cover.clone());
        self.pending_cover_cappella = Some(cover.clone());
        if crate::modes::is_host_cover_placeholder(&cover.0, width, height) {
            self.cached_cover = None;
            self.pending_cover = None;
            self.pending_cover_hdr = None;
            for bg in [&mut self.upstream_bg, &mut self.upstream_bg_hdr].into_iter().flatten() {
                bg.clear_cover();
            }
            return;
        }
        self.cached_cover = Some(cover.clone());
        self.pending_cover_hdr = Some(cover.clone());
        self.pending_cover = Some(cover);
    }

    pub fn set_mode(&mut self, mode: VisualMode) {
        if self.mode == mode {
            return;
        }
        if self.mode.uses_migrated_fonts() != mode.uses_migrated_fonts() {
            self.atlas.switch_style_family(mode.uses_migrated_fonts());
            // UV and geometry retained by inactive CPU styles belong to their old atlas.
            self.still_cache = Default::default();
            self.partita_cache = Default::default();
            self.tilt_cache = Default::default();
            self.cadenza_cache = Default::default();
            self.claddagh_cache = Default::default();
            self.monet_cache = Default::default();
        }
        let was_idle = self.song_duration() <= 0.;
        self.mode = mode;
        self.paused = !self.host_playing || self.song_duration() <= 0.;
        if was_idle {
            self.last_tick = Instant::now();
        }
        self.stage.reset_for_mode_change();
        if mode != VisualMode::Lumiere {
            self.upstream_lumiere = None;
        }
        if mode != VisualMode::Nebbia {
            self.upstream_nebbia = None;
        }
        if mode != VisualMode::Sonnet {
            self.upstream_sonnet = None;
        }
        if mode != VisualMode::Tempera {
            self.upstream_tempera = None;
        }
        if mode != VisualMode::Hanabi {
            self.upstream_hanabi = None;
        }
        if mode != VisualMode::Machi {
            self.upstream_machi = None;
        }
        if mode != VisualMode::Metaphor {
            self.upstream_metaphor = None;
        }
        if mode != VisualMode::Cappella {
            self.upstream_cappella = None;
        }
        match mode {
            VisualMode::Lumiere | VisualMode::Nebbia
            | VisualMode::Still
            | VisualMode::Partita
            | VisualMode::Tilt
            | VisualMode::Cadenza
            | VisualMode::Claddagh
            | VisualMode::Monet
            | VisualMode::Tempera
            | VisualMode::Hanabi
            | VisualMode::Machi
            | VisualMode::Metaphor
            | VisualMode::Pendolo
            | VisualMode::Miro
            | VisualMode::Diorama
            | VisualMode::Tune
            | VisualMode::Fume
            | VisualMode::Cappella => {
                self.upstream_bg_hdr = None;
                if self.upstream_bg.is_none() {
                    self.pending_cover = self.cached_cover.clone();
                }
                if mode == VisualMode::Monet && self.pending_cover_monet.is_none() {
                    self.pending_cover_monet = self.cached_cover.clone();
                }
                if mode == VisualMode::Cappella && self.pending_cover_cappella.is_none() {
                    self.pending_cover_cappella = self.cached_cover.clone();
                }
            }
            VisualMode::Sonnet | VisualMode::Classic => {
                self.upstream_bg = None;
                if self.upstream_bg_hdr.is_none() {
                    self.pending_cover_hdr = self.cached_cover.clone();
                }
            }
        }
    }

    // Apply Folia's per-style policy without overwriting the host preference.
    fn effective_bg_mode(&self) -> BgMode {
        match self.mode {
            VisualMode::Still | VisualMode::Machi | VisualMode::Metaphor | VisualMode::Tune => BgMode::Off,
            VisualMode::Nebbia if !self.nebbia_inputs.backdrop => BgMode::Off,
            VisualMode::Miro if self.song.as_ref().is_none_or(|song| !song.miro_transparent) => BgMode::Off,
            _ => self.bg_mode,
        }
    }

    pub fn set_bg_mode(&mut self, bg: BgMode) {
        if self.bg_mode == bg {
            return;
        }
        self.bg_mode = bg;
        if bg == BgMode::Off {
            self.upstream_bg = None;
            self.upstream_bg_hdr = None;
        } else {
            if self.upstream_bg.is_none() {
                self.pending_cover = self.cached_cover.clone();
            }
            if self.upstream_bg_hdr.is_none() {
                self.pending_cover_hdr = self.cached_cover.clone();
            }
        }
    }

    #[cfg(target_os = "android")]
    pub fn set_surface(&mut self, window: NativeWindow, width: u32, height: u32) {
        self.destroy_surface();
        log::info!("Creating Vulkan surface {}x{}...", width, height);
        let ptr = std::ptr::NonNull::new(window.ptr().as_ptr() as *mut std::ffi::c_void)
            .expect("ANativeWindow null");
        let handle = AndroidNdkWindowHandle::new(ptr);
        let wrapper = WindowTargetWrapper(handle);
        let surface = unsafe {
            self.instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::from_window(&wrapper).unwrap())
        }
        .expect("create_surface_unsafe failed");

        if self.gpu.is_none() {
            let gpu = GpuState::init(&self.instance, &surface, wgpu::TextureFormat::Rgba8Unorm);
            self.gpu = Some(gpu);
        }

        let gpu = self.gpu.as_mut().unwrap();
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm))
            .unwrap_or(caps.formats[0]);

        gpu.rebuild_swap_pipelines(format);

        // Let the Android compositor pace frames instead of rendering discarded mailbox frames.
        let present_mode = wgpu::PresentMode::Fifo;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Inherit) {
            wgpu::CompositeAlphaMode::Inherit
        } else {
            caps.alpha_modes[0]
        };
        log::info!(
            "Swapchain format={:?} present_mode={:?} alpha={:?}",
            format,
            present_mode,
            alpha_mode
        );

        let w = width.max(64);
        let h = height.max(64);
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&gpu.device, &cfg);
        self.targets = Some(OffscreenTargets::new(&gpu.device, w, h));
        self.surface_cfg = Some(cfg);
        self.surface = Some(surface);
        self._window_keep = Some(window);
        self.last_tick = Instant::now();
        self.atlas.dirty = true;
        self.atlas.dirty_min_y = 0;
        self.atlas.dirty_max_y = crate::fonts::ATLAS_SIZE;
    }

    /// Android may give the same SurfaceHolder a new underlying native window.
    #[cfg(target_os = "android")]
    pub fn change_surface(&mut self, window: Option<NativeWindow>, width: u32, height: u32) {
        if let Some(new) = window {
            if self._window_keep.as_ref().map(|w| w.ptr()) != Some(new.ptr()) {
                self.set_surface(new, width, height);
                return;
            }
        }
        self.resize(width, height);
    }

    fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(64);
        let h = height.max(64);
        if let (Some(gpu), Some(surface), Some(cfg)) =
            (self.gpu.as_ref(), self.surface.as_ref(), self.surface_cfg.as_mut())
        {
            if cfg.width == w && cfg.height == h {
                return;
            }
            cfg.width = w;
            cfg.height = h;
            surface.configure(&gpu.device, cfg);
            self.targets = Some(OffscreenTargets::new(&gpu.device, w, h));
        }
    }

    #[cfg(target_os = "android")]
    pub fn destroy_surface(&mut self) {
        self.targets = None;
        self.surface_cfg = None;
        self.surface = None;
        self._window_keep = None;
        self.upstream_lumiere = None;
        self.upstream_nebbia = None;
        self.upstream_sonnet = None;
        self.upstream_tempera = None;
        self.upstream_hanabi = None;
        self.upstream_machi = None;
        self.upstream_metaphor = None;
        self.upstream_cappella = None;
        self.upstream_bg = None;
        self.upstream_bg_hdr = None;
        self.pending_cover = self.cached_cover.clone();
        self.pending_cover_hdr = self.cached_cover.clone();
        // Preserve any queued clear across surface loss: the portrait GPU state survives.
        if self.cached_cover.is_some() {
            self.pending_cover_monet = self.cached_cover.clone();
            self.pending_cover_cappella = self.cached_cover.clone();
        }
    }

    pub fn song_duration(&self) -> f32 {
        self.song.as_ref().or(match self.mode {
            VisualMode::Diorama => self.diorama_instrumental.as_ref(),
            VisualMode::Tune => self.tune_instrumental.as_ref(),
            _ => None,
        }).map_or(0., |song| song.duration)
    }

    fn track_duration(&self) -> f32 {
        // Both instrumental layouts come from the same validated payload.
        self.song.as_ref().or(self.diorama_instrumental.as_ref()).map_or(0., |song| song.duration)
    }

    pub fn song_time(&self) -> f32 {
        if self.song_duration() > 0. { self.clock.song_time } else { 0. }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.host_playing = !paused;
        self.paused = paused || self.song_duration() <= 0.;
    }

    pub fn set_lyrics(&mut self, lyrics: &str, title: &str, artist: &str, position_sec: f32, duration_ms: u64, is_playing: bool) {
        // Never reuse another track or simulate playback when parsing fails.
        self.song = build_song_from_lrc(lyrics, duration_ms);
        self.diorama_instrumental = if self.song.is_none() {
            crate::diorama_upstream::instrumental(lyrics, duration_ms)
        } else { None };
        self.tune_instrumental = self.diorama_instrumental.as_ref().map(crate::tune_upstream::instrumental);
        if let Some(song) = &mut self.song { song.fill_track_labels(title, artist); }
        self.nebbia_inputs = NebbiaInputs::from_payload(lyrics);
        self.stage.tune.settings = crate::tune_upstream::Settings::parse(lyrics);
        self.analyser.reset();
        self.audio_env.reset();
        self.last_pcm = None;
        self.last_tick = Instant::now();
        self.clock.hard_set(position_sec.clamp(0., self.track_duration()));
        self.set_paused(!is_playing);
    }

    pub fn sync_playback(&mut self, position_sec: f32, is_playing: bool) {
        let duration = self.track_duration();
        if duration <= 0. { return; }
        self.set_paused(!is_playing);
        if self.song_duration() <= 0. {
            // No frames run here, so a small correction could never converge.
            self.clock.hard_set(position_sec.clamp(0., duration));
        } else if self.clock.sync(position_sec, duration, is_playing) {
            self.last_tick = Instant::now();
        }
    }

    fn finish_frame_stats(&mut self, frame_start: Instant, elapsed: f32) {
        let render_ms = frame_start.elapsed().as_secs_f32() * 1000.0;
        self.stats_frame_ms = if self.stats_frame_ms <= 0.01 {
            render_ms
        } else {
            self.stats_frame_ms * 0.85 + render_ms * 0.15
        };
        self.fps_accum += elapsed;
        self.fps_frames += 1;
        if self.fps_accum >= 0.4 {
            self.stats_fps = self.fps_frames as f32 / self.fps_accum;
            self.fps_accum = 0.0;
            self.fps_frames = 0;
        }
    }

    /// True only when a swapchain frame was submitted and handed to the compositor.
    pub fn render_frame(&mut self) -> bool {
        let frame_start = Instant::now();
        let elapsed = frame_start.duration_since(self.last_tick).as_secs_f32();
        let dt = elapsed.min(0.05);
        self.last_tick = frame_start;

        let Some(song) = self.song.as_ref().or(match self.mode {
            VisualMode::Diorama => self.diorama_instrumental.as_ref(),
            VisualMode::Tune => self.tune_instrumental.as_ref(),
            _ => None,
        }) else { return false };
        let t = self.clock.advance(dt, song.duration, self.paused);
        let bg_mode = self.effective_bg_mode();

        let (Some(gpu), Some(surface), Some(targets)) =
            (self.gpu.as_mut(), self.surface.as_ref(), self.targets.as_ref())
        else {
            return false;
        };

        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                if let Some(cfg) = self.surface_cfg.as_ref() {
                    surface.configure(&gpu.device, cfg);
                }
                return false;
            }
            Err(_) => return false,
        };

        let swap_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let w = targets.width as f32;
        let h = targets.height as f32;
        if self.analyser.pending() {
            self.last_pcm = Some(frame_start);
        }
        let fresh = self.last_pcm.is_some_and(|at| at.elapsed().as_millis() < 250);
        let raw_audio = self.analyser.frame(
            !self.paused && fresh, crate::lumiere_upstream::audio::wall_ms(),
        );
        let audio = self.audio_env.step(raw_audio, dt, self.paused);
        let power = self.audio_env.power;

        match self.mode {
            VisualMode::Sonnet => {
                if self.upstream_sonnet.is_none() {
                    self.upstream_sonnet = Some(UpstreamSonnetEngine::new(&gpu.device, gpu.swap_format));
                }
                let son = self.upstream_sonnet.as_mut().unwrap();
                let post = son.prepare_frame(
                    targets.width,
                    targets.height,
                    song,
                    &mut self.atlas,
                    t,
                    dt,
                    power,
                    self.options,
                );
                gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);

                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_sonnet_enc"),
                });

                if bg_mode != BgMode::Off {
                    if self.upstream_bg_hdr.is_none() {
                        self.upstream_bg_hdr = Some(UpstreamBackgroundsEngine::new(
                            &gpu.device,
                            &gpu.queue,
                            wgpu::TextureFormat::Rgba16Float,
                        ));
                    }
                    if let (Some(bg_hdr), Some((rgba, cw, ch))) =
                        (self.upstream_bg_hdr.as_mut(), self.pending_cover_hdr.take())
                    {
                        bg_hdr.set_cover_art(&gpu.device, &gpu.queue, &rgba, cw, ch);
                    }
                    if let Some(bg_hdr) = self.upstream_bg_hdr.as_mut() {
                        bg_hdr.render(
                            &gpu.queue,
                            &mut encoder,
                            &targets.hdr_view,
                            targets.width,
                            targets.height,
                            bg_mode,
                            dt,
                            &audio,
                            self.paused,
                            self.options.daylight,
                        );
                    }
                } else {
                    let bg = Theme::for_options(self.options).background;
                    let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("sonnet-theme-bg"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.hdr_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: f64::from(bg.r) / 255.0,
                                    g: f64::from(bg.g) / 255.0,
                                    b: f64::from(bg.b) / 255.0,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                }

                let atlas_view = gpu.quads.atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
                son.render_gpu(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &targets.hdr_view,
                    &swap_view,
                    &atlas_view,
                    targets.width,
                    targets.height,
                    post,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Nebbia => {
                if self.upstream_nebbia.is_none() {
                    self.upstream_nebbia = Some(UpstreamNebbiaEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                    ));
                }
                let neb = self.upstream_nebbia.as_mut().unwrap();
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_nebbia_enc"),
                });
                let has_custom_bg = render_shared_swap_background(
                    gpu, &mut self.upstream_bg, &mut self.pending_cover, &mut encoder, &swap_view,
                    targets.width, targets.height, bg_mode, if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options,
                );
                let theme = Theme::for_options(self.options);
                neb.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    song,
                    t,
                    elapsed, // Nebbia caps its scene step at 100 ms, independently of playback.
                    audio.vocal,
                    self.options.font_scale,
                    NebbiaState {
                        theme: &theme, daylight: self.options.daylight, shared_background: has_custom_bg,
                        paused: self.paused, smart: self.nebbia_inputs.at(f64::from(t)),
                    },
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Lumiere => {
                if self.upstream_lumiere.is_none() {
                    self.upstream_lumiere = Some(UpstreamLumiereEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                    ));
                }
                let lum = self.upstream_lumiere.as_mut().unwrap();
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_lumiere_enc"),
                });
                let has_custom_bg = render_shared_swap_background(
                    gpu, &mut self.upstream_bg, &mut self.pending_cover, &mut encoder, &swap_view,
                    targets.width, targets.height, bg_mode, dt, &audio, self.paused, self.options,
                );
                lum.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    song,
                    t,
                    audio,
                    has_custom_bg,
                    self.options,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Still
            | VisualMode::Pendolo
            | VisualMode::Miro
            | VisualMode::Diorama
            | VisualMode::Tune
            | VisualMode::Fume
            | VisualMode::Partita
            | VisualMode::Tilt
            | VisualMode::Cadenza
            | VisualMode::Claddagh => {
                let (inst_count, bg_rgb, enc_label, pass_label) = match self.mode {
                    VisualMode::Pendolo | VisualMode::Miro | VisualMode::Diorama | VisualMode::Tune | VisualMode::Fume => {
                        if self.mode == VisualMode::Tune {
                            self.stage.tune.tick(dt, self.paused);
                        }
                        let bg = self.stage.prepare(self.mode, song, t, self.options, w, h, &audio,
                            &mut self.atlas, &mut self.quads_scratch);
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);
                        (count, bg, "folio_encoder", "folio_pass")
                    }
                    VisualMode::Still => {
                        let (still_quads, bg_rgb) = self.still_cache.prepare(
                            song,
                            t,
                            self.options,
                            w,
                            h,
                            &mut self.atlas,
                        );
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, still_quads);
                        (inst_count, bg_rgb, "upstream_still_enc", "upstream_still_pass")
                    }
                    VisualMode::Partita => {
                        let bg_rgb = self.partita_cache.build_frame(
                            song,
                            t,
                            self.options,
                            w,
                            h,
                            &mut self.atlas,
                            &mut self.quads_scratch,
                        );
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);
                        (inst_count, bg_rgb, "upstream_partita_enc", "upstream_partita_pass")
                    }
                    VisualMode::Tilt => {
                        let bg_rgb = self.tilt_cache.build_frame(
                            song,
                            t,
                            self.options,
                            w,
                            h,
                            &mut self.atlas,
                            &mut self.quads_scratch,
                        );
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);
                        (inst_count, bg_rgb, "upstream_tilt_enc", "upstream_tilt_pass")
                    }
                    VisualMode::Cadenza => {
                        let bg_rgb = self.cadenza_cache.build_frame(
                            song,
                            t,
                            dt,
                            self.paused,
                            power,
                            self.options,
                            w,
                            h,
                            &mut self.atlas,
                            &mut self.quads_scratch,
                        );
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);
                        (inst_count, bg_rgb, "upstream_cadenza_enc", "upstream_cadenza_pass")
                    }
                    VisualMode::Claddagh => {
                        let bg_rgb = self.claddagh_cache.build_frame(
                            song,
                            t,
                            dt,
                            &audio,
                            self.paused,
                            self.options,
                            w,
                            h,
                            &mut self.atlas,
                            &mut self.quads_scratch,
                        );
                        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);
                        (inst_count, bg_rgb, "upstream_claddagh_enc", "upstream_claddagh_pass")
                    }
                    _ => unreachable!(),
                };

                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some(enc_label),
                });
                let has_custom_bg = render_shared_swap_background(
                    gpu, &mut self.upstream_bg, &mut self.pending_cover, &mut encoder, &swap_view,
                    targets.width, targets.height, bg_mode, if self.paused { 0.0 } else { dt },
                    &audio, self.paused, self.options,
                );
                {
                    let load_op = if has_custom_bg {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_rgb[0],
                            g: bg_rgb[1],
                            b: bg_rgb[2],
                            a: 1.0,
                        })
                    };
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some(pass_label),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &swap_view,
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
                    gpu.quads.draw_swap(&mut rpass, inst_count);
                }
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Monet => {
                if let Some((rgba, cw, ch)) = self.pending_cover_monet.take() {
                    gpu.monet_portrait.set_cover_art(&gpu.device, &gpu.queue, &rgba, cw, ch);
                }
                let frame_out = self.monet_cache.build_frame(
                    song,
                    t,
                    &audio,
                    self.options,
                    w,
                    h,
                    &mut self.atlas,
                    &mut self.quads_scratch,
                );
                gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                let total = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch) as u32;
                gpu.quads.prepare_clip(&gpu.queue, w, h, frame_out.rail_clip_phys);
                if let Some(portrait_draw) = frame_out.portrait {
                    gpu.monet_portrait.prepare(&gpu.queue, w, h, portrait_draw);
                }

                let overlay_idx = frame_out.portrait_overlay_idx.min(total);
                let before_rail = frame_out.before_rail_count.min(total).max(overlay_idx);
                let rail_end = frame_out.rail_end_count.min(total).max(before_rail);

                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_monet_enc"),
                });
                let has_custom_bg = bg_mode != BgMode::Off;
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                {
                    let bg_rgb = frame_out.clear_rgb;
                    let load_op = if has_custom_bg {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_rgb[0],
                            g: bg_rgb[1],
                            b: bg_rgb[2],
                            a: 1.0,
                        })
                    };
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("upstream_monet_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &swap_view,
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
                    gpu.quads.draw_swap_range(&mut rpass, 0..overlay_idx, false);
                    if frame_out.portrait.is_some() {
                        gpu.monet_portrait.draw(&mut rpass);
                    }
                    gpu.quads.draw_swap_range(&mut rpass, overlay_idx..before_rail, false);
                    gpu.quads.draw_swap_range(&mut rpass, before_rail..rail_end, true);
                    gpu.quads.draw_swap_range(&mut rpass, rail_end..total, false);
                }
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Tempera => {
                if self.upstream_tempera.is_none() {
                    self.upstream_tempera = Some(UpstreamTemperaEngine::new(
                        &gpu.device,
                        gpu.swap_format,
                    ));
                }
                let has_custom_bg = bg_mode != BgMode::Off;
                let ranges = {
                    let tem = self.upstream_tempera.as_mut().unwrap();
                    tem.rebuild_swap_pipeline(&gpu.device, gpu.swap_format);
                    tem.prepare_frame(
                        song,
                        targets.width,
                        targets.height,
                        t,
                        self.options,
                        &mut self.atlas,
                        has_custom_bg,
                    )
                };
                gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_tempera_enc"),
                });
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                self.upstream_tempera.as_mut().unwrap().draw_prepared(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    &gpu.quads.atlas_tex,
                    targets.width,
                    targets.height,
                    &ranges,
                    has_custom_bg,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Hanabi => {
                if self.upstream_hanabi.is_none() {
                    self.upstream_hanabi = Some(UpstreamHanabiEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                    ));
                }
                let has_custom_bg = bg_mode != BgMode::Off;
                let plan = {
                    let han = self.upstream_hanabi.as_mut().unwrap();
                    han.rebuild_swap_pipeline(&gpu.device, gpu.swap_format);
                    han.prepare_frame(
                        song,
                        targets.width,
                        targets.height,
                        t,
                        dt,
                        &audio,
                        self.paused,
                        self.options,
                        &mut self.atlas,
                        has_custom_bg,
                    )
                };
                gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_hanabi_enc"),
                });
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                self.upstream_hanabi.as_mut().unwrap().draw_prepared(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    &gpu.quads.atlas_tex,
                    targets.width,
                    targets.height,
                    &plan,
                    has_custom_bg,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Machi => {
                if self.upstream_machi.is_none() {
                    self.upstream_machi = Some(UpstreamMachiEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                        song,
                        self.options,
                        &mut self.atlas,
                    ));
                }
                let has_custom_bg = bg_mode != BgMode::Off;
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_machi_enc"),
                });
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                let swap_is_srgb = gpu.swap_format.is_srgb();
                let machi = self.upstream_machi.as_mut().unwrap();
                machi.rebuild_swap_pipeline(&gpu.device, gpu.swap_format);
                machi.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    song,
                    t,
                    dt,
                    &audio,
                    self.paused,
                    self.options,
                    &mut self.atlas,
                    has_custom_bg,
                    swap_is_srgb,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Metaphor => {
                if self.upstream_metaphor.is_none() {
                    let aspect = w.max(1.0) / h.max(1.0);
                    self.upstream_metaphor = Some(UpstreamMetaphorEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                        song,
                        self.options,
                        aspect,
                    ));
                }
                let has_custom_bg = bg_mode != BgMode::Off;
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_metaphor_enc"),
                });
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                let swap_is_srgb = gpu.swap_format.is_srgb();
                let metaphor = self.upstream_metaphor.as_mut().unwrap();
                metaphor.rebuild_swap_pipeline(&gpu.device, gpu.swap_format);
                metaphor.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    song,
                    t,
                    dt,
                    &audio,
                    self.paused,
                    self.options,
                    &mut self.atlas,
                    has_custom_bg,
                    swap_is_srgb,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Cappella => {
                if self.upstream_cappella.is_none() {
                    self.upstream_cappella = Some(UpstreamCappellaEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                        song,
                        self.options,
                    ));
                }
                if let Some(capp) = self.upstream_cappella.as_mut()
                    && let Some((rgba, cw, ch)) = self.pending_cover_cappella.take()
                {
                    capp.set_cover_art(&gpu.device, &gpu.queue, &rgba, cw, ch);
                }
                let has_custom_bg = bg_mode != BgMode::Off;
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_cappella_enc"),
                });
                render_shared_swap_background(gpu, &mut self.upstream_bg, &mut self.pending_cover,
                    &mut encoder, &swap_view, targets.width, targets.height, bg_mode,
                    if self.paused { 0.0 } else { dt }, &audio, self.paused, self.options);
                let swap_is_srgb = gpu.swap_format.is_srgb();
                let cappella = self.upstream_cappella.as_mut().unwrap();
                cappella.rebuild_swap_pipeline(&gpu.device, gpu.swap_format);
                cappella.render(
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    song,
                    t,
                    self.options,
                    &mut self.atlas,
                    &gpu.quads,
                    has_custom_bg,
                    swap_is_srgb,
                );
                TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
                    &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
                    self.options, &mut self.atlas);
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return true;
            }
            VisualMode::Classic => {}
        }

        // Classic (流光): instanced typography + HDR Dual-Filter Kawase Bloom
        self.quads_scratch.clear();
        let e = build_classic_frame(
            song,
            t,
            power,
            self.options,
            w,
            h,
            &mut self.atlas,
            &mut self.quads_scratch,
        );
        let (bloom_thr, bloom_knee, bloom_spread, bloom_str, bloom_tint) = (
            e.bloom_threshold,
            e.bloom_knee,
            e.bloom_spread,
            e.bloom_strength,
            e.bloom_tint,
        );

        gpu.quads.upload_atlas(&gpu.queue, &mut self.atlas);
        let inst_count = gpu.quads.prepare(&gpu.queue, w, h, &self.quads_scratch);

        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("folia_classic_enc"),
        });

        let use_shared_background = bg_mode != BgMode::Off;
        if use_shared_background {
            if self.upstream_bg_hdr.is_none() {
                self.upstream_bg_hdr = Some(UpstreamBackgroundsEngine::new(
                    &gpu.device,
                    &gpu.queue,
                    wgpu::TextureFormat::Rgba16Float,
                ));
            }
            if let (Some(bg_hdr), Some((rgba, cw, ch))) =
                (self.upstream_bg_hdr.as_mut(), self.pending_cover_hdr.take())
            {
                bg_hdr.set_cover_art(&gpu.device, &gpu.queue, &rgba, cw, ch);
            }
            if let Some(bg_hdr) = self.upstream_bg_hdr.as_mut() {
                bg_hdr.render(
                    &gpu.queue,
                    &mut encoder,
                    &targets.hdr_view,
                    targets.width,
                    targets.height,
                    bg_mode,
                    dt,
                    &audio,
                    self.paused,
                    self.options.daylight,
                );
            }
        }

        // Pass 1: HDR Background + Classic Typography
        {
            let load_op = if use_shared_background {
                wgpu::LoadOp::Load
            } else {
                let bg = Theme::for_options(self.options).background;
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: f64::from(bg.r) / 255.0,
                    g: f64::from(bg.g) / 255.0,
                    b: f64::from(bg.b) / 255.0,
                    a: 1.0,
                })
            };
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hdr_scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.hdr_view,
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
            gpu.quads.draw(&mut rpass, inst_count);
        }

        // Pass 2: Dual-Filter Kawase Bloom Downsample Chain
        for lv in 0..BLOOM_LEVELS {
            let (src_view, src_w, src_h) = if lv == 0 {
                (&targets.hdr_view, targets.width, targets.height)
            } else {
                let (pw, ph) = targets.bloom_sizes[lv - 1];
                (&targets.bloom_down_views[lv - 1], pw, ph)
            };
            let u = BloomDownUniforms {
                texel_size: [
                    0.5 / src_w.max(1) as f32,
                    0.5 / src_h.max(1) as f32,
                    bloom_thr,
                    bloom_knee,
                ],
                flags: [if lv == 0 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            };
            gpu.queue
                .write_buffer(&gpu.bloom_down_bufs[lv], 0, bytemuck::bytes_of(&u));

            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &gpu.bloom_down_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: gpu.bloom_down_bufs[lv].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&gpu.linear_sampler),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.bloom_down_views[lv],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&gpu.bloom_down_pipe);
            rpass.set_bind_group(0, &bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Pass 3: Dual-Filter Kawase Bloom Upsample Pyramid
        let mut last_bloom_view = &targets.bloom_down_views[BLOOM_LEVELS - 1];
        for lv in (0..BLOOM_LEVELS - 1).rev() {
            let (sw, sh) = targets.bloom_sizes[lv + 1];
            let u = BloomUpUniforms {
                params: [0.5 / sw.max(1) as f32, 0.5 / sh.max(1) as f32, bloom_spread, 0.0],
            };
            gpu.queue
                .write_buffer(&gpu.bloom_up_bufs[lv], 0, bytemuck::bytes_of(&u));

            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &gpu.bloom_up_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: gpu.bloom_up_bufs[lv].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(last_bloom_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&targets.bloom_down_views[lv]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&gpu.linear_sampler),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.bloom_up_views[lv],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&gpu.bloom_up_pipe);
            rpass.set_bind_group(0, &bg, &[]);
            rpass.draw(0..3, 0..1);
            last_bloom_view = &targets.bloom_up_views[lv];
        }

        // Pass 4: Bloom Combine -> Swapchain
        let comb_u = CombineUniforms {
            tint_strength: [bloom_tint[0], bloom_tint[1], bloom_tint[2], bloom_str],
        };
        gpu.queue
            .write_buffer(&gpu.combine_buf, 0, bytemuck::bytes_of(&comb_u));
        let comb_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &gpu.combine_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: gpu.combine_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&targets.hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(last_bloom_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&gpu.linear_sampler),
                },
            ],
        });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&gpu.combine_swap_pipe);
            rpass.set_bind_group(0, &comb_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        TranslationLayer::append(&mut gpu.translation, &gpu.device, &gpu.queue, &mut encoder,
            &swap_view, gpu.swap_format, targets.width, targets.height, self.mode, song, t,
            self.options, &mut self.atlas);
        gpu.queue.submit(Some(encoder.finish()));
        frame.present();
        self.finish_frame_stats(frame_start, elapsed);
        true
    }
}

fn create_fullscreen_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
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

fn create_tex1_bgl(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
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
    })
}

fn create_tex2_bgl(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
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
    })
}
