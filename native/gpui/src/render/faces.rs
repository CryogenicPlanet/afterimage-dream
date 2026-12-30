//! How much of the room each part of a head can see, and from which side.
//! The lamps know nothing about noses, brows and chins, so their shadows come
//! from here. The result rides on the skin's own vertices, so it turns with
//! the head, the jaw and the lids, and with a guest who stands upside down.
use crate::wardrobe::{Part, SkinVertex, on_head};
use glam::{Vec2, Vec3, Vec4, vec2};
use rayon::prelude::*;

/// Depth views of the head. Each one serves a ray and its opposite.
const VIEWS: usize = 48;
const DEPTH: usize = 256;
/// Metres across each view. It holds a head, neck and collar.
const SPAN: f32 = 0.56;

/// Visit the cells whose centres a triangle covers, with their weights.
fn cover(t: [Vec2; 3], mut visit: impl FnMut(usize, Vec3)) {
    let edge = |a: Vec2, b: Vec2, p: Vec2| (b - a).perp_dot(p - a);
    let area = edge(t[0], t[1], t[2]);
    if area.abs() < 1e-9 {
        return;
    }
    let low = t[0].min(t[1]).min(t[2]).floor().max(Vec2::ZERO);
    let high = t[0].max(t[1]).max(t[2]).ceil();
    let high = high.min(Vec2::splat(DEPTH as f32));
    for y in low.y as usize..high.y as usize {
        for x in low.x as usize..high.x as usize {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
            let w = Vec3::new(
                edge(t[1], t[2], p),
                edge(t[2], t[0], p),
                edge(t[0], t[1], p),
            ) / area;
            if w.min_element() >= -0.001 {
                visit(y * DEPTH + x, w);
            }
        }
    }
}

/// Give skin its mean open direction in the bind pose and the closed share of
/// its sky. Both fade to the plain normal with the head's hold on the neck.
pub fn shade(vertices: &mut [SkinVertex], indices: &[u16], parts: &[Part], height: f32) {
    let at = |i: u16| Vec3::from(vertices[i as usize].pos);
    let mut solid: Vec<[u16; 3]> = vec![];
    let mut skin: Vec<u16> = vec![];
    let mut rest = indices;
    for p in parts {
        let (own, next) = rest.split_at(p.indices);
        rest = next;
        if matches!(p.kind.as_str(), "skin" | "eye") {
            let near = |t: &&[u16; 3]| t.iter().any(|&i| at(i).y > 0.80 * height);
            solid.extend(own.as_chunks::<3>().0.iter().filter(near));
        }
        if p.kind == "skin" {
            skin.extend_from_slice(own);
        }
    }
    skin.sort_unstable();
    skin.dedup();
    let middle = Vec3::new(0., 0.90 * height, 0.05);
    let sum = (0..VIEWS)
        .into_par_iter()
        .map(|k| {
            let y = 1. - (k as f32 + 0.5) / VIEWS as f32;
            let (s, c) = (k as f32 * 2.399_963).sin_cos();
            let ray = Vec3::new(c, 0., s) * (1. - y * y).sqrt() + Vec3::Y * y;
            let (right, up) = ray.any_orthonormal_pair();
            let flat = |p: Vec3| {
                let p = p - middle;
                (vec2(p.dot(right), p.dot(up)) / SPAN + 0.5) * DEPTH as f32
            };
            // The nearest surface along the ray, and along its opposite.
            let mut ends = vec![Vec2::NEG_INFINITY; DEPTH * DEPTH];
            for t in &solid {
                let p = t.map(at);
                let d = Vec3::from(p.map(|p| p.dot(ray)));
                cover(p.map(flat), |cell, w| {
                    let d = w.dot(d);
                    ends[cell] = ends[cell].max(vec2(d, -d));
                });
            }
            let seen = skin.iter().map(|&i| {
                let v = &vertices[i as usize];
                if on_head(v) == 0. {
                    return Vec4::ZERO;
                }
                let n = Vec3::from(v.normal);
                let (ray, side) = if n.dot(ray) > 0. { (ray, 0) } else { (-ray, 1) };
                let p = at(i) + n * 0.002 + ray * 0.002;
                let q = flat(p).clamp(Vec2::ZERO, Vec2::splat(DEPTH as f32 - 1.));
                let clear = ends[q.y as usize * DEPTH + q.x as usize][side] <= p.dot(ray);
                let facing = n.dot(ray);
                (ray * facing * f32::from(clear)).extend(facing)
            });
            seen.collect::<Vec<_>>()
        })
        .reduce(
            || vec![Vec4::ZERO; skin.len()],
            |mut a, b| {
                a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                a
            },
        );
    for (i, sum) in skin.into_iter().zip(sum) {
        let v = &mut vertices[i as usize];
        let n = Vec3::from(v.normal).normalize_or_zero();
        let part = (2. * on_head(v)).min(1.);
        // Projecting the vectors weights each ray twice by its cosine, so a
        // clear horizon comes to two thirds.
        let share = (sum.truncate().dot(n) / sum.w.max(1e-4) * 1.5).clamp(0., 1.);
        let open = n.lerp(sum.truncate().normalize_or(n), part);
        let open = open.normalize_or(n).extend((1. - share) * part);
        v.open = (open * 127.).to_array().map(|c| c.round() as i8);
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
