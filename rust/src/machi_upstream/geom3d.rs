//! 1:1 3D geometry primitives & CameraRig ported from upstream `createMachiRuntime.js`.
//! Matches Three.js BoxGeometry, RoundedBoxGeometry, CylinderGeometry, SphereGeometry,
//! ConeGeometry, TorusGeometry, TubeGeometry (catenary cables), ExtrudeGeometry, PlaneGeometry,
//! and OrthographicCamera (`on` CameraRig with `fitDefault` / `applyFrustum` / `Qt` drift).

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MeshInstance {
    pub model0: [f32; 4],
    pub model1: [f32; 4],
    pub model2: [f32; 4],
    pub model3: [f32; 4],
    pub color: [f32; 4], // rgb tint, a = specular/roughness gloss [x,y] packed or alpha
    pub gloss: [f32; 4], // [gloss_dry, gloss_wet, shade, 0.0]
}

impl MeshInstance {
    pub fn from_mat4(m: Mat4, color: [f32; 3], gloss: [f32; 2]) -> Self {
        let cols = m.to_cols_array_2d();
        Self {
            model0: cols[0],
            model1: cols[1],
            model2: cols[2],
            model3: cols[3],
            color: [color[0], color[1], color[2], 1.0],
            gloss: [gloss[0], gloss[1], 1.0, 0.0],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GeometryBuilder {
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

impl GeometryBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_tri(&mut self, a: MeshVertex, b: MeshVertex, c: MeshVertex) {
        let base = self.vertices.len() as u32;
        self.vertices.push(a);
        self.vertices.push(b);
        self.vertices.push(c);
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    pub fn push_quad(&mut self, v0: MeshVertex, v1: MeshVertex, v2: MeshVertex, v3: MeshVertex) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&[v0, v1, v2, v3]);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Transform and append another builder's mesh data.
    pub fn append_transformed(&mut self, other: &GeometryBuilder, xform: Mat4) {
        let base = self.vertices.len() as u32;
        let normal_mat = Mat3::from_mat4(xform).inverse().transpose();
        for v in &other.vertices {
            let p = xform.transform_point3(Vec3::from(v.pos));
            let n = (normal_mat * Vec3::from(v.normal)).normalize_or(Vec3::Y);
            self.vertices.push(MeshVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: v.uv,
            });
        }
        for &idx in &other.indices {
            self.indices.push(base + idx);
        }
    }
}

/// Three.js `RoundedBoxGeometry(w, h, d, segments, radius)` / `BoxGeometry` (`Sa`, `N`, `P`).
/// Centered at `center`, rotated around Y by `rot_y`.
pub fn push_rounded_box(
    out: &mut GeometryBuilder,
    w: f32,
    h: f32,
    d: f32,
    radius: f32,
    segments: u32,
    xform: Mat4,
) {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let hd = d * 0.5;
    let r = radius
        .min(hw - 0.001)
        .min(hh - 0.001)
        .min(hd - 0.001)
        .max(0.0);

    if r <= 0.004 {
        push_raw_box(out, hw, hh, hd, xform);
        return;
    }

    // Smooth chamfered cube via normalized corner offset projection (matches RoundedBoxGeometry).
    let seg = segments.max(1) as usize;
    let res = seg * 2 + 1;
    let cw = (hw - r).max(0.0);
    let ch = (hh - r).max(0.0);
    let cd = (hd - r).max(0.0);
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();

    let face_dirs: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),   // +X
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),   // -X
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),   // +Y
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),   // -Y
        (Vec3::Z, Vec3::X, Vec3::Y),       // +Z
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y), // -Z
    ];

    for (n_dir, u_dir, v_dir) in face_dirs {
        let base = out.vertices.len() as u32;
        for iy in 0..=res {
            let ty = iy as f32 / res as f32;
            let sy = ty * 2.0 - 1.0;
            // Cluster edge samples in the rounded zone.
            let vy = if sy.abs() < 1e-5 {
                0.0
            } else {
                let k = ((iy as isize - seg as isize).abs() as f32 - 0.5).max(0.0) / seg as f32;
                let _ = k;
                sy
            };
            let _ = vy;
            let cy_param = map_chamfer_coord(iy, seg);
            for ix in 0..=res {
                let cx_param = map_chamfer_coord(ix, seg);
                let tx = ix as f32 / res as f32;
                // Surface point on [-1,1]^3 cube scaled onto inner core + r * normalize(offset)
                let cube_pt = n_dir + u_dir * cx_param + v_dir * cy_param;
                let raw = Vec3::new(cube_pt.x * hw, cube_pt.y * hh, cube_pt.z * hd);
                let clamped = Vec3::new(
                    raw.x.clamp(-cw, cw),
                    raw.y.clamp(-ch, ch),
                    raw.z.clamp(-cd, cd),
                );
                let delta = raw - clamped;
                let local_n = if delta.length_squared() > 1e-8 {
                    delta.normalize()
                } else {
                    n_dir
                };
                let local_p = clamped + local_n * r;
                let wp = xform.transform_point3(local_p);
                let wn = (norm_m * local_n).normalize_or(Vec3::Y);
                out.vertices.push(MeshVertex {
                    pos: wp.to_array(),
                    normal: wn.to_array(),
                    uv: [tx, ty],
                });
            }
        }
        let row = (res + 1) as u32;
        for iy in 0..res as u32 {
            for ix in 0..res as u32 {
                let a = base + iy * row + ix;
                let b = a + 1;
                let c = a + row + 1;
                let d_idx = a + row;
                out.indices.extend_from_slice(&[a, b, c, a, c, d_idx]);
            }
        }
    }
}

