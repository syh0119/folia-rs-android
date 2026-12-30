//! Hanabi fireworks physics (all 14 shell types `nt`), shell launch trails (`yt`),
//! ambient night sky / smoke / embers / distant bursts / dot grid (`Cr`, `mr`),
//! and beat-responsive bursts (`cr`, `dr`).
//! Ported 1:1 from `createHanabiPixiRuntime.js`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use super::hash::{SeedRng, clamp01, hash_str, lerp, pseudo_noise, wrap_mod};
use super::palette::{
    HanabiPalette, KAWAII_STICKER_RING, LIGHT_INK, PATCH_DARK_BG, WARM_GOLD_BASE, mix_u32,
    rgb_u32_to_rgba,
};
use super::program::{
    BurstAt, BurstSpec, FireworkKind, ParagraphTimeline, ShotProfile, ShotTiming,
};
use super::textures::SpriteId;

const GOLDEN_RATIO_CONJ: f32 = 0.618_034;
const GOLDEN_ANGLE: f32 = 2.399_963_2;
pub const LAUNCH_DURATION: f32 = 0.45;
const SHELL_TRAIL_LIFE: f32 = 0.6;
const SHELL_TRAIL_STEP: f32 = 0.032;
const SHELL_TRAIL_SEGS: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SpriteInstance {
    pub center_px: [f32; 2],
    pub size_px: [f32; 2],
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub color: [f32; 4],        // straight tint + alpha; shader premultiplies
    pub rot_tile: [f32; 4],     // [rotation, tile_offset_x, tile_offset_y, is_tiled]
    pub tile_rep_pad: [f32; 4], // [repeat_u, repeat_v, 0.0, 0.0]
}

impl SpriteInstance {
    pub fn from_id(
        id: SpriteId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rotation: f32,
        color_u32: u32,
        alpha: f32,
    ) -> Self {
        let r = id.rect();
        Self {
            center_px: [x, y],
            size_px: [w, h],
            uv_min: r.uv_min,
            uv_max: r.uv_max,
            color: rgb_u32_to_rgba(color_u32, alpha),
            rot_tile: [rotation, 0.0, 0.0, 0.0],
            tile_rep_pad: [1.0, 1.0, 0.0, 0.0],
        }
    }

    pub fn tiled(
        id: SpriteId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rotation: f32,
        color_u32: u32,
        alpha: f32,
        tile_offset_x: f32,
        tile_offset_y: f32,
        repeat_u: f32,
        repeat_v: f32,
    ) -> Self {
        let r = id.rect();
        Self {
            center_px: [x, y],
            size_px: [w, h],
            uv_min: r.uv_min,
            uv_max: r.uv_max,
            color: rgb_u32_to_rgba(color_u32, alpha),
            rot_tile: [rotation, tile_offset_x, tile_offset_y, 1.0],
            tile_rep_pad: [repeat_u.max(0.01), repeat_v.max(0.01), 0.0, 0.0],
        }
    }
}

#[derive(Clone, Debug)]
pub struct StarParticle {
    pub x0: f32,
    pub y0: f32,
    pub vx: f32,
    pub vy: f32,
    pub drag: f32,
    pub fall: f32,
    pub start: f32,
    pub life: f32,
    pub size: f32,
    pub color: u32,
    pub end_color: u32,
    pub shift: f32,
    pub trail_color: u32,
    pub trail: f32,
    pub segments: usize,
    pub fade_tail: f32,
    pub strobe: f32,
    pub strobe_from: f32,
    pub twinkle: f32,
    pub glitter: f32,
    pub spiral: f32,
    pub spin: f32,
    pub phase: f32,
    pub depth: f32,
    pub rank: f32,
    pub star4_tex: bool,
}

#[derive(Clone, Debug)]
pub struct BurstFlash {
    pub x: f32,
    pub y: f32,
    pub at: f32,
    pub size: f32,
    pub color: u32,
    pub life: f32,
}

#[derive(Clone, Debug)]
pub struct BurstPlan {
    pub at: f32,
    pub end: f32,
    pub stars: Vec<StarParticle>,
    pub flashes: Vec<BurstFlash>,
}

#[derive(Clone, Debug)]
pub struct BurstEvent {
    pub x: f32,
    pub y: f32,
    pub at: f32,
    pub spec: BurstSpec,
    pub seed: String,
    pub scale: f32,
    pub squash: f32,
    pub rotation: f32,
}

#[derive(Clone, Debug)]
pub struct LaunchEvent {
    pub from_x: f32,
    pub from_y: f32,
    pub to_x: f32,
    pub to_y: f32,
    pub at: f32,
    pub duration: f32,
    pub color: u32,
    pub seed: String,
}

fn spark_color(pal: &HanabiPalette, colors: &[usize], idx: usize) -> u32 {
    if pal.sparks.is_empty() {
        return LIGHT_INK;
    }
    let ci = if colors.is_empty() {
        idx
    } else {
        colors[idx % colors.len()]
    };
    pal.sparks[ci % pal.sparks.len()]
}

