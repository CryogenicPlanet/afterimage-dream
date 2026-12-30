//! Extrude a partition after subtracting the union of circular apertures.
//! X is centred, Y starts at the floor, Z is thickness. Divide at extrema
//! and curve crossings, then sweep the sorted solid spans. The same spans
//! feed camera collision, Jolt and navigation. No decal can cap a hole.
use crate::{Asset, Part, Vertex};
use glam::{Vec2, Vec3, vec2};

#[derive(Clone, Copy, Debug)]
pub struct Disc {
    pub center: Vec2,
    pub radius: f32,
}

#[derive(Clone, Copy)]
enum Edge {
    Side(f32),
    Arc(Disc, f32),
}
impl Edge {
    fn x(self, y: f32) -> f32 {
        match self {
            Self::Side(x) => x,
            Self::Arc(c, sign) => {
                c.center.x
                    + sign
                        * (c.radius * c.radius - (y - c.center.y).powi(2))
                            .max(0.)
                            .sqrt()
            }
        }
    }
    fn normal(self, at: Vec2, left: bool) -> Vec3 {
        match self {
            Self::Side(_) => {
                if left {
                    -Vec3::X
                } else {
                    Vec3::X
                }
            }
            Self::Arc(c, _) => (c.center - at).normalize_or_zero().extend(0.),
        }
    }
}
fn levels(w: f32, h: f32, cuts: &[Disc]) -> Vec<f32> {
    let mut ys = vec![0., h];
    for (i, c) in cuts.iter().enumerate() {
        // Uniform angles keep the crown round near a vertical tangent.
        let steps = ((c.radius * 18.).ceil() as usize).clamp(16, 48);
        for k in 0..=steps {
            ys.push(c.center.y + c.radius * (std::f32::consts::PI * k as f32 / steps as f32).cos());
        }
        for x in [-w, w] {
            let dy = c.radius * c.radius - (c.center.x - x).powi(2);
            if dy >= 0. {
                ys.extend([c.center.y - dy.sqrt(), c.center.y + dy.sqrt()]);
            }
        }
        for d in &cuts[..i] {
            let dir = d.center - c.center;
            let span = dir.length();
            if span > (c.radius + d.radius) || span <= (c.radius - d.radius).abs() {
                continue;
            }
            let along = (c.radius * c.radius - d.radius * d.radius + span * span) / (2. * span);
            let across = (c.radius * c.radius - along * along).max(0.).sqrt();
            let mid = c.center.y + dir.y * along / span;
            let offset = across * dir.x / span;
            ys.extend([mid - offset, mid + offset]);
        }
    }
    ys.retain(|&a| a >= 0. && a <= h);
    ys.sort_unstable_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.00001);
    ys
}
fn spans(w: f32, y: f32, cuts: &[Disc], mut solid: impl FnMut(Edge, Edge)) {
    let mut holes = cuts
        .iter()
        .filter(|c| (c.center.y - y).abs() < c.radius)
        .map(|&d| (Edge::Arc(d, -1.), Edge::Arc(d, 1.)))
        .collect::<Vec<_>>();
    holes.sort_unstable_by(|a, b| a.0.x(y).total_cmp(&b.0.x(y)));
    let mut next = Edge::Side(-w);
    for (a, b) in holes {
        if a.x(y) >= w {
            break;
        }
        if b.x(y) <= next.x(y) {
            continue;
        }
        if a.x(y) > next.x(y) {
            solid(next, a);
        }
        next = b;
        if next.x(y) >= w {
            return;
        }
    }
    if next.x(y) < w {
        solid(next, Edge::Side(w));
    }
}
fn quad(p: &mut Part, points: [Vec3; 4], normals: [Vec3; 4], back: bool) {
    let start = p.vertices.len() as u32;
    for (v, n) in points.into_iter().zip(normals) {
        p.vertices.push(Vertex {
            position: v.into(),
            normal: n.into(),
            uv: [v.x, v.y],
        });
    }
    for [a, b, c] in [[0, 1, 2], [2, 3, 0]] {
        if (points[b] - points[a])
            .cross(points[c] - points[a])
            .length_squared()
            > 1e-16
        {
            let order = if back { [a, c, b] } else { [a, b, c] };
            p.indices.extend(order.map(|i| start + i as u32));
        }
    }
}

