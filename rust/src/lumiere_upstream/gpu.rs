// Native Android wgpu pipeline for upstream Techuouo520/Folia-rust Lumiere:
// Graphics group (light_field + echo + starfall + line_art + motes) -> 6-level GRAPHICS bloom
// Text group (14-slot 6-part cross-star bursts + lyric window) -> 5-level TEXT bloom
// Front group (foreground bokeh) -> drawn above lyrics
// Paragraph transition compositor (5-tap blur + scale + alpha crossfade)

use super::art::MAX_LINE_FLOATS;
use super::compat::Rectangle;
use super::field::UNIFORM_BYTES;
use super::glyphs::{Batch, Glyphs};
use super::{bloom, composite, transitions};

const LIGHT: &str = include_str!("shaders/light_field.wgsl");
const DECOR: &str = include_str!("shaders/decor.wgsl");
pub const DECOR_BYTES: usize = 544;
const LINE_STRIDE: u64 = 64;
const PARTICLE_STRIDE: u64 = 48;
pub(super) const MAX_PARTICLES: u64 = 4096;
const BURSTS: u32 = 84;
const MAX_SPRITES: usize = 4096;

const LINE_ATTRIBUTES: [wgpu::VertexAttribute; 8] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 8, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 16, shader_location: 2 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 24, shader_location: 3 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 32, shader_location: 4 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 40, shader_location: 5 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 48, shader_location: 6 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 56, shader_location: 7 },
];

const PARTICLE_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 0 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 1 },
    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 2 },
];

pub struct Pass {
    pub bytes: [u8; UNIFORM_BYTES],
    pub decor: [u8; DECOR_BYTES],
    pub lines: Option<Vec<u8>>,
    pub particles: Option<Vec<u8>>,
    pub split: [u32; 2],
    pub bloom: f32,
    pub text_bloom: f32,
    pub glyphs: Batch,
    pub echo: u32,
    pub text_only: bool,
    pub base: [f32; 3],
    pub graphics_scale: f32,
    pub slot: usize,
}

pub struct FrontPass {
    pub bytes: [u8; UNIFORM_BYTES],
    pub decor: [u8; DECOR_BYTES],
    pub particles: Option<Vec<u8>>,
}

pub(super) struct Layer {
    pub pass: Pass,
    pub front: FrontPass,
    pub frame: transitions::Frame,
}

struct Targets {
    light: wgpu::RenderPipeline,
    line: wgpu::RenderPipeline,
    particle: wgpu::RenderPipeline,
    light_bind: wgpu::BindGroup,
    decor_bind: wgpu::BindGroup,
    light_uniform: wgpu::Buffer,
    decor_uniform: wgpu::Buffer,
    lines: wgpu::Buffer,
    particles: wgpu::Buffer,
    bursts: wgpu::Buffer,
    line_verts: u32,
    particle_count: u32,
    pending_bursts: Vec<u8>,
    bloom: bloom::Filter,
    text_bloom: bloom::Filter,
    glyphs: Glyphs,
    sprites: u32,
}

struct FrontGpu {
    particle: wgpu::RenderPipeline,
    light_bind: wgpu::BindGroup,
    decor_bind: wgpu::BindGroup,
    light_uniform: wgpu::Buffer,
    decor_uniform: wgpu::Buffer,
    particles: wgpu::Buffer,
    count: u32,
}

pub struct NativeLumiereGpu {
    stages: Vec<Targets>,
    format: wgpu::TextureFormat,
    fronts: [FrontGpu; 2],
    composite: composite::Composite,
}