/// Exact 1:1 port of `nt(event, palette, { unit, amount })` in `createHanabiPixiRuntime.js` L1240-1861.
pub fn build_firework_burst(ev: &BurstEvent, pal: &HanabiPalette, unit: f32, amount: f32) -> BurstPlan {
    let spec = &ev.spec;
    let kind_name = match spec.kind {
        FireworkKind::Kiku => "kiku",
        FireworkKind::Botan => "botan",
        FireworkKind::Yanagi => "yanagi",
        FireworkKind::Kamuro => "kamuro",
        FireworkKind::Senrin => "senrin",
        FireworkKind::Ring => "ring",
        FireworkKind::Heart => "heart",
        FireworkKind::Star => "star",
        FireworkKind::Palm => "palm",
        FireworkKind::Crossette => "crossette",
        FireworkKind::Strobe => "strobe",
        FireworkKind::Hachi => "hachi",
        FireworkKind::WillowRing => "willow-ring",
        FireworkKind::Mine => "mine",
    };
    let mut rng = SeedRng::from_seed(&format!("{}:{kind_name}", ev.seed));
    let c = (spec.radius * unit * ev.scale.max(0.01)).max(4.0);
    let l = spec.duration.max(0.2);
    let u = ev.at;
    let d = (spec.count as f32 * amount.max(0.0)).round().max(0.0) as usize;
    let f = clamp01(spec.trail);
    let p = clamp01(spec.twinkle);
    let squash = ev.squash;
    let (s_rot, c_rot) = ev.rotation.sin_cos();
    let min_sz = (unit * 0.0022).max(1.4);

    let w_rot = rng.next_f32() * TAU;
    let (sin_w, cos_w) = w_rot.sin_cos();

    let mut stars: Vec<StarParticle> = Vec::with_capacity(d + 8);
    let mut flashes: Vec<BurstFlash> = Vec::new();

    struct StarOpts {
        x0: f32,
        y0: f32,
        start: f32,
        vx: f32,
        vy: f32,
        drag: f32,
        fall: f32,
        life: f32,
        size: f32,
        color: u32,
        end_color: Option<u32>,
        shift: f32,
        trail_color: Option<u32>,
        trail: f32,
        segments: usize,
        fade_tail: f32,
        strobe: f32,
        strobe_from: f32,
        twinkle: f32,
        glitter: f32,
        spiral: f32,
        spin: f32,
        depth: f32,
        star4_tex: bool,
    }
    impl Default for StarOpts {
        fn default() -> Self {
            Self {
                x0: 0.0,
                y0: 0.0,
                start: 0.0,
                vx: 0.0,
                vy: 0.0,
                drag: 3.0,
                fall: 0.0,
                life: 1.0,
                size: 2.0,
                color: LIGHT_INK,
                end_color: None,
                shift: 1.0,
                trail_color: None,
                trail: 0.0,
                segments: 3,
                fade_tail: 0.3,
                strobe: 0.0,
                strobe_from: 0.0,
                twinkle: 0.0,
                glitter: 0.0,
                spiral: 0.0,
                spin: 0.0,
                depth: 1.0,
                star4_tex: false,
            }
        }
    }

    let push_star = |stars: &mut Vec<StarParticle>, rng: &mut SeedRng, o: StarOpts| {
        let clamped_life = o.life.min(l - o.start - 0.02);
        if clamped_life <= 0.05 {
            return;
        }
        let segs = if o.trail > 0.0 { o.segments.max(1) } else { 0 };
        stars.push(StarParticle {
            x0: ev.x + o.x0,
            y0: ev.y + o.y0,
            vx: o.vx,
            vy: o.vy,
            drag: o.drag,
            fall: o.fall,
            start: u + o.start,
            life: clamped_life,
            size: o.size.max(min_sz),
            color: o.color,
            end_color: o.end_color.unwrap_or(o.color),
            shift: o.shift,
            trail_color: o.trail_color.unwrap_or_else(|| mix_u32(o.color, PATCH_DARK_BG, 0.3)),
            trail: o.trail,
            segments: segs,
            fade_tail: o.fade_tail,
            strobe: o.strobe,
            strobe_from: o.strobe_from,
            twinkle: o.twinkle,
            glitter: o.glitter,
            spiral: o.spiral,
            spin: o.spin,
            phase: rng.next_f32() * TAU,
            depth: o.depth,
            rank: 0.0,
            star4_tex: o.star4_tex,
        });
    };

    let push_flash = |flashes: &mut Vec<BurstFlash>, ox: f32, oy: f32, delay: f32, sz: f32, col: u32, flife: f32| {
        if delay >= l {
            return;
        }
        flashes.push(BurstFlash {
            x: ev.x + ox,
            y: ev.y + oy,
            at: u + delay,
            size: sz,
            color: mix_u32(col, LIGHT_INK, 0.7),
            life: flife.min(l - delay),
        });
    };

    let fib_sphere = |idx: usize, total: usize, jitter: f32, rng: &mut SeedRng| -> (f32, f32, f32) {
        let r = 1.0 - (2.0 * (idx as f32 + 0.5)) / total.max(1) as f32;
        let i = (1.0 - r * r).max(0.0).sqrt();
        let a = idx as f32 * GOLDEN_ANGLE + (rng.next_f32() - 0.5) * jitter;
        let o = i * a.cos();
        let cv = i * a.sin();
        (o, cv * cos_w - r * sin_w, cv * sin_w + r * cos_w)
    };
    let rotate_2d = |x: f32, y: f32| -> (f32, f32) {
        let ny = y * squash;
        (x * c_rot - ny * s_rot, x * s_rot + ny * c_rot)
    };
    let depth_of = |z: f32| 0.62 + 0.38 * (z + 1.0) * 0.5;
    let life_range = |lo: f32, hi: f32, rng: &mut SeedRng| l * lerp(lo, hi, rng.next_f32());

    let c_slice = &spec.colors[..spec.color_len];
    let col0 = spark_color(pal, c_slice, 0);
    let col1 = spark_color(pal, c_slice, 1);
    let col2 = spark_color(pal, c_slice, 2);

    match spec.kind {
        FireworkKind::Kiku => {
            let inner = (d as f32 * 0.2).round() as usize;
            let outer = d.saturating_sub(inner);
            let drag = 3.2;
            for e in 0..outer {
                let (rx, ry, rz) = fib_sphere(e, outer, 0.25, &mut rng);
                let spd = c * drag * (0.94 + rng.next_f32() * 0.12);
                let lf = life_range(0.78, 0.98, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag,
                    fall: c * 0.3,
                    life: lf,
                    size: c * 0.02,
                    color: col0,
                    end_color: Some(mix_u32(col0, LIGHT_INK, 0.65)),
                    shift: 0.7,
                    trail: 0.1 + f * 0.38,
                    segments: 3,
                    trail_color: Some(mix_u32(col0, PATCH_DARK_BG, 0.3)),
                    twinkle: p,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            for e in 0..inner {
                let (rx, ry, rz) = fib_sphere(e, inner, 0.25, &mut rng);
                let spd = c * 3.6 * 0.42 * (0.95 + rng.next_f32() * 0.1);
                let lf = life_range(0.4, 0.55, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag: 3.6,
                    fall: c * 0.2,
                    life: lf,
                    size: c * 0.017,
                    color: col1,
                    trail: 0.04 + f * 0.08,
                    segments: 1,
                    fade_tail: 0.2,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 1.1, col0, 0.36);
        }
        FireworkKind::Botan => {
            let inner = (d as f32 * 0.22).round() as usize;
            let outer = d.saturating_sub(inner);
            let drag = 3.6;
            for e in 0..outer {
                let (rx, ry, rz) = fib_sphere(e, outer, 0.12, &mut rng);
                let spd = c * drag * (0.97 + rng.next_f32() * 0.06);
                let lf = life_range(0.85, 0.97, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag,
                    fall: c * 0.24,
                    life: lf,
                    size: c * 0.034,
                    color: col0,
                    end_color: Some(col1),
                    shift: 0.48,
                    fade_tail: 0.12,
                    twinkle: p * 0.6,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            for e in 0..inner {
                let (rx, ry, rz) = fib_sphere(e, inner, 0.12, &mut rng);
                let spd = c * drag * 0.5;
                let lf = life_range(0.6, 0.72, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag,
                    fall: c * 0.2,
                    life: lf,
                    size: c * 0.03,
                    color: col2,
                    end_color: Some(mix_u32(col2, LIGHT_INK, 0.5)),
                    shift: 0.55,
                    fade_tail: 0.12,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 1.2, col0, 0.3);
        }
        FireworkKind::Yanagi => {
            let drag = 2.5;
            let gold = mix_u32(col0, WARM_GOLD_BASE, 0.6);
            for e in 0..d {
                let (rx, ry, rz) = fib_sphere(e, d, 0.4, &mut rng);
                let spd = c * drag * 0.72 * (0.9 + rng.next_f32() * 0.2);
                let lf = life_range(0.88, 0.99, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd - c * 0.25,
                    drag,
                    fall: c * 0.95,
                    life: lf,
                    size: c * 0.013,
                    color: gold,
                    end_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.6)),
                    shift: 0.6,
                    trail: 0.35 + f * 0.95,
                    segments: 4,
                    trail_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.35)),
                    fade_tail: 0.45,
                    glitter: 0.25 + p * 0.5,
                    depth: depth_of(rz) * 0.9,
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.8, gold, 0.3);
        }
        FireworkKind::Kamuro => {
            let gold = mix_u32(col0, WARM_GOLD_BASE, 0.78);
            for e in 0..d {
                let (rx, ry, rz) = fib_sphere(e, d, 0.2, &mut rng);
                let spd = c * 3.0 * 1.05 * (0.95 + rng.next_f32() * 0.1);
                let lf = life_range(0.9, 0.99, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd - c * 0.12,
                    drag: 3.0,
                    fall: c * 0.55,
                    life: lf,
                    size: c * 0.017,
                    color: gold,
                    end_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.5)),
                    shift: 0.55,
                    trail: 0.45 + f * 0.8,
                    segments: 4,
                    trail_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.25)),
                    fade_tail: 0.5,
                    glitter: 0.55 + p * 0.45,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 1.3, gold, 0.42);
        }
        FireworkKind::Senrin => {
            let clusters = ((d as f32 / 14.0).round() as usize).clamp(4, 10);
            let per = (d / clusters).max(6);
            let drag = 4.4;
            for r in 0..clusters {
                let ang = r as f32 * GOLDEN_ANGLE + rng.next_f32() * 0.6;
                let rad = c * 0.78 * ((r as f32 + 0.5) / clusters as f32).sqrt();
                let ox = ang.cos() * rad;
                let oy = ang.sin() * rad;
                let start = 0.06 + (r as f32 / clusters as f32) * l * 0.42 + rng.next_f32() * 0.05;
                let cr = c * (0.2 + rng.next_f32() * 0.08);
                let col = spark_color(pal, c_slice, r);
                for e in 0..per {
                    let (rx, ry, rz) = fib_sphere(e, per, 0.3, &mut rng);
                    let spd = cr * drag * (0.92 + rng.next_f32() * 0.16);
                    let lf = l * (0.32 + rng.next_f32() * 0.12);
                    push_star(&mut stars, &mut rng, StarOpts {
                        x0: ox,
                        y0: oy,
                        start,
                        vx: rx * spd,
                        vy: ry * spd,
                        drag,
                        fall: c * 0.16,
                        life: lf,
                        size: c * 0.017,
                        color: col,
                        end_color: Some(mix_u32(col, LIGHT_INK, 0.6)),
                        shift: 0.65,
                        trail: f * 0.08,
                        segments: 1,
                        fade_tail: 0.25,
                        twinkle: 0.3 + p * 0.7,
                        depth: depth_of(rz),
                        ..Default::default()
                    });
                }
                push_flash(&mut flashes, ox, oy, start, cr * 1.4, col, 0.22);
            }
        }
        FireworkKind::Ring => {
            let drag = 3.4;
            let n0 = (d as f32 * 0.7).round() as usize;
            let n1 = (d as f32 * 0.2).round() as usize;
            let n2 = d.saturating_sub(n0 + n1);
            for (cnt, rscale, col, sz, al) in [
                (n0, 1.0, col0, c * 0.022, 0.85),
                (n1, 0.58, col1, c * 0.018, 0.70),
            ] {
                for o in 0..cnt {
                    let theta = TAU * o as f32 / cnt.max(1) as f32;
                    let (lx, ly) = rotate_2d(theta.cos(), theta.sin());
                    let spd = c * drag * rscale * (0.99 + rng.next_f32() * 0.02);
                    let lf = life_range(al, al + 0.12, &mut rng);
                    push_star(&mut stars, &mut rng, StarOpts {
                        vx: lx * spd,
                        vy: ly * spd,
                        drag,
                        fall: c * 0.18,
                        life: lf,
                        size: sz,
                        color: col,
                        end_color: Some(mix_u32(col, LIGHT_INK, 0.5)),
                        shift: 0.75,
                        trail: 0.05 + f * 0.2,
                        segments: 2,
                        twinkle: p,
                        ..Default::default()
                    });
                }
            }
            for e in 0..n2 {
                let (rx, ry, rz) = fib_sphere(e, n2.max(1), 0.25, &mut rng);
                let spd = c * drag * 0.18;
                let lf = life_range(0.45, 0.6, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag,
                    fall: c * 0.15,
                    life: lf,
                    size: c * 0.02,
                    color: col2,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.9, col0, 0.3);
        }
        FireworkKind::Heart | FireworkKind::Star => {
            let drag = 3.4;
            let outline_n = ((d as f32 * 0.88).round() as usize).max(12);
            for n in 0..outline_n {
                let r = n as f32 / outline_n as f32;
                let (px, py) = if spec.kind == FireworkKind::Heart {
                    let e = r * TAU;
                    (
                        (16.0 * e.sin().powi(3)) / 17.0,
                        -(13.0 * e.cos() - 5.0 * (2.0 * e).cos() - 2.0 * (3.0 * e).cos() - (4.0 * e).cos()) / 17.0,
                    )
                } else {
                    let e = r * 10.0;
                    let idx = e.floor() as usize;
                    let frac = e - idx as f32;
                    let vert = |k: usize| -> (f32, f32) {
                        let rad = if k % 2 == 0 { 1.0 } else { 0.4 };
                        let ang = -FRAC_PI_2 + (k as f32 * PI) / 5.0;
                        (ang.cos() * rad, ang.sin() * rad)
                    };
                    let (ax, ay) = vert(idx);
                    let (bx, by) = vert(idx + 1);
                    (lerp(ax, bx, frac), lerp(ay, by, frac))
                };
                let (lx, ly) = rotate_2d(px, py);
                let spd = c * drag * (0.99 + rng.next_f32() * 0.02);
                let lf = life_range(0.8, 0.92, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: lx * spd,
                    vy: ly * spd,
                    drag,
                    fall: c * 0.1,
                    life: lf,
                    size: c * 0.024,
                    color: col0,
                    end_color: Some(mix_u32(col0, LIGHT_INK, 0.55)),
                    shift: 0.7,
                    trail: 0.04 + f * 0.1,
                    segments: 1,
                    fade_tail: 0.25,
                    twinkle: p,
                    ..Default::default()
                });
            }
            let core_n = d.saturating_sub(outline_n);
            for t in 0..core_n {
                let (rx, ry, rz) = fib_sphere(t, core_n.max(1), 0.25, &mut rng);
                let spd = c * drag * 0.15;
                let lf = life_range(0.4, 0.55, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag,
                    fall: c * 0.1,
                    life: lf,
                    size: c * 0.018,
                    color: col1,
                    depth: depth_of(rz),
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.8, col0, 0.28);
        }
        FireworkKind::Palm => {
            let arms = ((d as f32 / 9.0).round() as usize).clamp(6, 14);
            let sub = ((d.saturating_sub(arms)) / arms).clamp(0, 6);
            let drag = 2.3;
            let base_c = mix_u32(col0, WARM_GOLD_BASE, 0.45);
            for i in 0..arms {
                let a = (TAU * i as f32) / arms as f32 + (rng.next_f32() - 0.5) * 0.35;
                let o = 1.0 - a.sin() * 0.15 + (rng.next_f32() - 0.5) * 0.1;
                let ca = a.cos();
                let sa = a.sin();
                let spd = c * drag * o;
                let lf = life_range(0.88, 0.98, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: ca * spd,
                    vy: sa * spd,
                    drag,
                    fall: c * 0.7,
                    life: lf,
                    size: c * 0.05,
                    color: base_c,
                    end_color: Some(mix_u32(base_c, PATCH_DARK_BG, 0.55)),
                    shift: 0.55,
                    trail: 0.4 + f * 0.55,
                    segments: 5,
                    trail_color: Some(mix_u32(base_c, PATCH_DARK_BG, 0.3)),
                    fade_tail: 0.4,
                    glitter: 0.3 + p * 0.4,
                    ..Default::default()
                });
                for e in 0..sub {
                    let frac = 0.9 - e as f32 * 0.1;
                    let lf_s = life_range(0.55, 0.85, &mut rng);
                    let vx_j = (rng.next_f32() - 0.5) * c * 0.3;
                    let vy_j = (rng.next_f32() - 0.5) * c * 0.3;
                    push_star(&mut stars, &mut rng, StarOpts {
                        vx: ca * spd * frac + vx_j,
                        vy: sa * spd * frac + vy_j,
                        drag,
                        fall: c * 0.75,
                        life: lf_s,
                        size: c * 0.014,
                        color: mix_u32(base_c, LIGHT_INK, 0.3),
                        trail: 0.08,
                        segments: 1,
                        fade_tail: 0.5,
                        glitter: 0.8,
                        ..Default::default()
                    });
                }
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c, base_c, 0.4);
        }
        FireworkKind::Crossette => {
            let e_cnt = ((d as f32 / 5.0).round() as usize).clamp(6, 16);
            let drag1 = 2.8;
            let drag2 = 3.4;
            let fall1 = c * 0.32;
            for i in 0..e_cnt {
                let a = (TAU * i as f32) / e_cnt as f32 + (rng.next_f32() - 0.5) * 0.4;
                let spd = c * drag1 * 0.72 * (0.9 + rng.next_f32() * 0.2);
                let u_x = a.cos() * spd;
                let d_y = a.sin() * spd;
                let m = l * (0.28 + rng.next_f32() * 0.08);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: u_x,
                    vy: d_y,
                    drag: drag1,
                    fall: fall1,
                    life: m,
                    size: c * 0.024,
                    color: col0,
                    trail: 0.08 + f * 0.2,
                    segments: 2,
                    fade_tail: 0.05,
                    ..Default::default()
                });
                let h_exp = (-2.8 * m).exp();
                let g = (1.0 - h_exp) / drag1;
                let sx = u_x * g;
                let sy = d_y * g + fall1 * (m - g);
                let vx_end = u_x * h_exp;
                let vy_end = (d_y - fall1) * h_exp + fall1;
                let base_ang = a + FRAC_PI_4 + (rng.next_f32() - 0.5) * 0.3;
                for q in 0..4 {
                    let ang = base_ang + (q as f32 * FRAC_PI_2);
                    let r_spd = c * drag2 * 0.36;
                    let lf_q = l * (0.45 + rng.next_f32() * 0.12);
                    push_star(&mut stars, &mut rng, StarOpts {
                        x0: sx,
                        y0: sy,
                        start: m,
                        vx: vx_end * 0.35 + ang.cos() * r_spd,
                        vy: vy_end * 0.35 + ang.sin() * r_spd,
                        drag: drag2,
                        fall: c * 0.38,
                        life: lf_q,
                        size: c * 0.018,
                        color: col1,
                        end_color: Some(mix_u32(col1, LIGHT_INK, 0.5)),
                        shift: 0.7,
                        trail: 0.06 + f * 0.18,
                        segments: 2,
                        twinkle: p,
                        ..Default::default()
                    });
                }
                push_flash(&mut flashes, sx, sy, m, c * 0.2, col1, 0.16);
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.8, col0, 0.3);
        }
        FireworkKind::Strobe => {
            let white = mix_u32(col0, LIGHT_INK, 0.55);
            for t in 0..d {
                let (rx, ry, rz) = fib_sphere(t, d, 0.6, &mut rng);
                let spd = c * 4.0 * 0.88 * (0.8 + rng.next_f32() * 0.3);
                let lf = life_range(0.85, 0.99, &mut rng);
                let strb = 7.0 + rng.next_f32() * 7.0;
                let strb_from = 0.3 + rng.next_f32() * 0.25;
                let is_star4 = rng.next_f32() < 0.3;
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd,
                    drag: 4.0,
                    fall: c * 0.12,
                    life: lf,
                    size: c * 0.028,
                    color: white,
                    end_color: Some(spark_color(pal, c_slice, t)),
                    shift: 0.25,
                    strobe: strb,
                    strobe_from: strb_from,
                    fade_tail: 0.15,
                    depth: depth_of(rz),
                    star4_tex: is_star4,
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.9, white, 0.3);
        }
        FireworkKind::Hachi => {
            let drag = 2.5;
            let tint = mix_u32(col0, LIGHT_INK, 0.7);
            for n in 0..d {
                let ang = rng.next_f32() * TAU;
                let spd = c * drag * (0.3 + rng.next_f32() * 0.6);
                let lf = life_range(0.5, 0.98, &mut rng);
                let spiral_amp = c * (0.05 + rng.next_f32() * 0.11);
                let spin_dir = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
                let spin_spd = spin_dir * (9.0 + rng.next_f32() * 12.0);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: ang.cos() * spd,
                    vy: ang.sin() * spd,
                    drag,
                    fall: c * 0.25,
                    life: lf,
                    size: c * 0.013,
                    color: tint,
                    end_color: Some(spark_color(pal, c_slice, n)),
                    shift: 0.6,
                    trail: 0.08 + f * 0.14,
                    segments: 2,
                    trail_color: Some(mix_u32(tint, PATCH_DARK_BG, 0.3)),
                    spiral: spiral_amp,
                    spin: spin_spd,
                    twinkle: 0.4 + p * 0.6,
                    fade_tail: 0.3,
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c * 0.6, tint, 0.24);
        }
        FireworkKind::WillowRing => {
            let ring_n = (d as f32 * 0.35).round() as usize;
            let willow_n = d.saturating_sub(ring_n);
            let gold = mix_u32(col1, WARM_GOLD_BASE, 0.7);
            for t in 0..ring_n {
                let theta = TAU * t as f32 / ring_n.max(1) as f32;
                let (lx, ly) = rotate_2d(theta.cos(), theta.sin());
                let spd = c * 3.6 * 0.46;
                let lf = life_range(0.45, 0.55, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: lx * spd,
                    vy: ly * spd,
                    drag: 3.6,
                    fall: c * 0.15,
                    life: lf,
                    size: c * 0.03,
                    color: col0,
                    end_color: Some(mix_u32(col0, LIGHT_INK, 0.5)),
                    shift: 0.6,
                    fade_tail: 0.1,
                    ..Default::default()
                });
            }
            for e in 0..willow_n {
                let (rx, ry, rz) = fib_sphere(e, willow_n.max(1), 0.4, &mut rng);
                let spd = c * 2.6 * (0.92 + rng.next_f32() * 0.12);
                let lf = life_range(0.88, 0.99, &mut rng);
                push_star(&mut stars, &mut rng, StarOpts {
                    vx: rx * spd,
                    vy: ry * spd - c * 0.2,
                    drag: 2.6,
                    fall: c * 0.9,
                    life: lf,
                    size: c * 0.013,
                    color: gold,
                    end_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.6)),
                    shift: 0.6,
                    trail: 0.35 + f * 0.9,
                    segments: 4,
                    trail_color: Some(mix_u32(gold, PATCH_DARK_BG, 0.3)),
                    fade_tail: 0.45,
                    glitter: 0.3 + p * 0.4,
                    depth: depth_of(rz) * 0.9,
                    ..Default::default()
                });
            }
            push_flash(&mut flashes, 0.0, 0.0, 0.0, c, col0, 0.34);
        }
        FireworkKind::Mine => {
            let salvos = ((l * 2.6).round() as usize).clamp(4, 8);
            let per = (d / salvos).max(4);
            let drag = 1.7;
            for r in 0..salvos {
                let i = (r as f32 / salvos as f32) * l * 0.55;
                let dir_bias = if r % 2 == 0 { -1.0 } else { 1.0 } * (0.12 + rng.next_f32() * 0.2);
                let o = spark_color(pal, c_slice, r);
                let lf_max = (0.9 + rng.next_f32() * 0.5).min(l * 0.6);
                for e in 0..per {
                    let ang = -FRAC_PI_2
                        + dir_bias
                        + ((e as f32 + 0.5) / per as f32 - 0.5) * 1.3
                        + (rng.next_f32() - 0.5) * 0.12;
                    let spd = c * drag * (1.45 + rng.next_f32() * 0.45);
                    let lf = lf_max * (0.8 + rng.next_f32() * 0.2);
                    push_star(&mut stars, &mut rng, StarOpts {
                        start: i,
                        vx: ang.cos() * spd,
                        vy: ang.sin() * spd,
                        drag,
                        fall: c * 0.9,
                        life: lf,
                        size: c * 0.02,
                        color: o,
                        end_color: Some(mix_u32(o, LIGHT_INK, 0.6)),
                        shift: 0.7,
                        trail: 0.1 + f * 0.3,
                        segments: 3,
                        fade_tail: 0.3,
                        twinkle: p,
                        ..Default::default()
                    });
                }
                push_flash(&mut flashes, 0.0, 0.0, i, c * 0.35, o, 0.18);
            }
        }
    }

    let len = stars.len();
    for (idx, st) in stars.iter_mut().enumerate() {
        st.rank = ((idx as f32 + 1.0) * GOLDEN_RATIO_CONJ).fract();
    }
    let _ = len;
    let mut end = u;
    for st in &stars {
        end = end.max(st.start + st.life);
    }
    for fl in &flashes {
        end = end.max(fl.at + fl.life);
    }
    BurstPlan {
        at: u,
        end,
        stars,
        flashes,
    }
}

