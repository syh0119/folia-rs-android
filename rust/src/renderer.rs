use std::time::Instant;

use ndk::native_window::NativeWindow;
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HasDisplayHandle, HasWindowHandle,
    RawDisplayHandle, RawWindowHandle, WindowHandle,
};

use crate::backgrounds_upstream::{BgMode, UpstreamBackgroundsEngine};
use crate::fonts::{GlyphAtlas, ATLAS_SIZE};
use crate::layout_extra::build_classic_frame;
use crate::lumiere_upstream::core::AudioFrame;
use crate::lumiere_upstream::UpstreamLumiereEngine;
use crate::lyrics::{
    build_demo_song, build_live_line_song, build_song_from_lrc, sample_audio_energy, DemoSong,
};
use crate::nebbia_upstream::UpstreamNebbiaEngine;
use crate::quad::{QuadInstance, QuadStage};
use crate::shaders::{BLOOM_COMBINE_WGSL, BLOOM_DOWN_WGSL, BLOOM_UP_WGSL};
use crate::sonnet_upstream::UpstreamSonnetEngine;

const BLOOM_LEVELS: usize = 4;

pub use crate::modes::{MotionOptions, VisualMode};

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

struct WindowTargetWrapper(AndroidNdkWindowHandle);

impl HasWindowHandle for WindowTargetWrapper {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        unsafe { Ok(WindowHandle::borrow_raw(RawWindowHandle::AndroidNdk(self.0))) }
    }
}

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

        let quads = QuadStage::new(&device, &linear_sampler, hdr_format);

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

pub struct FoliaRenderer {
    instance: wgpu::Instance,
    gpu: Option<GpuState>,
    surface: Option<wgpu::Surface<'static>>,
    surface_cfg: Option<wgpu::SurfaceConfiguration>,
    _window_keep: Option<NativeWindow>,
    targets: Option<OffscreenTargets>,

    atlas: GlyphAtlas,
    song: DemoSong,
    quads_scratch: Vec<QuadInstance>,
    upstream_lumiere: Option<UpstreamLumiereEngine>,
    upstream_nebbia: Option<UpstreamNebbiaEngine>,
    upstream_sonnet: Option<UpstreamSonnetEngine>,
    upstream_bg: Option<UpstreamBackgroundsEngine>,
    upstream_bg_hdr: Option<UpstreamBackgroundsEngine>,
    cached_cover: Option<Cover>,
    pending_cover: Option<Cover>,
    pending_cover_hdr: Option<Cover>,

    pub options: MotionOptions,
    pub mode: VisualMode,
    pub bg_mode: BgMode,
    pub paused: bool,
    pub song_time: f32,
    clock: crate::stability::PlaybackClock,
    audio_env: crate::stability::AudioEnvelope,
    analyser: crate::analyser::Analyser,
    last_pcm: Option<Instant>,
    use_pcm: bool,
    pub is_live_line: bool,
    live_prev_line: Option<String>,
    live_seq: usize,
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
        log::info!("Loading FontSystem & DemoSong...");
        let atlas = GlyphAtlas::new();
        let song = build_demo_song();
        log::info!("FoliaRenderer ready (waiting for ANativeWindow)");

        Self {
            instance,
            gpu: None,
            surface: None,
            surface_cfg: None,
            _window_keep: None,
            targets: None,
            atlas,
            song,
            quads_scratch: Vec::with_capacity(2048),
            upstream_lumiere: None,
            upstream_nebbia: None,
            upstream_sonnet: None,
            upstream_bg: None,
            upstream_bg_hdr: None,
            cached_cover: None,
            pending_cover: None,
            pending_cover_hdr: None,
            options: MotionOptions::default(),
            mode: VisualMode::Lumiere,
            bg_mode: BgMode::Latent,
            paused: false,
            song_time: 0.5,
            clock: crate::stability::PlaybackClock::new(0.5),
            audio_env: crate::stability::AudioEnvelope::default(),
            analyser,
            last_pcm: None,
            use_pcm: false,
            is_live_line: false,
            live_prev_line: None,
            live_seq: 0,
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
        self.cached_cover = Some(cover.clone());
        self.pending_cover_hdr = Some(cover.clone());
        self.pending_cover = Some(cover);
    }

