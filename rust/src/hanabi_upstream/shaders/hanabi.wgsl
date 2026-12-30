// Hanabi (花火) unified WGSL shaders:
// 1. `vs_sky` / `fs_sky`               — 4-stop vertical sky gradient (`Di`)
// 2. `vs_tri` / `fs_tri`               — premultiplied 2D triangulated vector shapes/blocks/ornaments
// 3. `vs_sprite` / `fs_sprite`         — instanced premul RGBA8 sprite atlas with rotation & tiled UV wrapping
// 4. `vs_glyph` / `fs_glyph`           — instanced R8 GlyphAtlas quads with skew, rotation & screen clip rect
// 5. `vs_full` / `fs_bloom_down`       — exact 5-tap downsample + soft-knee prefilter (`bloomFilter-1R5hcVoI.js`)
// 6. `vs_full` / `fs_bloom_up`         — exact 9-tap tent upsample + spread add (`bloomFilter-1R5hcVoI.js`)
// 7. `vs_full` / `fs_bloom_combine`    — exact tone-preserving highlight bloom combine (`bloomFilter-1R5hcVoI.js`)
// 8. `vs_full` / `fs_blur_blit`        — layer blur/alpha blit (or crisp copy when blur <= 0.05)

struct ViewUniforms {
    viewport: vec2<f32>,
    cam_center: vec2<f32>,
    cam_offset: vec2<f32>,
    _pad0: vec2<f32>,
    // [scale, cos_rot, sin_rot, alpha_mul]
    cam_xform: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view_u: ViewUniforms;

fn stage_to_ndc(stage_pos: vec2<f32>) -> vec2<f32> {
    let rel = stage_pos - view_u.cam_center;
    let sc = view_u.cam_xform.x;
    let c = view_u.cam_xform.y;
    let s = view_u.cam_xform.z;
    let rot_p = vec2<f32>(rel.x * c - rel.y * s, rel.x * s + rel.y * c) * sc;
    let p = view_u.cam_center + view_u.cam_offset + rot_p;
    return vec2<f32>(
        (p.x / max(view_u.viewport.x, 1.0)) * 2.0 - 1.0,
        1.0 - (p.y / max(view_u.viewport.y, 1.0)) * 2.0,
    );
}

// ---------------------------------------------------------------------------
// 1. Sky gradient
// ---------------------------------------------------------------------------
struct SkyUniforms {
    stop0: vec4<f32>, // rgb, pos
    stop1: vec4<f32>,
    stop2: vec4<f32>,
    stop3: vec4<f32>,
    alpha_pad: vec4<f32>, // x = sky_alpha
}

@group(0) @binding(0) var<uniform> sky_u: SkyUniforms;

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

@fragment
fn fs_sky(in: FullOut) -> @location(0) vec4<f32> {
    let t = clamp(in.uv.y, 0.0, 1.0);
    var rgb: vec3<f32>;
    if (t <= sky_u.stop1.w) {
        let f = clamp((t - sky_u.stop0.w) / max(sky_u.stop1.w - sky_u.stop0.w, 1e-4), 0.0, 1.0);
        rgb = mix(sky_u.stop0.rgb, sky_u.stop1.rgb, f);
    } else if (t <= sky_u.stop2.w) {
        let f = clamp((t - sky_u.stop1.w) / max(sky_u.stop2.w - sky_u.stop1.w, 1e-4), 0.0, 1.0);
        rgb = mix(sky_u.stop1.rgb, sky_u.stop2.rgb, f);
    } else {
        let f = clamp((t - sky_u.stop2.w) / max(sky_u.stop3.w - sky_u.stop2.w, 1e-4), 0.0, 1.0);
        rgb = mix(sky_u.stop2.rgb, sky_u.stop3.rgb, f);
    }
    let a = clamp(sky_u.alpha_pad.x, 0.0, 1.0);
    return vec4<f32>(rgb * a, a);
}

// ---------------------------------------------------------------------------
// 2. Premultiplied 2D Triangles
// ---------------------------------------------------------------------------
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
    var out: TriOut;
    out.pos = vec4<f32>(stage_to_ndc(in.pos), 0.0, 1.0);
    out.color = in.color * view_u.cam_xform.w;
    return out;
}

@fragment
fn fs_tri(in: TriOut) -> @location(0) vec4<f32> {
    if (in.color.a <= 0.001) {
        discard;
    }
    return in.color;
}