#[inline]
fn eval_star_pos(s: &StarParticle, dt: f32) -> (f32, f32) {
    let r = dt.max(0.0);
    let i = (1.0 - (-s.drag * r).exp()) / s.drag;
    let mut x = s.x0 + s.vx * i;
    let mut y = s.y0 + s.vy * i + s.fall * (r - i);
    if s.spiral > 0.0 {
        let rad = s.spiral * (1.0 - (-3.0 * r).exp());
        let ang = s.phase + s.spin * r;
        x += rad * ang.cos();
        y += rad * ang.sin();
    }
    (x, y)
}

#[inline]
fn eval_star_base_alpha(s: &StarParticle, dt: f32) -> f32 {
    if dt < 0.0 || dt > s.life {
        return 0.0;
    }
    let n = dt / s.life;
    let mut r = s.depth * clamp01(dt / 0.035);
    if n > 1.0 - s.fade_tail {
        let k = (1.0 - n) / s.fade_tail;
        r *= k * k * (3.0 - 2.0 * k);
    }
    r
}

#[inline]
fn eval_star_alpha(s: &StarParticle, dt: f32) -> f32 {
    let mut n = eval_star_base_alpha(s, dt);
    if n <= 0.0 {
        return 0.0;
    }
    if s.strobe > 0.0 && dt > s.strobe_from {
        let on = ((dt * s.strobe + s.phase).fract()) < 0.42;
        n *= if on { 1.0 } else { 0.05 };
    }
    let r = dt / s.life;
    if s.twinkle > 0.0 && r > 0.5 {
        let i = pseudo_noise((dt * 24.0).floor(), s.phase * 97.0);
        if i < 0.45 {
            n *= 1.0 - s.twinkle * clamp01((r - 0.5) / 0.2) * 0.85;
        }
    }
    n
}

