//! 1:1 Gas Station + Motel Sign + Box Truck Screen 3D scene from `createMachiRuntime.js` (L10655-12600).

use std::collections::BTreeMap;

use glam::{Mat4, Vec2, Vec3};

use crate::machi_upstream::geom3d::{
    CameraView, GeometryBuilder, push_box_bounds, push_box_sized, push_cylinder,
    push_cylinder_at, push_extruded_poly, push_segment_tube, push_torus,
};
use crate::machi_upstream::palette::SeedRng;
use crate::machi_upstream::scene_common::{
    BuiltMachiStage, CarLane, DripSpec, GlintLight, GlowBatch, LightConeSpec, LightGroupKind,
    LightPoolSpec, RoofBox, ScenePointLight, SteamSourceSpec, TexturedFace, TexturedKind,
    ToonBatch, WetSurface, add_plane_face, add_to_role, build_plinth,
};
use crate::machi_upstream::text_atlas::SignUvRects;

const VA: f32 = std::f32::consts::PI / 180.0;
const ROAD_Y: f32 = 0.0;
const LOT_Y: f32 = 0.02;
const APRON_Y: f32 = 0.10;

const CANOPY_X0: f32 = 1.4;
const CANOPY_X1: f32 = 5.9;
const CANOPY_Z0: f32 = -5.6;
const CANOPY_Z1: f32 = -1.4;
const CANOPY_UNDER: f32 = 3.85;
const CANOPY_TOP: f32 = 4.3;

const TRUCK_REAR: f32 = -5.85;
const TRUCK_FRONT: f32 = 1.1;
const TRUCK_Z0: f32 = -5.7;
const TRUCK_Z1: f32 = -3.6;
const TRUCK_DECK: f32 = 1.0;
const TRUCK_BOX_TOP: f32 = 3.4;
const TRUCK_BOX_FRONT: f32 = -0.7;
const TRUCK_CAB_BACK: f32 = -0.55;
const TRUCK_CAB_TOP: f32 = 2.75;

const MOTEL_X: f32 = -5.25;
const MOTEL_Z: f32 = 1.85;
const MOTEL_H: f32 = 6.4;
const MOTEL_ROT_Y: f32 = 25.0 * VA;

const STALL_XS: [f32; 3] = [-4.75, -2.85, -0.95];
const STALL_Z: f32 = -0.3;

const STALL_CONFIGS: [[&str; 3]; 6] = [
    ["taxi", "sedan", "taxi"],
    ["sedan", "taxi", "taxi"],
    ["taxi", "taxi", "sedan"],
    ["taxi", "empty", "taxi"],
    ["sedan", "taxi", "empty"],
    ["empty", "taxi", "sedan"],
];

