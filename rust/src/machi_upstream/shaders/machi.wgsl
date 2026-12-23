// Machi (町景) unified WGSL shaders — 1:1 port of upstream `createMachiRuntime.js`:
//   1. `vs_shadow`                  — Directional shadow depth pass
//   2. `vs_sky` / `fs_sky`          — Background vertical sky gradient at z = 1.0
//   3. `vs_toon` / `fs_toon`        — 3-band stepped Toon + Hemisphere + Point/Spot + Shadow + Snow + Wet Gloss
//   4. `vs_toon_inst` / `fs_toon_inst` — Instanced products/bottles/cans/traffic/marquee bulbs
//   5. `vs_glow` / `fs_glow`        — Unlit HDR emissive geometry
//   6. `vs_wet` / `fs_wet`          — Wet road/apron puddles, rain ripples, kick rings, 9-tap vertical reflection, rain glints
//   7. `vs_textured` / `fs_textured` — Signs, 7-seg pylon, LyricScreen (`Jo`), LED ticker (`Eo`), Hologram (`wc`/`Tc`), Nobori flags (`ga`)
//   8. `vs_weather_*` / `fs_weather_*` — Rain streaks, puddle splashes, eave drips, snow flakes, steam puffs, light cones
//   9. Post-process (`Hr`): `fs_atmosphere`, `fs_bloom_bright`, `fs_bloom_blur`, `fs_streak_bright`, `fs_streak_blur`,
//                            `fs_dof_prefilter`, `fs_dof_down`, `fs_dof_gather`, `fs_dof_tent`, `fs_lens_output`

struct SceneGlobals {
    view_proj: mat4x4<f32>,
    view_mat: mat4x4<f32>,
    shadow_vp: mat4x4<f32>,
    reflect_mat: mat4x4<f32>,
    sun_dir_int: vec4<f32>,     // xyz = normalized sun dir, w = sun intensity
    moon_color: vec4<f32>,      // rgb = moon/sun color, w = shadow enabled (0/1)
    hemi_sky: vec4<f32>,        // rgb, w = hemi intensity
    hemi_ground: vec4<f32>,     // rgb, w = daylight
    snow_params: vec4<f32>,     // x = snowCover, y = wetness, z = time, w = rain
    snow_color: vec4<f32>,      // rgb, w = puddleAmount
    view_up: vec4<f32>,         // xyz = snow up dir in world space, w = reflectStrength
    sky_bottom: vec4<f32>,      // rgb, w = pixelsPerUnit
    puddle_wind: vec4<f32>,     // xy = puddleOffset, zw = wind xz
    kick_center_half: vec4<f32>,// xy = kickCenter xz, z = halfExtent, w = groundY
    kick_age: vec4<f32>,
    kick_amp: vec4<f32>,
    roofs: array<vec4<f32>, 4>, // x0, z0, x1, z1
    roof_y: vec4<f32>,
    glints: array<vec4<f32>, 3>,// xyz, radius
    weather_params: vec4<f32>,  // x = rainDensity, y = splashDensity, z = snowDensity, w = glintScale
    weather_color0: vec4<f32>,  // rgb = rainColor, w = dripAmount
    weather_color1: vec4<f32>,  // rgb = glintColor, w = rainOpacity
    weather_color2: vec4<f32>,  // rgb = splashColor, w = dripRate
    weather_color3: vec4<f32>,  // rgb = dripColor, w = windSlant
    weather_color4: vec4<f32>,  // rgb = snowColor, w = isMirrorPass
    light_count: vec4<u32>,     // x = numLights
    lights_pos: array<vec4<f32>, 16>, // xyz, cutoffDistance
    lights_dir: array<vec4<f32>, 16>, // xyz (spot dir), w = cosCut (-1 if point)
    lights_col: array<vec4<f32>, 16>, // rgb * intensity, w = penumbra
}

@group(0) @binding(0) var<uniform> scene_u: SceneGlobals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
@group(0) @binding(3) var reflect_tex: texture_2d<f32>;
@group(0) @binding(4) var lin_samp: sampler;

struct BatchUniform {
    model: mat4x4<f32>,
    color_level: vec4<f32>, // rgb, w = alpha / level
    gloss_flags: vec4<f32>, // x = glossDry, y = glossWet, z = puddleBias / gain, w = mode / clipFlag
    uv_rect: vec4<f32>,
    screen0: vec4<f32>,     // Lyric: row_bottom.xyz, soft | Led: scroll, used, window, dots | Flag: phase, wind
    screen1: vec4<f32>,     // Lyric: reveal.xyz, glitch | Holo: glitch, aspect
    screen2: vec4<f32>,     // Lyric: base.rgb, peak
    screen3: vec4<f32>,     // Lyric: litGain, unlitGain, bright, cellsX
    screen4: vec4<f32>,     // Lyric: swellAt
    screen5: vec4<f32>,     // Lyric: swellAmp
    screen6: vec4<f32>,     // Lyric: sheen.rgb, cellsY
    _pad0: vec4<f32>,
    _pad1: vec4<f32>,
}

@group(1) @binding(0) var<uniform> batch_u: BatchUniform;
@group(1) @binding(1) var face_tex: texture_2d<f32>;
@group(1) @binding(2) var face_samp: sampler;

const PI: f32 = 3.14159265;
const RECIP_PI: f32 = 0.318309886;

// ---------------------------------------------------------------------------
// Shared Math / Snow / Shelter / Toon Helpers (`Bn`, `qn`, `Jn`, `Xn`)
// ---------------------------------------------------------------------------

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn snow_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(41.7, 289.3))) * 43758.5453);
}

fn snow_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(snow_hash(i), snow_hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(snow_hash(i + vec2<f32>(0.0, 1.0)), snow_hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn k_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn machi_sheltered(p: vec3<f32>) -> f32 {
    for (var i = 0; i < 4; i++) {
        let r = scene_u.roofs[i];
        if (p.x > r.x && p.x < r.z && p.z > r.y && p.z < r.w && p.y < scene_u.roof_y[i] - 0.05) {
            return 1.0;
        }
    }
    return 0.0;
}

fn toon_gradient(dot_nl: f32) -> f32 {
    // 3-step gradient matching `[86, 146, 206] / 255` with nearest filter
    let u = dot_nl * 0.5 + 0.5;
    if (u < 0.3333) {
        return 86.0 / 255.0;
    } else if (u < 0.6667) {
        return 146.0 / 255.0;
    }
    return 206.0 / 255.0;
}

// Degenerate or cancelling mesh normals have no direction. Keep them neutral
// instead of feeding normalize(0) into HDR lighting and the neighborhood filters.
fn surface_normal(v: vec3<f32>) -> vec3<f32> {
    let len2 = dot(v, v);
    if (len2 > 1e-16 && bitcast<u32>(len2) < 0x7f800000u) {
        return normalize(v);
    }
    return vec3<f32>(0.0);
}

fn apply_snow_cover(base_rgb: vec3<f32>, world: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let snow = scene_u.snow_params.x;
    if (snow <= 0.001) {
        return base_rgb;
    }
    let up = dot(surface_normal(normal), normalize(scene_u.view_up.xyz));
    let n = snow_noise(world.xz * 2.6) * 0.65 + snow_noise(world.xz * 7.1) * 0.35;
    let cover = smoothstep(0.5, 0.85, up) * smoothstep(1.0 - snow * 0.9, 1.16 - snow * 0.9, n + 0.25) * (1.0 - machi_sheltered(world));
    return mix(base_rgb, scene_u.snow_color.rgb, cover * min(1.0, snow * 1.4));
}

fn sample_shadow_pcf(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    if (scene_u.moon_color.w < 0.5) {
        return 1.0;
    }
    let sc = scene_u.shadow_vp * vec4<f32>(world + normal * 0.025, 1.0);
    let ndc = sc.xyz / sc.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let bias = 0.0012;
    let texel = vec2<f32>(1.0 / 1024.0);
    var sum = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let suv = clamp(uv + vec2<f32>(f32(x), f32(y)) * texel, vec2<f32>(0.001), vec2<f32>(0.999));
            sum += textureSampleCompareLevel(shadow_tex, shadow_samp, suv, ndc.z - bias);
        }
    }
    return sum / 9.0;
}

struct LitResult {
    total: vec3<f32>,
    direct_diffuse: vec3<f32>,
}

