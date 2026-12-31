//! Where a suit creases, and what its edges are made of. Each vertex near a
//! bend learns which joint folds it, how far along the limb it lies and whether
//! it faces the crook. The shader turns that into folds that deepen as the
//! joint closes.
use super::{Part, SkinVertex, smooth};
use glam::{Vec3, vec3};
use std::collections::{BTreeMap, HashMap, HashSet};

struct Bend {
    /// The joint, and a bone on either side of it.
    joint: usize,
    above: usize,
    below: usize,
    /// Which way the crook faces when the limb is almost straight.
    crook: Vec3,
    reach: f32,
}

/// `bends` in people.wgsl lists the same joints in the same order.
const BENDS: [Bend; 8] = {
    const fn bend(joint: usize, above: usize, below: usize, crook: Vec3, reach: f32) -> Bend {
        Bend {
            joint,
            above,
            below,
            crook,
            reach,
        }
    }
    const DOWN: Vec3 = Vec3::NEG_Y;
    const BACK: Vec3 = Vec3::NEG_Z;
    const FRONT: Vec3 = Vec3::Z;
    [
        bend(7, 6, 8, FRONT, 0.125),
        bend(17, 16, 18, FRONT, 0.125),
        bend(28, 27, 29, BACK, 0.17),
        bend(31, 30, 32, BACK, 0.17),
        bend(6, 5, 7, DOWN, 0.13),
        bend(16, 15, 17, DOWN, 0.13),
        bend(27, 1, 28, FRONT, 0.14),
        bend(30, 1, 31, FRONT, 0.14),
    ]
};
/// Metres covered by the first component on either side of a joint.
const SPAN: f32 = 0.18;
/// Steps of strength that share a component with the number of the joint.
const STEPS: f32 = 14.;

/// Fill the spare direction of every suit vertex: distance along the limb,
/// how squarely it faces the crook, and the joint with its strength. The last
/// component already holds the shade between layers.
pub fn crease(v: &mut [SkinVertex], indices: &[u16], parts: &[Part], joints: &[Vec3]) {
    let mut rest = indices;
    for p in parts {
        let (own, next) = rest.split_at(p.indices);
        rest = next;
        if p.kind != "suit" {
            continue;
        }
        for &i in own {
            let v = &mut v[i as usize];
            let p = Vec3::from(v.pos);
            let near = BENDS.iter().enumerate().map(|(k, b)| {
                let at = joints[b.joint];
                let along = (joints[b.below] - joints[b.above]).normalize();
                let x = (p - at).dot(along);
                // Weights keep a trouser leg out of the sleeve beside it.
                let held: f32 = (v.joints.iter().zip(v.weights))
                    .filter(|(j, _)| [b.joint, b.above].contains(&(**j as usize)))
                    .map(|(_, w)| w)
                    .sum();
                let reach = smooth(b.reach, 0.25 * b.reach, x.abs());
                let away = (p - at - along * x).normalize_or_zero();
                let crook = b.crook.reject_from_normalized(along).normalize_or_zero();
                // A jacket hangs clear of the hips.
                let loose = if b.above == 1 { 0.45 } else { 1. };
                let strength = reach * smooth(0.25, 0.7, held) * loose;
                (strength, k, x, away.dot(crook))
            });
            let Some((strength, k, x, side)) = near.max_by(|a, b| a.0.total_cmp(&b.0)) else {
                continue;
            };
            v.open[0] = ((x / SPAN).clamp(-1., 1.) * 127.) as i8;
            v.open[1] = (side * 127.) as i8;
            v.open[2] = (k as f32 * (STEPS + 1.) + (strength * STEPS).round()) as i8;
        }
    }
}