// ---------------------------------------------------------------------------
// 3. Instanced Sprite Atlas (premultiplied RGBA8 atlas)
// ---------------------------------------------------------------------------
struct SpriteIn {
    @location(0) center_px: vec2<f32>,
    @location(1) size_px: vec2<f32>,
    @location(2) uv_min: vec2<f32>,
    @location(3) uv_max: vec2<f32>,
    @location(4) color: vec4<f32>,        // straight color + alpha
    @location(5) rot_tile: vec4<f32>,     // [rot, tile_off_x, tile_off_y, is_tiled]
    @location(6) tile_rep_pad: vec4<f32>, // [rep_u, rep_v, 0, 0]
}

struct SpriteOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) uv_min: vec2<f32>,
    @location(2) uv_max: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tile_info: vec4<f32>, // [off_x, off_y, rep_u, rep_v]
    @location(5) is_tiled: f32,
}

@group(0) @binding(1) var sprite_tex: texture_2d<f32>;
@group(0) @binding(2) var sprite_samp: sampler;

@vertex
fn vs_sprite(@builtin(vertex_index) vid: u32, inst: SpriteIn) -> SpriteOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5, -0.5),
        vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5,  0.5),
    );
    let c = corners[vid];
    let local = c * inst.size_px;
    let cs = cos(inst.rot_tile.x);
    let sn = sin(inst.rot_tile.x);
    let stage_pos = inst.center_px + vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    var out: SpriteOut;
    out.pos = vec4<f32>(stage_to_ndc(stage_pos), 0.0, 1.0);
    out.local_uv = c + 0.5;
    out.uv_min = inst.uv_min;
    out.uv_max = inst.uv_max;
    out.color = vec4<f32>(inst.color.rgb, clamp(inst.color.a * view_u.cam_xform.w, 0.0, 1.0));
    out.tile_info = vec4<f32>(inst.rot_tile.y, inst.rot_tile.z, inst.tile_rep_pad.x, inst.tile_rep_pad.y);
    out.is_tiled = inst.rot_tile.w;
    return out;
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
    var uv01 = in.local_uv;
    if (in.is_tiled > 0.5) {
        uv01 = fract(uv01 * in.tile_info.zw + in.tile_info.xy);
        // Clamp slightly inside atlas tile edges to prevent neighbor bleed
        uv01 = clamp(uv01, vec2<f32>(0.002), vec2<f32>(0.998));
    }
    let uv = mix(in.uv_min, in.uv_max, uv01);
    let tex = textureSampleLevel(sprite_tex, sprite_samp, uv, 0.0);
    let a = tex.a * in.color.a;
    if (a <= 0.001) {
        discard;
    }
    // `tex` is already premultiplied in textures.rs; scale RGB by tint * instance alpha
    return vec4<f32>(tex.rgb * in.color.rgb * in.color.a, a);
}

// ---------------------------------------------------------------------------
// 4. Instanced Glyphs (R8 GlyphAtlas -> premultiplied RGBA output)
// ---------------------------------------------------------------------------
struct GlyphIn {
    @location(0) center_px: vec2<f32>,
    @location(1) half_size_px: vec2<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) rot_skew_scale: vec4<f32>, // [glyph rotation, skew_x, holder cos, holder sin]
    @location(5) clip_min: vec2<f32>,
    @location(6) clip_max: vec2<f32>,
    @location(7) stroke_radius: f32,
}

struct GlyphOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) stage_pos: vec2<f32>,
    @location(3) clip_min: vec2<f32>,
    @location(4) clip_max: vec2<f32>,
    @location(5) @interpolate(flat) stroke_radius: f32,
    @location(6) @interpolate(flat) uv_rect: vec4<f32>,
}

