// Cappella (群唱) UI primitives shader:
// 1. Rounded chat bubbles with asymmetric tail corner (24px vs 6px), 1px border, soft shadow,
//    and optional active 105-degree dual-band specular shimmer sweep (`cappella-bubble-glow-pan`).
// 2. Circular avatars (40x40 logical px) with 1px white border, 3x3 cover crop OR 135deg gradient fallback.

struct CappellaUniform {
    screen_info: vec4<f32>, // width_phys, height_phys, scale_factor, swap_is_srgb
};

@group(0) @binding(0)
var<uniform> cap_u: CappellaUniform;

@group(0) @binding(1)
var cover_tex: texture_2d<f32>;

@group(0) @binding(2)
var cover_samp: sampler;

@group(0) @binding(3)
var builtin_tex: texture_2d<f32>;

struct BubbleInstIn {
    @location(0) rect: vec4<f32>,         // x, y (top-left phys), width, height
    @location(1) fill_col: vec4<f32>,     // rgba (sRGB)
    @location(2) border_col: vec4<f32>,   // rgba (sRGB)
    @location(3) corners: vec4<f32>,      // tl, tr, br, bl radii (phys)
    @location(4) glow_cfg: vec4<f32>,     // phase (0..1), sweep_alpha, sweep_opacity, shadow_alpha
    @location(5) clip_fade: vec4<f32>,    // opacity, border_px, pad, pad
};

struct BubbleVertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local_pos: vec2<f32>,    // relative to center, in phys px
    @location(1) half_size: vec2<f32>,
    @location(2) fill_col: vec4<f32>,
    @location(3) border_col: vec4<f32>,
    @location(4) corners: vec4<f32>,
    @location(5) glow_cfg: vec4<f32>,
    @location(6) clip_fade: vec4<f32>,
};

fn srgb_to_linear_chan(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear_vec3(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_to_linear_chan(c.r),
        srgb_to_linear_chan(c.g),
        srgb_to_linear_chan(c.b),
    );
}