#[inline]
fn eval_star_color(s: &StarParticle, dt: f32) -> u32 {
    let n = dt / s.life;
    let mut r = if s.shift < 1.0 {
        mix_u32(s.color, s.end_color, (n - s.shift) / 0.1)
    } else {
        s.color
    };
    if s.glitter > 0.0 && pseudo_noise((dt * 30.0).floor(), s.phase * 53.0) < s.glitter * 0.35 {
        r = mix_u32(r, LIGHT_INK, 0.75);
    }
    r
}

#[inline]
fn eval_star_size(s: &StarParticle, dt: f32) -> f32 {
    let n = clamp01(dt / s.life);
    let mut r = s.size * (1.0 - 0.45 * n);
    if s.glitter > 0.0 && pseudo_noise((dt * 30.0).floor(), s.phase * 53.0) < s.glitter * 0.35 {
        r *= 1.6;
    }
    r
}

fn push_streak(
    out: &mut Vec<SpriteInstance>,
    ox: f32,
    oy: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    width: f32,
    alpha: f32,
    color: u32,
) {
    let dx = x0 - x1;
    let dy = y0 - y1;
    let len = dx.hypot(dy);
    if len < 0.6 || alpha < 0.01 {
        return;
    }
    let rot = dy.atan2(dx) + FRAC_PI_2;
    out.push(SpriteInstance::from_id(
        SpriteId::Streak,
        ox + (x0 + x1) * 0.5,
        oy + (y0 + y1) * 0.5,
        width,
        len + width * 0.5,
        rot,
        color,
        alpha.min(1.0),
    ));
}

