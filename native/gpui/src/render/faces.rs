//! How much of the room each part of a head can see, and from which side.
//! The lamps know nothing about noses, brows and chins, so their shadows come
//! from here. The result rides on the skin's own vertices, so it turns with
//! the head, the jaw and the lids, and with a guest who stands upside down.
use crate::wardrobe::{Part, SkinVertex, on_head};
use glam::{Vec2, Vec3, Vec4, vec2};
use rayon::prelude::*;

/// Depth views of one subject. Each one serves a ray and its opposite.
struct Studio {
    views: usize,
    /// Cells along each side of a view, and the metres they span.
    depth: usize,
    span: f32,
    middle: Vec3,
    /// How far a ray starts from the surface it leaves.
    lift: f32,
}

/// Visit the cells whose centres a triangle covers, with their weights.
fn cover(t: [Vec2; 3], depth: usize, mut visit: impl FnMut(usize, Vec3)) {
    let edge = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
    let area = edge(t[0], t[1], t[2]);
    if area.abs() < 1e-9 {
        return;
    }
    let low = t[0].min(t[1]).min(t[2]).floor().max(Vec2::ZERO);
    let high = t[0].max(t[1]).max(t[2]).ceil();
    let high = high.min(Vec2::splat(depth as f32));
    for y in low.y as usize..high.y as usize {
        for x in low.x as usize..high.x as usize {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let w = Vec3::new(
                edge(t[1], t[2], p),
                edge(t[2], t[0], p),
                edge(t[0], t[1], p),
            ) / area;
            if w.min_element() >= -0.001 {
                visit(y * depth + x, w);
            }
        }
    }
}

impl Studio {
    /// The sum of the open rays from each point, and of every ray over it.
    /// Points without a normal are skipped.
    fn sky(&self, solid: &[[Vec3; 3]], points: &[(Vec3, Vec3)]) -> Vec<Vec4> {
        let views = (0..self.views).into_par_iter().map(|k| {
            let y = 1. - (k as f32 + 0.5) / self.views as f32;
            let (s, c) = (k as f32 * 2.399_963).sin_cos();
            let ray = Vec3::new(c, 0., s) * (1. - y * y).sqrt() + Vec3::Y * y;
            let (right, up) = ray.any_orthonormal_pair();
            let flat = |p: Vec3| {
                let p = p - self.middle;
                (vec2(p.dot(right), p.dot(up)) / self.span + 0.5) * self.depth as f32
            };
            // The nearest surface along the ray, and along its opposite.
            let mut ends = vec![Vec2::NEG_INFINITY; self.depth * self.depth];
            for &t in solid {
                let d = Vec3::from(t.map(|p| p.dot(ray)));
                cover(t.map(flat), self.depth, |cell, w| {
                    let d = w.dot(d);
                    ends[cell] = ends[cell].max(vec2(d, -d));
                });
            }
            let seen = points.iter().map(|&(p, n)| {
                if n == Vec3::ZERO {
                    return Vec4::ZERO;
                }
                let (ray, side) = if n.dot(ray) > 0. { (ray, 0) } else { (-ray, 1) };
                let p = p + (n + ray) * self.lift;
                let q = flat(p).clamp(Vec2::ZERO, Vec2::splat(self.depth as f32 - 1.));
                let clear = ends[q.y as usize * self.depth + q.x as usize][side] <= p.dot(ray);
                let facing = n.dot(ray);
                (ray * facing * f32::from(clear)).extend(facing)
            });
            seen.collect::<Vec<_>>()
        });
        views.reduce(
            || vec![Vec4::ZERO; points.len()],
            |mut a, b| {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                a
            },
        )
    }
}

/// Projecting the vectors weights each ray twice by its cosine, so a clear
/// horizon comes to two thirds.
fn share(sum: Vec4, n: Vec3) -> f32 {
    (sum.truncate().dot(n) / sum.w.max(1e-4) * 1.5).clamp(0., 1.)
}

/// Triangles of the chosen parts, and the vertices of those to shade.
fn split(
    vertices: &[SkinVertex],
    indices: &[u16],
    parts: &[Part],
    solid: &[&str],
    shaded: &[&str],
) -> (Vec<[Vec3; 3]>, Vec<u16>) {
    let (mut walls, mut own) = (vec![], vec![]);
    let mut rest = indices;
    for p in parts {
        let (part, next) = rest.split_at(p.indices);
        rest = next;
        if solid.contains(&p.kind.as_str()) {
            let triangles = part.as_chunks::<3>().0.iter();
            walls.extend(triangles.map(|t| t.map(|i| Vec3::from(vertices[i as usize].pos))));
        }
        if shaded.contains(&p.kind.as_str()) {
            own.extend_from_slice(part);
        }
    }
    own.sort_unstable();
    own.dedup();
    (walls, own)
}

