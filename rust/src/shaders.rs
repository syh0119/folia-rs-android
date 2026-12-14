pub const SONNET_BG_WGSL: &str = r#"
struct SonnetBgUniforms {
    resolution: vec4<f32>, // width, height, time, audio_power
    colors: array<vec4<f32>, 5>,
    params: vec4<f32>,     // distortion, swirl, grain_mixer, grain_overlay
};

@group(0) @binding(0)
var<uniform> u: SonnetBgUniforms;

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

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn value_noise(st: vec2<f32>) -> f32 {
    let i = floor(st);
    let f = fract(st);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    let k = f * f * (3.0 - 2.0 * f);
    return mix(mix(a, b, k.x), mix(c, d, k.x), k.y);
}

fn rotate2d(v: vec2<f32>, a: f32) -> vec2<f32> {
    let s = sin(a);
    let c = cos(a);
    return vec2<f32>(v.x * c - v.y * s, v.x * s + v.y * c);
}

fn control_pos(i: i32, t: f32) -> vec2<f32> {
    let fi = f32(i);
    let a = fi * 0.37;
    let b = 0.6 + fract(fi / 3.0) * 0.9;
    let c = 0.8 + fract((fi + 1.0) / 4.0);
    return vec2<f32>(0.5 + 0.45 * sin(t * b + a), 0.5 + 0.45 * cos(t * c + a * 1.5));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    var obj_uv = (in.uv - 0.5) * vec2<f32>(aspect * 0.72, 0.72) + 0.5;
    let grain_uv = in.uv * u.resolution.xy * 0.65;
    let grain = value_noise(grain_uv);
    let mixer_grain = 0.35 * u.params.z * (grain - 0.5);

    let t = 0.32 * (u.resolution.z + 41.5);
    let radius = smoothstep(0.0, 1.0, length(obj_uv - 0.5));
    let center = 1.0 - radius;
    let dist_amt = u.params.x * (1.0 + u.resolution.w * 0.12);
    for (var i = 1; i <= 2; i = i + 1) {
        let fi = f32(i);
        obj_uv.x += dist_amt * center / fi * sin(t + fi * 0.4 * smoothstep(0.0, 1.0, obj_uv.y)) * cos(0.2 * t + fi * 2.4 * smoothstep(0.0, 1.0, obj_uv.y));
        obj_uv.y += dist_amt * center / fi * cos(t + fi * 2.0 * smoothstep(0.0, 1.0, obj_uv.x));
    }

    var uv_rot = obj_uv - 0.5;
    uv_rot = rotate2d(uv_rot, -3.0 * u.params.y * radius) + 0.5;

    var color = vec3<f32>(0.0);
    var total_weight = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        let pos = control_pos(i, t) + mixer_grain;
        let d = pow(length(uv_rot - pos), 3.2);
        let w = 1.0 / (d + 0.0025);
        color += u.colors[i].rgb * w;
        total_weight += w;
    }
    color /= max(total_weight, 1e-4);

    // Smooth Midnight Latent atmospheric canvas with micro-dither (zero blocky checkerboard)
    let micro_dither = (hash21(in.pos.xy) - 0.5) / 255.0;
    color += micro_dither;

    // Subtle dark stage vignette into #09090b
    let vig_d = length((in.uv - 0.5) * vec2<f32>(1.02, 0.92));
    color = mix(color, vec3<f32>(0.025, 0.025, 0.035), smoothstep(0.45, 1.22, vig_d) * 0.42);

    return vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

pub const LUMIERE_BG_WGSL: &str = r#"
struct LumiereBgUniforms {
    beam_a: array<vec4<f32>, 8>, // ox, oy, dx, dy
    beam_b: array<vec4<f32>, 8>, // halfWidth, tanSpread, softness, length
    beam_c: array<vec4<f32>, 8>, // intensity, streaks, streakFreq, streakPhase
    beam_d: array<vec4<f32>, 8>, // r, g, b, core
    beam_e: array<vec4<f32>, 8>, // gobo: pattern, frequency, duty, phase
    beam_f: array<vec4<f32>, 8>, // spectrum, reach, 0, 0
    frame: vec4<f32>,            // width, height, time, beamCount
    fog_a: vec4<f32>,            // density, tyndallBase, scale, warp
    fog_b: vec4<f32>,            // driftX, driftY, ambient, octaves
    fog_color: vec4<f32>,        // rgb, 0
    glare: vec4<f32>,            // x, y, radius, intensity
    glare_b: vec4<f32>,          // streak, 0, 0, 0
    glare_color: vec4<f32>,      // rgb, 0
    dark: vec4<f32>,             // premul rgb, alpha
    caustic: vec4<f32>,          // scale, speed, inBeam, enabled
    caustic_floor: vec4<f32>,    // cx, cy, rx, ry
    caustic_b: vec4<f32>,        // floorStrength, 0, 0, 0
    wave: vec4<f32>,             // mode, freq, speed, strength
    wave_b: vec4<f32>,           // cx, cy, radius, separation
    shield: vec4<f32>,           // cx, cy, rx, ry
    shield_b: vec4<f32>,         // textShield, 0, 0, 0
    camera: vec4<f32>,           // cam_x, cam_y, scale, rotation (from Techuouo520/Folia-rust light_field.wgsl)
};

