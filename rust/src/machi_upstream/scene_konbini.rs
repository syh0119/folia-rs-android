//! 1:1 Konbini (Convenience Store) 3D diorama scene builder from `createMachiRuntime.js` (L4341-7662).

use std::collections::BTreeMap;

use glam::{Mat4, Vec2, Vec3};

use crate::lyrics::LyricLine;
use crate::machi_upstream::geom3d::{
    CameraView, GeometryBuilder, push_box_bounds, push_box_sized, push_catenary_wire,
    push_cylinder, push_cylinder_at, push_extruded_poly, push_plane, push_rounded_box,
    push_segment_tube, push_torus,
};
use crate::machi_upstream::palette::{SeedRng, is_chorus_line};
use crate::machi_upstream::scene_common::{
    BuiltMachiStage, CarLane, ColoredBoxInstance, DoorPanelSpec, DripSpec, GlintLight,
    GlowBatch, InstancedBatch, LightConeSpec, LightGroupKind, LightPoolSpec, RoofBox,
    ScenePointLight, SteamSourceSpec, TexturedFace, TexturedKind, ToonBatch, WetSurface,
    add_plane_face, add_to_role, build_plinth, push_ac_unit, push_bicycle,
};
use crate::machi_upstream::text_atlas::SignUvRects;

const VA: f32 = std::f32::consts::PI / 180.0;
const ROAD_Y: f32 = 0.0;
const LOT_Y: f32 = 0.12;
const FLOOR_Y: f32 = 0.16;
const INNER_CURB: f32 = 2.2;
const OUTER_CURB: f32 = 5.5;
const CURB_W: f32 = 0.16;

const BX0: f32 = -5.4;
const BX1: f32 = 0.8;
const BZ0: f32 = -5.4;
const BZ1: f32 = 0.4;
const BWALL: f32 = 0.18;
const BWALL_H: f32 = 3.2;
const BROOF_TOP: f32 = 3.42;
const BPARAPET_TOP: f32 = 3.62;
const BOVERHANG: f32 = 0.12;
const BRIGHT_GLASS_END: f32 = -2.6;
const BFRONT_PILLAR_END: f32 = -4.6;
const BGLASS_BOT: f32 = 0.24;
const BGLASS_TOP: f32 = 2.5;

const DX0: f32 = -1.3;
const DX1: f32 = 0.5;
const DH: f32 = 2.2;
const DPANEL_W: f32 = 0.92;

const FASCIA_Y0: f32 = 2.6;
const FASCIA_Y1: f32 = 3.28;
const FASCIA_D: f32 = 0.16;

const BOARD_CX: f32 = -2.2;
const BOARD_CZ: f32 = -2.65;
const BOARD_W: f32 = 5.6;
const BOARD_H: f32 = 2.3;
const BOARD_Y0: f32 = 4.0;
const BOARD_AZ: f32 = 45.0 * VA;