fn map_chamfer_coord(i: usize, seg: usize) -> f32 {
    if i <= seg {
        -1.0 + (i as f32 / seg as f32) * 0.28
    } else if i > seg && i <= seg + 1 {
        0.72
    } else {
        0.72 + ((i - seg - 1) as f32 / seg as f32) * 0.28
    }
}

fn push_raw_box(out: &mut GeometryBuilder, hw: f32, hh: f32, hd: f32, xform: Mat4) {
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let faces = [
        (
            [
                Vec3::new(hw, -hh, hd),
                Vec3::new(hw, -hh, -hd),
                Vec3::new(hw, hh, -hd),
                Vec3::new(hw, hh, hd),
            ],
            Vec3::X,
        ),
        (
            [
                Vec3::new(-hw, -hh, -hd),
                Vec3::new(-hw, -hh, hd),
                Vec3::new(-hw, hh, hd),
                Vec3::new(-hw, hh, -hd),
            ],
            Vec3::NEG_X,
        ),
        (
            [
                Vec3::new(-hw, hh, hd),
                Vec3::new(hw, hh, hd),
                Vec3::new(hw, hh, -hd),
                Vec3::new(-hw, hh, -hd),
            ],
            Vec3::Y,
        ),
        (
            [
                Vec3::new(-hw, -hh, -hd),
                Vec3::new(hw, -hh, -hd),
                Vec3::new(hw, -hh, hd),
                Vec3::new(-hw, -hh, hd),
            ],
            Vec3::NEG_Y,
        ),
        (
            [
                Vec3::new(-hw, -hh, hd),
                Vec3::new(hw, -hh, hd),
                Vec3::new(hw, hh, hd),
                Vec3::new(-hw, hh, hd),
            ],
            Vec3::Z,
        ),
        (
            [
                Vec3::new(hw, -hh, -hd),
                Vec3::new(-hw, -hh, -hd),
                Vec3::new(-hw, hh, -hd),
                Vec3::new(hw, hh, -hd),
            ],
            Vec3::NEG_Z,
        ),
    ];
    let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for (pts, n) in faces {
        let wn = (norm_m * n).normalize_or(Vec3::Y).to_array();
        let vs = [
            MeshVertex {
                pos: xform.transform_point3(pts[0]).to_array(),
                normal: wn,
                uv: uvs[0],
            },
            MeshVertex {
                pos: xform.transform_point3(pts[1]).to_array(),
                normal: wn,
                uv: uvs[1],
            },
            MeshVertex {
                pos: xform.transform_point3(pts[2]).to_array(),
                normal: wn,
                uv: uvs[2],
            },
            MeshVertex {
                pos: xform.transform_point3(pts[3]).to_array(),
                normal: wn,
                uv: uvs[3],
            },
        ];
        out.push_quad(vs[0], vs[1], vs[2], vs[3]);
    }
}

