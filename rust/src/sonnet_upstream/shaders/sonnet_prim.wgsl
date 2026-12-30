// Sonnet unified instanced primitive + glyph shader.
// Modes:
//   0.0 = textured glyph (R8 coverage in atlas.r)
//   1.0 = solid rect / line segment (anti-aliased)
//   2.0 = filled circle / soft radial glow (params.z = edge softness)
//   3.0 = stroked ring (params.z = stroke thickness / radius)
//   4.0 = stroked rect frame (params.z = stroke px)
//   5.0 = hollow glyph (params.z = stroke radius in atlas texels)

struct Uniforms {
    viewport: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;

struct InstIn {
    @location(0) center: vec2<f32>,
    @location(1) half_size: vec2<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) params: vec4<f32>, // x=rot, y=mode, z=softness_or_stroke, w=glow_boost
}

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>, // -1..1
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) half_size: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
    );
    let c = corners[vid];
    let p = c * inst.half_size;
    let cs = cos(inst.params.x);
    let sn = sin(inst.params.x);
    let rot_p = vec2<f32>(p.x * cs - p.y * sn, p.x * sn + p.y * cs);
    let world = inst.center + rot_p;

    let ndc = vec2<f32>(
        (world.x / u.viewport.x) * 2.0 - 1.0,
        1.0 - (world.y / u.viewport.y) * 2.0,
    );

    let uv01 = c * 0.5 + vec2<f32>(0.5, 0.5);
    let uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, uv01);

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local = c;
    out.uv = uv;
    out.color = inst.color;
    out.params = inst.params;
    out.half_size = inst.half_size;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let mode = in.params.y;
    var cov = 0.0;

    if (mode < 0.5) {
        // Textured glyph
        cov = textureSample(atlas_tex, atlas_samp, in.uv).r;
    } else if (mode < 1.5) {
        // Anti-aliased solid rect / line segment
        let px = abs(in.local) * in.half_size;
        let edge = in.half_size - px;
        let aa = clamp(min(edge.x, edge.y) + 0.5, 0.0, 1.0);
        cov = aa;
    } else if (mode < 2.5) {
        // Filled circle or soft glow disc
        let d = length(in.local);
        let soft = max(in.params.z, 1.5 / max(min(in.half_size.x, in.half_size.y), 1.0));
        cov = 1.0 - smoothstep(1.0 - soft, 1.0, d);
    } else if (mode < 3.5) {
        // Anti-aliased stroked ring
        let r_px = min(in.half_size.x, in.half_size.y);
        let d_px = length(in.local * in.half_size);
        let half_w = max(in.params.z * 0.5, 0.65);
        let dist_to_ring = abs(d_px - (r_px - half_w));
        cov = 1.0 - smoothstep(half_w - 0.65, half_w + 0.65, dist_to_ring);
    } else if (mode < 4.5) {
        // Anti-aliased stroked rect frame
        let px = abs(in.local) * in.half_size;
        let edge = in.half_size - px;
        let min_edge = min(edge.x, edge.y);
        let stroke_w = max(in.params.z, 1.0);
        let outer = clamp(min_edge + 0.5, 0.0, 1.0);
        let inner = 1.0 - clamp(min_edge - stroke_w + 0.5, 0.0, 1.0);
        cov = outer * inner;
    } else if (mode > 5.5) {
        let edge = ((in.local.y + 1.) * 0.5 - abs(in.local.x)) * in.half_size.x;
        cov = clamp(edge + 0.5, 0., 1.);
    } else {
        // Dilation minus erosion. Stay inside the two-texel transparent gutter.
        let r = min(in.params.z, 1.5) / vec2<f32>(textureDimensions(atlas_tex));
        let center = textureSampleLevel(atlas_tex, atlas_samp, in.uv, 0.).r;
        var lo = center;
        var hi = center;
        for (var j = 0; j < 4; j++) {
            let axis = select(vec2<f32>(1., 0.), vec2<f32>(0., 1.), j >= 2);
            let dir = select(-axis, axis, j % 2 == 1);
            let a = textureSampleLevel(atlas_tex, atlas_samp, in.uv + dir * r, 0.).r;
            lo = min(lo, a);
            hi = max(hi, a);
        }
        cov = hi - lo;
    }

    let a = clamp(in.color.a * cov, 0.0, 1.0);
    if (a < 0.001) {
        discard;
    }
    let rgb = in.color.rgb * (1.0 + in.params.w);
    // Premultiplied output for clean screen/alpha compositing in HDR
    return vec4<f32>(rgb * a, a);
}
