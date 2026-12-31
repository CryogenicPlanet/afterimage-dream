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
pub(crate) fn nearest([a, b, c]: [Vec3; 3], p: Vec3) -> Vec3 {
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
/// The joints of both legs, from the hips to the soles.
const LEGS: std::ops::RangeInclusive<u8> = 27..=32;

/// The triangles and open sides of the cloth within reach of a cell.
#[derive(Default)]
struct Near {
    facets: Vec<[u16; 3]>,
    rims: Vec<[Vec3; 2]>,
}

/// How far a point of the cloth lies from its open sides, up to `REACH`.
fn inside(rims: &[[Vec3; 2]], q: Vec3) -> f32 {
    rims.iter()
        .map(|&[a, b]| {
            let t = (q - a).dot(b - a) / a.distance_squared(b).max(1e-12);
            q.distance(a.lerp(b, t.clamp(0., 1.)))
        })
        .fold(REACH, f32::min)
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
            // The legs move about freely inside a skirt.
            let snug = if skirt { smooth(0.92, 1.02, p.y) } else { 1. };
            let depth = 0.0026 + 0.0054 * smooth(0., 0.020, inside(rims, q));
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
        if p.kind == "dress" {
            stow(v, &skin, own);
        }
    }
}

/// Inside a skirt the legs stop a hand above the hem. Hang that end on the
/// cloth around it, or the thigh of a leg set forward comes through the front.
fn stow(v: &mut [SkinVertex], skin: &BTreeSet<u16>, dress: &[u16]) {
    let at = |k: u16| Vec3::from(v[k as usize].pos);
    let low = |k: &u16| at(*k).y < 0.9;
    let hem: Vec<Vec3> = (open_edges(v, dress).iter())
        .map(|e| at(e.a))
        .filter(|p| p.y < 0.7)
        .collect();
    let skirt: BTreeSet<u16> = dress.iter().copied().filter(low).collect();
    let mut hung = vec![];
    for &k in skin.iter().filter(|k| low(k)) {
        let bare = v[k as usize];
        let own = || bare.joints.into_iter().zip(bare.weights);
        let leg: f32 = own().filter(|(j, _)| LEGS.contains(j)).map(|x| x.1).sum();
        let p = at(k);
        let below = hem.iter().min_by(|a, b| {
            let far = |q: &Vec3| (q - p).with_y(0.).length_squared();
            far(a).total_cmp(&far(b))
        });
        let hold = below.map_or(0., |q| smooth(0., 0.03, p.y - q.y));
        if leg < 0.5 || hold == 0. {
            continue;
        }
        let near = |k: &&u16| at(**k).distance_squared(p);
        let Some(&over) = skirt.iter().min_by(|a, b| near(a).total_cmp(&near(b))) else {
            continue;
        };
        let over = v[over as usize];
        let cloth = over.joints.into_iter().zip(over.weights);
        let (joints, weights) = blend(
            (own().map(|(j, w)| (j, w * (1. - hold)))).chain(cloth.map(|(j, w)| (j, w * hold))),
        );
        let under = SkinVertex {
            joints,
            weights,
            ..bare
        };
        hung.push((k, under));
    }
    for (k, under) in hung {
        v[k as usize] = under;
    }
}

/// The suits photographed without a shirt under the sleeve, and a spot of white
/// linen on their collar.
const BARE_SLEEVES: (&str, [f32; 2]) = ("1317", [0.8669, 0.1449]);
/// Linen that shows beyond a sleeve, in metres.
const LINEN: f32 = 0.010;

