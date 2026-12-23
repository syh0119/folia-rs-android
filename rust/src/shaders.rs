pub const QUAD_WGSL: &str = r#"
struct QuadUniforms {
    screen_size: vec4<f32>, // width, height, 1/width, 1/height
    clip_rect: vec4<f32>,   // min_y, max_y, top_fade_px, bottom_fade_px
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
    @location(6) screen_pos: vec2<f32>,
    @location(7) uv01: vec2<f32>,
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
    var p_local = c_pt * inst.half_size;
    if (i32(inst.params.y + 0.5) == 0 && inst.params.z != 0.0) {
        p_local.x -= p_local.y * inst.params.z;
    }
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
    out.screen_pos = screen_pos;
    out.uv01 = uv01;
    return out;
}

fn erfc_edge(d: f32) -> f32 {
    let x = abs(d * 0.70710678);
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let poly = t * (0.2548296 + t * (-0.2844967 + t * (1.421414 + t * (-1.453152 + t * 1.061405))));
    let erfc = poly * exp(-x * x);
    return select(1.0 - erfc * 0.5, erfc * 0.5, d >= 0.0);
}

fn chorus_radial_alpha(r: f32) -> f32 {
    if (r >= 1.0) { return 0.0; }
    if (r <= 0.15) { return mix(0.14, 0.12, r / 0.15); }
    if (r <= 0.35) { return mix(0.12, 0.085, (r - 0.15) / 0.20); }
    if (r <= 0.55) { return mix(0.085, 0.05, (r - 0.35) / 0.20); }
    if (r <= 0.72) { return mix(0.05, 0.022, (r - 0.55) / 0.17); }
    if (r <= 0.87) { return mix(0.022, 0.007, (r - 0.72) / 0.15); }
    return mix(0.007, 0.0, (r - 0.87) / 0.13);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = i32(in.params.y + 0.5);
    var alpha = in.color.a;

    if (u.clip_rect.y < 5.0e5) {
        let sy = in.screen_pos.y;
        if (sy <= u.clip_rect.x || sy >= u.clip_rect.y) {
            discard;
        }
        if (u.clip_rect.z > 0.0) {
            alpha *= clamp((sy - u.clip_rect.x) / u.clip_rect.z, 0.0, 1.0);
        }
        if (u.clip_rect.w > 0.0) {
            alpha *= clamp((u.clip_rect.y - sy) / u.clip_rect.w, 0.0, 1.0);
        }
    }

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
    } else if (kind == 6) {
        // Exact CSS radial-gradient(ellipse farthest-corner at center, transparent 0%, #000 100%)
        let p = in.local / max(in.half_size, vec2<f32>(1.0));
        let t = clamp(length(p) * 0.70710678, 0.0, 1.0);
        alpha *= t;
    } else if (kind == 7) {
        // Linear-gradient 90deg: transparent 0%, solid 20%..80%, transparent 100% (Claddagh axis)
        let grad_x = clamp(in.uv.x / 0.2, 0.0, 1.0) * clamp((1.0 - in.uv.x) / 0.2, 0.0, 1.0);
        let edge_y = 1.0 - smoothstep(-0.7, 0.7, abs(in.local.y) - in.half_size.y);
        alpha *= grad_x * edge_y;
    } else if (kind == 8) {
        // MonetWordSweep: glyph coverage multiplied by horizontal soft-front gradient in glyph-local x
        let cov = textureSampleLevel(glyph_tex, glyph_samp, in.uv, 0.0).r;
        let solid = in.params.z;
        let front = in.params.w;
        let x = in.uv01.x;
        var sweep_m = 0.0;
        if (x <= solid) {
            sweep_m = 1.0;
        } else if (x < front) {
            let feather = mix(solid, front, 0.45);
            if (x <= feather) {
                sweep_m = mix(1.0, 0.92, clamp((x - solid) / max(feather - solid, 1e-4), 0.0, 1.0));
            } else {
                sweep_m = mix(0.92, 0.0, clamp((x - feather) / max(front - feather, 1e-4), 0.0, 1.0));
            }
        }
        alpha *= cov * sweep_m;
    } else if (kind == 9) {
        // Linear-gradient rounded rect: uv_rect = [start_mul, end_mul, radius_px, horizontal_flag]
        let radius = in.uv_rect.z;
        let q = abs(in.local) - (in.half_size - vec2<f32>(radius));
        let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
        let edge = 1.0 - smoothstep(-0.7, 0.8, d);
        let t = select(in.uv01.y, in.uv01.x, in.uv_rect.w >= 0.5);
        alpha *= edge * mix(in.uv_rect.x, in.uv_rect.y, clamp(t, 0.0, 1.0));
    } else if (kind == 10) {
        if (in.uv_rect.w >= 0.5) {
            // Monet chorus radial ellipse glow with exact 7-stop falloff
            let p = in.local / max(in.half_size, vec2<f32>(1.0));
            alpha *= chorus_radial_alpha(length(p));
        } else {
            // Analytical Gaussian box-shadow: uv_rect = [corner_radius, sigma, pad_reach, 0.0]
            let radius = in.uv_rect.x;
            let sigma = max(in.uv_rect.y, 0.5);
            let box_half = max(in.half_size - vec2<f32>(in.uv_rect.z), vec2<f32>(1.0));
            let q = abs(in.local) - (box_half - vec2<f32>(radius));
            let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
            alpha *= erfc_edge(d / sigma);
        }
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