pub fn build_konbini_stage(
    seed: &str,
    lines: &[LyricLine],
    uvs: &SignUvRects,
) -> BuiltMachiStage {
    let mut rng = SeedRng::from_str(&format!("machi:{seed}"));
    let bike_slot = if rng.next_f32() < 0.5 { 0 } else { 1 };
    let second_bike = rng.next_f32() < 0.45;
    let bike_yaw = rng.range(-0.12, 0.12);
    let umbrella_in_stand = rng.next_f32() < 0.75;
    let open_umbrella = rng.next_f32() < 0.35;
    let _poster_layout = (rng.next_f32() * 3.0).floor();
    let wind_yaw = rng.range(-0.6, 0.6);
    let wind_slant = rng.range(0.06, 0.2);
    let puddle_offset = [rng.range(-40.0, 40.0), rng.range(-40.0, 40.0)];
    let puddle_amount = rng.range(0.45, 0.75);
    let door_phase = rng.range(0.0, 1.0);
    let door_interval = rng.range(22.0, 40.0);
    let fan_speed = rng.range(1.6, 3.2);
    let shelf_seed = (rng.next_f32() * 4294967295.0) as u32;

    let mut toon_batches = Vec::new();
    build_plinth(&mut toon_batches);

    let mut map: BTreeMap<(&'static str, bool, bool), GeometryBuilder> = BTreeMap::new();
    let mut glass_batch = GeometryBuilder::new();
    let mut glow_map: BTreeMap<(&'static str, usize, bool), GeometryBuilder> = BTreeMap::new();
    let mut fans = Vec::new();
    let mut textured_faces = Vec::new();

    // Base lots & curbs (`Ya`)
    let half = 6.0f32;
    let lots = [
        [-half, INNER_CURB, -half, INNER_CURB],
        [OUTER_CURB, half, -half, INNER_CURB],
        [-half, INNER_CURB, OUTER_CURB, half],
        [OUTER_CURB, half, OUTER_CURB, half],
    ];
    for [x0, x1, z0, z1] in lots {
        push_box_bounds(
            add_to_role(&mut map, "concrete", true, false),
            x0 + 0.002,
            x1 - 0.002,
            ROAD_Y,
            LOT_Y - 0.004,
            z0 + 0.002,
            z1 - 0.002,
            0.01,
        );
    }
    let curb_top = LOT_Y + 0.012;
    let curbs = [
        [-half, INNER_CURB, INNER_CURB - CURB_W, INNER_CURB],
        [INNER_CURB - CURB_W, INNER_CURB, -half, INNER_CURB],
        [OUTER_CURB, half, INNER_CURB - CURB_W, INNER_CURB],
        [OUTER_CURB, OUTER_CURB + CURB_W, -half, INNER_CURB],
        [-half, INNER_CURB, OUTER_CURB, OUTER_CURB + CURB_W],
        [INNER_CURB - CURB_W, INNER_CURB, OUTER_CURB, half],
        [OUTER_CURB, half, OUTER_CURB, OUTER_CURB + CURB_W],
        [OUTER_CURB, OUTER_CURB + CURB_W, OUTER_CURB, half],
    ];
    for [x0, x1, z0, z1] in curbs {
        push_box_bounds(
            add_to_role(&mut map, "curb", true, false),
            x0,
            x1,
            ROAD_Y,
            curb_top,
            z0,
            z1,
            0.02,
        );
    }

    // Road paint crosswalks & edge lines (`Xa`)
    let rp = add_to_role(&mut map, "roadPaint", false, false);
    for z in [2.62f32, 3.42, 4.22, 5.02] {
        push_box_sized(rp, [1.8, 0.006, 0.4], [1.05, ROAD_Y, z + 0.2], 0.0, 0.0);
    }
    for x in [2.62f32, 3.42, 4.22, 5.02] {
        push_box_sized(rp, [0.4, 0.006, 1.8], [x + 0.2, ROAD_Y, -0.05], 0.0, 0.0);
    }
    for [x0, x1] in [[-half, -0.15f32], [2.25, INNER_CURB - 0.1]] {
        push_box_sized(rp, [x1 - x0, 0.006, 0.1], [(x0 + x1) * 0.5, ROAD_Y, INNER_CURB + 0.24], 0.0, 0.0);
        push_box_sized(rp, [x1 - x0, 0.006, 0.1], [(x0 + x1) * 0.5, ROAD_Y, OUTER_CURB - 0.24], 0.0, 0.0);
    }
    for [z0, z1] in [[-half, -1.25f32], [1.15, INNER_CURB - 0.1]] {
        push_box_sized(rp, [0.1, 0.006, z1 - z0], [INNER_CURB + 0.24, ROAD_Y, (z0 + z1) * 0.5], 0.0, 0.0);
        push_box_sized(rp, [0.1, 0.006, z1 - z0], [OUTER_CURB - 0.24, ROAD_Y, (z0 + z1) * 0.5], 0.0, 0.0);
    }
    push_box_sized(rp, [0.3, 0.006, 1.45], [-0.3, ROAD_Y, 4.7], 0.0, 0.0);
    push_box_sized(rp, [1.45, 0.006, 0.3], [3.0, ROAD_Y, -1.4], 0.0, 0.0);

    // Manhole & drainage grates (`Za`)
    let dm = add_to_role(&mut map, "darkMetal", false, false);
    push_cylinder_at(dm, 0.36, 0.36, 0.02, [-2.4, ROAD_Y, 4.15], 20);
    for i in 0..7 {
        let pos = -5.4 + i as f32 * 1.1;
        if pos < INNER_CURB - 0.6 {
            push_box_sized(dm, [0.7, 0.012, 0.22], [pos, ROAD_Y, INNER_CURB + 0.13], 0.004, 0.0);
            push_box_sized(dm, [0.22, 0.012, 0.7], [INNER_CURB + 0.13, ROAD_Y, pos], 0.004, 0.0);
        }
    }

    // Wet Surfaces (`Qa`)
    let wet_surfaces = vec![
        WetSurface { x0: -half, x1: half, z0: -half, z1: half, y: ROAD_Y + 0.002, puddle_bias: 0.0 },
        WetSurface { x0: -half, x1: INNER_CURB - CURB_W, z0: -half, z1: INNER_CURB - CURB_W, y: LOT_Y + 0.002, puddle_bias: 0.08 },
        WetSurface { x0: OUTER_CURB + CURB_W, x1: half, z0: -half, z1: INNER_CURB, y: LOT_Y + 0.002, puddle_bias: 0.08 },
        WetSurface { x0: -half, x1: INNER_CURB, z0: OUTER_CURB + CURB_W, z1: half, y: LOT_Y + 0.002, puddle_bias: 0.08 },
        WetSurface { x0: OUTER_CURB + CURB_W, x1: half, z0: OUTER_CURB + CURB_W, z1: half, y: LOT_Y + 0.002, puddle_bias: 0.08 },
    ];

    // Store Shell (`xs`, reflected = true)
    push_box_bounds(add_to_role(&mut map, "interiorFloor", true, true), BX0, BX1, LOT_Y - 0.02, FLOOR_Y, BZ0, BZ1, 0.01);
    let wall = add_to_role(&mut map, "wall", true, true);
    push_box_bounds(wall, BX0, BX1, FLOOR_Y, BWALL_H, BZ0, BZ0 + BWALL, 0.03);
    push_box_bounds(wall, BX0, BX0 + BWALL, FLOOR_Y, BWALL_H, BZ0, BZ1, 0.03);
    push_box_bounds(wall, BX1 - BWALL, BX1, FLOOR_Y, BWALL_H, BZ0, BRIGHT_GLASS_END, 0.03);
    push_box_bounds(wall, BX0, BFRONT_PILLAR_END, FLOOR_Y, BWALL_H, BZ1 - BWALL, BZ1, 0.03);
    push_box_bounds(wall, BX0, BX1, BGLASS_TOP, BWALL_H, BZ1 - BWALL, BZ1, 0.03);
    push_box_bounds(wall, BX1 - BWALL, BX1, BGLASS_TOP, BWALL_H, BRIGHT_GLASS_END, BZ1, 0.03);

    let iwall = add_to_role(&mut map, "interiorWall", true, true);
    push_box_bounds(iwall, BX0 + BWALL, BX1 - BWALL, FLOOR_Y, BWALL_H - 0.05, BZ0 + BWALL, BZ0 + BWALL + 0.02, 0.005);
    push_box_bounds(iwall, BX0 + BWALL, BX0 + BWALL + 0.02, FLOOR_Y, BWALL_H - 0.05, BZ0 + BWALL, BZ1 - BWALL, 0.005);
    push_box_bounds(iwall, BX1 - BWALL - 0.02, BX1 - BWALL, FLOOR_Y, BWALL_H - 0.05, BZ0 + BWALL, BRIGHT_GLASS_END, 0.005);

    let frame = add_to_role(&mut map, "frame", true, true);
    push_box_bounds(frame, BX1 - 0.12, BX1, FLOOR_Y, BGLASS_TOP, BZ1 - 0.12, BZ1, 0.015);
    push_box_bounds(frame, BFRONT_PILLAR_END, BX1, FLOOR_Y, BGLASS_BOT, BZ1 - 0.1, BZ1, 0.01);
    push_box_bounds(frame, BX1 - 0.1, BX1, FLOOR_Y, BGLASS_BOT, BRIGHT_GLASS_END, BZ1, 0.01);
    push_box_bounds(frame, BFRONT_PILLAR_END, BX1, BGLASS_TOP - 0.05, BGLASS_TOP + 0.02, BZ1 - 0.1, BZ1, 0.01);
    push_box_bounds(frame, BX1 - 0.1, BX1, BGLASS_TOP - 0.05, BGLASS_TOP + 0.02, BRIGHT_GLASS_END, BZ1, 0.01);

    // Storefront Glazing & Mullions (`Ss`)
    let gi_h = BGLASS_TOP - 0.05 - BGLASS_BOT;
    for [x0, x1] in [[BFRONT_PILLAR_END, DX0 - 0.08], [DX1 + 0.08, BX1 - 0.12]] {
        add_plane_face(&mut glass_batch, Vec3::new((x0 + x1) * 0.5, BGLASS_BOT + gi_h * 0.5, BZ1 - 0.05), 0.0, x1 - x0, gi_h);
        let segs = (((x1 - x0) / 1.25).round() as usize).max(1);
        for s in 0..=segs {
            let x = x0 + (x1 - x0) * (s as f32 / segs as f32);
            push_box_bounds(add_to_role(&mut map, "frame", true, true), x - 0.03, x + 0.03, BGLASS_BOT, BGLASS_TOP - 0.05, BZ1 - 0.09, BZ1 - 0.01, 0.01);
        }
    }
    add_plane_face(&mut glass_batch, Vec3::new(BX1 - 0.05, BGLASS_BOT + gi_h * 0.5, (BRIGHT_GLASS_END + BZ1 - 0.12) * 0.5), std::f32::consts::FRAC_PI_2, (BZ1 - 0.12) - BRIGHT_GLASS_END, gi_h);
    let rsegs = (((BZ1 - 0.12 - BRIGHT_GLASS_END) / 1.25).round() as usize).max(1);
    for s in 0..=rsegs {
        let z = BRIGHT_GLASS_END + (BZ1 - 0.12 - BRIGHT_GLASS_END) * (s as f32 / rsegs as f32);
        push_box_bounds(add_to_role(&mut map, "frame", true, true), BX1 - 0.09, BX1 - 0.01, BGLASS_BOT, BGLASS_TOP - 0.05, z - 0.03, z + 0.03, 0.01);
    }

    // Reflection interior glow quads (`ReflectionWindow`)
    let ww_glow = glow_map.entry(("interiorLight", 0, true)).or_default();
    add_plane_face(ww_glow, Vec3::new((BFRONT_PILLAR_END + BX1) * 0.5, BGLASS_BOT + gi_h * 0.5, BZ1 - 0.2), 0.0, BX1 - BFRONT_PILLAR_END - 0.2, gi_h * 0.92);
    add_plane_face(ww_glow, Vec3::new(BX1 - 0.2, BGLASS_BOT + gi_h * 0.5, (BZ1 + BRIGHT_GLASS_END) * 0.5), std::f32::consts::FRAC_PI_2, BZ1 - BRIGHT_GLASS_END - 0.2, gi_h * 0.92);

    // Door Frame + Mats + Sliding Doors (`Cs`)
    let door_cx = (DX0 + DX1) * 0.5;
    let frame_r = add_to_role(&mut map, "frame", true, true);
    push_box_bounds(frame_r, DX0 - 0.08, DX0, FLOOR_Y, BGLASS_TOP, BZ1 - 0.1, BZ1 + 0.08, 0.01);
    push_box_bounds(frame_r, DX1, DX1 + 0.08, FLOOR_Y, BGLASS_TOP, BZ1 - 0.1, BZ1 + 0.08, 0.01);
    push_box_bounds(frame_r, DX0 - 0.9, DX1 + 0.9, DH, DH + 0.16, BZ1 - 0.02, BZ1 + 0.1, 0.015);
    push_box_bounds(add_to_role(&mut map, "darkMetal", true, true), door_cx - 0.18, door_cx + 0.18, DH - 0.07, DH, BZ1 + 0.04, BZ1 + 0.11, 0.012);
    let rub = add_to_role(&mut map, "rubber", true, true);
    push_box_bounds(rub, DX0 - 0.1, DX1 + 0.1, LOT_Y, LOT_Y + 0.012, BZ1 + 0.12, BZ1 + 0.85, 0.006);
    push_box_bounds(rub, DX0, DX1, FLOOR_Y, FLOOR_Y + 0.01, BZ1 - 0.9, BZ1 - 0.12, 0.006);
    add_plane_face(&mut glass_batch, Vec3::new(door_cx, (DH + 0.16 + BGLASS_TOP) * 0.5, BZ1 - 0.05), 0.0, DX1 - DX0, BGLASS_TOP - DH - 0.16);

    let panel_h = DH - FLOOR_Y - 0.02;
    let mut doors = Vec::new();
    for dir in [-1.0f32, 1.0] {
        let mut pg = GeometryBuilder::new();
        let hw = DPANEL_W * 0.5;
        push_box_bounds(&mut pg, -hw, -hw + 0.05, 0.0, panel_h, -0.025, 0.025, 0.01);
        push_box_bounds(&mut pg, hw - 0.05, hw, 0.0, panel_h, -0.025, 0.025, 0.01);
        push_box_bounds(&mut pg, -hw, hw, 0.0, 0.09, -0.025, 0.025, 0.01);
        push_box_bounds(&mut pg, -hw, hw, panel_h - 0.05, panel_h, -0.025, 0.025, 0.01);
        push_box_bounds(&mut pg, -0.02, 0.02, 0.9, 1.25, 0.025, 0.045, 0.008);
        let mut gg = GeometryBuilder::new();
        push_plane(&mut gg, DPANEL_W - 0.1, panel_h - 0.14, Mat4::from_translation(Vec3::new(0.0, panel_h * 0.5 + 0.02, 0.0)));
        doors.push(DoorPanelSpec {
            geom: pg,
            glass_geom: gg,
            closed_x: door_cx + dir * (hw - 0.02),
            y: FLOOR_Y + 0.01,
            z: BZ1 + 0.035,
            direction: dir,
        });
    }

    // Roof + Parapet + Downspout (`ws`)
    push_box_bounds(add_to_role(&mut map, "roof", true, true), BX0 - BOVERHANG, BX1 + BOVERHANG, BWALL_H, BROOF_TOP, BZ0 - BOVERHANG, BZ1 + BOVERHANG, 0.025);
    let tr = add_to_role(&mut map, "trim", true, true);
    push_box_bounds(tr, BX0 - BOVERHANG, BX1 + BOVERHANG, BROOF_TOP, BPARAPET_TOP, BZ0 - BOVERHANG, BZ0 - BOVERHANG + 0.1, 0.02);
    push_box_bounds(tr, BX0 - BOVERHANG, BX1 + BOVERHANG, BROOF_TOP, BPARAPET_TOP, BZ1 + BOVERHANG - 0.1, BZ1 + BOVERHANG, 0.02);
    push_box_bounds(tr, BX0 - BOVERHANG, BX0 - BOVERHANG + 0.1, BROOF_TOP, BPARAPET_TOP, BZ0 - BOVERHANG, BZ1 + BOVERHANG, 0.02);
    push_box_bounds(tr, BX1 + BOVERHANG - 0.1, BX1 + BOVERHANG, BROOF_TOP, BPARAPET_TOP, BZ0 - BOVERHANG, BZ1 + BOVERHANG, 0.02);

    let met_r = add_to_role(&mut map, "metal", true, true);
    let dpx = BX0 - 0.06;
    let dpz = BZ1 - 0.12;
    push_cylinder_at(met_r, 0.045, 0.045, BROOF_TOP - LOT_Y - 0.2, [dpx, LOT_Y + 0.2, dpz], 10);
    push_segment_tube(met_r, Vec3::new(dpx, LOT_Y + 0.22, dpz), Vec3::new(dpx - 0.05, LOT_Y + 0.06, dpz + 0.2), 0.045, 8);
    push_segment_tube(met_r, Vec3::new(dpx, BROOF_TOP - 0.02, dpz), Vec3::new(dpx + 0.18, BROOF_TOP - 0.02, dpz + 0.2), 0.04, 8);

    // Fascia (`Ts`)
    push_box_bounds(add_to_role(&mut map, "signBase", true, true), BX0 - 0.02, BX1 + FASCIA_D, FASCIA_Y0, FASCIA_Y1, BZ1, BZ1 + FASCIA_D, 0.03);
    push_box_bounds(add_to_role(&mut map, "signBase", true, true), BX1, BX1 + FASCIA_D, FASCIA_Y0, FASCIA_Y1, BZ0 + 0.4, BZ1 + FASCIA_D - 0.01, 0.03);
    for (role, y0, y1) in [
        ("brand0", FASCIA_Y1 - 0.07, FASCIA_Y1 - 0.01),
        ("brand2", FASCIA_Y0 + 0.1, FASCIA_Y0 + 0.15),
        ("brand0", FASCIA_Y0 + 0.03, FASCIA_Y0 + 0.08),
    ] {
        let br = add_to_role(&mut map, role, true, true);
        push_box_bounds(br, BX0 - 0.01, BX1 + FASCIA_D + 0.01, y0, y1, BZ1 + FASCIA_D - 0.02, BZ1 + FASCIA_D + 0.008, 0.006);
        push_box_bounds(br, BX1 + FASCIA_D - 0.02, BX1 + FASCIA_D + 0.008, y0, y1, BZ0 + 0.41, BZ1 + FASCIA_D, 0.006);
    }
    let fascia_h = (FASCIA_Y1 - 0.08) - (FASCIA_Y0 + 0.16);
    let fascia_cy = (FASCIA_Y1 - 0.08 + FASCIA_Y0 + 0.16) * 0.5;
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new((BX0 + BX1) * 0.5, fascia_cy, BZ1 + FASCIA_D + 0.006),
        rot_y: 0.0,
        lean_x: 0.0,
        width: BX1 - BX0 - 0.2,
        height: fascia_h,
        uv_rect: uvs.fascia,
        role: "fascia",
        beat_group: 2,
        level: 0.78,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::LedTicker,
        pos: Vec3::new(BX1 + FASCIA_D + 0.006, fascia_cy, (BZ0 + 0.4 + BZ1) * 0.5),
        rot_y: std::f32::consts::FRAC_PI_2,
        lean_x: 0.0,
        width: BZ1 - BZ0 - 0.6,
        height: fascia_h,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "led",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });

    // Rooftop Triangular Board Tower (`Es`)
    let apothem = BOARD_W / (2.0 * 3.0f32.sqrt());
    let circum = BOARD_W / 3.0f32.sqrt();
    let bc = Vec3::new(BOARD_CX, 0.0, BOARD_CZ);
    let mut tower_corners = Vec::new();
    let mut lid_poly = Vec::new();
    for i in 0..3 {
        let ang = BOARD_AZ + i as f32 * std::f32::consts::TAU / 3.0;
        let dir = Vec3::new(ang.sin(), 0.0, ang.cos());
        let p = bc + dir * (apothem - 0.07);
        let pm = Mat4::from_translation(Vec3::new(p.x, BOARD_Y0 + BOARD_H * 0.5, p.z)) * Mat4::from_rotation_y(ang);
        push_rounded_box(add_to_role(&mut map, "darkMetal", true, true), BOARD_W + 0.06, BOARD_H + 0.16, 0.14, 0.03, 2, pm);

        for by in [BOARD_Y0 + BOARD_H + 0.1, BOARD_Y0 - 0.1] {
            let bp = bc + dir * (apothem - 0.04);
            let bm = Mat4::from_translation(Vec3::new(bp.x, by, bp.z)) * Mat4::from_rotation_y(ang);
            push_rounded_box(add_to_role(&mut map, "trim", true, true), BOARD_W + 0.14, 0.09, 0.2, 0.02, 2, bm);
        }
        let np = bc + dir * (apothem + 0.075);
        let nm = Mat4::from_translation(Vec3::new(np.x, BOARD_Y0 + BOARD_H + 0.1, np.z)) * Mat4::from_rotation_y(ang);
        push_rounded_box(glow_map.entry(("neon", 1, true)).or_default(), BOARD_W + 0.1, 0.04, 0.04, 0.012, 2, nm);

        let fpos = bc + dir * (apothem + 0.012) + Vec3::new(0.0, BOARD_Y0 + BOARD_H * 0.5, 0.0);
        textured_faces.push(TexturedFace {
            kind: TexturedKind::LyricScreen,
            pos: fpos,
            rot_y: ang,
            lean_x: 0.0,
            width: BOARD_W - 0.14,
            height: BOARD_H - 0.12,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            role: "lyricScreen",
            beat_group: 0,
            level: 1.0,
            reflect: true,
        });

        let c_ang = ang + std::f32::consts::FRAC_PI_3;
        let corner = bc + Vec3::new(c_ang.sin() * circum, 0.0, c_ang.cos() * circum);
        tower_corners.push(corner);
        let rel = (corner - bc) * 1.01;
        lid_poly.push(Vec2::new(rel.x, -rel.z));
    }
    let lid_m = Mat4::from_translation(Vec3::new(bc.x, BOARD_Y0 + BOARD_H + 0.08, bc.z))
        * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    push_extruded_poly(add_to_role(&mut map, "metal", true, true), &lid_poly, 0.06, 0.015, lid_m);
    let roof_logo_y = BOARD_Y0 + BOARD_H + 0.08 + 0.06 + 0.019;
    let logo_m = Mat4::from_translation(Vec3::new(bc.x, roof_logo_y, bc.z))
        * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let mut roof_logo_geom = GeometryBuilder::new();
    push_extruded_poly(&mut roof_logo_geom, &lid_poly, 0.002, 0.0, logo_m);
    let roof_logo_uv = uvs.roof_logo;
    for v in &mut roof_logo_geom.vertices {
        let u = (v.uv[0]).clamp(0.0, 1.0);
        let vv = (v.uv[1]).clamp(0.0, 1.0);
        v.uv = [
            roof_logo_uv[0] + u * (roof_logo_uv[2] - roof_logo_uv[0]),
            roof_logo_uv[1] + vv * (roof_logo_uv[3] - roof_logo_uv[1]),
        ];
    }
    // Roof Logo textured face rendered as part of SignAtlas pass via direct quad/poly
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new(bc.x, roof_logo_y + 0.002, bc.z),
        rot_y: BOARD_AZ,
        lean_x: -std::f32::consts::FRAC_PI_2,
        width: BOARD_W * 0.56,
        height: BOARD_W * 0.56,
        uv_rect: uvs.roof_logo,
        role: "roofLogo",
        beat_group: 0,
        level: 0.9,
        reflect: false,
    });

    for corner in &tower_corners {
        let inward = (bc - *corner).with_y(0.0).normalize();
        let post = *corner + inward * 0.18;
        push_cylinder_at(add_to_role(&mut map, "darkMetal", true, true), 0.06, 0.06, BOARD_Y0 + BOARD_H + 0.1 - BROOF_TOP, [post.x, BROOF_TOP, post.z], 8);
        let brace = post + inward * 0.9;
        push_segment_tube(add_to_role(&mut map, "darkMetal", true, true), Vec3::new(brace.x, BROOF_TOP, brace.z), Vec3::new(post.x, BOARD_Y0 - 0.1, post.z), 0.03, 6);
        push_box_bounds(add_to_role(&mut map, "trim", true, true), brace.x - 0.14, brace.x + 0.14, BROOF_TOP, BROOF_TOP + 0.06, brace.z - 0.14, brace.z + 0.14, 0.01);
    }

    // Store Interior (`mo`: shelves, fridge, counter, ATM, copier, mag rack, ceiling lights, products)
    let mut prng = SeedRng::from_u32(shelf_seed);
    let mut prod_boxes = Vec::new();
    let mut bottle_insts = Vec::new();
    let mut mag_insts = Vec::new();
    let prod_roles = [
        "product0", "product1", "product2", "product3",
        "product4", "product5", "product6", "product7",
    ];
    for sz in [-1.75f32, -3.15f32] {
        push_box_bounds(add_to_role(&mut map, "darkMetal", true, true), -4.5, -1.4, FLOOR_Y, FLOOR_Y + 0.1, sz - 0.43, sz + 0.43, 0.015);
        let sh = add_to_role(&mut map, "shelf", true, true);
        push_box_bounds(sh, -4.5, -1.4, FLOOR_Y + 0.1, FLOOR_Y + 1.45, sz - 0.03, sz + 0.03, 0.01);
        push_box_bounds(sh, -4.54, -4.5, FLOOR_Y, FLOOR_Y + 1.5, sz - 0.43, sz + 0.43, 0.015);
        push_box_bounds(sh, -1.4, -1.36, FLOOR_Y, FLOOR_Y + 1.5, sz - 0.43, sz + 0.43, 0.015);
        for &ly in &[0.45f32, 0.78, 1.1] {
            push_box_bounds(sh, -4.5, -1.4, FLOOR_Y + ly - 0.025, FLOOR_Y + ly, sz - 0.43, sz + 0.43, 0.008);
        }
        push_box_bounds(add_to_role(&mut map, "brand0", true, true), -1.36, -1.34, FLOOR_Y + 1.15, FLOOR_Y + 1.45, sz - 0.38, sz + 0.38, 0.005);
        for side in [-1.0f32, 1.0] {
            for &ly in &[0.12f32, 0.45, 0.78, 1.1] {
                let mut sx = -4.44f32;
                while sx < -1.52 {
                    let w = 0.1 + prng.next_f32() * 0.14;
                    let h = 0.12 + prng.next_f32() * 0.16;
                    let d = 0.18 + prng.next_f32() * 0.14;
                    if prng.next_f32() > 0.08 {
                        let px = sx + w * 0.5;
                        let py = FLOOR_Y + ly + h * 0.5;
                        let pz = sz + side * (0.43 - d * 0.5 - 0.04);
                        prod_boxes.push(ColoredBoxInstance {
                            mat: Mat4::from_scale_rotation_translation(Vec3::new(w, h, d), glam::Quat::IDENTITY, Vec3::new(px, py, pz)),
                            color_role: prod_roles[(prng.next_f32() * 8.0) as usize % 8],
                            shade: 0.82 + prng.next_f32() * 0.3,
                        });
                    }
                    sx += w + 0.015 + prng.next_f32() * 0.03;
                }
            }
        }
    }

    // Fridge (`so`)
    let (fx0, fx1, fz0, fz1, fh) = (-4.92f32, -1.32f32, -5.2f32, -4.58f32, 2.05f32);
    let fb = add_to_role(&mut map, "fridgeBody", true, true);
    push_box_bounds(fb, fx0, fx1, FLOOR_Y, FLOOR_Y + fh, fz0, fz0 + 0.06, 0.01);
    push_box_bounds(fb, fx0, fx0 + 0.06, FLOOR_Y, FLOOR_Y + fh, fz0, fz1, 0.01);
    push_box_bounds(fb, fx1 - 0.06, fx1, FLOOR_Y, FLOOR_Y + fh, fz0, fz1, 0.01);
    push_box_bounds(fb, fx0, fx1, FLOOR_Y + fh - 0.22, FLOOR_Y + fh, fz0, fz1, 0.015);
    push_box_bounds(fb, fx0, fx1, FLOOR_Y, FLOOR_Y + 0.16, fz0, fz1, 0.015);
    add_plane_face(glow_map.entry(("vendingLight", 0, true)).or_default(), Vec3::new((fx0 + fx1) * 0.5, FLOOR_Y + 0.16 + (fh - 0.38) * 0.5, fz0 + 0.065), 0.0, fx1 - fx0 - 0.14, fh - 0.42);
    for t in 1..=4 {
        let ry = FLOOR_Y + 0.16 + t as f32 * 0.33;
        push_box_bounds(add_to_role(&mut map, "metal", true, true), fx0 + 0.06, fx1 - 0.06, ry - 0.012, ry, fz0 + 0.06, fz1 - 0.05, 0.004);
    }
    let dw = (fx1 - fx0) / 5.0;
    for i in 0..=5 {
        let tx = fx0 + dw * i as f32;
        push_box_bounds(add_to_role(&mut map, "frame", true, true), tx - 0.025, tx + 0.025, FLOOR_Y + 0.16, FLOOR_Y + fh - 0.22, fz1 - 0.03, fz1 + 0.01, 0.008);
        if i < 5 {
            push_box_bounds(add_to_role(&mut map, "frame", true, true), tx + dw - 0.1, tx + dw - 0.08, FLOOR_Y + 0.8, FLOOR_Y + 1.3, fz1 + 0.01, fz1 + 0.04, 0.006);
        }
    }
    add_plane_face(&mut glass_batch, Vec3::new((fx0 + fx1) * 0.5, FLOOR_Y + 0.16 + (fh - 0.38) * 0.5, fz1 - 0.005), 0.0, fx1 - fx0 - 0.08, fh - 0.4);
    for row in 0..5 {
        let oy = FLOOR_Y + 0.16 + row as f32 * 0.33;
        let mut bx = fx0 + 0.1;
        while bx < fx1 - 0.14 {
            let bh = 0.18 + prng.next_f32() * 0.07;
            bottle_insts.push(ColoredBoxInstance {
                mat: Mat4::from_scale_rotation_translation(Vec3::new(0.075, bh, 0.075), glam::Quat::IDENTITY, Vec3::new(bx + 0.04, oy + bh * 0.5, fz0 + 0.32)),
                color_role: prod_roles[(prng.next_f32() * 8.0) as usize % 8],
                shade: 0.85 + prng.next_f32() * 0.3,
            });
            bx += 0.11 + prng.next_f32() * 0.02;
        }
    }

    // Counter (`lo`)
    push_box_bounds(add_to_role(&mut map, "counter", true, true), -0.38, 0.18, FLOOR_Y, FLOOR_Y + 0.95, -2.55, -1.05, 0.03);
    push_box_bounds(add_to_role(&mut map, "brand2", true, true), -0.39, -0.37, FLOOR_Y + 0.62, FLOOR_Y + 0.72, -2.5, -1.1, 0.004);
    push_box_bounds(add_to_role(&mut map, "trim", true, true), -0.42, 0.2, FLOOR_Y + 0.95, FLOOR_Y + 0.99, -2.57, -1.03, 0.015);
    let dm_in = add_to_role(&mut map, "darkMetal", true, true);
    push_box_bounds(dm_in, -0.26, 0.04, FLOOR_Y + 0.99, FLOOR_Y + 1.13, -1.47, -1.17, 0.02);
    push_box_bounds(dm_in, 0.02, 0.05, FLOOR_Y + 1.1, FLOOR_Y + 1.34, -1.43, -1.21, 0.01);
    push_box_bounds(dm_in, -0.3, 0.0, FLOOR_Y + 0.99, FLOOR_Y + 1.36, -2.43, -2.13, 0.02);
    push_box_bounds(dm_in, -0.34, 0.14, FLOOR_Y + 1.3, FLOOR_Y + 1.34, -1.99, -1.51, 0.012);
    add_plane_face(glow_map.entry(("led", 0, true)).or_default(), Vec3::new(0.015, FLOOR_Y + 1.22, -1.32), -std::f32::consts::FRAC_PI_2, 0.2, 0.14);
    push_box_bounds(glow_map.entry(("spillLight", 0, true)).or_default(), -0.32, 0.12, FLOOR_Y + 0.99, FLOOR_Y + 1.3, -1.97, -1.53, 0.03);

    // Magazine Rack, Copier, ATM, Staff Door (`uo`)
    push_box_bounds(add_to_role(&mut map, "shelf", true, true), -4.45, -1.65, FLOOR_Y, FLOOR_Y + 0.9, 0.02, 0.28, 0.02);
    push_box_bounds(add_to_role(&mut map, "acUnit", true, true), -5.18, -4.62, FLOOR_Y, FLOOR_Y + 1.12, -0.72, -0.08, 0.04);
    push_box_bounds(add_to_role(&mut map, "darkMetal", true, true), -5.2, -4.72, FLOOR_Y, FLOOR_Y + 1.5, -1.72, -1.02, 0.04);
    push_box_bounds(add_to_role(&mut map, "frame", true, true), -0.92, -0.08, FLOOR_Y, FLOOR_Y + 2.05, BZ0 + BWALL, BZ0 + BWALL + 0.04, 0.01);
    add_plane_face(glow_map.entry(("led", 0, true)).or_default(), Vec3::new(-4.715, FLOOR_Y + 1.12, -1.37), std::f32::consts::FRAC_PI_2, 0.3, 0.22);
    let mut mx = -4.38f32;
    while mx < -1.75 {
        mag_insts.push(ColoredBoxInstance {
            mat: Mat4::from_translation(Vec3::new(mx, FLOOR_Y + 0.9 + 0.12, 0.15))
                * Mat4::from_rotation_x(-0.25)
                * Mat4::from_scale(Vec3::new(0.17, 0.24, 0.02)),
            color_role: prod_roles[(prng.next_f32() * 8.0) as usize % 8],
            shade: 0.9 + prng.next_f32() * 0.2,
        });
        mx += 0.2 + prng.next_f32() * 0.04;
    }

    // Ceiling Lights (`fo`)
    let cl_glow = glow_map.entry(("interiorLight", 0, true)).or_default();
    for cz in [-0.7f32, -2.45, -4.0] {
        for cx in [-3.9f32, -2.2, -0.5] {
            push_box_sized(cl_glow, [1.25, 0.05, 0.22], [cx, BWALL_H - 0.085, cz], 0.02, 0.0);
        }
    }

    // Posters, Exterior Neon Badge (`is`)
    for pi in 0..2 {
        textured_faces.push(TexturedFace {
            kind: TexturedKind::SignAtlas,
            pos: Vec3::new(-4.05 + pi as f32 * 0.72, 1.62, BZ1 - 0.075),
            rot_y: 0.0,
            lean_x: 0.0,
            width: 0.56,
            height: 0.8,
            uv_rect: if pi == 0 { uvs.poster0 } else { uvs.poster1 },
            role: "poster",
            beat_group: 0,
            level: 0.95,
            reflect: false,
        });
    }
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlasAdditive,
        pos: Vec3::new(BX1 - 0.1, 1.55, -1.95),
        rot_y: std::f32::consts::FRAC_PI_2,
        lean_x: 0.0,
        width: 0.86,
        height: 0.86,
        uv_rect: uvs.neon,
        role: "neon",
        beat_group: 0,
        level: 1.6,
        reflect: true,
    });

    // Vending Machines (`_s` + `as`)
    let mut can_insts = Vec::new();
    for vz in [-3.25f32, -4.3f32] {
        let vx = 0.82 + 0.74 * 0.5 + 0.02;
        let vm = Mat4::from_translation(Vec3::new(vx, LOT_Y, vz)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut vb = GeometryBuilder::new();
        push_box_sized(&mut vb, [1.0, 1.83, 0.74], [0.0, 0.0, 0.0], 0.05, 0.0);
        add_to_role(&mut map, "vendingBody", true, false).append_transformed(&vb, vm);

        let mut vd = GeometryBuilder::new();
        push_box_sized(&mut vd, [1.04, 0.08, 0.78], [0.0, 0.0, 0.0], 0.02, 0.0);
        push_box_sized(&mut vd, [0.7, 0.2, 0.04], [-0.08, 0.16, 0.36], 0.02, 0.0);
        add_to_role(&mut map, "darkMetal", true, false).append_transformed(&vd, vm);

        let mut va = GeometryBuilder::new();
        push_box_sized(&mut va, [0.92, 0.06, 0.02], [0.0, 1.71, 0.37], 0.01, 0.0);
        add_to_role(&mut map, "vendingAccent", true, false).append_transformed(&va, vm);

        let mut vmet = GeometryBuilder::new();
        push_box_sized(&mut vmet, [0.18, 0.42, 0.03], [0.33, 0.62, 0.37], 0.02, 0.0);
        add_to_role(&mut map, "metal", true, false).append_transformed(&vmet, vm);

        let mut vdisp = GeometryBuilder::new();
        push_plane(&mut vdisp, 0.88, 0.86, vm * Mat4::from_translation(Vec3::new(0.0, 1.83 - 0.2 - 0.43, 0.32)));
        glow_map.entry(("vendingLight", 0, false)).or_default().append_transformed(&vdisp, Mat4::IDENTITY);

        let mut vbtn = GeometryBuilder::new();
        for b in 0..16 {
            let row = b / 8;
            let bx = -0.4 + (b % 8) as f32 * (0.8 / 7.0);
            let by = 1.83 - 0.2 - if row == 0 { 0.42 } else { 0.91 };
            push_box_sized(&mut vbtn, [0.05, 0.022, 0.02], [bx, by - 0.011, 0.35], 0.006, 0.0);
        }
        glow_map.entry(("brand0", 0, false)).or_default().append_transformed(&vbtn, vm);

        for row in 0..2 {
            for col in 0..8 {
                let lx = -0.4 + col as f32 * (0.8 / 7.0);
                let ly = 1.83 - 0.2 - 0.86 + 0.08 + row as f32 * 0.44;
                let lz = 0.25;
                can_insts.push(ColoredBoxInstance {
                    mat: Mat4::from_scale_rotation_translation(
                        Vec3::new(0.07, 0.14, 0.07),
                        glam::Quat::IDENTITY,
                        Vec3::new(vx + lz, LOT_Y + ly + 0.07, vz - lx),
                    ),
                    color_role: prod_roles[(col + row * 3) % 8],
                    shade: 1.1,
                });
            }
        }
    }

    // AC Units (Roof + Ground)
    for (i, (ax, az)) in [(-0.1f32, -4.75f32), (-4.85, -0.35)].iter().enumerate() {
        push_ac_unit(&mut map, &mut fans, Vec3::new(*ax, BROOF_TOP, *az), if i == 0 { 0.0 } else { std::f32::consts::FRAC_PI_2 });
    }
    for az in [-2.0f32, -3.1f32] {
        push_ac_unit(&mut map, &mut fans, Vec3::new(-5.7, LOT_Y, az), -std::f32::consts::FRAC_PI_2);
    }

    // Street Lamp (`cs`)
    let (slx, slz, slh, sl_arm) = (5.74f32, -1.2f32, 5.2f32, 1.3f32);
    let lamp_base = Mat4::from_translation(Vec3::new(slx, 0.0, slz));
    let mut sl_met = GeometryBuilder::new();
    push_cylinder_at(&mut sl_met, 0.085, 0.055, slh, [0.0, LOT_Y, 0.0], 10);
    push_segment_tube(&mut sl_met, Vec3::new(0.0, LOT_Y + slh - 0.15, 0.0), Vec3::new(-sl_arm * 0.55, LOT_Y + slh + 0.12, 0.0), 0.04, 8);
    push_segment_tube(&mut sl_met, Vec3::new(-sl_arm * 0.55, LOT_Y + slh + 0.12, 0.0), Vec3::new(-sl_arm, LOT_Y + slh + 0.08, 0.0), 0.04, 8);
    add_to_role(&mut map, "metal", true, false).append_transformed(&sl_met, lamp_base);
    let mut sl_dk = GeometryBuilder::new();
    push_cylinder_at(&mut sl_dk, 0.12, 0.12, 0.3, [0.0, LOT_Y, 0.0], 10);
    push_box_sized(&mut sl_dk, [0.56, 0.1, 0.24], [-sl_arm - 0.12, LOT_Y + slh, 0.0], 0.04, 0.0);
    add_to_role(&mut map, "darkMetal", true, false).append_transformed(&sl_dk, lamp_base);
    let mut sl_lens = GeometryBuilder::new();
    push_plane(&mut sl_lens, 0.46, 0.16, lamp_base * Mat4::from_translation(Vec3::new(-sl_arm - 0.12, LOT_Y + slh - 0.003, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2));
    glow_map.entry(("streetLight", 0, false)).or_default().append_transformed(&sl_lens, Mat4::IDENTITY);
    let lamp_head = Vec3::new(slx - sl_arm - 0.12, LOT_Y + slh - 0.02, slz);

    // Utility Pole + Wires (`ls`)
    let (upx, upz, uph) = (-5.3f32, 1.96f32, 7.6f32);
    let up_top = LOT_Y + uph;
    push_cylinder_at(add_to_role(&mut map, "pole", true, false), 0.15, 0.11, uph, [upx, LOT_Y, upz], 14);
    push_cylinder_at(add_to_role(&mut map, "caution", true, false), 0.165, 0.165, 1.6, [upx, LOT_Y, upz], 14);
    push_cylinder_at(add_to_role(&mut map, "acUnit", true, false), 0.2, 0.2, 0.62, [upx + 0.32, up_top - 2.2, upz], 12);
    push_segment_tube(add_to_role(&mut map, "darkMetal", true, false), Vec3::new(upx, up_top - 1.9, upz), Vec3::new(upx + 0.32, up_top - 1.9, upz), 0.03, 6);
    push_box_sized(add_to_role(&mut map, "brand2", true, false), [0.03, 0.42, 0.14], [upx + 0.15, LOT_Y + 1.9, upz], 0.01, 0.0);
    let mut wire_tips = Vec::new();
    for (ci, cy) in [up_top - 0.7, up_top - 0.25].iter().enumerate() {
        let span = if ci == 0 { 0.9f32 } else { 1.2f32 };
        push_box_bounds(add_to_role(&mut map, "darkMetal", true, false), upx - span * 0.5, upx + span * 0.5, cy - 0.05, cy + 0.05, upz - 0.06, upz + 0.06, 0.015);
        for &ox in &[-span * 0.5 + 0.08, 0.0, span * 0.5 - 0.08] {
            if ox != 0.0 || ci != 1 {
                push_cylinder_at(add_to_role(&mut map, "white", true, false), 0.04, 0.025, 0.1, [upx + ox, cy + 0.05, upz], 8);
                wire_tips.push(Vec3::new(upx + ox, cy + 0.14, upz));
            }
        }
    }
    let wire_r = add_to_role(&mut map, "wire", false, false);
    for (wi, &wt) in wire_tips.iter().enumerate() {
        let f_off = (wi as f32 - 2.0) * 0.03;
        push_catenary_wire(wire_r, wt, Vec3::new(wt.x + f_off, wt.y - 0.3, -half), 0.55 + wi as f32 * 0.04, 0.012);
        push_catenary_wire(wire_r, wt, Vec3::new(wt.x + f_off, wt.y - 0.2, half), 0.35 + wi as f32 * 0.03, 0.012);
    }
    push_catenary_wire(wire_r, Vec3::new(upx + 0.1, up_top - 2.6, upz), Vec3::new(BX0 + 0.1, BPARAPET_TOP - 0.1, BZ1 - 0.1), 0.35, 0.01);

    // Pylon Sign (`us`)
    let (px, pz, ph) = (1.62f32, -5.4f32, 4.6f32);
    let pay = 45.0 * VA;
    let pm = Mat4::from_translation(Vec3::new(px, 0.0, pz)) * Mat4::from_rotation_y(pay);
    let (pw, pbh, pbd) = (1.35f32, 1.25f32, 0.32f32);
    let mut py_dk = GeometryBuilder::new();
    push_box_sized(&mut py_dk, [0.12, ph - pbh, 0.12], [-0.42, LOT_Y, 0.0], 0.02, 0.0);
    push_box_sized(&mut py_dk, [0.12, ph - pbh, 0.12], [0.42, LOT_Y, 0.0], 0.02, 0.0);
    add_to_role(&mut map, "darkMetal", true, false).append_transformed(&py_dk, pm);
    let mut py_sb = GeometryBuilder::new();
    push_box_sized(&mut py_sb, [pw, pbh, pbd], [0.0, LOT_Y + ph - pbh, 0.0], 0.05, 0.0);
    add_to_role(&mut map, "signBase", true, false).append_transformed(&py_sb, pm);
    let mut py_b0 = GeometryBuilder::new();
    push_box_sized(&mut py_b0, [pw + 0.04, 0.1, pbd + 0.04], [0.0, LOT_Y + ph - 0.04, 0.0], 0.03, 0.0);
    add_to_role(&mut map, "brand0", true, false).append_transformed(&py_b0, pm);
    let mut py_b2 = GeometryBuilder::new();
    push_box_sized(&mut py_b2, [pw + 0.02, 0.07, pbd + 0.02], [0.0, LOT_Y + ph - pbh, 0.0], 0.02, 0.0);
    add_to_role(&mut map, "brand2", true, false).append_transformed(&py_b2, pm);
    let mut py_conc = GeometryBuilder::new();
    push_box_sized(&mut py_conc, [1.0, 0.18, 0.4], [0.0, LOT_Y, 0.0], 0.03, 0.0);
    add_to_role(&mut map, "concrete", true, false).append_transformed(&py_conc, pm);
    let py_fwd = Vec3::new(pay.sin(), 0.0, pay.cos());
    let py_center = Vec3::new(px, LOT_Y + ph - pbh * 0.5 - 0.02, pz);
    for rot_off in [0.0f32, std::f32::consts::PI] {
        let sign = if rot_off == 0.0 { 1.0 } else { -1.0 };
        textured_faces.push(TexturedFace {
            kind: TexturedKind::SignAtlas,
            pos: py_center + py_fwd * (sign * (pbd * 0.5 + 0.006)),
            rot_y: pay + rot_off,
            lean_x: 0.0,
            width: pw - 0.12,
            height: pbh - 0.22,
            uv_rect: uvs.pylon,
            role: "pylon",
            beat_group: 0,
            level: 0.95,
            reflect: true,
        });
    }

    // Curve Mirror (`ds`)
    let (cmx, cmz, cmh) = (-1.2f32, 5.74f32, 2.7f32);
    let cmm = Mat4::from_translation(Vec3::new(cmx, 0.0, cmz));
    let mut cm_pole = GeometryBuilder::new();
    push_cylinder_at(&mut cm_pole, 0.035, 0.035, cmh, [0.0, LOT_Y, 0.0], 8);
    push_segment_tube(&mut cm_pole, Vec3::new(0.0, LOT_Y + cmh - 0.1, 0.0), Vec3::new(0.2, LOT_Y + cmh - 0.1, -0.14), 0.025, 6);
    let disc_m = Mat4::from_translation(Vec3::new(0.26, LOT_Y + cmh - 0.1, -0.18))
        * Mat4::from_rotation_y(125.0 * VA)
        * Mat4::from_rotation_x(-12.0 * VA);
    push_torus(&mut cm_pole, 0.3, 0.035, 6, 20, disc_m);
    add_to_role(&mut map, "mirrorPole", true, false).append_transformed(&cm_pole, cmm);
    let mut cm_face = GeometryBuilder::new();
    push_cylinder(&mut cm_face, 0.29, 0.29, 0.02, 20, false, 0.0, std::f32::consts::TAU, cmm * disc_m * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2));
    add_to_role(&mut map, "metal", false, false).append_transformed(&cm_face, Mat4::IDENTITY);

    // Stop Sign (`fs`)
    let (ssx, ssz, ssh) = (1.95f32, 5.74f32, 2.4f32);
    let ssm = Mat4::from_translation(Vec3::new(ssx, 0.0, ssz)) * Mat4::from_rotation_y(60.0 * VA);
    let mut ss_met = GeometryBuilder::new();
    push_cylinder_at(&mut ss_met, 0.03, 0.03, ssh, [0.0, LOT_Y, 0.0], 8);
    add_to_role(&mut map, "metal", true, false).append_transformed(&ss_met, ssm);
    let tri_pts: Vec<Vec2> = (0..3)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 3.0;
            Vec2::new(a.cos() * 0.36, a.sin() * 0.36)
        })
        .collect();
    let mut ss_rim = GeometryBuilder::new();
    push_extruded_poly(&mut ss_rim, &tri_pts, 0.02, 0.015, Mat4::from_translation(Vec3::new(0.0, LOT_Y + ssh - 0.15, 0.03)));
    add_to_role(&mut map, "white", true, false).append_transformed(&ss_rim, ssm);
    let mut ss_red = GeometryBuilder::new();
    push_extruded_poly(
        &mut ss_red,
        &tri_pts,
        0.005,
        0.0,
        Mat4::from_translation(Vec3::new(0.0, LOT_Y + ssh - 0.15 - 0.012, 0.065)) * Mat4::from_scale(Vec3::splat(0.86)),
    );
    add_to_role(&mut map, "stopRed", true, false).append_transformed(&ss_red, ssm);

    // Trash Bins (`ps`)
    let tbm = Mat4::from_translation(Vec3::new(-3.55, 0.0, 0.68));
    for (ti, lid_role) in ["brand0", "brand2", "trim"].iter().enumerate() {
        let ox = (ti as f32 - 1.0) * 0.37;
        let mut bin = GeometryBuilder::new();
        push_box_sized(&mut bin, [0.34, 0.82, 0.36], [ox, LOT_Y, 0.0], 0.03, 0.0);
        add_to_role(&mut map, "acUnit", true, false).append_transformed(&bin, tbm);
        let mut lid = GeometryBuilder::new();
        push_box_sized(&mut lid, [0.36, 0.08, 0.38], [ox, LOT_Y + 0.82, 0.0], 0.03, 0.0);
        add_to_role(&mut map, lid_role, true, false).append_transformed(&lid, tbm);
    }

    // Umbrella stand & optional open umbrella (`ms`)
    let (usx, usz) = (-1.62f32, 0.68f32);
    push_box_sized(add_to_role(&mut map, "metal", true, false), [0.36, 0.5, 0.22], [usx, LOT_Y, usz], 0.02, 0.0);
    if umbrella_in_stand {
        for (ui, &ox) in [-0.09f32, 0.04, 0.11].iter().enumerate() {
            let role = if ui == 1 { "trim" } else { "umbrella" };
            let um = Mat4::from_translation(Vec3::new(usx + ox, LOT_Y + 0.4, usz + (ui as f32 - 1.0) * 0.04))
                * Mat4::from_rotation_z((ui as f32 - 1.0) * 0.12)
                * Mat4::from_rotation_x(std::f32::consts::PI);
            push_cylinder(add_to_role(&mut map, role, true, false), 0.0, 0.05, 0.72, 8, false, 0.0, std::f32::consts::TAU, um);
        }
    }
    if open_umbrella {
        let om = Mat4::from_translation(Vec3::new(usx - 0.75, LOT_Y + 0.32, usz + 0.55))
            * Mat4::from_euler(glam::EulerRot::XYZ, 0.9, 0.6, 0.4);
        push_cylinder(add_to_role(&mut map, "umbrella", true, false), 0.0, 0.48, 0.28, 8, true, 0.0, std::f32::consts::TAU, om);
        let mut sh = GeometryBuilder::new();
        push_segment_tube(&mut sh, Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.0, -0.45, 0.0), 0.01, 6);
        add_to_role(&mut map, "darkMetal", true, false).append_transformed(&sh, om);
    }

    // A-Frame Chalkboard (`hs`)
    let (afx, afz, af_rot, af_lean) = (0.95f32, 1.15f32, 30.0 * VA, 12.0 * VA);
    let afm = Mat4::from_translation(Vec3::new(afx, 0.0, afz)) * Mat4::from_rotation_y(af_rot);
    for side in [1.0f32, -1.0] {
        let pm = afm
            * Mat4::from_translation(Vec3::new(0.0, LOT_Y + af_lean.cos() * 0.82 * 0.5, side * af_lean.sin() * 0.82 * 0.5))
            * Mat4::from_rotation_x(side * -af_lean);
        push_rounded_box(add_to_role(&mut map, "darkMetal", true, false), 0.56, 0.82, 0.03, 0.012, 1, pm);
    }
    let af_fwd = Vec3::new(af_rot.sin(), 0.0, af_rot.cos());
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new(afx, LOT_Y + af_lean.cos() * 0.82 * 0.5, afz) + af_fwd * (af_lean.sin() * 0.82 * 0.5 + 0.02),
        rot_y: af_rot,
        lean_x: -af_lean,
        width: 0.5,
        height: 0.74,
        uv_rect: uvs.a_frame,
        role: "aFrame",
        beat_group: 0,
        level: 1.0,
        reflect: false,
    });

    // Bicycles (`gs`)
    let bike_slots = [(-4.5f32, 1.32f32), (-2.85, 1.36)];
    let (b0x, b0z) = bike_slots[bike_slot];
    push_bicycle(&mut map, Vec3::new(b0x, LOT_Y, b0z), std::f32::consts::PI + bike_yaw);
    if second_bike {
        let (b1x, b1z) = bike_slots[usize::from(bike_slot == 0)];
        push_bicycle(&mut map, Vec3::new(b1x, LOT_Y, b1z + 0.05), std::f32::consts::PI - bike_yaw * 0.7);
    }

    // Nobori Flags (`va`: 3 fluttering flags at front)
    for (fi, &fx) in [-3.25f32, -2.5, -1.78].iter().enumerate() {
        let fpos = Vec3::new(fx, LOT_Y, 1.9);
        let frot = 0.35f32;
        let fm = Mat4::from_translation(fpos) * Mat4::from_rotation_y(frot);
        let mut fp = GeometryBuilder::new();
        push_cylinder_at(&mut fp, 0.018, 0.022, 0.62 + 1.5 + 0.12, [0.0, 0.0, 0.0], 6);
        let arm_m = Mat4::from_translation(Vec3::new(0.25, 0.62 + 1.5 + 0.01, 0.0))
            * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2);
        push_cylinder(&mut fp, 0.012, 0.012, 0.50, 5, false, 0.0, std::f32::consts::TAU, arm_m);
        add_to_role(&mut map, "white", true, false).append_transformed(&fp, fm);
        let mut fbase = GeometryBuilder::new();
        push_cylinder_at(&mut fbase, 0.14, 0.16, 0.12, [0.0, 0.0, 0.0], 10);
        add_to_role(&mut map, "darkMetal", true, false).append_transformed(&fbase, fm);

        let flag_uv = match fi {
            0 => uvs.flag0,
            1 => uvs.flag1,
            _ => uvs.flag2,
        };
        textured_faces.push(TexturedFace {
            kind: TexturedKind::NoboriFlag(fi),
            pos: fpos + Vec3::new(frot.cos() * 0.23, 0.62 + 0.75, -frot.sin() * 0.23),
            rot_y: frot,
            lean_x: 0.0,
            width: 0.46,
            height: 1.5,
            uv_rect: flag_uv,
            role: "nobori",
            beat_group: 0,
            level: 1.0,
            reflect: false,
        });
    }

    // Collect batches
    for ((role, cast_shadow, reflect), geom) in map {
        if !geom.vertices.is_empty() {
            toon_batches.push(ToonBatch {
                role,
                geom,
                cast_shadow,
                reflect,
            });
        }
    }
    let mut glow_batches = Vec::new();
    for ((role, beat_group, reflect), geom) in glow_map {
        if !geom.vertices.is_empty() {
            glow_batches.push(GlowBatch {
                role,
                geom,
                beat_group,
                reflect,
            });
        }
    }

    let unit_box = {
        let mut g = GeometryBuilder::new();
        push_rounded_box(&mut g, 1.0, 1.0, 1.0, 0.0, 1, Mat4::IDENTITY);
        g
    };
    let unit_cyl = {
        let mut g = GeometryBuilder::new();
        push_cylinder(&mut g, 0.5, 0.5, 1.0, 8, false, 0.0, std::f32::consts::TAU, Mat4::IDENTITY);
        g
    };
    let instanced_batches = vec![
        InstancedBatch {
            geom: unit_box.clone(),
            instances: prod_boxes,
            gloss: [0.16, 0.42],
            cast_shadow: false,
            unlit_glow: false,
            reflect: false,
        },
        InstancedBatch {
            geom: unit_cyl.clone(),
            instances: bottle_insts,
            gloss: [0.16, 0.42],
            cast_shadow: false,
            unlit_glow: false,
            reflect: false,
        },
        InstancedBatch {
            geom: unit_box,
            instances: mag_insts,
            gloss: [0.16, 0.42],
            cast_shadow: false,
            unlit_glow: false,
            reflect: false,
        },
        InstancedBatch {
            geom: unit_cyl,
            instances: can_insts,
            gloss: [0.16, 0.42],
            cast_shadow: false,
            unlit_glow: false,
            reflect: false,
        },
    ];

    // Lights & Pools (`So`)
    let lights = vec![
        ScenePointLight {
            pos: Vec3::new(-3.2, BWALL_H - 0.45, -1.6),
            dir: Vec3::NEG_Y,
            cos_cut: -1.0,
            penumbra: 0.0,
            distance: 9.0,
            key: "interiorLight",
            base_intensity: 9.0,
            kind: LightGroupKind::Interior,
        },
        ScenePointLight {
            pos: Vec3::new(-1.0, BWALL_H - 0.45, -3.6),
            dir: Vec3::NEG_Y,
            cos_cut: -1.0,
            penumbra: 0.0,
            distance: 9.0,
            key: "interiorLight",
            base_intensity: 8.0,
            kind: LightGroupKind::Interior,
        },
        ScenePointLight {
            pos: Vec3::new(-2.8, 1.9, BZ1 + 0.9),
            dir: Vec3::NEG_Y,
            cos_cut: -1.0,
            penumbra: 0.0,
            distance: 6.0,
            key: "spillLight",
            base_intensity: 4.2,
            kind: LightGroupKind::Interior,
        },
        ScenePointLight {
            pos: Vec3::new(BX1 + 0.9, 1.9, -0.9),
            dir: Vec3::NEG_Y,
            cos_cut: -1.0,
            penumbra: 0.0,
            distance: 6.0,
            key: "spillLight",
            base_intensity: 3.6,
            kind: LightGroupKind::Interior,
        },
        ScenePointLight {
            pos: lamp_head,
            dir: (Vec3::new(lamp_head.x - 0.3, 0.0, lamp_head.z) - lamp_head).normalize(),
            cos_cut: 0.95f32.cos(),
            penumbra: 0.65,
            distance: 9.0,
            key: "streetLight",
            base_intensity: 26.0,
            kind: LightGroupKind::Street,
        },
        ScenePointLight {
            pos: Vec3::new(0.82 + 0.74 + 0.5, 1.3, -3.775),
            dir: Vec3::NEG_Y,
            cos_cut: -1.0,
            penumbra: 0.0,
            distance: 3.2,
            key: "vendingLight",
            base_intensity: 2.4,
            kind: LightGroupKind::Vending,
        },
    ];

    let light_pools = vec![
        LightPoolSpec {
            pos: Vec3::new((BFRONT_PILLAR_END + BX1) * 0.5, LOT_Y + 0.006, BZ1 + 1.0),
            size: [BX1 - BFRONT_PILLAR_END + 0.6, 2.0],
            rot_y: 0.0,
            key: "spillLight",
            level: 0.5,
            round: false,
            is_street: false,
            is_interior: true,
        },
        LightPoolSpec {
            pos: Vec3::new(door_cx, LOT_Y + 0.006, BZ1 + 0.95),
            size: [2.2, 1.7],
            rot_y: 0.0,
            key: "spillLight",
            level: 0.42,
            round: true,
            is_street: false,
            is_interior: true,
        },
        LightPoolSpec {
            pos: Vec3::new(BX1 + 0.85, LOT_Y + 0.006, (BRIGHT_GLASS_END + BZ1) * 0.5),
            size: [3.6, 1.6],
            rot_y: std::f32::consts::FRAC_PI_2,
            key: "spillLight",
            level: 0.42,
            round: false,
            is_street: false,
            is_interior: true,
        },
        LightPoolSpec {
            pos: Vec3::new(lamp_head.x - 0.3, ROAD_Y + 0.016, lamp_head.z),
            size: [3.4, 3.4],
            rot_y: 0.0,
            key: "streetLight",
            level: 0.55,
            round: true,
            is_street: true,
            is_interior: false,
        },
        LightPoolSpec {
            pos: Vec3::new(0.82 + 0.74 + 0.6, LOT_Y + 0.006, -3.775),
            size: [1.4, 2.4],
            rot_y: 0.0,
            key: "vendingLight",
            level: 0.32,
            round: true,
            is_street: false,
            is_interior: false,
        },
    ];

    let light_cones = vec![LightConeSpec {
        apex: lamp_head,
        target: Vec3::new(lamp_head.x - 0.2, ROAD_Y, lamp_head.z),
        radius: 1.65,
        gain: 1.0,
        color_key: "streetLight",
    }];

    let steam_sources = vec![
        SteamSourceSpec {
            pos: Vec3::new(-2.4, ROAD_Y + 0.02, 4.15),
            puffs: 7,
            period: 4.4,
            size: 1.0,
        },
        SteamSourceSpec {
            pos: Vec3::new(-0.22, BROOF_TOP + 0.68, -4.55),
            puffs: 5,
            period: 3.3,
            size: 0.6,
        },
    ];

    // Framing points (`Is`)
    let mut framing_points = Vec::new();
    for x in [-half, half] {
        for z in [-half, half] {
            framing_points.push(Vec3::new(x, 0.0, z));
            if (x - z).abs() > 0.1 || x < 0.0 {
                framing_points.push(Vec3::new(x, -0.6, z));
            }
        }
    }
    let tn_y = BOARD_Y0 + BOARD_H + 0.6;
    for c in &tower_corners {
        framing_points.push(Vec3::new(c.x, tn_y, c.z));
    }
    framing_points.push(Vec3::new(px, ph + 0.3, pz));
    framing_points.push(Vec3::new(BX0, BPARAPET_TOP, BZ0));

    // Drips (`Ls`)
    let mut drips = Vec::new();
    let mut drng = SeedRng::from_str(&format!("konbini:drips:{seed}"));
    let mut x = BX0 + 0.3;
    while x < BX1 {
        drips.push(DripSpec {
            x: x + (drng.next_f32() - 0.5) * 0.12,
            z: BZ1 + FASCIA_D + 0.07,
            from: FASCIA_Y0 - 0.02,
            to: LOT_Y,
            period: 1.1 + drng.next_f32() * 1.8,
            phase: drng.next_f32(),
        });
        x += 0.42;
    }
    let mut z = BZ1;
    while z > BZ0 + 0.5 {
        drips.push(DripSpec {
            x: BX1 + FASCIA_D + 0.07,
            z: z + (drng.next_f32() - 0.5) * 0.12,
            from: FASCIA_Y0 - 0.02,
            to: LOT_Y,
            period: 1.1 + drng.next_f32() * 1.8,
            phase: drng.next_f32(),
        });
        z -= 0.45;
    }
    for i in 0..4 {
        drips.push(DripSpec {
            x: BX0 - 0.12 + (drng.next_f32() - 0.5) * 0.04,
            z: BZ1 + 0.06,
            from: LOT_Y + 0.08,
            to: LOT_Y,
            period: 0.32 + drng.next_f32() * 0.12,
            phase: i as f32 / 4.0,
        });
    }

    // Door opening events (`_o`: paragraph breaks + quiet interlude opens)
    let mut door_events = Vec::new();
    let non_empty: Vec<&LyricLine> = lines.iter().filter(|l| !l.full_text.trim().is_empty()).collect();
    for i in 1..non_empty.len() {
        let gap = non_empty[i].start - non_empty[i - 1].end;
        if gap > 2.2 || is_chorus_line(non_empty[i]) != is_chorus_line(non_empty[i - 1]) {
            door_events.push((non_empty[i].start - 0.7).max(0.0));
        }
    }
    door_events.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut filtered_doors: Vec<f32> = Vec::new();
    for e in door_events {
        if filtered_doors.last().is_none_or(|&prev| e - prev >= 4.35) {
            filtered_doors.push(e);
        }
    }

    let board_fwd = Vec3::new(BOARD_AZ.sin(), 0.0, BOARD_AZ.cos());
    let focus_point = Vec3::new(BOARD_CX, BOARD_Y0 + BOARD_H * 0.5, BOARD_CZ) + board_fwd * apothem;
    let glint_b = Vec3::new(BOARD_CX, BOARD_Y0 + BOARD_H * 0.55, BOARD_CZ) + board_fwd * (apothem + 0.8);

    BuiltMachiStage {
        framing_points,
        default_view: CameraView {
            azimuth: 45.0 * VA,
            elevation: 31.0 * VA,
            zoom: 1.58,
        },
        focus_point,
        reflection_plane_y: 0.06,
        toon_batches,
        glass_batch,
        instanced_batches,
        glow_batches,
        wet_surfaces,
        textured_faces,
        doors,
        fans,
        bulbs: Vec::new(),
        lights,
        light_pools,
        light_cones,
        steam_sources,
        roofs: vec![RoofBox {
            x0: BX0 - BOVERHANG,
            z0: BZ0 - BOVERHANG,
            x1: BX1 + BOVERHANG,
            z1: BZ1 + BOVERHANG,
            y: BROOF_TOP,
        }],
        drips,
        glints: [
            GlintLight {
                pos: Vec3::new(lamp_head.x - 0.2, 2.4, lamp_head.z),
                radius: 1.7,
            },
            GlintLight {
                pos: Vec3::new((BFRONT_PILLAR_END + BX1) * 0.5, 1.5, BZ1 + 0.9),
                radius: 2.0,
            },
            GlintLight {
                pos: glint_b,
                radius: 2.1,
            },
        ],
        puddle_offset,
        puddle_amount,
        wind_yaw,
        wind_slant,
        traffic_lanes: vec![
            CarLane { from: [-8.0, 3.12], to: [8.0, 3.12] },
            CarLane { from: [8.0, 4.38], to: [-8.0, 4.38] },
            CarLane { from: [3.12, 8.0], to: [3.12, -8.0] },
            CarLane { from: [4.38, -8.0], to: [4.38, 8.0] },
        ],
        traffic_road_y: ROAD_Y,
        glow_a: [(BFRONT_PILLAR_END + BX1) * 0.5 + 0.6, 0.0, BZ1 + 0.9, 3.4],
        glow_b: [lamp_head.x, 0.0, lamp_head.z, 2.3],
        glow_a_key: "interiorLight",
        glow_b_key: "streetLight",
        half_extent: 6.0,
        ground_y: LOT_Y * 0.5,
        led_fallback_title: "KONBINI",
        door_events: filtered_doors,
        door_interval,
        door_phase,
        fan_speed,
        has_traffic: true,
        hazard_active_in_seed: false,
    }
}
