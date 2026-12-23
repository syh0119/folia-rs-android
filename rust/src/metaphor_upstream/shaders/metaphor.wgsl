// Upstream Metaphor (隐喻) WGSL shaders ported 1:1 from `createMetaphorRuntime.js`
// (`Hn`/`Un` shapes MRT pass, `Bn`/`Vn` glyphs MRT pass, `Wn`/`Gn` halftone develop pass).

struct ShapeFrameUniform {
    view_proj: mat4x4<f32>,
    accent_time_wobble: vec4<f32>, // xyz = accent, w = wobble
    params: vec4<f32>,             // x = time (quantized 8Hz), yzw = unused
};

@group(0) @binding(0)
var<uniform> shape_u: ShapeFrameUniform;

struct ShapeVertIn {
    @location(0) pos: vec2<f32>,
    // Per-instance 40 bytes = 10 floats
    @location(1) i_pos: vec2<f32>,
    @location(2) i_scale: vec2<f32>,
    @location(3) i_rot_ink: vec2<f32>,   // x = rot, y = ink
    @location(4) i_tone_acc: vec2<f32>,  // x = tone, y = accent
    @location(5) i_kind_param: vec2<f32>, // x = shape_kind, y = param
};

struct ShapeVertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) world: vec2<f32>,
    @location(2) turn: vec2<f32>,
    @location(3) mix_v: vec3<f32>,
    @location(4) shape_kind: f32,
    @location(5) param: f32,
    @location(6) scale: vec2<f32>,
};

struct FieldOut {
    @location(0) field: vec4<f32>,
    @location(1) tint: vec4<f32>,
};

const SHAPE_MARGIN: f32 = 0.2;
const STROKE: f32 = 0.016;
const FRINGE: f32 = 0.11;

@vertex
fn vs_shape(in: ShapeVertIn) -> ShapeVertOut {
    var out: ShapeVertOut;
    let is_arc = in.i_kind_param.x > 2.5 && in.i_kind_param.x < 3.5;
    let scale = select(in.i_scale, vec2<f32>(in.i_scale.x), is_arc);
    let local = in.pos * (scale + SHAPE_MARGIN);
    let c = cos(in.i_rot_ink.x);
    let s = sin(in.i_rot_ink.x);
    let o = vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);
    let world = in.i_pos + o;
    out.clip = shape_u.view_proj * vec4<f32>(world, 0.0, 1.0);
    out.local = local;
    out.world = world;
    out.turn = vec2<f32>(c, s);
    out.mix_v = vec3<f32>(in.i_rot_ink.y, in.i_tone_acc.x, in.i_tone_acc.y);
    out.shape_kind = in.i_kind_param.x;
    out.param = in.i_kind_param.y;
    out.scale = in.i_scale;
    return out;
}

fn world_shake(w: vec2<f32>, t: f32, wobble: f32) -> vec2<f32> {
    let s0 = vec2<f32>(
        sin(w.y * 1.7 + t * 0.35) + sin(w.x * 0.9 - t * 0.2),
        sin(w.x * 1.3 - t * 0.3) + sin(w.y * 1.1 + t * 0.25),
    ) * 0.5;
    let s1 = 0.32 * vec2<f32>(
        sin(w.y * 7.1 + w.x * 2.3 + t * 0.6),
        sin(w.x * 6.3 - w.y * 1.9 - t * 0.5),
    );
    let s2 = 0.12 * vec2<f32>(
        sin(w.y * 37.0 + w.x * 17.0) + sin(w.x * 53.0),
        sin(w.x * 41.0 - w.y * 13.0) + sin(w.y * 59.0),
    );
    return (s0 + s1 + s2) * wobble;
}

