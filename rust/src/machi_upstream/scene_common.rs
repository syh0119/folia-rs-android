//! Shared stage descriptors, traffic vehicle (`Na`), dynamic plinth, and weather particles
//! across Konbini, Kowloon, and Station.

use glam::{Mat4, Vec3};

use crate::machi_upstream::geom3d::{
    CameraView, GeometryBuilder, push_box_bounds, push_box_sized, push_cylinder_at,
    push_ground_rect, push_plane, push_rounded_box,
};
use crate::machi_upstream::palette::{SeedRng, seeded_unit, hash_seed};

#[derive(Clone, Debug)]
pub struct ToonBatch {
    pub role: &'static str,
    pub geom: GeometryBuilder,
    pub cast_shadow: bool,
    pub reflect: bool,
}

#[derive(Clone, Debug)]
pub struct ColoredBoxInstance {
    pub mat: Mat4,
    pub color_role: &'static str,
    pub shade: f32,
}

#[derive(Clone, Debug)]
pub struct InstancedBatch {
    pub geom: GeometryBuilder,
    pub instances: Vec<ColoredBoxInstance>,
    pub gloss: [f32; 2],
    pub cast_shadow: bool,
    pub unlit_glow: bool,
    pub reflect: bool,
}

#[derive(Clone, Debug)]
pub struct GlowBatch {
    pub role: &'static str,
    pub geom: GeometryBuilder,
    pub beat_group: usize,
    pub reflect: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexturedKind {
    SignAtlas,
    KowloonSign(usize), // 0 steady, 1/2 independent flicker groups
    SignAtlasAdditive,
    StationPylon,
    StationVacancy,
    LyricScreen,
    LedTicker,
    HologramPanel,
    HologramBeam,
    NoboriFlag(usize),
}

#[derive(Clone, Debug)]
pub struct TexturedFace {
    pub kind: TexturedKind,
    pub pos: Vec3,
    pub rot_y: f32,
    pub lean_x: f32,
    pub width: f32,
    pub height: f32,
    pub uv_rect: [f32; 4],
    pub role: &'static str,
    pub beat_group: usize,
    pub level: f32,
    pub reflect: bool,
}

#[derive(Clone, Debug)]
pub struct WetSurface {
    pub x0: f32,
    pub x1: f32,
    pub z0: f32,
    pub z1: f32,
    pub y: f32,
    pub puddle_bias: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RoofBox {
    pub x0: f32,
    pub z0: f32,
    pub x1: f32,
    pub z1: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct DripSpec {
    pub x: f32,
    pub z: f32,
    pub from: f32,
    pub to: f32,
    pub period: f32,
    pub phase: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlintLight {
    pub pos: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LightConeSpec {
    pub apex: Vec3,
    pub target: Vec3,
    pub radius: f32,
    pub gain: f32,
    pub color_key: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct SteamSourceSpec {
    pub pos: Vec3,
    pub puffs: usize,
    pub period: f32,
    pub size: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LightPoolSpec {
    pub pos: Vec3,
    pub size: [f32; 2],
    pub rot_y: f32,
    pub key: &'static str,
    pub level: f32,
    pub round: bool,
    pub is_street: bool,
    pub is_interior: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ScenePointLight {
    pub pos: Vec3,
    pub dir: Vec3,     // for spot; [0,-1,0]
    pub cos_cut: f32,  // -1.0 = point light, > 0.0 = spot cone cosine
    pub penumbra: f32,
    pub distance: f32,
    pub key: &'static str,
    pub base_intensity: f32,
    pub kind: LightGroupKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightGroupKind {
    Interior,
    Street,
    Neon,
    Vending,
    Screen,
    Holo,
    Stall,
    Canopy,
}

#[derive(Clone, Copy, Debug)]
pub struct CarLane {
    pub from: [f32; 2],
    pub to: [f32; 2],
}

#[derive(Clone, Debug)]
pub struct DoorPanelSpec {
    pub geom: GeometryBuilder,
    pub glass_geom: GeometryBuilder,
    pub closed_x: f32,
    pub y: f32,
    pub z: f32,
    pub direction: f32,
}

#[derive(Clone, Debug)]
pub struct FanSpec {
    pub geom: GeometryBuilder,
    pub pos: Vec3,
    pub rot_y: f32,
}

#[derive(Clone, Debug)]
pub struct BuiltMachiStage {
    pub framing_points: Vec<Vec3>,
    pub default_view: CameraView,
    pub focus_point: Vec3,
    pub reflection_plane_y: f32,
    pub toon_batches: Vec<ToonBatch>,
    pub glass_batch: GeometryBuilder,
    pub instanced_batches: Vec<InstancedBatch>,
    pub glow_batches: Vec<GlowBatch>,
    pub wet_surfaces: Vec<WetSurface>,
    pub textured_faces: Vec<TexturedFace>,
    pub doors: Vec<DoorPanelSpec>,
    pub fans: Vec<FanSpec>,
    pub bulbs: Vec<Vec3>,
    pub lights: Vec<ScenePointLight>,
    pub light_pools: Vec<LightPoolSpec>,
    pub light_cones: Vec<LightConeSpec>,
    pub steam_sources: Vec<SteamSourceSpec>,
    pub roofs: Vec<RoofBox>,
    pub drips: Vec<DripSpec>,
    pub glints: [GlintLight; 3],
    pub puddle_offset: [f32; 2],
    pub puddle_amount: f32,
    pub wind_yaw: f32,
    pub wind_slant: f32,
    pub traffic_lanes: Vec<CarLane>,
    pub traffic_road_y: f32,
    pub glow_a: [f32; 4],
    pub glow_b: [f32; 4],
    pub glow_a_key: &'static str,
    pub glow_b_key: &'static str,
    pub half_extent: f32,
    pub ground_y: f32,
    pub led_fallback_title: &'static str,
    pub door_events: Vec<f32>,
    pub door_interval: f32,
    pub door_phase: f32,
    pub fan_speed: f32,
    pub has_traffic: bool,
    pub hazard_active_in_seed: bool,
}

/// Shared Plinth (`Ka`, 12x12 diorama base with 3 stepped ledges + dark trim).
pub fn build_plinth(batches: &mut Vec<ToonBatch>) {
    let half = 6.0f32;
    let total = half * 2.0;
    let depth = 0.6f32;
    let radius = 0.12f32;
    for (role, y0, y1, inset) in [
        ("plinthTop", -0.1f32, 0.0f32, 0.0f32),
        ("plinthMid", -0.3, -0.1, 0.012),
        ("plinthLow", -0.52, -0.3, 0.006),
    ] {
        let mut g = GeometryBuilder::new();
        let w = total - inset * 2.0;
        let m = Mat4::from_translation(Vec3::new(0.0, (y0 + y1) * 0.5, 0.0));
        push_rounded_box(&mut g, w, y1 - y0, w, radius, 3, m);
        batches.push(ToonBatch {
            role,
            geom: g,
            cast_shadow: true,
            reflect: false,
        });
    }
    let mut trim = GeometryBuilder::new();
    let tm = Mat4::from_translation(Vec3::new(0.0, -depth + 0.05, 0.0));
    push_rounded_box(&mut trim, total + 0.08, 0.1, total + 0.08, radius + 0.04, 3, tm);
    batches.push(ToonBatch {
        role: "plinthTrim",
        geom: trim,
        cast_shadow: true,
        reflect: false,
    });
}

/// Shared traffic lane lookup (`na` in `createMachiRuntime.js`).
#[derive(Clone, Copy, Debug)]
pub struct ActiveCar {
    pub pos: Vec3,
    pub rot_y: f32,
    pub wheel_rot: f32,
    pub color_idx: usize,
    pub is_taxi: bool,
}

pub fn eval_traffic_car(
    t: f32,
    seed: &str,
    lanes: &[CarLane],
    road_y: f32,
    chance: f32,
) -> Option<ActiveCar> {
    if lanes.is_empty() {
        return None;
    }
    let interval = 9.5f32;
    let speed = 6.5f32;
    let wheel_r = 0.27f32;
    let h = hash_seed(&format!("car:{seed}"));
    let slot_cur = (t / interval).floor() as i32;
    for slot in [slot_cur, slot_cur - 1] {
        if seeded_unit(h, slot, 17) > chance {
            continue;
        }
        let elapsed = t - (slot as f32 * interval + seeded_unit(h, slot, 34) * (interval * 0.5));
        let lane_idx = (seeded_unit(h, slot, 51) * lanes.len() as f32) as usize % lanes.len();
        let lane = lanes[lane_idx];
        let dx = lane.to[0] - lane.from[0];
        let dz = lane.to[1] - lane.from[1];
        let len = dx.hypot(dz).max(1e-4);
        if elapsed >= 0.0 && elapsed <= len / speed {
            let dist = elapsed * speed;
            let u = dist / len;
            let cidx = (seeded_unit(h, slot, 68) * 1000.0) as usize % 6;
            return Some(ActiveCar {
                pos: Vec3::new(lane.from[0] + dx * u, road_y, lane.from[1] + dz * u),
                rot_y: (-dz).atan2(dx),
                wheel_rot: -dist / wheel_r,
                color_idx: cidx,
                is_taxi: cidx == 5,
            });
        }
    }
    None
}

/// Build reusable traffic sedan / taxi geometry (`Na`).
pub struct TrafficGeometries {
    pub body: GeometryBuilder,
    pub cabin: GeometryBuilder,
    pub roof: GeometryBuilder,
    pub taxi_lamp: GeometryBuilder,
    pub headlights: GeometryBuilder,
    pub taillights: GeometryBuilder,
    pub wheel: GeometryBuilder,
    pub shadow_quad: GeometryBuilder,
    pub pool_quad: GeometryBuilder,
}

pub fn build_traffic_geometries() -> TrafficGeometries {
    let mut body = GeometryBuilder::new();
    push_box_sized(&mut body, [3.3, 0.56, 1.46], [0.0, 0.5, 0.0], 0.15, 0.0);

    let mut cabin = GeometryBuilder::new();
    push_box_sized(&mut cabin, [1.92, 0.5, 1.32], [-0.22, 1.02, 0.0], 0.13, 0.0);

    let mut roof = GeometryBuilder::new();
    push_box_sized(&mut roof, [1.78, 0.08, 1.36], [-0.22, 1.3, 0.0], 0.04, 0.0);

    let mut taxi_lamp = GeometryBuilder::new();
    push_box_sized(&mut taxi_lamp, [0.36, 0.14, 0.2], [-0.2, 1.41, 0.0], 0.03, 0.0);

    let mut headlights = GeometryBuilder::new();
    let mut taillights = GeometryBuilder::new();
    for s in [-1.0f32, 1.0] {
        push_box_sized(&mut headlights, [0.06, 0.13, 0.32], [1.64, 0.6, s * 0.48], 0.02, 0.0);
        push_box_sized(&mut taillights, [0.06, 0.12, 0.26], [-1.64, 0.64, s * 0.52], 0.02, 0.0);
    }

    let mut wheel = GeometryBuilder::new();
    let rot = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    crate::machi_upstream::geom3d::push_cylinder(
        &mut wheel,
        0.27,
        0.27,
        0.2,
        14,
        false,
        0.0,
        std::f32::consts::TAU,
        rot,
    );

    let mut shadow_quad = GeometryBuilder::new();
    push_ground_rect(&mut shadow_quad, -1.85, 1.85, -0.95, 0.95, 0.004);

    let mut pool_quad = GeometryBuilder::new();
    push_ground_rect(&mut pool_quad, 3.4 - 1.8, 3.4 + 1.8, -1.2, 1.2, 0.008);

    TrafficGeometries {
        body,
        cabin,
        roof,
        taxi_lamp,
        headlights,
        taillights,
        wheel,
        shadow_quad,
        pool_quad,
    }
}

/// Weather geometry buffers (rain lines, splash quads, drip quads, snow points).
#[derive(Clone, Debug)]
pub struct WeatherBuffers {
    pub rain_seeds: Vec<[f32; 4]>,    // (bx, bz, phase, rand)
    pub splash_seeds: Vec<[f32; 4]>,  // (rx, rz, phase, rand)
    pub drip_data: Vec<[f32; 6]>,     // (x, z, from, to, period, phase)
    pub snow_seeds: Vec<[f32; 4]>,
}

pub fn generate_weather_buffers(drips: &[DripSpec], half: f32) -> WeatherBuffers {
    let mut rng = SeedRng::from_str("machi:weather:particles");
    let mut rain_seeds = Vec::with_capacity(2000);
    for _ in 0..2000 {
        rain_seeds.push([
            rng.range(-(half + 0.6), half + 0.6),
            rng.range(-(half + 0.6), half + 0.6),
            rng.next_f32(),
            rng.next_f32(),
        ]);
    }
    let mut splash_seeds = Vec::with_capacity(560);
    for _ in 0..560 {
        splash_seeds.push([
            rng.next_f32(),
            rng.next_f32(),
            rng.next_f32() * 10.0,
            rng.next_f32(),
        ]);
    }
    let mut snow_seeds = Vec::with_capacity(1400);
    for _ in 0..1400 {
        snow_seeds.push([
            rng.range(-(half + 0.6), half + 0.6),
            rng.range(-(half + 0.6), half + 0.6),
            rng.next_f32(),
            rng.next_f32(),
        ]);
    }
    let drip_data = drips
        .iter()
        .map(|d| [d.x, d.z, d.from, d.to, d.period, d.phase])
        .collect();
    WeatherBuffers {
        rain_seeds,
        splash_seeds,
        drip_data,
        snow_seeds,
    }
}

/// Push helper for adding a static part into a named ToonBatch map.
pub fn add_to_role<'a>(
    map: &'a mut std::collections::BTreeMap<(&'static str, bool, bool), GeometryBuilder>,
    role: &'static str,
    cast_shadow: bool,
    reflect: bool,
) -> &'a mut GeometryBuilder {
    map.entry((role, cast_shadow, reflect)).or_default()
}

pub fn add_plane_face(
    out: &mut GeometryBuilder,
    pos: Vec3,
    rot_y: f32,
    w: f32,
    h: f32,
) {
    let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(rot_y);
    push_plane(out, w, h, m);
}

pub fn push_ac_unit(
    map: &mut std::collections::BTreeMap<(&'static str, bool, bool), GeometryBuilder>,
    fans: &mut Vec<FanSpec>,
    pos: Vec3,
    rot_y: f32,
) {
    let mut local = GeometryBuilder::new();
    push_box_sized(&mut local, [0.82, 0.62, 0.3], [0.0, 0.04, 0.0], 0.04, 0.0);
    let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(rot_y);
    add_to_role(map, "acUnit", true, false).append_transformed(&local, m);

    let mut feet = GeometryBuilder::new();
    push_box_sized(&mut feet, [0.86, 0.04, 0.34], [0.0, 0.0, 0.0], 0.01, 0.0);
    push_box_sized(&mut feet, [0.04, 0.3, 0.04], [0.32, 0.1, -0.14], 0.01, 0.0);
    let mut grille = GeometryBuilder::new();
    let gm = Mat4::from_translation(Vec3::new(-0.12, 0.36, 0.15))
        * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    crate::machi_upstream::geom3d::push_cylinder(
        &mut grille,
        0.22,
        0.22,
        0.02,
        18,
        false,
        0.0,
        std::f32::consts::TAU,
        gm,
    );
    feet.append_transformed(&grille, Mat4::IDENTITY);
    add_to_role(map, "darkMetal", true, false).append_transformed(&feet, m);

    // 3 spinning blades
    let mut blades = GeometryBuilder::new();
    for i in 0..3 {
        let ang = i as f32 * std::f32::consts::TAU / 3.0;
        let bm = Mat4::from_translation(Vec3::new(ang.cos() * 0.09, ang.sin() * 0.09, 0.0))
            * Mat4::from_rotation_z(ang);
        push_rounded_box(&mut blades, 0.18, 0.07, 0.01, 0.004, 1, bm);
    }
    let fan_world = m.transform_point3(Vec3::new(-0.12, 0.36, 0.165));
    fans.push(FanSpec {
        geom: blades,
        pos: fan_world,
        rot_y,
    });
}

pub fn push_bicycle(
    map: &mut std::collections::BTreeMap<(&'static str, bool, bool), GeometryBuilder>,
    pos: Vec3,
    rot_y: f32,
) {
    let m = Mat4::from_translation(pos)
        * Mat4::from_rotation_y(rot_y)
        * Mat4::from_rotation_x(-4.0 * std::f32::consts::PI / 180.0);

    let mut rubber = GeometryBuilder::new();
    let mut metal = GeometryBuilder::new();
    let mut frame = GeometryBuilder::new();

    for wx in [-0.55f32, 0.58f32] {
        let wm = Mat4::from_translation(Vec3::new(wx, 0.36, 0.0));
        crate::machi_upstream::geom3d::push_torus(&mut rubber, 0.33, 0.028, 6, 24, wm);
        crate::machi_upstream::geom3d::push_torus(&mut metal, 0.30, 0.01, 4, 20, wm);
        let hm = wm * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        crate::machi_upstream::geom3d::push_cylinder(
            &mut metal,
            0.03,
            0.03,
            0.09,
            8,
            false,
            0.0,
            std::f32::consts::TAU,
            hm,
        );
        for si in 0..6 {
            let a = si as f32 * std::f32::consts::PI / 6.0;
            let p0 = Vec3::new(wx + a.cos() * 0.3, 0.36 + a.sin() * 0.3, 0.0);
            let p1 = Vec3::new(wx - a.cos() * 0.3, 0.36 - a.sin() * 0.3, 0.0);
            crate::machi_upstream::geom3d::push_segment_tube(&mut metal, p0, p1, 0.004, 3);
        }
    }

    let bb = Vec3::new(-0.05, 0.3, 0.0);
    let st = Vec3::new(-0.25, 0.86, 0.0);
    let ht = Vec3::new(0.42, 0.95, 0.0);
    let dt = Vec3::new(0.48, 0.66, 0.0);
    crate::machi_upstream::geom3d::push_segment_tube(&mut frame, bb, st, 0.022, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut frame, bb, dt, 0.026, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut frame, dt, ht, 0.024, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut frame, bb, Vec3::new(-0.55, 0.36, 0.05), 0.014, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut frame, Vec3::new(-0.22, 0.78, 0.0), Vec3::new(-0.55, 0.36, 0.05), 0.014, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut metal, dt, Vec3::new(0.58, 0.36, 0.0), 0.016, 6);
    push_box_sized(&mut rubber, [0.24, 0.06, 0.13], [st.x - 0.02, st.y, 0.0], 0.025, 0.0);
    crate::machi_upstream::geom3d::push_segment_tube(&mut metal, Vec3::new(ht.x - 0.12, ht.y + 0.08, -0.26), Vec3::new(ht.x - 0.12, ht.y + 0.08, 0.26), 0.014, 6);
    crate::machi_upstream::geom3d::push_segment_tube(&mut metal, ht, Vec3::new(ht.x - 0.1, ht.y + 0.08, 0.0), 0.016, 6);
    push_box_sized(&mut frame, [0.42, 0.09, 0.025], [-0.28, 0.28, 0.07], 0.02, 0.0);
    push_box_sized(&mut metal, [0.38, 0.02, 0.2], [-0.57, 0.72, 0.0], 0.006, 0.0);
    push_box_sized(&mut metal, [0.32, 0.22, 0.3], [0.62, 0.82, 0.0], 0.02, 0.0);
    crate::machi_upstream::geom3d::push_segment_tube(&mut metal, Vec3::new(-0.45, 0.31, 0.04), Vec3::new(-0.30, 0.01, 0.14), 0.01, 5);

    add_to_role(map, "rubber", true, false).append_transformed(&rubber, m);
    add_to_role(map, "metal", true, false).append_transformed(&metal, m);
    add_to_role(map, "bike", true, false).append_transformed(&frame, m);
}

#[allow(dead_code)]
fn _keep_vec3(_v: Vec3) -> usize {
    0
}

pub fn push_box_sized_at(
    out: &mut GeometryBuilder,
    size: [f32; 3],
    base_pos: [f32; 3],
    radius: f32,
    rot_y: f32,
) {
    push_box_sized(out, size, base_pos, radius, rot_y);
}

pub fn push_bounds(
    out: &mut GeometryBuilder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    radius: f32,
) {
    push_box_bounds(out, x0, x1, y0, y1, z0, z1, radius);
}

pub fn push_cyl_at(
    out: &mut GeometryBuilder,
    r_bot: f32,
    r_top: f32,
    h: f32,
    base: [f32; 3],
    segs: u32,
) {
    push_cylinder_at(out, r_bot, r_top, h, base, segs);
}