@group(0) @binding(0)
var<uniform> u: LumiereBgUniforms;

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

fn hash11(x: f32) -> f32 {
    var p = fract(x * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn value_noise1(x: f32) -> f32 {
    let i = floor(x);
    let f = x - i;
    let k = f * f * (3.0 - 2.0 * f);
    return mix(hash11(i), hash11(i + 1.0), k);
}

fn value_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let k = f * f * (3.0 - 2.0 * f);
    let a = hash12(i);
    let b = hash12(i + vec2<f32>(1.0, 0.0));
    let c = hash12(i + vec2<f32>(0.0, 1.0));
    let d = hash12(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, k.x), mix(c, d, k.x), k.y);
}

fn fbm(p_in: vec2<f32>, octaves: f32) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    var norm = 0.0;
    let rot = mat2x2<f32>(vec2<f32>(0.8, -0.6), vec2<f32>(0.6, 0.8));
    for (var i = 0; i < 6; i = i + 1) {
        if (f32(i) >= octaves) { break; }
        sum += amp * value_noise2(p);
        norm += amp;
        p = rot * p * 2.03 + vec2<f32>(17.1, 9.2);
        amp *= 0.5;
    }
    return sum / max(norm, 1e-4);
}

fn fog(p: vec2<f32>, t: f32) -> f32 {
    let drift = u.fog_b.xy * t;
    let q = (p - drift) * u.fog_a.z;
    let w = vec2<f32>(
        fbm(q + vec2<f32>(0.0, t * 0.07), 3.0),
        fbm(q + vec2<f32>(5.2, 1.3) - vec2<f32>(t * 0.05, 0.0), 3.0)
    );
    let n = fbm(q + u.fog_a.w * (w - 0.5) * 2.0, u.fog_b.w);
    return smoothstep(0.28, 0.82, n);
}

fn band_fn(x: f32, duty: f32) -> f32 {
    let f = fract(x);
    return min(1.0, 1.0 - smoothstep(duty - 0.06, duty + 0.06, f) + smoothstep(0.94, 1.0, f));
}

fn gobo_pattern(E: vec4<f32>, gu: f32, gv: f32) -> f32 {
    let pattern = E.x;
    if (pattern < 1.5) { return band_fn(gu * E.y * 0.5 + E.w, E.z); }
    if (pattern < 2.5) { return smoothstep(E.z * 0.5, E.z * 0.5 + 0.08, abs(gu)); }
    if (pattern < 3.5) {
        return band_fn(gu * E.y * 0.5 + gv * E.y * 0.8 + E.w, E.z)
            * band_fn(gu * E.y * 0.5 - gv * E.y * 0.8 - E.w, E.z);
    }
    return smoothstep(E.z - 0.12, E.z + 0.12, value_noise2(vec2<f32>(gu * E.y, gv * E.y * 0.6 + E.w)));
}

fn gobo_mask(E: vec4<f32>, gu: f32, gv: f32) -> f32 {
    if (E.x < 0.5) { return 1.0; }
    return 0.12 + 0.88 * gobo_pattern(E, gu, gv);
}

fn beam_mask(A: vec4<f32>, B: vec4<f32>, C: vec4<f32>, core_amt: f32, E: vec4<f32>, reach: f32, p: vec2<f32>) -> vec2<f32> {
    let d = p - A.xy;
    let along = dot(d, A.zw);
    if (along <= 0.0) { return vec2<f32>(0.0); }
    let signed_perp = d.x * -A.w + d.y * A.z;
    let half_w = abs(B.x + along * B.y) + 1e-4;
    let s = abs(signed_perp) / half_w;
    let edge = smoothstep(1.0, 1.0 - max(B.z, 0.02), s);
    if (edge <= 0.0) { return vec2<f32>(0.0); }
    let signed_s = s * sign(signed_perp);
    let streak = 1.0 - C.y + C.y * value_noise1(signed_s * C.z + C.w);
    let core = 1.0 - core_amt + core_amt * (1.0 - s * s);
    let falloff = exp(-along / max(B.w, 0.001));
    let reach_mask = select(1.0, 1.0 - smoothstep(reach - max(0.04, half_w * 2.5), reach, along), reach > 0.0);
    let start_m = smoothstep(0.0, abs(B.x) * 2.0 + 0.01, along);
    return vec2<f32>(edge * streak * core * falloff * gobo_mask(E, signed_s, along) * reach_mask * start_m * C.x, signed_s);
}

