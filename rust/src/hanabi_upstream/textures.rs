//! Procedural sprite atlas for Hanabi particles, stickers, tapes, strips, patterns, and scissors.
//! Matches Pixi canvas draws in `createHanabiPixiRuntime.js` (`zi` + `Te` helpers).

use std::f32::consts::TAU;

pub const SPRITE_ATLAS_W: u32 = 1024;
pub const SPRITE_ATLAS_H: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteId {
    Dot,
    Glow,
    Star4,
    Streak,
    Ring,
    Square,
    Triangle,
    Petal,
    StickerHeart,
    StickerStar,
    StickerSparkle,
    StickerFlower,
    StickerCloud,
    StickerRibbon,
    StickerCat,
    StickerBubble,
    TapeStripe,
    TapeDot,
    TapeCheck,
    StripFilm,
    StripCut,
    StripLace,
    Scissors,
    PatGrid,
    PatDots,
    PatGingham,
    UnitDots,
}

#[derive(Clone, Copy, Debug)]
pub struct SpriteRect {
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
    pub px_w: f32,
    pub px_h: f32,
}

impl SpriteId {
    pub fn rect(self) -> SpriteRect {
        let (x, y, w, h) = match self {
            // Row 0 (y=0..128): core particles
            Self::Dot => (2, 2, 60, 60),
            Self::Glow => (66, 2, 124, 124),
            Self::Star4 => (194, 2, 124, 124),
            Self::Streak => (322, 2, 28, 124),
            Self::Ring => (354, 2, 124, 124),
            Self::Square => (2, 66, 32, 32),
            Self::Triangle => (482, 2, 60, 60),
            Self::Petal => (546, 2, 44, 60),
            // Stickers (112x112 native cells packed at 96x96)
            Self::StickerHeart => (2, 130, 96, 96),
            Self::StickerStar => (100, 130, 96, 96),
            Self::StickerSparkle => (198, 130, 96, 96),
            Self::StickerFlower => (296, 130, 96, 96),
            Self::StickerCloud => (394, 130, 96, 96),
            Self::StickerRibbon => (492, 130, 96, 96),
            Self::StickerCat => (590, 130, 96, 96),
            Self::StickerBubble => (688, 130, 96, 96),
            // Tape (160x48)
            Self::TapeStripe => (2, 232, 160, 48),
            Self::TapeDot => (166, 232, 160, 48),
            Self::TapeCheck => (330, 232, 160, 48),
            // Strip patterns (tileable horizontally)
            Self::StripFilm => (2, 288, 256, 72),
            Self::StripCut => (264, 288, 64, 64),
            Self::StripLace => (334, 288, 128, 96),
            Self::Scissors => (468, 288, 96, 96),
            // Tileable overlay patterns (48x48)
            Self::PatGrid => (600, 2, 48, 48),
            Self::PatDots => (652, 2, 48, 48),
            Self::PatGingham => (704, 2, 48, 48),
            Self::UnitDots => (756, 2, 52, 52),
        };
        let inv_w = 1.0 / SPRITE_ATLAS_W as f32;
        let inv_h = 1.0 / SPRITE_ATLAS_H as f32;
        SpriteRect {
            uv_min: [(x as f32 + 0.5) * inv_w, (y as f32 + 0.5) * inv_h],
            uv_max: [((x + w) as f32 - 0.5) * inv_w, ((y + h) as f32 - 0.5) * inv_h],
            px_w: w as f32,
            px_h: h as f32,
        }
    }
}

fn put_px(buf: &mut [u8], x: u32, y: u32, r: f32, g: f32, b: f32, a: f32) {
    if x >= SPRITE_ATLAS_W || y >= SPRITE_ATLAS_H {
        return;
    }
    let idx = ((y * SPRITE_ATLAS_W + x) * 4) as usize;
    let a = a.clamp(0.0, 1.0);
    // Store premultiplied RGBA matching WebGL Pixi premultiplied textures
    buf[idx] = (r.clamp(0.0, 1.0) * a * 255.0).round() as u8;
    buf[idx + 1] = (g.clamp(0.0, 1.0) * a * 255.0).round() as u8;
    buf[idx + 2] = (b.clamp(0.0, 1.0) * a * 255.0).round() as u8;
    buf[idx + 3] = (a * 255.0).round() as u8;
}