pub fn eval_launch_sprite_count(launch: &LaunchEvent, t: f32) -> usize {
    let n = t - launch.at;
    let end_t = launch.at + launch.duration + SHELL_TRAIL_LIFE;
    if n < 0.0 || t > end_t {
        0
    } else {
        (n.min(SHELL_TRAIL_LIFE) / SHELL_TRAIL_STEP).floor() as usize
            + 1
            + if n <= launch.duration { 7 } else { 0 }
    }
}

fn eval_launch_pos(launch: &LaunchEvent, progress: f32, seed_num: u32) -> (f32, f32) {
    let i = clamp01(progress);
    let a = 1.0 - (1.0 - i).powi(2);
    let dist = (launch.to_x - launch.from_x).hypot(launch.to_y - launch.from_y);
    let s = 2.2 + pseudo_noise(1.0, seed_num as f32) * 1.6;
    let c = pseudo_noise(2.0, seed_num as f32) * TAU;
    let wobble = (i * s * TAU + c).sin() * dist * 0.018 * (1.0 - i * 0.7);
    (lerp(launch.from_x, launch.to_x, a) + wobble, lerp(launch.from_y, launch.to_y, a))
}

pub fn emit_launch_sprites(
    launch: &LaunchEvent,
    t: f32,
    unit: f32,
    ox: f32,
    oy: f32,
    normal_out: &mut Vec<SpriteInstance>,
    budget: usize,
) -> usize {
    let start_count = normal_out.len();
    let i = t - launch.at;
    if i < 0.0 || t > launch.at + launch.duration + SHELL_TRAIL_LIFE {
        return 0;
    }
    let a = (hash_str(&launch.seed) % 100_000) as u32;
    let o = launch.duration.max(0.05);
    let s = launch.color;
    let c = mix_u32(s, WARM_GOLD_BASE, 0.55);
    let l = unit * 0.009;
    let u = (((i - SHELL_TRAIL_LIFE) / SHELL_TRAIL_STEP).ceil() as isize).max(0) as usize;
    let d_max = ((i.min(o) / SHELL_TRAIL_STEP).floor() as isize).max(-1);

    if d_max >= u as isize {
        for step in u..=(d_max as usize) {
            if normal_out.len() - start_count >= budget {
                return normal_out.len() - start_count;
            }
            let st = step as f32 * SHELL_TRAIL_STEP;
            let age = i - st;
            if !(0.0..=0.6).contains(&age) {
                continue;
            }
            let (px, py) = eval_launch_pos(launch, st / o, a);
            let f_vx = (pseudo_noise(step as f32 * 3.0 + 1.0, a as f32) - 0.5) * unit * 0.12;
            let p_vy = (pseudo_noise(step as f32 * 3.0 + 2.0, a as f32) - 0.2) * unit * 0.05;
            let m_fall = unit * 0.09;
            let h = (1.0 - (-2.4 * age).exp()) / 2.4;
            let gx = px + f_vx * h;
            let gy = py + p_vy * h + m_fall * (age - h);
            let v = age / SHELL_TRAIL_LIFE;
            let y = if pseudo_noise(step as f32 * 7.0 + (age * 20.0).floor(), a as f32) < 0.3 {
                0.4
            } else {
                1.0
            };
            let alpha = (1.0 - v).powf(1.5) * y * 0.85;
            let sz = l * (0.35 + pseudo_noise(step as f32 * 5.0, a as f32) * 0.35) * (1.0 - v * 0.5);
            normal_out.push(SpriteInstance::from_id(
                SpriteId::Glow,
                ox + gx,
                oy + gy,
                sz * 2.6,
                sz * 2.6,
                0.0,
                c,
                alpha,
            ));
        }
    }

    if i <= o && normal_out.len() - start_count < budget {
        let f = i / o;
        let (mx, my) = eval_launch_pos(launch, f, a);
        let mut gx = mx;
        let mut gy = my;
        let streak_col = mix_u32(s, 16_751_164, 0.3);
        for seg in 1..=SHELL_TRAIL_SEGS {
            if normal_out.len() - start_count >= budget {
                break;
            }
            let (nx, ny) = eval_launch_pos(launch, (f - (0.07 * seg as f32) / o).max(0.0), a);
            let ratio = 1.0 - (seg - 1) as f32 / SHELL_TRAIL_SEGS as f32;
            push_streak(
                normal_out,
                ox,
                oy,
                gx,
                gy,
                nx,
                ny,
                (l * 0.9 * ratio).max(1.0),
                0.8 * ratio,
                streak_col,
            );
            gx = nx;
            gy = ny;
        }
        if normal_out.len() - start_count < budget {
            let v = 0.85 + 0.15 * (i * 40.0 + a as f32).sin();
            let y = 1.0 - 0.35 * clamp01((f - 0.8) / 0.2);
            normal_out.push(SpriteInstance::from_id(
                SpriteId::Glow,
                ox + mx,
                oy + my,
                l * 4.2 * v,
                l * 4.2 * v,
                0.0,
                s,
                0.9 * y,
            ));
        }
        if normal_out.len() - start_count < budget {
            let y = 1.0 - 0.35 * clamp01((f - 0.8) / 0.2);
            normal_out.push(SpriteInstance::from_id(
                SpriteId::Dot,
                ox + mx,
                oy + my,
                l * 0.9,
                l * 0.9,
                0.0,
                mix_u32(s, LIGHT_INK, 0.8),
                y,
            ));
        }
    }
    normal_out.len() - start_count
}

pub fn emit_burst_plans(
    plans: &[&BurstPlan],
    t: f32,
    ox: f32,
    oy: f32,
    alpha_scale: f32,
    normal_out: &mut Vec<SpriteInstance>,
    add_out: &mut Vec<SpriteInstance>,
    max_particles: usize,
) {
    if max_particles == 0 {
        return;
    }
    let mut stars_total = 0usize;
    let mut flashes_total = 0usize;
    for b in plans {
        if t < b.at || t > b.end {
            continue;
        }
        for f in &b.flashes {
            if t >= f.at && t < f.at + f.life {
                flashes_total += 2;
            }
        }
        for s in &b.stars {
            let dt = t - s.start;
            if dt >= 0.0 && dt <= s.life {
                stars_total += 1 + s.segments;
            }
        }
    }
    if stars_total + flashes_total == 0 {
        return;
    }
    let rank_thresh = if stars_total + flashes_total <= max_particles {
        2.0
    } else {
        (max_particles.saturating_sub(flashes_total) as f32 * 0.97) / stars_total.max(1) as f32
    };
    let mut emitted = 0usize;

    // Additive flash blooms first
    for b in plans {
        if t < b.at || t > b.end {
            continue;
        }
        for f in &b.flashes {
            if emitted >= max_particles {
                return;
            }
            let dt = t - f.at;
            if dt < 0.0 || dt >= f.life {
                continue;
            }
            let r = dt / f.life;
            let inten = clamp01(dt / 0.02) * (1.0 - r).powi(2);
            let outer_sz = f.size * (0.55 + 0.6 * r.sqrt());
            add_out.push(SpriteInstance::from_id(
                SpriteId::Glow,
                ox + f.x,
                oy + f.y,
                outer_sz,
                outer_sz,
                0.0,
                f.color,
                inten * 0.55 * alpha_scale,
            ));
            emitted += 1;
            if emitted >= max_particles {
                return;
            }
            let inner_sz = f.size * 0.35 * (1.0 - r * 0.6);
            add_out.push(SpriteInstance::from_id(
                SpriteId::Glow,
                ox + f.x,
                oy + f.y,
                inner_sz,
                inner_sz,
                0.0,
                LIGHT_INK,
                inten * alpha_scale,
            ));
            emitted += 1;
        }
    }

    // Star particles & trail streaks on normal layer
    for b in plans {
        if t < b.at || t > b.end {
            continue;
        }
        for s in &b.stars {
            if emitted >= max_particles {
                return;
            }
            let dt = t - s.start;
            if dt < 0.0 || dt > s.life || s.rank >= rank_thresh {
                continue;
            }
            let base_a = eval_star_base_alpha(s, dt);
            if base_a <= 0.0 {
                continue;
            }
            let (cx, cy) = eval_star_pos(s, dt);
            let sz = eval_star_size(s, dt);
            if s.segments > 0 {
                let seg_dt = s.trail / s.segments as f32;
                let mut px = cx;
                let mut py = cy;
                for c in 1..=s.segments {
                    if emitted >= max_particles {
                        return;
                    }
                    let l = (dt - seg_dt * c as f32).max(0.0);
                    let (nx, ny) = eval_star_pos(s, l);
                    let fade = (1.0 - (c - 1) as f32 / s.segments as f32).powf(1.3);
                    let width = (sz * 0.75 * (1.0 - 0.45 * (c as f32 / s.segments as f32))).max(1.2);
                    let before = normal_out.len();
                    push_streak(
                        normal_out,
                        ox,
                        oy,
                        px,
                        py,
                        nx,
                        ny,
                        width,
                        base_a * fade * 0.95 * alpha_scale,
                        s.trail_color,
                    );
                    if normal_out.len() > before {
                        emitted += 1;
                    }
                    px = nx;
                    py = ny;
                    if l <= 0.0 {
                        break;
                    }
                }
            }
            if emitted >= max_particles {
                return;
            }
            let star_a = eval_star_alpha(s, dt);
            if star_a < 0.01 {
                continue;
            }
            let col = eval_star_color(s, dt);
            let glow_sz = sz * 3.4;
            normal_out.push(SpriteInstance::from_id(
                if s.star4_tex { SpriteId::Star4 } else { SpriteId::Glow },
                ox + cx,
                oy + cy,
                glow_sz,
                glow_sz,
                s.phase,
                col,
                (star_a * alpha_scale).min(1.0),
            ));
            emitted += 1;
        }
    }
}

