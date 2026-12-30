//! Procedural scientific & physics diagrams (19 generators `Gt`), ambient metaball blobs (`he`),
//! page rules/grid/crop/margin marks (`tn`), and dynamic per-frame collision/orbiter packing
//! (`ge`, `we`, `Se`, `Ne`) ported 1:1 from `createMetaphorRuntime.js`.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, PI, SQRT_2};

use bytemuck::{Pod, Zeroable};

use crate::metaphor_upstream::hash::{SeedRng, TAU_F32};
use crate::metaphor_upstream::program::Bounds2D;

pub const MAX_AMBIENT_BLOBS: usize = 80; // de
pub const MAX_DIAGRAM_SHAPES: usize = 240; // Tt
pub const MAX_PAGE_SHAPES: usize = 48; // Et
pub const MAX_GPU_SHAPES: usize = 1024;
const DYNAMIC_RESERVE: usize = 384;

pub const STROKE_HALF: f32 = 0.016; // Dt
const DOT_RADIUS_SCALE: f32 = 0.55; // Ot
const ARC_RADIUS_SCALE: f32 = 0.9; // kt
const WAVE_AMP_SCALE: f32 = 0.75; // At
const AMP_REACH: f32 = 2.0; // fe
const DIAGRAM_BASE_RADIUS: f32 = 1.35; // G
const GRID_PAD_X: f32 = 1.1; // Xt
const GRID_PAD_Y: f32 = 1.15; // Zt
pub const COLLISION_APPROACH_SEC: f32 = 2.6; // _e
pub const COLLISION_LIFE_SEC: f32 = 6.5; // ve
const COLLISION_TRAILS: usize = 5; // ye
const COLLISION_TRAIL_STEP: f32 = 0.3; // be
const SING_ORBIT_LIFE_SEC: f32 = 3.6; // Ce

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ShapeInstance {
    pub pos_x: f32,
    pub pos_y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rot: f32,
    pub ink: f32,
    pub tone: f32,
    pub accent: f32,
    pub shape_kind: f32,
    pub param: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct AnimatedShape {
    pub shape: f32,
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub param: f32,
    pub born: f32,
    pub rot: f32,
    pub ink: f32,
    pub tone: f32,
    pub accent: f32,
    pub amp_x: f32,
    pub amp_y: f32,
    pub w1: f32,
    pub w2: f32,
    pub p1: f32,
    pub p2: f32,
    pub parent: isize,
    pub orbit: f32,
    pub orbit_speed: f32,
    pub steady: bool,
    pub pulse: f32,
}

impl AnimatedShape {
    fn base(shape: f32) -> Self {
        Self {
            shape,
            x: 0.0,
            y: 0.0,
            sx: 1.0,
            sy: 1.0,
            param: 0.0,
            born: 0.0,
            rot: 0.0,
            ink: 0.0,
            tone: 0.0,
            accent: 0.0,
            amp_x: 0.0,
            amp_y: 0.0,
            w1: 0.0,
            w2: 0.0,
            p1: 0.0,
            p2: 0.0,
            parent: -1,
            orbit: 0.0,
            orbit_speed: 0.0,
            steady: false,
            pulse: 0.0,
        }
    }

    fn jittered(rng: &mut SeedRng, shape: f32) -> Self {
        let mut s = Self::base(shape);
        s.w1 = 0.06 + rng.next_f32() * 0.1;
        s.w2 = 0.06 + rng.next_f32() * 0.1;
        s.p1 = rng.next_f32() * TAU_F32;
        s.p2 = rng.next_f32() * TAU_F32;
        s
    }
}

#[derive(Clone, Debug)]
pub struct DiagramNote {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub rot: f32,
    pub align: f32,
    pub born: f32,
}

#[derive(Clone, Copy, Debug)]
struct BoundsMetrics {
    half_w: f32,
    half_h: f32,
    reach: f32,
}

#[inline]
fn metrics(b: Bounds2D) -> BoundsMetrics {
    let half_w = (b.x1 - b.x0) * 0.5;
    let half_h = (b.y1 - b.y0) * 0.5;
    BoundsMetrics {
        half_w,
        half_h,
        reach: half_w.max(half_h).max(2.0),
    }
}

/// Upstream `me(metrics, rng, pad, extra)`.
fn perimeter_pos(m: BoundsMetrics, rng: &mut SeedRng, pad: f32, extra: f32) -> (f32, f32) {
    let ang = rng.next_f32() * TAU_F32;
    let ca = ang.cos();
    let sa = ang.sin();
    let s = ((m.half_w + pad) / ca.abs().max(0.001))
        .min((m.half_h + pad) / sa.abs().max(0.001))
        + rng.next_f32() * extra;
    (ca * s, sa * s)
}

/// Each group numbers its orbit centers locally. Moving a group must also move
/// those indices, or droplets start orbiting unrelated page marks over the lyrics.
pub(super) fn join_shapes(groups: [Vec<AnimatedShape>; 3]) -> Vec<AnimatedShape> {
    let mut joined = Vec::with_capacity(groups.iter().map(Vec::len).sum());
    for group in groups {
        let base = joined.len() as isize;
        for mut shape in group {
            if shape.parent >= 0 {
                shape.parent += base;
            }
            joined.push(shape);
        }
    }
    joined
}

/// Upstream `he(bounds, rng, blobs_tuning, interlude)`.
pub fn build_ambient_blobs(
    bounds: Bounds2D,
    rng: &mut SeedRng,
    blobs: f32,
    interlude: bool,
) -> Vec<AnimatedShape> {
    let m = metrics(bounds);
    let l = blobs * if interlude { 1.5 } else { 1.0 };
    let count = |rng: &mut SeedRng, n: f32| -> usize {
        (n * l + rng.next_f32() * 0.6 * l.min(1.0)).round().max(0.0) as usize
    };
    let radial = |rng: &mut SeedRng, lo: f32, hi: f32| -> (f32, f32) {
        let a = rng.next_f32() * TAU_F32;
        let r = rng.range(lo, hi);
        (
            a.cos() * r * (m.half_w / m.reach + 0.6),
            a.sin() * r * (m.half_h / m.reach + 0.6),
        )
    };

    let mut out = Vec::with_capacity(MAX_AMBIENT_BLOBS);

    // JS evaluates the patch fields before make() draws its four drift values.
    // Keep that order for each shape so the seeded motion stays reproducible.
    // 1. Soft background tone clouds
    for _ in 0..count(rng, 4.0) {
        let sz = rng.range(0.5, 1.4) * m.reach;
        let (x, y) = radial(rng, m.reach * 0.5, m.reach * 2.4);
        let tone = rng.range(0.5, 1.0);
        let amp_x = rng.range(0.3, 1.2);
        let amp_y = rng.range(0.3, 1.0);
        let mut s = AnimatedShape::jittered(rng, 0.0);
        s.x = x;
        s.y = y;
        s.sx = sz;
        s.sy = sz;
        s.tone = tone;
        s.amp_x = amp_x;
        s.amp_y = amp_y;
        s.pulse = 0.5;
        out.push(s);
    }

    // 2. Ink metaballs with orbiting moons
    let main_n = if interlude {
        count(rng, 1.2).min(2)
    } else {
        count(rng, 3.0)
    };
    for _ in 0..main_n {
        let sz = if interlude {
            rng.range(0.1, 0.24)
        } else {
            rng.range(0.25, 0.7)
        } * m.reach;
        let ax = rng.range(0.2, 0.9);
        let ay = rng.range(0.2, 0.8);
        let (x, y) = if interlude {
            radial(rng, m.reach * 0.2, m.reach * 1.6)
        } else {
            perimeter_pos(m, rng, sz * 1.4 + 0.2 + ax.max(ay) * AMP_REACH, m.reach)
        };
        let parent_idx = out.len() as isize;
        let mut s = AnimatedShape::jittered(rng, 0.0);
        s.x = x;
        s.y = y;
        s.sx = sz;
        s.sy = sz;
        s.ink = 1.0;
        s.tone = 0.6;
        s.amp_x = ax;
        s.amp_y = ay;
        s.pulse = 1.0;
        out.push(s);

        let moons = 2 + (rng.next_f32() * 2.0).floor() as usize;
        for _ in 0..moons {
            let msz = sz * rng.range(0.12, 0.3);
            let orbit = sz * rng.range(0.55, 0.85);
            let orbit_speed = (if rng.next_f32() < 0.5 { -1.0 } else { 1.0 }) * rng.range(0.08, 0.22);
            let mut ms = AnimatedShape::jittered(rng, 0.0);
            ms.sx = msz;
            ms.sy = msz;
            ms.ink = 1.0;
            ms.parent = parent_idx;
            ms.orbit = orbit;
            ms.orbit_speed = orbit_speed;
            ms.pulse = 0.4;
            out.push(ms);
        }
    }

    // 3. Border ink droplets
    if !interlude {
        for _ in 0..count(rng, 4.0) {
            let sz = rng.range(0.18, 0.45);
            let side = (rng.next_f32() * 4.0).floor() as u32;
            let r = rng.range(-1.0, 1.0);
            let a = rng.range(0.35, 0.9);
            let amp_x = rng.range(0.1, 0.45);
            let amp_y = rng.range(0.1, 0.45);
            let mut s = AnimatedShape::jittered(rng, 0.0);
            s.x = if side < 2 {
                r * m.half_w
            } else {
                (if side == 2 { -1.0 } else { 1.0 }) * (m.half_w + a)
            };
            s.y = if side < 2 {
                (if side == 0 { -1.0 } else { 1.0 }) * (m.half_h + a)
            } else {
                r * m.half_h
            };
            s.sx = sz;
            s.sy = sz;
            s.ink = 1.0;
            s.amp_x = amp_x;
            s.amp_y = amp_y;
            s.pulse = 0.8;
            out.push(s);
        }
    }

    // 4. Accent clouds
    for _ in 0..count(rng, 1.6) {
        let sz = rng.range(0.9, 1.5) * (m.half_w.min(m.half_h) * 0.9).clamp(0.45, 1.6);
        let x = rng.range(-0.9, 0.9) * m.half_w;
        let y = rng.range(-0.9, 0.9) * m.half_h;
        let amp_x = rng.range(0.3, 0.9) * m.half_w.min(1.5);
        let amp_y = rng.range(0.2, 0.6) * m.half_h.min(1.5);
        let mut s = AnimatedShape::jittered(rng, 0.0);
        s.x = x;
        s.y = y;
        s.sx = sz;
        s.sy = sz;
        s.accent = 1.0;
        s.tone = 0.4;
        s.amp_x = amp_x;
        s.amp_y = amp_y;
        s.pulse = 1.0;
        out.push(s);
    }

    // 5. Large thin rings
    for _ in 0..count(rng, 0.8) {
        let sz = rng.range(0.5, 1.5) * m.reach;
        let is_accent = rng.next_f32() < 0.35;
        let (x, y) = radial(rng, 0.0, m.reach * 2.0);
        let amp_x = rng.range(0.0, 0.4);
        let amp_y = rng.range(0.0, 0.4);
        let mut s = AnimatedShape::jittered(rng, 1.0);
        s.x = x;
        s.y = y;
        s.sx = sz;
        s.sy = sz;
        s.ink = if is_accent { 0.0 } else { 1.0 };
        s.accent = if is_accent { 1.0 } else { 0.0 };
        s.amp_x = amp_x;
        s.amp_y = amp_y;
        out.push(s);
    }

    out.truncate(MAX_AMBIENT_BLOBS);
    out
}

/// Upstream `jt` diagram vector pen.
pub struct DiagramPen {
    cx: f32,
    cy: f32,
    scale: f32,
    rot: f32,
    delay: f32,
    mix_ink: f32,
    mix_tone: f32,
    mix_accent: f32,
    heavy: f32,
    cos_r: f32,
    sin_r: f32,
    stroke: usize,
    shapes: Vec<AnimatedShape>,
    notes: Vec<DiagramNote>,
}

impl DiagramPen {
    fn new(cx: f32, cy: f32, scale: f32, rot: f32, delay: f32, watermark: bool) -> Self {
        let (ink, tone, accent, heavy) = if watermark {
            (0.0, 0.75, 0.0, 2.6)
        } else {
            (1.0, 0.0, 0.0, 1.0)
        };
        Self {
            cx,
            cy,
            scale,
            rot,
            delay,
            mix_ink: ink,
            mix_tone: tone,
            mix_accent: accent,
            heavy,
            cos_r: rot.cos(),
            sin_r: rot.sin(),
            stroke: 0,
            shapes: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[inline]
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.cx + (x * self.cos_r - y * self.sin_r) * self.scale,
            self.cy + (x * self.sin_r + y * self.cos_r) * self.scale,
        )
    }

    #[inline]
    fn next_born(&mut self) -> f32 {
        let b = self.delay + (self.stroke / 3) as f32 * 0.2;
        self.stroke += 1;
        b
    }

    fn line_opt(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, dashes: f32, weight: f32) {
        let (ox, oy) = self.at(x0, y0);
        let (cx, cy) = self.at(x1, y1);
        let born = self.next_born();
        let mut s = AnimatedShape::base(2.0);
        s.x = (ox + cx) * 0.5;
        s.y = (oy + cy) * 0.5;
        s.sx = (cx - ox).hypot(cy - oy) * 0.5;
        s.sy = STROKE_HALF * weight * self.heavy;
        s.rot = (cy - oy).atan2(cx - ox);
        s.param = dashes;
        s.born = born;
        s.ink = self.mix_ink;
        s.tone = self.mix_tone;
        s.accent = self.mix_accent;
        self.shapes.push(s);
    }

    #[inline]
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.line_opt(x0, y0, x1, y1, 0.0, 1.0);
    }

    fn wave(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, half_waves: f32, amp: f32) {
        let (ox, oy) = self.at(x0, y0);
        let (cx, cy) = self.at(x1, y1);
        let born = self.next_born();
        let mut s = AnimatedShape::base(4.0);
        s.x = (ox + cx) * 0.5;
        s.y = (oy + cy) * 0.5;
        s.sx = (cx - ox).hypot(cy - oy) * 0.5;
        s.sy = (amp * self.scale) / WAVE_AMP_SCALE + STROKE_HALF * 3.0;
        s.rot = (cy - oy).atan2(cx - ox);
        s.param = half_waves;
        s.born = born;
        s.ink = self.mix_ink;
        s.tone = self.mix_tone + if self.heavy > 1.0 { 0.2 } else { 0.0 };
        s.accent = self.mix_accent;
        self.shapes.push(s);
    }

    fn arc_opt(&mut self, x: f32, y: f32, r: f32, center_ang: f32, half_span: f32, weight: f32) {
        let (ox, oy) = self.at(x, y);
        let sc = (r * self.scale) / ARC_RADIUS_SCALE;
        let born = self.next_born();
        let mut s = AnimatedShape::base(3.0);
        s.x = ox;
        s.y = oy;
        s.sx = sc;
        s.sy = weight * self.heavy;
        s.rot = center_ang + self.rot;
        s.param = (half_span / PI).min(1.0);
        s.born = born;
        s.ink = self.mix_ink;
        s.tone = self.mix_tone;
        s.accent = self.mix_accent;
        self.shapes.push(s);
    }

    #[inline]
    fn circle(&mut self, x: f32, y: f32, r: f32) {
        self.arc_opt(x, y, r, 0.0, PI, 1.0);
    }

    fn dot(&mut self, x: f32, y: f32, r: f32) {
        let (ox, oy) = self.at(x, y);
        let sc = (r * self.scale) / DOT_RADIUS_SCALE;
        let born = self.next_born();
        let mut s = AnimatedShape::base(0.0);
        s.x = ox;
        s.y = oy;
        s.sx = sc;
        s.sy = sc;
        s.born = born;
        s.ink = self.mix_ink;
        s.tone = self.mix_tone;
        s.accent = self.mix_accent;
        self.shapes.push(s);
    }

    fn orbiter(&mut self, x: f32, y: f32, orbit_r: f32, dot_r: f32, speed: f32, phase: f32) {
        let (ox, oy) = self.at(x, y);
        let sc = (dot_r * self.scale) / DOT_RADIUS_SCALE;
        let born = self.next_born();
        let mut s = AnimatedShape::base(0.0);
        s.x = ox;
        s.y = oy;
        s.sx = sc;
        s.sy = sc;
        s.orbit = orbit_r * self.scale;
        s.orbit_speed = speed;
        s.p1 = phase;
        s.steady = true;
        s.born = born;
        s.ink = self.mix_ink;
        s.tone = self.mix_tone;
        s.accent = self.mix_accent;
        self.shapes.push(s);
    }

    fn arrow_opt(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, head_t: f32) {
        self.line(x0, y0, x1, y1);
        let ang = (y1 - y0).atan2(x1 - x0);
        let hx = x0 + (x1 - x0) * head_t;
        let hy = y0 + (y1 - y0) * head_t;
        for d in [0.45_f32, -0.45_f32] {
            self.line(hx, hy, hx - (ang + d).cos() * 0.11, hy - (ang + d).sin() * 0.11);
        }
    }

    #[inline]
    fn arrow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.arrow_opt(x0, y0, x1, y1, 0.55);
    }

    fn note(&mut self, text: &str, x: f32, y: f32, size: f32, align: f32, rot: f32) {
        let (ox, oy) = self.at(x, y);
        let born = self.next_born();
        self.notes.push(DiagramNote {
            text: text.to_string(),
            x: ox,
            y: oy,
            size: size * self.scale,
            rot: rot + self.rot,
            align,
            born,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagramKind {
    Orbit,
    Starmap,
    Lattice,
    Cell,
    Molecule,
    Detector,
    Feynman,
    Paths,
    Draft,
    Shower,
    Decay,
    Bubble,
    Spectrum,
    Penguin,
    BoxDiag,
    Collider,
    Potential,
    Running,
    Cherenkov,
}

pub const ALL_DIAGRAMS: [DiagramKind; 19] = [
    DiagramKind::Orbit,
    DiagramKind::Starmap,
    DiagramKind::Lattice,
    DiagramKind::Cell,
    DiagramKind::Molecule,
    DiagramKind::Detector,
    DiagramKind::Feynman,
    DiagramKind::Paths,
    DiagramKind::Draft,
    DiagramKind::Shower,
    DiagramKind::Decay,
    DiagramKind::Bubble,
    DiagramKind::Spectrum,
    DiagramKind::Penguin,
    DiagramKind::BoxDiag,
    DiagramKind::Collider,
    DiagramKind::Potential,
    DiagramKind::Running,
    DiagramKind::Cherenkov,
];

fn spiral_tracks(p: &mut DiagramPen, cx: f32, cy: f32, r0: f32, dr: f32, shift: f32, dir: f32) {
    for s in 0..5 {
        let rad = r0 - s as f32 * dr;
        if rad <= 0.03 {
            break;
        }
        let x = cx + shift * (r0 - if s % 2 == 0 { 0.0 } else { dr });
        p.arc_opt(
            x,
            cy,
            rad,
            (if s % 2 == 0 { 1.0 } else { -1.0 }) * dir * FRAC_PI_2,
            FRAC_PI_2,
            1.0,
        );
    }
}

pub fn draw_diagram(kind: DiagramKind, p: &mut DiagramPen, rng: &mut SeedRng) {
    match kind {
        DiagramKind::Orbit => {
            let n = 3 + (rng.next_f32() * 2.0).floor() as usize;
            p.dot(0.0, 0.0, 0.085);
            for r in 0..n {
                let rad = 0.3 + (r as f32 * 0.7) / (n - 1) as f32;
                p.circle(0.0, 0.0, rad);
                let dr = rng.range(0.03, 0.055);
                let dir = if rng.next_f32() < 0.85 { 1.0 } else { -1.0 };
                let ph = rng.next_f32() * TAU_F32;
                p.orbiter(0.0, 0.0, rad, dr, dir * 0.1 / rad.powf(1.5), ph);
            }
            let r = rng.range(0.2, 1.2);
            p.line_opt(0.0, 0.0, r.cos(), r.sin(), 9.0, 1.0);
            p.arc_opt(0.0, 0.0, 0.16, r * 0.5, r * 0.5, 1.0);
            let label = *rng.pick(&["T² ∝ a³", "a = 1.52 AU", "e = 0.0167", "v² = GM/r"]);
            p.note(label, r.cos() * 1.08, r.sin() * 1.08, 0.15, 0.0, 0.0);
            let ax = rng.range(-0.4, 0.4);
            let ay = rng.range(0.9, 1.3);
            p.arc_opt(ax, ay, 1.5, -FRAC_PI_2, 0.55, 1.0);
        }
        DiagramKind::Starmap => {
            let mut stars: Vec<(f32, f32)> = Vec::new();
            for _ in 0..60 {
                if stars.len() >= 7 {
                    break;
                }
                let a = rng.next_f32() * TAU_F32;
                let r = rng.next_f32().sqrt() * 0.85;
                let sx = a.cos() * r;
                let sy = a.sin() * r;
                if stars.iter().all(|(ex, ey)| (ex - sx).hypot(ey - sy) > 0.32) {
                    stars.push((sx, sy));
                }
            }
            stars.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (idx, &(sx, sy)) in stars.iter().enumerate() {
                let d = rng.range(0.03, 0.07);
                p.dot(sx, sy, d);
                if idx > 0 {
                    p.line(stars[idx - 1].0, stars[idx - 1].1, sx, sy);
                }
            }
            if !stars.is_empty() {
                let a = *stars.get(1).unwrap_or(&stars[0]);
                let o = *stars.last().unwrap_or(&stars[0]);
                p.circle(a.0, a.1, 0.14);
                let g = *rng.pick(&["α", "β", "γ", "δ"]);
                p.note(g, a.0 + 0.18, a.1 + 0.14, 0.17, 0.0, 0.0);
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    p.line(o.0 + dx * 0.1, o.1 + dy * 0.1, o.0 + dx * 0.24, o.1 + dy * 0.24);
                }
            }
            let s = rng.range(0.9, 2.2);
            p.arc_opt(0.0, 0.0, 1.08, s, 0.5, 1.0);
            for t in -2..=2 {
                let ang = s + t as f32 * 0.22;
                p.line(ang.cos() * 1.08, ang.sin() * 1.08, ang.cos() * 1.16, ang.sin() * 1.16);
            }
            let lbl = *rng.pick(&["δ −05° 23′", "RA 05h 35m", "z = 0.0073", "d = 4.2 ly"]);
            p.note(lbl, -0.95, -1.05, 0.14, 0.0, 0.0);
        }
        DiagramKind::Lattice => {
            let ang = *rng.pick(&[FRAC_PI_3, FRAC_PI_2, 1.3]);
            let r = 0.46_f32;
            let ix = ang.cos() * r;
            let ay = ang.sin() * r;
            let pos = |x: usize, y: usize| -> (f32, f32) {
                (
                    (x as f32 - 1.5) * r + (y as f32 - 1.0) * ix,
                    (y as f32 - 1.0) * ay,
                )
            };
            for t in 0..3 {
                for n in 0..4 {
                    let (px, py) = pos(n, t);
                    if n < 3 {
                        let (nx, ny) = pos(n + 1, t);
                        p.line(px, py, nx, ny);
                    }
                    if t < 2 {
                        let (nx, ny) = pos(n, t + 1);
                        p.line(px, py, nx, ny);
                    }
                    p.dot(px, py, 0.045);
                }
            }
            let (sx, cy) = pos(1, 0);
            let (nx, ny) = pos(2, 0);
            p.line_opt(sx, cy, nx, ny, 0.0, 2.2);
            let (ux, uy) = pos(1, 1);
            p.line_opt(sx, cy, ux, uy, 0.0, 2.2);
            p.note("a", sx + r * 0.5, cy - 0.14, 0.16, 0.5, 0.0);
            p.note("b", sx + ix * 0.5 - 0.14, cy + ay * 0.5, 0.16, 0.5, 0.0);
            for t in 0..3 {
                let (cx, sy) = pos(t, 1);
                p.circle(cx + (r + ix) * 0.5, sy + ay * 0.5, 0.05);
            }
            let lbl = *rng.pick(&["nλ = 2d sinθ", "a = 5.43 Å", "(1 1 1)", "G · R = 2πn"]);
            p.note(lbl, -0.9, -0.82, 0.15, 0.0, 0.0);
        }
        DiagramKind::Cell => {
            let n = [[-0.72_f32, -0.66], [0.32, -0.66], [0.32, 0.38], [-0.72, 0.38]];
            let r: [[f32; 2]; 4] = n.map(|[x, y]| [x + 0.44, y + 0.32]);
            for t in 0..4 {
                let nxt = (t + 1) % 4;
                p.line(n[t][0], n[t][1], n[nxt][0], n[nxt][1]);
                p.line_opt(
                    r[t][0],
                    r[t][1],
                    r[nxt][0],
                    r[nxt][1],
                    if t == 0 || t == 3 { 7.0 } else { 0.0 },
                    1.0,
                );
                p.line_opt(
                    n[t][0],
                    n[t][1],
                    r[t][0],
                    r[t][1],
                    if t == 0 { 5.0 } else { 0.0 },
                    1.0,
                );
                p.dot(n[t][0], n[t][1], 0.055);
                p.dot(r[t][0], r[t][1], 0.045);
            }
            let is_fcc = rng.next_f32() < 0.5;
            if is_fcc {
                for f in [n, r] {
                    p.circle((f[0][0] + f[2][0]) * 0.5, (f[0][1] + f[2][1]) * 0.5, 0.06);
                }
                for t in 0..4 {
                    let nxt = (t + 1) % 4;
                    p.circle((n[t][0] + r[nxt][0]) * 0.5, (n[t][1] + r[nxt][1]) * 0.5, 0.05);
                }
            } else {
                p.dot(0.02, 0.02, 0.075);
                p.line_opt(n[0][0], n[0][1], r[2][0], r[2][1], 9.0, 1.0);
            }
            p.note(if is_fcc { "fcc" } else { "bcc" }, -0.72, 0.9, 0.18, 0.0, 0.0);
            let lbl = *rng.pick(&["a = 3.61 Å", "a = 2.87 Å", "[1 0 0]", "Z = 4"]);
            p.note(lbl, -0.72, -0.88, 0.14, 0.0, 0.0);
        }
        DiagramKind::Molecule => {
            if rng.next_f32() < 0.55 {
                let hex = |idx: usize, rad: f32| -> (f32, f32) {
                    let a = FRAC_PI_6 + (idx as f32 * FRAC_PI_3);
                    (a.cos() * rad, a.sin() * rad)
                };
                for t in 0..6 {
                    let (ax, ay) = hex(t, 0.5);
                    let (bx, by) = hex(t + 1, 0.5);
                    p.line(ax, ay, bx, by);
                    if t % 2 == 0 {
                        let (rx, ry) = hex(t, 0.39);
                        let (sx, sy) = hex(t + 1, 0.39);
                        p.line(
                            rx + (sx - rx) * 0.12,
                            ry + (sy - ry) * 0.12,
                            sx + (rx - sx) * 0.12,
                            sy + (ry - sy) * 0.12,
                        );
                    }
                }
                let groups = rng.shuffle(&["OH", "NH₂", "CH₃", "Cl", "COOH"]);
                let slots = rng.shuffle(&[0usize, 1, 2, 3, 4, 5]);
                let pick_n = 1 + (rng.next_f32() * 2.0).floor() as usize;
                for (i, &slot) in slots.iter().take(pick_n).enumerate() {
                    let (ax, ay) = hex(slot, 0.5);
                    let (sx, sy) = hex(slot, 0.86);
                    p.line(ax, ay, sx, sy);
                    let (nx, ny) = hex(slot, 1.02);
                    p.note(groups[i], nx, ny, 0.16, 0.5, 0.0);
                }
                let lbl = *rng.pick(&["C₆H₆", "sp²", "π", "1.39 Å"]);
                p.note(lbl, 0.0, -1.05, 0.15, 0.5, 0.0);
                return;
            }
            let &(n, deg, formula) = rng.pick(&[
                (2usize, 104.5_f32, "H₂O"),
                (3, 120.0, "BF₃"),
                (4, 109.5, "CH₄"),
                (2, 180.0, "CO₂"),
            ]);
            let a = if n == 2 {
                deg.to_radians()
            } else {
                TAU_F32 / n as f32
            };
            let o = FRAC_PI_2 - if n == 2 { a * 0.5 } else { 0.0 };
            p.dot(0.0, 0.0, 0.13);
            for t in 0..n {
                let ang = o + t as f32 * a;
                p.line_opt(
                    ang.cos() * 0.14,
                    ang.sin() * 0.14,
                    ang.cos() * 0.62,
                    ang.sin() * 0.62,
                    0.0,
                    1.6,
                );
                p.dot(ang.cos() * 0.7, ang.sin() * 0.7, 0.08);
            }
            if deg < 180.0 {
                p.arc_opt(0.0, 0.0, 0.3, o + a * 0.5, a * 0.5, 1.0);
                let txt = format!("{}°", deg);
                p.note(
                    &txt,
                    (o + a * 0.5).cos() * 0.42,
                    (o + a * 0.5).sin() * 0.42,
                    0.13,
                    0.5,
                    0.0,
                );
            }
            p.note(formula, 0.0, -0.95, 0.18, 0.5, 0.0);
        }
        DiagramKind::Detector => {
            p.circle(0.0, 0.0, 0.32);
            p.circle(0.0, 0.0, 0.62);
            p.arc_opt(0.0, 0.0, 1.0, 0.0, PI, 1.6);
            p.dot(0.0, 0.0, 0.035);
            let tracks = 5 + (rng.next_f32() * 4.0).floor() as usize;
            for _ in 0..tracks {
                let r = rng.range(0.55, 2.4);
                let dir = rng.next_f32() * TAU_F32;
                let sgn = if rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                let lim = if rng.next_f32() < 0.3 { 0.62 } else { 1.0 };
                let center_ang = dir + sgn * FRAC_PI_2;
                let span = (lim / (2.0 * r)).min(1.0).asin();
                p.arc_opt(
                    center_ang.cos() * r,
                    center_ang.sin() * r,
                    r,
                    center_ang + PI + sgn * span,
                    span,
                    1.0,
                );
            }
            let jets = [rng.next_f32() * TAU_F32, rng.next_f32() * TAU_F32];
            let clusters = 7 + (rng.next_f32() * 4.0).floor() as usize;
            for _ in 0..clusters {
                let base = *rng.pick(&jets);
                let a = base + rng.range(-0.35, 0.35);
                let len = rng.range(0.05, 0.3);
                p.line_opt(
                    a.cos() * 1.04,
                    a.sin() * 1.04,
                    a.cos() * (1.04 + len),
                    a.sin() * (1.04 + len),
                    0.0,
                    2.4,
                );
            }
            let lbl = *rng.pick(&["√s = 13 TeV", "pT > 20 GeV", "|η| < 2.5", "B = 3.8 T"]);
            p.note(lbl, -1.0, -1.3, 0.14, 0.0, 0.0);
        }
        DiagramKind::Feynman => {
            let mode = (rng.next_f32() * 3.0).floor() as u32;
            if mode == 0 {
                let &[a, b, c, d, e] = rng.pick(&[
                    ["e⁻", "e⁺", "γ", "μ⁻", "μ⁺"],
                    ["u", "d", "W", "e", "ν"],
                    ["q", "q", "g", "t", "t"],
                ]);
                p.arrow(-1.0, 0.6, -0.35, 0.0);
                p.arrow(-0.35, 0.0, -1.0, -0.6);
                p.wave(-0.35, 0.0, 0.35, 0.0, 7.0, 0.07);
                p.arrow(0.35, 0.0, 1.0, 0.6);
                p.arrow(1.0, -0.6, 0.35, 0.0);
                p.dot(-0.35, 0.0, 0.04);
                p.dot(0.35, 0.0, 0.04);
                p.note(a, -1.02, 0.78, 0.17, 0.5, 0.0);
                p.note(b, -1.02, -0.78, 0.17, 0.5, 0.0);
                p.note(c, 0.0, 0.22, 0.17, 0.5, 0.0);
                p.note(d, 1.02, 0.78, 0.17, 0.5, 0.0);
                p.note(e, 1.02, -0.78, 0.17, 0.5, 0.0);
            } else if mode == 1 {
                for y in [0.45_f32, -0.45] {
                    p.arrow(-1.0, y, 0.0, y);
                    p.arrow(0.0, y, 1.0, y);
                    p.dot(0.0, y, 0.04);
                }
                p.wave(0.0, 0.45, 0.0, -0.45, 9.0, 0.07);
                p.note("e⁻", -1.02, 0.64, 0.17, 0.5, 0.0);
                p.note("p", -1.02, -0.66, 0.17, 0.5, 0.0);
                p.note("γ", 0.2, 0.0, 0.17, 0.5, 0.0);
                p.note("−ie γμ", 0.2, 0.68, 0.13, 0.0, 0.0);
            } else {
                p.wave(-1.0, 0.0, -0.4, 0.0, 7.0, 0.07);
                p.circle(0.0, 0.0, 0.4);
                p.wave(0.4, 0.0, 1.0, 0.0, 7.0, 0.07);
                p.dot(-0.4, 0.0, 0.04);
                p.dot(0.4, 0.0, 0.04);
                p.line(0.0, 0.4, -0.1, 0.46);
                p.line(0.0, 0.4, -0.1, 0.34);
                p.line(0.0, -0.4, 0.1, -0.34);
                p.line(0.0, -0.4, 0.1, -0.46);
                p.note("γ", -0.72, 0.2, 0.17, 0.5, 0.0);
                p.note("k", 0.0, 0.6, 0.15, 0.5, 0.0);
                p.note("O(α²)", 0.5, -0.66, 0.14, 0.0, 0.0);
            }
            p.line_opt(-0.9, -1.0, 0.9, -1.0, 0.0, 0.8);
            p.line_opt(0.9, -1.0, 0.8, -0.95, 0.0, 0.8);
            p.line_opt(0.9, -1.0, 0.8, -1.05, 0.0, 0.8);
            p.note("t", 1.0, -1.0, 0.14, 0.0, 0.0);
        }
        DiagramKind::Paths => {
            p.dot(-0.9, 0.0, 0.06);
            p.dot(0.9, 0.0, 0.06);
            p.line_opt(-0.9, 0.0, 0.9, 0.0, 0.0, 1.5);
            for n in 1..=6 {
                let amp = rng.range(0.12, 0.6) / (n as f32).sqrt();
                p.wave(-0.9, 0.0, 0.9, 0.0, n as f32, amp);
            }
            p.note("A", -1.08, 0.0, 0.17, 0.5, 0.0);
            p.note("B", 1.08, 0.0, 0.17, 0.5, 0.0);
            let lbl = *rng.pick(&[
                "Z = ∫Dφ exp(iS/ħ)",
                "δS = 0",
                "S = ∫ L dt",
                "⟨B|A⟩ = Σ exp(iS/ħ)",
            ]);
            p.note(lbl, -0.9, -0.85, 0.15, 0.0, 0.0);
        }
        DiagramKind::Draft => {
            const EQ: [&str; 15] = [
                "E² = p²c² + m²c⁴",
                "S = ∫ L d⁴x",
                "∇·E = ρ/ε₀",
                "Δx Δp ≥ ħ/2",
                "r = 2GM/c²",
                "1/(p² − m² + iε)",
                "∫ d⁴k/(2π)⁴",
                "α ≈ 1/137",
                "Σ 1/n² = π²/6",
                "H ψ = E ψ",
                "∂μ Fμν = Jν",
                "T = 2.725 K",
                "F = G m₁m₂/r²",
                "dS ≥ 0",
                "β = −11 + 2n/3",
            ];
            let picked = rng.shuffle(&EQ);
            let strike_idx = (rng.next_f32() * 2.0).floor() as usize;
            for (n, eq) in picked.iter().take(4).enumerate() {
                let y = 0.85 - n as f32 * 0.3;
                let w = eq.chars().count() as f32 * 0.085;
                p.note(eq, -1.0, y, 0.16, 0.0, 0.0);
                if n == strike_idx {
                    p.line(-1.04, y - 0.03, -1.0 + w + 0.04, y + 0.04);
                }
                if n == 2 {
                    p.line(-1.0, y - 0.12, -1.0 + w, y - 0.12);
                }
                if n == 3 {
                    let (lx0, lx1, ly0, ly1) = (-1.08, -1.0 + w + 0.08, y - 0.14, y + 0.14);
                    p.line(lx0, ly0, lx1, ly0);
                    p.line(lx1, ly0, lx1, ly1);
                    p.line(lx1, ly1, lx0, ly1);
                    p.line(lx0, ly1, lx0, ly0);
                }
            }
            let (px, py) = (-0.2_f32, -1.1_f32);
            p.line(px, py, px + 1.2, py);
            p.line(px, py, px, py + 0.62);
            let peak = rng.range(0.45, 0.8);
            for n in 0..11 {
                let x = 0.08 + n as f32 * 0.1;
                let s = (x - peak) / 0.11;
                let jitter = rng.range(-0.025, 0.025);
                p.dot(px + x, py + 0.06 + 0.5 / (1.0 + s * s) + jitter, 0.022);
            }
            p.line_opt(px + peak, py, px + peak, py + 0.6, 7.0, 1.0);
            let lbl = *rng.pick(&["m = 125 GeV", "Γ", "m₀", "σ(E)"]);
            p.note(lbl, px + peak + 0.06, py + 0.64, 0.13, 0.0, 0.0);
            let tag = *rng.pick(&["∴", "= 0 ?", "→ ∞", "+ h.c.", "QED"]);
            p.note(tag, 0.55, 0.55, 0.2, 0.0, 0.0);
        }
        DiagramKind::Shower => {
            p.arrow(-1.05, 0.0, -0.6, 0.0);
            p.note("e⁻", -1.05, 0.16, 0.16, 0.0, 0.0);
            let mut nodes = vec![(-0.6_f32, 0.0_f32, false)];
            for r in 0..4_i32 {
                let spread = 0.42 / 2.0_f32.powi(r);
                if r > 0 {
                    p.line_opt(nodes[0].0, -0.95, nodes[0].0, 0.95, 11.0, 1.0);
                }
                let mut next = Vec::new();
                for &(nx, ny, photon) in &nodes {
                    p.dot(nx, ny, 0.022);
                    for sgn in [1.0_f32, -1.0] {
                        let ox = nx + 0.38;
                        let oy = ny + sgn * spread * rng.range(0.8, 1.15);
                        let is_photon = !photon && sgn > 0.0;
                        if is_photon {
                            p.wave(nx, ny, ox, oy, 5.0, 0.028);
                        } else {
                            p.line(nx, ny, ox, oy);
                        }
                        next.push((ox, oy, is_photon));
                    }
                }
                nodes = next;
            }
            p.note("X₀", -0.22, -1.08, 0.15, 0.5, 0.0);
            let lbl = *rng.pick(&["N ≈ 2ⁿ", "E/2ⁿ < Ec", "tmax ∝ ln E"]);
            p.note(lbl, 0.2, 1.1, 0.14, 0.0, 0.0);
        }
        DiagramKind::Decay => {
            let &[a, b, c, d, e, f, g] = rng.pick(&[
                ["H", "Z", "μ⁺", "μ⁻", "e⁺", "e⁻", "m = 125 GeV"],
                ["H", "W", "ℓ", "ν", "q", "q", "BR ≈ 21%"],
                ["t t", "W", "b", "ℓν", "b", "jj", "m = 173 GeV"],
            ]);
            p.dot(-0.95, 0.0, 0.07);
            p.line_opt(-0.95, 0.0, -0.4, 0.0, 5.0, 1.0);
            p.dot(-0.4, 0.0, 0.035);
            p.note(a, -0.95, 0.2, 0.18, 0.5, 0.0);
            let pairs = [[c, d], [e, f]];
            for (n, &t) in [1.0_f32, -1.0].iter().enumerate() {
                let y = t * 0.52;
                p.wave(-0.4, 0.0, 0.2, y, 7.0, 0.045);
                p.dot(0.2, y, 0.035);
                p.note(b, -0.16, y * 0.5 + t * 0.2, 0.16, 0.5, 0.0);
                for (r_idx, &dt) in [1.0_f32, -1.0].iter().enumerate() {
                    let ay = y + dt * 0.3;
                    p.arrow(0.2, y, 0.9, ay);
                    p.note(pairs[n][r_idx], 1.04, ay, 0.16, 0.5, 0.0);
                }
            }
            p.note(g, -1.0, -1.0, 0.14, 0.0, 0.0);
        }
        DiagramKind::Bubble => {
            let nx = rng.range(-0.15, 0.15);
            let ry = rng.range(-0.25, 0.05);
            p.line_opt(-1.1, ry - 0.25, nx, ry, 9.0, 1.0);
            p.dot(nx, ry, 0.03);
            let r1 = rng.range(0.3, 0.42);
            let r2 = rng.range(0.36, 0.5);
            spiral_tracks(p, nx, ry, r1, 0.07, -1.0, 1.0);
            spiral_tracks(p, nx, ry, r2, 0.085, 1.0, -1.0);
            let n_rays = 2 + (rng.next_f32() * 2.0).floor() as usize;
            for _ in 0..n_rays {
                let ang = rng.range(-0.5, 0.5);
                p.line(nx, ry, nx + ang.cos() * 1.1, ry + ang.sin() * 1.1);
            }
            for t in 0..7 {
                p.dot(
                    -0.95 + t as f32 * (0.2 - t as f32 * 0.012),
                    0.75 + t as f32 * 0.03,
                    0.02,
                );
            }
            for (fx, fy) in [(-0.85, -0.85), (0.85, 0.8)] {
                p.line(fx - 0.1, fy, fx + 0.1, fy);
                p.line(fx, fy - 0.1, fx, fy + 0.1);
            }
            p.note("γ → e⁺e⁻", nx - 0.5, ry - 0.62, 0.15, 0.0, 0.0);
            let lbl = *rng.pick(&["B = 2 T", "p = 0.3 B r", "Λ → p π⁻"]);
            p.note(lbl, 0.3, -1.0, 0.14, 0.0, 0.0);
        }
        DiagramKind::Spectrum => {
            let (ox, oy) = (-0.9_f32, -0.8_f32);
            p.line(ox, oy, 1.0, oy);
            p.line(ox, oy, ox, 0.85);
            let peak_bin = 6 + (rng.next_f32() * 4.0).floor() as i32;
            let bw = 1.8 / 14.0;
            for o in 0..14 {
                let s = (o as f32 - peak_bin as f32) / 0.9;
                let c = 1.35 * (-(o as f32) * 0.2).exp() + 0.3 * (-s * s).exp() + 0.05;
                let lx = ox + 0.05 + o as f32 * bw;
                p.line(lx, oy + c, lx + bw, oy + c);
                let u = oy + c + rng.range(-0.06, 0.06);
                p.dot(lx + bw * 0.5, u, 0.022);
                p.line(lx + bw * 0.5, u - 0.07, lx + bw * 0.5, u + 0.07);
            }
            let px = ox + 0.05 + (peak_bin as f32 + 0.5) * bw;
            p.line_opt(px, oy, px, oy + 0.95, 7.0, 1.0);
            let mass = *rng.pick(&["125", "91.2", "3.1"]);
            p.note(mass, px, oy - 0.14, 0.14, 0.5, 0.0);
            let axis = *rng.pick(&["m(γγ)  GeV", "m(μμ)  GeV", "m(4ℓ)  GeV"]);
            p.note(axis, 1.0, oy - 0.14, 0.14, 1.0, 0.0);
            p.note("Events", ox - 0.14, 0.85, 0.14, 1.0, FRAC_PI_2);
            let sig = *rng.pick(&["5σ", "S/√B", "χ²/ndf = 1.1"]);
            p.note(sig, px + 0.12, oy + 1.02, 0.16, 0.0, 0.0);
        }
        DiagramKind::Penguin => {
            p.arrow(-1.05, 0.15, -0.45, 0.15);
            p.arrow_opt(-0.45, 0.15, 0.45, 0.15, 0.3);
            p.arrow(0.45, 0.15, 1.05, 0.15);
            p.arc_opt(0.0, 0.15, 0.45, FRAC_PI_2, FRAC_PI_2, 1.0);
            p.dot(-0.45, 0.15, 0.035);
            p.dot(0.45, 0.15, 0.035);
            p.dot(0.0, 0.15, 0.035);
            p.wave(0.0, 0.15, 0.0, -0.5, 9.0, 0.05);
            p.dot(0.0, -0.5, 0.035);
            p.arrow(0.0, -0.5, 0.75, -0.3);
            p.arrow(0.75, -0.8, 0.0, -0.5);
            p.note("b", -1.05, 0.33, 0.17, 0.5, 0.0);
            p.note("s", 1.05, 0.33, 0.17, 0.5, 0.0);
            p.note("W", 0.0, 0.76, 0.17, 0.5, 0.0);
            let q = *rng.pick(&["t", "u, c, t"]);
            p.note(q, -0.22, 0.02, 0.14, 0.5, 0.0);
            p.note("g", 0.18, -0.2, 0.16, 0.5, 0.0);
            p.note("q", 0.88, -0.28, 0.15, 0.5, 0.0);
            p.note("q", 0.88, -0.84, 0.15, 0.5, 0.0);
            let tag = *rng.pick(&["b → s g", "Vtb V*ts", "O(GF αs)"]);
            p.note(tag, -1.0, -0.95, 0.14, 0.0, 0.0);
        }
        DiagramKind::BoxDiag => {
            let &[m, r, i] = rng.pick(&[
                ["K⁰", "s", "d"],
                ["B⁰", "b", "d"],
                ["D⁰", "c", "u"],
            ]);
            p.arrow(-1.05, 0.38, -0.42, 0.38);
            p.arrow(-0.42, 0.38, 0.42, 0.38);
            p.arrow(0.42, 0.38, 1.05, 0.38);
            p.arrow(1.05, -0.38, 0.42, -0.38);
            p.arrow(0.42, -0.38, -0.42, -0.38);
            p.arrow(-0.42, -0.38, -1.05, -0.38);
            p.wave(-0.42, 0.38, -0.42, -0.38, 7.0, 0.05);
            p.wave(0.42, 0.38, 0.42, -0.38, 7.0, 0.05);
            for x in [-0.42_f32, 0.42] {
                p.dot(x, 0.38, 0.035);
                p.dot(x, -0.38, 0.035);
            }
            p.note(r, -0.75, 0.56, 0.16, 0.5, 0.0);
            p.note(i, -0.75, -0.58, 0.16, 0.5, 0.0);
            p.note(i, 0.75, 0.56, 0.16, 0.5, 0.0);
            p.note(r, 0.75, -0.58, 0.16, 0.5, 0.0);
            p.note("u, c, t", 0.0, 0.56, 0.13, 0.5, 0.0);
            p.note("W", -0.62, 0.0, 0.16, 0.5, 0.0);
            p.note("W", 0.62, 0.0, 0.16, 0.5, 0.0);
            p.note(m, -1.25, 0.0, 0.18, 0.5, 0.0);
            let lbl = *rng.pick(&["Δm", "ΔF = 2", "ε ≈ 2.2×10⁻³"]);
            p.note(lbl, -0.3, -1.0, 0.15, 0.0, 0.0);
        }
        DiagramKind::Collider => {
            p.arc_opt(0.15, 0.1, 0.85, 0.0, PI, 1.4);
            p.circle(0.15, 0.1, 0.79);
            p.circle(-0.52, -0.68, 0.27);
            p.circle(-0.92, -0.9, 0.1);
            p.line_opt(-1.3, -1.02, -1.0, -0.96, 0.0, 2.2);
            p.line(-0.84, -0.84, -0.72, -0.86);
            p.line(-0.33, -0.49, -0.42, -0.52);
            let base = rng.next_f32() * 0.6;
            const IPS: [&str; 4] = ["IP1", "IP2", "IP5", "IP8"];
            for t in 0..4 {
                let ang = base + t as f32 * FRAC_PI_2;
                let (ca, sa) = (ang.cos(), ang.sin());
                p.dot(0.15 + ca * 0.82, 0.1 + sa * 0.82, 0.05);
                p.line_opt(0.15 + ca * 0.7, 0.1 + sa * 0.7, 0.15 + ca * 0.95, 0.1 + sa * 0.95, 0.0, 1.6);
                p.note(IPS[t], 0.15 + ca * 1.12, 0.1 + sa * 1.12, 0.13, 0.5, 0.0);
            }
            for (ang, rad, sgn) in [(base + 0.8, 0.85_f32, 1.0_f32), (base + 0.8 + PI, 0.79, -1.0)] {
                let (nx, ny) = (0.15 + ang.cos() * rad, 0.1 + ang.sin() * rad);
                let tang = ang + sgn * FRAC_PI_2;
                for d in [0.5_f32, -0.5] {
                    p.line(nx, ny, nx - (tang + d).cos() * 0.12, ny - (tang + d).sin() * 0.12);
                }
            }
            let circ = *rng.pick(&["27 km", "C = 26.7 km", "2808 bunches"]);
            p.note(circ, 0.15, 0.1, 0.16, 0.5, 0.0);
            let en = *rng.pick(&["√s = 13.6 TeV", "L = 2×10³⁴", "B = 8.3 T"]);
            p.note(en, 0.15, -0.14, 0.13, 0.5, 0.0);
            p.note("LINAC", -1.3, -1.18, 0.12, 0.0, 0.0);
        }
        DiagramKind::Potential => {
            let pot = |x: f32| 3.2 * (x * x - 0.5).powi(2) - 0.6;
            p.line(-1.15, -0.78, 1.15, -0.78);
            p.line(0.0, -0.9, 0.0, 0.9);
            for t in 0..22 {
                let r = -1.05 + t as f32 * 2.1 / 22.0;
                let nx = -1.05 + (t + 1) as f32 * 2.1 / 22.0;
                p.line_opt(r, pot(r), nx, pot(nx), 0.0, 1.3);
            }
            let sgn = if rng.next_f32() < 0.5 { 1.0_f32 } else { -1.0 };
            let min_x = sgn / SQRT_2;
            p.circle(0.0, pot(0.0) + 0.07, 0.06);
            p.dot(min_x, pot(min_x) + 0.07, 0.065);
            p.line_opt(sgn * 0.1, pot(0.0) + 0.02, min_x - sgn * 0.12, pot(min_x) + 0.24, 6.0, 1.0);
            p.line_opt(min_x, -0.78, min_x, pot(min_x), 5.0, 1.0);
            p.note("V(φ)", 0.08, 0.92, 0.16, 0.0, 0.0);
            p.note("φ", 1.2, -0.92, 0.16, 0.5, 0.0);
            p.note("v", min_x, -0.92, 0.15, 0.5, 0.0);
            let lbl = *rng.pick(&["v = 246 GeV", "μ² < 0", "V = μ²φ² + λφ⁴", "mH² = 2λv²"]);
            p.note(lbl, -1.1, -1.12, 0.14, 0.0, 0.0);
        }
        DiagramKind::Running => {
            let (ox, oy) = (-0.9_f32, -0.8_f32);
            p.line(ox, oy, 1.05, oy);
            p.line(ox, oy, ox, 0.85);
            for t in 1..=6 {
                let x = ox + t as f32 * 0.28;
                p.line(x, oy, x, oy + if t % 2 == 0 { 0.08 } else { 0.05 });
            }
            let gut = rng.range(0.5, 0.7);
            let split = if rng.next_f32() < 0.5 { 0.09 } else { 0.02 };
            const SUBS: [&str; 3] = ["α₁⁻¹", "α₂⁻¹", "α₃⁻¹"];
            for (idx, &y0) in [0.62_f32, 0.05, -0.5].iter().enumerate() {
                let slope = (-0.02 + (idx as f32 - 1.0) * -split - y0) / (gut - ox);
                p.line_opt(ox, y0, 1.0, y0 + slope * (1.0 - ox), 0.0, if idx == 2 { 1.6 } else { 1.0 });
                p.note(SUBS[idx], ox + 0.08, y0 + 0.13, 0.15, 0.0, 0.0);
            }
            p.line_opt(gut, oy, gut, 0.6, 9.0, 1.0);
            let scale_lbl = *rng.pick(&["10¹⁶ GeV", "MGUT", "Λ"]);
            p.note(scale_lbl, gut, oy - 0.14, 0.14, 0.5, 0.0);
            p.note("log Q", 1.05, oy - 0.14, 0.14, 1.0, 0.0);
            let beta = *rng.pick(&["β₀ = 11 − 2n/3", "dα/d ln Q = β(α)", "SUSY ?"]);
            p.note(beta, 0.0, 0.92, 0.14, 0.0, 0.0);
        }
        DiagramKind::Cherenkov => {
            let n = rng.range(0.42, 0.6);
            let ang = n.asin();
            p.arrow_opt(-1.1, 0.0, 1.05, 0.0, 0.92);
            for t in 0..6 {
                let rx = -0.85 + t as f32 * 0.3;
                p.circle(rx, 0.0, (0.9 - rx) * n);
                p.dot(rx, 0.0, 0.02);
            }
            let len = 1.75 * ang.cos();
            for sgn in [1.0_f32, -1.0] {
                p.line_opt(
                    0.9,
                    0.0,
                    0.9 - ang.cos() * len,
                    sgn * ang.sin() * len,
                    0.0,
                    1.5,
                );
                let wx = 0.9 - ang.cos() * len * 0.55;
                let wy = sgn * ang.sin() * len * 0.55;
                p.wave(
                    wx,
                    wy,
                    wx + ang.sin() * 0.5,
                    wy + sgn * ang.cos() * 0.5,
                    6.0,
                    0.035,
                );
            }
            p.arc_opt(0.9, 0.0, 0.3, PI - ang * 0.5, ang * 0.5, 1.0);
            p.note("θ", 0.5, 0.1, 0.15, 0.5, 0.0);
            p.note("cos θ = 1/nβ", -1.1, -1.12, 0.15, 0.0, 0.0);
            let lbl = *rng.pick(&["β > 1/n", "n = 1.33", "v > c/n"]);
            p.note(lbl, 0.35, 1.02, 0.14, 0.0, 0.0);
        }
    }
}

#[derive(Clone)]
struct GridSlot {
    x: f32,
    y: f32,
    scale: f32,
}

fn layout_margin_slots(half_w: f32, half_h: f32, aspect: f32, rng: &mut SeedRng) -> Vec<GridSlot> {
    let i = half_h.max(0.6).max(half_w.max(0.8) / aspect) * GRID_PAD_X * GRID_PAD_Y;
    let a = i * aspect;
    let o = a.min(i) / 1.1;
    let cell = o.clamp(2.4, 5.0);
    let cols = ((a * 2.0) / cell).round().max(1.0) as usize;
    let rows = ((i * 2.0) / cell).round().max(1.0) as usize;
    let cw = (a * 2.0) / cols as f32;
    let ch = (i * 2.0) / rows as f32;
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = -a + c as f32 * cw;
            let y = -i + r as f32 * ch;
            if x < half_w + 0.15 && x + cw > -half_w - 0.15 && y < half_h + 0.15 && y + ch > -half_h - 0.15 {
                continue;
            }
            out.push(GridSlot {
                x: x + cw * 0.5,
                y: y + ch * 0.5,
                scale: (cw.min(ch) / (2.0 * DIAGRAM_BASE_RADIUS)).min(2.4),
            });
        }
    }
    rng.shuffle(&out)
}

