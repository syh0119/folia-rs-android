//! 1:1 Kowloon (Walled City Alley) 3D diorama scene builder from `createMachiRuntime.js` (L7685-10654).

use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};

use crate::machi_upstream::geom3d::{
    CameraView, GeometryBuilder, push_box_bounds, push_box_sized, push_catenary_wire,
    push_cylinder, push_cylinder_at, push_plane, push_rounded_box, push_segment_tube,
    push_sphere_arc,
};
use crate::machi_upstream::palette::SeedRng;
use crate::machi_upstream::scene_common::{
    BuiltMachiStage, ColoredBoxInstance, DripSpec, GlintLight, GlowBatch, InstancedBatch,
    LightConeSpec, LightGroupKind, LightPoolSpec, RoofBox, ScenePointLight, SteamSourceSpec,
    TexturedFace, TexturedKind, ToonBatch, WetSurface, add_plane_face, add_to_role, build_plinth,
};
use crate::machi_upstream::text_atlas::SignUvRects;

const VS: f32 = std::f32::consts::PI / 180.0;
const GROUND_Y: f32 = 0.04;
const FLOOR_Y: f32 = 0.14;
const BAR_X0: f32 = -2.25;
const BAR_X1: f32 = 2.65;
const BAR_BACK: f32 = -2.05;
const BAR_GLASS: f32 = -1.78;
const BAR_FRONT: f32 = -1.7;
const BAR_CEIL: f32 = 2.8;
const BAR_DOOR: [f32; 2] = [0.85, 1.75];

const SCREEN_POS: [f32; 3] = [-0.35, 1.65, -1.66];
const SCREEN_W: f32 = 2.1;
const SCREEN_H: f32 = 1.05;
const TICKER_POS: [f32; 3] = [-0.35, 2.38, -1.66];
const TICKER_W: f32 = 2.1;
const TICKER_H: f32 = 0.19;
const BARSIGN_POS: [f32; 3] = [0.2, 2.74, -1.65];
const BARSIGN_W: f32 = 3.6;
const BARSIGN_H: f32 = 0.45;

#[derive(Clone, Copy)]
struct BlockDef {
    name: &'static str,
    x0: f32,
    x1: f32,
    z0: f32,
    z1: f32,
    h: f32,
    wall: &'static str,
    hollow: Option<[f32; 4]>, // [x0, x1, y1, z0]
}

const BLOCKS: [BlockDef; 9] = [
    BlockDef { name: "L0", x0: -5.8, x1: -3.25, z0: -5.8, z1: -1.8, h: 6.4, wall: "wallA", hollow: None },
    BlockDef { name: "L1", x0: -5.7, x1: -3.2, z0: -1.8, z1: -0.2, h: 5.5, wall: "wallB", hollow: None },
    BlockDef { name: "L2", x0: -5.8, x1: -3.15, z0: -0.2, z1: 1.3, h: 7.4, wall: "wallC", hollow: None },
    BlockDef { name: "L3", x0: -5.7, x1: -3.25, z0: 1.3, z1: 2.95, h: 4.8, wall: "wallD", hollow: None },
    BlockDef { name: "L4", x0: -5.8, x1: -3.2, z0: 2.95, z1: 4.55, h: 6.2, wall: "wallA", hollow: None },
    BlockDef { name: "L5", x0: -5.7, x1: -3.75, z0: 4.55, z1: 5.8, h: 5.0, wall: "wallE", hollow: None },
    BlockDef { name: "B0", x0: -3.25, x1: -1.65, z0: -5.8, z1: -1.8, h: 5.8, wall: "wallD", hollow: None },
    BlockDef { name: "B0b", x0: -1.65, x1: -0.25, z0: -5.8, z1: -2.05, h: 5.8, wall: "wallE", hollow: None },
    BlockDef { name: "B1", x0: -0.25, x1: 4.2, z0: -5.8, z1: -2.05, h: 6.5, wall: "wallB", hollow: Some([-2.25, 2.65, 2.8, -2.05]) },
];

const BLOCK_B2: BlockDef = BlockDef {
    name: "B2",
    x0: 4.2,
    x1: 5.95,
    z0: -5.8,
    z1: -2.1,
    h: 5.2,
    wall: "wallC",
    hollow: None,
};

struct SignBoardDef {
    axis_x: bool,
    wall: f32,
    tip: f32,
    y0: f32,
    y1: f32,
    at: f32,
    vertical: bool,
    role: u8, // 0=shop, 1=artist
}

const HANG_SIGNS: [SignBoardDef; 9] = [
    SignBoardDef { axis_x: true, wall: -3.2, tip: -1.5, y0: 2.95, y1: 5.8, at: 0.75, vertical: true, role: 1 },
    SignBoardDef { axis_x: true, wall: -3.25, tip: -1.9, y0: 3.15, y1: 4.05, at: -0.95, vertical: false, role: 0 },
    SignBoardDef { axis_x: false, wall: -2.05, tip: -1.25, y0: 3.2, y1: 4.9, at: 1.55, vertical: true, role: 0 },
    SignBoardDef { axis_x: false, wall: -2.05, tip: -1.3, y0: 3.6, y1: 5.4, at: 3.1, vertical: true, role: 0 },
    SignBoardDef { axis_x: true, wall: -3.2, tip: -1.45, y0: 3.45, y1: 4.2, at: 2.25, vertical: false, role: 0 },
    SignBoardDef { axis_x: true, wall: -3.2, tip: -1.95, y0: 4.45, y1: 5.05, at: 1.5, vertical: false, role: 0 },
    SignBoardDef { axis_x: true, wall: -3.75, tip: -3.1, y0: 2.6, y1: 3.75, at: 5.25, vertical: true, role: 0 },
    SignBoardDef { axis_x: false, wall: -2.05, tip: -1.3, y0: 3.4, y1: 5.7, at: -0.72, vertical: true, role: 0 },
    SignBoardDef { axis_x: false, wall: -1.8, tip: -1.25, y0: 4.0, y1: 5.5, at: -2.2, vertical: true, role: 0 },
];

const HOLO_POS: [f32; 3] = [0.9, 3.0, 2.3];
const HOLO_ROT_Y: f32 = 30.0 * VS;
const STALL: [f32; 7] = [4.1, 5.85, 1.3, 2.25, 1.0, 2.1, 2.35]; // x0, x1, z0, z1, counter, back, canopy
const POLE: [f32; 5] = [5.55, -1.15, 7.0, 1.25, 5.05]; // x, z, h, arm, lampY

