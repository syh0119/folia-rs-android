// Verbatim port of official Folia `sonnetPostProcess-DPLfzWp5.js` + `kt` mono-glitch + Screen glow composite.

struct PostUniforms {
    resolution: vec2<f32>,
    time: f32,
    distortion: f32,     // lens barrel warp (0..2, default ~0.22)
    dispersion: f32,     // radial chromatic dispersion (default ~0.35)
    glow_alpha: f32,     // screen glow blend alpha (0.28..0.62)
    glitch_amount: f32,  // mono-glitch transition tear (0..1)
    glitch_seed: f32,    // mono-glitch seed
    blur_amount: f32,    // fast-blur transition strength (0..14)
    vignette: f32,       // print vignette (default ~0.22)
    grain: f32,          // subtle film grain (default ~0.04)
    scene_alpha: f32,    // transition alpha multiplier
}

@group(0) @binding(0) var<uniform> u: PostUniforms;
@group(0) @binding(1) var bg_tex: texture_2d<f32>;
@group(0) @binding(2) var fg_tex: texture_2d<f32>;
@group(0) @binding(3) var glow_tex: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: VsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

// --- Separable Gaussian blur for glow_tex (matches Pixi BlurFilter strength ~3.5) ---
struct BlurUniforms {
    texel_dir: vec2<f32>,
    radius: f32,
    _pad: f32,
}

@group(0) @binding(0) var<uniform> bu: BlurUniforms;
@group(0) @binding(1) var blur_src: texture_2d<f32>;
@group(0) @binding(2) var blur_samp: sampler;

@fragment
fn fs_blur(in: VsOut) -> @location(0) vec4<f32> {
    let weights = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);
    var acc = textureSample(blur_src, blur_samp, in.uv) * weights[0];
    for (var i = 1; i < 5; i = i + 1) {
        let off = bu.texel_dir * (f32(i) * bu.radius);
        acc = acc + textureSample(blur_src, blur_samp, clamp(in.uv + off, vec2<f32>(0.0), vec2<f32>(1.0))) * weights[i];
        acc = acc + textureSample(blur_src, blur_samp, clamp(in.uv - off, vec2<f32>(0.0), vec2<f32>(1.0))) * weights[i];
    }
    return acc;
}

fn hash21(v: vec2<f32>) -> f32 {
    return fract(sin(dot(v, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn sample_fg_inside(uv: vec2<f32>) -> vec4<f32> {
    if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) {
        return vec4<f32>(0.0);
    }
    return textureSample(fg_tex, samp, uv);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let bg = textureSample(bg_tex, samp, in.uv).rgb;

    // 1. Official sonnet-mono-glitch horizontal band tear (14 coarse + 58 fine bands)
    var uv = in.uv;
    var tear_boost = 1.0;
    if (u.glitch_amount > 0.005) {
        let coarse_band = floor(uv.y * 14.0);
        let fine_band = floor(uv.y * 58.0);
        let coarse_noise = hash21(vec2<f32>(coarse_band, u.glitch_seed));
        let fine_noise = hash21(vec2<f32>(fine_band + 41.0, u.glitch_seed * 1.37));
        let coarse_gate = step(0.58, coarse_noise);
        let fine_gate = step(0.88, fine_noise);
        let coarse_shift = (hash21(vec2<f32>(coarse_band + 17.0, u.glitch_seed)) * 2.0 - 1.0) * coarse_gate * u.glitch_amount * 0.1;
        let fine_shift = (hash21(vec2<f32>(fine_band + 73.0, u.glitch_seed)) * 2.0 - 1.0) * fine_gate * u.glitch_amount * 0.037;
        uv.x = clamp(uv.x + coarse_shift + fine_shift, 0.0, 1.0);
        let tear = (coarse_gate * (coarse_noise - 0.58) + fine_gate * 0.12) * u.glitch_amount;
        tear_boost = 1.0 + tear * 0.42;
    }

    // 2. Official sonnet-lens-distortion + radial RGB dispersion with neutral thin-line core protection
    var centered = uv - vec2<f32>(0.5, 0.5);
    centered.x = centered.x * aspect;
    let r2 = dot(centered, centered);
    let curvature = u.distortion * 0.32;
    let radial_scale = 1.0 - curvature * r2 + curvature * 0.16 * r2 * r2;
    var lens_c = centered * radial_scale;
    lens_c.x = lens_c.x / aspect;
    let lens_uv = lens_c + vec2<f32>(0.5, 0.5);

    let radius = sqrt(r2);
    let radial_dir = select(vec2<f32>(0.0), centered / radius, radius > 0.0001);
    let edge_weight = smoothstep(0.12, 0.9, radius);
    var disp = radial_dir * u.dispersion * 0.012 * edge_weight;
    disp.x = disp.x / aspect;

    let fg_center = sample_fg_inside(lens_uv);
    let fg_red = sample_fg_inside(lens_uv + disp);
    let fg_blue = sample_fg_inside(lens_uv - disp);

    let fg_alpha = max(fg_center.a, max(fg_red.a, fg_blue.a));
    let core_weight = 0.84 - clamp(u.dispersion, 0.0, 1.0) * 0.18;
    let core = fg_center.rgb * core_weight;
    let separated = vec3<f32>(fg_red.r, fg_center.g, fg_blue.b);
    var fg_rgb = max(core, separated) * tear_boost;

    // 3. Official glowLayer (Screen blend mode) + fast-blur transition blend
    let glow = textureSample(glow_tex, samp, clamp(lens_uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let blur_mix = clamp(u.blur_amount / 14.0, 0.0, 1.0);
    fg_rgb = mix(fg_rgb, glow.rgb, blur_mix * 0.85);
    let eff_alpha = clamp(mix(fg_alpha, glow.a, blur_mix * 0.6) * u.scene_alpha, 0.0, 1.0);

    // Composite premultiplied foreground over shared background, then Screen-add glow
    var col = bg * (1.0 - eff_alpha) + fg_rgb * u.scene_alpha;
    let glow_add = clamp(glow.rgb * u.glow_alpha * u.scene_alpha, vec3<f32>(0.0), vec3<f32>(1.0));
    col = 1.0 - (1.0 - clamp(col, vec3<f32>(0.0), vec3<f32>(1.0))) * (1.0 - glow_add);

    // 4. Official sonnet-print-vignette
    if (u.vignette > 0.001) {
        var vc = in.uv - vec2<f32>(0.5, 0.5);
        vc.x = vc.x * aspect;
        let vig = clamp(smoothstep(0.52, 1.08, length(vc)) * u.vignette * 0.6, 0.0, 1.0);
        col = mix(col, vec3<f32>(0.0), vig);
    }

    // 5. Subtle film grain
    if (u.grain > 0.001) {
        let g = (hash21(floor(in.uv * u.resolution) + vec2<f32>(fract(u.time * 13.7) * 97.0, 19.3)) - 0.5) * u.grain;
        col = clamp(col + vec3<f32>(g), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return vec4<f32>(col, 1.0);
}