/// Upstream `N(mat, [w, h, d], [x, y_bottom, z], { radius, rotationY })`.
pub fn push_box_sized(
    out: &mut GeometryBuilder,
    size: [f32; 3],
    base_pos: [f32; 3],
    radius: f32,
    rot_y: f32,
) {
    let m = Mat4::from_translation(Vec3::new(
        base_pos[0],
        base_pos[1] + size[1] * 0.5,
        base_pos[2],
    )) * Mat4::from_rotation_y(rot_y);
    push_rounded_box(out, size[0], size[1], size[2], radius, 2, m);
}

/// Upstream `P(mat, x0, x1, y0, y1, z0, z1, { radius })`.
pub fn push_box_bounds(
    out: &mut GeometryBuilder,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    radius: f32,
) {
    let w = (x1 - x0).abs();
    let h = (y1 - y0).abs();
    let d = (z1 - z0).abs();
    let m = Mat4::from_translation(Vec3::new(
        (x0 + x1) * 0.5,
        (y0 + y1) * 0.5,
        (z0 + z1) * 0.5,
    ));
    push_rounded_box(out, w, h, d, radius, 2, m);
}

/// Three.js `CylinderGeometry(radius_top, radius_bot, height, seg, 1, open_ended, theta_start, theta_len)`.
pub fn push_cylinder(
    out: &mut GeometryBuilder,
    radius_top: f32,
    radius_bot: f32,
    height: f32,
    segments: u32,
    open_ended: bool,
    theta_start: f32,
    theta_len: f32,
    xform: Mat4,
) {
    let seg = segments.max(3) as usize;
    let half_h = height * 0.5;
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let slope = (radius_bot - radius_top) / height.max(1e-4);

    let base = out.vertices.len() as u32;
    for iy in 0..=1 {
        let v = iy as f32;
        let y = if iy == 0 { half_h } else { -half_h };
        let r = if iy == 0 { radius_top } else { radius_bot };
        for ix in 0..=seg {
            let u = ix as f32 / seg as f32;
            let theta = theta_start + u * theta_len;
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            let p = Vec3::new(r * sin_t, y, r * cos_t);
            let n = Vec3::new(sin_t, slope, cos_t).normalize_or(Vec3::X);
            out.vertices.push(MeshVertex {
                pos: xform.transform_point3(p).to_array(),
                normal: (norm_m * n).normalize_or(Vec3::Y).to_array(),
                uv: [u, 1.0 - v],
            });
        }
    }
    let row = (seg + 1) as u32;
    for ix in 0..seg as u32 {
        let a = base + ix;
        let b = base + row + ix;
        let c = b + 1;
        let d_idx = a + 1;
        out.indices.extend_from_slice(&[a, b, d_idx, b, c, d_idx]);
    }

    if !open_ended {
        for (is_top, r, y, ny) in [
            (true, radius_top, half_h, 1.0f32),
            (false, radius_bot, -half_h, -1.0f32),
        ] {
            if r <= 1e-5 {
                continue;
            }
            let center_idx = out.vertices.len() as u32;
            let wn = (norm_m * Vec3::new(0.0, ny, 0.0))
                .normalize_or(Vec3::Y)
                .to_array();
            out.vertices.push(MeshVertex {
                pos: xform.transform_point3(Vec3::new(0.0, y, 0.0)).to_array(),
                normal: wn,
                uv: [0.5, 0.5],
            });
            for ix in 0..=seg {
                let u = ix as f32 / seg as f32;
                let theta = theta_start + u * theta_len;
                let sin_t = theta.sin();
                let cos_t = theta.cos();
                let p = Vec3::new(r * sin_t, y, r * cos_t);
                out.vertices.push(MeshVertex {
                    pos: xform.transform_point3(p).to_array(),
                    normal: wn,
                    uv: [sin_t * 0.5 + 0.5, cos_t * 0.5 * ny + 0.5],
                });
            }
            for ix in 0..seg as u32 {
                let i1 = center_idx + 1 + ix;
                let i2 = center_idx + 2 + ix;
                if is_top {
                    out.indices.extend_from_slice(&[center_idx, i1, i2]);
                } else {
                    out.indices.extend_from_slice(&[center_idx, i2, i1]);
                }
            }
        }
    }
}