impl NativeLumiereGpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            stages: vec![Targets::new(device, format), Targets::new(device, format)],
            fronts: [FrontGpu::new(device, format), FrontGpu::new(device, format)],
            composite: composite::Composite::new(device, queue, format),
        }
    }

    pub(super) fn release_poster(&mut self) {
        self.stages.truncate(2);
        self.composite.release_poster();
    }

    /// Called in the same four-second prebuild window as the poster's shaped text.
    /// Queue writes for its light/glyph buffers must not alias either lyric layer.
    pub(super) fn prepare_poster(&mut self, device: &wgpu::Device) {
        if self.stages.len() == 2 { self.stages.push(Targets::new(device, self.format)); }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_layers(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        logical_size: [f32; 2],
        scale_factor: f32,
        base_rgb: [f32; 3],
        has_custom_bg: bool,
        layers: &[Option<Layer>; 3],
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let clip = Rectangle { x: 0, y: 0, width, height };

        // Only clear target to opaque dark base when no shared upstream background was drawn beneath
        if !has_custom_bg {
            let _clear = scene_pass(
                encoder,
                target,
                "folia-lumiere-veil",
                wgpu::Color {
                    r: f64::from(base_rgb[0]),
                    g: f64::from(base_rgb[1]),
                    b: f64::from(base_rgb[2]),
                    a: 1.0,
                },
            );
        }

        // Prepare each active layer
        for layer in layers.iter().flatten() {
            let slot = layer.pass.slot;
            self.stages[slot].prepare(device, queue, &layer.pass, logical_size, width, height, scale_factor);
            if let Some(front) = self.fronts.get_mut(slot) { front.prepare(queue, &layer.front); }
        }

        let compositing = layers.iter().flatten().count() > 1
            || layers
                .iter()
                .flatten()
                .any(|l| l.frame.alpha < 1.0 || (l.frame.scale - 1.0).abs() > 1e-4 || l.frame.blur > 0.3);

        if !compositing {
            if let Some(layer) = layers.iter().flatten().next() {
                let slot = layer.pass.slot;
                self.stages[slot].render(encoder, target, &clip, &layer.pass);
                if let Some(front) = self.fronts.get(slot) { front.draw_into(encoder, target, &clip); }
            }
            return;
        }

        let frames = layers.each_ref().map(|layer| layer.as_ref().map(|layer| layer.frame));
        self.composite.sync(device, queue, [width, height], logical_size, frames);
        let Some(output) = self.composite.output() else { return };
        drop(composite::clear(encoder, output));

        for (index, layer) in layers.iter().enumerate() {
            let Some(layer) = layer.as_ref().filter(|l| l.frame.alpha > 0.002) else { continue };
            let Some((scene, area)) = self.composite.scene(index) else { continue };
            drop(composite::clear(encoder, scene));
            let slot = layer.pass.slot;
            self.stages[slot].render(encoder, scene, &area, &layer.pass);
            if let Some(front) = self.fronts.get(slot) { front.draw_into(encoder, scene, &area); }
            self.composite.layer(encoder, index);
        }
        self.composite.render(encoder, target, &clip);
    }
}