fn spectrum_color(su: f32) -> vec3<f32> {
    let h = clamp(0.5 + 0.5 * su, 0.0, 1.0) * 0.8;
    let k = clamp(abs(fract(vec3<f32>(h) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(vec3<f32>(1.0), k, 0.85);
}

fn caustic_field(p: vec2<f32>, t: f32) -> f32 {
    let q = p * u.caustic.x * 6.2831853 - 250.0;
    var i = q;
    var c = 1.0;
    let inten = 0.005;
    for (var n = 0; n < 4; n = n + 1) {
        let tt = t * (1.0 - 3.5 / f32(n + 1));
        i = q + vec2<f32>(cos(tt - i.x) + sin(tt + i.y), sin(tt - i.y) + cos(tt + i.x));
        c += 1.0 / max(length(vec2<f32>(q.x / (sin(i.x + tt) / inten), q.y / (cos(i.y + tt) / inten))), 1e-4);
    }
    c /= 4.0;
    c = 1.17 - pow(max(c, 0.0), 1.4);
    return clamp(pow(abs(c), 8.0), 0.0, 3.0);
}

fn wave_pattern(p: vec2<f32>, t: f32) -> f32 {
    let d = p - u.wave_b.xy;
    let radius = max(u.wave_b.z, 1e-3);
    let r = length(d) / radius;
    var mask = smoothstep(1.0, 0.55, r);
    let mode = u.wave.x;
    let f = u.wave.y;
    let phase = t * u.wave.z;
    var v = 0.0;
    if (mode < 1.5) {
        v = 0.5 + 0.5 * cos(r * r * f * 6.0 - phase);
    } else if (mode < 2.5) {
        let x = d.x / radius;
        let y = d.y / radius;
        let xc = x * (1.0 + 0.35 * y * y);
        v = pow(cos(xc * f * 3.0 - phase * 0.3), 2.0) * exp(-xc * xc * 2.5);
        mask = smoothstep(1.0, 0.25, length(vec2<f32>(x * 0.85, y * 1.5)));
    } else if (mode < 3.5) {
        let s1 = vec2<f32>(-u.wave_b.w * 0.5, 0.0);
        let d1 = length(d - s1);
        let d2 = length(d + s1);
        v = (0.5 + 0.5 * cos((d1 - d2) * f * 20.0)) * (0.5 + 0.5 * cos((d1 + d2) * f * 6.0 - phase));
    } else {
        let x = r * f * 4.0 + 1e-3;
        let sc = sin(x) / x;
        v = min(sc * sc * 4.0, 1.5);
    }
    let q = (p - u.shield.xy) / max(u.shield.zw, vec2<f32>(1e-3));
    let shield = 1.0 - u.shield_b.x * smoothstep(1.0, 0.35, length(q));
    return v * mask * shield * u.wave.w;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let H = max(u.frame.y, 1.0);
    let t = u.frame.z;
    let px = in.uv * u.frame.xy;
    let pivot = u.frame.xy * 0.5;
    let cam = u.camera;
    let rel = px - cam.xy;
    let scale = max(cam.z, 1e-3);
    let co = cos(cam.w);
    let si = sin(cam.w);
    let stage = pivot + vec2<f32>(co * rel.x + si * rel.y, -si * rel.x + co * rel.y) / scale;
    let p = stage / H;

    let density = fog(p, t);
    let tyndall = u.fog_a.y + (1.0 - u.fog_a.y) * density * u.fog_a.x;

    let caustic_on = u.caustic.w > 0.5;
    let c_val = select(0.0, caustic_field(p, t * u.caustic.y + 23.0), caustic_on);
    let caustic_lift = mix(1.0, 0.25 + 1.5 * c_val, select(0.0, u.caustic.z, caustic_on));

    var light = vec3<f32>(0.0);
    let count = i32(u.frame.w + 0.5);
    for (var i = 0; i < 8; i = i + 1) {
        if (i >= count) { break; }
        let D = u.beam_d[i];
        let m = beam_mask(u.beam_a[i], u.beam_b[i], u.beam_c[i], D.w, u.beam_e[i], u.beam_f[i].y, p);
        var col = D.rgb;
        let spec = u.beam_f[i].x;
        if (spec > 0.0) {
            col = mix(col, spectrum_color(m.y) * max(max(col.r, col.g), col.b), spec);
        }
        light += col * m.x;
    }
    light *= tyndall * caustic_lift;

    if (caustic_on && u.caustic_b.x > 0.0) {
        let e = (p - u.caustic_floor.xy) / max(u.caustic_floor.zw, vec2<f32>(1e-3));
        light += u.fog_color.rgb * c_val * u.caustic_b.x * smoothstep(1.0, 0.6, length(e));
    }

    if (u.wave.x > 0.5) {
        light += u.fog_color.rgb * wave_pattern(p, t);
    }

    light += u.fog_color.rgb * density * u.fog_b.z;

    if (u.glare.w > 0.0) {
        let g = p - u.glare.xy;
        let r = max(u.glare.z, 1e-3);
        let dist = length(g);
        let glare = exp(-dist / r) * 0.55 + exp(-(dist * dist) / (r * r * 0.03));
        let streak = exp(-abs(g.y) / (r * 0.035)) * exp(-abs(g.x) / (r * 7.0)) * u.glare_b.x;
        light += u.glare_color.rgb * (glare + streak) * u.glare.w;
    }

    // Hue-preserving compression + slight HDR headroom for Bloom
    let peak = max(max(light.r, light.g), light.b);
    let mapped = 1.0 - exp(-peak);
    var c = select(vec3<f32>(0.0), light / peak * mapped, peak > 1e-5);
    c = mix(c, vec3<f32>(mapped), 0.28 * mapped * mapped * mapped);
    // Keep subtle HDR excess above 1.0 for glare core so Bloom catches it
    c += max(light - 1.35, vec3<f32>(0.0)) * 0.22;
    c += (hash12(in.pos.xy) - 0.5) / 255.0;
    c = max(c, vec3<f32>(0.0));
    let a = clamp(max(max(c.r, c.g), c.b), 0.0, 1.0);

    let rgb = c + u.dark.rgb * (1.0 - a);
    return vec4<f32>(rgb, 1.0);
}
"#;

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
        // Glyph atlas R8 coverage (explicit lod 0.0 for non-uniform control flow)
        let cov = textureSampleLevel(glyph_tex, glyph_samp, in.uv, 0.0).r;
        alpha *= cov;
    } else if (kind == 1) {
        // Rounded rect / filled or stroked box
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
        // Ring / Arc: uv_rect = (ring_width_px, start_angle, sweep_angle, dash_freq)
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
        // Soft bokeh circle
        let r = length(in.local) / max(min(in.half_size.x, in.half_size.y), 1.0);
        let soft = clamp(in.params.z, 0.05, 0.95);
        let disc = 1.0 - smoothstep(1.0 - soft, 1.0, r);
        let rim = smoothstep(0.55, 0.88, r) * (1.0 - smoothstep(0.88, 1.0, r)) * in.params.w;
        alpha *= clamp(disc * 0.82 + rim * 0.55, 0.0, 1.0);
    } else if (kind == 4) {
        // 4-point star sparkle
        let p = in.local / max(in.half_size, vec2<f32>(1.0));
        let dist = length(p);
        let core = exp(-dist * dist * 16.0);
        let rays = exp(-abs(p.x) * 14.0) * exp(-abs(p.y) * 2.4)
                 + exp(-abs(p.y) * 14.0) * exp(-abs(p.x) * 2.4);
        let mask = clamp((core + rays * 0.85) * (1.0 - smoothstep(0.75, 1.0, dist)), 0.0, 1.0);
        alpha *= mask;
    } else if (kind == 5) {
        // Capsule / crisp anti-aliased hairline segment along local X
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

pub const POST_SONNET_WGSL: &str = r#"
struct PostSonnetUniforms {
    resolution: vec4<f32>, // width, height, distortion, dispersion
    effects: vec4<f32>,    // grain, vignette, glitch_amount, glitch_seed
};

@group(0) @binding(0) var<uniform> u: PostSonnetUniforms;
@group(0) @binding(1) var scene_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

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

fn hash21(value: vec2<f32>) -> f32 {
    return fract(sin(dot(value, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn dot_screen(frag_coord: vec2<f32>, angle: f32, value: f32, cell_size: f32, edge: f32) -> f32 {
    let c = cos(angle);
    let s = sin(angle);
    let rot = vec2<f32>(c * frag_coord.x - s * frag_coord.y, s * frag_coord.x + c * frag_coord.y);
    let dist = length(fract(rot / cell_size) - 0.5) * cell_size;
    let radius = sqrt(clamp(value, 0.0, 1.0)) * cell_size * 0.62;
    return 1.0 - smoothstep(radius - edge, radius + edge, dist);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    var uv = in.uv;

    // 1. Exact original mono-glitch horizontal tear bands (14 coarse / 58 fine)
    let glitch_amt = u.effects.z;
    var tear_bright = 0.0;
    if (glitch_amt > 0.005) {
        let seed = u.effects.w;
        let coarse_band = floor(uv.y * 14.0);
        let fine_band = floor(uv.y * 58.0);
        let coarse_noise = hash21(vec2<f32>(coarse_band, seed));
        let fine_noise = hash21(vec2<f32>(fine_band + 41.0, seed * 1.37));
        let coarse_gate = step(0.58, coarse_noise);
        let fine_gate = step(0.88, fine_noise);
        let coarse_shift = (hash21(vec2<f32>(coarse_band + 17.0, seed)) * 2.0 - 1.0) * coarse_gate * glitch_amt * 0.10;
        let fine_shift = (hash21(vec2<f32>(fine_band + 73.0, seed)) * 2.0 - 1.0) * fine_gate * glitch_amt * 0.037;
        uv.x = clamp(uv.x + coarse_shift + fine_shift, 0.001, 0.999);
        tear_bright = (coarse_gate * (coarse_noise - 0.58) + fine_gate * 0.12) * glitch_amt;
    }

    // 2. Exact original barrel lens + radial chromatic dispersion with neutral core fallback
    var centered = uv - 0.5;
    centered.x *= aspect;
    let r2 = dot(centered, centered);
    let curvature = u.resolution.z * 0.32;
    let radial_scale = 1.0 - curvature * r2 + curvature * 0.16 * r2 * r2;
    var lens_c = centered * radial_scale;
    lens_c.x /= aspect;
    let lens_uv = clamp(lens_c + 0.5, vec2<f32>(0.001), vec2<f32>(0.999));

    let radius = sqrt(r2);
    let radial_dir = select(vec2<f32>(0.0), centered / radius, radius > 0.0001);
    let edge_weight = smoothstep(0.12, 0.90, radius);
    var disp = radial_dir * u.resolution.w * 0.012 * edge_weight;
    disp.x /= aspect;
    // Plus subtle 25-degree diagonal RGB split (0.9063, 0.4226)
    let diag = vec2<f32>(0.9063, 0.4226) * u.resolution.w * 2.2 / max(u.resolution.xy, vec2<f32>(1.0));
    let total_disp = disp + diag;

    let center_c = textureSample(scene_tex, samp, lens_uv).rgb;
    let red_c = textureSample(scene_tex, samp, clamp(lens_uv + total_disp, vec2<f32>(0.0), vec2<f32>(1.0))).r;
    let blue_c = textureSample(scene_tex, samp, clamp(lens_uv - total_disp, vec2<f32>(0.0), vec2<f32>(1.0))).b;

    let core_w = 0.84 - clamp(u.resolution.w, 0.0, 1.0) * 0.18;
    let separated = vec3<f32>(red_c, center_c.g, blue_c);
    var col = max(center_c * core_w, separated);
    col *= 1.0 + tear_bright * 0.42;

    // 3. Subtle CMYK/RGB halftone dot screen (15/75/0 deg) + film grain
    let density = max(u.resolution.x / 900.0, 1.0);
    let css_coord = in.pos.xy / density;
    let ht_amt = clamp(u.effects.x * 0.55, 0.0, 0.14);
    if (ht_amt > 0.005) {
        let edge = 1.2 / density;
        let screened = vec3<f32>(
            dot_screen(css_coord, 0.2617994, col.r, 5.0, edge),
            dot_screen(css_coord, 1.3089969, col.g, 5.0, edge),
            dot_screen(css_coord, 0.0,       col.b, 5.0, edge)
        );
        col = mix(col, screened, ht_amt);
    }
    let g = (hash21(in.pos.xy + vec2<f32>(u.effects.w * 7.1, 13.7)) - 0.5) * u.effects.x * 0.45;
    col += g;

    // 4. Exact original viewport vignette
    let vig = clamp(smoothstep(0.52, 1.08, radius) * u.effects.y * 0.60, 0.0, 0.72);
    col = mix(col, vec3<f32>(0.02, 0.02, 0.03), vig);

    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;