    pub fn set_mode(&mut self, mode: VisualMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        if mode != VisualMode::Lumiere {
            self.upstream_lumiere = None;
        }
        if mode != VisualMode::Nebbia {
            self.upstream_nebbia = None;
        }
        if mode != VisualMode::Sonnet {
            self.upstream_sonnet = None;
        }
        match mode {
            VisualMode::Lumiere => {
                self.upstream_bg_hdr = None;
                if self.upstream_bg.is_none() {
                    self.pending_cover = self.cached_cover.clone();
                }
            }
            VisualMode::Nebbia => {
                self.upstream_bg = None;
                self.upstream_bg_hdr = None;
            }
            VisualMode::Sonnet | VisualMode::Classic => {
                self.upstream_bg = None;
                if self.upstream_bg_hdr.is_none() {
                    self.pending_cover_hdr = self.cached_cover.clone();
                }
            }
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
        self.atlas.dirty_max_y = ATLAS_SIZE;
    }

    pub fn resize(&mut self, width: u32, height: u32) {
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

    pub fn destroy_surface(&mut self) {
        self.targets = None;
        self.surface_cfg = None;
        self.surface = None;
        self._window_keep = None;
        self.upstream_lumiere = None;
        self.upstream_nebbia = None;
        self.upstream_sonnet = None;
        self.upstream_bg = None;
        self.upstream_bg_hdr = None;
        self.pending_cover = self.cached_cover.clone();
        self.pending_cover_hdr = self.cached_cover.clone();
    }

    pub fn song_duration(&self) -> f32 {
        self.song.duration
    }

    pub fn set_live_lrc(&mut self, lrc: &str, position_sec: f32, duration_ms: u64, is_playing: bool) {
        if let Some(parsed) = build_song_from_lrc(lrc, duration_ms) {
            log::info!(
                "Loaded live LRC: {} lines, dur={:.1}s, pos={:.1}s, playing={}",
                parsed.lines.len(),
                parsed.duration,
                position_sec,
                is_playing
            );
            self.use_pcm = lrc.trim_start().starts_with('{');
            self.analyser.reset();
            self.audio_env.reset();
            self.last_pcm = None;
            self.last_tick = Instant::now();
            self.song = parsed;
            let clamped = position_sec.clamp(0.0, self.song.duration);
            self.clock.hard_set(clamped);
            self.song_time = clamped;
            self.paused = !is_playing;
            self.is_live_line = false;
            self.live_prev_line = None;
        }
    }

    pub fn push_live_line(&mut self, line: &str, next_line: &str, is_playing: bool) {
        let clean = line.trim();
        if clean.is_empty() {
            return;
        }
        let prev = self.live_prev_line.as_deref();
        self.live_seq = self.live_seq.wrapping_add(1);
        self.song = build_live_line_song(prev, clean, next_line, self.live_seq);
        self.live_prev_line = Some(clean.to_string());
        self.clock.hard_set(0.06);
        self.song_time = 0.06;
        self.paused = !is_playing;
        self.is_live_line = true;
    }

    pub fn sync_playback(&mut self, position_sec: f32, is_playing: bool) {
        self.paused = !is_playing;
        if !self.is_live_line {
            if self.clock.sync(position_sec, self.song.duration, is_playing) {
                self.last_tick = Instant::now();
                self.song_time = self.clock.song_time;
            }
        }
    }

    pub fn use_demo_song(&mut self) {
        self.use_pcm = false;
        self.audio_env.reset();
        self.song = build_demo_song();
        self.clock.hard_set(0.5);
        self.song_time = 0.5;
        self.paused = false;
        self.is_live_line = false;
        self.live_prev_line = None;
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

    pub fn render_frame(&mut self) {
        let frame_start = Instant::now();
        let elapsed = frame_start.duration_since(self.last_tick).as_secs_f32();
        let dt = elapsed.min(0.05);
        self.last_tick = frame_start;

        // Keep clock strictly monotonic forward while playing; only Replay/Seek sets song_time externally.
        if (self.song_time - self.clock.song_time).abs() > 0.001 && self.song_time == 0.0 {
            self.clock.hard_set(0.0);
        }
        self.song_time = self.clock.advance(
            dt,
            self.song.duration,
            self.is_live_line,
            self.use_pcm,
            self.paused,
        );

        let (Some(gpu), Some(surface), Some(targets)) =
            (self.gpu.as_mut(), self.surface.as_ref(), self.targets.as_ref())
        else {
            return;
        };

        let frame = match surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                if let Some(cfg) = self.surface_cfg.as_ref() {
                    surface.configure(&gpu.device, cfg);
                }
                return;
            }
            Err(_) => return,
        };

        let swap_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let w = targets.width as f32;
        let h = targets.height as f32;
        let t = self.song_time;
        let raw_audio = if self.use_pcm {
            if self.analyser.pending() {
                self.last_pcm = Some(frame_start);
            }
            let fresh = self.last_pcm.is_some_and(|at| at.elapsed().as_millis() < 250);
            *self
                .analyser
                .frame(!self.paused && fresh, crate::lumiere_upstream::audio::wall_ms())
        } else if self.paused {
            AudioFrame::SILENT
        } else {
            let (power, bass, treble) = sample_audio_energy(&self.song, t);
            AudioFrame {
                power: power * 220.0,
                bass: bass * 235.0,
                treble: treble * 230.0,
                low_mid: power * 180.0,
                mid: power * 170.0,
                vocal: power * 190.0,
                has_spectrum: true,
                ..AudioFrame::SILENT
            }
        };
        let audio = self.audio_env.step(&raw_audio, dt, self.paused);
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
                    &self.song,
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

                if self.bg_mode != BgMode::Off {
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
                            self.bg_mode,
                            dt,
                            &audio,
                            self.paused,
                        );
                    }
                } else {
                    let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("sonnet-dark-bg"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.hdr_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.012,
                                    g: 0.013,
                                    b: 0.018,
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
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return;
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
                neb.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    &self.song,
                    t,
                    dt,
                    audio.vocal,
                    self.options.font_scale,
                );
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return;
            }
            VisualMode::Lumiere => {
                if self.upstream_lumiere.is_none() {
                    self.upstream_lumiere = Some(UpstreamLumiereEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                    ));
                }
                if self.bg_mode != BgMode::Off && self.upstream_bg.is_none() {
                    self.upstream_bg = Some(UpstreamBackgroundsEngine::new(
                        &gpu.device,
                        &gpu.queue,
                        gpu.swap_format,
                    ));
                }
                if let Some(bg_eng) = self.upstream_bg.as_mut()
                    && let Some((rgba, cw, ch)) = self.pending_cover.take()
                {
                    bg_eng.set_cover_art(&gpu.device, &gpu.queue, &rgba, cw, ch);
                }
                let lum = self.upstream_lumiere.as_mut().unwrap();
                let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("upstream_lumiere_enc"),
                });
                let has_custom_bg = self.bg_mode != BgMode::Off;
                if has_custom_bg {
                    if let Some(bg_eng) = self.upstream_bg.as_mut() {
                        bg_eng.render(
                            &gpu.queue,
                            &mut encoder,
                            &swap_view,
                            targets.width,
                            targets.height,
                            self.bg_mode,
                            dt,
                            &audio,
                            self.paused,
                        );
                    }
                }
                lum.render(
                    &gpu.device,
                    &gpu.queue,
                    &mut encoder,
                    &swap_view,
                    targets.width,
                    targets.height,
                    &self.song,
                    t,
                    audio,
                    has_custom_bg,
                );
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                self.finish_frame_stats(frame_start, elapsed);
                return;
            }
            VisualMode::Classic => {}
        }

        // Classic (流光): instanced typography + HDR Dual-Filter Kawase Bloom
        self.quads_scratch.clear();
        let e = build_classic_frame(
            &self.song,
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

        let use_shared_background = self.bg_mode != BgMode::Off;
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
                    self.bg_mode,
                    dt,
                    &audio,
                    self.paused,
                );
            }
        }

        // Pass 1: HDR Background + Classic Typography
        {
            let load_op = if use_shared_background {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: 0.035,
                    g: 0.035,
                    b: 0.045,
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

        gpu.queue.submit(Some(encoder.finish()));
        frame.present();
        self.finish_frame_stats(frame_start, elapsed);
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