fn eval_machi_lighting(world: vec3<f32>, normal_in: vec3<f32>, diffuse: vec3<f32>, gloss_pair: vec2<f32>) -> LitResult {
    let n = surface_normal(normal_in);
    let view_dir = normalize(vec3<f32>(
        scene_u.view_mat[0][2],
        scene_u.view_mat[1][2],
        scene_u.view_mat[2][2],
    ));
    let wet = scene_u.snow_params.y * (1.0 - machi_sheltered(world));
    let gloss = mix(gloss_pair.x, gloss_pair.y, wet);

    var direct_diff = vec3<f32>(0.0);

    // 1. Local Point & Spot lights (`lights_pos[0..N]`)
    let cnt = min(scene_u.light_count.x, 16u);
    for (var i = 0u; i < cnt; i++) {
        let lp = scene_u.lights_pos[i];
        let ld = scene_u.lights_dir[i];
        let lc = scene_u.lights_col[i];
        let to_l = lp.xyz - world;
        let dist = length(to_l);
        if (lp.w > 0.0 && dist > lp.w) {
            continue;
        }
        let l_dir = to_l / max(dist, 1e-4);
        var att = 1.0 / max(dist * dist, 0.01);
        if (lp.w > 0.0) {
            let ratio = dist / lp.w;
            let k = clamp(1.0 - ratio * ratio * ratio * ratio, 0.0, 1.0);
            att *= k * k;
        }
        if (ld.w > -0.5) {
            let angle_cos = dot(l_dir, -ld.xyz);
            let cone_angle = acos(clamp(ld.w, -1.0, 1.0));
            let pen_cos = cos(cone_angle * (1.0 - lc.w));
            att *= smoothstep(ld.w, max(pen_cos, ld.w + 1e-4), angle_cos);
        }
        let irr = lc.rgb * att * toon_gradient(dot(n, l_dir));
        direct_diff += irr * diffuse * RECIP_PI;
        if (gloss > 0.001) {
            let h = normalize(l_dir + view_dir);
            let nh = clamp(dot(n, h), 0.0, 1.0);
            let soft = pow(nh, mix(14.0, 40.0, wet)) * 0.4;
            let core = smoothstep(mix(0.955, 0.975, wet), mix(0.968, 0.985, wet), nh);
            let light_c = (lc.rgb * att) / (1.0 + dot(lc.rgb * att, vec3<f32>(0.3333)) * 0.8);
            direct_diff += light_c * gloss * (soft + core);
        }
    }

    // 2. Directional Moon / Sun light (`sun_dir_int` + `shadow`)
    let sun_dir = normalize(scene_u.sun_dir_int.xyz);
    let sun_col = scene_u.moon_color.rgb * scene_u.sun_dir_int.w;
    let sh = sample_shadow_pcf(world, n);
    let sun_irr = sun_col * sh * toon_gradient(dot(n, sun_dir));
    direct_diff += sun_irr * diffuse * RECIP_PI;
    if (gloss > 0.001) {
        let h = normalize(sun_dir + view_dir);
        let nh = clamp(dot(n, h), 0.0, 1.0);
        let soft = pow(nh, mix(14.0, 40.0, wet)) * 0.4;
        let light_c = (sun_col * sh) / (1.0 + dot(sun_col * sh, vec3<f32>(0.3333)) * 0.8);
        direct_diff += light_c * gloss * (soft * 0.5);
    }

    // 3. Hemisphere Indirect Diffuse
    let hemi_w = 0.5 * dot(n, vec3<f32>(0.0, 1.0, 0.0)) + 0.5;
    let hemi_irr = mix(scene_u.hemi_ground.rgb, scene_u.hemi_sky.rgb, hemi_w) * scene_u.hemi_sky.w;
    let indirect_diff = hemi_irr * diffuse * RECIP_PI;

    var res: LitResult;
    res.total = direct_diff + indirect_diff;
    res.direct_diffuse = direct_diff;
    return res;
}

// ---------------------------------------------------------------------------
// 1. Shadow Depth Pass & Sky Pass
// ---------------------------------------------------------------------------

struct MeshIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct InstIn {
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) color: vec4<f32>,
    @location(8) gloss: vec4<f32>,
}

@vertex
fn vs_shadow(v: MeshIn) -> @builtin(position) vec4<f32> {
    let w = batch_u.model * vec4<f32>(v.pos, 1.0);
    return scene_u.shadow_vp * w;
}

@vertex
fn vs_shadow_inst(v: MeshIn, inst: InstIn) -> @builtin(position) vec4<f32> {
    let m = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
    let w = m * vec4<f32>(v.pos, 1.0);
    return scene_u.shadow_vp * w;
}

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

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> FullOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FullOut;
    // Far plane z = 0.99999 so scene depth check (> 0.9999) marks sky pixels
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.99999, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_sky(in: FullOut) -> @location(0) vec4<f32> {
    let col = mix(scene_u.sky_bottom.rgb, scene_u.snow_color.rgb, 0.0);
    let top = batch_u.color_level.rgb;
    let bot = batch_u.screen0.rgb;
    let _u = col;
    return vec4<f32>(mix(top, bot, clamp(in.uv.y, 0.0, 1.0)), 1.0);
}

// ---------------------------------------------------------------------------
// 2. Toon / Glow / Glass / Wet Road
// ---------------------------------------------------------------------------

struct MeshOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) gloss: vec4<f32>,
    @location(5) view_normal: vec3<f32>,
}

@vertex
fn vs_toon(v: MeshIn) -> MeshOut {
    let wp = (batch_u.model * vec4<f32>(v.pos, 1.0)).xyz;
    let wn = surface_normal((batch_u.model * vec4<f32>(v.normal, 0.0)).xyz);
    var out: MeshOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.world = wp;
    out.normal = wn;
    out.uv = v.uv;
    out.color = batch_u.color_level;
    out.gloss = batch_u.gloss_flags;
    out.view_normal = surface_normal((scene_u.view_mat * vec4<f32>(wn, 0.0)).xyz);
    return out;
}

@vertex
fn vs_toon_inst(v: MeshIn, inst: InstIn) -> MeshOut {
    let m = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
    let wp = (m * vec4<f32>(v.pos, 1.0)).xyz;
    let wn = surface_normal((m * vec4<f32>(v.normal, 0.0)).xyz);
    var out: MeshOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.world = wp;
    out.normal = wn;
    out.uv = v.uv;
    out.color = inst.color;
    out.gloss = inst.gloss;
    out.view_normal = surface_normal((scene_u.view_mat * vec4<f32>(wn, 0.0)).xyz);
    return out;
}

fn check_plinth_clip(world: vec3<f32>, clip_flag: f32) {
    if (clip_flag > 0.5) {
        let half = scene_u.kick_center_half.z;
        if (abs(world.x) > half || abs(world.z) > half) {
            discard;
        }
    }
}

@fragment
fn fs_toon(in: MeshOut) -> @location(0) vec4<f32> {
    check_plinth_clip(in.world, in.gloss.w);
    let diff = apply_snow_cover(in.color.rgb, in.world, in.normal);
    let lit = eval_machi_lighting(in.world, in.normal, diff, in.gloss.xy);
    return vec4<f32>(lit.total, 1.0);
}

@fragment
fn fs_toon_inst(in: MeshOut) -> @location(0) vec4<f32> {
    check_plinth_clip(in.world, batch_u.gloss_flags.w);
    // gloss.w > 0.5 => unlit HDR emissive (lights, bulbs, taxi lamp)
    if (in.gloss.w > 1.5) {
        // Motel marquee bulbs (`Hl`/`Ul`)
        let idx = in.gloss.z;
        let phase = fract((idx - scene_u.snow_params.z * 6.0) / 4.0);
        let on = step(0.5, phase);
        return vec4<f32>(in.color.rgb * mix(0.18, 1.9, on) * in.gloss.x, 1.0);
    }
    if (in.gloss.w > 0.5) {
        return vec4<f32>(in.color.rgb * in.gloss.z, 1.0);
    }
    let diff = apply_snow_cover(in.color.rgb, in.world, in.normal);
    let lit = eval_machi_lighting(in.world, in.normal, diff, in.gloss.xy);
    return vec4<f32>(lit.total, 1.0);
}

@fragment
fn fs_glow(in: MeshOut) -> @location(0) vec4<f32> {
    check_plinth_clip(in.world, in.gloss.w);
    return vec4<f32>(in.color.rgb * in.color.a, 1.0);
}

@fragment
fn fs_glass(in: MeshOut) -> @location(0) vec4<f32> {
    let diff = apply_snow_cover(in.color.rgb, in.world, in.normal);
    let lit = eval_machi_lighting(in.world, in.normal, diff, in.gloss.xy);
    return vec4<f32>(lit.total * in.color.a, in.color.a);
}

// ---------------------------------------------------------------------------
// 3. Wet Road / Concrete (`Xn` + `Zn` 1:1)
// ---------------------------------------------------------------------------