/// Finish the ends of the sleeves. A centimetre of shirt shows beyond the
/// jacket, and behind each edge a lining closes in on the wrist, so that nobody
/// looks up a hollow tube.
pub fn cuffs(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part], joints: &[Vec3]) {
    let mut first = 0;
    let mut skin = BTreeSet::new();
    for p in parts.iter() {
        if p.kind == "skin" {
            skin.extend(i[first..first + p.indices].iter().copied());
        }
        first += p.indices;
    }
    first = 0;
    for part in parts {
        let last = first + part.indices;
        if part.kind != "suit" {
            first = last;
            continue;
        }
        let bare = part.albedo.starts_with(BARE_SLEEVES.0);
        let cloth: BTreeSet<u16> = i[first..last].iter().copied().collect();
        let mut more = vec![];
        for wrist in [8, 18] {
            let hand = joints[wrist];
            let along = (hand - joints[wrist - 1]).normalize();
            let reach = move |p: Vec3| (p - hand).dot(along);
            let out = move |p: Vec3| (p - hand).reject_from_normalized(along);
            if bare {
                // These sleeves come down over the heel of the hand.
                for &k in &cloth {
                    let p = Vec3::from(v[k as usize].pos);
                    let s = reach(p);
                    if out(p).length() < 0.10 && s < 0.06 {
                        v[k as usize].pos = (p - along * (0.022 * smooth(-0.15, 0.01, s))).into();
                    }
                }
            }
            let mut mouths = mouths(v, &i[first..last], |p| {
                (-0.035..0.06).contains(&reach(p)) && out(p).length() < 0.075
            });
            let Some((_, jacket, sleeve)) = mouths.last().cloned() else {
                continue;
            };
            if bare {
                mouths.insert(
                    0,
                    shirt(v, &mut more, &skin, &sleeve, (hand, along, reach(jacket))),
                );
            }
            let shirted = mouths.len() > 1;
            for (n, (_, middle, ring)) in mouths.into_iter().enumerate() {
                let show = if n == 0 && shirted && !bare {
                    (reach(jacket) + LINEN - reach(middle)).clamp(0., 0.014)
                } else {
                    0.
                };
                let mut above = ring;
                // On over the edge, round it, and back in under the skin.
                for (narrow, forward, facing) in [
                    (1., show, 0.2),
                    (0.95, show + 0.0004, 2.),
                    (0., show - 0.006, 4.),
                ] {
                    if forward == 0. {
                        continue;
                    }
                    let start = v.len() as u16;
                    for &k in &above {
                        let own = v[k as usize];
                        let p = Vec3::from(own.pos) - middle;
                        let level = p.dot(along);
                        let out = p.reject_from_normalized(along);
                        let first = narrow == 1. || show == 0.;
                        let to = if narrow == 0. {
                            out.normalize() * 0.012 + along * (forward + 0.3 * level)
                        } else if first {
                            p + along * forward
                        } else {
                            out * narrow + along * (level + 0.0004)
                        };
                        v.push(SkinVertex {
                            pos: (middle + to).into(),
                            normal: (out.normalize() + along * facing).normalize().into(),
                            ..own
                        });
                    }
                    let n = above.len();
                    for j in 0..n {
                        let [a, b] = [above[j], above[(j + 1) % n]];
                        let [c, d] = [start + j as u16, start + ((j + 1) % n) as u16];
                        more.extend([b, a, c, b, c, d]);
                    }
                    above = (start..start + n as u16).collect();
                }
            }
        }
        part.indices += more.len();
        i.splice(last..last, more);
        first += part.indices;
    }
}