impl Targets {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let light_module = module(device, "folia-lumiere", LIGHT);
        let decor_module = module(device, "folia-lumiere-decor", DECOR);
        let group0 = uniform_layout(device, "folia-lumiere-light", wgpu::ShaderStages::VERTEX_FRAGMENT, 0);
        let group1 = uniform_layout(device, "folia-lumiere-decor", wgpu::ShaderStages::VERTEX, 1);
        let light_layout = pipeline_layout(device, "folia-lumiere", &[&group0]);
        let decor_layout = pipeline_layout(device, "folia-lumiere-decor", &[&group0, &group1]);
        let light_uniform = uniform_buffer(device, "folia-lumiere-uniforms", UNIFORM_BYTES as u64);
        let decor_uniform = uniform_buffer(device, "folia-lumiere-decor", DECOR_BYTES as u64);
        let light_bind = bind(device, "folia-lumiere", &group0, 0, &light_uniform);
        let decor_bind = bind(device, "folia-lumiere-decor", &group1, 1, &decor_uniform);
        let line_layout = wgpu::VertexBufferLayout {
            array_stride: LINE_STRIDE,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &LINE_ATTRIBUTES,
        };
        let particle_layout = wgpu::VertexBufferLayout {
            array_stride: PARTICLE_STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &PARTICLE_ATTRIBUTES,
        };
        let light = color_pipeline(device, &light_module, "vs", &light_layout, &[], format, wgpu::BlendState::REPLACE);
        let line = color_pipeline(
            device,
            &decor_module,
            "vs_line",
            &decor_layout,
            &[line_layout],
            format,
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let particle = color_pipeline(
            device,
            &decor_module,
            "vs_particle",
            &decor_layout,
            &[particle_layout],
            format,
            wgpu::BlendState::ALPHA_BLENDING,
        );
        let lines = vertex_buffer(device, "folia-lumiere-lines", MAX_LINE_FLOATS as u64 * 4);
        let particles = vertex_buffer(device, "folia-lumiere-particles", MAX_PARTICLES * PARTICLE_STRIDE);
        let bursts = vertex_buffer(device, "folia-lumiere-bursts", u64::from(BURSTS) * PARTICLE_STRIDE);
        let bloom = bloom::Filter::new(device, format, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let text_bloom = bloom.with_shared_pipelines(device);
        Self {
            light,
            line,
            particle,
            light_bind,
            decor_bind,
            light_uniform,
            decor_uniform,
            lines,
            particles,
            bursts,
            line_verts: 0,
            particle_count: 0,
            pending_bursts: burst_instances(),
            bloom,
            text_bloom,
            glyphs: Glyphs::new(device, format, MAX_SPRITES, super::text::images()),
            sprites: 0,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &Pass,
        logical_size: [f32; 2],
        width: u32,
        height: u32,
        scale_factor: f32,
    ) {
        let g_scale = pass.graphics_scale.clamp(0.5, 1.0);
        let bw = ((width as f32) * g_scale).round().max(1.0) as u32;
        let bh = ((height as f32) * g_scale).round().max(1.0) as u32;
        let strength = if pass.text_only { 0.0 } else { bloom::GRAPHICS.strength * pass.bloom };
        self.bloom.sync(device, queue, bw, bh, &bloom::Preset { strength, ..bloom::GRAPHICS });
        let text_str = bloom::TEXT.strength * pass.text_bloom;
        self.text_bloom.sync(device, queue, bw, bh, &bloom::Preset { strength: text_str, ..bloom::TEXT });
        let sprites = pass.glyphs.lock();
        self.glyphs.prepare(device, queue, &sprites, logical_size, scale_factor);
        self.sprites = sprites.len().min(MAX_SPRITES) as u32;
        drop(sprites);
        queue.write_buffer(&self.light_uniform, 0, &pass.bytes);
        queue.write_buffer(&self.decor_uniform, 0, &pass.decor);
        if !self.pending_bursts.is_empty() {
            queue.write_buffer(&self.bursts, 0, &self.pending_bursts);
            self.pending_bursts = Vec::new();
        }
        if let Some(lines) = &pass.lines {
            self.line_verts = upload(queue, &self.lines, lines, LINE_STRIDE);
        }
        if let Some(particles) = &pass.particles {
            self.particle_count = upload(queue, &self.particles, particles, PARTICLE_STRIDE);
        }
    }

    fn render(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, clip: &Rectangle<u32>, pass: &Pass) {
        let (Some(graphics), Some(text)) = (self.bloom.scene(), self.text_bloom.scene()) else { return };
        if clip.width == 0 || clip.height == 0 {
            return;
        }
        let ground = if pass.text_only {
            wgpu::Color { r: f64::from(pass.base[0]), g: f64::from(pass.base[1]), b: f64::from(pass.base[2]), a: 1.0 }
        } else {
            wgpu::Color::TRANSPARENT
        };
        {
            let mut rpass = scene_pass(encoder, graphics, "folia-lumiere-graphics", ground);
            if !pass.text_only {
                paint_graphics(self, &mut rpass, pass.echo, pass.split);
            }
        }
        self.bloom.encode(encoder, target, clip.x, clip.y, clip.width, clip.height);
        {
            let mut rpass = scene_pass(encoder, text, "folia-lumiere-text", wgpu::Color::TRANSPARENT);
            paint_text(self, &mut rpass, pass.echo);
        }
        self.text_bloom.encode(encoder, target, clip.x, clip.y, clip.width, clip.height);
    }
}

impl FrontGpu {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let decor_module = module(device, "folia-lumiere-front", DECOR);
        let group0 = uniform_layout(device, "folia-lumiere-front-light", wgpu::ShaderStages::VERTEX_FRAGMENT, 0);
        let group1 = uniform_layout(device, "folia-lumiere-front-decor", wgpu::ShaderStages::VERTEX, 1);
        let layout = pipeline_layout(device, "folia-lumiere-front", &[&group0, &group1]);
        let light_uniform = uniform_buffer(device, "folia-lumiere-front-light", UNIFORM_BYTES as u64);
        let decor_uniform = uniform_buffer(device, "folia-lumiere-front-decor", DECOR_BYTES as u64);
        let particle_layout = wgpu::VertexBufferLayout {
            array_stride: PARTICLE_STRIDE,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &PARTICLE_ATTRIBUTES,
        };
        Self {
            particle: color_pipeline(
                device,
                &decor_module,
                "vs_particle",
                &layout,
                &[particle_layout],
                format,
                wgpu::BlendState::ALPHA_BLENDING,
            ),
            light_bind: bind(device, "folia-lumiere-front", &group0, 0, &light_uniform),
            decor_bind: bind(device, "folia-lumiere-front-decor", &group1, 1, &decor_uniform),
            light_uniform,
            decor_uniform,
            particles: vertex_buffer(device, "folia-lumiere-front-particles", MAX_PARTICLES * PARTICLE_STRIDE),
            count: 0,
        }
    }

    fn prepare(&mut self, queue: &wgpu::Queue, pass: &FrontPass) {
        queue.write_buffer(&self.light_uniform, 0, &pass.bytes);
        queue.write_buffer(&self.decor_uniform, 0, &pass.decor);
        if let Some(particles) = &pass.particles {
            self.count = upload(queue, &self.particles, particles, PARTICLE_STRIDE);
        }
    }

    fn draw_into(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, clip: &Rectangle<u32>) {
        if self.count == 0 {
            return;
        }
        let mut rpass = composite::load(encoder, target);
        rpass.set_viewport(clip.x as f32, clip.y as f32, clip.width as f32, clip.height as f32, 0.0, 1.0);
        rpass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        rpass.set_pipeline(&self.particle);
        rpass.set_bind_group(0, &self.light_bind, &[]);
        rpass.set_bind_group(1, &self.decor_bind, &[]);
        rpass.set_vertex_buffer(0, self.particles.slice(..));
        rpass.draw(0..6, 0..self.count);
    }
}

fn scene_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &'a wgpu::TextureView,
    label: &str,
    clear: wgpu::Color,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

fn paint_graphics(gpu: &Targets, pass: &mut wgpu::RenderPass<'_>, echo: u32, split: [u32; 2]) {
    pass.set_pipeline(&gpu.light);
    pass.set_bind_group(0, &gpu.light_bind, &[]);
    pass.draw(0..3, 0..1);
    gpu.glyphs.draw(pass, 0..echo);
    let stars = split[0].min(gpu.particle_count);
    particles(gpu, pass, 0..stars);
    if gpu.line_verts > 0 {
        pass.set_pipeline(&gpu.line);
        pass.set_bind_group(0, &gpu.light_bind, &[]);
        pass.set_bind_group(1, &gpu.decor_bind, &[]);
        pass.set_vertex_buffer(0, gpu.lines.slice(..));
        pass.draw(0..gpu.line_verts, 0..1);
    }
    particles(gpu, pass, stars..gpu.particle_count);
}

fn particles(gpu: &Targets, pass: &mut wgpu::RenderPass<'_>, range: std::ops::Range<u32>) {
    if range.is_empty() {
        return;
    }
    pass.set_pipeline(&gpu.particle);
    pass.set_bind_group(0, &gpu.light_bind, &[]);
    pass.set_bind_group(1, &gpu.decor_bind, &[]);
    pass.set_vertex_buffer(0, gpu.particles.slice(..));
    pass.draw(0..6, range);
}

fn paint_text(gpu: &Targets, pass: &mut wgpu::RenderPass<'_>, echo: u32) {
    pass.set_pipeline(&gpu.particle);
    pass.set_bind_group(0, &gpu.light_bind, &[]);
    pass.set_bind_group(1, &gpu.decor_bind, &[]);
    pass.set_vertex_buffer(0, gpu.bursts.slice(..));
    pass.draw(0..6, 0..BURSTS);
    gpu.glyphs.draw(pass, echo..gpu.sprites);
}

fn module(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn uniform_layout(
    device: &wgpu::Device,
    label: &str,
    visibility: wgpu::ShaderStages,
    binding: u32,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn pipeline_layout(device: &wgpu::Device, label: &str, groups: &[&wgpu::BindGroupLayout]) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: groups,
        push_constant_ranges: &[],
    })
}