/// Upstream `$t(bounds, rng, blobs, interlude, aspect)`.
pub fn build_cue_diagrams(
    bounds: Bounds2D,
    rng: &mut SeedRng,
    blobs: f32,
    interlude: bool,
    aspect: f32,
) -> (Vec<AnimatedShape>, Vec<DiagramNote>) {
    if blobs <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    let m = metrics(bounds);
    let slots = if interlude {
        Vec::new()
    } else {
        layout_margin_slots(m.half_w, m.half_h, aspect.clamp(0.25, 4.0), rng)
    };
    let u = if !slots.is_empty() {
        slots.len() as f32 * 0.5 * blobs.min(1.5) + rng.next_f32() * 0.6
    } else {
        1.6 * blobs + rng.next_f32() * 0.9
    };
    const INTERLUDE_LAYOUT: [(f32, f32); 3] = [(-0.72, 0.3), (0.72, -0.3), (0.0, -0.1)];
    let d = if interlude {
        (1 + blobs.round().max(0.0) as usize).min(INTERLUDE_LAYOUT.len())
    } else {
        (u.round().clamp(1.0, 4.0)) as usize
    };
    let kinds = rng.shuffle(&ALL_DIAGRAMS);
    let sides = rng.shuffle(&[0usize, 1, 2, 3]);

    let mut shapes = Vec::new();
    let mut notes = Vec::new();

    // Watermark central diagram
    let mut wm = DiagramPen::new(
        rng.range(-0.35, 0.35) * m.half_w,
        rng.range(-0.35, 0.35) * m.half_h,
        m.reach * if interlude { 0.6 } else { 0.85 } * rng.range(0.85, 1.2),
        rng.range(-0.3, 0.3),
        0.0,
        true,
    );
    draw_diagram(kinds[d % kinds.len()], &mut wm, rng);
    shapes.extend(wm.shapes);

    for e in 0..d {
        let mut scale = if interlude {
            1.2
        } else {
            (m.reach * 0.36).clamp(1.0, 2.0)
        } * rng.range(0.85, 1.15);
        let (x, y);
        if interlude {
            let (nx, ny) = INTERLUDE_LAYOUT[e % INTERLUDE_LAYOUT.len()];
            x = nx * m.half_w + rng.range(-0.25, 0.25);
            y = ny * m.half_h + rng.range(-0.3, 0.3);
        } else if e < slots.len() {
            let slot = &slots[e];
            let f = rng.range(0.7, 0.95);
            scale = (slot.scale * f).max(0.8);
            x = slot.x + rng.range(-1.0, 1.0) * slot.scale * (1.0 - f) * DIAGRAM_BASE_RADIUS;
            y = slot.y + rng.range(-1.0, 1.0) * slot.scale * (1.0 - f) * DIAGRAM_BASE_RADIUS;
        } else {
            let pad = scale * DIAGRAM_BASE_RADIUS + 0.2;
            let side = sides[e % sides.len()];
            let c = rng.range(-0.7, 0.7);
            x = if side < 2 {
                c * m.half_w
            } else {
                (if side == 2 { -1.0 } else { 1.0 }) * (m.half_w + pad)
            };
            y = if side < 2 {
                (if side == 0 { 1.0 } else { -1.0 }) * (m.half_h + pad)
            } else {
                c * m.half_h
            };
        }
        let mut pen = DiagramPen::new(
            x,
            y,
            scale,
            rng.range(-0.12, 0.12),
            0.3 + e as f32 * 0.7,
            false,
        );
        draw_diagram(kinds[e % kinds.len()], &mut pen, rng);
        shapes.extend(pen.shapes);
        notes.extend(pen.notes);
    }

    shapes.truncate(MAX_DIAGRAM_SHAPES);
    (shapes, notes)
}