@fragment
fn fs_shape(in: ShapeVertOut) -> FieldOut {
    var out: FieldOut;
    let shake = world_shake(in.world, shape_u.params.x, shape_u.accent_time_wobble.w);
    let L = in.local + vec2<f32>(
        shake.x * in.turn.x + shake.y * in.turn.y,
        shake.y * in.turn.x - shake.x * in.turn.y,
    );
    let accent_col = shape_u.accent_time_wobble.xyz;
    let inked = min(1.0, in.mix_v.x + in.mix_v.z);

    if (in.shape_kind < 0.5) {
        let q = L / max(in.scale, vec2<f32>(0.0001));
        let k = max(0.0, 1.0 - dot(q, q));
        let core = k * k * k * 1.45;
        let halo = k * k * 0.55;
        let acc_amt = core * in.mix_v.z;
        out.field = vec4<f32>(
            core * in.mix_v.x,
            k * k * in.mix_v.y * 0.6 + halo * (in.mix_v.x + in.mix_v.z),
            acc_amt,
            1.0,
        );
        out.tint = vec4<f32>(accent_col * acc_amt, acc_amt);
        return out;
    }

    if (in.shape_kind < 1.5) {
        let band = abs(length(L / max(in.scale, vec2<f32>(0.0001))) - 0.88);
        let core = 1.0 - smoothstep(0.012, 0.03, band);
        let halo = 1.0 - smoothstep(0.02, 0.12, band);
        let acc_amt = core * in.mix_v.z;
        out.field = vec4<f32>(
            core * in.mix_v.x,
            core * in.mix_v.y + halo * 0.35,
            acc_amt,
            1.0,
        );
        out.tint = vec4<f32>(accent_col * acc_amt, acc_amt);
        return out;
    }

    var d: f32 = 0.0;
    var reach: f32 = STROKE;
    var cut: f32 = 1.0;

    if (in.shape_kind < 2.5) {
        reach = in.scale.y;
        d = max(abs(L.y), abs(L.x) - in.scale.x + reach);
        if (in.param > 0.5) {
            cut = step(fract((L.x / max(in.scale.x, 0.0001) * 0.5 + 0.5) * in.param + 0.25), 0.55);
        }
    } else if (in.shape_kind < 3.5) {
        reach = STROKE * in.scale.y;
        d = abs(length(L) - 0.9 * in.scale.x);
        cut = step(abs(atan2(L.y, L.x)), in.param * 3.14159 + 0.001);
    } else {
        let sx = max(in.scale.x, 0.0001);
        let phase = 1.5708 * in.param * (L.x / sx + 1.0);
        let amp = in.scale.y * 0.75;
        let slope = amp * cos(phase) * 1.5708 * in.param / sx;
        d = abs(L.y - amp * sin(phase)) / sqrt(1.0 + slope * slope);
        cut = step(abs(L.x), sx);
    }

    let soft = min(reach, STROKE);
    let core = (1.0 - smoothstep(reach - soft * 0.8, reach + soft * 1.4, d)) * cut;
    let halo = (1.0 - smoothstep(reach, reach + FRINGE, d)) * cut * max(inked * 0.55, in.mix_v.y * 0.4);
    let acc_amt = core * in.mix_v.z;
    out.field = vec4<f32>(core * in.mix_v.x, in.mix_v.y * core + halo, acc_amt, 1.0);
    out.tint = vec4<f32>(accent_col * acc_amt, acc_amt);
    return out;
}

// ============================================================================
// Glyphs Pass (`Bn` / `Vn`)
// ============================================================================

struct GlyphUniform {
    view_proj: mat4x4<f32>,
    timing: vec4<f32>, // x = uTime, y = uReveal, z = uMelt, w = uPop
    shake: vec4<f32>,  // x = uShakeTime, y = uWobble
};

@group(0) @binding(0)
var<uniform> glyph_u: GlyphUniform;

@group(0) @binding(1)
var glyph_atlas: texture_2d<f32>;

@group(0) @binding(2)
var glyph_samp: sampler;

struct GlyphVertIn {
    @location(0) base_pos: vec2<f32>,
    @location(1) offset: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) time_span: vec2<f32>, // t0, t1
    @location(4) g_meta: vec3<f32>,      // seed, accent, size
    @location(5) quad: vec2<f32>,
    @location(6) tint: vec3<f32>,
};

struct GlyphVertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) time_span: vec2<f32>,
    @location(2) g_meta: vec3<f32>,
    @location(3) world: vec2<f32>,
    @location(4) quad: vec2<f32>,
    @location(5) tint: vec3<f32>,
};

const NOTE_SHAKE: f32 = 0.6;
const NOTE_FRINGE: f32 = 0.05;

@vertex
fn vs_glyph(in: GlyphVertIn) -> GlyphVertOut {
    var out: GlyphVertOut;
    let dt = glyph_u.timing.x - in.time_span.x;
    let on = step(0.0, dt);
    let pop = glyph_u.timing.w;
    let melt = glyph_u.timing.z;

    var scale = mix(0.94, 1.0 + pop * 0.18 * exp(-max(dt, 0.0) * 2.2), on);
    let away = in.g_meta.x * 6.2832;
    var p = in.base_pos;
    p += vec2<f32>(cos(away), sin(away)) * melt * melt * (0.4 + fract(in.g_meta.x * 7.31) * 0.9) * in.g_meta.z;
    scale *= 1.0 + melt * 0.25;
    p += in.offset * scale;

    out.clip = glyph_u.view_proj * vec4<f32>(p, 0.0, 1.0);
    out.uv = in.uv;
    out.time_span = in.time_span;
    out.g_meta = in.g_meta;
    out.world = p;
    out.quad = in.quad;
    out.tint = in.tint;
    return out;
}