fn uniform_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn vertex_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    binding: u32,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[wgpu::BindGroupEntry { binding, resource: buffer.as_entire_binding() }],
    })
}

fn burst_instances() -> Vec<u8> {
    let mut bytes = vec![0_u8; BURSTS as usize * PARTICLE_STRIDE as usize];
    for index in 0..14_u32 {
        for part in 0..6_u32 {
            let slot = (index * 6 + part) as usize * PARTICLE_STRIDE as usize + 32;
            bytes[slot..slot + 4].copy_from_slice(&(index as f32).to_le_bytes());
            bytes[slot + 4..slot + 8].copy_from_slice(&7.0_f32.to_le_bytes());
            bytes[slot + 8..slot + 12].copy_from_slice(&(part as f32).to_le_bytes());
        }
    }
    bytes
}

fn color_pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    layout: &wgpu::PipelineLayout,
    buffers: &[wgpu::VertexBufferLayout<'_>],
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    let fragment = if entry == "vs" {
        "fragment"
    } else if entry == "vs_line" {
        "fs_line"
    } else {
        "fs_particle"
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            buffers,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn upload(queue: &wgpu::Queue, buffer: &wgpu::Buffer, bytes: &[u8], stride: u64) -> u32 {
    let room = buffer.size() as usize;
    let end = bytes.len().min(room);
    let end = end - end % stride as usize;
    if end > 0 {
        queue.write_buffer(buffer, 0, &bytes[..end]);
    }
    (end as u64 / stride) as u32
}