/// Build main bursts & launches for a shot (`mi` in `createHanabiPixiRuntime.js` L8303-8506).
pub fn build_shot_fireworks(
    seed: &str,
    shot_id: &str,
    shot_idx: usize,
    is_bridge: bool,
    prof: &ShotProfile,
    timing: &ShotTiming,
    pal: &HanabiPalette,
    bounds: (f32, f32, f32, f32), // (x, y, w, h) relative to shot origin
    anchors_enter: &[(f32, f32, f32, f32, bool)], // (x, y, size, sung_at, blank)
    timeline: &ParagraphTimeline,
    width: f32,
    height: f32,
    unit: f32,
    launches_enabled: bool,
) -> (Vec<BurstEvent>, Vec<LaunchEvent>, Vec<(f32, f32, f32, f32)>) {
    let mut rng = SeedRng::from_seed(&format!("{seed}:{shot_id}:{shot_idx}:events"));
    let mut bursts: Vec<BurstEvent> = Vec::new();
    let mut launches: Vec<LaunchEvent> = Vec::new();
    let mut mains_info: Vec<(f32, f32, f32, f32)> = Vec::new();

    let reg = prof.region;
    let screen_to_shot = |sx: f32, sy: f32, at: f32| -> (f32, f32) {
        (
            sx - reg.cx * width,
            sy - (reg.cy * height + timing.world_y + timeline.rise(at)),
        )
    };
    let add_launch = |tx: f32, ty: f32, at: f32, tag: &str, rng: &mut SeedRng, launches: &mut Vec<LaunchEvent>| {
        let lat = at - LAUNCH_DURATION;
        let (_, sy_bottom) = screen_to_shot(0.0, height * 1.03, lat);
        launches.push(LaunchEvent {
            from_x: tx + (rng.next_f32() - 0.5) * width * 0.08,
            from_y: sy_bottom.max(ty + height * 0.2),
            to_x: tx,
            to_y: ty,
            at: lat,
            duration: LAUNCH_DURATION,
            color: pal.glow,
            seed: format!("{seed}:{shot_id}:{tag}:launch"),
        });
    };
    let shape_tilt = |kind: FireworkKind, rng: &mut SeedRng| -> (f32, f32) {
        match kind {
            FireworkKind::Ring => (0.4 + rng.next_f32() * 0.5, (rng.next_f32() - 0.5) * 0.6),
            FireworkKind::WillowRing | FireworkKind::Heart | FireworkKind::Star => {
                (1.0, (rng.next_f32() - 0.5) * 0.6)
            }
            _ => (1.0, 0.0),
        }
    };

    if is_bridge {
        let bridge_pool: &[FireworkKind] = &[
            FireworkKind::Mine,
            FireworkKind::Senrin,
            FireworkKind::Kiku,
            FireworkKind::Botan,
            FireworkKind::Ring,
            FireworkKind::Crossette,
            FireworkKind::WillowRing,
            FireworkKind::Strobe,
        ];
        let mut choices = Vec::with_capacity(bridge_pool.len() + 1);
        if let Some(b) = &prof.burst {
            choices.push(b.kind);
        }
        choices.extend_from_slice(bridge_pool);

        let st = timing.start + 0.15;
        let en = timing.end - 0.3;
        let span = (en - st).max(0.0);
        let cnt = (span / 0.75).round().clamp(1.0, 10.0) as usize;
        for r in 0..cnt {
            let at = st
                + if cnt == 1 {
                    0.0
                } else {
                    (r as f32 / (cnt - 1) as f32) * span * 0.85
                }
                + rng.next_f32() * 0.12;
            let k = choices[((rng.next_f32() * choices.len() as f32).floor() as usize) % choices.len()];
            let spec = BurstSpec::new(k, &[r % 5, (r + 1) % 5, (r + 2) % 5]);
            if k == FireworkKind::Mine {
                let (mx, my) = screen_to_shot(width * (0.2 + rng.next_f32() * 0.6), height * 0.94, at);
                let sc = 0.8 + rng.next_f32() * 0.3;
                mains_info.push((mx, my, at, spec.radius * unit * sc));
                bursts.push(BurstEvent {
                    x: mx,
                    y: my,
                    at,
                    spec,
                    seed: format!("{seed}:{shot_id}:b{r}"),
                    scale: sc,
                    squash: 1.0,
                    rotation: 0.0,
                });
            } else {
                let (hx, hy) = screen_to_shot(
                    width * (0.15 + rng.next_f32() * 0.7),
                    height * (0.14 + rng.next_f32() * 0.34),
                    at,
                );
                let sc = 0.55 + rng.next_f32() * 0.4;
                let (sq, rot) = shape_tilt(k, &mut rng);
                mains_info.push((hx, hy, at, spec.radius * unit * sc));
                bursts.push(BurstEvent {
                    x: hx,
                    y: hy,
                    at,
                    spec,
                    seed: format!("{seed}:{shot_id}:b{r}"),
                    scale: sc,
                    squash: sq,
                    rotation: rot,
                });
                if launches_enabled {
                    add_launch(hx, hy, at, &format!("b{r}"), &mut rng, &mut launches);
                }
            }
        }
        bursts.sort_by(|a, b| a.at.total_cmp(&b.at));
        return (bursts, launches, mains_info);
    }

    let (bx, by, bw, bh) = bounds;
    let cx = bx + bw * 0.5;
    let cy = by + bh * 0.5;
    if let Some(t_spec) = prof.burst {
        let t = t_spec.radius * unit;
        let r_at = timing.enter_at;
        let min_y = height * 0.12 - reg.cy * height;
        let side_cap = width * 0.42;
        let mut pts: Vec<(f32, f32, f32)> = Vec::new();
        if t_spec.kind == FireworkKind::Mine {
            let xs: &[f32] = if prof.burst_at == BurstAt::Sides {
                &[0.25, 0.75]
            } else {
                &[0.3 + rng.next_f32() * 0.4]
            };
            for (idx, &fx) in xs.iter().enumerate() {
                pts.push((
                    fx * width - reg.cx * width,
                    height * 0.94 - reg.cy * height,
                    r_at + idx as f32 * 0.15,
                ));
            }
        } else {
            match prof.burst_at {
                BurstAt::Behind => {
                    pts.push((cx + (rng.next_f32() - 0.5) * bw * 0.15, cy - t * 0.15, r_at));
                }
                BurstAt::Above => {
                    pts.push((
                        cx + (rng.next_f32() - 0.5) * bw * 0.3,
                        min_y.max(by - t * 0.45),
                        r_at,
                    ));
                }
                BurstAt::Sides => {
                    let e = side_cap.min(bw * 0.5 + t * 0.35);
                    pts.push((cx - e, min_y.max(cy - t * 0.3), r_at));
                    pts.push((cx + e, min_y.max(cy - t * 0.3), r_at + 0.15));
                }
                BurstAt::Sky => {
                    let e = timing.enter_at + 0.6;
                    let (sx, sy) = screen_to_shot(
                        width * (0.2 + rng.next_f32() * 0.6),
                        height * (0.12 + rng.next_f32() * 0.22),
                        e,
                    );
                    pts.push((sx, sy, r_at));
                }
            }
        }
        for (idx, (px, py, pat)) in pts.into_iter().enumerate() {
            let clamped_x = px.clamp(-reg.cx * width + width * 0.06, width * (1.0 - reg.cx) - width * 0.06);
            let (sq, rot) = shape_tilt(t_spec.kind, &mut rng);
            mains_info.push((clamped_x, py, pat, t_spec.radius * unit));
            bursts.push(BurstEvent {
                x: clamped_x,
                y: py,
                at: pat,
                spec: t_spec,
                seed: format!("{seed}:{shot_id}:main{idx}"),
                scale: 1.0,
                squash: sq,
                rotation: rot,
            });
            if prof.launch && launches_enabled && t_spec.kind != FireworkKind::Mine {
                add_launch(clamped_x, py, pat, &format!("main{idx}"), &mut rng, &mut launches);
            }
        }
    }

    if let Some(s_spec) = prof.sung_burst {
        let non_blank: Vec<(usize, (f32, f32, f32, f32, bool))> = anchors_enter
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, a)| !a.4 && a.3 >= timing.enter_at && a.3 < timing.exit_at)
            .collect();
        let cap = 28usize;
        let stride = if non_blank.len() <= cap {
            1.0
        } else {
            non_blank.len() as f32 / cap as f32
        };
        let pick_cnt = non_blank.len().min(cap);
        for a in 0..pick_cnt {
            let idx_in_nb = (a as f32 * stride).floor() as usize;
            let (k, (ax, ay, asize, sung_at, _)) = non_blank[idx_in_nb];
            let mut sp = s_spec;
            if sp.color_len > 0 {
                let mut rotated = [0usize; 4];
                for m in 0..sp.color_len {
                    rotated[m] = sp.colors[(m + a) % sp.color_len];
                }
                sp.colors = rotated;
            } else {
                sp.colors = [a, 0, 0, 0];
                sp.color_len = 1;
            }
            let sc = (asize / (unit * 0.1).max(1.0)).clamp(0.6, 1.6);
            bursts.push(BurstEvent {
                x: ax,
                y: ay - asize * 0.1,
                at: sung_at,
                spec: sp,
                seed: format!("{seed}:{shot_id}:sung{k}"),
                scale: sc,
                squash: 1.0,
                rotation: 0.0,
            });
        }
    }

    bursts.sort_by(|a, b| a.at.total_cmp(&b.at));
    (bursts, launches, mains_info)
}

