//! Window bays and roof clutter share the same random stream. Occupancy
//! checks must run before any draws for a rejected addition or appliance.
use super::*;

type Shapes = BTreeMap<(&'static str, bool, bool), GeometryBuilder>;
type Glows = BTreeMap<(&'static str, usize, bool), GeometryBuilder>;

#[derive(Clone, Copy)]
struct Bounds(Vec3, Vec3);
impl Bounds {
    fn new(a: Vec3, b: Vec3) -> Self {
        Self(a.min(b), a.max(b))
    }
    fn has(self, p: Vec3) -> bool {
        self.0.cmple(p).all() && p.cmple(self.1).all()
    }
    fn hits(self, b: Self) -> bool {
        self.0.cmple(b.1).all() && b.0.cmple(self.1).all()
    }
}
fn blockers() -> Vec<Bounds> {
    let mut b = Vec::new();
    let [x, y, z] = SCREEN_POS;
    let w = SCREEN_W * 0.5;
    let h = SCREEN_H * 0.5;
    b.push(Bounds(
        Vec3::new(x - w - 0.25, y - h - 0.25, -1.9),
        Vec3::new(x + w + 0.25, y + h + 0.1, -1.),
    ));
    let [l, r, bz, low, high] = BILLBOARD;
    b.push(Bounds(
        Vec3::new(l - 0.3, low - 0.5, bz - 0.6),
        Vec3::new(r + 0.3, high + 0.3, bz + 0.6),
    ));
    b.push(Bounds(
        Vec3::new(x - w - 0.4, y - h - 0.3, z - 0.2),
        Vec3::new(x + w + 0.4, y + h + 1.2, z + 1.6),
    ));
    for s in HANG_SIGNS {
        let pt = |a, y, t| {
            if s.axis_x {
                Vec3::new(a, y, t)
            } else {
                Vec3::new(t, y, a)
            }
        };
        b.push(Bounds(
            pt(s.wall.min(s.tip) - 0.08, s.y0 - 0.08, s.at - 0.16),
            pt(s.wall.max(s.tip) + 0.08, s.y1 + 0.08, s.at + 0.16),
        ));
    }
    b
}

// Shop jambs, kick plates, shutters and the hollow bar interrupt the drainpipes.
fn above_shop(block: &BlockDef, p: Vec3) -> bool {
    let inside = |t: f32, a: f32, b: f32| t >= a - 0.05 && t <= b + 0.05;
    if p.x > block.x1 {
        match block.name {
            "L1" => inside(p.z, -1.62, -0.78) || inside(p.z, -0.65, -0.32),
            "L2" => inside(p.z, -0.03, 1.18),
            "L3" => inside(p.z, 1.4, 2.8),
            "L4" => inside(p.z, 2.98, 3.77) || inside(p.z, 3.87, 4.43),
            "L5" => inside(p.z, 4.73, 5.57),
            _ => false,
        }
    } else if p.z > block.z1 {
        match block.name {
            "B0" => inside(p.x, -2.95, -1.65),
            "B0b" => inside(p.x, -1.56, -0.36),
            "B1" => inside(p.x, BAR_X0, BAR_X1),
            "B2" => inside(p.x, 5.3, 5.95),
            _ => false,
        }
    } else {
        false
    }
}

pub(in crate::machi_upstream) const LAMPS: [(&str, &str); 6] = [
    ("windowAmber", "#ffc47a"),
    ("windowWarm", "#ffd39a"),
    ("windowWhite", "#cfe2f5"),
    ("windowMint", "#b4f0cf"),
    ("windowPink", "#ff8fd0"),
    ("windowBlue", "#8fc8f5"),
];
pub(in crate::machi_upstream) const FABRICS: [(&str, &str); 8] = [
    ("clothWhite", "#f1efe8"),
    ("clothSky", "#a9c8e8"),
    ("clothRed", "#d0463c"),
    ("clothGold", "#e8c24a"),
    ("clothPink", "#f0a3c0"),
    ("clothNavy", "#2c3d63"),
    ("clothGray", "#9a9fa6"),
    ("clothGreen", "#6fb08a"),
];

#[derive(Default)]
pub(super) struct Props {
    pub lit: Vec<ColoredBoxInstance>,
    pub dark: Vec<ColoredBoxInstance>,
    pub laundry: Vec<ColoredBoxInstance>,
}
impl Props {
    fn glass(&mut self, rng: &mut SeedRng, p: Vec3, yaw: f32, w: f32, h: f32) {
        let mat = Mat4::from_scale_rotation_translation(
            Vec3::new(w, h, 1.),
            Quat::from_rotation_y(yaw),
            p,
        );
        let (list, color_role) = if rng.next_unit() < 0.46 {
            let t = rng.next_unit();
            let i = [0.30, 0.46, 0.68, 0.8, 0.9].partition_point(|&edge| t >= edge);
            (&mut self.lit, LAMPS[i].0)
        } else {
            (&mut self.dark, "windowDark")
        };
        list.push(ColoredBoxInstance {
            mat,
            color_role,
            shade: 1.,
        });
    }
}

pub(super) fn build(
    seed: &str,
    map: &mut Shapes,
    glow_map: &mut Glows,
    drips: &mut Vec<DripSpec>,
) -> Props {
    let mut props = Props::default();
    let blocked = blockers();
    let window_excluded = |p| blocked[..2].iter().any(|b| b.has(p));
    let mut outward = Vec::<Bounds>::new();
    let mut claim = |bounds: Bounds| {
        if outward.iter().any(|b| b.hits(bounds)) {
            return false;
        }
        outward.push(bounds);
        true
    };
    let inside_any_block = |p: Vec3| -> bool {
        BLOCKS.iter().any(|b| {
            p.x > b.x0 + 0.01
                && p.x < b.x1 - 0.01
                && p.z > b.z0 + 0.01
                && p.z < b.z1 - 0.01
                && p.y < b.h - 0.01
        })
    };

    let mut brng = SeedRng::from_str(&format!("kowloon:blocks:{seed}"));
    for b in &BLOCKS {
        let wall = add_to_role(map, b.wall, true, true);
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
            (
                Vec3::new(b.x0, 0.0, b.z1),
                Vec3::X,
                Vec3::Z,
                b.x1 - b.x0,
                0.0f32,
            ),
            (
                Vec3::new(b.x1, 0.0, b.z1),
                Vec3::NEG_Z,
                Vec3::X,
                b.z1 - b.z0,
                std::f32::consts::FRAC_PI_2,
            ),
            (
                Vec3::new(b.x0, 0.0, b.z0),
                Vec3::Z,
                Vec3::NEG_X,
                b.z1 - b.z0,
                -std::f32::consts::FRAC_PI_2,
            ),
        ];
        for (origin, along, normal, width, rot_y) in faces {
            let face_pt =
                |a: f32, y: f32, n_off: f32| origin + along * a + Vec3::Y * y + normal * n_off;
            let mid = face_pt(width * 0.5, b.h - 0.5, 0.2);
            let outer = mid.x.abs() > 6.0 || mid.z.abs() > 6.0;

            let mut fy = FIRST_FLOOR;
            while fy < b.h - 0.3 {
                let sm = Mat4::from_translation(face_pt(width * 0.5, fy, 0.0))
                    * Mat4::from_rotation_y(rot_y);
                push_rounded_box(
                    add_to_role(map, "slab", true, false),
                    width,
                    0.06,
                    0.1,
                    0.0,
                    1,
                    sm,
                );
                if !outer && brng.next_f32() < 0.14 {
                    let sw = (width - 0.2).min(0.9 + brng.next_f32() * 1.6);
                    let so = 0.1 + sw * 0.5 + brng.next_f32() * (width - 0.2 - sw).max(0.0);
                    let sp = face_pt(so, fy + 0.0475, 0.06);
                    if !inside_any_block(face_pt(so, fy + 0.1, 0.15))
                        && !window_excluded(face_pt(so, fy, 0.1))
                    {
                        let stm = Mat4::from_translation(sp) * Mat4::from_rotation_y(rot_y);
                        let (role, bg) = if brng.next_f32() < 0.55 {
                            ("stripPink", 1)
                        } else {
                            ("stripCyan", 2)
                        };
                        push_rounded_box(
                            glow_map.entry((role, bg, true)).or_default(),
                            sw,
                            0.035,
                            0.03,
                            0.0,
                            1,
                            stm,
                        );
                    }
                }
                fy += FLOOR_HEIGHT;
            }

            // Pipes
            let cols = (((width - 0.2) / 0.64).floor() as usize).max(1);
            let col_w = width / cols as f32;
            let bounds = |s: f32, half: f32, low: f32, high: f32, near: f32, far: f32| {
                Bounds::new(face_pt(s - half, low, near), face_pt(s + half, high, far))
            };
            let face_box = |map: &mut Shapes, role, s, y, [w, h, d]: [f32; 3], offset| {
                let transform = Mat4::from_translation(face_pt(s, y + h * 0.5, offset))
                    * Mat4::from_rotation_y(rot_y);
                push_rounded_box(
                    add_to_role(map, role, true, false),
                    w,
                    h,
                    d,
                    0.,
                    1,
                    transform,
                );
            };
            let pipe_cnt = 1 + (brng.next_unit() * 2.) as usize;
            for _ in 0..pipe_cnt {
                let u = brng.next_unit();
                let ax = if cols > 1 {
                    (1 + (u * (cols - 1) as f64) as usize) as f32 * col_w
                } else if u < 0.5 {
                    0.12
                } else {
                    width - 0.12
                };
                if inside_any_block(face_pt(ax, b.h - 0.4, 0.12)) {
                    continue;
                }
                let pbase = face_pt(ax, 0., 0.09);
                let bottom = if above_shop(b, pbase) {
                    FIRST_FLOOR - 0.03
                } else {
                    0.
                };
                let pipe = bounds(ax, 0.05, bottom, b.h - 0.1, 0.04, 0.14);
                if blocked.iter().any(|b| b.hits(pipe)) || !claim(pipe) {
                    continue;
                }
                push_cylinder_at(
                    add_to_role(map, "pipe", true, false),
                    0.045,
                    0.045,
                    b.h - 0.1 - bottom,
                    [pbase.x, bottom, pbase.z],
                    6,
                );
            }

            let mut y = FIRST_FLOOR;
            while y + 0.85 <= b.h - 0.15 {
                for ci in 0..cols {
                    let s = (ci as f32 + 0.5) * col_w + (brng.next_f32() - 0.5) * 0.08;
                    let cy = y + 0.55;
                    if [-0.27, 0., 0.27].into_iter().any(|ds| {
                        let p = face_pt(s + ds, cy, 0.12);
                        inside_any_block(p) || window_excluded(p)
                    }) {
                        continue;
                    }
                    let near_sign = |out, dy| {
                        [-0.26, 0., 0.26].into_iter().any(|ds| {
                            let p = face_pt(s + ds, cy + dy, out);
                            blocked.iter().any(|b| b.has(p))
                        })
                    };
                    let roll = brng.next_unit();
                    if !outer
                        && roll < 0.08
                        && !near_sign(0.3, 0.)
                        && claim(bounds(s, 0.3, y + 0.06, y + 0.92, 0., 0.4))
                    {
                        let color = if brng.next_unit() < 0.5 {
                            "wallD"
                        } else {
                            "wallB"
                        };
                        face_box(map, color, s, y + 0.06, [0.6, 0.86, 0.4], 0.2);
                        face_box(map, "windowFrame", s, y + 0.3, [0.42, 0.44, 0.04], 0.41);
                        props.glass(&mut brng, face_pt(s, cy + 0.02, 0.435), rot_y, 0.32, 0.34);
                        continue;
                    }
                    face_box(map, "windowFrame", s, cy - 0.3, [0.46, 0.6, 0.06], 0.);
                    face_box(map, "slab", s, cy - 0.33, [0.52, 0.04, 0.12], 0.02);
                    props.glass(&mut brng, face_pt(s, cy, 0.035), rot_y, 0.36, 0.48);
                    if outer {
                        continue;
                    }
                    if roll < 0.36
                        && !near_sign(0.15, 0.)
                        && claim(bounds(s, 0.27, cy - 0.37, cy + 0.37, 0., 0.25))
                    {
                        let role = if brng.next_unit() < 0.35 {
                            "rust"
                        } else {
                            "cage"
                        };
                        for y0 in [cy - 0.37, cy + 0.34] {
                            face_box(map, role, s, y0, [0.54, 0.03, 0.24], 0.12);
                        }
                        for d in [-0.25, -0.125, 0., 0.125, 0.25] {
                            face_box(map, role, s + d, cy - 0.34, [0.02, 0.68, 0.02], 0.24);
                        }
                        face_box(map, role, s, cy, [0.54, 0.02, 0.02], 0.24);
                        for d in [-0.25, 0.25] {
                            face_box(map, role, s + d, cy, [0.02, 0.02, 0.24], 0.12);
                        }
                        if brng.next_unit() < 0.4 {
                            face_box(
                                map,
                                "plant",
                                s + brng.range(-0.12, 0.12),
                                cy - 0.34,
                                [0.14; 3],
                                0.14,
                            );
                        }
                    } else if roll < 0.7
                        && !near_sign(0.2, -0.4)
                        && claim(bounds(s, 0.21, cy - 0.72, cy - 0.42, 0., 0.33))
                    {
                        let low = cy - 0.72;
                        face_box(map, "ac", s, low, [0.42, 0.3, 0.32], 0.16);
                        face_box(
                            map,
                            "acGrille",
                            s - 0.04,
                            low + 0.05,
                            [0.28, 0.2, 0.02],
                            0.325,
                        );
                        if brng.next_unit() < 0.45 {
                            let len = brng.range(0.45, 1.15);
                            face_box(
                                map,
                                "stain",
                                s + brng.range(-0.1, 0.1),
                                low - len,
                                [brng.range(0.08, 0.16), len, 0.012],
                                0.006,
                            );
                        }
                        if drips.len() < 28 && brng.next_unit() < 0.6 {
                            let p = face_pt(s + 0.12, low, 0.3);
                            drips.push(DripSpec {
                                x: p.x,
                                z: p.z,
                                from: low,
                                to: GROUND_Y,
                                period: brng.range(1.4, 3.6),
                                phase: brng.next_f32(),
                            });
                        }
                    } else if roll < 0.82
                        && !near_sign(0.6, 0.35)
                        && claim(bounds(s, 0.03, cy - 0.08, cy + 0.4, 0., 0.96))
                    {
                        let top = cy + 0.38;
                        push_segment_tube(
                            add_to_role(map, "bamboo", false, false),
                            face_pt(s, top, 0.02),
                            face_pt(s, top, 0.95),
                            0.014,
                            5,
                        );
                        let n = 2 + (brng.next_unit() * 2.) as usize;
                        let pieces: Vec<_> = (0..n)
                            .map(|_| {
                                (
                                    brng.range(0.16, 0.28),
                                    brng.range(0.26, 0.44),
                                    brng.next_f32(),
                                    FABRICS[(brng.next_unit() * 8.) as usize].0,
                                )
                            })
                            .collect();
                        let room = 0.8 - 0.03 * (n - 1) as f32;
                        let total: f32 = pieces.iter().map(|p| p.0).sum();
                        let scale = (room / total).min(1.);
                        let slack = (room - total * scale) / n as f32;
                        let mut out = 0.12;
                        for (w, h, t, color_role) in pieces {
                            let w = w * scale;
                            let p = face_pt(s, top - h * 0.5 - 0.01, out + slack * t + w * 0.5);
                            let mat = Mat4::from_scale_rotation_translation(
                                Vec3::new(w, h, 0.018),
                                Quat::from_rotation_y(rot_y + std::f32::consts::FRAC_PI_2),
                                p,
                            );
                            props.laundry.push(ColoredBoxInstance {
                                mat,
                                color_role,
                                shade: 1.,
                            });
                            out += w + 0.03 + slack;
                        }
                    }
                }
                y += FLOOR_HEIGHT;
            }
        }

        let rh = b.h;
        push_box_bounds(
            add_to_role(map, "roofTar", true, false),
            b.x0 + 0.06,
            b.x1 - 0.06,
            rh,
            rh + 0.03,
            b.z0 + 0.06,
            b.z1 - 0.06,
            0.01,
        );
        let par = add_to_role(map, "slab", true, false);
        push_box_bounds(par, b.x0, b.x1, rh, rh + 0.26, b.z1 - 0.08, b.z1, 0.01);
        push_box_bounds(par, b.x0, b.x1, rh, rh + 0.26, b.z0, b.z0 + 0.08, 0.01);
        push_box_bounds(par, b.x0, b.x0 + 0.08, rh, rh + 0.26, b.z0, b.z1, 0.01);
        push_box_bounds(par, b.x1 - 0.08, b.x1, rh, rh + 0.26, b.z0, b.z1, 0.01);

        let r_base = rh + 0.03;
        let mut rx = b.x0 + 0.6;
        while rx < b.x1 - 0.4 {
            let mut rz = b.z0 + 0.6;
            while rz < b.z1 - 0.4 {
                let px = rx + brng.range(-0.2, 0.2);
                let pz = rz + brng.range(-0.2, 0.2);
                let fits = |r: f32, h: f32| {
                    [px - r, px + r].into_iter().all(|x| {
                        [pz - r, pz + r].into_iter().all(|z| {
                            let p = Vec3::new(x, r_base + h * 0.5, z);
                            x >= b.x0 + 0.15
                                && x <= b.x1 - 0.15
                                && z >= b.z0 + 0.15
                                && z <= b.z1 - 0.15
                                && !inside_any_block(p)
                                && !window_excluded(p)
                        })
                    })
                };
                let roll = brng.next_unit();
                if roll < 0.22 && fits(0.4, 1.) {
                    for &(ox, oz) in &[
                        (-0.22f32, -0.22f32),
                        (0.22, -0.22),
                        (-0.22, 0.22),
                        (0.22, 0.22),
                    ] {
                        push_box_sized(
                            add_to_role(map, "antenna", true, false),
                            [0.05, 0.36, 0.05],
                            [px + ox, r_base, pz + oz],
                            0.0,
                            0.0,
                        );
                    }
                    push_cylinder_at(
                        add_to_role(map, "tank", true, false),
                        0.33,
                        0.33,
                        0.6,
                        [px, r_base + 0.36, pz],
                        14,
                    );
                } else if roll < 0.36 && fits(0.55, 1.) {
                    let srole = if brng.next_f32() < 0.5 {
                        "wallD"
                    } else {
                        "shutter"
                    };
                    push_box_sized(
                        add_to_role(map, srole, true, false),
                        [1.0, 0.85, 0.85],
                        [px, r_base, pz],
                        0.02,
                        0.0,
                    );
                    push_box_sized(
                        add_to_role(map, "roofTar", true, false),
                        [1.12, 0.05, 0.98],
                        [px, r_base + 0.85, pz],
                        0.01,
                        0.0,
                    );
                    push_box_sized(
                        add_to_role(map, "windowDark", true, false),
                        [0.32, 0.62, 0.04],
                        [px + 0.2, r_base, pz + 0.43],
                        0.,
                        0.,
                    );
                } else if roll < 0.68 && fits(0.32, 1.4) {
                    let ah = 0.9 + brng.next_f32() * 0.6;
                    push_cylinder_at(
                        add_to_role(map, "antenna", true, false),
                        0.018,
                        0.018,
                        ah,
                        [px, r_base, pz],
                        5,
                    );
                    let arot = brng.next_f32() * std::f32::consts::PI;
                    for (bi, &bh) in [0.55f32, 0.75, 0.92].iter().enumerate() {
                        push_box_sized(
                            add_to_role(map, "antenna", true, false),
                            [0.62 - bi as f32 * 0.12, 0.016, 0.016],
                            [px, r_base + ah * bh, pz],
                            0.0,
                            arot,
                        );
                    }
                } else if roll < 0.76 && fits(0.3, 0.8) {
                    push_cylinder_at(
                        add_to_role(map, "antenna", true, false),
                        0.025,
                        0.025,
                        0.35,
                        [px, r_base, pz],
                        5,
                    );
                    let pitch = -0.9 - brng.next_f32() * 0.4;
                    let yaw = brng.next_f32() * std::f32::consts::TAU;
                    let tm = Mat4::from_translation(Vec3::new(px, r_base + 0.42, pz))
                        * Mat4::from_rotation_y(yaw)
                        * Mat4::from_rotation_x(pitch);
                    push_sphere_arc(
                        add_to_role(map, "ac", true, false),
                        0.26,
                        12,
                        6,
                        0.,
                        std::f32::consts::TAU,
                        0.,
                        std::f32::consts::PI * 0.32,
                        tm,
                    );
                } else if roll < 0.86 && fits(0.36, 0.6) {
                    push_box_sized(
                        add_to_role(map, "acGrille", true, false),
                        [0.4, 0.04, 0.4],
                        [px, r_base + 0.48, pz],
                        0.,
                        0.,
                    );
                    push_box_sized(
                        add_to_role(map, "ac", true, false),
                        [0.62, 0.48, 0.48],
                        [px, r_base, pz],
                        0.02,
                        0.0,
                    );
                }
                rz += 0.95;
            }
            rx += 0.95;
        }
    }

    props
}