@group(0) @binding(1) var glyph_tex: texture_2d<f32>;
@group(0) @binding(2) var glyph_samp: sampler;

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
    let sx = c.x * inst.half_size_px.x;
    let sy = c.y * inst.half_size_px.y;
    let skewed = vec2<f32>(sx - sy * inst.rot_skew_scale.y, sy);
    let cs = cos(inst.rot_skew_scale.x);
    let sn = sin(inst.rot_skew_scale.x);
    let local = vec2<f32>(skewed.x * cs - skewed.y * sn, skewed.x * sn + skewed.y * cs);
    let holder = inst.rot_skew_scale.zw;
    let stage_pos = inst.center_px + vec2<f32>(local.x * holder.x - local.y * holder.y,
                                               local.x * holder.y + local.y * holder.x);
    let uv01 = c * 0.5 + 0.5;
    var out: GlyphOut;
    out.pos = vec4<f32>(stage_to_ndc(stage_pos), 0.0, 1.0);
    let pad = inst.stroke_radius / vec2<f32>(textureDimensions(glyph_tex));
    out.uv = mix(inst.uv_rect.xy - pad, inst.uv_rect.zw + pad, uv01);
    out.uv_rect = inst.uv_rect;
    out.stroke_radius = inst.stroke_radius;
    out.color = vec4<f32>(inst.color.rgb, clamp(inst.color.a * view_u.cam_xform.w, 0.0, 1.0));
    // Scrolling strips clip in the rotated strip's own axes. The main lyric
    // reveal stays in the shot axes, independent of each glyph's rotation.
    out.stage_pos = inst.center_px + select(local, skewed, inst.stroke_radius > 0.0);
    out.clip_min = inst.clip_min;
    out.clip_max = inst.clip_max;
    return out;
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    if (in.stage_pos.x < in.clip_min.x || in.stage_pos.x > in.clip_max.x ||
        in.stage_pos.y < in.clip_min.y || in.stage_pos.y > in.clip_max.y) {
        discard;
    }
    var cov: f32;
    if (in.stroke_radius > 0.0) {
        // A canvas stroke straddles the contour. Clamp every sample to the
        // glyph's transparent gutter so a wide stroke never picks up its neighbour.
        let texel = 1.0 / vec2<f32>(textureDimensions(glyph_tex));
        let lo = in.uv_rect.xy - texel * 0.5;
        let hi = in.uv_rect.zw + texel * 0.5;
        let center = textureSampleLevel(glyph_tex, glyph_samp, clamp(in.uv, lo, hi), 0.).r;
        var minimum = center;
        var maximum = center;
        let r = texel * in.stroke_radius;
        for (var j = 0; j < 8; j++) {
            let axis = select(vec2<f32>(1., 0.), vec2<f32>(0., 1.), j % 4 >= 2);
            let diagonal = vec2<f32>(0.7071, select(0.7071, -0.7071, j >= 6));
            let d = select(axis, diagonal, j >= 4) * select(-1., 1., j % 2 == 1);
            let value = textureSampleLevel(glyph_tex, glyph_samp, clamp(in.uv + d * r, lo, hi), 0.).r;
            minimum = min(minimum, value);
            maximum = max(maximum, value);
        }
        cov = maximum - minimum;
    } else {
        cov = textureSampleLevel(glyph_tex, glyph_samp, in.uv, 0.0).r;
    }
    let a = clamp(in.color.a * cov, 0.0, 1.0);
    if (a <= 0.001) {
        discard;
    }
    return vec4<f32>(in.color.rgb * a, a);
}

// ---------------------------------------------------------------------------
// 5. Kawase / Mip Bloom (exact `bloomFilter-1R5hcVoI.js`) + Blur Blit
// ---------------------------------------------------------------------------
struct BloomUniforms {
    src_texel: vec4<f32>, // [1/src_w, 1/src_h, extra_w, extra_h]
    params: vec4<f32>,    // Down: [threshold, knee, prefilter, 0]; Up: [spread, 0,0,0]; Combine: [strength, blur_px, alpha, 0]
    tint: vec4<f32>,      // [r, g, b, 1]
}

@group(0) @binding(0) var<uniform> bloom_u: BloomUniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var add_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_samp: sampler;

fn sample_clamp(tex: texture_2d<f32>, uv: vec2<f32>, hp: vec2<f32>) -> vec4<f32> {
    let mn = hp * 0.5;
    let mx = vec2<f32>(1.0) - mn;
    return textureSampleLevel(tex, lin_samp, clamp(uv, mn, mx), 0.0);
}