@fragment
fn fs_glyph(in: GlyphVertOut) -> FieldOut {
    let wx = dpdx(in.world);
    let wy = dpdy(in.world);
    let ux = dpdx(in.uv);
    let uy = dpdy(in.uv);
    let qx = dpdx(in.quad);
    let qy = dpdy(in.quad);

    let note = step(in.time_span.y, -10000.0);
    let shake = world_shake(in.world, glyph_u.shake.x, glyph_u.shake.y * NOTE_SHAKE * note);

    let det = wx.x * wy.y - wx.y * wy.x;
    let inv = select(0.0, 1.0 / det, abs(det) > 1e-12);
    let step2 = vec2<f32>(shake.x * wy.y - shake.y * wy.x, shake.y * wx.x - shake.x * wx.y) * inv;
    let uv = in.uv + ux * step2.x + uy * step2.y;
    let s = textureSample(glyph_atlas, glyph_samp, uv).rg;

    var fringe: f32 = 0.0;
    if (note > 0.5) {
        for (var i = 0; i < 6; i++) {
            let a = f32(i) * 1.0472 + 0.3;
            let o = vec2<f32>(cos(a), sin(a)) * NOTE_FRINGE;
            let k = vec2<f32>(o.x * wy.y - o.y * wy.x, o.y * wx.x - o.x * wx.y) * inv;
            let q = in.quad + qx * k.x + qy * k.y;
            let inside = step(max(abs(q.x), abs(q.y)), 1.0);
            fringe = max(fringe, textureSampleLevel(glyph_atlas, glyph_samp, uv + ux * k.x + uy * k.y, 0.0).g * inside);
        }
    }

    let dt = glyph_u.timing.x - in.time_span.x;
    let on = step(0.0, dt);
    let age = max(dt, 0.0);
    let set_v = on * (1.0 - exp(-age * 4.5));
    let bulge = on * exp(-age * 1.5);
    let melt = glyph_u.timing.z;
    let keep = 1.0 - melt;

    var ink = s.r * set_v * keep * keep + s.g * (bulge * 1.25 + 0.3 * set_v + 0.9 * melt * set_v) * keep;
    var tone = (s.r * (1.0 - set_v) * 0.85 + s.g * (0.3 + 0.45 * set_v)) * glyph_u.timing.y * keep;

    ink = mix(ink, s.r * on * keep * keep * 1.12, note);
    tone = mix(tone, min(0.55, max(s.g, fringe) * 1.6) * on * keep, note);

    var out: FieldOut;
    let acc_amt = ink * in.g_meta.y;
    out.field = vec4<f32>(ink * (1.0 - in.g_meta.y), tone, acc_amt, 1.0);
    out.tint = vec4<f32>(in.tint * acc_amt, acc_amt);
    return out;
}

// ============================================================================
// Fullscreen Halftone / Ink Develop Pass (`Wn` / `Gn`)
// ============================================================================

struct DevelopUniform {
    res_dpr_time: vec4<f32>,   // xy = res, z = pixelRatio, w = time
    flow_grain_dot_ang: vec4<f32>, // x = flow, y = grain, z = dot, w = angle
    fx: vec4<f32>,             // x = flood, y = invert, z = seed, w = seeThrough
    paper: vec4<f32>,          // xyz = paper, w = swap_is_srgb
    ink: vec4<f32>,
    accent: vec4<f32>,
    tone: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> dev_u: DevelopUniform;

@group(0) @binding(1)
var u_field: texture_2d<f32>;

@group(0) @binding(2)
var u_tint: texture_2d<f32>;

@group(0) @binding(3)
var u_dev_samp: sampler;

struct FullOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>, // top-left (0,0) -> bottom-right (1,1)
};

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> FullOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let xy = pos[vid];
    var out: FullOut;
    out.clip = vec4<f32>(xy, 0.0, 1.0);
    out.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return out;
}

fn m_hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn m_vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(m_hash(i), m_hash(i + vec2<f32>(1.0, 0.0)), f.x),
        mix(m_hash(i + vec2<f32>(0.0, 1.0)), m_hash(i + vec2<f32>(1.0, 1.0)), f.x),
        f.y,
    );
}

