//! Locate bearings on the finished mesh. A bounding box would bolt a
//! wing to empty air at a waist, or put both ends of an axle over a hole.
use crate::{Asset, model::*};

#[derive(Clone, Copy)]
pub struct Socket {
    pub pivot: [f32; 3],
    /// Prefer a concentric support on a continuously rotating shaft.
    pub axle: Option<[f32; 3]>,
}

const LIMIT: f32 = 1.35;
fn foot(body: &Asset, socket: Socket) -> Option<V> {
    let p = V::from(socket.pivot);
    let axle = socket.axle.map(V::from).and_then(V::try_normalize);
    let mut nearest = V::ZERO;
    let mut gap = f32::INFINITY;
    let mut shaft = f32::INFINITY;
    let mut consider = |x: V| {
        let d = x.distance_squared(p);
        if d < gap {
            gap = d;
            nearest = x
        }
    };
    for part in &body.parts {
        for tri in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| V::from(part.vertices[i as usize].position));
            let normal = (b - a).cross(c - a);
            let norm = normal.length_squared();
            if norm < 1e-18 {
                continue;
            }
            let height = normal.dot(p - a);
            let inside = |x: V| {
                (b - a).cross(x - a).dot(normal) >= 0.
                    && (c - b).cross(x - b).dot(normal) >= 0.
                    && (a - c).cross(x - c).dot(normal) >= 0.
            };
            let flat = p - normal * (height / norm);
            if inside(flat) {
                consider(flat)
            } else {
                for (o, v) in [(a, b - a), (b, c - b), (c, a - c)] {
                    let t = ((p - o).dot(v) / v.length_squared()).clamp(0., 1.);
                    consider(o + t * v);
                }
            }
            if let Some(dir) = axle {
                let d = normal.dot(dir);
                if d.abs() > 1e-6 * norm.sqrt() {
                    let t = -height / d;
                    if t.abs() < shaft.abs() && inside(p + t * dir) {
                        shaft = t
                    }
                }
            }
        }
    }
    // Never draw across an intentionally separate assembly or double a
    // supplied bearing. Accept either face, regardless of winding.
    let d = gap.sqrt();
    if !(0.012..=LIMIT).contains(&d) {
        return None;
    }
    if let Some(dir) = axle
        && shaft.abs() <= (2.5 * d + 0.05).min(LIMIT)
    {
        return Some(p + dir * shaft);
    }
    Some(nearest)
}

/// Fasten fixed hinges and axles once at build time. All sockets target
/// the same parent surface, never the hardware fitted on the previous one.
pub fn fit(body: &mut Asset, sockets: impl IntoIterator<Item = Socket>) {
    let mut m = Model::default();
    for s in sockets {
        let Some(base) = foot(body, s) else { continue };
        let pivot = V::from(s.pivot);
        let length = pivot.distance(base);
        let r = (0.065 * length + 0.006).min(0.031);
        let axis = (pivot - base) / length;
        m.apply(base, Quat::from_rotation_arc(V::Y, axis), |m| {
            m.turn(
                GOLD,
                V::ZERO,
                12,
                &[
                    (0., -0.32 * r),
                    (1.4 * r, -0.32 * r),
                    (1.95 * r, 0.),
                    (1.95 * r, 0.33 * r),
                    (1.51 * r, 0.61 * r),
                    (r, length * 0.44),
                    (0.94 * r, length * 0.8),
                    (1.24 * r, length * 0.9),
                    (1.2 * r, length),
                    (0., length),
                ],
            );
            if length > r * 6. {
                m.disc(BRONZE, V::Y * r * 1.13, 1.67 * r, 0.59 * r, 12);
                m.ring(GOLD, V::Y * r * 1.65, 1.43 * r, 0.14 * r, 12);
            }
        });
        // Short boxes follow the pin even when the bracket is diagonal.
        let n = (length / 0.115).ceil();
        let delta = (pivot - base) / n;
        for i in 0..n as usize {
            let pad = if i == 0 { 3.9 * r } else { 2.55 * r };
            m.solid(base + (i as f32 + 0.5) * delta, delta.abs() + V::splat(pad));
        }
    }
    let support = m.finish();
    body.parts.extend(support.parts);
    body.boxes.extend(support.boxes);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf() -> Asset {
        let mut m = Model::default();
        m.block(INK, V::ZERO, v(0.4, 0.6, 0.2), 0.);
        m.finish()
    }
    #[test]
    fn find_face_edge_and_prefer_concentric_bearings() {
        let mut a = leaf();
        let hinge = Socket {
            pivot: [0.31, 0.4, 0.0],
            axle: None,
        };
        let gear = Socket {
            pivot: [0., 0., 0.4],
            axle: Some([0.1, 0., 1.]),
        };
        assert!(foot(&a, hinge).unwrap().distance(v(0.2, 0.3, 0.)) < 1e-4);
        assert!(foot(&a, gear).unwrap().distance(v(-0.03, 0., 0.1)) < 1e-4);
        let before = a.triangles();
        fit(&mut a, [hinge, gear]);
        assert!(a.triangles() > before);
        for socket in [hinge, gear] {
            let p = V::from(socket.pivot);
            assert!(
                a.boxes.iter().any(|&[x, y, z, u, vv, w]| (p - v(x, y, z))
                    .abs()
                    .cmple(0.5 * v(u, vv, w))
                    .all())
            );
        }
        assert!(
            a.parts
                .iter()
                .flat_map(|p| &p.vertices)
                .all(|v| V::from(v.normal).is_finite())
        );
    }

    #[test]
    fn avoid_crossing_empty_space_or_pin_on_pin() {
        let mut a = leaf();
        let before = a.triangles();
        fit(
            &mut a,
            [0.1, 2.1].map(|z| Socket {
                pivot: [0., 0., z],
                axle: None,
            }),
        );
        assert_eq!(before, a.triangles());
    }
}