/// Give clothes the thickness of folded cloth. The scans are single sheets, so
/// lapels, cuffs and hems end like paper and a vent shows the inside of the
/// coat. Turn every open edge under, and lay a second flap behind each vent.
pub fn hem(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) {
    let mut first = 0;
    for p in parts {
        let last = first + p.indices;
        let thick = match p.kind.as_str() {
            "suit" => 0.0034,
            "dress" | "bridal" => 0.0020,
            _ => {
                first = last;
                continue;
            }
        };
        let edges = open_edges(v, &i[first..last]);
        // Which way each corner of an edge faces out of the cloth.
        let mut out = BTreeMap::new();
        for e in &edges {
            let along = Vec3::from(v[e.b as usize].pos) - Vec3::from(v[e.a as usize].pos);
            for k in [e.a, e.b] {
                *out.entry(k).or_insert(Vec3::ZERO) += along.cross(v[k as usize].normal.into());
            }
        }
        let under: HashMap<u16, u16> = out
            .into_iter()
            .map(|(k, out)| {
                let own = v[k as usize];
                let normal = Vec3::from(own.normal);
                v.push(SkinVertex {
                    pos: (Vec3::from(own.pos) - normal * thick).into(),
                    normal: (out.normalize_or(normal) - normal * 0.6).normalize().into(),
                    ..own
                });
                (k, (v.len() - 1) as u16)
            })
            .collect();
        let mut more: Vec<_> = edges
            .iter()
            .flat_map(|e| [e.b, e.a, under[&e.a], e.b, under[&e.a], under[&e.b]])
            .collect();
        if p.kind == "suit" {
            vents(v, &edges, &mut more);
        }
        p.indices += more.len();
        i.splice(last..last, more);
        first += p.indices;
    }
}

/// A side that only one triangle has, in the direction that triangle runs.
struct Edge {
    a: u16,
    b: u16,
    /// The corners shared by all vertices in the same place.
    ends: [usize; 2],
}

fn open_edges(v: &[SkinVertex], indices: &[u16]) -> Vec<Edge> {
    let mut places = HashMap::new();
    let mut place = |k: u16| {
        let at = v[k as usize].pos.map(|x| (x * 1e5).round() as i32);
        let next = places.len();
        *places.entry(at).or_insert(next)
    };
    let mut edges = vec![];
    let mut seen = HashSet::new();
    for tri in indices.as_chunks::<3>().0 {
        let at = tri.map(&mut place);
        for k in 0..3 {
            let n = (k + 1) % 3;
            seen.insert([at[k], at[n]]);
            edges.push(Edge {
                a: tri[k],
                b: tri[n],
                ends: [at[k], at[n]],
            });
        }
    }
    edges.retain(|e| e.ends[0] != e.ends[1] && !seen.contains(&[e.ends[1], e.ends[0]]));
    edges
}

/// Under the edge on one side of a vent, run cloth to just past the other.
fn vents(v: &mut Vec<SkinVertex>, edges: &[Edge], indices: &mut Vec<u16>) {
    let at = |k: u16| Vec3::from(v[k as usize].pos);
    let upright = |e: &&Edge| {
        let (a, b) = (at(e.a), at(e.b));
        a.z < -0.03 && (0.8..1.2).contains(&a.y) && (b - a).normalize_or_zero().y.abs() > 0.8
    };
    let (rising, falling): (Vec<_>, Vec<_>) = edges
        .iter()
        .filter(upright)
        .partition(|e| at(e.b).y > at(e.a).y);
    let far = |k: u16| {
        let p = at(k);
        let across = |e: &&&Edge| (at(e.a) - p) * vec3(1., 2.5, 1.);
        let other = falling
            .iter()
            .min_by(|a, b| across(a).length().total_cmp(&across(b).length()))
            .filter(|e| across(e).length() < 0.07)?;
        let gap = (at(other.a) - p).with_y(0.);
        let past = gap + gap.normalize_or_zero() * 0.018;
        Some(p + past - Vec3::from(v[other.a as usize].normal) * 0.008)
    };
    let flaps: Vec<_> = rising
        .iter()
        .filter_map(|e| Some((e.a, e.b, far(e.a)?, far(e.b)?)))
        .collect();
    for (a, b, over, above) in flaps {
        let mut lay = |own: u16, to: Option<Vec3>| {
            let own = v[own as usize];
            let under = Vec3::from(own.pos) - Vec3::from(own.normal) * 0.005;
            v.push(SkinVertex {
                pos: to.unwrap_or(under).into(),
                ..own
            });
            (v.len() - 1) as u16
        };
        let [a, b, c, d] = [
            lay(a, None),
            lay(b, None),
            lay(b, Some(above)),
            lay(a, Some(over)),
        ];
        indices.extend([b, a, d, b, d, c]);
    }
}