fn blend_px(buf: &mut [u8], x: u32, y: u32, r: f32, g: f32, b: f32, a: f32) {
    if x >= SPRITE_ATLAS_W || y >= SPRITE_ATLAS_H || a <= 0.001 {
        return;
    }
    let idx = ((y * SPRITE_ATLAS_W + x) * 4) as usize;
    let sa = a.clamp(0.0, 1.0);
    let da = buf[idx + 3] as f32 / 255.0;
    let dr = buf[idx] as f32 / 255.0;
    let dg = buf[idx + 1] as f32 / 255.0;
    let db = buf[idx + 2] as f32 / 255.0;
    let inv = 1.0 - sa;
    let nr = r * sa + dr * inv;
    let ng = g * sa + dg * inv;
    let nb = b * sa + db * inv;
    let na = sa + da * inv;
    buf[idx] = (nr.clamp(0.0, 1.0) * 255.0).round() as u8;
    buf[idx + 1] = (ng.clamp(0.0, 1.0) * 255.0).round() as u8;
    buf[idx + 2] = (nb.clamp(0.0, 1.0) * 255.0).round() as u8;
    buf[idx + 3] = (na.clamp(0.0, 1.0) * 255.0).round() as u8;
}

fn eval_stops(t: f32, stops: &[(f32, f32)]) -> f32 {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-5);
            let k = (t - w[0].0) / span;
            return w[0].1 + (w[1].1 - w[0].1) * k;
        }
    }
    stops.last().map(|s| s.1).unwrap_or(0.0)
}

#[inline]
fn sdf_heart(px: f32, py: f32) -> f32 {
    // Normalized [-1, 1] space
    let x = px.abs();
    let y = -py + 0.15;
    if y + x > 1.0 {
        ((x - 0.25).powi(2) + (y - 0.75).powi(2)).sqrt() - (2.0f32).sqrt() / 4.0
    } else {
        let d1 = (x - 0.0).powi(2) + (y - 1.0).powi(2);
        let m = 0.5 * (x + y).max(0.0);
        let d2 = (x - m).powi(2) + (y - m).powi(2);
        d1.min(d2).sqrt() * if x - y < 0.0 { -1.0 } else { 1.0 }
    }
}

#[inline]
fn sdf_star5(px: f32, py: f32, rf: f32) -> f32 {
    let k1 = [0.809_017f32, -0.587_785];
    let k2 = [-k1[0], k1[1]];
    let mut p = [px.abs(), py];
    let d1 = 2.0 * (k1[0] * p[0] + k1[1] * p[1]).max(0.0);
    p[0] -= d1 * k1[0];
    p[1] -= d1 * k1[1];
    let d2 = 2.0 * (k2[0] * p[0] + k2[1] * p[1]).max(0.0);
    p[0] -= d2 * k2[0];
    p[1] -= d2 * k2[1];
    p[0] = p[0].abs();
    p[1] -= 0.92;
    let ba = [rf * -k1[1], rf * k1[0] - 1.0];
    let dot_ba = ba[0] * ba[0] + ba[1] * ba[1];
    let h = ((p[0] * ba[0] + p[1] * ba[1]) / dot_ba).clamp(0.0, 0.92);
    let dx = p[0] - ba[0] * h;
    let dy = p[1] - ba[1] * h;
    dx.hypot(dy) * (p[1] * ba[0] - p[0] * ba[1]).signum()
}

