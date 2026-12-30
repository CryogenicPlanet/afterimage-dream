//! A hillside town for distant views. Two rings of terraces below the
//! observer, assembled from instances of a unit cube, a hipped roof, and
//! a cone. Interior lights live in the facade shader, not in the light list.
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::{PI, TAU};

pub const FINISH: &str = include_str!("vista.wgsl");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Wall { columns: u8, floors: u8 },
    Cornice,
    Roof,
    Spire,
}
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub piece: Piece,
    pub transform: Mat4,
    pub color: u32,
    pub seed: f32,
}
fn noise(mut n: u32) -> f32 {
    n = n.wrapping_mul(747796405).wrapping_add(2891336453);
    n = ((n >> ((n >> 28) + 4)) ^ n).wrapping_mul(277803737);
    ((n >> 22) ^ n) as f32 / u32::MAX as f32
}

/// Extends from 40 to 100 metres. Set drop to the height of the camera's
/// floor above street level. The station and hotel overlook the same lamps.
pub fn hillside(seed: u32, drop: f32, mut add: impl FnMut(Part)) {
    let lime = [0x82737b, 0xaa7d62, 0x716d74, 0x805659, 0xa88d7d, 0x657083];
    let slate = [0x242a45, 0x34314a, 0x273f47, 0x613b40];
    for (ring, lots, radius) in [(0u32, 36u32, 47.), (1, 62, 83.)] {
        for lot in 0..lots {
            let n = seed.wrapping_add(ring * 1500 + lot * 19);
            let r = |i: u32| noise(n.wrapping_add(i));
            let angle = TAU * (lot as f32 + ring as f32 * 0.72) / lots as f32;
            let slope = (angle * 3. + 2.4).cos() * 2.1 + (angle * 7.).sin() * 1.07;
            // Streets and a gap along the railway.
            if r(1) < 0.10 || (angle.sin() * radius - 4.).abs() < 5.4 {
                continue;
            }
            let tower = lot % 13 == 3 && ring == 1;
            let floors = if tower { 8 } else { 5 + (r(2) * 2.9) as u8 };
            let width = if tower { 3.65 } else { 5.52 + 1.48 * r(3) };
            let depth = if tower { 3.65 } else { 4.8 + 1.31 * r(4) };
            let high = (floors as f32) * 2.48;
            let top = high - 12.9 - drop + slope + 1.8 * r(6) + ring as f32 * 1.2;
            let eaves = if tower { 1.47 } else { 1.32 + r(7) * 1.79 };
            let point = vec3(angle.sin(), 0., angle.cos()) * (radius + r(8) * 2.9);
            let root = Mat4::from_rotation_translation(
                Quat::from_rotation_y(angle + PI),
                point + Vec3::Y * top,
            );
            let mut part = |piece, center, size, color| {
                add(Part {
                    piece,
                    transform: root
                        * Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, center),
                    color,
                    seed: r(0),
                });
            };
            let color = lime[(r(9) * 5.99) as usize];
            let tile = slate[(r(10) * 3.99) as usize];
            let columns = if tower { 2 } else { 3 + (r(5) > 0.43) as u8 };
            part(
                Piece::Wall { columns, floors },
                vec3(0., -high * 0.5, 0.),
                vec3(width, high, depth),
                color,
            );
            part(
                Piece::Cornice,
                Vec3::ZERO,
                vec3(width + 0.24, 0.28, depth + 0.24),
                0xb0937e,
            );
            part(
                Piece::Roof,
                vec3(0., eaves * 0.5, 0.),
                vec3(width + 0.51, eaves, depth + 0.51),
                tile,
            );
            if tower {
                part(
                    Piece::Wall {
                        columns: 2,
                        floors: 1,
                    },
                    vec3(0., eaves + 1., 0.),
                    vec3(2., 2.6, 1.81),
                    color,
                );
                part(
                    Piece::Spire,
                    vec3(0., eaves + 4.53, 0.),
                    vec3(1.62, 4.84, 1.62),
                    0x204750,
                );
                part(
                    Piece::Cornice,
                    vec3(0., eaves + 7.37, 0.),
                    vec3(0.09, 1.25, 0.09),
                    0xdaa267,
                );
            } else {
                // Chimneys and dormers grow out of the slope.
                let chimney = r(11) * width * 0.63 - width * 0.315;
                part(
                    Piece::Cornice,
                    vec3(chimney, eaves * 0.62, 0.),
                    vec3(0.48, eaves + 0.92, 0.56),
                    0x754147,
                );
                part(
                    Piece::Cornice,
                    vec3(chimney, eaves * 1.12 + 0.46, 0.),
                    vec3(0.61, 0.17, 0.68),
                    0x41343a,
                );
                if r(14) > 0.38 && eaves > 1.8 {
                    for x in [-width * 0.24, width * 0.24] {
                        part(
                            Piece::Wall {
                                columns: 1,
                                floors: 1,
                            },
                            vec3(x, eaves * 0.295, depth * 0.33),
                            vec3(1.01, 1.42, 1.36),
                            color,
                        );
                        part(
                            Piece::Roof,
                            vec3(x, eaves * 0.295 + 0.91, depth * 0.33),
                            vec3(1.17, 0.48, 1.52),
                            tile,
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_skyline_at_both_elevations() {
        let build = |lift| {
            let mut parts = Vec::new();
            hillside(345, lift, |p| parts.push(p));
            parts
        };
        let high = build(10.);
        let low = build(2.);
        assert!(high.len() > 360 && high.len() < 990);
        assert_eq!(low.len(), high.len());
        for (p, q) in high.iter().zip(low) {
            let offset = p.transform.w_axis.truncate();
            assert!(offset.with_y(0.).length() > 39.);
            assert!(p.transform.determinant() > 0.);
            assert!((q.transform.w_axis.truncate() - offset - Vec3::Y * 8.).length() < 0.0001);
            assert_eq!(q.piece, p.piece);
        }
    }
}