// Signed distance to rounded box with per-corner radii: r = (br, tr, bl, tl) in standard Inigo Quilez order.
fn sd_rounded_box_4(p: vec2<f32>, b: vec2<f32>, r_tl_tr_br_bl: vec4<f32>) -> f32 {
    let rx = select(vec2<f32>(r_tl_tr_br_bl.w, r_tl_tr_br_bl.x), vec2<f32>(r_tl_tr_br_bl.z, r_tl_tr_br_bl.y), p.x > 0.0);
    let r = select(rx.y, rx.x, p.y > 0.0);
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

@vertex
fn vs_bubble(@builtin(vertex_index) vid: u32, inst: BubbleInstIn) -> BubbleVertOut {
    var verts = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = verts[vid];
    let shadow_pad = 16.0 * cap_u.screen_info.z;
    let half_sz = inst.rect.zw * 0.5;
    let expand_half = half_sz + vec2<f32>(shadow_pad);
    let center = inst.rect.xy + half_sz;
    let local_p = c * expand_half;
    let pos_px = center + local_p;

    let ndc = vec2<f32>(
        (pos_px.x / max(cap_u.screen_info.x, 1.0)) * 2.0 - 1.0,
        1.0 - (pos_px.y / max(cap_u.screen_info.y, 1.0)) * 2.0,
    );

    var out_v: BubbleVertOut;
    out_v.clip = vec4<f32>(ndc, 0.0, 1.0);
    out_v.local_pos = local_p;
    out_v.half_size = half_sz;
    out_v.fill_col = inst.fill_col;
    out_v.border_col = inst.border_col;
    out_v.corners = inst.corners;
    out_v.glow_cfg = inst.glow_cfg;
    out_v.clip_fade = inst.clip_fade;
    return out_v;
}

@fragment
fn fs_bubble(in_v: BubbleVertOut) -> @location(0) vec4<f32> {
    let dpr = max(cap_u.screen_info.z, 1.0);
    let op = clamp(in_v.clip_fade.x, 0.0, 1.0);
    if (op <= 0.002) {
        discard;
    }

    let d = sd_rounded_box_4(in_v.local_pos, in_v.half_size, in_v.corners);
    let d_shadow = sd_rounded_box_4(in_v.local_pos - vec2<f32>(0.0, 4.0 * dpr), in_v.half_size, in_v.corners);

    // Outer Tailwind `shadow-lg` soft drop shadow
    let shadow_alpha = in_v.glow_cfg.w * exp(-max(d_shadow, 0.0) / (9.0 * dpr)) * step(0.0, d);
    let shadow_prem = vec4<f32>(vec3<f32>(0.0), shadow_alpha * op);

    let aa = 1.0;
    let body_cov = 1.0 - smoothstep(-aa, aa, d);
    if (body_cov <= 0.001 && shadow_alpha <= 0.001) {
        discard;
    }

    let border_w = max(in_v.clip_fade.y, 1.0);
    let border_cov = (1.0 - smoothstep(-aa, aa, d)) * smoothstep(-border_w - aa, -border_w + aa, d);

    // Inner fill + optional 105-degree dual-band shimmer sweep
    var rgb = in_v.fill_col.rgb;
    var a_fill = in_v.fill_col.a;

    if (in_v.glow_cfg.z > 0.001) {
        // Map x across 200% width with phase in [0..1) scrolling left by -50% (-100% of box width)
        let u01 = (in_v.local_pos.x / max(in_v.half_size.x * 2.0, 1.0)) + 0.5;
        let v01 = (in_v.local_pos.y / max(in_v.half_size.y * 2.0, 1.0)) + 0.5;
        // 105deg linear-gradient across 200% width
        let grad_t = fract((u01 * 0.5 + in_v.glow_cfg.x * 0.5) + (v01 - 0.5) * 0.13);
        let peak1 = smoothstep(0.0, 0.23, grad_t) * (1.0 - smoothstep(0.23, 0.34, grad_t));
        let peak2 = smoothstep(0.50, 0.73, grad_t) * (1.0 - smoothstep(0.73, 0.84, grad_t));
        let spec = (peak1 + peak2) * in_v.glow_cfg.y * in_v.glow_cfg.z;
        rgb = mix(rgb, vec3<f32>(1.0), clamp(spec, 0.0, 1.0));
    }

    // Composite border on top of fill inside body
    let fill_prem = vec4<f32>(rgb * a_fill, a_fill);
    let bord_prem = vec4<f32>(in_v.border_col.rgb * in_v.border_col.a, in_v.border_col.a);
    let body_prem = mix(fill_prem, bord_prem, clamp(border_cov, 0.0, 1.0)) * body_cov * op;

    var out_col = shadow_prem * (1.0 - body_cov * op) + body_prem;
    if (cap_u.screen_info.w > 0.5 && out_col.a > 0.0001) {
        let straight = clamp(out_col.rgb / out_col.a, vec3<f32>(0.0), vec3<f32>(1.0));
        out_col = vec4<f32>(srgb_to_linear_vec3(straight) * out_col.a, out_col.a);
    }
    return out_col;
}

// ============================================================================
// Circular Avatars (`fe` in VisualizerCappella.js)
// ============================================================================

struct AvatarInstIn {
    @location(0) center_rad_op: vec4<f32>, // cx, cy (phys), radius (phys), opacity
    @location(1) uv_rect: vec4<f32>,       // u0, v0, u1, v1 in cover texture
    @location(2) col_a: vec4<f32>,         // fallback gradient color 1 / sec
    @location(3) col_b: vec4<f32>,         // fallback gradient color 2 / acc
    @location(4) flags: vec4<f32>,         // has_cover (0/1), border_px, shadow_alpha, unused
};

struct AvatarVertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) radius: f32,
    @location(2) opacity: f32,
    @location(3) uv: vec2<f32>,
    @location(4) uv01: vec2<f32>,
    @location(5) col_a: vec4<f32>,
    @location(6) col_b: vec4<f32>,
    @location(7) flags: vec4<f32>,
};