// ---------------------------------------------------------------------------
// Ambient stage (`Cr`, `mr`, `yr`, `br`, `gr`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct AmbientParticle {
    sprite: SpriteId,
    tint: u32,
    x: f32,
    y0: f32,
    size: f32,
    alpha: f32,
    parallax: f32,
    speed: f32,
    freq: f32,
    phase: f32,
    sway: f32,
}

pub struct AmbientStage {
    stars: Vec<AmbientParticle>,
    smoke: Vec<AmbientParticle>,
    embers: Vec<AmbientParticle>,
    bokeh: Vec<AmbientParticle>,
    distant_rate: f32,
    distant_max: usize,
    distant_cache: Vec<(isize, f32, BurstPlan)>,
    seed: String,
    start_time: f32,
    end_time: f32,
    band_height: f32,
    margin: f32,
    width: f32,
    height: f32,
    unit: f32,
    density: f32,
    palette: HanabiPalette,
    // Unit collage (`mr`)
    paper_color: u32,
    dot_alpha: f32,
    film_color: u32,
    film_speed: f32,
}

impl AmbientStage {
    pub fn new(
        width: f32,
        height: f32,
        seed: &str,
        pal: &HanabiPalette,
        start_time: f32,
        end_time: f32,
        density: f32,
        distant_rate: f32,
        collage_amount: f32,
    ) -> Self {
        let mut rng = SeedRng::from_seed(&format!("{seed}:ambient:ambient"));
        let unit = width.min(height);
        let margin = unit * 0.36;
        let band_height = height + margin * 2.0;
        let s = density.clamp(0.0, 2.0);
        let x_star = mix_u32(LIGHT_INK, pal.glow, 0.25);
        let spark_at = |i: usize| {
            pal.sparks
                .get(i % pal.sparks.len().max(1))
                .copied()
                .unwrap_or(LIGHT_INK)
        };

        let stars = (0..((110.0 * s).round() as usize))
            .map(|_| {
                let star4 = rng.next_f32() < 0.08;
                let t = rng.next_f32();
                AmbientParticle {
                    sprite: if star4 { SpriteId::Star4 } else { SpriteId::Dot },
                    tint: if star4 { mix_u32(LIGHT_INK, pal.glow, 0.4) } else { x_star },
                    x: rng.next_f32() * width,
                    y0: rng.next_f32() * band_height,
                    size: unit * if star4 { 0.012 + rng.next_f32() * 0.01 } else { 0.002 + rng.next_f32() * 0.004 },
                    alpha: if star4 { 0.7 } else { 0.2 + rng.next_f32() * 0.55 },
                    parallax: 0.2 + t * 0.22,
                    speed: 0.0,
                    freq: 0.15 + rng.next_f32() * 0.7,
                    phase: rng.next_f32() * TAU,
                    sway: 0.0,
                }
            })
            .collect();

        let smoke = (0..((5.0 * s.min(1.5)).round() as usize))
            .map(|i| AmbientParticle {
                sprite: SpriteId::Glow,
                tint: mix_u32(spark_at(i), 10_133_684, 0.6),
                x: width * (0.1 + rng.next_f32() * 0.8),
                y0: rng.next_f32() * band_height,
                size: unit * (0.6 + rng.next_f32() * 0.5) * 0.8,
                alpha: 0.035 + rng.next_f32() * 0.035,
                parallax: 0.3,
                speed: 0.0,
                freq: 0.03 + rng.next_f32() * 0.04,
                phase: rng.next_f32() * TAU,
                sway: unit * (0.05 + rng.next_f32() * 0.08),
            })
            .collect();

        let embers = (0..((40.0 * s).round() as usize))
            .map(|i| AmbientParticle {
                sprite: SpriteId::Glow,
                tint: mix_u32(WARM_GOLD_BASE, spark_at(i), 0.3),
                x: rng.next_f32() * width,
                y0: rng.next_f32() * band_height,
                size: unit * (0.012 + rng.next_f32() * 0.016),
                alpha: 0.55 + rng.next_f32() * 0.45,
                parallax: 1.25 + rng.next_f32() * 0.1,
                speed: unit * (0.05 + rng.next_f32() * 0.12),
                freq: 0.4 + rng.next_f32() * 0.9,
                phase: rng.next_f32() * TAU,
                sway: unit * (0.008 + rng.next_f32() * 0.02),
            })
            .collect();

        let bokeh = (0..((6.0 * s).round() as usize))
            .map(|i| AmbientParticle {
                sprite: SpriteId::Glow,
                tint: spark_at(i + 2),
                x: rng.next_f32() * width,
                y0: rng.next_f32() * band_height,
                size: unit * (0.08 + rng.next_f32() * 0.1),
                alpha: 0.06 + rng.next_f32() * 0.08,
                parallax: 1.45,
                speed: unit * (0.01 + rng.next_f32() * 0.02),
                freq: 0.1 + rng.next_f32() * 0.2,
                phase: rng.next_f32() * TAU,
                sway: unit * 0.02,
            })
            .collect();

        let mut u_rng = SeedRng::from_seed(&format!("{seed}:unit-collage"));
        let f_col = KAWAII_STICKER_RING
            [((u_rng.next_f32() * 6.0).floor() as usize) % KAWAII_STICKER_RING.len()];

        Self {
            stars,
            smoke,
            embers,
            bokeh,
            distant_rate,
            distant_max: (240.0 * s.min(1.5)).round() as usize,
            distant_cache: Vec::new(),
            seed: format!("{seed}:ambient"),
            start_time,
            end_time,
            band_height,
            margin,
            width,
            height,
            unit,
            density: s,
            palette: pal.clone(),
            paper_color: pal.paper,
            dot_alpha: 0.05 + 0.03 * collage_amount.min(1.0),
            film_color: f_col,
            film_speed: unit * 0.03,
        }
    }