pub fn build_kowloon_stage(seed: &str, uvs: &SignUvRects) -> BuiltMachiStage {
    let mut rng = SeedRng::from_str(&format!("kowloon:{seed}"));
    let puddle_offset = [rng.range(-40.0, 40.0), rng.range(-40.0, 40.0)];
    let puddle_amount = rng.range(0.5, 0.75);
    let wind_yaw = rng.range(-0.6, 0.6);
    let wind_slant = rng.range(0.06, 0.18);

    let mut toon_batches = Vec::new();
    build_plinth(&mut toon_batches);

    let mut map: BTreeMap<(&'static str, bool, bool), GeometryBuilder> = BTreeMap::new();
    let mut glass_batch = GeometryBuilder::new();
    let mut glow_map: BTreeMap<(&'static str, usize, bool), GeometryBuilder> = BTreeMap::new();
    let mut textured_faces = Vec::new();
    let mut drips = Vec::new();

    // Alley curbs & drains (`Qc`)
    let drain_r = add_to_role(&mut map, "drain", true, false);
    for b in BLOCKS.iter().filter(|b| b.name.starts_with('L')) {
        let z0 = b.z0.max(-1.8);
        if b.z1 > z0 {
            push_box_bounds(drain_r, b.x1, b.x1 + 0.22, 0.0, GROUND_Y + 0.004, z0, b.z1, 0.0);
        }
    }
    let curb_r = add_to_role(&mut map, "curb", true, false);
    for b in BLOCKS.iter().filter(|b| b.name.starts_with('L')) {
        let z0 = b.z0.max(-1.8);
        if b.z1 > z0 {
            push_box_bounds(curb_r, b.x1 + 0.22, b.x1 + 0.28, 0.0, GROUND_Y + 0.05, z0, b.z1, 0.01);
        }
    }
    push_cylinder_at(add_to_role(&mut map, "darkMetal", false, false), 0.32, 0.32, 0.02, [1.6, GROUND_Y, 4.1], 20);

    // Wet alley surface
    let half = 6.0f32;
    let wet_surfaces = vec![WetSurface {
        x0: -half,
        x1: half,
        z0: -half,
        z1: half,
        y: GROUND_Y + 0.002,
        puddle_bias: 0.0,
    }];

    // Walled City Blocks + Windows + ACs + Cages + Laundry + Rooftop Tanks/Antennas (`_c`)
    let all_blocks: Vec<BlockDef> = BLOCKS.iter().copied().chain(std::iter::once(BLOCK_B2)).collect();
    let mut lit_win_insts = Vec::new();
    let mut dark_win_insts = Vec::new();
    let mut laundry_insts = Vec::new();
    let win_colors = ["barBack", "cafeLight", "shopGlow", "pharmacy", "neonPink", "neonCyan"];
    let laundry_colors = ["white", "brand0", "stopRed", "caution", "neonPink", "brand2", "metal", "stallGreen"];

    let inside_any_block = |p: Vec3| -> bool {
        all_blocks.iter().any(|b| {
            p.x > b.x0 + 0.01 && p.x < b.x1 - 0.01 && p.z > b.z0 + 0.01 && p.z < b.z1 - 0.01 && p.y < b.h - 0.01
        })
    };

    let mut brng = SeedRng::from_str(&format!("kowloon:blocks:{seed}"));
    for b in &all_blocks {
        let wall = add_to_role(&mut map, b.wall, true, true);
        if let Some(h) = b.hollow {
            push_box_bounds(wall, b.x0, b.x1, h[2], b.h, b.z0, b.z1, 0.02);
            push_box_bounds(wall, b.x0, b.x1, 0.0, h[2], b.z0, h[3], 0.02);
            push_box_bounds(wall, b.x0, h[0], 0.0, h[2], h[3], b.z1, 0.02);
            push_box_bounds(wall, h[1], b.x1, 0.0, h[2], h[3], b.z1, 0.02);
        } else {
            push_box_bounds(wall, b.x0, b.x1, 0.0, b.h, b.z0, b.z1, 0.02);
        }

        // 3 exposed faces: +Z, +X, -X
        let faces = [
            (Vec3::new(b.x0, 0.0, b.z1), Vec3::X, Vec3::Z, b.x1 - b.x0, 0.0f32),
            (Vec3::new(b.x1, 0.0, b.z1), Vec3::NEG_Z, Vec3::X, b.z1 - b.z0, std::f32::consts::FRAC_PI_2),
            (Vec3::new(b.x0, 0.0, b.z0), Vec3::Z, Vec3::NEG_X, b.z1 - b.z0, -std::f32::consts::FRAC_PI_2),
        ];
        for (origin, along, normal, width, rot_y) in faces {
            let face_pt = |a: f32, y: f32, n_off: f32| origin + along * a + Vec3::Y * y + normal * n_off;
            let mid = face_pt(width * 0.5, b.h - 0.5, 0.2);
            let outer = mid.x.abs() > 6.0 || mid.z.abs() > 6.0;

            let mut fy = 2.85f32;
            while fy < b.h - 0.3 {
                let sm = Mat4::from_translation(face_pt(width * 0.5, fy, 0.0)) * Mat4::from_rotation_y(rot_y);
                push_rounded_box(add_to_role(&mut map, "slab", true, false), width, 0.06, 0.1, 0.0, 1, sm);
                if !outer && brng.next_f32() < 0.14 {
                    let sw = (width - 0.2).min(0.9 + brng.next_f32() * 1.6);
                    let so = 0.1 + sw * 0.5 + brng.next_f32() * (width - 0.2 - sw).max(0.0);
                    let sp = face_pt(so, fy + 0.05, 0.06);
                    if !inside_any_block(face_pt(so, fy + 0.1, 0.15)) {
                        let stm = Mat4::from_translation(sp) * Mat4::from_rotation_y(rot_y);
                        let (role, bg) = if brng.next_f32() < 0.55 { ("neonPink", 1) } else { ("neonCyan", 2) };
                        push_rounded_box(glow_map.entry((role, bg, true)).or_default(), sw, 0.035, 0.03, 0.0, 1, stm);
                    }
                }
                fy += 1.35;
            }

            // Pipes
            let cols = (((width - 0.2) / 0.64).floor() as usize).max(1);
            let col_w = width / cols as f32;
            let pipe_cnt = 1 + (brng.next_f32() * 2.0) as usize;
            for _ in 0..pipe_cnt {
                let u = brng.next_f32();
                let ax = if cols > 1 { (1 + (u * (cols - 1) as f32) as usize) as f32 * col_w } else if u < 0.5 { 0.12 } else { width - 0.12 };
                if !inside_any_block(face_pt(ax, b.h - 0.4, 0.12)) {
                    let pbase = face_pt(ax, 0.0, 0.09);
                    push_cylinder_at(add_to_role(&mut map, "pipe", true, false), 0.045, 0.045, b.h - 0.1, [pbase.x, 0.0, pbase.z], 6);
                }
            }

            // Window bays + cages + ACs + bamboo laundry
            let mut wy = 2.85f32;
            while wy + 0.85 <= b.h - 0.15 {
                for ci in 0..cols {
                    let hx = (ci as f32 + 0.5) * col_w + (brng.next_f32() - 0.5) * 0.08;
                    let cy = wy + 0.55;
                    if inside_any_block(face_pt(hx, cy, 0.12)) || (b.name == "B1" && cy < 3.0) {
                        continue;
                    }
                    let fm = Mat4::from_translation(face_pt(hx, cy, 0.0)) * Mat4::from_rotation_y(rot_y);
                    push_rounded_box(add_to_role(&mut map, "windowFrame", true, false), 0.46, 0.6, 0.06, 0.0, 1, fm);
                    let sm = Mat4::from_translation(face_pt(hx, cy - 0.31, 0.02)) * Mat4::from_rotation_y(rot_y);
                    push_rounded_box(add_to_role(&mut map, "slab", true, false), 0.52, 0.04, 0.12, 0.0, 1, sm);

                    let win_m = Mat4::from_scale_rotation_translation(
                        Vec3::new(0.36, 0.48, 1.0),
                        Quat::from_rotation_y(rot_y),
                        face_pt(hx, cy, 0.035),
                    );
                    if brng.next_f32() < 0.46 {
                        lit_win_insts.push(ColoredBoxInstance {
                            mat: win_m,
                            color_role: win_colors[(brng.next_f32() * 6.0) as usize % 6],
                            shade: 1.0,
                        });
                    } else {
                        dark_win_insts.push(ColoredBoxInstance {
                            mat: win_m,
                            color_role: "windowDark",
                            shade: 1.0,
                        });
                    }

                    if !outer {
                        let roll = brng.next_f32();
                        if roll < 0.34 {
                            // Window cage
                            let role = if brng.next_f32() < 0.35 { "rust" } else { "cage" };
                            let cg = add_to_role(&mut map, role, true, false);
                            let cm = Mat4::from_translation(face_pt(hx, cy, 0.12)) * Mat4::from_rotation_y(rot_y);
                            push_rounded_box(cg, 0.54, 0.03, 0.24, 0.0, 1, cm * Mat4::from_translation(Vec3::new(0.0, 0.34, 0.0)));
                            push_rounded_box(cg, 0.54, 0.03, 0.24, 0.0, 1, cm * Mat4::from_translation(Vec3::new(0.0, -0.34, 0.0)));
                            for bx in [-0.25f32, -0.125, 0.0, 0.125, 0.25] {
                                push_rounded_box(cg, 0.02, 0.68, 0.02, 0.0, 1, cm * Mat4::from_translation(Vec3::new(bx, 0.0, 0.12)));
                            }
                        } else if roll < 0.68 {
                            // AC unit + drip
                            let ay = cy - 0.57;
                            let acm = Mat4::from_translation(face_pt(hx, ay, 0.16)) * Mat4::from_rotation_y(rot_y);
                            push_rounded_box(add_to_role(&mut map, "ac", true, false), 0.42, 0.3, 0.32, 0.0, 1, acm);
                            let agm = Mat4::from_translation(face_pt(hx - 0.04, ay, 0.325)) * Mat4::from_rotation_y(rot_y);
                            push_rounded_box(add_to_role(&mut map, "acGrille", true, false), 0.28, 0.2, 0.02, 0.0, 1, agm);
                            if drips.len() < 28 && brng.next_f32() < 0.6 {
                                let dp = face_pt(hx + 0.12, ay - 0.15, 0.3);
                                drips.push(DripSpec {
                                    x: dp.x,
                                    z: dp.z,
                                    from: ay - 0.15,
                                    to: GROUND_Y,
                                    period: 1.4 + brng.next_f32() * 2.2,
                                    phase: brng.next_f32(),
                                });
                            }
                        } else if roll < 0.80 {
                            // Bamboo laundry pole + clothes
                            let ly = cy + 0.38;
                            push_segment_tube(add_to_role(&mut map, "bamboo", false, false), face_pt(hx, ly, 0.02), face_pt(hx, ly, 0.95), 0.014, 5);
                            for li in 0..2 {
                                let cw = 0.18 + brng.next_f32() * 0.1;
                                let ch = 0.28 + brng.next_f32() * 0.16;
                                let lp = face_pt(hx, ly - ch * 0.5 - 0.01, 0.26 + li as f32 * 0.34);
                                laundry_insts.push(ColoredBoxInstance {
                                    mat: Mat4::from_scale_rotation_translation(
                                        Vec3::new(cw, ch, 0.018),
                                        Quat::from_rotation_y(rot_y + std::f32::consts::FRAC_PI_2),
                                        lp,
                                    ),
                                    color_role: laundry_colors[(brng.next_f32() * 8.0) as usize % 8],
                                    shade: 1.0,
                                });
                            }
                        }
                    }
                }
                wy += 1.35;
            }
        }

        // Roof & Parapets + Rooftop Tanks/Antennas/Shacks
        let rh = b.h;
        push_box_bounds(add_to_role(&mut map, "roofTar", true, false), b.x0 + 0.06, b.x1 - 0.06, rh, rh + 0.03, b.z0 + 0.06, b.z1 - 0.06, 0.01);
        let par = add_to_role(&mut map, "slab", true, false);
        push_box_bounds(par, b.x0, b.x1, rh, rh + 0.26, b.z1 - 0.08, b.z1, 0.01);
        push_box_bounds(par, b.x0, b.x1, rh, rh + 0.26, b.z0, b.z0 + 0.08, 0.01);
        push_box_bounds(par, b.x0, b.x0 + 0.08, rh, rh + 0.26, b.z0, b.z1, 0.01);
        push_box_bounds(par, b.x1 - 0.08, b.x1, rh, rh + 0.26, b.z0, b.z1, 0.01);

        let r_base = rh + 0.03;
        let mut rx = b.x0 + 0.6;
        while rx < b.x1 - 0.4 {
            let mut rz = b.z0 + 0.6;
            while rz < b.z1 - 0.4 {
                let px = (rx + (brng.next_f32() - 0.5) * 0.4).clamp(b.x0 + 0.45, b.x1 - 0.45);
                let pz = (rz + (brng.next_f32() - 0.5) * 0.4).clamp(b.z0 + 0.45, b.z1 - 0.45);
                let roll = brng.next_f32();
                if roll < 0.22 {
                    for &(ox, oz) in &[(-0.22f32, -0.22f32), (0.22, -0.22), (-0.22, 0.22), (0.22, 0.22)] {
                        push_box_sized(add_to_role(&mut map, "antenna", true, false), [0.05, 0.36, 0.05], [px + ox, r_base, pz + oz], 0.0, 0.0);
                    }
                    push_cylinder_at(add_to_role(&mut map, "tank", true, false), 0.33, 0.33, 0.6, [px, r_base + 0.36, pz], 14);
                } else if roll < 0.36 && b.x1 - b.x0 > 1.6 && b.z1 - b.z0 > 1.6 {
                    let srole = if brng.next_f32() < 0.5 { "wallD" } else { "shutter" };
                    push_box_sized(add_to_role(&mut map, srole, true, false), [1.0, 0.85, 0.85], [px, r_base, pz], 0.02, 0.0);
                    push_box_sized(add_to_role(&mut map, "roofTar", true, false), [1.12, 0.05, 0.98], [px, r_base + 0.85, pz], 0.01, 0.0);
                } else if roll < 0.68 {
                    let ah = 0.9 + brng.next_f32() * 0.6;
                    push_cylinder_at(add_to_role(&mut map, "antenna", true, false), 0.018, 0.018, ah, [px, r_base, pz], 5);
                    let arot = brng.next_f32() * std::f32::consts::PI;
                    for (bi, &bh) in [0.55f32, 0.75, 0.92].iter().enumerate() {
                        push_box_sized(add_to_role(&mut map, "antenna", true, false), [0.62 - bi as f32 * 0.12, 0.016, 0.016], [px, r_base + ah * bh, pz], 0.0, arot);
                    }
                } else if roll < 0.80 {
                    push_box_sized(add_to_role(&mut map, "ac", true, false), [0.62, 0.48, 0.48], [px, r_base, pz], 0.02, 0.0);
                }
                rz += 0.95;
            }
            rx += 0.95;
        }
    }

    // Ground Floor Bar (`rc`)
    push_box_bounds(add_to_role(&mut map, "barFloor", true, true), BAR_X0, BAR_X1, 0.0, FLOOR_Y, BAR_BACK, BAR_GLASS, 0.005);
    let bw = add_to_role(&mut map, "barWall", true, true);
    push_box_bounds(bw, BAR_X0, BAR_X1, BAR_CEIL - 0.05, BAR_CEIL, BAR_BACK, BAR_GLASS, 0.0);
    push_box_bounds(bw, BAR_X0, BAR_X0 + 0.04, FLOOR_Y, BAR_CEIL, BAR_BACK, BAR_GLASS, 0.0);
    push_box_bounds(bw, BAR_X1 - 0.04, BAR_X1, FLOOR_Y, BAR_CEIL, BAR_BACK, BAR_GLASS, 0.0);
    push_box_bounds(bw, BAR_X0, BAR_X1, FLOOR_Y, BAR_CEIL, BAR_BACK, BAR_BACK + 0.04, 0.0);
    push_box_bounds(add_to_role(&mut map, "slab", true, true), BAR_DOOR[0] - 0.1, BAR_DOOR[1] + 0.1, 0.0, FLOOR_Y, BAR_GLASS, BAR_FRONT + 0.3, 0.01);
    let bf = add_to_role(&mut map, "barFrame", true, true);
    push_box_bounds(bf, BAR_X0 - 0.22, BAR_X0 + 0.01, 0.0, BAR_CEIL, BAR_GLASS - 0.02, BAR_FRONT + 0.03, 0.01);
    push_box_bounds(bf, BAR_X1 - 0.01, BAR_X1 + 0.22, 0.0, BAR_CEIL, BAR_GLASS - 0.02, BAR_FRONT + 0.03, 0.01);
    push_box_bounds(bf, BAR_X0, BAR_DOOR[0], 0.0, 0.36, BAR_GLASS - 0.06, BAR_GLASS + 0.04, 0.01);
    push_box_bounds(bf, BAR_X0, BAR_X1, 2.32, 2.4, BAR_GLASS - 0.06, BAR_GLASS + 0.04, 0.01);

    add_plane_face(&mut glass_batch, Vec3::new((BAR_X0 + BAR_DOOR[0]) * 0.5, 1.34, BAR_GLASS), 0.0, BAR_DOOR[0] - BAR_X0, 1.96);
    add_plane_face(&mut glass_batch, Vec3::new((BAR_DOOR[0] + BAR_DOOR[1]) * 0.5, (FLOOR_Y + 0.12 + 2.32) * 0.5, BAR_GLASS), 0.0, BAR_DOOR[1] - BAR_DOOR[0] - 0.14, 2.32 - FLOOR_Y - 0.12);
    for i in 0..=3 {
        let mx = BAR_X0 + (BAR_DOOR[0] - BAR_X0) * (i as f32 / 3.0);
        push_box_bounds(bf, mx - 0.03, mx + 0.03, 0.36, 2.32, BAR_GLASS - 0.04, BAR_GLASS + 0.03, 0.01);
    }
    push_box_bounds(glow_map.entry(("barBack", 0, true)).or_default(), BAR_X0 + 0.35, 1.15, 1.0, 2.55, BAR_BACK + 0.04, BAR_BACK + 0.06, 0.0);
    for sy in [1.05f32, 1.55, 2.05] {
        push_box_bounds(add_to_role(&mut map, "counterTop", true, true), BAR_X0 + 0.35, 1.15, sy - 0.03, sy, BAR_BACK + 0.06, BAR_BACK + 0.3, 0.005);
    }
    // Bar Counter, Stools, Jukebox, Pendant Globes
    push_box_bounds(add_to_role(&mut map, "counter", true, true), -2.05, 1.0, FLOOR_Y, 0.99, -1.5, -1.0, 0.02);
    push_box_bounds(add_to_role(&mut map, "counterTop", true, true), -2.11, 1.06, 0.99, 1.04, -1.54, -0.9, 0.015);
    push_box_bounds(glow_map.entry(("neonCyan", 0, true)).or_default(), -2.05, 1.0, 0.93, 0.96, -0.995, -0.97, 0.0);
    push_box_bounds(add_to_role(&mut map, "chrome", true, true), -2.0, 0.95, 0.22, 0.25, -0.92, -0.89, 0.01);
    for si in 0..5 {
        let sx = -1.75 + 2.45 * (si as f32 / 4.0);
        let sz = -0.58;
        push_cylinder_at(add_to_role(&mut map, "chrome", true, true), 0.15, 0.15, 0.03, [sx, FLOOR_Y, sz], 12);
        push_cylinder_at(add_to_role(&mut map, "chrome", true, true), 0.025, 0.025, 0.7, [sx, FLOOR_Y, sz], 6);
        push_cylinder_at(add_to_role(&mut map, "stool", true, true), 0.17, 0.17, 0.08, [sx, 0.74, sz], 14);
    }
    for pt in [0.25f32, 0.5, 0.75] {
        let px = -2.05 + 3.05 * pt;
        let pz = -1.0;
        push_cylinder_at(add_to_role(&mut map, "wire", false, false), 0.008, 0.008, BAR_CEIL - 2.25, [px, 2.25, pz], 4);
        push_sphere_arc(glow_map.entry(("interiorLight", 0, true)).or_default(), 0.09, 10, 8, 0.0, std::f32::consts::TAU, 0.0, std::f32::consts::PI, Mat4::from_translation(Vec3::new(px, 2.2, pz)));
    }
    let jx = (1.0 + BAR_X1) * 0.5 + 0.15;
    let jz = BAR_BACK + 0.32;
    push_box_bounds(add_to_role(&mut map, "jukebox", true, true), jx - 0.32, jx + 0.32, FLOOR_Y, 1.05, jz - 0.22, jz + 0.22, 0.04);
    push_box_bounds(add_to_role(&mut map, "windowDark", true, true), jx - 0.22, jx + 0.22, 0.55, 0.95, jz + 0.2, jz + 0.235, 0.01);
    let jb_arch = Mat4::from_translation(Vec3::new(jx, 1.05, jz)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    push_cylinder(glow_map.entry(("neonAmber", 0, true)).or_default(), 0.32, 0.32, 0.44, 14, false, -std::f32::consts::FRAC_PI_2, std::f32::consts::PI, jb_arch);

    // Sign Boxes + Screen Frame (`rc`)
    let sb = add_to_role(&mut map, "signBox", true, true);
    push_box_bounds(sb, BARSIGN_POS[0] - BARSIGN_W * 0.5 - 0.08, BARSIGN_POS[0] + BARSIGN_W * 0.5 + 0.08, BARSIGN_POS[1] - BARSIGN_H * 0.5 - 0.06, BARSIGN_POS[1] + BARSIGN_H * 0.5 + 0.06, BAR_FRONT, BARSIGN_POS[2] - 0.005, 0.02);
    push_box_bounds(sb, TICKER_POS[0] - TICKER_W * 0.5 - 0.05, TICKER_POS[0] + TICKER_W * 0.5 + 0.05, TICKER_POS[1] - TICKER_H * 0.5 - 0.04, TICKER_POS[1] + TICKER_H * 0.5 + 0.04, BAR_FRONT, TICKER_POS[2] - 0.005, 0.01);
    push_box_bounds(add_to_role(&mut map, "screenFrame", true, true), SCREEN_POS[0] - SCREEN_W * 0.5 - 0.1, SCREEN_POS[0] + SCREEN_W * 0.5 + 0.1, SCREEN_POS[1] - SCREEN_H * 0.5 - 0.08, SCREEN_POS[1] + SCREEN_H * 0.5 + 0.08, BAR_FRONT, SCREEN_POS[2] - 0.005, 0.03);
    add_plane_face(glow_map.entry(("barLight", 0, true)).or_default(), Vec3::new((BAR_X0 + BAR_DOOR[1]) * 0.5, 1.3, BAR_GLASS - 0.15), 0.0, BAR_DOOR[1] - BAR_X0 - 0.2, 1.8);

    // Main Lyric Screen + Ticker + Bar Sign + Hologram (`Jc`)
    textured_faces.push(TexturedFace {
        kind: TexturedKind::LyricScreen,
        pos: Vec3::from(SCREEN_POS),
        rot_y: 0.0,
        lean_x: 0.0,
        width: SCREEN_W,
        height: SCREEN_H,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "lyricScreen",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::LedTicker,
        pos: Vec3::from(TICKER_POS),
        rot_y: 0.0,
        lean_x: 0.0,
        width: TICKER_W,
        height: TICKER_H,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "led",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::from(BARSIGN_POS),
        rot_y: 0.0,
        lean_x: 0.0,
        width: BARSIGN_W,
        height: BARSIGN_H,
        uv_rect: uvs.kowloon_bar,
        role: "barSign",
        beat_group: 0,
        level: 1.15,
        reflect: true,
    });

    // Hologram projector base + hologram panel & beam (`Dc`)
    push_box_sized(add_to_role(&mut map, "holoBase", true, false), [0.46, 0.24, 0.46], [HOLO_POS[0], 0.0, HOLO_POS[2]], 0.04, 0.0);
    push_cylinder_at(glow_map.entry(("holo", 0, false)).or_default(), 0.13, 0.13, 0.03, [HOLO_POS[0], 0.24, HOLO_POS[2]], 14);
    textured_faces.push(TexturedFace {
        kind: TexturedKind::HologramPanel,
        pos: Vec3::from(HOLO_POS),
        rot_y: HOLO_ROT_Y,
        lean_x: 0.0,
        width: 3.0,
        height: 1.1,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "holo",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });
    textured_faces.push(TexturedFace {
        kind: TexturedKind::HologramBeam,
        pos: Vec3::new(HOLO_POS[0], 0.27, HOLO_POS[2]),
        rot_y: HOLO_ROT_Y,
        lean_x: 0.0,
        width: 3.0,
        height: 1.1,
        uv_rect: [0.0, 0.0, 1.0, 1.0],
        role: "holo",
        beat_group: 0,
        level: 1.0,
        reflect: true,
    });

    // Ground-Floor Shopfronts & Shutters (`$c`)
    // B0 shutter
    push_box_bounds(add_to_role(&mut map, "shutterDark", true, false), -2.95, -1.65, 2.45, 2.73, -1.8, -1.6, 0.02);
    let mut sy = 0.0f32;
    while sy < 2.4 {
        let role = if (sy / 0.16) as i32 % 2 == 0 { "shutter" } else { "shutterDark" };
        push_box_bounds(add_to_role(&mut map, role, true, false), -2.9, -1.7, sy, (sy + 0.15).min(2.45), -1.8, -1.76, 0.0);
        sy += 0.16;
    }
    // B0b cafe
    push_box_bounds(glow_map.entry(("cafeLight", 0, true)).or_default(), -1.5, -0.42, 0.4, 2.4, -2.05, -2.03, 0.0);
    let wf = add_to_role(&mut map, "windowFrame", true, true);
    push_box_bounds(wf, -1.56, -0.36, 0.0, 0.4, -2.05, -1.97, 0.01);
    push_box_bounds(wf, -1.56, -0.36, 2.4, 2.55, -2.05, -1.97, 0.01);
    for mx in [-1.53f32, -0.96, -0.39] {
        push_box_bounds(wf, mx - 0.03, mx + 0.03, 0.4, 2.4, -2.05, -1.98, 0.01);
    }
    // L1, L2, L3, L4, L5, B2 storefronts
    let wd = add_to_role(&mut map, "windowDark", true, false);
    push_box_bounds(wd, -3.2, -3.17, 0.0, 2.3, -1.55, -0.85, 0.0);
    push_box_bounds(glow_map.entry(("pharmacy", 0, true)).or_default(), -3.15, -3.13, 0.45, 2.3, 0.0, 1.15, 0.0);
    push_box_bounds(glow_map.entry(("interiorLight", 0, true)).or_default(), -3.25, -3.23, 0.02, 0.95, 1.45, 2.75, 0.0);
    push_box_bounds(glow_map.entry(("shopGlow", 0, true)).or_default(), -3.2, -3.18, 0.45, 2.3, 3.9, 4.4, 0.0);
    push_box_bounds(wd, 5.3, 5.95, 0.0, 2.4, -2.1, -2.07, 0.0);
    push_box_bounds(glow_map.entry(("tube", 0, true)).or_default(), 5.35, 5.9, 2.55, 2.59, -2.1, -2.04, 0.01);

    // Hanging Neon Signs (`el`) + Roof Billboard (`tl`)
    for (si, hs) in HANG_SIGNS.iter().enumerate() {
        let min_m = hs.wall.min(hs.tip);
        let max_m = hs.wall.max(hs.tip);
        if hs.axis_x {
            push_box_bounds(add_to_role(&mut map, "signBox", true, true), min_m, max_m, hs.y0, hs.y1, hs.at - 0.08, hs.at + 0.08, 0.02);
        } else {
            push_box_bounds(add_to_role(&mut map, "signBox", true, true), hs.at - 0.08, hs.at + 0.08, hs.y0, hs.y1, min_m, max_m, 0.02);
        }
        let span = (hs.tip - hs.wall).abs();
        let sign = (hs.tip - hs.wall).signum();
        let rod_pt = |t: f32, y: f32| {
            if hs.axis_x { Vec3::new(hs.wall + sign * t, y, hs.at) } else { Vec3::new(hs.at, y, hs.wall + sign * t) }
        };
        push_segment_tube(add_to_role(&mut map, "antenna", false, false), rod_pt(0.0, hs.y1 + 0.45), rod_pt(span * 0.85, hs.y1 + 0.02), 0.015, 5);
        let (pos, rot_y) = if hs.axis_x {
            (Vec3::new((hs.wall + hs.tip) * 0.5, (hs.y0 + hs.y1) * 0.5, hs.at + 0.084), 0.0)
        } else {
            (Vec3::new(hs.at + 0.084, (hs.y0 + hs.y1) * 0.5, (hs.wall + hs.tip) * 0.5), std::f32::consts::FRAC_PI_2)
        };
        let b_idx = if hs.role == 1 { 0 } else { 2 + (si % 8) };
        textured_faces.push(TexturedFace {
            kind: TexturedKind::SignAtlas,
            pos,
            rot_y,
            lean_x: 0.0,
            width: span - 0.08,
            height: hs.y1 - hs.y0 - 0.08,
            uv_rect: uvs.kowloon_boards[b_idx],
            role: "neonBoard",
            beat_group: (si + 1) % 3,
            level: 1.25,
            reflect: true,
        });
    }

    // Roof Billboard (`Ys`: x0=-0.05..2.45, y=6.6..7.5, z=-2.15)
    let (rbx0, rbx1, rbz, rby0, rby1) = (-0.05f32, 2.45f32, -2.15f32, 6.6f32, 7.5f32);
    push_box_bounds(add_to_role(&mut map, "signBox", true, true), rbx0, rbx1, rby0, rby1, rbz - 0.1, rbz, 0.02);
    for lx in [rbx0 + 0.25, rbx1 - 0.25] {
        push_box_bounds(add_to_role(&mut map, "antenna", true, false), lx - 0.04, lx + 0.04, 6.53, rby0 + 0.2, rbz - 0.14, rbz - 0.1, 0.0);
        push_segment_tube(add_to_role(&mut map, "antenna", false, false), Vec3::new(lx, 6.53, rbz - 0.7), Vec3::new(lx, rby0 + 0.1, rbz - 0.12), 0.02, 5);
    }
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new((rbx0 + rbx1) * 0.5, (rby0 + rby1) * 0.5, rbz + 0.004),
        rot_y: 0.0,
        lean_x: 0.0,
        width: rbx1 - rbx0 - 0.06,
        height: rby1 - rby0 - 0.06,
        uv_rect: uvs.kowloon_boards[1],
        role: "billboard",
        beat_group: 1,
        level: 1.3,
        reflect: true,
    });

    // Dai Pai Dong Food Stall (`nl`)
    let (sx0, sx1, sz0, sz1, sc, sbk, scan) = (STALL[0], STALL[1], STALL[2], STALL[3], STALL[4], STALL[5], STALL[6]);
    let sg = add_to_role(&mut map, "stallGreen", true, false);
    push_box_bounds(sg, sx0, sx1, 0.0, sc, sz0, sz1, 0.03);
    push_box_bounds(sg, sx0, sx1, sc, sbk, sz0, sz0 + 0.06, 0.01);
    push_box_bounds(sg, sx0, sx0 + 0.05, sc, sbk, sz0, sz1, 0.01);
    push_box_bounds(sg, sx1 - 0.05, sx1, sc, sbk, sz0, sz1, 0.01);
    push_box_bounds(add_to_role(&mut map, "chrome", true, false), sx0 - 0.04, sx1 + 0.04, sc, sc + 0.04, sz0 - 0.04, sz1 + 0.08, 0.01);
    push_box_bounds(add_to_role(&mut map, "signBox", true, true), sx0 + 0.2, sx1 - 0.2, scan + 0.12, scan + 0.52, sz0 - 0.1, sz0 - 0.02, 0.015);
    textured_faces.push(TexturedFace {
        kind: TexturedKind::SignAtlas,
        pos: Vec3::new((sx0 + sx1) * 0.5, scan + 0.32, sz0 - 0.016),
        rot_y: 0.0,
        lean_x: 0.0,
        width: sx1 - sx0 - 0.46,
        height: 0.34,
        uv_rect: uvs.kowloon_boards[2],
        role: "stall",
        beat_group: 2,
        level: 1.0,
        reflect: true,
    });
    // Striped red/white tarp
    let tw = sx1 - sx0 + 0.3;
    let td = sz1 - sz0 + 0.9;
    let tarp_pivot = Mat4::from_translation(Vec3::new((sx0 + sx1) * 0.5, scan, sz0 - 0.1)) * Mat4::from_rotation_x(0.2);
    for ti in 0..8 {
        let tm = tarp_pivot * Mat4::from_translation(Vec3::new(-tw * 0.5 + (ti as f32 + 0.5) * (tw / 8.0), 0.0, td * 0.5));
        push_rounded_box(add_to_role(&mut map, if ti % 2 == 1 { "tarpWhite" } else { "tarpRed" }, true, false), tw / 8.0, 0.025, td, 0.0, 1, tm);
    }
    let pole_y = scan - td * 0.2f32.sin();
    let pole_z = sz0 - 0.1 + td * 0.2f32.cos() - 0.06;
    for px in [sx0 - 0.1, sx1 + 0.1] {
        push_cylinder_at(add_to_role(&mut map, "chrome", true, false), 0.025, 0.025, pole_y, [px, 0.0, pole_z], 6);
    }
    let stall_bulb = Vec3::new((sx0 + sx1) * 0.5 + 0.2, pole_y - 0.35, (sz1 + pole_z) * 0.5);
    push_sphere_arc(glow_map.entry(("interiorLight", 0, false)).or_default(), 0.07, 10, 8, 0.0, std::f32::consts::TAU, 0.0, std::f32::consts::PI, Mat4::from_translation(stall_bulb));
    let wok = Vec3::new(sx0 + 0.5, sc + 0.45, (sz0 + sz1) * 0.5 + 0.1);
    push_cylinder_at(add_to_role(&mut map, "darkMetal", true, false), 0.2, 0.2, 0.08, [wok.x, sc + 0.04, wok.z], 12);
    push_sphere_arc(add_to_role(&mut map, "darkMetal", true, false), 0.24, 12, 6, 0.0, std::f32::consts::TAU, std::f32::consts::PI * 0.62, std::f32::consts::PI * 0.38, Mat4::from_translation(Vec3::new(wok.x, sc + 0.36, wok.z)));
    push_cylinder_at(add_to_role(&mut map, "chrome", true, false), 0.2, 0.2, 0.36, [sx1 - 0.45, sc + 0.04, (sz0 + sz1) * 0.5], 12);

    // Folding table + 4 plastic stools (`Qs`)
    let (tx, tz) = (4.85f32, 3.25f32);
    push_box_sized(add_to_role(&mut map, "table", true, false), [0.85, 0.04, 0.85], [tx, 0.7, tz], 0.01, 0.0);
    for &(ox, oz) in &[(-0.36f32, -0.36f32), (0.36, -0.36), (-0.36, 0.36), (0.36, 0.36)] {
        push_box_sized(add_to_role(&mut map, "chrome", true, false), [0.03, 0.7, 0.03], [tx + ox, 0.0, tz + oz], 0.0, 0.0);
    }
    for (si, &(ox, oz)) in [(-0.68f32, 0.1f32), (0.68, -0.05), (0.05, 0.7), (-0.1, -0.68)].iter().enumerate() {
        let srole = if si % 3 == 2 { "stoolBlue" } else { "plastic" };
        push_cylinder_at(add_to_role(&mut map, srole, true, false), 0.15, 0.13, 0.42, [tx + ox, 0.0, tz + oz], 10);
    }

    // Power Pole + Transformer + Street Lamp + Overhead Cable Web (`rl`, `il`)
    let (px, pz, ph, parm, plampy) = (POLE[0], POLE[1], POLE[2], POLE[3], POLE[4]);
    push_cylinder_at(add_to_role(&mut map, "pole", true, false), 0.12, 0.085, ph, [px, 0.0, pz], 10);
    let mut anchors = Vec::new();
    for cy in [ph - 0.35, ph - 0.8] {
        push_box_bounds(add_to_role(&mut map, "antenna", true, false), px - 0.05, px + 0.05, cy - 0.05, cy + 0.05, pz - 0.65, pz + 0.65, 0.0);
        for oz in [-0.55f32, -0.2, 0.2, 0.55] {
            push_cylinder_at(add_to_role(&mut map, "ac", true, false), 0.03, 0.03, 0.09, [px, cy + 0.05, pz + oz], 6);
            anchors.push(Vec3::new(px, cy + 0.12, pz + oz));
        }
    }
    push_cylinder_at(add_to_role(&mut map, "tank", true, false), 0.24, 0.24, 0.62, [px + 0.3, ph - 2.2, pz], 12);
    let lamp_head = Vec3::new(px - 0.05, plampy + 0.08, pz + parm);
    push_segment_tube(add_to_role(&mut map, "antenna", true, false), Vec3::new(px, plampy - 0.15, pz + 0.1), Vec3::new(lamp_head.x, lamp_head.y + 0.12, lamp_head.z - 0.2), 0.03, 6);
    push_box_bounds(add_to_role(&mut map, "darkMetal", true, false), lamp_head.x - 0.13, lamp_head.x + 0.13, lamp_head.y + 0.04, lamp_head.y + 0.14, lamp_head.z - 0.26, lamp_head.z + 0.26, 0.03);
    push_box_bounds(glow_map.entry(("lampCool", 0, false)).or_default(), lamp_head.x - 0.09, lamp_head.x + 0.09, lamp_head.y + 0.02, lamp_head.y + 0.04, lamp_head.z - 0.2, lamp_head.z + 0.2, 0.0);

    let wire_r = add_to_role(&mut map, "wire", false, false);
    for (ai, &anc) in anchors.iter().enumerate() {
        let dst = if ai < 4 {
            Vec3::new(3.4 + ai as f32 * 0.4, 6.7, -2.35)
        } else {
            Vec3::new(-3.2, 5.2 - (ai - 4) as f32 * 0.12, -1.4 + (ai - 4) as f32 * 0.25)
        };
        push_catenary_wire(wire_r, anc, dst, 0.22 + rng.next_f32() * 0.2, 0.013);
    }
    for _ in 0..11 {
        let rz = -1.6 + rng.next_f32() * 4.4;
        let p0 = Vec3::new(-3.2, 3.3 + rng.next_f32() * 2.8, rz);
        let rx = -2.9 + rng.next_f32() * 2.5;
        let p1 = Vec3::new(rx, 3.3 + rng.next_f32() * 2.7, if rx < -1.6 { -1.8 } else { -2.05 });
        push_catenary_wire(wire_r, p0, p1, 0.12 + rng.next_f32() * 0.35, 0.011);
    }

    // Street Props: Vending Machine, Crates, Scooters, Cart (`al`, `ol`)
    let (vx, vz) = (4.95f32, -1.95f32);
    push_box_bounds(add_to_role(&mut map, "vendingBody", true, false), vx - 0.34, vx + 0.34, 0.0, 1.8, vz - 0.32, vz + 0.28, 0.03);
    push_box_bounds(glow_map.entry(("vendingLight", 0, false)).or_default(), vx - 0.27, vx + 0.27, 0.75, 1.65, vz + 0.28, vz + 0.3, 0.0);
    push_box_bounds(add_to_role(&mut map, "windowDark", true, false), vx - 0.24, vx + 0.24, 0.18, 0.4, vz + 0.28, vz + 0.31, 0.01);
    for (cx, cz, cy) in [(-3.45f32, 5.75f32, 0.0f32), (-3.45, 5.75, 0.36), (-3.0, 5.6, 0.0)] {
        push_box_sized(add_to_role(&mut map, "crate", true, false), [0.5, 0.36, 0.42], [cx, cy, cz], 0.02, 0.0);
    }
    for (cx, cz, cy) in [(5.55f32, 2.8f32, 0.0f32), (5.55, 2.8, 0.3), (5.15, 2.75, 0.0)] {
        push_box_sized(add_to_role(&mut map, "crateBlue", true, false), [0.42, 0.3, 0.32], [cx, cy, cz], 0.02, 0.0);
    }
    for &(gx, gz) in &[(-3.1f32, 4.25f32), (-3.1, 3.95)] {
        push_cylinder_at(add_to_role(&mut map, "gas", true, false), 0.13, 0.13, 0.62, [gx, GROUND_Y, gz], 10);
    }
    // Scooters
    for (sx, sz, srole) in [(-2.75f32, 4.75f32, "scooterA"), (-2.75, 5.35, "scooterB")] {
        let sm = Mat4::from_translation(Vec3::new(sx, GROUND_Y, sz)) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2 + (rng.next_f32() - 0.5) * 0.3);
        let mut sb = GeometryBuilder::new();
        push_box_bounds(&mut sb, -0.42, 0.05, 0.22, 0.55, -0.16, 0.16, 0.05);
        push_box_bounds(&mut sb, 0.05, 0.42, 0.18, 0.26, -0.13, 0.13, 0.02);
        push_box_bounds(&mut sb, 0.38, 0.48, 0.2, 0.85, -0.17, 0.17, 0.04);
        add_to_role(&mut map, srole, true, false).append_transformed(&sb, sm);
        let mut srub = GeometryBuilder::new();
        push_box_bounds(&mut srub, -0.4, 0.02, 0.55, 0.64, -0.13, 0.13, 0.04);
        for wx in [-0.38f32, 0.5] {
            push_cylinder(&mut srub, 0.16, 0.16, 0.08, 12, false, 0.0, std::f32::consts::TAU, Mat4::from_translation(Vec3::new(wx, 0.16, 0.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2));
        }
        add_to_role(&mut map, "rubber", true, false).append_transformed(&srub, sm);
    }

    // Drips along stall & bar sign
    let mut e = sx0;
    while e <= sx1 + 0.1 {
        drips.push(DripSpec { x: e + (rng.next_f32() - 0.5) * 0.1, z: sz1 + 0.62, from: 1.95, to: GROUND_Y, period: 1.0 + rng.next_f32() * 1.4, phase: rng.next_f32() });
        e += 0.45;
    }
    let mut bx = BARSIGN_POS[0] - BARSIGN_W * 0.5;
    while bx < BARSIGN_POS[0] + BARSIGN_W * 0.5 {
        drips.push(DripSpec { x: bx + rng.next_f32() * 0.2, z: BAR_FRONT + 0.12, from: BARSIGN_POS[1] - BARSIGN_H * 0.5 - 0.08, to: GROUND_Y, period: 1.3 + rng.next_f32() * 1.8, phase: rng.next_f32() });
        bx += 0.6;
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

    let unit_plane = {
        let mut g = GeometryBuilder::new();
        push_plane(&mut g, 1.0, 1.0, Mat4::IDENTITY);
        g
    };
    let unit_box = {
        let mut g = GeometryBuilder::new();
        push_rounded_box(&mut g, 1.0, 1.0, 1.0, 0.0, 1, Mat4::IDENTITY);
        g
    };
    let instanced_batches = vec![
        InstancedBatch { geom: unit_plane.clone(), instances: lit_win_insts, gloss: [0.45, 0.8], cast_shadow: false, unlit_glow: true, reflect: true },
        InstancedBatch { geom: unit_plane, instances: dark_win_insts, gloss: [0.45, 0.8], cast_shadow: false, unlit_glow: false, reflect: false },
        InstancedBatch { geom: unit_box, instances: laundry_insts, gloss: [0.0, 0.16], cast_shadow: true, unlit_glow: false, reflect: false },
    ];

    let lights = vec![
        ScenePointLight { pos: Vec3::new((BAR_X0 + BAR_X1) * 0.5, 2.3, (BAR_BACK + BAR_GLASS) * 0.5 + 0.3), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 6.0, key: "barLight", base_intensity: 4.2, kind: LightGroupKind::Interior },
        ScenePointLight { pos: Vec3::new(SCREEN_POS[0], SCREEN_POS[1] - 0.6, SCREEN_POS[2] + 1.6), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 6.0, key: "boardLit", base_intensity: 2.2, kind: LightGroupKind::Screen },
        ScenePointLight { pos: Vec3::new(-2.4, 4.3, 1.4), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 6.5, key: "neonPink", base_intensity: 3.6, kind: LightGroupKind::Neon },
        ScenePointLight { pos: Vec3::new(-1.7, 4.9, -0.9), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 5.5, key: "neonCyan", base_intensity: 2.6, kind: LightGroupKind::Neon },
        ScenePointLight { pos: Vec3::new(HOLO_POS[0], HOLO_POS[1] - 0.3, HOLO_POS[2] + 0.3), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 4.0, key: "holo", base_intensity: 1.6, kind: LightGroupKind::Holo },
        ScenePointLight { pos: stall_bulb - Vec3::new(0.0, 0.1, 0.0), dir: Vec3::NEG_Y, cos_cut: -1.0, penumbra: 0.0, distance: 4.5, key: "interiorLight", base_intensity: 3.0, kind: LightGroupKind::Stall },
        ScenePointLight { pos: lamp_head, dir: (Vec3::new(lamp_head.x - 0.25, 0.0, lamp_head.z + 0.1) - lamp_head).normalize(), cos_cut: 0.85f32.cos(), penumbra: 0.6, distance: 9.0, key: "lampCool", base_intensity: 20.0, kind: LightGroupKind::Street },
    ];

    let light_pools = vec![
        LightPoolSpec { pos: Vec3::new((BAR_X0 + BAR_X1) * 0.5, GROUND_Y + 0.008, BAR_FRONT + 1.0), size: [4.8, 2.4], rot_y: 0.0, key: "barLight", level: 0.34, round: true, is_street: false, is_interior: true },
        LightPoolSpec { pos: Vec3::new(-2.3, GROUND_Y + 0.008, 1.4), size: [3.6, 4.2], rot_y: 0.0, key: "neonPink", level: 0.30, round: true, is_street: false, is_interior: false },
        LightPoolSpec { pos: Vec3::new(-1.6, GROUND_Y + 0.008, -0.6), size: [2.6, 2.4], rot_y: 0.0, key: "neonCyan", level: 0.22, round: true, is_street: false, is_interior: false },
        LightPoolSpec { pos: Vec3::new(HOLO_POS[0], GROUND_Y + 0.008, HOLO_POS[2] + 0.2), size: [2.4, 1.8], rot_y: 0.0, key: "holo", level: 0.26, round: true, is_street: false, is_interior: false },
        LightPoolSpec { pos: Vec3::new((sx0 + sx1) * 0.5, GROUND_Y + 0.008, sz1 + 0.7), size: [2.6, 2.4], rot_y: 0.0, key: "interiorLight", level: 0.32, round: true, is_street: true, is_interior: false },
        LightPoolSpec { pos: Vec3::new(lamp_head.x - 0.25, GROUND_Y + 0.008, lamp_head.z + 0.1), size: [3.0, 3.0], rot_y: 0.0, key: "lampCool", level: 0.40, round: true, is_street: true, is_interior: false },
    ];

    let light_cones = vec![LightConeSpec {
        apex: lamp_head,
        target: Vec3::new(lamp_head.x - 0.25, GROUND_Y, lamp_head.z + 0.1),
        radius: 1.3,
        gain: 1.0,
        color_key: "lampCool",
    }];

    let steam_sources = vec![
        SteamSourceSpec { pos: wok, puffs: 5, period: 2.6, size: 0.45 },
        SteamSourceSpec { pos: Vec3::new(1.6, GROUND_Y + 0.02, 4.1), puffs: 6, period: 4.4, size: 0.85 },
    ];

    let mut framing_points = Vec::new();
    for x in [-half, half] {
        for z in [-half, half] {
            framing_points.push(Vec3::new(x, 0.0, z));
            if x < 0.0 || z < 0.0 {
                framing_points.push(Vec3::new(x, -0.6, z));
            }
        }
    }
    for b in &all_blocks {
        framing_points.push(Vec3::new(b.x0, b.h + 0.3, b.z0));
        framing_points.push(Vec3::new(b.x1, b.h + 0.3, b.z0));
        framing_points.push(Vec3::new(b.x0, b.h + 0.3, b.z1));
    }
    framing_points.push(Vec3::new(rbx0, rby1 + 0.1, rbz), );
    framing_points.push(Vec3::new(rbx1, rby1 + 0.1, rbz));
    framing_points.push(Vec3::new(px, ph + 0.1, pz));

    BuiltMachiStage {
        framing_points,
        default_view: CameraView { azimuth: 30.0 * VS, elevation: 30.0 * VS, zoom: 1.55 },
        focus_point: Vec3::from(SCREEN_POS),
        reflection_plane_y: GROUND_Y,
        toon_batches,
        glass_batch,
        instanced_batches,
        glow_batches,
        wet_surfaces,
        textured_faces,
        doors: Vec::new(),
        fans: Vec::new(),
        bulbs: Vec::new(),
        lights,
        light_pools,
        light_cones,
        steam_sources,
        roofs: vec![
            RoofBox { x0: -5.8, z0: -5.8, x1: -3.25, z1: 1.3, y: 5.5 },
            RoofBox { x0: -5.7, z0: 1.3, x1: -3.75, z1: 5.8, y: 4.8 },
            RoofBox { x0: -3.0, z0: -5.8, x1: -0.3, z1: -2.05, y: 5.8 },
            RoofBox { x0: -0.25, z0: -5.8, x1: 4.2, z1: -2.05, y: 6.5 },
        ],
        drips,
        glints: [
            GlintLight { pos: Vec3::new(-2.0, 3.0, 1.0), radius: 2.0 },
            GlintLight { pos: Vec3::new(SCREEN_POS[0], 1.9, BAR_FRONT + 1.0), radius: 2.0 },
            GlintLight { pos: Vec3::new(lamp_head.x - 0.25, 2.6, lamp_head.z + 0.1), radius: 1.6 },
        ],
        puddle_offset,
        puddle_amount,
        wind_yaw,
        wind_slant,
        traffic_lanes: Vec::new(),
        traffic_road_y: GROUND_Y,
        glow_a: [-2.0, 0.0, 1.0, 3.4],
        glow_b: [SCREEN_POS[0], 0.0, BAR_FRONT + 0.8, 3.0],
        glow_a_key: "neonPink",
        glow_b_key: "barLight",
        half_extent: 6.0,
        ground_y: GROUND_Y,
        led_fallback_title: "KOWLOON",
        door_events: Vec::new(),
        door_interval: 30.0,
        door_phase: 0.0,
        fan_speed: 2.0,
        has_traffic: false,
        hazard_active_in_seed: false,
    }
}