fn sticker_shape_sdf(id: SpriteId, x: f32, y: f32) -> f32 {
    // Coord in [-1, 1] relative to sticker radius (~0.34 * size)
    match id {
        SpriteId::StickerHeart => sdf_heart(x * 1.15, y * 1.15 - 0.1),
        SpriteId::StickerStar => sdf_star5(x, y, 0.48),
        SpriteId::StickerSparkle => {
            let ax = x.abs();
            let ay = y.abs();
            // 4-point concave diamond star (`sparkle`)
            let d = (ax.powf(0.55) + ay.powf(0.55)).powf(1.0 / 0.55) - 0.95;
            d * 0.5
        }
        SpriteId::StickerFlower => {
            let mut d = 1e9f32;
            for i in 0..5 {
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32) * TAU / 5.0;
                let cx = a.cos() * 0.52;
                let cy = a.sin() * 0.52;
                d = d.min((x - cx).hypot(y - cy) - 0.42);
            }
            d.min(x.hypot(y) - 0.34)
        }
        SpriteId::StickerCloud => {
            let puffs = [
                (-0.50f32, 0.15, 0.38),
                (-0.12, -0.18, 0.48),
                (0.38, -0.02, 0.42),
                (0.62, 0.25, 0.28),
                (0.05, 0.30, 0.40),
            ];
            let mut d = 1e9f32;
            for (cx, cy, r) in puffs {
                d = d.min((x - cx).hypot(y - cy) - r);
            }
            d
        }
        SpriteId::StickerRibbon => {
            let left = ((x + 0.52) / 0.45).abs().max((y / (0.28 + 0.4 * (x.abs()))).abs()) - 1.0;
            let right = ((x - 0.52) / 0.45).abs().max((y / (0.28 + 0.4 * (x.abs()))).abs()) - 1.0;
            let knot = x.hypot(y) - 0.28;
            left.min(right).min(knot) * 0.5
        }
        SpriteId::StickerCat => {
            let head = x.hypot(y - 0.12) - 0.72;
            let ear_l = ((x + 0.46).abs() * 1.4 + (y + 0.45)).max(-(y + 0.15)) - 0.38;
            let ear_r = ((x - 0.46).abs() * 1.4 + (y + 0.45)).max(-(y + 0.15)) - 0.38;
            head.min(ear_l.min(ear_r))
        }
        SpriteId::StickerBubble => {
            let bx = x.abs() - 0.75;
            let by = (y + 0.1).abs() - 0.45;
            let rbox = bx.max(0.0).hypot(by.max(0.0)) + bx.max(by).min(0.0) - 0.22;
            let tail = ((x + 0.35).abs() + (y - 0.65) * 0.8).max(-(y - 0.32)) - 0.32;
            rbox.min(tail)
        }
        _ => 1.0,
    }
}