    pub fn emit_back(
        &mut self,
        t: f32,
        rise_y: f32,
        collage_active: bool,
        normal_out: &mut Vec<SpriteInstance>,
        add_out: &mut Vec<SpriteInstance>,
    ) {
        let wrap_y = |y0: f32, par: f32, off: f32| {
            wrap_mod(y0 + rise_y * par + off + self.margin, self.band_height) - self.margin
        };
        let push_if_vis = |out: &mut Vec<SpriteInstance>, p: &AmbientParticle, x: f32, y: f32, sz: f32, a: f32| {
            if a > 0.004 && y > -sz && y < self.height + sz {
                out.push(SpriteInstance::from_id(p.sprite, x, y, sz, sz, 0.0, p.tint, a));
            }
        };

        for p in &self.smoke {
            let y = wrap_y(p.y0, p.parallax, -t * self.unit * 0.01);
            let x = p.x + (t * p.freq * TAU + p.phase).sin() * p.sway;
            let sz = p.size * (1.0 + 0.1 * (t * 0.2 + p.phase).sin());
            push_if_vis(normal_out, p, x, y, sz, p.alpha);
        }
        for p in &self.stars {
            let y = wrap_y(p.y0, p.parallax, 0.0);
            let a = 0.55 + 0.45 * (t * p.freq * TAU + p.phase).sin();
            push_if_vis(normal_out, p, p.x, y, p.size * (0.85 + 0.3 * a), p.alpha * a);
        }

        if self.distant_rate > 0.0 && self.distant_max > 0 {
            const DISTANT_DUR: f32 = 2.6;
            const DISTANT_KINDS: [FireworkKind; 9] = [
                FireworkKind::Kiku,
                FireworkKind::Botan,
                FireworkKind::Ring,
                FireworkKind::Yanagi,
                FireworkKind::Senrin,
                FireworkKind::Kamuro,
                FireworkKind::Strobe,
                FireworkKind::Kiku,
                FireworkKind::Botan,
            ];
            let max_slots = ((self.end_time - self.start_time) * self.distant_rate).floor().max(0.0) as isize;
            let lo = (((t - DISTANT_DUR - self.start_time) * self.distant_rate).floor() as isize - 1).max(0);
            let hi = (((t - self.start_time) * self.distant_rate).floor() as isize).min(max_slots - 1);
            self.distant_cache.retain(|(id, _, _)| *id >= lo && *id <= hi);
            for slot in lo..=hi {
                if !self.distant_cache.iter().any(|(id, _, _)| *id == slot) {
                    let seed_mod = (hash_str(&self.seed) % 9973) as f32 + 0.37;
                    let s = |k: i32| pseudo_noise(slot as f32 * 17.0 + k as f32, seed_mod);
                    let at = self.start_time + (slot as f32 + 0.1 + s(1) * 0.8) / self.distant_rate;
                    let kind = DISTANT_KINDS[((s(2) * DISTANT_KINDS.len() as f32).floor() as usize) % DISTANT_KINDS.len()];
                    let x = self.width * (0.06 + s(3) * 0.88);
                    let y0 = self.band_height * s(4);
                    let spec = BurstSpec::new(
                        kind,
                        &[
                            (s(10) * 5.0).floor() as usize,
                            (s(11) * 5.0).floor() as usize,
                            (s(12) * 5.0).floor() as usize,
                        ],
                    )
                    .with_count(26 + (s(5) * 20.0).floor() as usize)
                    .with_radius(0.045 + s(8) * 0.045)
                    .with_duration(DISTANT_DUR * (0.75 + s(9) * 0.25))
                    .with_trail(0.3 + s(13) * 0.4)
                    .with_twinkle(s(14) * 0.6);
                    let ev = BurstEvent {
                        x,
                        y: 0.0,
                        at,
                        spec,
                        seed: format!("{}:distant:{slot}", self.seed),
                        scale: 1.0,
                        squash: 0.35 + s(6) * 0.65,
                        rotation: (s(7) - 0.5) * 0.8,
                    };
                    let plan = build_firework_burst(&ev, &self.palette, self.unit, self.density.min(1.5));
                    self.distant_cache.push((slot, y0, plan));
                }
            }
            for (_, y0, plan) in &self.distant_cache {
                if t >= plan.at && t <= plan.end {
                    let py = wrap_y(*y0, 0.55, 0.0);
                    emit_burst_plans(&[plan], t, 0.0, py, 0.6, normal_out, add_out, self.distant_max);
                }
            }
        }

        if collage_active {
            // The 52px atlas tile is painted at 2x (26 logical pixels).
            let rep_u = (self.width * 1.2) / 26.0;
            let tile_y = (rise_y * 0.35) / 26.0;
            normal_out.push(SpriteInstance::tiled(
                SpriteId::UnitDots,
                self.width * 0.5,
                self.height * 0.5,
                self.width * 1.2,
                self.height * 1.2,
                0.0,
                self.paper_color,
                self.dot_alpha,
                0.0,
                -tile_y,
                rep_u,
                (self.height * 1.2) / 26.0,
            ));
        }
    }

    pub fn emit_front(
        &self,
        t: f32,
        rise_y: f32,
        collage_active: bool,
        normal_out: &mut Vec<SpriteInstance>,
    ) {
        let wrap_y = |y0: f32, par: f32, off: f32| {
            wrap_mod(y0 + rise_y * par + off + self.margin, self.band_height) - self.margin
        };
        let push_if_vis = |out: &mut Vec<SpriteInstance>, p: &AmbientParticle, x: f32, y: f32, sz: f32, a: f32| {
            if a > 0.004 && y > -sz && y < self.height + sz {
                out.push(SpriteInstance::from_id(p.sprite, x, y, sz, sz, 0.0, p.tint, a));
            }
        };
        for p in &self.bokeh {
            let y = wrap_y(p.y0, p.parallax, -t * p.speed);
            let x = p.x + (t * p.freq * TAU + p.phase).sin() * p.sway;
            let a = p.alpha * (0.8 + 0.2 * (t * 0.5 + p.phase).sin());
            push_if_vis(normal_out, p, x, y, p.size, a);
        }
        for p in &self.embers {
            let y = wrap_y(p.y0, p.parallax, -t * p.speed);
            let x = p.x + (t * p.freq * TAU + p.phase).sin() * p.sway;
            let flk = if pseudo_noise((t * 14.0 + p.phase * 10.0).floor(), p.phase) < 0.25 {
                0.35
            } else {
                1.0
            };
            let s = 0.35 + 0.65 * clamp01(y / self.height);
            push_if_vis(normal_out, p, x, y, p.size * (0.8 + 0.4 * flk), p.alpha * flk * s);
        }
        if collage_active {
            // Left vertical film strip (`mr`)
            let f_thick = (self.unit * 0.055).max(20.0);
            let strip_len = self.height * 1.3;
            let film_x = (f_thick * 0.9).max(self.width * 0.022);
            let period_w = (f_thick * 1.18 * 3.0).round();
            let offset_px = -(rise_y + self.film_speed * (t - self.start_time));
            let tile_u = -(offset_px / period_w);
            let rep_u = strip_len / period_w;
            normal_out.push(SpriteInstance::tiled(
                SpriteId::StripFilm,
                film_x,
                self.height * 0.5,
                strip_len,
                f_thick,
                -FRAC_PI_2,
                self.film_color,
                0.92,
                tile_u,
                0.0,
                rep_u,
                1.0,
            ));
        }
    }
}

/// Exact `distantBursts` rate (`N`) for a paragraph (`createHanabiPixiRuntime.js` L7845-7850).
pub fn paragraph_distant_rate(shots: &[crate::hanabi_upstream::program::ProgramShot], profiles: &[ShotProfile]) -> f32 {
    if shots.is_empty() {
        return 0.0;
    }
    let sum: f32 = shots
        .iter()
        .map(|s| match profiles[s.profile_index].mood {
            super::program::MoodKind::Quiet => 0.08,
            super::program::MoodKind::Neutral => 0.2,
            super::program::MoodKind::Loud => 0.35,
        })
        .sum();
    sum / shots.len() as f32
}
