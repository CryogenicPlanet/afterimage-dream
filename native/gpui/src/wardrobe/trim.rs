//! Where a dress ends and the skin begins. The scans lay the cloth a millimetre
//! or two off the body and hung the two on different joints, so a raised arm
//! pushed the skin through in whole triangles that read as torn cloth.
use super::{
    BONES, Part, SkinVertex,
    cloth::{blend, open_edges},
    smooth,
};
use glam::{IVec3, Vec3, vec3};
use std::collections::{BTreeSet, HashMap};

/// Halve the long sides of every neckline and armhole, and set the new corners
/// on the curve through their neighbours. Only one triangle has such a side, so
/// nothing opens.
pub fn curve(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) {
    const LONG: f32 = 0.010;
    let mut first = 0;
    for part in parts {
        let passes = if is_dress(part) { 3 } else { 0 };
        for _ in 0..passes {
            let own = &i[first..first + part.indices];
            let edges = open_edges(v, own);
            let at = |k: u16| Vec3::from(v[k as usize].pos);
            let mut beside = HashMap::new();
            for e in &edges {
                beside.entry(e.ends[0]).or_insert([None; 2])[1] = Some(at(e.b));
                beside.entry(e.ends[1]).or_insert([None; 2])[0] = Some(at(e.a));
            }
            let mut middles = HashMap::new();
            for e in &edges {
                let (a, b) = (at(e.a), at(e.b));
                let length = a.distance(b);
                if length < LONG || v[e.a as usize].joints[0] == BONES as u8 {
                    continue;
                }
                let along = (b - a) / length;
                // A corner cut on purpose stays one.
                let heading = |d: Vec3| {
                    let d = d.normalize_or(along);
                    if d.dot(along) < 0.86 { along } else { d }
                };
                let start = beside[&e.ends[0]][0].map_or(along, |p| heading(b - p));
                let end = beside[&e.ends[1]][1].map_or(along, |p| heading(p - a));
                let middle = a.midpoint(b) + (start - end) * (length / 8.);
                middles.insert([e.a, e.b], (length, middle));
            }
            let mut fine = Vec::with_capacity(own.len() + 3 * middles.len());
            for tri in own.as_chunks::<3>().0 {
                let longest = (0..3)
                    .filter_map(|k| {
                        let (length, middle) = middles.get(&[tri[k], tri[(k + 1) % 3]])?;
                        Some((k, *length, *middle))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                let Some((k, _, middle)) = longest else {
                    fine.extend(tri);
                    continue;
                };
                let [a, b, c] = [0, 1, 2].map(|n| tri[(k + n) % 3]);
                let mid = v.len() as u16;
                v.push(super::cloth::between(
                    &[v[a as usize], v[b as usize]],
                    middle,
                ));
                fine.extend([a, mid, c, mid, b, c]);
            }
            let last = first + part.indices;
            part.indices = fine.len();
            i.splice(first..last, fine);
        }
        first += part.indices;
    }
}

fn is_dress(p: &Part) -> bool {
    matches!(p.kind.as_str(), "dress" | "bridal")
}

/// The nearest point of a triangle, as the shares of its corners.
fn nearest([a, b, c]: [Vec3; 3], p: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return Vec3::X;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return Vec3::Y;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let t = d1 / (d1 - d3);
        return vec3(1. - t, t, 0.);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return Vec3::Z;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let t = d2 / (d2 - d6);
        return vec3(1. - t, 0., t);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 {
        let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return vec3(0., 1. - t, t);
    }
    vec3(va, vb, vc) / (va + vb + vc)
}

/// How far around a point the cloth is looked for, in metres.
const REACH: f32 = 0.028;

/// The triangles and open sides of the cloth within reach of a cell.
#[derive(Default)]
struct Near {
    facets: Vec<[u16; 3]>,
    rims: Vec<[Vec3; 2]>,
}

/// Lay the skin that a dress or a shoe covers well under it, and hang it on the
/// joints of the cloth above. Past the edge both changes fade out.
pub fn tuck(v: &mut [SkinVertex], indices: &[u16], parts: &[Part]) {
    let mut first = 0;
    let mut spans = vec![];
    for p in parts {
        spans.push((p, first..first + p.indices));
        first += p.indices;
    }
    let skin: BTreeSet<u16> = spans
        .iter()
        .filter(|(p, _)| p.kind == "skin")
        .flat_map(|(_, own)| indices[own.clone()].iter().copied())
        .collect();
    for (p, own) in spans
        .iter()
        .filter(|(p, _)| is_dress(p) || p.kind == "shoe")
    {
        let own = &indices[own.clone()];
        let cell = |p: Vec3| (p / REACH).floor().as_ivec3();
        let at = |k: u16| Vec3::from(v[k as usize].pos);
        let mut near: HashMap<IVec3, Near> = HashMap::new();
        let span = |points: &[Vec3]| {
            let low = points.iter().copied().reduce(Vec3::min).unwrap();
            let high = points.iter().copied().reduce(Vec3::max).unwrap();
            let (low, high) = (cell(low - REACH), cell(high + REACH));
            (low.x..=high.x).flat_map(move |x| {
                (low.y..=high.y)
                    .flat_map(move |y| (low.z..=high.z).map(move |z| IVec3::new(x, y, z)))
            })
        };
        for tri in own.as_chunks::<3>().0 {
            for c in span(&tri.map(at)) {
                near.entry(c).or_default().facets.push(*tri);
            }
        }
        for e in open_edges(v, own) {
            let ends = [at(e.a), at(e.b)];
            for c in span(&ends) {
                near.entry(c).or_default().rims.push(ends);
            }
        }
        let skirt = is_dress(p);
        let mut laid = vec![];
        for &k in &skin {
            let bare = v[k as usize];
            let p = Vec3::from(bare.pos);
            let Some(Near { facets, rims }) = near.get(&cell(p)) else {
                continue;
            };
            let best = facets
                .iter()
                .map(|tri| {
                    let share = nearest(tri.map(at), p);
                    let q: Vec3 = (0..3).map(|n| at(tri[n]) * share[n]).sum();
                    (q.distance(p), tri, share, q)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((gap, tri, share, q)) = best.filter(|b| b.0 < REACH) else {
                continue;
            };
            let over = tri.map(|k| v[k as usize]);
            let out: Vec3 = (0..3).map(|n| Vec3::from(over[n].normal) * share[n]).sum();
            let out = out.normalize_or(bare.normal.into());
            // A lining faces the skin it lies on.
            let out = out * out.dot(bare.normal.into()).signum();
            let height = (p - q).dot(out);
            let beyond = ((p - q) - out * height).length();
            let inside = rims
                .iter()
                .map(|&[a, b]| {
                    let t = (q - a).dot(b - a) / a.distance_squared(b).max(1e-12);
                    q.distance(a.lerp(b, t.clamp(0., 1.)))
                })
                .fold(REACH, f32::min);
            // The legs move about freely inside a skirt.
            let snug = if skirt { smooth(0.92, 1.02, p.y) } else { 1. };
            let depth = 0.0026 + 0.0054 * smooth(0., 0.020, inside);
            let depth = depth * (1. - smooth(0., 0.018, beyond));
            let pos = (p - out * ((depth + height).clamp(0., 0.012) * snug)).into();
            let hold = snug * (1. - smooth(0.013, REACH, gap));
            let cloth = (0..3).flat_map(|n| {
                (over[n].joints.into_iter().zip(over[n].weights))
                    .map(move |(j, w)| (j, w * share[n] * hold))
            });
            let own = bare.joints.into_iter().zip(bare.weights);
            let (joints, weights) = blend(own.map(|(j, w)| (j, w * (1. - hold))).chain(cloth));
            let under = SkinVertex {
                pos,
                joints,
                weights,
                ..bare
            };
            laid.push((k, under));
        }
        for (k, under) in laid {
            v[k as usize] = under;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::Resources,
        wardrobe::{Motion, PALETTE, Performance, Wardrobe},
    };
    use glam::Mat4;

    /// The upper part of a garment's open edges, corner by corner.
    fn turns(v: &[SkinVertex], own: &[u16]) -> Vec<f32> {
        let edges = open_edges(v, own);
        let at = |k: u16| Vec3::from(v[k as usize].pos);
        let next: HashMap<_, _> = edges.iter().map(|e| (e.ends[0], e)).collect();
        edges
            .iter()
            .filter(|e| at(e.a).y > 1.05 && v[e.a as usize].joints[0] != BONES as u8)
            .filter_map(|e| {
                let n = next.get(&e.ends[1])?;
                Some((at(e.b) - at(e.a)).angle_between(at(n.b) - at(n.a)))
            })
            .collect()
    }

    fn posed(v: &SkinVertex, bones: &[Mat4; PALETTE]) -> Vec3 {
        (v.joints.iter().zip(v.weights))
            .map(|(&j, w)| bones[j as usize].transform_point3(v.pos.into()) * w)
            .sum()
    }

    fn turned(v: &SkinVertex, bones: &[Mat4; PALETTE]) -> Vec3 {
        (v.joints.iter().zip(v.weights))
            .map(|(&j, w)| bones[j as usize].transform_vector3(v.normal.into()) * w)
            .sum()
    }

    #[test]
    fn necklines_curve_and_no_skin_breaks_through_a_dress_that_moves() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        for id in [0, 4, 6, 8, 10, 12, 14] {
            let actor = &cast.actors()[id];
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            crate::wardrobe::satin::fit(&mut v, &mut i, &mut parts).unwrap();
            let count = v.len();
            curve(&mut v, &mut i, &mut parts);
            tuck(&mut v, &i, &parts);
            assert!(v.len() < count + 700, "{id}: {} more", v.len() - count);
            assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
            let part = |f: &dyn Fn(&Part) -> bool| {
                let mut first = 0;
                let mut own = vec![];
                for p in &parts {
                    if f(p) {
                        own.extend_from_slice(&i[first..first + p.indices]);
                    }
                    first += p.indices;
                }
                own
            };
            let (dress, skin) = (part(&is_dress), part(&|p| p.kind == "skin"));
            let mut bends = turns(&v, &dress);
            bends.sort_by(f32::total_cmp);
            let usual = bends[bends.len() * 9 / 10].to_degrees();
            assert!(
                usual < 13.,
                "{id}: the edge turns {usual} degrees at a time"
            );

            // Skin that lies a centimetre inside the edge in the bind pose
            // stays behind the cloth in every pose.
            let at = |k: u16| Vec3::from(v[k as usize].pos);
            let rims: Vec<_> = (open_edges(&v, &dress).iter())
                .map(|e| at(e.a).midpoint(at(e.b)))
                .collect();
            let upper: Vec<[u16; 3]> = (dress.as_chunks::<3>().0.iter())
                .filter(|t| t.iter().all(|&k| at(k).y > 1.05))
                .copied()
                .collect();
            let under: Vec<(u16, [u16; 3], Vec3)> = (skin.iter().copied())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter_map(|k| {
                    let p = at(k);
                    let (tri, share, q) = upper
                        .iter()
                        .map(|t| {
                            let share = nearest(t.map(at), p);
                            (*t, share, (0..3).map(|n| at(t[n]) * share[n]).sum::<Vec3>())
                        })
                        .min_by(|a, b| a.2.distance(p).total_cmp(&b.2.distance(p)))?;
                    let covered =
                        q.distance(p) < 0.012 && rims.iter().all(|r| r.distance(q) > 0.010);
                    covered.then_some((k, tri, share))
                })
                .collect();
            assert!(under.len() > 40, "{id}: only {} covered", under.len());
            for f in 0..24 {
                let time = f as f32 * 0.37;
                let motion = Motion {
                    gesture: if f % 2 == 0 {
                        crate::wardrobe::Gesture::Duet
                    } else {
                        Default::default()
                    },
                    gait: f32::from(u8::from(f % 4 == 1)),
                    travel: time,
                    ..Default::default()
                };
                let pose = cast.sample(
                    id,
                    &motion,
                    time,
                    Performance {
                        clock: time,
                        ..Default::default()
                    },
                );
                let out = under
                    .iter()
                    .map(|(k, tri, share)| {
                        // One triangle in the fold of an armpit may turn over,
                        // so go by the normals of the cloth around it. Those
                        // of a lining face the skin.
                        let out = |of: &dyn Fn(&SkinVertex) -> Vec3| -> Vec3 {
                            (0..3).map(|n| of(&v[tri[n] as usize]) * share[n]).sum()
                        };
                        let side = out(&|v| v.normal.into()).dot(v[*k as usize].normal.into());
                        let up = out(&|v| turned(v, &pose.bones)).normalize() * side.signum();
                        let q = out(&|v| posed(v, &pose.bones));
                        (posed(&v[*k as usize], &pose.bones) - q).dot(up)
                    })
                    .fold(f32::MIN, f32::max);
                assert!(out < -0.001, "{id}: skin comes to {out} m at frame {f}");
            }
        }
    }
}