fn k_puddle(p: vec2<f32>, bias: f32) -> f32 {
    let off = scene_u.puddle_wind.xy;
    let n = k_noise(p * 0.62 + off) * 0.62 + k_noise(p * 1.7 - off * 1.3) * 0.38;
    let thresh = mix(0.78, 0.46, scene_u.snow_color.w) + bias;
    return smoothstep(thresh, thresh + 0.05, n);
}

fn k_ripple_layer(p: vec2<f32>, scale: f32, t: f32, salt: f32, rain: f32) -> vec3<f32> {
    let q = p * scale;
    let cell = floor(q);
    let center = cell + 0.22 + 0.56 * vec2<f32>(hash21(cell + salt), hash21(cell + salt + 7.13));
    let period = 0.75 + 0.9 * hash21(cell + salt + 3.31);
    let phase = fract(t / period + hash21(cell + salt + 11.7));
    let alive = step(hash21(cell + salt + floor(t / period + hash21(cell + salt + 11.7)) * 0.37), rain);
    let d = q - center;
    let dist = length(d);
    let radius = phase * 0.46;
    let band = 1.0 - smoothstep(0.0, 0.07, abs(dist - radius));
    let fade = (1.0 - phase) * alive;
    let wave = sin((dist - radius) * 48.0) * band * fade;
    return vec3<f32>(normalize(d + vec2<f32>(1e-4)) * wave, band * fade);
}

fn k_kick(p: vec2<f32>, age: f32, amp: f32) -> vec3<f32> {
    let a = max(age, 0.0);
    let d = p - scene_u.kick_center_half.xy;
    let dist = length(d);
    let radius = a * 6.50;
    let band = 1.0 - smoothstep(0.0, 0.18 + 0.3 * a, abs(dist - radius));
    let left = clamp(1.0 - a / 1.30, 0.0, 1.0);
    let fade = amp * left * left * step(0.0, age);
    let wave = sin((dist - radius) * 7.0) * band * fade;
    return vec3<f32>(normalize(d + vec2<f32>(1e-4)) * wave, band * fade);
}

fn k_reflect(uv: vec2<f32>, rough: f32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(reflect_tex));
    let reach = mix(10.0, 26.0, rough) / max(dims.y, 1.0);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var i = -4; i <= 4; i++) {
        let t = f32(i) / 4.0;
        let w = 1.0 - abs(t) * 0.75;
        let suv = clamp(uv + vec2<f32>(0.0, t * reach), vec2<f32>(0.002), vec2<f32>(0.998));
        sum += textureSampleLevel(reflect_tex, lin_samp, suv, 0.0).rgb * w;
        total += w;
    }
    return sum / (total * 0.6);
}

fn k_glint(p: vec2<f32>, t: f32) -> f32 {
    let q = p * 14.0;
    let cell = floor(q);
    let h = hash21(cell + 3.7);
    let period = 0.5 + h * 1.1;
    let beat = t / period + h * 7.0;
    let drop = floor(beat);
    let center = cell + 0.2 + 0.6 * vec2<f32>(hash21(cell + drop * 0.71), hash21(cell + drop * 1.37 + 9.1));
    let d = length(q - center);
    let aa = fwidth(d) + 1e-4;
    return (1.0 - smoothstep(0.16 - aa, 0.16 + aa, d)) * (1.0 - fract(beat)) * step(0.45, h);
}

@fragment
fn fs_wet(in: MeshOut) -> @location(0) vec4<f32> {
    let diff = apply_snow_cover(in.color.rgb, in.world, in.normal);
    let lit = eval_machi_lighting(in.world, in.normal, diff, in.gloss.xy);
    var out_rgb = lit.total;

    let wet = scene_u.snow_params.y;
    let rain = scene_u.snow_params.w;
    let snow = scene_u.snow_params.x;
    let t = scene_u.snow_params.z;

    if (wet > 0.0 || rain > 0.0) {
        let kp = in.world.xz;
        let puddle = k_puddle(kp, in.gloss.z) * smoothstep(0.15, 0.85, wet) * (1.0 - min(1.0, snow * 1.5));
        let ripple = k_ripple_layer(kp, 2.3, t, 0.0, rain) + k_ripple_layer(kp, 3.9, t * 1.13, 19.0, rain) * 0.7;

        var kick = vec3<f32>(0.0);
        if (any(scene_u.kick_amp > vec4<f32>(0.0))) {
            kick = k_kick(kp, scene_u.kick_age.x, scene_u.kick_amp.x)
                 + k_kick(kp, scene_u.kick_age.y, scene_u.kick_amp.y)
                 + k_kick(kp, scene_u.kick_age.z, scene_u.kick_amp.z)
                 + k_kick(kp, scene_u.kick_age.w, scene_u.kick_amp.w);
            kick *= smoothstep(0.10, 0.60, wet) * (1.0 - min(1.0, snow * 1.5));
        }

        let rc = scene_u.reflect_mat * vec4<f32>(in.world, 1.0);
        let wobble = vec2<f32>(k_noise(kp * 2.7 + 3.1), k_noise(kp * 2.7 - 11.4)) - 0.5;
        let ruv = rc.xy / max(rc.w, 1e-4)
            + ripple.xy * mix(0.004, 0.018, puddle)
            + wobble * mix(0.012, 0.005, puddle)
            + kick.xy * mix(0.09, 0.15, puddle);
        let refl_s = scene_u.view_up.w;
        var reflection = vec3<f32>(0.0);
        if (refl_s > 0.001) {
            reflection = k_reflect(ruv, 1.0 - puddle);
        }

        let lit_lum = dot(lit.direct_diffuse, vec3<f32>(0.299, 0.587, 0.114));
        let glint = k_glint(kp, t) * rain * smoothstep(0.03, 0.4, lit_lum) * (1.0 - min(1.0, snow * 1.5));
        let sky = scene_u.sky_bottom.rgb;

        let wet_rgb = out_rgb * mix(1.0, 0.62, wet) + reflection * refl_s * 0.7 * wet;
        let pool_rgb = out_rgb * 0.36 + sky * 0.16 + reflection * refl_s * 1.35 + ripple.z * sky * 0.6;
        out_rgb = mix(wet_rgb, pool_rgb, puddle) + glint * (vec3<f32>(lit_lum) * 3.0 + reflection);
        out_rgb += kick.z * (reflection * refl_s * 3.6 + sky * 2.4 + 0.24) * mix(0.6, 1.0, puddle);
    }

    return vec4<f32>(out_rgb, 1.0);
}

// ---------------------------------------------------------------------------
// 4. Textured Signs / LyricScreen / LED Ticker / Hologram / Nobori Flags
// ---------------------------------------------------------------------------

@vertex
fn vs_textured(v: MeshIn) -> MeshOut {
    var local_p = v.pos;
    // mode 8 = NoboriFlag (`ga` wave displacement along local +x from pole)
    let mode = i32(batch_u.gloss_flags.w + 0.5);
    if (mode == 8) {
        let u = clamp(v.uv.x, 0.0, 1.0);
        let px = u * 0.46;
        let t = scene_u.snow_params.z;
        let wind = batch_u.screen0.y;
        let phase = batch_u.screen0.x;
        let wave = sin(px * 7.0 - t * (3.2 + wind * 2.0) + phase + local_p.y * 1.3)
                 + 0.4 * sin(px * 13.0 - t * 5.1 + phase * 1.7);
        local_p.z += wave * u * (0.035 + 0.05 * wind);
        local_p.x -= abs(wave) * u * 0.012;
    }
    let wp = (batch_u.model * vec4<f32>(local_p, 1.0)).xyz;
    let wn = surface_normal((batch_u.model * vec4<f32>(v.normal, 0.0)).xyz);
    var out: MeshOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.world = wp;
    out.normal = wn;
    out.uv = v.uv;
    out.color = batch_u.color_level;
    out.gloss = batch_u.gloss_flags;
    out.view_normal = surface_normal((scene_u.view_mat * vec4<f32>(wn, 0.0)).xyz);
    return out;
}

