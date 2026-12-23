// Tempera (凝彩) unified WGSL shaders:
// 1. `vs_tri` / `fs_tri`           — 2D triangulated geometry (with hole cutouts & gradient vertex color)
// 2. `vs_glyph` / `fs_glyph`       — instanced R8 GlyphAtlas quads
// 3. `vs_full` / `fs_inversion`    — exact `tempera-difference-inversion` + 4-stop tint ramp composite
// 4. `vs_full` / `fs_post`         — exact `An` post-process (shape-carry blur + lens distortion + rgbShift + contrast + vignette + grain)

struct TriUniforms {
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> tri_u: TriUniforms;

struct TriIn {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
}

struct TriOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs_tri(in: TriIn) -> TriOut {
    let ndc = vec2<f32>(
        (in.pos.x / max(tri_u.viewport.x, 1.0)) * 2.0 - 1.0,
        1.0 - (in.pos.y / max(tri_u.viewport.y, 1.0)) * 2.0,
    );
    var out: TriOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_tri(in: TriOut) -> @location(0) vec4<f32> {
    let a = clamp(in.color.a, 0.0, 1.0);
    if (a <= 0.001) {
        discard;
    }
    return vec4<f32>(in.color.rgb * a, a);
}

// ---------------------------------------------------------------------------
// Instanced glyph shader (straight alpha R8 atlas -> premultiplied RGBA output)
// ---------------------------------------------------------------------------
struct GlyphIn {
    @location(0) center: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) rot_pad: vec4<f32>,
}

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

@vertex
fn vs_glyph(@builtin(vertex_index) vid: u32, inst: GlyphIn) -> GlyphOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = corners[vid];
    let local = c * inst.half_size;
    let cs = cos(inst.rot_pad.x);
    let sn = sin(inst.rot_pad.x);
    let p = inst.center + vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    let ndc = vec2<f32>(
        (p.x / max(tri_u.viewport.x, 1.0)) * 2.0 - 1.0,
        1.0 - (p.y / max(tri_u.viewport.y, 1.0)) * 2.0,
    );
    let uv01 = c * 0.5 + 0.5;
    var out: GlyphOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, uv01);
    out.color = inst.color;
    return out;
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    let cov = textureSampleLevel(atlas_tex, atlas_samp, in.uv, 0.0).r;
    let a = clamp(in.color.a * cov, 0.0, 1.0);
    if (a <= 0.001) {
        discard;
    }
    return vec4<f32>(in.color.rgb * a, a);
}

// ---------------------------------------------------------------------------
// Fullscreen quad vertex shader
// ---------------------------------------------------------------------------
struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> FullOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FullOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

// ---------------------------------------------------------------------------
// Pass: Difference Inversion text composite (`backdrop_tex` + `text_tex` -> `scene_tex`)
// ---------------------------------------------------------------------------
struct InversionUniforms {
    resolution: vec2<f32>,
    ink_lum: f32,
    paper_lum: f32,
    ink_color: vec4<f32>,
    paper_color: vec4<f32>,
    tint_a: vec4<f32>,
    tint_b: vec4<f32>,
    tint_c: vec4<f32>,
    tint_d: vec4<f32>,
    tint_amount: f32,
    inversion_enabled: f32,
    bias: f32,
    _pad: f32,
}

@group(0) @binding(0) var<uniform> inv_u: InversionUniforms;
@group(0) @binding(1) var back_tex: texture_2d<f32>;
@group(0) @binding(2) var text_tex: texture_2d<f32>;
@group(0) @binding(3) var inv_samp: sampler;

fn back_lum(uv: vec2<f32>) -> f32 {
    let back = textureSample(back_tex, inv_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));
    let straight = back.rgb / max(back.a, 1e-4);
    let lum = dot(straight, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(inv_u.paper_lum, lum, clamp(back.a * 3.0, 0.0, 1.0));
}

fn sample_tint(pos: f32) -> vec3<f32> {
    let s = clamp(pos, 0.0, 1.0) * 3.0;
    if (s < 1.0) { return mix(inv_u.tint_a.rgb, inv_u.tint_b.rgb, s); }
    if (s < 2.0) { return mix(inv_u.tint_b.rgb, inv_u.tint_c.rgb, s - 1.0); }
    return mix(inv_u.tint_c.rgb, inv_u.tint_d.rgb, s - 2.0);
}