/// Upstream `F(mat, r_bot, height, [x, y_bot, z], { radiusTop, segments })`.
pub fn push_cylinder_at(
    out: &mut GeometryBuilder,
    radius_bot: f32,
    radius_top: f32,
    height: f32,
    base_pos: [f32; 3],
    segments: u32,
) {
    let m = Mat4::from_translation(Vec3::new(
        base_pos[0],
        base_pos[1] + height * 0.5,
        base_pos[2],
    ));
    push_cylinder(
        out,
        radius_top,
        radius_bot,
        height,
        segments,
        false,
        0.0,
        std::f32::consts::TAU,
        m,
    );
}

/// Upstream `I(mat, p0, p1, radius, { segments })`.
pub fn push_segment_tube(
    out: &mut GeometryBuilder,
    p0: Vec3,
    p1: Vec3,
    radius: f32,
    segments: u32,
) {
    let diff = p1 - p0;
    let len = diff.length();
    if len <= 1e-5 {
        return;
    }
    let mid = (p0 + p1) * 0.5;
    let q = Quat::from_rotation_arc(Vec3::Y, diff / len);
    let m = Mat4::from_translation(mid) * Mat4::from_quat(q);
    push_cylinder(
        out,
        radius,
        radius,
        len,
        segments,
        false,
        0.0,
        std::f32::consts::TAU,
        m,
    );
}

