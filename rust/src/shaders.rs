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
    @location(4) params: vec4<f32>, // rot, kind, softness, extra
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) half_size: vec2<f32>,
    @location(4) color: vec4<f32>,
    @location(5) params: vec4<f32>,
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
    out.local = p_local;
    out.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, uv01);
    out.uv_rect = inst.uv_rect;
    out.half_size = inst.half_size;
    out.color = inst.color;
    out.params = inst.params;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = i32(in.params.y + 0.5);
    var alpha = in.color.a;

    if (kind == 0) {
        let cov = textureSampleLevel(glyph_tex, glyph_samp, in.uv, 0.0).r;
        alpha *= cov;
    } else if (kind == 1) {
        let radius = in.uv_rect.x;
        let stroke_w = in.uv_rect.y;
        let q = abs(in.local) - (in.half_size - vec2<f32>(radius));
        let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
        if (stroke_w > 0.0) {
            let sd = abs(d + stroke_w * 0.5) - stroke_w * 0.5;
            alpha *= 1.0 - smoothstep(-0.7, 0.8, sd);
        } else {
            alpha *= 1.0 - smoothstep(-0.7, 0.8, d);
        }
    } else if (kind == 2) {
        let r = length(in.local);
        let max_r = min(in.half_size.x, in.half_size.y) - 1.5;
        let w = max(in.uv_rect.x, 1.0);
        let d_ring = abs(r - (max_r - w * 0.5)) - w * 0.5;
        var mask = 1.0 - smoothstep(-0.8, 0.9, d_ring);
        let sweep = in.uv_rect.z;
        if (sweep < 6.27) {
            var ang = atan2(in.local.y, in.local.x) - in.uv_rect.y;
            ang = ang - floor(ang / 6.2831853) * 6.2831853;
            mask *= smoothstep(-0.04, 0.02, ang) * (1.0 - smoothstep(sweep - 0.02, sweep + 0.04, ang));
        }
        let dash = in.uv_rect.w;
        if (dash > 0.5) {
            let ang = atan2(in.local.y, in.local.x);
            let seg_f = fract(ang / 6.2831853 * dash);
            mask *= smoothstep(0.02, 0.08, seg_f) * (1.0 - smoothstep(0.45, 0.52, seg_f));
        }
        alpha *= mask;
    } else if (kind == 3) {
        let r = length(in.local) / max(min(in.half_size.x, in.half_size.y), 1.0);
        let soft = clamp(in.params.z, 0.05, 0.95);
        let disc = 1.0 - smoothstep(1.0 - soft, 1.0, r);
        let rim = smoothstep(0.55, 0.88, r) * (1.0 - smoothstep(0.88, 1.0, r)) * in.params.w;
        alpha *= clamp(disc * 0.82 + rim * 0.55, 0.0, 1.0);
    } else if (kind == 4) {
        let p = in.local / max(in.half_size, vec2<f32>(1.0));
        let dist = length(p);
        let core = exp(-dist * dist * 16.0);
        let rays = exp(-abs(p.x) * 14.0) * exp(-abs(p.y) * 2.4)
                 + exp(-abs(p.y) * 14.0) * exp(-abs(p.x) * 2.4);
        let mask = clamp((core + rays * 0.85) * (1.0 - smoothstep(0.75, 1.0, dist)), 0.0, 1.0);
        alpha *= mask;
    } else if (kind == 5) {
        let r = max(in.half_size.y, 0.5);
        let dx = max(abs(in.local.x) - max(in.half_size.x - r, 0.0), 0.0);
        let d = length(vec2<f32>(dx, in.local.y)) - r * 0.72;
        alpha *= 1.0 - smoothstep(-0.65, 0.65, d);
    }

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