/// The openings of a garment in one place, the narrowest first: how wide each
/// is, its middle and its corners in order. Buttons are too small to count.
fn mouths(
    v: &[SkinVertex],
    own: &[u16],
    near: impl Fn(Vec3) -> bool,
) -> Vec<(f32, Vec3, Vec<u16>)> {
    let at = |k: u16| Vec3::from(v[k as usize].pos);
    let next: HashMap<usize, (u16, usize)> = (open_edges(v, own).iter())
        .filter(|e| near(at(e.a)) && near(at(e.b)))
        .map(|e| (e.ends[0], (e.a, e.ends[1])))
        .collect();
    let mut left: BTreeSet<usize> = next.keys().copied().collect();
    let mut found = vec![];
    while let Some(start) = left.pop_first() {
        let (mut ring, mut here) = (vec![], start);
        while let Some(&(k, then)) = next.get(&here) {
            ring.push(k);
            here = then;
            if !left.remove(&then) {
                break;
            }
        }
        let n = ring.len() as f32;
        let middle = ring.iter().map(|&k| at(k)).sum::<Vec3>() / n;
        let wide = ring.iter().map(|&k| at(k).distance(middle)).sum::<f32>() / n;
        if here == start && wide > 0.018 {
            found.push((wide, middle, ring));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// A shirt cuff around the wrist, out to a centimetre beyond the jacket.
/// Returns its open end.
fn shirt(
    v: &mut Vec<SkinVertex>,
    more: &mut Vec<u16>,
    skin: &BTreeSet<u16>,
    sleeve: &[u16],
    (hand, along, jacket): (Vec3, Vec3, f32),
) -> (f32, Vec3, Vec<u16>) {
    const ROUND: u16 = 28;
    let e1 = along.any_orthonormal_vector();
    let e2 = along.cross(e1);
    let end = jacket + LINEN;
    // The jacket is cut at a slant, and the shirt follows it.
    let slant = (sleeve.iter().map(|&k| Vec3::from(v[k as usize].pos) - hand))
        .map(|p| {
            let level = p.dot(along) - jacket;
            p.reject_from_normalized(along).normalize() * level
        })
        .sum::<Vec3>()
        * (2. / sleeve.len() as f32);
    // How far the skin comes out on every side where the cuff ends.
    let wrist: Vec<Vec3> = (skin.iter().map(|&k| Vec3::from(v[k as usize].pos) - hand))
        .filter(|p| p.length() < 0.07)
        .map(|p| (p.dot(along), p.reject_from_normalized(along)))
        .map(|(level, out)| (level - slant.dot(out.normalize()), out))
        .filter(|(level, _)| (jacket - 0.01..end + 0.004).contains(level))
        .map(|(_, out)| out)
        .collect();
    let bound = |d: Vec3| wrist.iter().map(|p| p.dot(d)).fold(0.020, f32::max);
    let start = v.len() as u16;
    for s in [jacket - 0.045, end] {
        for k in 0..ROUND {
            let (y, x) = (f32::from(k) * std::f32::consts::TAU / f32::from(ROUND)).sin_cos();
            let d = e1 * x + e2 * y;
            // An ellipse through the bounds on four sides.
            let [a, b] = [bound(e1 * x.signum()), bound(e2 * y.signum())];
            let mut p = e1 * (x * a) + e2 * (y * b) + d * 0.004;
            if s == end {
                // The root of the thumb stands out between those sides.
                let way = p.normalize();
                let thumb = (wrist.iter())
                    .map(|q| (q.dot(way), q.length()))
                    .filter(|(out, whole)| *out > 0.96 * whole)
                    .fold(0., |most, (out, _)| f32::max(most, out));
                p = way * p.length().max(thumb + 0.0015);
            }
            let p = hand + p + along * (s + slant.dot(d));
            let own = sleeve
                .iter()
                .map(|&k| v[k as usize])
                .min_by(|a, b| {
                    let far = |v: &SkinVertex| p.distance_squared(v.pos.into());
                    far(a).total_cmp(&far(b))
                })
                .unwrap();
            v.push(SkinVertex {
                pos: p.into(),
                normal: d.into(),
                uv: BARE_SLEEVES.1,
                ..own
            });
        }
    }
    for k in 0..ROUND {
        let [a, b] = [start + k, start + (k + 1) % ROUND];
        more.extend([a, b, a + ROUND, b, b + ROUND, a + ROUND]);
    }
    // The way round that the triangles of the shirt leave open.
    let ring: Vec<u16> = (start + ROUND..start + 2 * ROUND).rev().collect();
    (0., hand + along * end, ring)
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

    fn own(i: &[u16], parts: &[Part], kind: impl Fn(&Part) -> bool) -> Vec<u16> {
        let mut first = 0;
        let mut own = vec![];
        for p in parts {
            if kind(p) {
                own.extend_from_slice(&i[first..first + p.indices]);
            }
            first += p.indices;
        }
        own
    }

    /// A point of a mesh, held by the corners of its triangle.
    type Spot = ([u16; 3], Vec3);

    fn on((tri, share): Spot, of: impl Fn(u16) -> Vec3) -> Vec3 {
        (0..3).map(|n| of(tri[n]) * share[n]).sum()
    }

    /// The spot closest to a point.
    fn closest(mesh: &[[u16; 3]], p: Vec3, at: impl Fn(u16) -> Vec3) -> Spot {
        mesh.iter()
            .map(|t| (*t, nearest(t.map(&at), p)))
            .min_by(|a, b| {
                let far = |s: Spot| on(s, &at).distance(p);
                far(*a).total_cmp(&far(*b))
            })
            .unwrap()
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
            crate::wardrobe::cloth::drape(&mut v, &i, &parts, &actor.joints, id);
            let count = v.len();
            curve(&mut v, &mut i, &mut parts);
            tuck(&mut v, &i, &parts);
            assert!(v.len() < count + 700, "{id}: {} more", v.len() - count);
            assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
            let dress = own(&i, &parts, is_dress);
            let skin = own(&i, &parts, |p| p.kind == "skin");
            let mut bends = turns(&v, &dress);
            bends.sort_by(f32::total_cmp);
            let usual = bends[bends.len() * 9 / 10].to_degrees();
            assert!(
                usual < 13.,
                "{id}: the edge turns {usual} degrees at a time"
            );

            // Skin that the dress covers in the bind pose stays behind the
            // cloth in every pose.
            let at = |k: u16| Vec3::from(v[k as usize].pos);
            let upper = |own: &[u16]| -> Vec<[u16; 3]> {
                let all = own.as_chunks::<3>().0.iter().copied();
                all.filter(|t| t.iter().all(|&k| at(k).y > 1.05)).collect()
            };
            let (cloth, body) = (upper(&dress), upper(&skin));
            let edges = open_edges(&v, &dress);
            let rims: Vec<_> = edges.iter().map(|e| [at(e.a), at(e.b)]).collect();
            let close = |&(bare, over): &(Spot, Spot)| on(bare, at).distance(on(over, at)) < 0.012;
            let under: Vec<_> = (skin.iter().collect::<BTreeSet<_>>().into_iter())
                .map(|&k| (([k; 3], Vec3::X), closest(&cloth, at(k), at)))
                .filter(|&(_, over)| inside(&rims, on(over, at)) > 0.002)
                .filter(close)
                .collect();
            assert!(under.len() > 40, "{id}: only {} covered", under.len());
            // So does the skin all along the edge of a halter, which is one
            // sheet laid on the body. The other dresses are turned in at the
            // edge or stand clear of the skin there.
            let along: Vec<_> = (edges.iter())
                .filter(|e| [0, 8, 14].contains(&id) && at(e.a).y.min(at(e.b).y) > 1.05)
                .map(|e| ([e.a, e.b, e.b], vec3(0.5, 0.5, 0.)))
                .map(|over| (closest(&body, on(over, at), at), over))
                .filter(close)
                .collect();
            assert_eq!(along.len() > 200, [0, 8, 14].contains(&id), "{id}");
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
                let out = |of: &[(Spot, Spot)]| {
                    of.iter()
                        .map(|&(bare, over)| {
                            // One triangle in the fold of an armpit may turn
                            // over, so go by the normals of the cloth around
                            // it. Those of a lining face the skin.
                            let normal = |k: u16| Vec3::from(v[k as usize].normal);
                            let side = on(over, normal).dot(on(bare, normal));
                            let up = on(over, |k| turned(&v[k as usize], &pose.bones));
                            let to = |s| on(s, |k| posed(&v[k as usize], &pose.bones));
                            (to(bare) - to(over)).dot(up.normalize() * side.signum())
                        })
                        .fold(f32::MIN, f32::max)
                };
                let (skin, edge) = (out(&under), out(&along));
                assert!(skin < -0.001, "{id}: skin comes to {skin} m at frame {f}");
                assert!(
                    edge < 0.,
                    "{id}: skin comes over the edge by {edge} m at {f}"
                );
            }

            // A side without a hem ends short of its neighbours.
            let sheet = v.len() as u16;
            crate::wardrobe::cloth::hem(&mut v, &mut i, &mut parts);
            let open = open_edges(&v, &own(&i, &parts, is_dress));
            let bare = open.iter().filter(|e| e.a < sheet && e.b < sheet).count();
            assert_eq!(bare, 0, "{id}: sides without a hem");
        }
    }

    #[test]
    fn no_leg_comes_through_the_skirt_of_a_standing_guest() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        let mut worst = (0, 0, 0.);
        for body in [4, 6, 8, 10, 12, 14] {
            let actor = &cast.actors()[body];
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            crate::wardrobe::satin::fit(&mut v, &mut i, &mut parts).unwrap();
            curve(&mut v, &mut i, &mut parts);
            tuck(&mut v, &i, &parts);
            let at = |k: u16| Vec3::from(v[k as usize].pos);
            let skirt: Vec<[u16; 3]> = (own(&i, &parts, |p| p.kind == "dress").as_chunks::<3>().0)
                .iter()
                .filter(|t| t.iter().any(|&k| at(k).y < 0.95))
                .copied()
                .collect();
            // Whether there is cloth within some metres of a point that way.
            let cloth = |place: &[Vec3], p: Vec3, out: Vec3, reach: f32| {
                skirt.iter().any(|t| {
                    let [a, b, c] = t.map(|k| place[k as usize]);
                    let (ab, ac) = (b - a, c - a);
                    let across = out.cross(ac);
                    let turn = ab.dot(across);
                    let (x, y) = ((p - a).dot(across), (p - a).cross(ab));
                    let (x, y, far) = (x / turn, out.dot(y) / turn, ac.dot(y) / turn);
                    x >= 0. && y >= 0. && x + y <= 1. && (0. ..reach).contains(&far)
                })
            };
            let rest: Vec<Vec3> = v.iter().map(|v| v.pos.into()).collect();
            let hem = (open_edges(&v, &own(&i, &parts, |p| p.kind == "dress")).iter())
                .map(|e| at(e.a).y)
                .filter(|y| *y < 0.7)
                .fold(0., f32::max);
            let leg: Vec<u16> = (own(&i, &parts, |p| p.kind == "skin").into_iter())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .filter(|&k| (hem + 0.03..0.9).contains(&at(k).y) && at(k).x.abs() < 0.25)
                .filter(|&k| cloth(&rest, at(k), v[k as usize].normal.into(), 0.4))
                .collect();
            assert!(leg.len() > 40, "{body}: only {} under the skirt", leg.len());
            let guests =
                (body..crate::wardrobe::CAST).filter(|&id| crate::wardrobe::model_id(id) == body);
            for id in guests {
                for f in 0..12 {
                    let time = f as f32 * 2.5;
                    let motion = Motion {
                        ease: 1.,
                        ..Default::default()
                    };
                    let pose = cast.sample(id, &motion, time, Performance::default());
                    let place: Vec<Vec3> = v.iter().map(|v| posed(v, &pose.bones)).collect();
                    // Skin that has come through has the skirt close behind it.
                    let bare = (leg.iter())
                        .filter(|&&k| {
                            let p = place[k as usize];
                            let out = turned(&v[k as usize], &pose.bones).normalize();
                            !cloth(&place, p, out, 0.4) && cloth(&place, p, -out, 0.06)
                        })
                        .count();
                    if bare > worst.0 {
                        worst = (bare, id, time);
                    }
                }
            }
        }
        let (bare, id, time) = worst;
        assert_eq!(bare, 0, "points of {id}'s legs show at {time} s");
    }

    #[test]
    fn every_sleeve_closes_on_the_wrist_and_shows_a_centimetre_of_shirt() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        for id in [1, 2, 3, 5, 7, 9, 11, 13, 15] {
            let actor = &cast.actors()[id];
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            crate::wardrobe::cloth::hem(&mut v, &mut i, &mut parts);
            let count = v.len();
            cuffs(&mut v, &mut i, &mut parts, &actor.joints);
            assert!(v.len() < count + 700, "{id}: {} more", v.len() - count);
            assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
            let suit = parts.iter().position(|p| p.kind == "suit").unwrap();
            let first = parts[..suit].iter().map(|p| p.indices).sum::<usize>();
            let skin = own(&i, &parts, |p| p.kind == "skin");
            let own = &i[first..first + parts[suit].indices];
            for wrist in [8, 18] {
                let hand = actor.joints[wrist];
                let along = (hand - actor.joints[wrist - 1]).normalize();
                let seen = |k: u16| {
                    let p = Vec3::from(v[k as usize].pos) - hand;
                    let out = p.reject_from_normalized(along).length();
                    (p.dot(along), out)
                };
                let end = |p: Vec3| (-0.03..0.06).contains(&(p - hand).dot(along));
                let end = |p: Vec3| end(p) && p.distance(hand) < 0.09;
                let hollow = mouths(&v, own, end);
                assert_eq!(hollow.len(), 0, "{id}: an open sleeve at {wrist}");
                if parts[suit].albedo.starts_with(BARE_SLEEVES.0) {
                    let end = |linen: bool| {
                        own.iter()
                            .filter(|&&k| (v[k as usize].uv == BARE_SLEEVES.1) == linen)
                            .map(|&k| seen(k))
                            .filter(|&(s, out)| s < 0.06 && out < 0.075)
                            .map(|(s, _)| s)
                            .fold(f32::MIN, f32::max)
                    };
                    let shown = end(true) - end(false);
                    assert!((0.007..0.012).contains(&shown), "{id}: {shown} of linen");

                    // The wrist fills the cuff without coming through it.
                    let split = |k: u16| {
                        let p = Vec3::from(v[k as usize].pos) - hand;
                        (p.dot(along), p.reject_from_normalized(along))
                    };
                    let linen: Vec<_> = (own.iter())
                        .filter(|&&k| v[k as usize].uv == BARE_SLEEVES.1)
                        .map(|&k| split(k))
                        .filter(|(level, _)| (end(true) - 0.03..0.06).contains(level))
                        .collect();
                    for (level, out) in skin.iter().map(|&k| split(k)) {
                        let over = (linen.iter())
                            .filter(|(end, _)| (level + 0.0005..level + 0.008).contains(end))
                            .filter(|(_, q)| q.length() > 0.02 && q.angle_between(out) < 0.12)
                            .map(|(_, q)| q.length())
                            .reduce(f32::max);
                        let past = over.map_or(0., |over| out.length() - over);
                        assert!(
                            past <= 0. || out.length() > 0.07,
                            "{id}: {past} m at {wrist}"
                        );
                    }
                }
            }
        }
    }
}