@fragment
fn fs_bloom_down(in: FullOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let hp = bloom_u.src_texel.xy;
    var sum = sample_clamp(src_tex, uv, hp) * 4.0;
    sum += sample_clamp(src_tex, uv - hp, hp);
    sum += sample_clamp(src_tex, uv + hp, hp);
    sum += sample_clamp(src_tex, uv + vec2<f32>(hp.x, -hp.y), hp);
    sum += sample_clamp(src_tex, uv - vec2<f32>(hp.x, -hp.y), hp);
    var c = sum * 0.125;
    if (bloom_u.params.z > 0.5) {
        let thresh = bloom_u.params.x;
        let knee = max(bloom_u.params.y, 1e-4);
        let br = max(c.r, max(c.g, c.b));
        var soft = clamp(br - thresh + knee, 0.0, 2.0 * knee);
        soft = soft * soft / (4.0 * knee);
        let contrib = clamp(max(soft, br - thresh) / max(br, 1e-4), 0.0, 1.0);
        c *= contrib;
    }
    return c;
}

@fragment
fn fs_bloom_up(in: FullOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let hp = bloom_u.src_texel.xy;
    let hp_add = bloom_u.src_texel.zw;
    var sum = sample_clamp(src_tex, uv + vec2<f32>(-hp.x * 2.0, 0.0), hp);
    sum += sample_clamp(src_tex, uv + vec2<f32>(-hp.x, hp.y), hp) * 2.0;
    sum += sample_clamp(src_tex, uv + vec2<f32>(0.0, hp.y * 2.0), hp);
    sum += sample_clamp(src_tex, uv + vec2<f32>(hp.x, hp.y), hp) * 2.0;
    sum += sample_clamp(src_tex, uv + vec2<f32>(hp.x * 2.0, 0.0), hp);
    sum += sample_clamp(src_tex, uv + vec2<f32>(hp.x, -hp.y), hp) * 2.0;
    sum += sample_clamp(src_tex, uv + vec2<f32>(0.0, -hp.y * 2.0), hp);
    sum += sample_clamp(src_tex, uv + vec2<f32>(-hp.x, -hp.y), hp) * 2.0;
    let up = sum / 12.0;
    let same = sample_clamp(add_tex, uv, hp_add);
    return up + same * bloom_u.params.x;
}

@fragment
fn fs_bloom_combine(in: FullOut) -> @location(0) vec4<f32> {
    let hp = bloom_u.src_texel.xy;
    let hp_add = bloom_u.src_texel.zw;
    let base = sample_clamp(src_tex, in.uv, hp);
    let glow = sample_clamp(add_tex, in.uv, hp_add) * bloom_u.params.x;
    let g = glow.rgb * bloom_u.tint.rgb;
    var rgb = base.rgb + g * (1.0 - base.a * 0.5);
    let peak = max(max(rgb.r, rgb.g), rgb.b);
    if (peak > 1.0) {
        rgb = mix(rgb / peak, vec3<f32>(1.0), 0.2 * (1.0 - 1.0 / peak));
    }
    let a = base.a + max(max(g.r, g.g), g.b) * (1.0 - base.a);
    return vec4<f32>(rgb, min(max(a, max(max(rgb.r, rgb.g), rgb.b)), 1.0));
}

@fragment
fn fs_blur_blit(in: FullOut) -> @location(0) vec4<f32> {
    let hp = bloom_u.src_texel.xy;
    let blur = bloom_u.params.y;
    let alpha = bloom_u.params.z;
    var c: vec4<f32>;
    if (blur <= 0.15) {
        c = sample_clamp(src_tex, in.uv, hp);
    } else {
        let r = blur * hp;
        c = sample_clamp(src_tex, in.uv, hp) * 0.24
          + sample_clamp(src_tex, in.uv + vec2<f32>(r.x, 0.0), hp) * 0.12
          + sample_clamp(src_tex, in.uv - vec2<f32>(r.x, 0.0), hp) * 0.12
          + sample_clamp(src_tex, in.uv + vec2<f32>(0.0, r.y), hp) * 0.12
          + sample_clamp(src_tex, in.uv - vec2<f32>(0.0, r.y), hp) * 0.12
          + sample_clamp(src_tex, in.uv + vec2<f32>(r.x, r.y) * 0.75, hp) * 0.07
          + sample_clamp(src_tex, in.uv + vec2<f32>(-r.x, r.y) * 0.75, hp) * 0.07
          + sample_clamp(src_tex, in.uv + vec2<f32>(r.x, -r.y) * 0.75, hp) * 0.07
          + sample_clamp(src_tex, in.uv + vec2<f32>(-r.x, -r.y) * 0.75, hp) * 0.07;
    }
    return c * alpha;
}