@vertex
fn vs_avatar(@builtin(vertex_index) vid: u32, inst: AvatarInstIn) -> AvatarVertOut {
    var verts = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let c = verts[vid];
    let dpr = max(cap_u.screen_info.z, 1.0);
    let pad = 12.0 * dpr;
    let r = inst.center_rad_op.z;
    let local_p = c * (r + pad);
    let pos_px = inst.center_rad_op.xy + local_p;

    let ndc = vec2<f32>(
        (pos_px.x / max(cap_u.screen_info.x, 1.0)) * 2.0 - 1.0,
        1.0 - (pos_px.y / max(cap_u.screen_info.y, 1.0)) * 2.0,
    );

    let uv01 = (local_p / max(r * 2.0, 1.0)) + 0.5;
    var out_v: AvatarVertOut;
    out_v.clip = vec4<f32>(ndc, 0.0, 1.0);
    out_v.local_pos = local_p;
    out_v.radius = r;
    out_v.opacity = inst.center_rad_op.w;
    out_v.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, uv01);
    out_v.uv01 = uv01;
    out_v.col_a = inst.col_a;
    out_v.col_b = inst.col_b;
    out_v.flags = inst.flags;
    return out_v;
}

@fragment
fn fs_avatar(in_v: AvatarVertOut) -> @location(0) vec4<f32> {
    let op = clamp(in_v.opacity, 0.0, 1.0);
    if (op <= 0.002) {
        discard;
    }
    let dpr = max(cap_u.screen_info.z, 1.0);
    // Stickers share the quad and sampler but preserve the PNG silhouette.
    if (in_v.flags.w > 0.5) {
        if (any(in_v.uv01 < vec2<f32>(0.0)) || any(in_v.uv01 > vec2<f32>(1.0))) {
            discard;
        }
        let pic = textureSampleLevel(builtin_tex, cover_samp, in_v.uv, 0.0);
        let rgb = select(pic.rgb, srgb_to_linear_vec3(pic.rgb), cap_u.screen_info.w > 0.5);
        return vec4<f32>(rgb, 1.0) * (pic.a * op);
    }
    let dist = length(in_v.local_pos) - in_v.radius;
    let dist_sh = length(in_v.local_pos - vec2<f32>(0.0, 4.0 * dpr)) - in_v.radius;
    let shadow_alpha = in_v.flags.z * exp(-max(dist_sh, 0.0) / (7.0 * dpr)) * step(0.0, dist);
    let cov = 1.0 - smoothstep(-1.0, 1.0, dist);
    if (cov <= 0.001 && shadow_alpha <= 0.001) {
        discard;
    }

    var fill_rgb: vec3<f32>;
    if (in_v.flags.x > 1.5) {
        fill_rgb = textureSampleLevel(builtin_tex, cover_samp, in_v.uv, 0.0).rgb;
    } else if (in_v.flags.x > 0.5) {
        fill_rgb = textureSampleLevel(cover_tex, cover_samp, clamp(in_v.uv, vec2<f32>(0.0), vec3<f32>(1.0).xy), 0.0).rgb;
    } else {
        // 135deg gradient(primaryColor -> accentColor) inside 3x3 crop window
        let t_grad = clamp((in_v.uv.x + in_v.uv.y) * 0.5, 0.0, 1.0);
        fill_rgb = mix(in_v.col_a.rgb, in_v.col_b.rgb, t_grad);
    }

    let bw = max(in_v.flags.y, 1.0);
    let border_cov = cov * smoothstep(-bw - 1.0, -bw + 1.0, dist);
    let border_col = vec4<f32>(1.0, 1.0, 1.0, 0.24);
    let inner_prem = vec4<f32>(fill_rgb, 1.0);
    let bord_prem = vec4<f32>(border_col.rgb * border_col.a, border_col.a);
    let body_prem = mix(inner_prem, bord_prem, clamp(border_cov, 0.0, 1.0)) * cov * op;
    let shadow_prem = vec4<f32>(0.0, 0.0, 0.0, shadow_alpha * op);

    var out_col = shadow_prem * (1.0 - cov * op) + body_prem;
    if (cap_u.screen_info.w > 0.5 && out_col.a > 0.0001) {
        let straight = clamp(out_col.rgb / out_col.a, vec3<f32>(0.0), vec3<f32>(1.0));
        out_col = vec4<f32>(srgb_to_linear_vec3(straight) * out_col.a, out_col.a);
    }
    return out_col;
}