/// Give skin its mean open direction in the bind pose and the closed share of
/// its sky. Both fade to the plain normal with the head's hold on the neck.
pub fn shade(vertices: &mut [SkinVertex], indices: &[u16], parts: &[Part], height: f32) {
    let (mut solid, skin) = split(vertices, indices, parts, &["skin", "eye"], &["skin"]);
    solid.retain(|t| t.iter().any(|p| p.y > 0.80 * height));
    // A view holds a head, neck and collar.
    let studio = Studio {
        views: 48,
        depth: 256,
        span: 0.56,
        middle: Vec3::new(0., 0.90 * height, 0.05),
        lift: 0.002,
    };
    let points = skin.iter().map(|&i| {
        let v = &vertices[i as usize];
        let n = if on_head(v) == 0. {
            Vec3::ZERO
        } else {
            v.normal.into()
        };
        (v.pos.into(), n)
    });
    let sum = studio.sky(&solid, &points.collect::<Vec<_>>());
    for (i, sum) in skin.into_iter().zip(sum) {
        let v = &mut vertices[i as usize];
        let n = Vec3::from(v.normal).normalize_or_zero();
        let part = (2. * on_head(v)).min(1.);
        let open = n.lerp(sum.truncate().normalize_or(n), part);
        let open = open.normalize_or(n).extend((1. - share(sum, n)) * part);
        v.open = (open * 127.).to_array().map(|c| c.round() as i8);
    }
}

/// Darken clothing under a lapel, a hem or an arm. The closed share of the
/// sky goes in the last component.
pub fn layers(vertices: &mut [SkinVertex], indices: &[u16], parts: &[Part], height: f32) {
    let worn = ["suit", "dress", "bridal"];
    let solid = ["suit", "dress", "bridal", "skin", "shoe"];
    let (solid, cloth) = split(vertices, indices, parts, &solid, &worn);
    let studio = Studio {
        views: 32,
        depth: 448,
        span: 2.,
        middle: Vec3::new(0., 0.5 * height, 0.),
        lift: 0.0035,
    };
    let points = cloth.iter().map(|&i| {
        let v = &vertices[i as usize];
        (v.pos.into(), Vec3::from(v.normal).normalize_or_zero())
    });
    let sum = studio.sky(&solid, &points.collect::<Vec<_>>());
    for (i, sum) in cloth.into_iter().zip(sum) {
        let v = &mut vertices[i as usize];
        let n = Vec3::from(v.normal).normalize_or_zero();
        v.open[3] = ((1. - share(sum, n)) * 127.) as i8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    #[test]
    fn noses_and_chins_shade_every_face_without_a_seam() {
        let res = Resources::locate().unwrap();
        let wardrobe = Wardrobe::load(&res.wardrobe).unwrap();
        for a in wardrobe.actors() {
            let (mut v, i) = a.mesh(&res.wardrobe).unwrap();
            shade(&mut v, &i, &a.parts, a.height);
            assert_eq!(a.parts[0].kind, "skin");
            let skin = &i[..a.parts[0].indices];
            // Every head shares one UV layout.
            let at = |uv: Vec2| {
                let gap = |i: &&u16| Vec2::from(v[**i as usize].uv).distance_squared(uv);
                let i = skin.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
                v[*i.unwrap() as usize]
            };
            let forehead = at(vec2(0.79, 0.518)).open;
            let lip_line = at(vec2(0.910, 0.518)).open;
            let philtrum = at(vec2(0.889, 0.518)).open;
            assert!(forehead[3] < 10, "{}: {forehead:?}", a.file);
            assert!(lip_line[3] > 42, "{}: {lip_line:?}", a.file);
            // Under the nose, the open side is down.
            assert!(philtrum[1] < forehead[1], "{}: {philtrum:?}", a.file);
            // Bare shoulders keep their plain normal, and meet the neck softly.
            for t in skin.as_chunks::<3>().0 {
                let t = t.map(|i| v[i as usize]);
                if !t.iter().any(|v| on_head(v) == 0.) {
                    continue;
                }
                for v in t {
                    let part = on_head(&v);
                    assert!(v.open[3] <= (254. * part) as i8 + 1, "{}: {v:?}", a.file);
                    assert!(part < 0.25, "{}: {v:?}", a.file);
                    if part == 0. {
                        let open = Vec3::from_slice(&v.open.map(f32::from)[..3]) / 127.;
                        assert!(open.distance(v.normal.into()) < 0.01, "{}", a.file);
                    }
                }
            }
        }
    }
}
