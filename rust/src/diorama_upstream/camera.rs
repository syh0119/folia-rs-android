//! CameraRig.tsx follow, tilt and framing. Advance on a 60 Hz song clock;
//! a seek replays only the damped tail. Rendering a paused frame advances nothing.
use super::{
    Scene,
    math::envelope,
    path::{HERO, LIFT, ramp},
};
use glam::{DMat3, DQuat as Q, DVec3 as V, Vec2, dvec3 as v};

pub(super) const FOV: f64 = 55.;
pub(super) const FLIGHT_SECONDS: f64 = 3.2;

pub(super) fn shift(seed: f64, epoch: u32) -> V {
    let s = seed + epoch as f64 * 131.;
    let a = super::path::rand(s + 1.) * std::f64::consts::TAU;
    let e = (super::path::rand(s + 2.) - 0.35) * 1.3;
    v(
        a.sin() * e.cos(),
        e.sin(),
        -(a.cos() * e.cos()).abs() - 0.35,
    )
    .normalize()
        * 46.
}
#[derive(Clone, Copy)]
struct Flight {
    start: f64,
    side: f64,
    perp: V,
    length: f64,
}
pub(super) fn tan_half() -> f64 {
    (FOV.to_radians() * 0.5).tan()
}
pub(super) fn fit(width: f64, aspect: f64) -> f64 {
    if width <= 0. {
        1.
    } else {
        (2. * HERO * tan_half() * aspect * 0.72 / width).clamp(0.28, 1.)
    }
}
#[derive(Clone, Copy)]
pub(super) struct Camera {
    pos: V,
    vel: V,
    look: V,
    look_vel: V,
    align: f64,
    tilt: Q,
    orient: Q,
    // CameraRig is mounted before DioramaScene, which publishes the active
    // line width after the camera has already read it for this frame.
    width: f64,
    first: bool,
    tick: i64,
    flight: Option<Flight>,
    arc: V,
    bank: f64,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            pos: v(0., 0.6, 9.),
            look: v(0., 0., -10.),
            vel: V::ZERO,
            look_vel: V::ZERO,
            align: 0.,
            tilt: Q::IDENTITY,
            orient: Q::IDENTITY,
            width: 0.,
            first: true,
            tick: 0,
            flight: None,
            arc: V::ZERO,
            bank: 0.,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct View {
    pub eye: V,
    pub inv: Q,
    pub size: Vec2,
    pub focal: f64,
}
impl View {
    pub fn project(&self, local: V) -> Vec2 {
        self.size * 0.5
            + Vec2::new(local.x as f32, -local.y as f32) * (self.focal / -local.z) as f32
    }
    pub fn local(&self, world: V) -> V {
        self.inv * (world - self.eye)
    }
}
fn damp(x: &mut V, velocity: &mut V, dest: V, smooth: f64, dt: f64, flying: bool) -> bool {
    let diff = *x - dest;
    if !flying && diff.length_squared() > 24. * 24. {
        *x = dest;
        *velocity = V::ZERO;
        return true;
    }
    if dt == 0. {
        return false;
    }
    let w = 2. / smooth;
    let a = w * dt;
    let decay = 1. / (1. + a + 0.48 * a * a + 0.235 * a * a * a);
    let temp = (*velocity + w * diff) * dt;
    *velocity = (*velocity - w * temp) * decay;
    *x = dest + (diff + temp) * decay;
    false
}
impl Camera {
    // Rebase the incoming corridor at the origin to keep long playlists
    // numerically stable. Only the departing window needs its old origin.
    pub fn launch(&mut self, scene: &Scene, t: f64, shift: V, epoch: u32) {
        self.pos -= shift;
        self.look -= shift;
        self.tick = (t * 60.).floor() as i64;
        self.flight = Some(Flight {
            start: t,
            side: if super::path::rand(scene.seed + epoch as f64 * 17.) < 0.5 {
                -1.
            } else {
                1.
            },
            length: 0.,
            perp: V::ZERO,
        });
        self.step(scene, t, 0.);
    }
    pub fn in_flight(&self) -> bool {
        self.flight.is_some()
    }
    fn step(&mut self, scene: &Scene, t: f64, dt: f64) {
        let i = scene.index(t);
        let row = &scene.lines[i];
        let rail = scene.rails[i];
        let p = if row.end > row.start {
            ((t - row.start) / (row.end - row.start)).clamp(0., 1.)
        } else {
            f64::from(t >= row.start)
        };
        let q = row.revealed(t);
        let settle = 1. - ramp((t - row.end - 3.) / 5.);
        let visible = HERO * tan_half() * scene.aspect * 0.92;
        let allowed = (visible - self.width * 0.5).abs().max(0.001);
        let truck = allowed
            * (((if row.rtl { 1. - q } else { q }) - 0.5) * self.width / allowed).tanh()
            * settle;
        self.width = row.width;
        let head = rail.center + rail.basis * V::X * truck;
        let ph = scene.seed * 0.017;
        let drift = v(
            ((t * 0.11 + ph).sin() * 0.6 + (t * 0.047 + ph * 1.7).sin() * 0.4) * 0.4,
            (t * 0.09 + ph * 0.7).sin() * 0.2
                + ((t * 0.13 + ph * 1.3).sin() * 0.6 + (t * 0.061 + ph * 2.1).sin() * 0.4) * 0.4,
            (t * 0.05 + ph * 1.1).sin() * 0.5,
        ) * scene.drift;
        let offset = v(0., LIFT, HERO).lerp(rail.offset(p, q), scene.motion * settle) + drift;
        let dest = head + rail.basis * offset;
        let mut follow = scene.smooth;
        let mut sweep = V::ZERO;
        self.arc = V::ZERO;
        self.bank = 0.;
        if let Some(f) = &mut self.flight {
            if f.perp == V::ZERO {
                let d = dest - self.pos;
                f.length = d.length();
                let perp = v(d.z, 0., -d.x);
                f.perp = if perp.length() < 0.001 {
                    V::X
                } else {
                    perp.normalize()
                };
            }
            let x = ((t - f.start) / FLIGHT_SECONDS).max(0.);
            if x >= 1. {
                self.flight = None;
            } else {
                let k = x * x * x * (x * (x * 6. - 15.) + 10.);
                let sway = (x * std::f64::consts::PI).sin().powi(2);
                follow = 1.1 + (scene.smooth - 1.1) * k;
                self.arc = (f.perp + V::Y * 0.5) * (sway * f.length * 0.16);
                sweep = f.perp * (sway * f.length * 0.14 * f.side);
                self.bank = sway * 0.14 * f.side;
            }
        }
        let flying = self.in_flight();
        let snap = damp(&mut self.pos, &mut self.vel, dest, follow, dt, flying);
        damp(
            &mut self.look,
            &mut self.look_vel,
            head + rail.basis * V::X * rail.look * settle + sweep,
            follow,
            dt,
            flying,
        );
        let forward = (self.look - (self.pos + self.arc))
            .try_normalize()
            .unwrap_or(-V::Z);
        let right = forward.cross(V::Y).try_normalize().unwrap_or(V::X);
        let look = Q::from_mat3(&DMat3::from_cols(right, right.cross(forward), -forward));
        self.tilt = if snap || self.first {
            rail.tilt
        } else {
            self.tilt.slerp(rail.tilt, 1. - (-2.6 * dt).exp())
        };
        let a = ramp((t - row.start + 0.6) / 0.95).min(1. - ramp(t - row.end)) * rail.ceiling();
        self.align = envelope(self.align, a, 1.2, 1.2, dt);
        let mut aim = look.slerp(self.tilt, self.align);
        let angle = (aim * (-V::Z)).dot(forward).clamp(-1., 1.).acos();
        let limit = (tan_half() * scene.aspect.min(1.)).atan() * 0.7;
        if angle > limit {
            aim = aim.slerp(look, 1. - limit / angle)
        }
        self.orient = if self.first || snap {
            aim
        } else {
            self.orient.slerp(aim, 1. - (-4.2 * dt).exp())
        };
        self.first = false;
    }
    pub fn sample(&mut self, scene: &Scene, t: f64, size: Vec2) -> View {
        let frame = t * 60.;
        let tick = frame.floor() as i64;
        // Six seconds is well beyond the slowest spring's settling time.
        if self.tick > tick || tick - self.tick > 30 {
            *self = Self::default();
            self.tick = (tick - 360).max(0);
        }
        while self.tick < tick {
            self.tick += 1;
            self.step(scene, self.tick as f64 / 60., 1. / 60.);
        }
        let mut c = *self;
        let rem = frame.fract() / 60.;
        if rem > 1e-9 || c.first {
            c.step(scene, t, rem);
        }
        View {
            eye: c.pos + c.arc,
            inv: (c.orient * Q::from_rotation_z(c.bank)).conjugate(),
            size,
            focal: size.y as f64 * 0.5 / tan_half(),
        }
    }
}