@fragment
fn fs_textured(in: MeshOut) -> @location(0) vec4<f32> {
    let mode = i32(batch_u.gloss_flags.w + 0.5);

    if (mode == 4) {
        // LyricScreen (`Jo` exact 1:1 shader)
        let u_time = scene_u.snow_params.z;
        let u_glitch = batch_u.screen1.w;
        let u_cells = vec2<f32>(batch_u.screen3.w, batch_u.screen6.w);
        var uv = in.uv;
        let tear = snow_hash(vec2<f32>(floor(uv.y * 22.0) + floor(u_time * 24.0) * 7.0, 1.3));
        uv.x += (tear - 0.5) * 0.08 * u_glitch * step(0.62, tear);

        let cell_uv = in.uv * u_cells;
        let per_px = fwidth(cell_uv);
        let grid = 1.0 - smoothstep(0.3, 0.55, max(per_px.x, per_px.y));
        // Canvas Y=0 is top; GPU texture uv.y=0 is top of unlit, uv.y=0.5 is top of lit.
        // Wait: `build_lyric_screen_canvas` draws unlit at y in [0..box_h] (top half) and lit at y in [box_h..2*box_h] (bottom half),
        // and `push_plane` puts uv.y=0 at bottom-left, uv.y=1 at top-left!
        // Flipping v gives screen_v = 1.0 - in.uv.y (0=top, 1=bottom).
        let sv = 1.0 - uv.y;
        let split = 0.0008 + 0.006 * u_glitch;
        let unlit = textureSampleLevel(face_tex, face_samp, vec2<f32>(clamp(uv.x, 0.0, 1.0), sv * 0.5), 0.0);
        let lit_r = textureSampleLevel(face_tex, face_samp, vec2<f32>(clamp(uv.x + split, 0.0, 1.0), 0.5 + sv * 0.5), 0.0);
        let lit_g = textureSampleLevel(face_tex, face_samp, vec2<f32>(clamp(uv.x, 0.0, 1.0), 0.5 + sv * 0.5), 0.0);
        let lit_b = textureSampleLevel(face_tex, face_samp, vec2<f32>(clamp(uv.x - split, 0.0, 1.0), 0.5 + sv * 0.5), 0.0);

        let y_top = 1.0 - in.uv.y;
        let row_b = batch_u.screen0.xyz;
        let rev = batch_u.screen1.xyz;
        let reveal = select(select(rev.z, rev.y, y_top < row_b.y), rev.x, y_top < row_b.x);
        let snapped = (floor(in.uv.x * u_cells.x) + 0.5) / u_cells.x;
        let u_soft = batch_u.screen0.w;
        let on = 1.0 - smoothstep(reveal - u_soft, reveal + u_soft, mix(in.uv.x, snapped, grid));

        let edge = smoothstep(0.0, 0.03, in.uv.x) * smoothstep(1.0, 0.97, in.uv.x)
                 * smoothstep(0.0, 0.06, in.uv.y) * smoothstep(1.0, 0.94, in.uv.y);
        let u_base = batch_u.screen2.rgb;
        let base = u_base * (0.92 + 0.08 * smoothstep(1.0, 0.0, y_top)) * (0.8 + 0.2 * edge);
        var color = mix(base, unlit.rgb * batch_u.screen3.y, unlit.a);
        color = mix(color, vec3<f32>(lit_r.r, lit_g.g, lit_b.b) * batch_u.screen3.x, vec3<f32>(lit_r.a, lit_g.a, lit_b.a) * on);

        let f = fract(cell_uv) - 0.5;
        let gap = smoothstep(0.5, 0.38, abs(f.x)) * smoothstep(0.5, 0.36, abs(f.y));
        let stripe = clamp(1.6 - abs(vec3<f32>(fract(cell_uv.x) * 3.0) - vec3<f32>(0.5, 1.5, 2.5)) * 1.1, vec3<f32>(0.0), vec3<f32>(1.0)) * 2.0;
        let mask = gap * mix(vec3<f32>(1.0), stripe, 0.35) / 0.78;
        color *= mix(vec3<f32>(1.0), mask, grid * 0.8);

        let roll = fract(in.uv.y + u_time * 0.07);
        let rp = (roll - 0.5) * 9.0;
        color *= (1.0 + 0.045 * exp(-(rp * rp))) * (1.0 - 0.3 * u_glitch);
        color += (snow_hash(floor(cell_uv) + vec2<f32>(floor(u_time * 30.0), 3.7)) - 0.5) * 0.12 * u_glitch;
        color = max(color * batch_u.screen3.z, vec3<f32>(0.0));

        let swell_dx = vec4<f32>(in.uv.x) - batch_u.screen4;
        let swell = 1.0 - exp(-dot(batch_u.screen5, 0.2 + 0.8 * exp(-(swell_dx * swell_dx) * 10.0)));
        color = color * (1.0 + 0.85 * swell) + u_base * 0.5 * swell;

        let u_peak = batch_u.screen2.w;
        let peak = max(max(color.r, color.g), color.b);
        color *= min(1.0, (u_peak + 0.55 * swell) / max(peak, 1e-4));

        let fresnel = pow(1.0 - clamp(in.view_normal.z, 0.0, 1.0), 3.0);
        let glare = smoothstep(0.22, 0.0, abs(in.uv.x * 0.7 + in.uv.y * 0.9 - 1.05));
        color += batch_u.screen6.rgb * (0.035 + 0.22 * fresnel + 0.05 * glare);
        return vec4<f32>(color, 1.0);
    }

    if (mode == 5) {
        // LedTicker (`Eo` exact 1:1 shader)
        let u_scroll = batch_u.screen0.x;
        let u_used = batch_u.screen0.y;
        let u_window = batch_u.screen0.z;
        let u_dots = batch_u.screen0.w;
        let u_aspect = batch_u.screen1.x;
        let u_bright = batch_u.screen1.y;
        let grid = vec2<f32>(floor(u_dots * u_aspect), u_dots);
        let cell = floor(in.uv * grid);
        let f = fract(in.uv * grid) - 0.5;
        let sample_uv = (cell + 0.5) / grid;
        let u = fract(u_scroll + sample_uv.x * u_window) * u_used;
        let a = textureSampleLevel(face_tex, face_samp, vec2<f32>(u, 1.0 - sample_uv.y), 0.0).r;
        let dot_mask = 1.0 - smoothstep(0.28, 0.42, length(f));
        let off = vec3<f32>(0.025, 0.022, 0.03);
        let u_led = batch_u.color_level.rgb;
        let col = mix(off, mix(u_led * 0.08, u_led * 2.2, a) * u_bright, dot_mask);
        return vec4<f32>(col, 1.0);
    }

    if (mode == 6) {
        // HologramPanel (`wc` exact 1:1 shader, additive blend)
        let u_time = scene_u.snow_params.z;
        let u_glitch = batch_u.screen0.z;
        let u_aspect = batch_u.screen0.w;
        var uv = vec2<f32>(in.uv.x, 1.0 - in.uv.y);
        let band = floor(uv.y * 26.0);
        let tear = snow_hash(vec2<f32>(band + floor(u_time * 24.0) * 3.1, 7.1));
        uv.x += (tear - 0.5) * 0.06 * u_glitch * step(0.55, tear);
        let text = textureSampleLevel(face_tex, face_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
        let scan = 0.82 + 0.18 * sin(in.uv.y * 190.0 - u_time * 8.0);
        let sweep_at = (fract(in.uv.y - u_time * 0.22) - 0.5) * 7.0;
        let sweep = exp(-(sweep_at * sweep_at)) * 0.35;
        let edge = min(in.uv, 1.0 - in.uv) * vec2<f32>(u_aspect, 1.0);
        let frame = 1.0 - smoothstep(0.006, 0.016, min(edge.x, edge.y));
        let corner = step(min(edge.x, edge.y), 0.035) * step(max(edge.x, edge.y), 0.12);
        let fill = 0.07 + 0.06 * (1.0 - in.uv.y);
        let flicker = 0.9 + 0.1 * snow_hash(vec2<f32>(floor(u_time * 14.0), 2.3));
        let intensity = (text * 1.35 + frame * 0.5 + corner * 0.6 + fill) * scan * flicker + sweep * (0.15 + text * 0.4);
        return vec4<f32>(in.color.rgb * intensity * in.color.a * (1.0 - 0.4 * u_glitch), 1.0);
    }

    if (mode == 7) {
        // HologramBeam (`Tc`, additive)
        let u_time = scene_u.snow_params.z;
        let across = max(0.0, 1.0 - abs(in.uv.x - 0.5) * 2.0);
        let streak = 0.75 + 0.25 * sin(in.uv.x * 40.0 + u_time * 1.3) * sin(in.uv.y * 9.0 - u_time * 3.0);
        let alpha = pow(across, 1.5) * (0.35 + 0.65 * (1.0 - in.uv.y)) * streak;
        return vec4<f32>(in.color.rgb * alpha * 0.3 * in.color.a, 1.0);
    }

    // Atlas / Pylon / Vacancy / Nobori Flag
    let atlas_uv = mix(batch_u.uv_rect.xy, batch_u.uv_rect.zw, vec2<f32>(in.uv.x, 1.0 - in.uv.y));
    let tex = textureSampleLevel(face_tex, face_samp, atlas_uv, 0.0);

    if (mode == 1) {
        // SignAtlasAdditive
        return vec4<f32>(tex.rgb * in.color.a, 1.0);
    }
    if (mode == 8) {
        // NoboriFlag: toon-lit fabric + 0.18 emissive glow
        let lit = eval_machi_lighting(in.world, in.normal, tex.rgb, vec2<f32>(0.0, 0.16));
        return vec4<f32>(lit.total + tex.rgb * 0.18, 1.0);
    }
    // SignAtlas / StationPylon / StationVacancy: self-lit bright display sign (`MeshBasicMaterial * level`)
    return vec4<f32>(tex.rgb * in.color.a, 1.0);
}

// ---------------------------------------------------------------------------
// 5. Light Pools, Volumetric Light Cones (`La`), Steam Puffs (`Ba`), Weather (`Ei`)
// ---------------------------------------------------------------------------

@fragment
fn fs_light_pool(in: MeshOut) -> @location(0) vec4<f32> {
    let t = textureSampleLevel(face_tex, face_samp, in.uv, 0.0);
    if (in.gloss.w > 0.5) {
        // Car shadow quad (normal alpha blend dark disc)
        let a = t.a * in.color.a;
        return vec4<f32>(0.0, 0.0, 0.0, a);
    }
    // Additive radial pool
    return vec4<f32>(t.rgb * in.color.rgb * in.color.a, 1.0);
}

@fragment
fn fs_light_cone(in: MeshOut) -> @location(0) vec4<f32> {
    let facing = abs(in.view_normal.z);
    let axial = pow(clamp(in.uv.y, 0.0, 1.0), 1.6);
    let t = scene_u.snow_params.z;
    let haze = 0.7 + 0.6 * snow_noise(vec2<f32>(in.world.x * 1.3 + in.world.z, in.world.y * 2.0 - t * 0.6));
    let gain = in.gloss.z;
    let alpha = facing * facing * axial * haze * gain * in.color.a;
    return vec4<f32>(in.color.rgb * alpha, 1.0);
}

struct WeatherOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) v0: f32,
    @location(2) v1: f32,
}

