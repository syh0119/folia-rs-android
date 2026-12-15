pub const QUAD_WGSL: &str = r#"
struct QuadUniforms {
    screen_size: vec4<f32>, // width, height, 1/width, 1/height
};

@group(0) @binding(0)
var<uniform> u: QuadUniforms;
@group(0) @binding(1)
var glyph_tex: texture_2d<f32>;
@group(0) @binding(2)
var glyph_samp: sampler;

struct InstanceIn {
    @location(0) center: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) params: vec4<f32>, // rotation, then three padding components
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(4) color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    inst: InstanceIn,
) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let c_pt = corners[vid];
    let p_local = c_pt * inst.half_size;
    let c = cos(inst.params.x);
    let s = sin(inst.params.x);
    let rotated = vec2<f32>(p_local.x * c - p_local.y * s, p_local.x * s + p_local.y * c);
    let screen_pos = inst.center + rotated;

    let ndc = vec2<f32>(
        screen_pos.x * u.screen_size.z * 2.0 - 1.0,
        1.0 - screen_pos.y * u.screen_size.w * 2.0
    );

    let uv01 = c_pt * 0.5 + 0.5;
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, uv01);
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let alpha = in.color.a * textureSampleLevel(glyph_tex, glyph_samp, in.uv, 0.0).r;

    if (alpha <= 0.001) {
        discard;
    }
    return vec4<f32>(in.color.rgb * alpha, alpha);
}
"#;

pub const BLOOM_DOWN_WGSL: &str = r#"
struct BloomDownUniforms {
    texel_size: vec4<f32>, // 1/w, 1/h, threshold, knee
    flags: vec4<f32>,      // is_prefilter (0/1), 0, 0, 0
};

@group(0) @binding(0) var<uniform> u: BloomDownUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>( 3.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = pts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.texel_size.xy;
    let uv = in.uv;
    var sum = textureSample(src_tex, src_samp, uv) * 4.0;
    sum += textureSample(src_tex, src_samp, uv - hp);
    sum += textureSample(src_tex, src_samp, uv + hp);
    sum += textureSample(src_tex, src_samp, uv + vec2<f32>(hp.x, -hp.y));
    sum += textureSample(src_tex, src_samp, uv - vec2<f32>(hp.x, -hp.y));
    var c = sum / 8.0;

    if (u.flags.x > 0.5) {
        let thr = u.texel_size.z;
        let knee = max(u.texel_size.w, 1e-4);
        let br = max(c.r, max(c.g, c.b));
        let soft = clamp(br - thr + knee, 0.0, 2.0 * knee);
        let soft_q = soft * soft / (4.0 * knee);
        let contrib = max(soft_q, br - thr) / max(br, 1e-4);
        c *= clamp(contrib, 0.0, 1.0);
    }
    return c;
}
"#;

pub const BLOOM_UP_WGSL: &str = r#"
struct BloomUpUniforms {
    params: vec4<f32>, // 1/src_w, 1/src_h, spread_weight, 0
};

@group(0) @binding(0) var<uniform> u: BloomUpUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var add_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>( 3.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = pts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.params.xy;
    let uv = in.uv;
    var sum = textureSample(src_tex, samp, uv + vec2<f32>(-hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, samp, uv + vec2<f32>(-hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, samp, uv + vec2<f32>(0.0, hp.y * 2.0));
    sum += textureSample(src_tex, samp, uv + vec2<f32>(hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, samp, uv + vec2<f32>(hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, samp, uv + vec2<f32>(hp.x, -hp.y)) * 2.0;
    sum += textureSample(src_tex, samp, uv + vec2<f32>(0.0, -hp.y * 2.0));
    sum += textureSample(src_tex, samp, uv + vec2<f32>(-hp.x, -hp.y)) * 2.0;
    let up = sum / 12.0;
    let same = textureSample(add_tex, samp, uv);
    return up + same * u.params.z;
}
"#;

pub const BLOOM_COMBINE_WGSL: &str = r#"
struct CombineUniforms {
    tint_strength: vec4<f32>, // r, g, b, strength
};

@group(0) @binding(0) var<uniform> u: CombineUniforms;
@group(0) @binding(1) var scene_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>( 3.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let p = pts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let base = textureSample(scene_tex, samp, in.uv);
    let glow = textureSample(bloom_tex, samp, in.uv) * u.tint_strength.w;
    let g = glow.rgb * u.tint_strength.rgb;
    var rgb = base.rgb + g * (1.0 - base.a * 0.5);
    let peak = max(max(rgb.r, rgb.g), rgb.b);
    if (peak > 1.0) {
        rgb = mix(rgb / peak, vec3<f32>(1.0), 0.20 * (1.0 - 1.0 / peak));
    }
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;