pub fn partition(width: f32, height: f32, depth: f32, cuts: &[Disc]) -> Option<Asset> {
    if ![width, height, depth]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
        || cuts.len() > 24
        || cuts
            .iter()
            .any(|c| !c.center.is_finite() || !c.radius.is_finite() || c.radius <= 0.)
    {
        return None;
    }
    let w = width * 0.5;
    let z = depth * 0.5;
    let mut part = Part {
        material: "walnut".into(),
        color: [1.; 4],
        roughness: 0.47,
        metal: 0.,
        emission: 0.,
        vertices: vec![],
        indices: vec![],
    };
    let mut out = Asset::default();
    let heights = levels(w, height, cuts);
    for pair in heights.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        spans(w, (lo + hi) * 0.5, cuts, |a, b| {
            let point = |edge: Edge, y| vec2(edge.x(y).clamp(-w, w), y);
            let (p, q, r, s) = (point(a, lo), point(b, lo), point(b, hi), point(a, hi));
            for face in [-1., 1.] {
                quad(
                    &mut part,
                    [p, q, r, s].map(|v| v.extend(z * face)),
                    [Vec3::Z * face; 4],
                    face < 0.,
                );
            }
            for (edge, first, last, left) in [(a, p, s, true), (b, q, r, false)] {
                let u = edge.normal(first, left);
                let v = edge.normal(last, left);
                quad(
                    &mut part,
                    [
                        first.extend(-z),
                        first.extend(z),
                        last.extend(z),
                        last.extend(-z),
                    ],
                    [u, u, v, v],
                    !left,
                );
            }
            for (x, y, normal) in [(p, q, -Vec3::Y), (s, r, Vec3::Y)] {
                if x.y == 0. || x.y == height {
                    quad(
                        &mut part,
                        [x.extend(-z), y.extend(-z), y.extend(z), x.extend(z)],
                        [normal; 4],
                        normal.y > 0.,
                    );
                }
            }
        });
    }
    if !part.indices.is_empty() {
        out.parts.push(part);
    }
    // Approximate the solid cross section at the middle of each 4 cm band.
    // Keep the collider budget independent of artist tessellation.
    let rows = (height / 0.04).ceil().clamp(1., 96.) as i32;
    let band = height / rows as f32;
    let mut last: Vec<usize> = vec![];
    for i in 0..rows {
        let y = band * (i as f32 + 0.5);
        let mut this = vec![];
        spans(w, y, cuts, |a, b| {
            let left = a.x(y);
            let right = b.x(y);
            let center = (left + right) * 0.5;
            let span = right - left;
            if span < 0.0001 {
                return;
            }
            if let Some(&id) = last.iter().find(|&&id| {
                let p = out.boxes[id];
                (p[0] - center).abs() < 0.00001 && (p[3] - span).abs() < 0.00001
            }) {
                out.boxes[id][1] += band * 0.5;
                out.boxes[id][4] += band;
                this.push(id);
            } else {
                this.push(out.boxes.len());
                out.boxes.push([center, y, 0., span, band, depth]);
            }
        });
        last = this;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_edges_do_not_cap_one_another() {
        let circles = [
            Disc {
                center: vec2(0., 1.),
                radius: 1.15,
            },
            Disc {
                center: vec2(1., 0.8),
                radius: 0.72,
            },
            Disc {
                center: vec2(-2.94, 3.),
                radius: 0.46,
            },
        ];
        let a = partition(6., 3., 0.4, &circles).unwrap();
        let part = &a.parts[0];
        for tri in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| Vec3::from(part.vertices[i as usize].position));
            let n = Vec3::from(part.vertices[tri[0] as usize].normal);
            assert!((b - a).cross(c - a).dot(n) > 0.);
            let p = (a + b + c).truncate() / 3.;
            assert!(
                circles
                    .iter()
                    .all(|h| h.center.distance(p) > h.radius - 0.006)
            );
        }
        for y in 0..75 {
            for x in -75..75 {
                let p = vec2(x as f32 * 0.04, y as f32 * 0.04 + 0.02);
                // Float centre + half-width need not recover x = -3 exactly.
                // When a sample is exactly tangent, the surface is solid.
                let eps = 2e-6;
                let inside = circles
                    .iter()
                    .any(|c| c.center.distance(p) < c.radius - eps);
                assert_ne!(
                    inside,
                    a.boxes
                        .iter()
                        .any(|b| (b[0] - p.x).abs() <= b[3] * 0.5 + eps
                            && (b[1] - p.y).abs() <= b[4] * 0.5 + eps),
                    "{p:?}"
                );
            }
        }
        assert!(
            partition(
                6.,
                3.,
                0.4,
                &[Disc {
                    center: vec2(0., 1.),
                    radius: 5.
                }]
            )
            .unwrap()
            .parts
            .is_empty()
        );
    }
}