fn k_ground(p: vec2<f32>) -> f32 {
    var g = scene_u.kick_center_half.w;
    for (var i = 0; i < 4; i++) {
        let r = scene_u.roofs[i];
        if (p.x > r.x && p.x < r.z && p.y > r.y && p.y < r.w) {
            g = max(g, scene_u.roof_y[i]);
        }
    }
    return g;
}

@vertex
fn vs_steam(@builtin(vertex_index) vid: u32, @location(0) source: vec4<f32>, @location(1) seed: vec2<f32>) -> WeatherOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    let c = corners[vid];
    let t = scene_u.snow_params.z;
    let life = fract(t / source.w + seed.x);
    let rise = life * 1.6;
    let wind = scene_u.puddle_wind.zw * 0.06;
    let center = source.xyz + vec3<f32>(wind.x * life * 1.8 + sin(life * 6.0 + seed.x * 20.0) * 0.08, rise, wind.y * life * 1.8);
    let size = (0.25 + life * 0.9) * seed.y;
    let right = vec3<f32>(scene_u.view_mat[0][0], scene_u.view_mat[1][0], scene_u.view_mat[2][0]);
    let up = vec3<f32>(scene_u.view_mat[0][1], scene_u.view_mat[1][1], scene_u.view_mat[2][1]);
    let wp = center + (right * c.x + up * c.y) * size;
    var out: WeatherOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.uv = c + 0.5;
    out.v0 = smoothstep(0.0, 0.15, life) * (1.0 - smoothstep(0.55, 1.0, life));
    out.v1 = seed.x * 31.0;
    return out;
}

@fragment
fn fs_steam(in: WeatherOut) -> @location(0) vec4<f32> {
    let c = in.uv - 0.5;
    let shape = 1.0 - smoothstep(0.15, 0.5, length(c));
    let t = scene_u.snow_params.z;
    let puff = snow_noise(in.uv * 3.0 + vec2<f32>(in.v1, t * 0.2)) * 0.6 + snow_noise(in.uv * 6.5 - vec2<f32>(t * 0.3, in.v1)) * 0.4;
    let alpha = shape * smoothstep(0.25, 0.75, puff) * in.v0;
    let steam_col = mix(scene_u.sky_bottom.rgb, vec3<f32>(0.73, 0.77, 0.85), 0.5) * 0.32;
    return vec4<f32>(steam_col * alpha, 1.0);
}

@vertex
fn vs_rain(@builtin(vertex_index) vid: u32, @location(0) seed: vec4<f32>) -> WeatherOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, 0.0), vec2<f32>(0.5, 0.0), vec2<f32>(0.5, 1.0),
        vec2<f32>(-0.5, 0.0), vec2<f32>(0.5, 1.0), vec2<f32>(-0.5, 1.0),
    );
    let c = corners[vid];
    let t = scene_u.snow_params.z;
    let base = seed.xy;
    let ground = k_ground(base);
    let fall = 9.5 - ground;
    let speed = 11.0 * (0.85 + 0.3 * seed.w);
    let y = 9.5 - ((t * speed + seed.z * fall) % fall);
    let drop = 9.5 - y;
    let wind = scene_u.puddle_wind.zw;
    let head = vec3<f32>(base.x + wind.x * drop, y, base.y + wind.y * drop);
    let dir = normalize(vec3<f32>(-wind.x, 1.0, -wind.y));
    let right = vec3<f32>(scene_u.view_mat[0][0], scene_u.view_mat[1][0], scene_u.view_mat[2][0]);
    var wp = head + dir * 0.42 * c.y * (0.75 + 0.5 * seed.w) + right * c.x * 0.015;
    wp.y = max(wp.y, ground);
    let half = scene_u.kick_center_half.z;
    let inside = step(abs(head.x), half + 0.1) * step(abs(head.z), half + 0.1);
    let visible = step(seed.w, scene_u.weather_params.x);
    var glint = 0.0;
    for (var i = 0; i < 3; i++) {
        let g = scene_u.glints[i];
        let d = head - g.xyz;
        glint += exp(-dot(d, d) / max(g.w * g.w, 1e-4));
    }
    var out: WeatherOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.uv = vec2<f32>(c.x + 0.5, c.y);
    out.v0 = (1.0 - c.y * 0.85) * inside * visible * smoothstep(0.0, 0.6, y - ground);
    out.v1 = glint;
    return out;
}

@fragment
fn fs_rain(in: WeatherOut) -> @location(0) vec4<f32> {
    let glint = min(1.0, in.v1);
    let col = mix(scene_u.weather_color0.rgb, scene_u.weather_color1.rgb, glint) * (1.0 + 2.2 * glint);
    return vec4<f32>(col * in.v0 * scene_u.weather_color1.w, 1.0);
}

@vertex
fn vs_splash(@builtin(vertex_index) vid: u32, @location(0) seed: vec4<f32>) -> WeatherOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    let c = corners[vid];
    let t = scene_u.snow_params.z;
    let cycle = t * 1.6 * (0.8 + 0.4 * seed.w) + seed.z;
    let idx = floor(cycle);
    let life = fract(cycle);
    let half = scene_u.kick_center_half.z;
    let p = (vec2<f32>(
        fract(sin(idx * 12.9898 + seed.x * 78.233) * 43758.5453),
        fract(sin(idx * 39.346 + seed.y * 11.135) * 43758.5453),
    ) * 2.0 - 1.0) * (half - 0.05);
    let ground = k_ground(p);
    let visible = step(seed.w, scene_u.weather_params.y);
    let size = (0.06 + 0.24 * life) * visible;
    let wp = vec3<f32>(p.x + c.x * size, ground + 0.012, p.y + c.y * size);
    var out: WeatherOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.uv = c + 0.5;
    out.v0 = life;
    out.v1 = visible;
    return out;
}

@fragment
fn fs_splash(in: WeatherOut) -> @location(0) vec4<f32> {
    let d = length(in.uv - 0.5) * 2.0;
    let ring = smoothstep(0.62, 0.86, d) * (1.0 - smoothstep(0.86, 1.0, d));
    let alpha = ring * (1.0 - in.v0) * 1.1 * in.v1;
    return vec4<f32>(scene_u.weather_color2.rgb * alpha, 1.0);
}