fn srgb_to_linear_chan(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

@fragment
fn fs_develop(in: FullOut) -> @location(0) vec4<f32> {
    let res = max(dev_u.res_dpr_time.xy, vec2<f32>(1.0));
    let dpr = max(dev_u.res_dpr_time.z, 0.5);
    let t = dev_u.res_dpr_time.w;
    let flow = dev_u.flow_grain_dot_ang.x;
    let grain = dev_u.flow_grain_dot_ang.y;
    let dot_sz = max(dev_u.flow_grain_dot_ang.z, 1.0);
    let angle = dev_u.flow_grain_dot_ang.w;
    let flood = dev_u.fx.x;
    let inv_amt = dev_u.fx.y;
    let seed = dev_u.fx.z;
    let see_through = dev_u.fx.w;

    // WebGL bottom-up normalized UV matching upstream shader coordinates
    let gl_uv = vec2<f32>(in.uv.x, 1.0 - in.uv.y);
    let frag = gl_uv * res / dpr;
    let aspect = res.x / res.y;
    let p = vec2<f32>(gl_uv.x * aspect, gl_uv.y);

    let tq = floor(t * 8.0) / 8.0;
    let beat = floor(t * 6.0);

    var warp = (vec2<f32>(
        m_vnoise(p * 3.2 + vec2<f32>(0.0, tq * 0.16)),
        m_vnoise(p * 3.2 + vec2<f32>(17.3, -tq * 0.13)),
    ) - 0.5) * 0.024
        + (vec2<f32>(
            m_vnoise(p * 9.0 + vec2<f32>(tq * 0.3, 3.0)),
            m_vnoise(p * 9.0 + vec2<f32>(31.7, -tq * 0.27)),
        ) - 0.5) * 0.007;
    warp *= flow;
    warp.x /= aspect;

    // Map warped WebGL UV back to top-down texture coordinates
    let sample_uv = clamp(vec2<f32>(in.uv.x + warp.x, in.uv.y - warp.y), vec2<f32>(0.0), vec2<f32>(1.0));
    let field = textureSample(u_field, u_dev_samp, sample_uv);
    let tint = textureSample(u_tint, u_dev_samp, sample_uv);
    let accent_color = select(dev_u.accent.xyz, clamp(tint.rgb / max(tint.a, 0.0001), vec3<f32>(0.0), vec3<f32>(1.0)), tint.a > 0.002);

    let rough = (m_vnoise(frag * 0.45 + seed * 91.0) - 0.5) * 0.16
        + (m_hash(floor(frag * 0.9) + seed * 13.0) - 0.5) * 0.08;
    let threshold = 0.5 + rough * grain;

    let ink_field = field.r + flood;
    let ink_edge = max(fwidth(ink_field), 0.0001) * 0.75;
    let ink = smoothstep(threshold - ink_edge, threshold + ink_edge, ink_field);
    let acc_edge = max(fwidth(field.b), 0.0001) * 0.75;
    let accent = smoothstep(threshold - acc_edge, threshold + acc_edge, field.b);

    let centered = gl_uv - 0.5;
    let vignette = smoothstep(0.42, 1.0, length(centered) * 1.3);
    let tone = clamp(field.g * 0.9 + (field.r + field.b) * 0.5 + vignette * 0.3, 0.0, 1.0);

    let ca = cos(angle);
    let sa = sin(angle);
    let grid = vec2<f32>(frag.x * ca - frag.y * sa, frag.x * sa + frag.y * ca) / dot_sz;
    let radius = sqrt(tone) * 0.58;
    let soft = 0.9 / dot_sz;
    let dots = (1.0 - smoothstep(radius - soft, radius + soft, length(fract(grid) - 0.5))) * step(0.015, tone);

    let paper = mix(dev_u.paper.xyz, dev_u.ink.xyz, inv_amt);
    let ink_color = mix(dev_u.ink.xyz, dev_u.paper.xyz, inv_amt);
    var color = mix(paper, mix(paper, dev_u.tone.xyz, 0.82), dots);
    color = mix(color, accent_color, accent);
    color = mix(color, mix(accent_color, ink_color, 0.4), dots * accent * smoothstep(0.85, 1.0, field.g));
    color = mix(color, ink_color, ink);

    let edge = min(frag, res / dpr - frag);
    let mark = max(
        step(abs(edge.x - 18.0), 0.75) * step(18.0, edge.y) * step(edge.y, 34.0),
        step(abs(edge.y - 18.0), 0.75) * step(18.0, edge.x) * step(edge.x, 34.0),
    );
    color = mix(color, ink_color, mark * 0.85);

    let fine = m_hash(floor(frag / 1.4) + beat * 7.13 + seed * 3.0);
    let mottle = m_vnoise(frag * 0.12 + seed * 50.0);
    let speck = step(0.988, m_hash(floor(frag / 2.2) + beat * 3.7 + 0.5));
    color *= 1.0 + ((fine - 0.5) * 0.22 + (mottle - 0.5) * 0.1) * grain;
    color = mix(color, mix(ink_color, paper, ink), speck * 0.55 * min(grain, 1.5));

    let alpha = mix(1.0, max(max(ink, accent), max(max(dots * 0.82, mark), inv_amt)), see_through);
    var out_rgb = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    if (dev_u.paper.w > 0.5) {
        out_rgb = vec3<f32>(
            srgb_to_linear_chan(out_rgb.r),
            srgb_to_linear_chan(out_rgb.g),
            srgb_to_linear_chan(out_rgb.b),
        );
    }
    return vec4<f32>(out_rgb * alpha, alpha);
}