fn format_index(idx: usize) -> String {
    format!("{:02}", idx)
}

fn format_mmss(sec: f32) -> String {
    let s = sec.max(0.0).floor() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Upstream `tn(bounds, rng, blobs, interlude, { index, time })`.
pub fn build_page_decor(
    bounds: Bounds2D,
    rng: &mut SeedRng,
    blobs: f32,
    interlude: bool,
    cue_num: usize,
    sing_start: f32,
) -> (Vec<AnimatedShape>, Vec<DiagramNote>) {
    let m = metrics(bounds);
    let mut bg = Vec::with_capacity(MAX_PAGE_SHAPES);
    let mut push_bg = |mut s: AnimatedShape| {
        s.ink = 0.0;
        s.accent = 0.0;
        bg.push(s);
    };

    if blobs > 0.0 {
        let kind = *rng.pick(&[0u8, 0, 1, 2, 3, 4]);
        match kind {
            0 => {
                // band
                let vertical = rng.next_f32() < 0.3;
                let w = if vertical { m.half_w } else { m.half_h } * rng.range(0.3, 0.75);
                let off = if vertical { m.half_w } else { m.half_h } * rng.range(-0.7, 0.7);
                let mut s = AnimatedShape::base(2.0);
                s.x = if vertical { off } else { 0.0 };
                s.y = if vertical { 0.0 } else { off };
                s.sx = m.reach * 9.0;
                s.sy = w;
                s.tone = rng.range(0.3, 0.5);
                let tilt = if rng.next_f32() < 0.4 {
                    rng.range(-0.2, 0.2)
                } else {
                    0.0
                };
                s.rot = (if vertical { FRAC_PI_2 } else { 0.0 }) + tilt;
                push_bg(s);
            }
            1 => {
                // grid
                let step = (m.reach / 3.5).max(1.0);
                let nx = (((m.half_w + step * 2.0) / step).ceil() as i32).min(7);
                let ny = (((m.half_h + step * 2.0) / step).ceil() as i32).min(5);
                for x in -nx..=nx {
                    let mut s = AnimatedShape::base(2.0);
                    s.x = x as f32 * step;
                    s.sx = ny as f32 * step;
                    s.sy = 0.022;
                    s.rot = FRAC_PI_2;
                    s.tone = if x == 0 { 0.8 } else { 0.4 };
                    push_bg(s);
                }
                for y in -ny..=ny {
                    let mut s = AnimatedShape::base(2.0);
                    s.y = y as f32 * step;
                    s.sx = nx as f32 * step;
                    s.sy = 0.022;
                    s.tone = if y == 0 { 0.8 } else { 0.4 };
                    push_bg(s);
                }
            }
            2 => {
                // arcs
                let cx = rng.sign() * (m.half_w + m.reach * 0.6);
                let cy = rng.sign() * (m.half_h + m.reach * 0.4);
                for t in 1..=5 {
                    let mut s = AnimatedShape::base(3.0);
                    s.x = cx;
                    s.y = cy;
                    s.sx = (m.reach * 0.7 * t as f32) / ARC_RADIUS_SCALE;
                    s.sy = 2.5;
                    s.param = 1.0;
                    s.tone = 0.55;
                    push_bg(s);
                }
            }
            3 => {
                // dots
                let step = (m.reach / 3.0).max(0.9);
                let shift = if rng.next_f32() < 0.5 { 0.5 } else { 0.0 };
                for y in -2..=2 {
                    for x in -3..=3 {
                        let mut s = AnimatedShape::base(0.0);
                        s.x = (x as f32 + if y % 2 == 0 { 0.0 } else { shift }) * step;
                        s.y = y as f32 * step * 0.87;
                        s.sx = 0.2;
                        s.sy = 0.2;
                        s.tone = 1.0;
                        push_bg(s);
                    }
                }
            }
            _ => {}
        }
    }
    bg.truncate(MAX_PAGE_SHAPES);
    if interlude {
        return (bg, Vec::new());
    }

    let mut pen = DiagramPen::new(0.0, 0.0, 1.0, 0.0, 0.0, false);
    let style = *rng.pick(&[0u8, 0, 1, 2, 3]);
    let x0 = -m.half_w - 0.1;
    let x1 = m.half_w + 0.1;
    let fs = (m.reach * 0.07).clamp(0.2, 0.34);

    match style {
        0 => {
            // rules
            pen.line_opt(x0, m.half_h + 0.3, x1, m.half_h + 0.3, 0.0, 2.6);
            pen.line(x0, -m.half_h - 0.3, x1, -m.half_h - 0.3);
            pen.note(&format_index(cue_num), x0, m.half_h + 0.3 + fs * 0.95, fs, 0.0, 0.0);
            pen.note(&format_mmss(sing_start), x1, -m.half_h - 0.3 - fs * 0.95, fs, 1.0, 0.0);
        }
        1 => {
            // crop
            for sx in [-1.0_f32, 1.0] {
                for sy in [-1.0_f32, 1.0] {
                    let cx = sx * (m.half_w + 0.3);
                    let cy = sy * (m.half_h + 0.3);
                    pen.line(cx + sx * 0.12, cy, cx + sx * 0.5, cy);
                    pen.line(cx, cy + sy * 0.12, cx, cy + sy * 0.5);
                }
            }
            let lbl = format!("{} — {}", format_index(cue_num), format_mmss(sing_start));
            pen.note(&lbl, 0.0, -m.half_h - 0.3 - fs * 1.1, fs, 0.5, 0.0);
        }
        2 => {
            // margin
            let mx = x0 - 0.3;
            pen.line_opt(mx, -m.half_h, mx, m.half_h, 0.0, 1.8);
            for t in 0..=4 {
                let ny = -m.half_h + (t as f32 * m.half_h) * 0.5;
                pen.line(mx, ny, mx + if t % 2 == 0 { 0.22 } else { 0.12 }, ny);
            }
            let lbl = format!("{} / {}", format_index(cue_num), format_mmss(sing_start));
            pen.note(&lbl, mx - fs * 0.9, m.half_h, fs, 1.0, FRAC_PI_2);
        }
        _ => {}
    }

    bg.extend(pen.shapes);
    (bg, pen.notes)
}

#[derive(Clone, Debug)]
pub struct CollisionFragment {
    pub dir: f32,
    pub curl: f32,
    pub range: f32,
    pub size: f32,
    pub life: f32,
}

#[derive(Clone, Debug)]
pub struct CollisionEvent {
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub unit: f32,
    pub fragments: Vec<CollisionFragment>,
}

/// Upstream `xe(bounds, rng, times, blobs, interlude)`.
pub fn build_collisions(
    bounds: Bounds2D,
    rng: &mut SeedRng,
    times: &[f32],
    blobs: f32,
    interlude: bool,
) -> Vec<CollisionEvent> {
    if blobs <= 0.0 {
        return Vec::new();
    }
    let m = metrics(bounds);
    times
        .iter()
        .map(|&t| {
            let unit = (m.reach * 0.32).max(1.0) * rng.range(0.8, 1.2);
            let (x, y) = if interlude {
                (rng.range(-0.5, 0.5) * m.half_w, rng.range(-0.5, 0.5) * m.half_h)
            } else {
                perimeter_pos(m, rng, unit * 0.9, m.reach * 0.5)
            };
            let frag_n = (rng.range(5.0, 9.0) * blobs.min(1.5)).round().max(3.0) as usize;
            let mut frags = Vec::with_capacity(frag_n);
            for _ in 0..frag_n {
                let sz_k = rng.range(0.05, 0.15);
                frags.push(CollisionFragment {
                    dir: rng.next_f32() * TAU_F32,
                    curl: rng.sign() * rng.range(0.5, 1.2) * (0.16 / (sz_k + 0.04)),
                    range: unit * rng.range(1.2, 3.2),
                    size: unit * sz_k,
                    life: rng.range(3.5, COLLISION_LIFE_SEC),
                });
            }
            CollisionEvent {
                time: t,
                x,
                y,
                angle: rng.next_f32() * TAU_F32,
                unit,
                fragments: frags,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct SingingOrbiterTarget {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub t0: f32,
    pub accent: bool,
    pub seed: f32,
}

#[inline]
fn push_instance(
    out: &mut Vec<ShapeInstance>,
    shape: f32,
    x: f32,
    y: f32,
    sx: f32,
    sy: f32,
    rot: f32,
    ink: f32,
    tone: f32,
    accent: f32,
    param: f32,
) {
    if out.len() >= MAX_GPU_SHAPES {
        return;
    }
    out.push(ShapeInstance {
        pos_x: x,
        pos_y: y,
        scale_x: sx,
        scale_y: sy,
        rot,
        ink,
        tone,
        accent,
        shape_kind: shape,
        param,
    });
}

/// Pack animated cue shapes + singing orbiters + collision particles/rings (`ge` + `we` + `Se`).
pub fn pack_frame_shapes(
    shapes: &[AnimatedShape],
    t: f32,
    audio: f32,
    flow: f32,
    age_limit: f32,
    static_mode: bool,
    show_text: bool,
    glyph_orbiters: &[SingingOrbiterTarget],
    collisions: &[CollisionEvent],
    local_t: f32,
    out: &mut Vec<ShapeInstance>,
) {
    out.clear();
    let mut xs = Vec::with_capacity(shapes.len());
    let mut ys = Vec::with_capacity(shapes.len());
    for l in shapes {
        if out.len() >= MAX_GPU_SHAPES - DYNAMIC_RESERVE {
            break;
        }
        let mut x = l.x + l.amp_x * flow * (t * l.w1 + l.p1).sin();
        let mut y = l.y + l.amp_y * flow * (t * l.w2 + l.p2).cos();
        if l.orbit > 0.0 {
            let ang = t * l.orbit_speed + l.p1;
            let rad = if l.steady {
                l.orbit
            } else {
                l.orbit * (0.8 + 0.35 * (t * 0.3 + l.p2).sin())
            };
            let (px, py) = if l.parent >= 0 && (l.parent as usize) < xs.len() {
                (xs[l.parent as usize], ys[l.parent as usize])
            } else {
                (x, y)
            };
            x = px + ang.cos() * rad;
            y = py + ang.sin() * rad;
        }
        xs.push(x);
        ys.push(y);
        if l.born > age_limit {
            continue;
        }
        let d = 1.0 + l.pulse * (0.06 * (t * 0.4 + l.p2).sin() + 0.14 * audio);
        push_instance(
            out,
            l.shape,
            x,
            y,
            l.sx * d,
            l.sy * d,
            l.rot,
            l.ink,
            l.tone,
            l.accent,
            l.param,
        );
    }

    if static_mode {
        return;
    }

    if show_text {
        for g in glyph_orbiters {
            let e = t - g.t0;
            if !(0.0..SING_ORBIT_LIFE_SEC).contains(&e) {
                continue;
            }
            let a = e / SING_ORBIT_LIFE_SEC;
            let rad = g.size * (0.4 + 1.5 * (1.0 - (-e * 0.7).exp()));
            let sz = g.size * (0.07 + g.seed * 0.05) * (1.0 - a * a);
            let spin = 0.9 + g.seed * 1.4;
            let (ink, acc) = if g.accent { (0.0, 1.0) } else { (1.0, 0.0) };
            for sgn in [1.0_f32, -1.0] {
                let ang = g.seed * TAU_F32
                    + if sgn > 0.0 { 0.0 } else { PI }
                    + (sgn * spin * rad) / g.size.max(0.05);
                push_instance(
                    out,
                    0.0,
                    g.x + ang.cos() * rad,
                    g.y + ang.sin() * rad,
                    sz,
                    sz,
                    0.0,
                    ink,
                    0.3,
                    acc,
                    0.0,
                );
            }
        }
    }

    for r in collisions {
        let e = local_t - r.time;
        if !(-COLLISION_APPROACH_SEC..COLLISION_LIFE_SEC).contains(&e) {
            continue;
        }
        let ca = r.angle.cos();
        let sa = r.angle.sin();
        if e < 0.0 {
            for k in 0..=3 {
                let s = 1.0 + e / COLLISION_APPROACH_SEC - k as f32 * 0.035;
                if s < 0.0 {
                    continue;
                }
                let dist = r.unit * 5.0 * (1.0 - s * s * s);
                let sz = r.unit * if k == 0 { 0.22 } else { 0.13 - k as f32 * 0.025 };
                push_instance(out, 0.0, r.x + ca * dist, r.y + sa * dist, sz, sz, 0.0, 1.0, 0.3, 0.0, 0.0);
                push_instance(out, 0.0, r.x - ca * dist, r.y - sa * dist, sz, sz, 0.0, 1.0, 0.3, 0.0, 0.0);
            }
            continue;
        }
        let core_r = r.unit * 0.95 * (-e * 1.6).exp();
        if core_r > r.unit * 0.04 {
            push_instance(out, 0.0, r.x, r.y, core_r, core_r, 0.0, 1.0, 0.8, 0.0, 0.0);
        }
        if e < 4.0 {
            let ring_r = r.unit * (0.35 + 2.6 * (1.0 - (-e * 0.55).exp()));
            let ring_ink = if e < 2.2 { 1.0 } else { 0.0 };
            push_instance(out, 1.0, r.x, r.y, ring_r, ring_r, 0.0, ring_ink, 1.0, 0.0, 0.0);
        }
        for frag in &r.fragments {
            for tr in 0..=COLLISION_TRAILS {
                let o = e - tr as f32 * COLLISION_TRAIL_STEP;
                if o < 0.0 || o >= frag.life {
                    continue;
                }
                let dist = frag.range * (1.0 - (-o * 0.6).exp());
                let ang = frag.dir + (frag.curl * dist) / r.unit;
                let fade = 1.0 - o / frag.life;
                let u = frag.size * fade * if tr == 0 { 1.0 } else { 0.6 - tr as f32 * 0.07 };
                push_instance(
                    out,
                    0.0,
                    r.x + ang.cos() * dist,
                    r.y + ang.sin() * dist,
                    u,
                    u,
                    0.0,
                    1.0,
                    0.25,
                    0.0,
                    0.0,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_groups_preserve_local_orbit_centers_and_free_shapes() {
        let mut satellite = AnimatedShape::base(0.0);
        satellite.parent = 0;
        satellite.orbit = 2.0;
        satellite.steady = true;
        let mut center = AnimatedShape::base(0.0);
        center.x = 9.0;
        let joined = join_shapes([
            vec![AnimatedShape::base(2.0)],
            vec![center, satellite.clone()],
            vec![AnimatedShape::base(1.0), satellite],
        ]);
        assert_eq!(joined.iter().map(|s| s.parent).collect::<Vec<_>>(), [-1, -1, 1, -1, 3]);
        let mut instances = Vec::new();
        pack_frame_shapes(&joined, 0., 0., 1., 0., true, false, &[], &[], 0., &mut instances);
        assert_eq!(instances[2].pos_x, 11.);
        assert_eq!(instances[4].pos_x, 2.);
    }
}