@vertex
fn vs_drip(@builtin(vertex_index) vid: u32, @location(0) drip: vec4<f32>, @location(1) timing: vec2<f32>) -> WeatherOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    let c = corners[vid];
    let height = max(drip.z - drip.w, 0.05);
    let fall_time = sqrt(2.0 * height / 9.8);
    let splash_time = 0.28;
    let t = (scene_u.snow_params.z + timing.y * timing.x) % timing.x;
    let right = vec3<f32>(scene_u.view_mat[0][0], scene_u.view_mat[1][0], scene_u.view_mat[2][0]);
    var wp = vec3<f32>(0.0, -50.0, 0.0);
    var mode = 0.0;
    var fade = 0.0;
    if (t < fall_time) {
        let y = drip.z - 0.5 * 9.8 * t * t;
        let stretch = 0.03 + 0.05 * (t / fall_time);
        wp = vec3<f32>(drip.x, y, drip.y) + right * c.x * 0.026 + vec3<f32>(0.0, 1.0, 0.0) * c.y * stretch;
        fade = 1.0;
    } else if (t < fall_time + splash_time) {
        let s = (t - fall_time) / splash_time;
        wp = vec3<f32>(drip.x + c.x * (0.05 + 0.16 * s), drip.w + 0.014, drip.y + c.y * (0.05 + 0.16 * s));
        mode = 1.0;
        fade = 1.0 - s;
    }
    var out: WeatherOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.uv = c + 0.5;
    out.v0 = mode;
    out.v1 = fade;
    return out;
}

@fragment
fn fs_drip(in: WeatherOut) -> @location(0) vec4<f32> {
    let c = in.uv - 0.5;
    var alpha = 0.0;
    if (in.v0 < 0.5) {
        alpha = 1.0 - smoothstep(0.3, 0.5, length(c * vec2<f32>(1.0, 0.55)));
    } else {
        let d = length(c) * 2.0;
        alpha = smoothstep(0.6, 0.85, d) * (1.0 - smoothstep(0.85, 1.0, d)) * 0.8;
    }
    return vec4<f32>(scene_u.weather_color3.rgb * alpha * in.v1 * 1.3 * scene_u.weather_color0.w, 1.0);
}

@vertex
fn vs_snow(@builtin(vertex_index) vid: u32, @location(0) seed: vec4<f32>) -> WeatherOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    let c = corners[vid];
    let t = scene_u.snow_params.z;
    let base = seed.xy;
    let ground = k_ground(base);
    let fall = 9.5 - ground;
    let speed = 0.75 + 0.45 * seed.w;
    let y = 9.5 - ((t * speed + seed.z * fall) % fall);
    let drop = 9.5 - y;
    let sway = sin(t * 1.1 + seed.z * 40.0) * 0.22 + sin(t * 2.3 + seed.w * 23.0) * 0.08;
    let wind = scene_u.puddle_wind.zw;
    let center = vec3<f32>(base.x + wind.x * drop * 0.6 + sway, y, base.y + wind.y * drop * 0.6 + sway * 0.6);
    let half = scene_u.kick_center_half.z;
    let inside = step(abs(center.x), half + 0.1) * step(abs(center.z), half + 0.1);
    let visible = step(seed.w, scene_u.weather_params.z);
    let world_sz = (0.045 + 0.055 * seed.w) * visible;
    let right = vec3<f32>(scene_u.view_mat[0][0], scene_u.view_mat[1][0], scene_u.view_mat[2][0]);
    let up = vec3<f32>(scene_u.view_mat[0][1], scene_u.view_mat[1][1], scene_u.view_mat[2][1]);
    let wp = center + (right * c.x + up * c.y) * world_sz;
    var glint = 0.0;
    for (var i = 0; i < 3; i++) {
        let g = scene_u.glints[i];
        let d = center - g.xyz;
        glint += exp(-dot(d, d) / max(g.w * g.w, 1e-4));
    }
    var out: WeatherOut;
    out.pos = scene_u.view_proj * vec4<f32>(wp, 1.0);
    out.uv = c + 0.5;
    out.v0 = inside * visible * smoothstep(0.0, 0.35, y - ground);
    out.v1 = glint;
    return out;
}

@fragment
fn fs_snow(in: WeatherOut) -> @location(0) vec4<f32> {
    let d = length(in.uv - 0.5) * 2.0;
    let alpha = (1.0 - smoothstep(0.35, 1.0, d)) * in.v0 * 0.9;
    if (alpha < 0.01) {
        discard;
    }
    let col = mix(scene_u.weather_color4.rgb, scene_u.weather_color1.rgb, min(1.0, in.v1) * 0.6);
    return vec4<f32>(col * alpha, alpha);
}

// ---------------------------------------------------------------------------
// 6. Post-Processing Pipeline (`mr`, `Dr`, `vr`, `Rr`, `Ir`)
// ---------------------------------------------------------------------------

struct PostUniform {
    proj_inv: mat4x4<f32>,
    cam_world: mat4x4<f32>,
    texel_aspect: vec4<f32>,   // [1/w, 1/h, aspect, depth_range]
    ink_params: vec4<f32>,     // [ink_r, ink_g, ink_b, ink_strength]
    ink_thresh: vec4<f32>,     // [ink_scale, threshold, time, stars]
    mist_color: vec4<f32>,     // rgb, mist_amount
    mist_wind: vec4<f32>,      // [mist_height, wind_x, wind_z, haze]
    haze_range: vec4<f32>,     // [haze_near, haze_far, lightning, cloud_amount]
    cloud_color: vec4<f32>,    // rgb, bloom_strength
    light_col: vec4<f32>,      // lightning rgb, streak_strength
    glow_a: vec4<f32>,         // x, y, z, radius
    glow_col_a: vec4<f32>,     // rgb, apply_srgb
    glow_b: vec4<f32>,         // x, y, z, radius
    glow_col_b: vec4<f32>,     // rgb, cutout_mode
    dof_params: vec4<f32>,     // [focus, focus_band, focus_falloff, coc_radius]
    dof_extra: vec4<f32>,      // [tilt_radius, dof_mix, blend_lo, blend_hi]
    bokeh_cfg: vec4<f32>,      // [max_coc, level_scale, taps, fade]
    lens_fx: vec4<f32>,        // [aberration, vignette, grain, step_or_thresh]
    blur_dir: vec4<f32>,       // [dir_x, dir_y, inv_w, inv_h]
    streak_tint: vec4<f32>,    // [r, g, b, spread_x]
}

@group(0) @binding(0) var<uniform> post_u: PostUniform;
@group(0) @binding(1) var tex_a: texture_2d<f32>;
@group(0) @binding(2) var tex_b: texture_2d<f32>;
@group(0) @binding(3) var tex_c: texture_2d<f32>;
@group(0) @binding(4) var tex_depth: texture_depth_2d;
@group(0) @binding(5) var post_samp: sampler;

fn p_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn p_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(p_hash(i), p_hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(p_hash(i + vec2<f32>(0.0, 1.0)), p_hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn p_fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var val = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i++) {
        val += amp * p_noise(p);
        p = p * 2.03 + vec2<f32>(17.1, 9.2);
        amp *= 0.5;
    }
    return val;
}