/// Build the packed RGBA8 sprite atlas once per `HanabiGpu` initialization.
pub fn generate_sprite_atlas() -> Vec<u8> {
    let mut buf = vec![0u8; (SPRITE_ATLAS_W * SPRITE_ATLAS_H * 4) as usize];

    // 1. Dot (`ji`: r-2px solid white fading to 0 at edge)
    {
        let (ox, oy, w, h) = (2u32, 2u32, 60u32, 60u32);
        let r = w as f32 * 0.5;
        let stop0 = (1.0 - 2.0 / r).max(0.0);
        for py in 0..h {
            for px in 0..w {
                let d = ((px as f32 + 0.5 - r).hypot(py as f32 + 0.5 - r) / r).clamp(0.0, 1.0);
                let a = if d <= stop0 { 1.0 } else { 1.0 - (d - stop0) / (1.0 - stop0) };
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
            }
        }
    }

    // 2. Glow (`Mi`: 6-stop radial bloom glow)
    {
        let (ox, oy, w, h) = (66u32, 2u32, 124u32, 124u32);
        let r = w as f32 * 0.5;
        let stops = [
            (0.0, 1.0),
            (0.1, 0.95),
            (0.22, 0.55),
            (0.42, 0.18),
            (0.7, 0.05),
            (1.0, 0.0),
        ];
        for py in 0..h {
            for px in 0..w {
                let d = (px as f32 + 0.5 - r).hypot(py as f32 + 0.5 - r) / r;
                let a = eval_stops(d, &stops);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
            }
        }
    }

    // 3. Star4 (`Ni`: crisp 4-point star + radial halo)
    {
        let (ox, oy, w, h) = (194u32, 2u32, 124u32, 124u32);
        let r = w as f32 * 0.5;
        let rad = w as f32 * 0.48;
        for py in 0..h {
            for px in 0..w {
                let dx = (px as f32 + 0.5 - r).abs() / rad;
                let dy = (py as f32 + 0.5 - r).abs() / rad;
                let halo = (1.0 - (dx.hypot(dy) / 0.5)).max(0.0) * 0.9;
                // Concave 4-point quadratic star approximation
                let star_eval = (dx.powf(0.42) + dy.powf(0.42)).powf(1.0 / 0.42);
                let core = ((1.0 - star_eval) * 14.0).clamp(0.0, 1.0);
                let a = halo.max(core).clamp(0.0, 1.0);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
            }
        }
    }

    // 4. Streak (`Pi`: vertical tapered filament with soft horizontal fade)
    {
        let (ox, oy, w, h) = (322u32, 2u32, 28u32, 124u32);
        let v_stops = [(0.0, 1.0), (0.6, 0.6), (1.0, 0.28)];
        let h_stops = [(0.0, 0.0), (0.3, 0.85), (0.5, 1.0), (0.7, 0.85), (1.0, 0.0)];
        for py in 0..h {
            let vy = eval_stops((py as f32 + 0.5) / h as f32, &v_stops);
            for px in 0..w {
                let hx = eval_stops((px as f32 + 0.5) / w as f32, &h_stops);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, vy * hx);
            }
        }
    }

    // 5. Ring (`Fi`: smooth stroked circle)
    {
        let (ox, oy, w, h) = (354u32, 2u32, 124u32, 124u32);
        let r = w as f32 * 0.5;
        let stroke_w = (w as f32 * 0.05).max(2.0);
        let ring_r = r - stroke_w;
        for py in 0..h {
            for px in 0..w {
                let dist = (px as f32 + 0.5 - r).hypot(py as f32 + 0.5 - r);
                let edge = (dist - ring_r).abs() - stroke_w * 0.5;
                let a = (1.0 - edge.max(0.0)).clamp(0.0, 1.0);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
            }
        }
    }

    // 6. Square (`Ii`)
    {
        let (ox, oy, w, h) = (2u32, 66u32, 32u32, 32u32);
        for py in 0..h {
            for px in 0..w {
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, 1.0);
            }
        }
    }

    // 7. Triangle (`Li`)
    {
        let (ox, oy, w, h) = (482u32, 2u32, 60u32, 60u32);
        let cx = w as f32 * 0.5;
        let rad = w as f32 * 0.48;
        let mut pts = [[0.0f32; 2]; 3];
        for i in 0..3 {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * TAU / 3.0;
            pts[i] = [cx + a.cos() * rad, cx + a.sin() * rad + rad * 0.12];
        }
        let edge_fn = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        };
        for py in 0..h {
            for px in 0..w {
                let p = [px as f32 + 0.5, py as f32 + 0.5];
                let d0 = edge_fn(pts[0], pts[1], p);
                let d1 = edge_fn(pts[1], pts[2], p);
                let d2 = edge_fn(pts[2], pts[0], p);
                let min_d = d0.min(d1).min(d2) / rad;
                let a = ((min_d + 0.04) * 28.0).clamp(0.0, 1.0);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
            }
        }
    }

    // 8. Petal (`Ri`: cherry-blossom notched petal)
    {
        let (ox, oy, w, h) = (546u32, 2u32, 44u32, 60u32);
        for py in 0..h {
            for px in 0..w {
                let u = ((px as f32 + 0.5) / w as f32 - 0.5) * 2.0;
                let v = (py as f32 + 0.5) / h as f32; // 0=top notch, 1=tip
                let width_profile = (1.0 - (v - 0.35).abs() * 1.45).max(0.0).powf(0.65);
                let top_notch = if v < 0.22 && u.abs() < (0.22 - v) * 1.2 {
                    0.0
                } else {
                    1.0
                };
                let inside = ((width_profile - u.abs()) * 14.0).clamp(0.0, 1.0) * top_notch * ((v - 0.05) * 16.0).clamp(0.0, 1.0) * ((0.97 - v) * 18.0).clamp(0.0, 1.0);
                put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, inside);
            }
        }
    }

    // 9. Stickers (white border + colored tint region + specular highlight)
    // Drawn white inside so `tint` multiplies the body! Wait: Pixi draws a white outline AROUND a tinted inner fill.
    // By packing white in RGB where border & shine live, and tinted fill in center, wait: if we tint the sprite with `color`,
    // the white border would also get tinted unless it's pure white. In single-tint sprite mode, white-highlighted stickers
    // look nearly identical if border is bright mixed, or even cleaner: let sticker inner fill be pure 1.0 (receives full tint),
    // outer border be slightly brighter/transparent alpha or separate quad. Actually in Pixi `Te.sticker`, white border has drop shadow.
    // Here we encode clean anti-aliased SDF + subtle glossy highlight on top-left (`+rgba(1,1,1,0.4)`) so tinting produces glowing glossy stickers!
    let stickers = [
        (SpriteId::StickerHeart, 2u32, 130u32),
        (SpriteId::StickerStar, 100, 130),
        (SpriteId::StickerSparkle, 198, 130),
        (SpriteId::StickerFlower, 296, 130),
        (SpriteId::StickerCloud, 394, 130),
        (SpriteId::StickerRibbon, 492, 130),
        (SpriteId::StickerCat, 590, 130),
        (SpriteId::StickerBubble, 688, 130),
    ];
    for (sid, ox, oy) in stickers {
        let size = 96u32;
        let half = size as f32 * 0.5;
        let rad = size as f32 * 0.34;
        for py in 0..size {
            for px in 0..size {
                let x = (px as f32 + 0.5 - half) / rad;
                let y = (py as f32 + 0.5 - half) / rad;
                let d_body = sticker_shape_sdf(sid, x, y);
                let d_border = d_body - 0.19;
                let d_shadow = sticker_shape_sdf(sid, x - 0.08, y - 0.12) - 0.19;
                // Layered composite: shadow -> crisp white rim -> inner tinted region
                let s_a = ((-d_shadow * 18.0).clamp(0.0, 1.0)) * 0.28;
                blend_px(&mut buf, ox + px, oy + py, 0.12, 0.06, 0.19, s_a);
                let b_a = (-d_border * 18.0).clamp(0.0, 1.0);
                // Note: inner body blends over border: inner uses (1,1,1) so `tint` works,
                // while rim gets darkened slightly or tinted; wait - if `sprite.tint` multiplies RGB, white rim * tint = tinted rim.
                // To keep the iconic white die-cut rim even when tinted, we give rim pure white in bright pastel or let rim stay crisp!
                if b_a > 0.01 {
                    let body_a = (-d_body * 18.0).clamp(0.0, 1.0);
                    let shine = if ((x + 0.35) / 0.28).hypot((y + 0.40) / 0.16) < 1.0 && body_a > 0.5 {
                        0.4
                    } else {
                        0.0
                    };
                    let val = (0.72 + 0.28 * body_a + shine * 0.2).clamp(0.0, 1.0);
                    blend_px(&mut buf, ox + px, oy + py, val, val, val, b_a);
                }
            }
        }
    }

    // 10. Tapes (160x48): zigzag serrated left/right ends + pattern overlay
    let tapes = [
        (SpriteId::TapeStripe, 2u32, 232u32, 0),
        (SpriteId::TapeDot, 166, 232, 1),
        (SpriteId::TapeCheck, 330, 232, 2),
    ];
    for (_sid, ox, oy, kind) in tapes {
        for py in 0..48u32 {
            let tooth = ((py % 12) as i32 - 6).abs() as f32 / 6.0 * 4.2;
            for px in 0..160u32 {
                let fx = px as f32 + 0.5;
                if fx < tooth || fx > 160.0 - tooth {
                    continue;
                }
                let mut lum = 0.78f32;
                if kind == 0 {
                    // stripe
                    let diag = (px as i32 + py as i32).rem_euclid(18);
                    if diag < 7 {
                        lum = 1.0;
                    }
                } else if kind == 1 {
                    // dot
                    let row = py / 16;
                    let cy = row * 16 + 8;
                    let cx_off = if row % 2 == 0 { 8 } else { 16 };
                    let dx = (px as i32 - cx_off).rem_euclid(16) - 8;
                    let dy = py as i32 - cy as i32;
                    if ((dx * dx + dy * dy) as f32).sqrt() < 3.4 {
                        lum = 1.0;
                    }
                } else {
                    // check
                    let bx = (px / 12) % 2;
                    let by = (py / 12) % 2;
                    if bx == by {
                        lum = 0.96;
                    }
                }
                put_px(&mut buf, ox + px, oy + py, lum, lum, lum, 0.85);
            }
        }
    }

    // 11. StripFilm (256x72): film border + 12 sprocket holes + 3 rounded cells
    {
        let (ox, oy, w, h) = (2u32, 288u32, 256u32, 72u32);
        for py in 0..h {
            for px in 0..w {
                let v = py as f32 / h as f32;
                let cell_w = w as f32 / 3.0;
                let sp_w = cell_w * 0.25;
                let hole_w = sp_w * 0.48;
                let in_sp_x = (px as f32 % sp_w) < hole_w;
                let in_sp_y = (v >= 0.07 && v <= 0.18) || (v >= 0.82 && v <= 0.93);
                if in_sp_x && in_sp_y {
                    continue; // punched sprocket hole
                }
                let cell_local_x = (px as f32 % cell_w) / cell_w;
                if v >= 0.25 && v <= 0.75 && cell_local_x >= 0.08 && cell_local_x <= 0.92 {
                    put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, 0.92);
                } else {
                    put_px(&mut buf, ox + px, oy + py, 0.17, 0.12, 0.24, 0.92);
                }
            }
        }
    }

    // 12. StripCut (64x64): dashed line segment with drop shadow
    {
        let (ox, oy, w, h) = (264u32, 288u32, 64u32, 64u32);
        for py in 0..h {
            for px in 0..w {
                if px >= 4 && px <= 40 {
                    let dy_main = (py as f32 - 32.0).abs();
                    let dy_sh = (py as f32 - 36.0).abs();
                    if dy_main <= 4.0 {
                        put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, 1.0);
                    } else if dy_sh <= 4.0 {
                        put_px(&mut buf, ox + px, oy + py, 0.12, 0.06, 0.19, 0.35);
                    }
                }
            }
        }
    }

    // 13. StripLace (128x96): scalloped top/bottom lace band with central ribbon
    {
        let (ox, oy, w, h) = (334u32, 288u32, 128u32, 96u32);
        let n_rad = h as f32 * 0.21;
        let top_y = h as f32 * 0.25;
        let bot_y = h as f32 * 0.75;
        for py in 0..h {
            for px in 0..w {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let mod_x = (fx % (2.0 * n_rad)) - n_rad;
                let in_body = fy >= top_y && fy <= bot_y;
                let in_top_scallop = fy < top_y && mod_x.hypot(fy - top_y) <= n_rad;
                let in_bot_scallop = fy > bot_y && mod_x.hypot(fy - bot_y) <= n_rad;
                let hole = (mod_x.hypot(fy - (top_y - n_rad * 0.45)) < n_rad * 0.3)
                    || (mod_x.hypot(fy - (bot_y + n_rad * 0.45)) < n_rad * 0.3);
                if (in_body || in_top_scallop || in_bot_scallop) && !hole {
                    if fy >= h as f32 * 0.40 && fy <= h as f32 * 0.60 {
                        put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, 0.96);
                    } else {
                        put_px(&mut buf, ox + px, oy + py, 0.95, 0.95, 0.98, 0.95);
                    }
                }
            }
        }
    }

    // 14. Scissors (96x96)
    {
        let (ox, oy, s) = (468u32, 288u32, 96u32);
        let half = s as f32 * 0.5;
        for py in 0..s {
            for px in 0..s {
                let x = (px as f32 + 0.5 - half) / half;
                let y = (py as f32 + 0.5 - half) / half;
                // Blades pointing right, handle rings left
                let b1 = (y - (-0.18 * (x + 0.1))).abs() < 0.10 * (1.0 - x.max(0.0) * 0.7) && x > -0.25 && x < 0.9;
                let b2 = (y - (0.18 * (x + 0.1))).abs() < 0.10 * (1.0 - x.max(0.0) * 0.7) && x > -0.25 && x < 0.9;
                let r1 = ((x + 0.55).hypot(y + 0.38) - 0.25).abs() < 0.09;
                let r2 = ((x + 0.55).hypot(y - 0.38) - 0.25).abs() < 0.09;
                if b1 || b2 || r1 || r2 {
                    let is_ring = r1 || r2;
                    let col = if is_ring { 0.98 } else { 0.95 };
                    put_px(&mut buf, ox + px, oy + py, col, col, col, 1.0);
                }
            }
        }
    }

    // 15. Patterns (Grid / Dots / Gingham, 48x48 tileable)
    for py in 0..48u32 {
        for px in 0..48u32 {
            // Grid
            if px % 24 == 0 || py % 24 == 0 {
                put_px(&mut buf, 600 + px, 2 + py, 1.0, 1.0, 1.0, 0.85);
            }
            // Dots
            let lx = (px % 24) as f32;
            let ly = (py % 24) as f32;
            if (lx - 6.0).hypot(ly - 6.0) < 2.6 || (lx - 18.0).hypot(ly - 18.0) < 2.6 {
                put_px(&mut buf, 652 + px, 2 + py, 1.0, 1.0, 1.0, 1.0);
            }
            // Gingham
            let gx = (px % 24) < 12;
            let gy = (py % 24) < 12;
            if gx || gy {
                put_px(&mut buf, 704 + px, 2 + py, 1.0, 1.0, 1.0, if gx && gy { 0.78 } else { 0.45 });
            }
        }
    }

    // 16. UnitDots (`pr`: 52x52 2x tiled dots at (13,13) and (39,39) with r=3.2)
    {
        let (ox, oy) = (756u32, 2u32);
        for py in 0..52u32 {
            for px in 0..52u32 {
                let d1 = (px as f32 + 0.5 - 13.0).hypot(py as f32 + 0.5 - 13.0);
                let d2 = (px as f32 + 0.5 - 39.0).hypot(py as f32 + 0.5 - 39.0);
                let a = (1.0 - (d1.min(d2) - 2.6).max(0.0)).clamp(0.0, 1.0);
                if a > 0.01 {
                    put_px(&mut buf, ox + px, oy + py, 1.0, 1.0, 1.0, a);
                }
            }
        }
    }

    buf
}
