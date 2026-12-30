//! dioramaParticleSurfaces.ts. In the web API "sphere" identifies the
//! cylinder lattice, and "cone" the four triangular faces.
use super::formation::Family;
use glam::{Vec3, vec3 as v};
use std::f32::consts::TAU;
pub(super) struct Surface {
    pub points: Vec<(Vec3, Vec3)>,
    pub radius: f32,
    pub spacing: f32,
}
impl Surface {
    pub fn new(family: Family, stretch: f32) -> Self {
        let mut pts = Vec::with_capacity(576);
        let spacing;
        match family {
            Family::Box => {
                let (mut n, mut m) = (2, 2);
                for a in 2..=96 {
                    let h = ((a - 1) as f32 * stretch).round() as usize + 1;
                    if 2 * (a * h * 2 + a * a) + 8 - 4 * (a * 2 + h) > 576 {
                        break;
                    }
                    (n, m) = (a, h);
                }
                let axis = |i: usize, n: usize| (i as f32 / (n - 1) as f32 - 0.5) * 1.1;
                spacing = 1.1 / (n.min(m) - 1) as f32;
                for y in 0..m {
                    for z in 0..n {
                        for x in 0..n {
                            if x == 0 || y == 0 || z == 0 || x == n - 1 || y == m - 1 || z == n - 1
                            {
                                let p = v(axis(x, n), axis(y, m), axis(z, n));
                                pts.push((p, p.normalize()));
                            }
                        }
                    }
                }
            }
            Family::Sphere => {
                let rows = (576. / (TAU * 0.58 / (1.5 * stretch))).sqrt().round() as usize;
                let columns = 576 / rows;
                spacing = (1.5 / (rows - 1) as f32).max(TAU * 0.58 / columns as f32);
                for j in 0..rows {
                    let y = (j as f32 / (rows - 1) as f32 - 0.5) * 1.5;
                    for i in 0..columns {
                        let (s, c) = (i as f32 / columns as f32 * TAU).sin_cos();
                        pts.push((v(0.58 * c, y, 0.58 * s), v(c, 0., s)));
                    }
                }
            }
            Family::Cone => {
                let vs = [
                    v(0., 0.86, 0.),
                    v(-0.81, -0.5, 0.47),
                    v(0.81, -0.5, 0.47),
                    v(0., -0.5, -0.94),
                ];
                let mut n = 1;
                while 2 * (n + 2) * (n + 3) <= 576 {
                    n += 1;
                }
                spacing = vs[0].distance(vs[1]) / n as f32;
                for [a, b, c] in [[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]] {
                    for i in 0..=n {
                        for j in 0..=n - i {
                            let u = i as f32 / n as f32;
                            let w = j as f32 / n as f32;
                            let p = vs[a] * u + vs[b] * w + vs[c] * (1. - u - w);
                            pts.push((p, (p + Vec3::Y * 0.16).normalize()));
                        }
                    }
                }
            }
            Family::Torus => {
                spacing = TAU * 0.8 / 48.;
                for i in 0..48 {
                    let (s, c) = (i as f32 / 48. * TAU).sin_cos();
                    for j in 0..12 {
                        let (a, b) = (j as f32 / 12. * TAU).sin_cos();
                        let r = 0.68 + 0.12 * b;
                        pts.push((v(r * c, 0.12 * a, r * s), v(b * c, a, b * s)));
                    }
                }
            }
        }
        let radius = pts.iter().map(|(p, _)| p.length()).sum::<f32>() / pts.len() as f32;
        Self {
            points: pts,
            radius,
            spacing: spacing / radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surface_budget_and_normals() {
        for family in [Family::Box, Family::Torus, Family::Sphere, Family::Cone] {
            for stretch in [1., 1.5, 2.75, 3.5] {
                let s = Surface::new(family, stretch);
                assert!((300..=576).contains(&s.points.len()));
                assert!(
                    s.points
                        .iter()
                        .all(|(p, n)| p.is_finite() && n.is_normalized())
                );
            }
        }
    }
}