/// Upstream `Ca(mat, p0, p1, sag, radius=0.012)` — hanging catenary cable.
pub fn push_catenary_wire(
    out: &mut GeometryBuilder,
    p0: Vec3,
    p1: Vec3,
    sag: f32,
    radius: f32,
) {
    let steps = 14usize;
    let segs = 5usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let mut p = p0.lerp(p1, t);
        p.y -= sag * 4.0 * t * (1.0 - t);
        pts.push(p);
    }
    let ring_count = pts.len();
    let mut prev_t = (pts[1] - pts[0]).normalize_or(Vec3::X);
    let mut prev_n = prev_t
        .cross(if prev_t.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z })
        .normalize();

    let base = out.vertices.len() as u32;
    for (idx, &p) in pts.iter().enumerate() {
        let tan = if idx == 0 {
            (pts[1] - pts[0]).normalize_or(Vec3::X)
        } else if idx + 1 == ring_count {
            (pts[idx] - pts[idx - 1]).normalize_or(Vec3::X)
        } else {
            (pts[idx + 1] - pts[idx - 1]).normalize_or(Vec3::X)
        };
        let rot = Quat::from_rotation_arc(prev_t, tan);
        prev_n = (rot * prev_n).normalize();
        prev_t = tan;
        let b = tan.cross(prev_n).normalize();
        let u = idx as f32 / steps as f32;
        for j in 0..=segs {
            let v = j as f32 / segs as f32;
            let ang = v * std::f32::consts::TAU;
            let n = prev_n * ang.cos() + b * ang.sin();
            out.vertices.push(MeshVertex {
                pos: (p + n * radius).to_array(),
                normal: n.to_array(),
                uv: [u, v],
            });
        }
    }
    let row = (segs + 1) as u32;
    for i in 0..steps as u32 {
        for j in 0..segs as u32 {
            let a = base + i * row + j;
            let b = a + row;
            let c = b + 1;
            let d = a + 1;
            out.indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
}

/// Three.js `SphereGeometry` with optional partial phi range (used for lamps, woks, satellite dishes).
pub fn push_sphere_arc(
    out: &mut GeometryBuilder,
    radius: f32,
    w_segs: u32,
    h_segs: u32,
    phi_start: f32,
    phi_len: f32,
    theta_start: f32,
    theta_len: f32,
    xform: Mat4,
) {
    let ws = w_segs.max(3) as usize;
    let hs = h_segs.max(2) as usize;
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let base = out.vertices.len() as u32;

    for iy in 0..=hs {
        let v = iy as f32 / hs as f32;
        let theta = theta_start + v * theta_len;
        for ix in 0..=ws {
            let u = ix as f32 / ws as f32;
            let phi = phi_start + u * phi_len;
            let p = Vec3::new(
                -radius * phi.cos() * theta.sin(),
                radius * theta.cos(),
                radius * phi.sin() * theta.sin(),
            );
            let n = p.normalize_or(Vec3::Y);
            out.vertices.push(MeshVertex {
                pos: xform.transform_point3(p).to_array(),
                normal: (norm_m * n).normalize_or(Vec3::Y).to_array(),
                uv: [u, 1.0 - v],
            });
        }
    }
    let row = (ws + 1) as u32;
    for iy in 0..hs as u32 {
        for ix in 0..ws as u32 {
            let a = base + iy * row + ix + 1;
            let b = base + iy * row + ix;
            let c = base + (iy + 1) * row + ix;
            let d = base + (iy + 1) * row + ix + 1;
            out.indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
}

/// Three.js `TorusGeometry` (`Re` for tires, mirror rims).
pub fn push_torus(
    out: &mut GeometryBuilder,
    radius: f32,
    tube: f32,
    radial_segs: u32,
    tubular_segs: u32,
    xform: Mat4,
) {
    let rs = radial_segs.max(3) as usize;
    let ts = tubular_segs.max(6) as usize;
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let base = out.vertices.len() as u32;

    for j in 0..=rs {
        let v = j as f32 / rs as f32 * std::f32::consts::TAU;
        for i in 0..=ts {
            let u = i as f32 / ts as f32 * std::f32::consts::TAU;
            let center = Vec3::new(radius * u.cos(), radius * u.sin(), 0.0);
            let vertex = Vec3::new(
                (radius + tube * v.cos()) * u.cos(),
                (radius + tube * v.cos()) * u.sin(),
                tube * v.sin(),
            );
            let n = (vertex - center).normalize_or(Vec3::Z);
            out.vertices.push(MeshVertex {
                pos: xform.transform_point3(vertex).to_array(),
                normal: (norm_m * n).normalize_or(Vec3::Y).to_array(),
                uv: [i as f32 / ts as f32, j as f32 / rs as f32],
            });
        }
    }
    let row = (ts + 1) as u32;
    for j in 1..=rs as u32 {
        for i in 1..=ts as u32 {
            let a = base + row * j + i - 1;
            let b = base + row * (j - 1) + i - 1;
            let c = base + row * (j - 1) + i;
            let d = base + row * j + i;
            out.indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
}

/// Three.js `PlaneGeometry(w, h)` facing +Z in local space.
pub fn push_plane(out: &mut GeometryBuilder, w: f32, h: f32, xform: Mat4) {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let wn = (norm_m * Vec3::Z).normalize_or(Vec3::Z).to_array();
    let pts = [
        (Vec3::new(-hw, -hh, 0.0), [0.0, 0.0]),
        (Vec3::new(hw, -hh, 0.0), [1.0, 0.0]),
        (Vec3::new(hw, hh, 0.0), [1.0, 1.0]),
        (Vec3::new(-hw, hh, 0.0), [0.0, 1.0]),
    ];
    let vs = pts.map(|(p, uv)| MeshVertex {
        pos: xform.transform_point3(p).to_array(),
        normal: wn,
        uv,
    });
    out.push_quad(vs[0], vs[1], vs[2], vs[3]);
}

/// Plane with custom UV subrect `(u0, v0, u1, v1)` (matching `Kc` sign atlas planes).
pub fn push_plane_uv(
    out: &mut GeometryBuilder,
    w: f32,
    h: f32,
    uv_rect: [f32; 4],
    xform: Mat4,
) {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let [u0, v0, u1, v1] = uv_rect;
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    let wn = (norm_m * Vec3::Z).normalize_or(Vec3::Z).to_array();
    let pts = [
        (Vec3::new(-hw, -hh, 0.0), [u0, v0]),
        (Vec3::new(hw, -hh, 0.0), [u1, v0]),
        (Vec3::new(hw, hh, 0.0), [u1, v1]),
        (Vec3::new(-hw, hh, 0.0), [u0, v1]),
    ];
    let vs = pts.map(|(p, uv)| MeshVertex {
        pos: xform.transform_point3(p).to_array(),
        normal: wn,
        uv,
    });
    out.push_quad(vs[0], vs[1], vs[2], vs[3]);
}

/// Ground/Floor surface plane facing +Y (`Ja`).
pub fn push_ground_rect(out: &mut GeometryBuilder, x0: f32, x1: f32, z0: f32, z1: f32, y: f32) {
    let n = [0.0, 1.0, 0.0];
    let vs = [
        MeshVertex {
            pos: [x0, y, z1],
            normal: n,
            uv: [0.0, 0.0],
        },
        MeshVertex {
            pos: [x1, y, z1],
            normal: n,
            uv: [1.0, 0.0],
        },
        MeshVertex {
            pos: [x1, y, z0],
            normal: n,
            uv: [1.0, 1.0],
        },
        MeshVertex {
            pos: [x0, y, z0],
            normal: n,
            uv: [0.0, 1.0],
        },
    ];
    out.push_quad(vs[0], vs[1], vs[2], vs[3]);
}

/// Extrude a 2D polygon along +Z (`Xe`), used for stop sign, triangular roof lid, motel arrow.
/// Note: `poly` should be convex or simple CCW fan/ear-clippable polygon in XY plane.
pub fn push_extruded_poly(
    out: &mut GeometryBuilder,
    poly: &[Vec2],
    depth: f32,
    bevel: f32,
    xform: Mat4,
) {
    if poly.len() < 3 {
        return;
    }
    let norm_m = Mat3::from_mat4(xform).inverse().transpose();
    // Ear-clip simple 2D polygon for top & bottom caps
    let tris = triangulate_2d(poly);
    let mut min_p = Vec2::splat(f32::INFINITY);
    let mut max_p = Vec2::splat(f32::NEG_INFINITY);
    for &p in poly {
        min_p = min_p.min(p);
        max_p = max_p.max(p);
    }
    let span = (max_p - min_p).max(Vec2::splat(1e-4));

    let z_front = depth + bevel;
    let z_back = -bevel;
    let fn_front = (norm_m * Vec3::Z).normalize_or(Vec3::Z).to_array();
    let fn_back = (norm_m * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z).to_array();

    for &[i0, i1, i2] in &tris {
        let p0 = poly[i0];
        let p1 = poly[i1];
        let p2 = poly[i2];
        let uv0 = ((p0 - min_p) / span).to_array();
        let uv1 = ((p1 - min_p) / span).to_array();
        let uv2 = ((p2 - min_p) / span).to_array();
        out.push_tri(
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p0.x, p0.y, z_front)).to_array(),
                normal: fn_front,
                uv: uv0,
            },
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p1.x, p1.y, z_front)).to_array(),
                normal: fn_front,
                uv: uv1,
            },
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p2.x, p2.y, z_front)).to_array(),
                normal: fn_front,
                uv: uv2,
            },
        );
        out.push_tri(
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p0.x, p0.y, z_back)).to_array(),
                normal: fn_back,
                uv: uv0,
            },
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p2.x, p2.y, z_back)).to_array(),
                normal: fn_back,
                uv: uv2,
            },
            MeshVertex {
                pos: xform.transform_point3(Vec3::new(p1.x, p1.y, z_back)).to_array(),
                normal: fn_back,
                uv: uv1,
            },
        );
    }

    // Side walls
    let area = signed_area_2d(poly);
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let edge = b - a;
        let side_n_2d = Vec2::new(edge.y * sign, -edge.x * sign).normalize_or(Vec2::X);
        let wn = (norm_m * Vec3::new(side_n_2d.x, side_n_2d.y, 0.0))
            .normalize_or(Vec3::X)
            .to_array();
        let v0 = MeshVertex {
            pos: xform.transform_point3(Vec3::new(a.x, a.y, z_back)).to_array(),
            normal: wn,
            uv: [0.0, 0.0],
        };
        let v1 = MeshVertex {
            pos: xform.transform_point3(Vec3::new(b.x, b.y, z_back)).to_array(),
            normal: wn,
            uv: [1.0, 0.0],
        };
        let v2 = MeshVertex {
            pos: xform.transform_point3(Vec3::new(b.x, b.y, z_front)).to_array(),
            normal: wn,
            uv: [1.0, 1.0],
        };
        let v3 = MeshVertex {
            pos: xform.transform_point3(Vec3::new(a.x, a.y, z_front)).to_array(),
            normal: wn,
            uv: [0.0, 1.0],
        };
        out.push_quad(v0, v1, v2, v3);
    }
}