pub fn build_station_stage(seed: &str, uvs: &SignUvRects) -> BuiltMachiStage {
    let mut rng = SeedRng::from_str(&format!("station:{seed}"));
    let stalls = STALL_CONFIGS[(rng.next_f32() * 6.0) as usize % 6];
    let _c_idx = [
        (rng.next_f32() * 7.0) as usize,
        (rng.next_f32() * 7.0) as usize,
        (rng.next_f32() * 7.0) as usize,
    ];
    let _p_col = rng.next_f32();
    let _k_col = rng.next_f32();
    let _t_liv = rng.next_f32();
    let pump_car = rng.next_f32() < 0.7;
    let kei_truck = rng.next_f32() < 0.6;
    let sedan_idx: Vec<usize> = stalls.iter().enumerate().filter(|&(_, &s)| s == "sedan").map(|(i, _)| i).collect();
    let hazard_stall = if !sedan_idx.is_empty() && rng.next_f32() < 0.75 {
        Some(sedan_idx[(rng.next_f32() * sedan_idx.len() as f32) as usize % sedan_idx.len()])
    } else {
        None
    };
    let wind_yaw = rng.range(-0.6, 0.6);
    let wind_slant = rng.range(0.06, 0.2);
    let puddle_offset = [rng.range(-40.0, 40.0), rng.range(-40.0, 40.0)];
    let puddle_amount = rng.range(0.45, 0.75);

    let mut toon_batches = Vec::new();
    build_plinth(&mut toon_batches);

    let mut map: BTreeMap<(&'static str, bool, bool), GeometryBuilder> = BTreeMap::new();
    let mut glow_map: BTreeMap<(&'static str, usize, bool), GeometryBuilder> = BTreeMap::new();
    let mut textured_faces = Vec::new();
    let mut drips = Vec::new();

    // Base Road + Concrete Apron + Curbs + Road Paint (`Jl`)
    let half = 6.0f32;
    push_box_bounds(add_to_role(&mut map, "concrete", true, false), 1.202, 5.998, ROAD_Y, APRON_Y - 0.004, -5.998, 0.398, 0.02);
    let curb_z0 = 2.35 - 0.16;
    let mut cx = -half;
    for [gx0, gx1] in [[-1.2f32, 0.8f32], [1.8, 3.6], [half, half]] {
        if gx0 - cx > 0.05 {
            push_box_bounds(add_to_role(&mut map, "curb", true, false), cx, gx0, ROAD_Y, 0.12, curb_z0, 2.35, 0.02);
        }
        cx = gx1;
    }

    let rp = add_to_role(&mut map, "roadPaint", false, false);
    let lane_mid = (3.36 + 4.99) * 0.5;
    let mut dx = -half + 0.3;
    while dx < half - 0.6 {
        push_box_sized(rp, [0.8, 0.006, 0.1], [dx + 0.4, ROAD_Y, lane_mid], 0.0, 0.0);
        dx += 1.4;
    }
    push_box_sized(rp, [half * 2.0, 0.006, 0.08], [0.0, ROAD_Y, 2.57], 0.0, 0.0);
    push_box_sized(rp, [half * 2.0, 0.006, 0.08], [0.0, ROAD_Y, 5.8], 0.0, 0.0);
    let stall_lines = [STALL_XS[0] - 0.95, STALL_XS[0] + 0.95, STALL_XS[1] + 0.95, STALL_XS[2] + 0.95];
    for &slx in &stall_lines {
        push_box_sized(rp, [0.09, 0.006, 3.6], [slx, ROAD_Y, STALL_Z], 0.0, 0.0);
    }
    push_box_sized(rp, [stall_lines[3] - stall_lines[0] + 0.09, 0.006, 0.09], [(stall_lines[0] + stall_lines[3]) * 0.5, ROAD_Y, STALL_Z - 1.8], 0.0, 0.0);
    for &sx in &STALL_XS {
        push_box_sized(add_to_role(&mut map, "curb", true, false), [0.9, 0.1, 0.16], [sx, ROAD_Y, STALL_Z - 1.35], 0.03, 0.0);
    }
    push_cylinder_at(add_to_role(&mut map, "darkMetal", false, false), 0.34, 0.34, 0.02, [-2.6, ROAD_Y, lane_mid + 0.4], 24);

    let wet_surfaces = vec![
        WetSurface { x0: -half, x1: half, z0: -half, z1: half, y: ROAD_Y + 0.002, puddle_bias: 0.0 },
        WetSurface { x0: 1.2, x1: 6.0, z0: -6.0, z1: 0.4, y: APRON_Y + 0.002, puddle_bias: 0.06 },
    ];

    // Canopy (`Yl`)
    push_box_bounds(add_to_role(&mut map, "canopyUnder", true, false), CANOPY_X0, CANOPY_X1, CANOPY_UNDER, CANOPY_TOP - 0.06, CANOPY_Z0, CANOPY_Z1, 0.04);
    push_box_bounds(add_to_role(&mut map, "canopyTop", true, false), CANOPY_X0 - 0.04, CANOPY_X1 + 0.04, CANOPY_TOP - 0.08, CANOPY_TOP, CANOPY_Z0 - 0.04, CANOPY_Z1 + 0.04, 0.03);
    for (role, y0, y1, out) in [
        ("brand0", CANOPY_UNDER - 0.02, CANOPY_UNDER + 0.14, 0.03f32),
        ("brand2", CANOPY_UNDER + 0.16, CANOPY_UNDER + 0.21, 0.032),
    ] {
        let br = add_to_role(&mut map, role, true, false);
        push_box_bounds(br, CANOPY_X0 - out, CANOPY_X1 + out, y0, y1, CANOPY_Z1 - 0.02, CANOPY_Z1 + out, 0.01);
        push_box_bounds(br, CANOPY_X0 - out, CANOPY_X1 + out, y0, y1, CANOPY_Z0 - out, CANOPY_Z0 + 0.02, 0.01);
        push_box_bounds(br, CANOPY_X1 - 0.02, CANOPY_X1 + out, y0, y1, CANOPY_Z0 - out, CANOPY_Z1 + out, 0.01);
        push_box_bounds(br, CANOPY_X0 - out, CANOPY_X0 + 0.02, y0, y1, CANOPY_Z0 - out, CANOPY_Z1 + out, 0.01);
    }
    for (col_x, col_z) in [(2.05f32, -2.1f32), (5.25, -2.1), (2.05, -4.9), (5.25, -4.9)] {
        push_box_sized(add_to_role(&mut map, "canopyColumn", true, false), [0.32, CANOPY_UNDER - APRON_Y, 0.32], [col_x, APRON_Y, col_z], 0.03, 0.0);
        push_box_sized(add_to_role(&mut map, "brand0", true, false), [0.34, 0.5, 0.34], [col_x, 1.4, col_z], 0.03, 0.0);
        push_box_sized(add_to_role(&mut map, "caution", true, false), [0.5, 0.42, 0.5], [col_x, APRON_Y, col_z], 0.05, 0.0);
    }
    let can_gl = glow_map.entry(("canopyLight", 0, false)).or_default();
    for r in 0..2 {
        for c in 0..3 {
            let lx = CANOPY_X0 + 0.85 + c as f32 * ((CANOPY_X1 - CANOPY_X0 - 1.7) * 0.5);
            let lz = CANOPY_Z0 + 1.2 + r as f32 * (CANOPY_Z1 - CANOPY_Z0 - 2.4);
            let cm = Mat4::from_translation(Vec3::new(lx, CANOPY_UNDER - 0.005, lz)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
            push_cylinder(can_gl, 0.35, 0.35, 0.01, 8, false, 0.0, std::f32::consts::TAU, cm);
        }
    }
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new((CANOPY_X0 + CANOPY_X1) * 0.5, CANOPY_TOP - 0.2, CANOPY_Z1 + 0.035),
        rot_y: 0.0,
        lean_x: 0.0,
        width: 2.3,
        height: 0.34,
        uv_rect: uvs.fascia,
        role: "canopySign",
        beat_group: 1,
        level: 0.82,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new(CANOPY_X1 + 0.035, CANOPY_TOP - 0.2, (CANOPY_Z0 + CANOPY_Z1) * 0.5),
        rot_y: std::f32::consts::FRAC_PI_2,
        lean_x: 0.0,
        width: 2.3,
        height: 0.34,
        uv_rect: uvs.fascia,
        role: "canopySign",
        beat_group: 1,
        level: 0.82,
        reflect: true,
    });

    // Fuel Islands & 4 Pumps (`Xl`)
    let isl_base = APRON_Y + 0.16;
    for iz in [-4.35f32, -2.75f32] {
        push_box_bounds(add_to_role(&mut map, "concrete", true, false), 2.45, 4.85, APRON_Y, isl_base, iz - 0.25, iz + 0.25, 0.05);
        for bx in [2.57f32, 4.73] {
            push_cylinder_at(add_to_role(&mut map, "caution", true, false), 0.06, 0.06, 0.75, [bx, isl_base, iz], 10);
        }
        for px in [3.05f32, 4.25] {
            push_box_sized(add_to_role(&mut map, "pumpBody", true, false), [0.55, 1.45, 0.36], [px, isl_base, iz], 0.05, 0.0);
            push_box_sized(add_to_role(&mut map, "brand0", true, false), [0.58, 0.24, 0.39], [px, isl_base + 1.45, iz], 0.04, 0.0);
            for side in [-1.0f32, 1.0] {
                add_plane_face(glow_map.entry(("vendingLight", 0, false)).or_default(), Vec3::new(px, isl_base + 1.05, iz + side * 0.185), if side < 0.0 { std::f32::consts::PI } else { 0.0 }, 0.34, 0.2);
                let noz = Vec3::new(px + side * 0.3, isl_base + 0.8, iz);
                let dm = add_to_role(&mut map, "darkMetal", true, false);
                push_box_sized(dm, [0.08, 0.2, 0.12], [noz.x, noz.y - 0.1, noz.z], 0.02, 0.0);
                let hose_a = Vec3::new(px + side * 0.2, isl_base + 1.3, iz);
                let hose_b = Vec3::new(px + side * 0.42, isl_base + 0.35, iz + 0.05);
                push_segment_tube(dm, hose_a, hose_b, 0.025, 6);
                push_segment_tube(dm, hose_b, noz, 0.025, 6);
            }
        }
    }

    // Price Pylon (`Zl`)
    let py_rot = jl_azimuth() * 0.6;
    let pym = Mat4::from_translation(Vec3::new(5.35, 0.0, 1.75)) * Mat4::from_rotation_y(py_rot);
    let mut py_dk = GeometryBuilder::new();
    push_box_sized(&mut py_dk, [0.1, 1.0, 0.14], [-0.3, ROAD_Y, 0.0], 0.02, 0.0);
    push_box_sized(&mut py_dk, [0.1, 1.0, 0.14], [0.3, ROAD_Y, 0.0], 0.02, 0.0);
    add_to_role(&mut map, "darkMetal", true, false).append_transformed(&py_dk, pym);
    let mut py_box = GeometryBuilder::new();
    push_box_sized(&mut py_box, [1.0, 3.2, 0.22], [0.0, 0.9, 0.0], 0.05, 0.0);
    add_to_role(&mut map, "canopyFascia", true, false).append_transformed(&py_box, pym);
    let mut py_cap = GeometryBuilder::new();
    push_box_sized(&mut py_cap, [1.04, 0.08, 0.26], [0.0, 4.08, 0.0], 0.02, 0.0);
    add_to_role(&mut map, "brand0", true, false).append_transformed(&py_cap, pym);
    let mut py_foot = GeometryBuilder::new();
    push_box_sized(&mut py_foot, [1.2, 0.16, 0.5], [0.0, ROAD_Y, 0.0], 0.03, 0.0);
    add_to_role(&mut map, "concrete", true, false).append_transformed(&py_foot, pym);
    for side in [1.0f32, -1.0] {
        let p_world = pym.transform_point3(Vec3::new(0.0, 2.5, side * 0.115));
        textured_faces.push(TexturedFace {
            kind: TexturedKind::StationPylon,
            pos: p_world,
            rot_y: py_rot + if side > 0.0 { 0.0 } else { std::f32::consts::PI },
            lean_x: 0.0,
            width: 0.92,
            height: 3.1,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            role: "pylon",
            beat_group: 2,
            level: 0.92,
            reflect: true,
        });
    }

    // Motel Neon Sign + Animated Bulbs (`Ql`)
    let mm = Mat4::from_translation(Vec3::new(MOTEL_X, 0.0, MOTEL_Z)) * Mat4::from_rotation_y(MOTEL_ROT_Y);
    let mut mp = GeometryBuilder::new();
    push_cylinder_at(&mut mp, 0.11, 0.09, MOTEL_H, [0.0, ROAD_Y, 0.0], 12);
    add_to_role(&mut map, "motelPole", true, false).append_transformed(&mp, mm);
    let mut mf = GeometryBuilder::new();
    push_cylinder_at(&mut mf, 0.3, 0.3, 0.2, [0.0, ROAD_Y, 0.0], 12);
    add_to_role(&mut map, "concrete", true, false).append_transformed(&mf, mm);
    let mut mback = GeometryBuilder::new();
    let ty0 = MOTEL_H - 2.55;
    push_box_sized(&mut mback, [0.86, 2.5, 0.26], [0.38, ty0, 0.0], 0.06, 0.0);
    let ny0 = ty0 - 0.85;
    push_box_sized(&mut mback, [2.1, 0.62, 0.26], [0.55, ny0, 0.0], 0.05, 0.0);
    let vy0 = ny0 - 0.5;
    push_box_sized(&mut mback, [1.3, 0.34, 0.24], [0.7, vy0, 0.0], 0.04, 0.0);
    add_to_role(&mut map, "motelBack", true, true).append_transformed(&mback, mm);

    let mut mtrim = GeometryBuilder::new();
    push_box_sized(&mut mtrim, [0.92, 0.04, 0.3], [0.38, ty0 + 2.5, 0.0], 0.01, 0.0);
    push_box_sized(&mut mtrim, [0.92, 0.04, 0.3], [0.38, ty0 - 0.04, 0.0], 0.01, 0.0);
    glow_map.entry(("neon", 0, true)).or_default().append_transformed(&mtrim, mm);

    let lx_edge = 0.38 + 0.43;
    let au = ty0 + 2.5 * 0.78;
    let ad = ny0 + 0.62 + 0.28;
    let arrow_pts = vec![
        Vec2::new(lx_edge, au),
        Vec2::new(lx_edge + 0.85, au),
        Vec2::new(lx_edge + 0.85, ad),
        Vec2::new(lx_edge + 1.12, ad),
        Vec2::new(lx_edge + 0.65, ny0 + 0.62 + 0.02),
        Vec2::new(lx_edge + 0.18, ad),
        Vec2::new(lx_edge + 0.45, ad),
        Vec2::new(lx_edge + 0.45, au - 0.4),
        Vec2::new(lx_edge, au - 0.4),
    ];
    let mut arrow_g = GeometryBuilder::new();
    push_extruded_poly(&mut arrow_g, &arrow_pts, 0.12, 0.0, Mat4::from_translation(Vec3::new(0.0, 0.0, -0.06)));
    add_to_role(&mut map, "brand0", true, true).append_transformed(&arrow_g, mm);

    let mut bulbs = Vec::new();
    for i in 0..arrow_pts.len() {
        let p0 = arrow_pts[i];
        let p1 = arrow_pts[(i + 1) % arrow_pts.len()];
        let segs = (p0.distance(p1) / 0.16).round().max(1.0) as usize;
        for s in 0..segs {
            let p = p0.lerp(p1, s as f32 / segs as f32);
            bulbs.push(mm.transform_point3(Vec3::new(p.x, p.y, 0.075)));
        }
    }

    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: mm.transform_point3(Vec3::new(0.38, ty0 + 1.25, 0.135)),
        rot_y: MOTEL_ROT_Y,
        lean_x: 0.0,
        width: 0.74,
        height: 2.38,
        uv_rect: uvs.motel_tall,
        role: "motelTall",
        beat_group: 0,
        level: 1.15,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: mm.transform_point3(Vec3::new(0.55, ny0 + 0.31, 0.135)),
        rot_y: MOTEL_ROT_Y,
        lean_x: 0.0,
        width: 2.0,
        height: 0.52,
        uv_rect: uvs.motel_name,
        role: "motelName",
        beat_group: 1,
        level: 1.1,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::StationVacancy,
        pos: mm.transform_point3(Vec3::new(0.7, vy0 + 0.17, 0.125)),
        rot_y: MOTEL_ROT_Y,
        lean_x: 0.0,
        width: 1.22,
        height: 0.28,
        uv_rect: uvs.motel_vac_no,
        role: "motelVacancy",
        beat_group: 2,
        level: 1.1,
        reflect: true,
    });

    // Lot Lamp (`$l`)
    let (llx, llz, llh, llarm) = (0.9f32, 1.85f32, 5.0f32, 1.2f32);
    push_cylinder_at(add_to_role(&mut map, "pole", true, false), 0.085, 0.06, llh, [llx, ROAD_Y, llz], 10);
    push_cylinder_at(add_to_role(&mut map, "darkMetal", true, false), 0.13, 0.13, 0.3, [llx, ROAD_Y, llz], 10);
    push_segment_tube(add_to_role(&mut map, "pole", true, false), Vec3::new(llx, llh - 0.15, llz), Vec3::new(llx - llarm, llh + 0.05, llz - 0.4), 0.04, 8);
    let lhead = Vec3::new(llx - llarm - 0.1, llh - 0.06, llz - 0.45);
    push_box_sized(add_to_role(&mut map, "darkMetal", true, false), [0.6, 0.1, 0.3], [lhead.x, llh - 0.04, lhead.z], 0.04, 0.3);
    add_plane_face(glow_map.entry(("streetLight", 0, false)).or_default(), Vec3::new(lhead.x, llh - 0.045, lhead.z), 0.3, 0.5, 0.22);

    // Box Truck (`au`) + Truck Lyric Screen (`Sl`)
    let tr_mid_z = (TRUCK_Z0 + TRUCK_Z1) * 0.5;
    push_box_bounds(add_to_role(&mut map, "truckBox", true, true), TRUCK_REAR, TRUCK_BOX_FRONT, TRUCK_DECK, TRUCK_BOX_TOP, TRUCK_Z0, TRUCK_Z1, 0.07);
    let marker_g = glow_map.entry(("marker", 0, true)).or_default();
    let mu = (TRUCK_BOX_FRONT - TRUCK_REAR - 0.4) / 7.0;
    for mi in 0..=7 {
        let mx = TRUCK_REAR + 0.2 + mi as f32 * mu;
        push_box_sized(marker_g, [0.1, 0.05, 0.03], [mx, TRUCK_BOX_TOP - 0.05, TRUCK_Z1 + 0.02], 0.01, 0.0);
        push_box_sized(marker_g, [0.1, 0.05, 0.03], [mx, TRUCK_DECK + 0.02, TRUCK_Z1 + 0.02], 0.01, 0.0);
    }
    push_box_bounds(add_to_role(&mut map, "truckCab", true, true), TRUCK_CAB_BACK, TRUCK_FRONT, 0.75, TRUCK_CAB_TOP, TRUCK_Z0 + 0.05, TRUCK_Z1 - 0.05, 0.12);
    push_box_bounds(add_to_role(&mut map, "carGlass", true, false), TRUCK_FRONT - 0.03, TRUCK_FRONT + 0.005, 1.55, TRUCK_CAB_TOP - 0.25, TRUCK_Z0 + 0.18, TRUCK_Z1 - 0.18, 0.03);
    let dm = add_to_role(&mut map, "darkMetal", true, true);
    push_box_bounds(dm, TRUCK_REAR + 0.1, TRUCK_FRONT - 0.2, 0.55, TRUCK_DECK, tr_mid_z - 0.7, tr_mid_z + 0.7, 0.04);
    push_box_bounds(dm, TRUCK_REAR + 0.12, TRUCK_BOX_FRONT - 0.12, TRUCK_DECK + 0.14, TRUCK_BOX_TOP - 0.08, TRUCK_Z1 - 0.02, TRUCK_Z1 + 0.02, 0.02);
    push_box_bounds(dm, TRUCK_FRONT - 0.05, TRUCK_FRONT + 0.06, TRUCK_CAB_TOP - 0.2, TRUCK_CAB_TOP - 0.12, TRUCK_Z0 + 0.1, TRUCK_Z1 - 0.1, 0.02);
    push_box_bounds(dm, TRUCK_FRONT - 0.1, TRUCK_FRONT + 0.08, 0.45, 0.85, TRUCK_Z0 + 0.04, TRUCK_Z1 - 0.04, 0.04);
    for hz in [TRUCK_Z0 + 0.32, TRUCK_Z1 - 0.32] {
        push_box_sized(glow_map.entry(("streetLight", 0, true)).or_default(), [0.04, 0.14, 0.3], [TRUCK_FRONT + 0.085, 0.86, hz], 0.02, 0.0);
    }
    let stack = Vec3::new(TRUCK_CAB_BACK - 0.1, TRUCK_CAB_TOP + 0.35, TRUCK_Z1 - 0.18);
    push_cylinder_at(add_to_role(&mut map, "metal", true, false), 0.07, 0.07, stack.y - 1.0, [stack.x, 1.0, stack.z], 10);
    for tx in [TRUCK_REAR + 0.95, TRUCK_REAR + 1.95, TRUCK_FRONT - 0.9] {
        for side in [-1.0f32, 1.0] {
            let wm = Mat4::from_translation(Vec3::new(tx, 0.45, tr_mid_z + side * 0.83)) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
            push_cylinder(add_to_role(&mut map, "rubber", true, false), 0.45, 0.45, 0.32, 14, false, 0.0, std::f32::consts::TAU, wm);
        }
    }

    let screen_pos = Vec3::new(
        (TRUCK_REAR + TRUCK_BOX_FRONT) * 0.5,
        (TRUCK_DECK + 0.22 + TRUCK_BOX_TOP - 0.16) * 0.5,
        TRUCK_Z1 + 0.03,
    );
    let screen_w = TRUCK_BOX_FRONT - TRUCK_REAR - 0.36;
    let screen_h = (TRUCK_BOX_TOP - 0.16) - (TRUCK_DECK + 0.22);
    textured_faces.push(TexturedFace {
        kind: TexturedKind::LyricScreen,
        pos: screen_pos,
        rot_y: 0.0,
        lean_x: 0.0,
        width: screen_w,
        height: screen_h,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "lyricScreen",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });

    // Helper for parked vehicles (`iu`: taxi, sedan, kei)
    let mut ticker_count = 0usize;
    let mut push_parked = |kind: &str, color_role: &'static str, pos: Vec3, rot_y: f32, hazard: bool| {
        let cm = Mat4::from_translation(pos) * Mat4::from_rotation_y(rot_y);
        let len = if kind == "kei" { 3.0f32 } else { 3.2f32 };
        let w = if kind == "kei" { 1.36f32 } else { 1.42f32 };
        let hl = len * 0.5;
        let mut cb = GeometryBuilder::new();
        let mut cg = GeometryBuilder::new();
        let mut cdm = GeometryBuilder::new();
        let mut crub = GeometryBuilder::new();
        let mut ctrim = GeometryBuilder::new();
        let mut c_haz = GeometryBuilder::new();

        if kind == "kei" {
            push_box_bounds(&mut cb, -w * 0.5, w * 0.5, 0.3, 0.72, -hl, hl, 0.06);
            push_box_bounds(&mut cb, -w * 0.5 + 0.02, w * 0.5 - 0.02, 0.72, 1.42, hl - 1.05, hl, 0.1);
            push_box_bounds(&mut cg, -w * 0.5 + 0.06, w * 0.5 - 0.06, 0.95, 1.36, hl - 0.06, hl + 0.005, 0.03);
        } else {
            push_box_bounds(&mut cb, -w * 0.5, w * 0.5, 0.25, 0.8, -hl, hl, 0.14);
            push_box_bounds(&mut cg, -w * 0.5 + 0.07, w * 0.5 - 0.07, 0.78, 1.3, -hl * 0.62, hl * 0.42, 0.12);
            push_box_bounds(&mut cb, -w * 0.5 + 0.08, w * 0.5 - 0.08, 1.27, 1.35, -hl * 0.55, hl * 0.32, 0.04);
            if kind == "taxi" {
                push_box_bounds(&mut cdm, -0.5, 0.5, 1.35, 1.4, -0.2, 0.12, 0.01);
                push_box_bounds(&mut ctrim, -0.6, 0.6, 1.4, 1.78, -0.18, 0.1, 0.04);
                let ap = cm.transform_point3(Vec3::new(0.0, 1.59, 0.106));
                textured_faces.push(TexturedFace {
                    kind: TexturedKind::LedTicker,
                    pos: ap,
                    rot_y,
                    lean_x: 0.0,
                    width: 1.08,
                    height: 0.32,
                    uv_rect: [0.0, 0.0, 1.0, 1.0],
                    role: if ticker_count == 0 { "ticker" } else { "taxiIdle" },
                    beat_group: 0,
                    level: 1.0,
                    reflect: true,
                });
                ticker_count += 1;
            }
        }
        push_box_bounds(&mut cdm, -w * 0.5 + 0.04, w * 0.5 - 0.04, 0.22, 0.38, hl - 0.04, hl + 0.04, 0.03);
        push_box_bounds(&mut cdm, -w * 0.5 + 0.04, w * 0.5 - 0.04, 0.22, 0.38, -hl - 0.04, -hl + 0.04, 0.03);
        for side in [-1.0f32, 1.0] {
            push_box_sized(&mut c_haz, [0.1, 0.06, 0.03], [side * (w * 0.5 - 0.06), 0.5, hl + 0.012], 0.01, 0.0);
            push_box_sized(&mut c_haz, [0.1, 0.06, 0.03], [side * (w * 0.5 - 0.06), 0.5, -hl - 0.012], 0.01, 0.0);
        }
        let woff = hl - if kind == "kei" { 0.5 } else { 0.62 };
        for (wx, wz) in [(-1.0f32, woff), (1.0, woff), (-1.0, -woff), (1.0, -woff)] {
            let wm = Mat4::from_translation(Vec3::new(wx * (w * 0.5 - 0.085), 0.27, wz)) * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
            push_cylinder(&mut crub, 0.27, 0.27, 0.2, 12, false, 0.0, std::f32::consts::TAU, wm);
        }
        add_to_role(&mut map, color_role, true, false).append_transformed(&cb, cm);
        add_to_role(&mut map, "carGlass", true, false).append_transformed(&cg, cm);
        add_to_role(&mut map, "darkMetal", true, false).append_transformed(&cdm, cm);
        add_to_role(&mut map, "rubber", true, false).append_transformed(&crub, cm);
        add_to_role(&mut map, "taxiTrim", true, false).append_transformed(&ctrim, cm);
        if hazard {
            glow_map.entry(("caution", 2, true)).or_default().append_transformed(&c_haz, cm);
        } else {
            glow_map.entry(("marker", 0, false)).or_default().append_transformed(&c_haz, cm);
        }
    };

    let sedan_roles = ["car0", "car1", "car2"];
    for (si, &skind) in stalls.iter().enumerate() {
        if skind == "empty" {
            continue;
        }
        let role = if skind == "taxi" { "taxiBody" } else { sedan_roles[si] };
        push_parked(skind, role, Vec3::new(STALL_XS[si], ROAD_Y, STALL_Z + 0.15), 0.0, hazard_stall == Some(si));
    }
    if pump_car {
        push_parked("sedan", "carPump", Vec3::new(3.65, APRON_Y, -0.95), -std::f32::consts::FRAC_PI_2, false);
    }
    if kei_truck {
        push_parked("kei", "carKei", Vec3::new(3.1, APRON_Y, 1.1), std::f32::consts::FRAC_PI_2 + 0.08, false);
    }

    // Station Props: Air Pump, Tires, Bins, Oil Rack, 3 Nobori Flags (`eu`)
    push_box_sized(add_to_role(&mut map, "brand2", true, false), [0.36, 1.1, 0.3], [1.6, APRON_Y, -0.75], 0.04, 0.0);
    for ti in 0..4 {
        let tm = Mat4::from_translation(Vec3::new(5.6, APRON_Y + 0.11 + ti as f32 * 0.21, -2.9)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        push_torus(add_to_role(&mut map, "rubber", true, false), 0.26, 0.11, 8, 16, tm);
    }
    for (bi, &bz) in [-1.2f32, -1.57].iter().enumerate() {
        push_box_sized(add_to_role(&mut map, if bi == 0 { "brand0" } else { "brand2" }, true, false), [0.34, 0.78, 0.34], [1.6, APRON_Y, bz], 0.03, 0.0);
    }
    push_box_sized(add_to_role(&mut map, "canopyColumn", true, false), [0.9, 1.0, 0.32], [5.3, APRON_Y, -5.55], 0.03, 0.0);
    let prod_roles = ["product0", "product1", "product2", "product3", "product4", "product5"];
    for ni in 0..6 {
        push_box_sized(add_to_role(&mut map, prod_roles[ni], true, false), [0.1, 0.18, 0.08], [4.95 + (ni % 3) as f32 * 0.32, APRON_Y + 1.0, -5.42], 0.01, 0.0);
    }
    for (fi, &(fx, fz, fy)) in [(1.45f32, 1.75f32, ROAD_Y), (2.25, 1.75, ROAD_Y), (3.95, 1.75, ROAD_Y)].iter().enumerate() {
        let frot: f32 = 0.2;
        push_cylinder_at(add_to_role(&mut map, "white", true, false), 0.018, 0.022, 2.24, [fx, fy, fz], 6);
        push_cylinder_at(add_to_role(&mut map, "darkMetal", true, false), 0.14, 0.16, 0.12, [fx, fy, fz], 10);
        let uv_r = match fi { 0 => uvs.flag0, 1 => uvs.flag1, _ => uvs.flag2 };
        textured_faces.push(TexturedFace {
            kind: TexturedKind::NoboriFlag(fi),
            pos: Vec3::new(fx + frot.cos() * 0.23, fy + 0.62 + 0.75, fz - frot.sin() * 0.23),
            rot_y: frot,
            lean_x: 0.0,
            width: 0.46,
            height: 1.5,
            uv_rect: uv_r,
            role: "nobori",
            beat_group: 0,
            level: 1.0,
            reflect: false,
        });
    }

    // Drips along canopy & truck
    let mut cx_d = CANOPY_X0 + 0.2;
    while cx_d < CANOPY_X1 {
        drips.push(DripSpec { x: cx_d, z: CANOPY_Z1 + 0.05, from: CANOPY_UNDER - 0.02, to: APRON_Y, period: 1.2 + rng.next_f32() * 1.4, phase: rng.next_f32() });
        cx_d += 0.55;
    }

    for ((role, cast_shadow, reflect), geom) in map {
        if !geom.vertices.is_empty() {
            toon_batches.push(ToonBatch { role, geom, cast_shadow, reflect });
        }
    }
    let mut glow_batches = Vec::new();
    for ((role, beat_group, reflect), geom) in glow_map {
        if !geom.vertices.is_empty() {
            glow_batches.push(GlowBatch { role, geom, beat_group, reflect });
        }
    }

    let c_mid_x = (CANOPY_X0 + CANOPY_X1) * 0.5;
    let c_mid_z = (CANOPY_Z0 + CANOPY_Z1) * 0.5;
    let lights = vec![
        ScenePointLight { pos: Vec3::new(CANOPY_X0 + 1.3, CANOPY_UNDER - 0.06, c_mid_z), dir: (Vec3::new(CANOPY_X0 + 1.3, 0.0, c_mid_z + 0.4) - Vec3::new(CANOPY_X0 + 1.3, CANOPY_UNDER - 0.06, c_mid_z)).normalize(), cos_cut: 1.15f32.cos(), penumbra: 0.7, distance: 9.0, key: "canopyLight", base_intensity: 16.0, kind: LightGroupKind::Canopy },
        ScenePointLight { pos: Vec3::new(CANOPY_X1 - 1.3, CANOPY_UNDER - 0.06, c_mid_z), dir: (Vec3::new(CANOPY_X1 - 1.3, 0.0, c_mid_z + 0.4) - Vec3::new(CANOPY_X1 - 1.3, CANOPY_UNDER - 0.06, c_mid_z)).normalize(), cos_cut: 1.15f32.cos(), penumbra: 0.7, distance: 9.0, key: "canopyLight", base_intensity: 16.0, kind: LightGroupKind::Canopy },
        ScenePointLight { pos: lhead, dir: (Vec3::new(lhead.x - 0.4, 0.0, lhead.z - 0.6) - lhead).normalize(), cos_cut: 0.9f32.cos(), penumbra: 0.6, distance: 9.0, key: "streetLight", base_intensity: 24.0, kind: LightGroupKind::Street },
        ScenePointLight { pos: mm.transform_point3(Vec3::new(0.8, ty0 + 0.5, 0.6)), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 5.0, key: "neon", base_intensity: 3.0, kind: LightGroupKind::Neon },
        ScenePointLight { pos: Vec3::new(screen_pos.x, screen_pos.y - 0.4, screen_pos.z + 1.4), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 5.5, key: "boardLit", base_intensity: 2.4, kind: LightGroupKind::Screen },
    ];

    let light_pools = vec![
        LightPoolSpec { pos: Vec3::new(c_mid_x, APRON_Y + 0.016, c_mid_z), size: [CANOPY_X1 - CANOPY_X0 + 1.2, CANOPY_Z1 - CANOPY_Z0 + 1.4], rot_y: 0.0, key: "canopyLight", level: 0.34, round: true, is_street: false, is_interior: false },
        LightPoolSpec { pos: Vec3::new(lhead.x - 0.4, ROAD_Y + 0.016, lhead.z - 0.6), size: [3.4, 3.4], rot_y: 0.0, key: "streetLight", level: 0.50, round: true, is_street: true, is_interior: false },
        LightPoolSpec { pos: Vec3::new(screen_pos.x, ROAD_Y + 0.016, screen_pos.z + 1.5), size: [5.2, 2.6], rot_y: 0.0, key: "boardLit", level: 0.16, round: true, is_street: false, is_interior: false },
    ];

    let light_cones = vec![
        LightConeSpec { apex: lhead, target: Vec3::new(lhead.x - 0.4, ROAD_Y, lhead.z - 0.6), radius: 1.45, gain: 1.0, color_key: "streetLight" },
        LightConeSpec { apex: Vec3::new(c_mid_x, CANOPY_UNDER - 0.05, c_mid_z), target: Vec3::new(c_mid_x, APRON_Y, c_mid_z), radius: 2.6, gain: 0.7, color_key: "canopyLight" },
    ];

    let steam_sources = vec![
        SteamSourceSpec { pos: stack, puffs: 6, period: 2.2, size: 0.55 },
        SteamSourceSpec { pos: Vec3::new(-2.6, ROAD_Y + 0.02, lane_mid + 0.4), puffs: 6, period: 4.4, size: 0.9 },
    ];

    let mut framing_points = Vec::new();
    for x in [-half, half] {
        for z in [-half, half] {
            framing_points.push(Vec3::new(x, 0.0, z));
            if z < 0.0 || x < 0.0 {
                framing_points.push(Vec3::new(x, -0.6, z));
            }
        }
    }
    framing_points.extend([
        Vec3::new(CANOPY_X0, CANOPY_TOP, CANOPY_Z0),
        Vec3::new(CANOPY_X1, CANOPY_TOP, CANOPY_Z0),
        Vec3::new(CANOPY_X1, CANOPY_TOP, CANOPY_Z1),
        Vec3::new(MOTEL_X, MOTEL_H + 0.2, MOTEL_Z),
        Vec3::new(-5.9, 3.5, -5.7),
        Vec3::new(1.1, 3.5, -5.7),
    ]);

    BuiltMachiStage {
        framing_points,
        default_view: CameraView { azimuth: 25.0 * VA, elevation: 30.0 * VA, zoom: 1.48 },
        focus_point: screen_pos,
        reflection_plane_y: ROAD_Y,
        toon_batches,
        glass_batch: GeometryBuilder::new(),
        instanced_batches: Vec::new(),
        glow_batches,
        wet_surfaces,
        textured_faces,
        doors: Vec::new(),
        fans: Vec::new(),
        bulbs,
        lights,
        light_pools,
        light_cones,
        steam_sources,
        roofs: vec![
            RoofBox { x0: CANOPY_X0 - 0.04, z0: CANOPY_Z0 - 0.04, x1: CANOPY_X1 + 0.04, z1: CANOPY_Z1 + 0.04, y: CANOPY_TOP },
            RoofBox { x0: TRUCK_REAR, z0: TRUCK_Z0, x1: TRUCK_FRONT, z1: TRUCK_Z1, y: TRUCK_BOX_TOP },
        ],
        drips,
        glints: [
            GlintLight { pos: Vec3::new(c_mid_x, 2.5, c_mid_z), radius: 2.8 },
            GlintLight { pos: Vec3::new(lhead.x - 0.4, 2.4, lhead.z - 0.6), radius: 1.8 },
            GlintLight { pos: Vec3::new(screen_pos.x, 1.9, screen_pos.z + 1.4), radius: 2.4 },
        ],
        puddle_offset,
        puddle_amount,
        wind_yaw,
        wind_slant,
        traffic_lanes: vec![
            CarLane { from: [-8.0, 3.36], to: [8.0, 3.36] },
            CarLane { from: [8.0, 4.99], to: [-8.0, 4.99] },
        ],
        traffic_road_y: ROAD_Y,
        glow_a: [c_mid_x, 0.0, c_mid_z, 3.8],
        glow_b: [lhead.x, 0.0, lhead.z, 2.6],
        glow_a_key: "canopyLight",
        glow_b_key: "streetLight",
        half_extent: 6.0,
        ground_y: ROAD_Y,
        led_fallback_title: "MACHI",
        door_events: Vec::new(),
        door_interval: 30.0,
        door_phase: 0.0,
        fan_speed: 2.0,
        has_traffic: true,
        hazard_active_in_seed: hazard_stall.is_some(),
    }
}

fn jl_azimuth() -> f32 {
    25.0 * VA
}