fn depth_at_uv(uv: vec2<f32>) -> f32 {
    let dims = vec2<f32>(textureDimensions(tex_depth));
    let xy = clamp(vec2<i32>(uv * dims), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
    return textureLoad(tex_depth, xy, 0);
}

@fragment
fn fs_atmosphere(in: FullOut) -> @location(0) vec4<f32> {
    let color = textureSampleLevel(tex_a, post_samp, in.uv, 0.0);
    let raw = depth_at_uv(in.uv);
    let d_range = post_u.texel_aspect.w;
    let d = raw * d_range;
    let sky = raw > 0.9999;

    let ink_step = post_u.texel_aspect.xy * post_u.ink_thresh.x;
    let l = depth_at_uv(in.uv - vec2<f32>(ink_step.x, 0.0)) * d_range;
    let r = depth_at_uv(in.uv + vec2<f32>(ink_step.x, 0.0)) * d_range;
    let u = depth_at_uv(in.uv + vec2<f32>(0.0, ink_step.y)) * d_range;
    let b = depth_at_uv(in.uv - vec2<f32>(0.0, ink_step.y)) * d_range;
    let lu = depth_at_uv(in.uv + vec2<f32>(-ink_step.x, ink_step.y)) * d_range;
    let rb = depth_at_uv(in.uv + vec2<f32>(ink_step.x, -ink_step.y)) * d_range;
    let ru = depth_at_uv(in.uv + ink_step) * d_range;
    let lb = depth_at_uv(in.uv - ink_step) * d_range;
    let laplace = abs(l + r - 2.0 * d) + abs(u + b - 2.0 * d) + 0.5 * (abs(lu + rb - 2.0 * d) + abs(ru + lb - 2.0 * d));
    let line = smoothstep(post_u.ink_thresh.y, post_u.ink_thresh.y * 2.6, laplace) * select(1.0, 0.0, sky);
    var rgb = mix(color.rgb, post_u.ink_params.rgb, line * post_u.ink_params.w);

    let t = post_u.ink_thresh.z;
    let haze = post_u.mist_wind.w;
    let lightning = post_u.haze_range.z;

    if (sky) {
        if (post_u.glow_col_b.w < 0.5) {
            let p = vec2<f32>(in.uv.x * post_u.texel_aspect.z, 1.0 - in.uv.y) * 2.4 + vec2<f32>(t * 0.012, 0.0);
            let cloud_amt = post_u.haze_range.w;
            let cloud = smoothstep(mix(0.62, 0.38, cloud_amt), 0.85, p_fbm(p)) * smoothstep(0.0, 0.55, 1.0 - in.uv.y) * (0.35 + 0.65 * cloud_amt);
            let wisp = smoothstep(0.55, 0.9, p_fbm(p * 2.3 + vec2<f32>(t * 0.02, 3.1))) * (0.5 + 0.5 * cloud_amt);
            rgb += post_u.cloud_color.rgb * (cloud * 0.55 + wisp * 0.18);
            rgb += post_u.light_col.rgb * lightning * (0.18 + 1.1 * cloud + 0.4 * wisp);
            rgb = mix(rgb, post_u.mist_color.rgb, haze * 0.7);
        }
    } else {
        // Reconstruct world coords (`raw` depth is [0..1] in wgpu ortho projection!)
        let ndc = vec4<f32>(in.uv.x * 2.0 - 1.0, (1.0 - in.uv.y) * 2.0 - 1.0, raw, 1.0);
        var view = post_u.proj_inv * ndc;
        view /= max(abs(view.w), 1e-5);
        let world = (post_u.cam_world * view).xyz;
        let height = max(world.y, 0.0);
        let wind = post_u.mist_wind.yz;
        let drift = p_fbm(world.xz * 0.32 + wind * t) * 0.65 + p_fbm(world.xz * 0.9 - wind * t * 1.7) * 0.35;
        let density = post_u.mist_color.w * exp(-height / max(post_u.mist_wind.x, 0.05)) * (0.35 + 0.9 * drift);
        let da = world.xz - post_u.glow_a.xz;
        let db = world.xz - post_u.glow_b.xz;
        let lit_mist = post_u.mist_color.rgb
            + post_u.glow_col_a.rgb * exp(-dot(da, da) / max(post_u.glow_a.w * post_u.glow_a.w, 0.1)) * exp(-height / 2.2)
            + post_u.glow_col_b.rgb * exp(-dot(db, db) / max(post_u.glow_b.w * post_u.glow_b.w, 0.1)) * exp(-height / 3.0);
        rgb = mix(rgb, lit_mist, clamp(density, 0.0, 0.85));
        rgb = mix(rgb, post_u.mist_color.rgb, haze * (0.3 + 0.7 * smoothstep(post_u.haze_range.x, post_u.haze_range.y, d)));
        rgb += rgb * lightning * 0.18;
    }

    return vec4<f32>(rgb, color.a);
}

fn machi_lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn bright_sample(uv: vec2<f32>, thresh: f32) -> vec3<f32> {
    let t = textureSampleLevel(tex_a, post_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    return t * smoothstep(thresh, thresh + 0.02, machi_lum(t));
}

@fragment
fn fs_bloom_bright(in: FullOut) -> @location(0) vec4<f32> {
    let sp = post_u.texel_aspect.xy;
    let th = post_u.lens_fx.w;
    let c = (bright_sample(in.uv - sp, th)
           + bright_sample(in.uv + vec2<f32>(sp.x, -sp.y), th)
           + bright_sample(in.uv + vec2<f32>(-sp.x, sp.y), th)
           + bright_sample(in.uv + sp, th)) * 0.25;
    return vec4<f32>(c, 1.0);
}

@fragment
fn fs_bloom_blur(in: FullOut) -> @location(0) vec4<f32> {
    let step = post_u.blur_dir.xy * post_u.blur_dir.zw;
    // 9-tap separable Gaussian approximation
    var sum = textureSampleLevel(tex_a, post_samp, in.uv, 0.0).rgb * 0.227027;
    let o1 = step * 1.384615;
    let o2 = step * 3.230769;
    sum += (textureSampleLevel(tex_a, post_samp, clamp(in.uv + o1, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
          + textureSampleLevel(tex_a, post_samp, clamp(in.uv - o1, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb) * 0.316216;
    sum += (textureSampleLevel(tex_a, post_samp, clamp(in.uv + o2, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
          + textureSampleLevel(tex_a, post_samp, clamp(in.uv - o2, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb) * 0.070270;
    return vec4<f32>(sum, 1.0);
}

@fragment
fn fs_bloom_combine(in: FullOut) -> @location(0) vec4<f32> {
    // Combine bloom mip `tex_a` with lower mip `tex_b` or just weighted sum * bloomStrength
    let c0 = textureSampleLevel(tex_a, post_samp, in.uv, 0.0).rgb;
    let c1 = textureSampleLevel(tex_b, post_samp, in.uv, 0.0).rgb;
    let c2 = textureSampleLevel(tex_c, post_samp, in.uv, 0.0).rgb;
    let bloom = (c0 * 0.45 + c1 * 0.35 + c2 * 0.25) * post_u.cloud_color.w;
    return vec4<f32>(bloom, 1.0);
}

fn machi_sample_b(uv_in: vec2<f32>) -> vec3<f32> {
    let uv = clamp(uv_in, vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSampleLevel(tex_a, post_samp, uv, 0.0).rgb
         + textureSampleLevel(tex_b, post_samp, uv, 0.0).rgb;
}

@fragment
fn fs_streak_bright(in: FullOut) -> @location(0) vec4<f32> {
    let tx = post_u.texel_aspect.xy;
    let c = (machi_sample_b(in.uv + tx * vec2<f32>(-1.0, -1.0))
           + machi_sample_b(in.uv + tx * vec2<f32>(1.0, -1.0))
           + machi_sample_b(in.uv + tx * vec2<f32>(-1.0, 1.0))
           + machi_sample_b(in.uv + tx * vec2<f32>(1.0, 1.0))) * 0.25;
    let lum = machi_lum(c);
    let th = post_u.lens_fx.w;
    return vec4<f32>(c * smoothstep(th, th + 0.5, lum), 1.0);
}

@fragment
fn fs_streak_blur(in: FullOut) -> @location(0) vec4<f32> {
    let step = post_u.blur_dir.xy;
    var sum = textureSampleLevel(tex_a, post_samp, in.uv, 0.0).rgb * 0.2;
    let w = array<f32, 4>(0.17, 0.13, 0.08, 0.04);
    for (var i = 0; i < 4; i++) {
        let off = step * f32(i + 1);
        sum += (textureSampleLevel(tex_a, post_samp, clamp(in.uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
              + textureSampleLevel(tex_a, post_samp, clamp(in.uv - off, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb) * w[i];
    }
    return vec4<f32>(sum, 1.0);
}

// ---------------------------------------------------------------------------
// 7. Depth of Field Bokeh (`Mr`, `Nr`, `Pr`, `Fr`) & Final Output (`Ir`)
// ---------------------------------------------------------------------------

fn machi_coc(depth01: f32, uv: vec2<f32>) -> f32 {
    let d = depth01 * post_u.texel_aspect.w;
    let offset = d - post_u.dof_params.x;
    let coc = smoothstep(post_u.dof_params.y, post_u.dof_params.y + post_u.dof_params.z, abs(offset))
            * post_u.dof_params.w * select(1.0, -1.0, offset < 0.0);
    let tilt = smoothstep(0.2, 0.55, abs(uv.y - 0.5)) * post_u.dof_extra.x;
    return select(tilt, coc, abs(coc) >= tilt);
}

fn machi_glowed(uv: vec2<f32>) -> vec3<f32> {
    let suv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    return textureSampleLevel(tex_a, post_samp, suv, 0.0).rgb
         + textureSampleLevel(tex_b, post_samp, suv, 0.0).rgb
         + textureSampleLevel(tex_c, post_samp, suv, 0.0).rgb * post_u.streak_tint.rgb * post_u.light_col.w;
}

fn widest(a: f32, b: f32) -> f32 {
    return select(b, a, abs(a) >= abs(b));
}

@fragment
fn fs_dof_prefilter(in: FullOut) -> @location(0) vec4<f32> {
    let o = post_u.texel_aspect.xy * 0.5;
    let p0 = in.uv + vec2<f32>(-o.x, -o.y);
    let p1 = in.uv + vec2<f32>(o.x, -o.y);
    let p2 = in.uv + vec2<f32>(-o.x, o.y);
    let p3 = in.uv + vec2<f32>(o.x, o.y);
    let d0 = depth_at_uv(p0);
    let d1 = depth_at_uv(p1);
    let d2 = depth_at_uv(p2);
    let d3 = depth_at_uv(p3);
    if (post_u.glow_col_b.w > 0.5) {
        let h0 = step(d0, 0.9999);
        let h1 = step(d1, 0.9999);
        let h2 = step(d2, 0.9999);
        let h3 = step(d3, 0.9999);
        let hits = h0 + h1 + h2 + h3;
        var color = (machi_glowed(p0) + machi_glowed(p1) + machi_glowed(p2) + machi_glowed(p3)) * 0.25;
        if (hits > 0.0) {
            color = (machi_glowed(p0) * h0 + machi_glowed(p1) * h1 + machi_glowed(p2) * h2 + machi_glowed(p3) * h3) / hits;
        }
        let coc = widest(widest(machi_coc(d0, p0) * h0, machi_coc(d1, p1) * h1), widest(machi_coc(d2, p2) * h2, machi_coc(d3, p3) * h3));
        return vec4<f32>(color, coc);
    }
    let color = (machi_glowed(p0) + machi_glowed(p1) + machi_glowed(p2) + machi_glowed(p3)) * 0.25;
    let coc = widest(widest(machi_coc(d0, p0), machi_coc(d1, p1)), widest(machi_coc(d2, p2), machi_coc(d3, p3)));
    return vec4<f32>(color, coc);
}

@fragment
fn fs_dof_down(in: FullOut) -> @location(0) vec4<f32> {
    let o = post_u.blur_dir.xy * 0.5;
    let s0 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(-o.x, -o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s1 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(o.x, -o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s2 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(-o.x, o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s3 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(o.x, o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return vec4<f32>((s0.rgb + s1.rgb + s2.rgb + s3.rgb) * 0.25, widest(widest(s0.a, s1.a), widest(s2.a, s3.a)));
}

@fragment
fn fs_dof_gather(in: FullOut) -> @location(0) vec4<f32> {
    let center = textureSampleLevel(tex_a, post_samp, in.uv, 0.0);
    let u_level_scale = post_u.bokeh_cfg.y;
    let u_max_coc = post_u.bokeh_cfg.x;
    let u_taps = post_u.bokeh_cfg.z;
    let center_coc = center.a / max(u_level_scale, 1.0);
    let golden = mat2x2<f32>(vec2<f32>(-0.73736888, 0.67549029), vec2<f32>(-0.67549029, -0.73736888));
    let margin = 1.2;
    let texel = post_u.blur_dir.xy;
    var far = vec4<f32>(0.0);
    var near = vec4<f32>(0.0);
    var dir = vec2<f32>(1.0, 0.0);
    for (var i = 0; i < 48; i++) {
        if (f32(i) >= u_taps) {
            break;
        }
        let radius = sqrt((f32(i) + 0.5) / u_taps) * u_max_coc;
        let tap = textureSampleLevel(tex_a, post_samp, clamp(in.uv + dir * radius * texel, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
        dir = golden * dir;
        let tap_coc = tap.a / max(u_level_scale, 1.0);
        let far_coc = max(min(center_coc, tap_coc), 0.0);
        let far_w = clamp((far_coc - radius + margin) / margin, 0.0, 1.0);
        let near_w = clamp((-tap_coc - radius + margin) / margin, 0.0, 1.0) * step(1.0, -tap_coc);
        far += vec4<f32>(tap.rgb, 1.0) * far_w;
        near += vec4<f32>(tap.rgb, 1.0) * near_w;
    }
    let far_col = select(center.rgb, far.rgb / far.a, far.a > 0.0);
    let near_col = select(center.rgb, near.rgb / near.a, near.a > 0.0);
    let near_alpha = clamp(near.a * PI / max(u_taps, 1.0), 0.0, 1.0);
    return vec4<f32>(mix(far_col, near_col, near_alpha), near_alpha);
}

@fragment
fn fs_dof_tent(in: FullOut) -> @location(0) vec4<f32> {
    let o = post_u.blur_dir.xy * 0.5;
    let s0 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(-o.x, -o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s1 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(o.x, -o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s2 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(-o.x, o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s3 = textureSampleLevel(tex_a, post_samp, clamp(in.uv + vec2<f32>(o.x, o.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return (s0 + s1 + s2 + s3) * 0.25;
}

fn neutral_tone_mapping(color_in: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.8 - 0.04;
    let desaturation = 0.15;
    var color = color_in;
    let x = min(color.r, min(color.g, color.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    color -= vec3<f32>(offset);
    let peak = max(color.r, max(color.g, color.b));
    if (peak < start_compression) {
        return color;
    }
    let d = 1.0 - start_compression;
    let new_peak = 1.0 - d * d / (peak + d - start_compression);
    color *= new_peak / max(peak, 1e-5);
    let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
    return mix(color, vec3<f32>(new_peak), g);
}

fn linear_to_srgb_chan(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return c * 12.92;
    }
    return 1.055 * pow(max(c, 0.0), 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_lens_output(in: FullOut) -> @location(0) vec4<f32> {
    let centered = in.uv - 0.5;
    let edge = dot(centered, centered);
    let shift = centered * edge * post_u.lens_fx.x;

    // Sample lit + bloom + streak (`tex_a` = lit, `tex_b` = bloom, `tex_c` = streak) with radial chromatic aberration!
    // And read bokeh from `tex_depth`/or pass `tex_c`? Wait: we passed `tex_a=lit`, `tex_b=bloom`, `tex_c=bokeh` OR pre-merged!
    // Let's keep `tex_a = lit`, `tex_b = bloom_plus_streak`, `tex_c = bokeh`!
    let sharp = vec3<f32>(
        machi_sample_b(in.uv + shift).r,
        machi_sample_b(in.uv).g,
        machi_sample_b(in.uv - shift).b,
    );
    let bokeh = textureSampleLevel(tex_c, post_samp, in.uv, 0.0);
    let depth01 = depth_at_uv(in.uv);
    let own = smoothstep(post_u.dof_extra.z, post_u.dof_extra.w, abs(machi_coc(depth01, in.uv)));
    let amount = (own + bokeh.a - own * bokeh.a) * post_u.dof_extra.y;
    var color = mix(sharp, bokeh.rgb, clamp(amount, 0.0, 1.0));

    let stars = post_u.ink_thresh.w;
    let t = post_u.ink_thresh.z;
    let aspect = post_u.texel_aspect.z;
    if (post_u.glow_col_b.w < 0.5 && stars > 0.001 && depth01 > 0.9999) {
        let sp = vec2<f32>(in.uv.x * aspect, 1.0 - in.uv.y) * 140.0;
        let cell = floor(sp);
        let star_seed = p_hash(cell);
        let star_at = vec2<f32>(p_hash(cell + 3.7), p_hash(cell + 9.1)) * 0.6 + 0.2;
        let star = step(0.984, star_seed) * smoothstep(0.24, 0.0, length(fract(sp) - star_at))
                 * (0.55 + 0.45 * sin(t * (0.8 + star_seed * 3.0) + star_seed * 60.0));
        color += vec3<f32>(0.85, 0.9, 1.0) * star * stars * 1.3 * smoothstep(0.1, 0.55, 1.0 - in.uv.y);
    }

    let v = centered * vec2<f32>(aspect, 1.0);
    let vignette = smoothstep(1.15, 0.35, length(v) * 1.15);
    color *= mix(1.0, vignette, post_u.lens_fx.y);

    let grain = p_hash(in.uv * vec2<f32>(1733.0, 977.0) + vec2<f32>(fract(t * 7.31), 0.17)) - 0.5;
    color += grain * post_u.lens_fx.z * (0.25 + dot(color, vec3<f32>(0.3333)));

    let fade = post_u.bokeh_cfg.w;
    var alpha = 1.0;
    if (post_u.glow_col_b.w > 0.5) {
        let cov = clamp(textureSampleLevel(tex_a, post_samp, in.uv, 0.0).a, 0.0, 1.0);
        alpha = select(cov, 0.0, depth01 > 0.9999) * fade;
        color = max(color, vec3<f32>(0.0)) * alpha;
    } else {
        color = max(color, vec3<f32>(0.0)) * fade;
    }

    color = neutral_tone_mapping(color);
    if (post_u.glow_col_a.w > 0.5) {
        color = vec3<f32>(
            linear_to_srgb_chan(color.r),
            linear_to_srgb_chan(color.g),
            linear_to_srgb_chan(color.b),
        );
    }
    return vec4<f32>(color, alpha);
}

@fragment
fn fs_glow_merge(in: FullOut) -> @location(0) vec4<f32> {
    let bloom = textureSampleLevel(tex_a, post_samp, in.uv, 0.0).rgb;
    let streak = textureSampleLevel(tex_b, post_samp, in.uv, 0.0).rgb * post_u.streak_tint.rgb * post_u.light_col.w;
    return vec4<f32>(bloom + streak, 1.0);
}