fn signed_area_2d(pts: &[Vec2]) -> f32 {
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

fn triangulate_2d(pts: &[Vec2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let ccw = signed_area_2d(pts) >= 0.0;
    let mut idx: Vec<usize> = if ccw {
        (0..n).collect()
    } else {
        (0..n).rev().collect()
    };
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    while idx.len() > 3 && guard < n * n + 8 {
        guard += 1;
        let len = idx.len();
        let mut clipped = false;
        for i in 0..len {
            let i0 = idx[(i + len - 1) % len];
            let i1 = idx[i];
            let i2 = idx[(i + 1) % len];
            let a = pts[i0];
            let b = pts[i1];
            let c = pts[i2];
            if cross2d(b - a, c - a) <= 1e-6 {
                continue;
            }
            let any_inside = idx.iter().any(|&k| {
                k != i0 && k != i1 && k != i2 && point_in_tri(pts[k], a, b, c)
            });
            if !any_inside {
                tris.push([i0, i1, i2]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

fn cross2d(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

fn point_in_tri(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let c1 = cross2d(b - a, p - a);
    let c2 = cross2d(c - b, p - b);
    let c3 = cross2d(a - c, p - c);
    c1 >= -1e-6 && c2 >= -1e-6 && c3 >= -1e-6
}

/// Upstream `on` CameraRig: Orthographic framing auto-fit + `Qt` gentle drift + mirror camera.
#[derive(Clone, Debug)]
pub struct CameraView {
    pub azimuth: f32,
    pub elevation: f32,
    pub zoom: f32,
}

#[derive(Clone, Debug)]
pub struct MachiCamera {
    pub pos: Vec3,
    pub target: Vec3,
    pub base: Vec3,
    pub up: Vec3,
    pub default_view: CameraView,
    pub fit_center: Vec3,
    pub fit_up: Vec3,
    pub fit_half_w: f32,
    pub fit_half_h: f32,
    pub half_height: f32,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    pub near: f32,
    pub far: f32,
    pub zoom: f32,
    pub aspect: f32,
    pub proj: Mat4,
    pub view: Mat4,
    pub proj_inv: Mat4,
    pub cam_world: Mat4,
    pub view_proj: Mat4,
    pub focus_distance: f32,
}

impl MachiCamera {
    pub fn from_framing(
        points: &[Vec3],
        default_view: CameraView,
        aspect: f32,
        motion: bool,
        motion_time: f32,
    ) -> Self {
        let dir = Vec3::new(
            default_view.azimuth.sin() * default_view.elevation.cos(),
            default_view.elevation.sin(),
            default_view.azimuth.cos() * default_view.elevation.cos(),
        );
        let forward = -dir;
        let n = forward.cross(Vec3::Y).normalize_or(Vec3::X);
        let r = n.cross(forward).normalize_or(Vec3::Y);

        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &p in points {
            let tx = p.dot(n);
            let ty = p.dot(r);
            min_x = min_x.min(tx);
            max_x = max_x.max(tx);
            min_y = min_y.min(ty);
            max_y = max_y.max(ty);
        }
        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        let fit_center = n * cx + r * cy;
        let fit_half_w = (max_x - min_x) * 0.5;
        let fit_half_h = (max_y - min_y) * 0.5;

        let margin = 1.0 - 0.02 * 2.0 - 0.05; // 1 - $t*2 - en = 0.91
        let aspect = aspect.max(0.1);
        let half_height = (fit_half_h.max(fit_half_w / aspect)) / margin;
        let excess_h = (fit_half_h / margin - half_height / default_view.zoom).max(0.0);
        let base = fit_center + r * (excess_h * 0.7);
        let shift_y = half_height * 0.05;
        let left = -half_height * aspect;
        let right = half_height * aspect;
        let top = half_height - shift_y;
        let bottom = -half_height - shift_y;

        let mut view_az = default_view.azimuth;
        let mut view_el = default_view.elevation;
        let mut view_zoom = default_view.zoom;
        let mut target = base;

        if motion {
            let t_wave = |period: f32, phase: f32| -> f32 {
                (motion_time / period * std::f32::consts::TAU + phase).sin()
            };
            let deg = std::f32::consts::PI / 180.0;
            let drift_az = (15.0 * t_wave(67.0, 0.0) + 5.0 * t_wave(29.0, 1.3)) * deg;
            let drift_el = (4.0 * t_wave(47.0, 0.7)) * deg;
            let drift_zoom = (0.08 * t_wave(41.0, 2.1)).exp();
            let pan_x = 0.45 * t_wave(53.0, 0.4);
            let pan_z = 0.3 * t_wave(71.0, 2.6);

            let az_range = 75.0 * deg;
            view_az = (default_view.azimuth + drift_az)
                .clamp(default_view.azimuth - az_range, default_view.azimuth + az_range);
            view_el = (default_view.elevation + drift_el).clamp(20.0 * deg, 70.0 * deg);
            view_zoom = (default_view.zoom * drift_zoom).clamp(0.75, 3.6);

            let right_axis = Vec3::new(default_view.azimuth.cos(), 0.0, -default_view.azimuth.sin());
            let back_axis = Vec3::new(-default_view.azimuth.sin(), 0.0, -default_view.azimuth.cos());
            let pan_scale = (default_view.zoom / view_zoom).min(1.0);
            target = base
                + right_axis * (pan_x * pan_scale).clamp(-5.0, 5.0)
                + back_axis * (pan_z * pan_scale).clamp(-5.0, 5.0);
        }

        let cam_dist = 60.0; // tn = 60
        let pos_dir = Vec3::new(
            view_az.sin() * view_el.cos(),
            view_el.sin(),
            view_az.cos() * view_el.cos(),
        );
        let pos = target + pos_dir * cam_dist;
        let near = 0.1f32;
        let far = 200.0f32;

        // OrthographicCamera scales the half-extents about the frustum
        // center. The vertical layout offset remains in camera space.
        let mid_y = (bottom + top) * 0.5;
        let half_y = (top - bottom) * 0.5 / view_zoom;
        let proj = Mat4::orthographic_rh(
            left / view_zoom,
            right / view_zoom,
            mid_y - half_y,
            mid_y + half_y,
            near,
            far,
        );
        let view = Mat4::look_at_rh(pos, target, Vec3::Y);
        let view_proj = proj * view;
        let proj_inv = proj.inverse();
        let cam_world = view.inverse();
        let focus_distance = pos.distance(target);

        Self {
            pos,
            target,
            base,
            up: Vec3::Y,
            default_view,
            fit_center,
            fit_up: r,
            fit_half_w,
            fit_half_h,
            half_height,
            left,
            right,
            top,
            bottom,
            near,
            far,
            zoom: view_zoom,
            aspect,
            proj,
            view,
            proj_inv,
            cam_world,
            view_proj,
            focus_distance,
        }
    }

    pub fn depth_of(&self, world_pt: Vec3) -> f32 {
        let dir = (self.target - self.pos).normalize_or(Vec3::NEG_Z);
        (world_pt - self.pos).dot(dir)
    }

    pub fn pixels_per_unit(&self, pixel_height: f32) -> f32 {
        let world_h = (self.top - self.bottom) / self.zoom.max(1e-4);
        pixel_height.max(1.0) / world_h.max(1e-4)
    }

    /// Mirrored camera matrix across `y = plane_y` (`pi` ReflectionProbe).
    pub fn mirror_view_proj(&self, plane_y: f32) -> (Mat4, Mat4) {
        let m_pos = Vec3::new(self.pos.x, 2.0 * plane_y - self.pos.y, self.pos.z);
        let m_target = Vec3::new(self.target.x, 2.0 * plane_y - self.target.y, self.target.z);
        // Mirror view-up vector (`up.y = -up.y`) then invert culling or use flipped up
        let cam_rot = self.cam_world;
        let orig_up = (cam_rot.transform_vector3(Vec3::Y)).normalize_or(Vec3::Y);
        let m_up = Vec3::new(orig_up.x, -orig_up.y, orig_up.z).normalize_or(Vec3::NEG_Y);
        let m_view = Mat4::look_at_rh(m_pos, m_target, m_up);
        let vp = self.proj * m_view;
        // Three.js textureMatrix maps NDC [-1,1] -> UV [0,1] (in wgpu Y is flipped in screen space)
        let bias = Mat4::from_cols_array(&[
            0.5, 0.0, 0.0, 0.0,
            0.0, -0.5, 0.0, 0.0,
            0.0, 0.0, 0.5, 0.0,
            0.5, 0.5, 0.5, 1.0,
        ]);
        (vp, bias * vp)
    }
}
