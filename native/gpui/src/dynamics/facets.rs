//! Two-sided contacts on indexed scenery. Adjacent triangles often cover
//! one small feature of a much larger model. Reject those groups in local
//! space before bending or intersecting their vertices.
use crate::navigation::Solid;
use dream_scenery::{Asset, Part};
use glam::{Vec2, Vec3};

const GROUP: usize = 32;

struct Group {
    bounds: Solid,
    part: usize,
    first: usize,
    opaque: bool,
    physical: bool,
}

pub(crate) struct Facets {
    pub bounds: Solid,
    groups: Vec<Group>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FacePoint {
    part: usize,
    triangle: usize,
    weights: Vec2,
    flip: bool,
}

fn face(part: &Part, indices: [u32; 3], bend: impl Fn(Vec3) -> Vec3) -> [Vec3; 3] {
    indices.map(|i| bend(Vec3::from(part.vertices[i as usize].position)))
}

impl FacePoint {
    pub fn sample(&self, asset: &Asset, bend: impl Fn(Vec3) -> Vec3) -> Option<(Vec3, Vec3)> {
        let part = asset.parts.get(self.part)?;
        let indices = *part.indices.as_chunks::<3>().0.get(self.triangle)?;
        let [a, b, c] = face(part, indices, bend);
        let point = a + (b - a) * self.weights.x + (c - a) * self.weights.y;
        let normal = (b - a).cross(c - a).try_normalize()?;
        Some((point, if self.flip { -normal } else { normal }))
    }
}

impl Facets {
    pub fn new(asset: &Asset) -> Self {
        Self::from_parts(asset, false)
    }

    /// A loose solid can itself be a lamp. Emission changes shading, not
    /// whether you can grab, strike or operate its shell.
    pub(super) fn solid(asset: &Asset) -> Self {
        Self::from_parts(asset, true)
    }

    fn from_parts(asset: &Asset, solid: bool) -> Self {
        let mut groups = Vec::new();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let bounds = |a: Vec3, b: Vec3| Solid::new((a + b) * 0.5, b - a + Vec3::splat(2e-5));
        for (i, part) in asset.parts.iter().enumerate() {
            let material = dream_scenery::material_id(&part.material);
            // Flow, foam and flame are effects. Keep the original opacity
            // rule for sight, while a clear physical pane still takes a hit.
            if matches!(material, 15 | 17 | 18) {
                continue;
            }
            for (j, batch) in part.indices.as_chunks::<3>().0.chunks(GROUP).enumerate() {
                let mut a = Vec3::splat(f32::INFINITY);
                let mut b = -a;
                for &index in batch.iter().flatten() {
                    let v = Vec3::from(part.vertices[index as usize].position);
                    a = a.min(v);
                    b = b.max(v);
                }
                lo = lo.min(a);
                hi = hi.max(b);
                groups.push(Group {
                    bounds: bounds(a, b),
                    part: i,
                    first: j * GROUP,
                    opaque: part.color[3] >= 0.999,
                    physical: solid || (material != 16 && part.material != "filament"),
                });
            }
        }
        if groups.is_empty() {
            lo = Vec3::ZERO;
            hi = Vec3::ZERO;
        }
        Self {
            bounds: bounds(lo, hi),
            groups,
        }
    }

    pub fn cast(
        &self,
        asset: &Asset,
        [p, d]: [Vec3; 2],
        mut limit: f32,
        pad: f32,
        sight: bool,
        bend: impl Fn(Vec3) -> Vec3 + Copy,
    ) -> Option<(f32, Vec3, FacePoint)> {
        let mut best = None;
        // flexVertex bends each side by at most (.8, 0, .6) times the amplitude.
        let expansion = Vec3::new(1.6 * pad, 0., 1.2 * pad);
        for g in &self.groups {
            if (sight && !g.opaque) || (!sight && !g.physical) {
                continue;
            }
            let mut bounds = g.bounds;
            bounds.size += expansion;
            if !bounds.crosses(p, p + d * limit) {
                continue;
            }
            let part = &asset.parts[g.part];
            let triangles = &part.indices.as_chunks::<3>().0[g.first..];
            for (index, &indices) in triangles.iter().take(GROUP).enumerate() {
                let tri @ [a, b, c] = face(part, indices, bend);
                let Some((distance, weights)) = triangle_hit(p, d, tri) else {
                    continue;
                };
                if distance > limit || (sight && distance == limit) {
                    continue;
                }
                let normal = (b - a).cross(c - a).normalize();
                let flip = normal.dot(d) > 0.;
                let point = FacePoint {
                    part: g.part,
                    triangle: g.first + index,
                    weights,
                    flip,
                };
                best = Some((distance, if flip { -normal } else { normal }, point));
                if sight {
                    return best;
                }
                limit = distance;
            }
        }
        best
    }
}

// Möller–Trumbore on both sides. Preserve the ray parameter in world
// units by leaving its direction unnormalised after the inverse transform.
fn triangle_hit(start: Vec3, delta: Vec3, [a, b, c]: [Vec3; 3]) -> Option<(f32, Vec2)> {
    let (u, v) = (b - a, c - a);
    let h = delta.cross(v);
    let det = u.dot(h);
    if det.abs() < 1e-9 {
        return None;
    }
    let offset = start - a;
    let x = offset.dot(h) / det;
    if !(0. ..=1.).contains(&x) {
        return None;
    }
    let q = offset.cross(u);
    let y = delta.dot(q) / det;
    let t = v.dot(q) / det;
    (y >= 0. && x + y <= 1. && t >= 0.).then_some((t, Vec2::new(x, y)))
}