@fragment
fn fs_inversion(in: FullOut) -> @location(0) vec4<f32> {
    let back = textureSample(back_tex, inv_samp, in.uv);
    let front = textureSample(text_tex, inv_samp, in.uv);
    if (front.a <= 0.001) {
        return back;
    }

    var tone = inv_u.ink_color.rgb;
    if (inv_u.inversion_enabled >= 0.5) {
        let texel = (1.0 / max(inv_u.resolution, vec2<f32>(1.0))) * 1.5;
        let lum = back_lum(in.uv) * 0.4
            + (back_lum(in.uv + texel)
                + back_lum(in.uv - texel)
                + back_lum(in.uv + vec2<f32>(texel.x, -texel.y))
                + back_lum(in.uv + vec2<f32>(-texel.x, texel.y))) * 0.15;
        let d_paper = abs(lum - inv_u.paper_lum);
        let d_ink = abs(lum - inv_u.ink_lum);
        tone = mix(inv_u.ink_color.rgb, inv_u.paper_color.rgb, step(d_ink + inv_u.bias, d_paper));
        if (inv_u.tint_amount > 0.0) {
            let tint = sample_tint(in.uv.x);
            let t_lum = max(dot(tint, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-3);
            let o_lum = dot(tone, vec3<f32>(0.2126, 0.7152, 0.0722));
            let matched = clamp(tint * (o_lum / t_lum), vec3<f32>(0.0), vec3<f32>(1.0));
            tone = mix(tone, matched, inv_u.tint_amount);
        }
    } else if (inv_u.tint_amount > 0.0) {
        tone = sample_tint(in.uv.x);
    }

    let fg_rgb = tone * front.a;
    let out_rgb = fg_rgb + back.rgb * (1.0 - front.a);
    let out_a = front.a + back.a * (1.0 - front.a);
    return vec4<f32>(out_rgb, out_a);
}

// ---------------------------------------------------------------------------
// Pass: Tempera Post Process (`scene_tex` -> `swap_view`)
// ---------------------------------------------------------------------------
struct PostUniforms {
    resolution: vec2<f32>,
    time: f32,
    blur_amount: f32,
    distortion: f32,
    rgb_shift: f32,
    contrast: f32,
    vignette: f32,
    grain: f32,
    scene_alpha: f32,
    has_custom_bg: f32,
    _pad: f32,
}

@group(0) @binding(0) var<uniform> post_u: PostUniforms;
@group(0) @binding(1) var scene_tex: texture_2d<f32>;
@group(0) @binding(2) var post_samp: sampler;

fn hash21(v: vec2<f32>) -> f32 {
    return fract(sin(dot(v, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn sample_scene(uv: vec2<f32>) -> vec4<f32> {
    if (uv.x < 0.0 || uv.y < 0.0 || uv.x > 1.0 || uv.y > 1.0) {
        return vec4<f32>(0.0);
    }
    var col = textureSampleLevel(scene_tex, post_samp, uv, 0.0);
    if (post_u.blur_amount > 0.05) {
        let px = (post_u.blur_amount * 0.45) / max(post_u.resolution, vec2<f32>(1.0));
        col = col * 0.36
            + (textureSampleLevel(scene_tex, post_samp, clamp(uv + vec2<f32>(px.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0)
            + textureSampleLevel(scene_tex, post_samp, clamp(uv - vec2<f32>(px.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0)
            + textureSampleLevel(scene_tex, post_samp, clamp(uv + vec2<f32>(0.0, px.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0)
            + textureSampleLevel(scene_tex, post_samp, clamp(uv - vec2<f32>(0.0, px.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0)) * 0.16;
    }
    return col;
}

@fragment
fn fs_post(in: FullOut) -> @location(0) vec4<f32> {
    let aspect = post_u.resolution.x / max(post_u.resolution.y, 1.0);
    var centered = in.uv - vec2<f32>(0.5, 0.5);
    centered.x *= aspect;
    let r2 = dot(centered, centered);
    let curvature = post_u.distortion * 0.32;
    let radial_scale = 1.0 - curvature * r2 + curvature * 0.16 * r2 * r2;
    var lens_c = centered * radial_scale;
    lens_c.x /= aspect;
    let uv = lens_c + vec2<f32>(0.5, 0.5);

    var sample = sample_scene(uv);
    if (post_u.rgb_shift > 0.001) {
        let off = vec2<f32>(0.9063, 0.4226) * post_u.rgb_shift * 3.0 / max(post_u.resolution, vec2<f32>(1.0));
        let sr = sample_scene(uv + off);
        let sb = sample_scene(uv - off);
        let a = max(sample.a, max(sr.a, sb.a));
        let cw = 0.84 - clamp(post_u.rgb_shift, 0.0, 1.0) * 0.18;
        let sep = vec3<f32>(sr.r, sample.g, sb.b);
        sample = vec4<f32>(max(sample.rgb * cw, sep), a);
    }

    var rgb = sample.rgb * post_u.scene_alpha;
    if (post_u.contrast > 0.001) {
        let factor = 1.0 + post_u.contrast;
        rgb = clamp((rgb - vec3<f32>(0.5)) * factor + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (post_u.vignette > 0.001) {
        var vc = in.uv - vec2<f32>(0.5, 0.5);
        vc.x *= aspect;
        let vig = clamp(smoothstep(0.52, 1.08, length(vc)) * post_u.vignette * 0.6, 0.0, 1.0);
        rgb = mix(rgb, vec3<f32>(0.0), vig);
    }

    if (post_u.grain > 0.001) {
        let g = (hash21(floor(in.uv * post_u.resolution) + vec2<f32>(fract(post_u.time * 13.7) * 97.0, 19.3)) - 0.5) * post_u.grain;
        rgb = clamp(rgb + vec3<f32>(g), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let out_a = clamp(sample.a * post_u.scene_alpha, 0.0, 1.0);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), select(1.0, out_a, post_u.has_custom_bg >= 0.5));
}
