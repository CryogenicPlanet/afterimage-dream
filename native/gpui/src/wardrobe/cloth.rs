//! Where a suit creases, and what its edges are made of. Each vertex near a
//! bend learns which joint folds it, how far along the limb it lies and whether
//! it faces the crook. The shader turns that into folds that deepen as the
//! joint closes.
use super::{PALETTE, Part, SkinVertex, smooth};
use glam::{Vec3, vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::f32::consts::TAU;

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

/// A bone from one joint to the next, with the half of it cloth turns towards.
struct Limb {
    from: Vec3,
    along: Vec3,
    length: f32,
    front: Vec3,
    side: Vec3,
}
impl Limb {
    fn new(from: Vec3, to: Vec3) -> Self {
        let along = (to - from).normalize();
        let front = Vec3::Z.reject_from_normalized(along).normalize();
        Self {
            from,
            along,
            length: from.distance(to),
            front,
            side: along.cross(front),
        }
    }
    /// The share of the way down the limb, and the angle round it from the front.
    fn at(&self, p: Vec3) -> (f32, f32) {
        let d = p - self.from;
        let round = d.dot(self.side).atan2(d.dot(self.front));
        (d.dot(self.along) / self.length, round)
    }
}

/// How wide a sleeve is cut from the shoulder (0) past the elbow (1) to the
/// cuff (2), in metres from its middle.
fn sleeve(s: f32) -> f32 {
    const CUT: [(f32, f32); 6] = [
        (0.15, 0.074),
        (0.5, 0.066),
        (1.0, 0.058),
        (1.4, 0.053),
        (1.8, 0.045),
        (2.05, 0.041),
    ];
    let next = CUT.iter().position(|c| s < c.0).unwrap_or(CUT.len() - 1);
    let [a, b] = [CUT[next.max(1) - 1], CUT[next.max(1)]];
    a.1 + (b.1 - a.1) * ((s - a.0) / (b.0 - a.0)).clamp(0., 1.)
}

/// How far the folds a suit keeps after a day of wear stand off it, in metres.
/// `arm` and `leg` say how much of the cloth here belongs to a sleeve or leg.
fn rumple(p: Vec3, [upper, lower, thigh, shin]: &[Limb; 4], arm: f32, leg: f32, own: f32) -> f32 {
    // A fold is a narrow ridge between wide valleys.
    let ridge = |x: f32| (0.5 + 0.5 * x.sin()).powi(2) - 0.375;
    let over = |x: f32, a: f32, b: f32, c: f32, d: f32| smooth(a, b, x) * smooth(d, c, x);
    // A pad squares the shoulder and the sleeve is gathered into it.
    let pad = (p - upper.from - vec3(upper.from.x.signum() * 0.004, 0.062, -0.004))
        / vec3(0.040, 0.045, 0.060);
    let mut high = 0.0110 * (-pad.length_squared()).exp();
    if arm > 0. {
        let bent = (p - lower.from).dot(upper.along + lower.along) > 0.;
        let (s, round) = if bent { lower.at(p) } else { upper.at(p) };
        let s = if bent { 1. + s.max(0.) } else { s.min(1.) };
        let down = s * upper.length * TAU;
        let crook = 0.5 + 0.5 * round.cos();
        let drift = 1.2 * (2. * round + 3. * own).sin() + 0.9 * (5. * s + 7. * own).sin();
        // It hangs in spirals from the shoulder, crowds into the crook of
        // the elbow and settles above the cuff.
        let hung = ridge(down / 0.072 + round + drift) * over(s, 0.25, 0.5, 0.85, 1.15);
        let back = ridge(down / 0.095 - 2. * round + drift) * over(s, 0.15, 0.4, 0.9, 1.3);
        let crowd = ridge(down / 0.046 + 0.7 * drift) * over(s, 0.72, 0.92, 1.1, 1.36);
        let settled = ridge(down / 0.058 + round + 1.3 * drift) * over(s, 1.2, 1.42, 1.62, 1.78);
        high += arm
            * (0.0078 * hung * (0.3 + 0.7 * crook)
                + 0.0066 * back * (1. - 0.7 * crook)
                + 0.0076 * crowd * crook
                + 0.0060 * settled * (1. - 0.5 * crook));
    }
    if leg > 0. {
        let low = p.y < shin.from.y;
        let (s, round) = if low { shin.at(p) } else { thigh.at(p) };
        let down = s * thigh.length * TAU;
        let drift = 1.1 * (2. * round + 5. * own).sin() + 0.8 * (4. * s + 9. * own).sin();
        let high_up = ridge(down / 0.105 + round + drift) * over(s, 0.05, 0.2, 0.5, 0.9);
        let knee = ridge(down / 0.066 + drift)
            * if low {
                smooth(0.3, 0., s)
            } else {
                smooth(0.8, 1., s)
            };
        // The hem rests on the shoe, and the leg above it breaks.
        let brk =
            ridge(down / 0.080 + 0.6 * round.cos() + 0.7 * drift) * over(s, 0.55, 0.82, 0.93, 1.02);
        high += leg
            * (0.0052 * high_up * f32::from(!low)
                + 0.0062 * knee * (0.6 - 0.4 * round.cos())
                + 0.0100 * brk * f32::from(low));
    }
    let body = (1. - arm) * (1. - leg);
    if body > 0. {
        let hip = thigh.from.y;
        let chest = upper.from.y;
        let y = (p.y - hip) / (chest - hip);
        let behind = smooth(0.02, -0.05, p.z);
        let x = p.x.abs();
        // Drawn from under the arm to the small of the back, and loose in
        // columns under the waist.
        let drawn = ridge((p.y + 0.8 * x) * TAU / 0.082 + 2. * own * TAU + 9. * p.x)
            * over(y, 0.25, 0.45, 0.75, 0.95)
            * smooth(0.02, 0.10, x);
        let columns =
            ridge(x * TAU / 0.078 + 2.4 * own + 5. * p.y) * over(y, -0.6, -0.2, 0.15, 0.4);
        let waist = ridge(p.y * TAU / 0.060 + 6. * x + 3. * own)
            * over(y, 0.10, 0.25, 0.32, 0.5)
            * smooth(0.05, 0.12, x);
        high += body * (0.0062 * drawn * behind + 0.0056 * columns * behind + 0.0044 * waist);
    }
    high
}

/// How much of a vertex belongs to these joints.
fn held(v: &SkinVertex, bones: &[usize]) -> f32 {
    (v.joints.iter().zip(v.weights))
        .filter(|(j, _)| bones.contains(&(**j as usize)))
        .map(|(_, w)| w)
        .sum()
}

/// The scanned jackets cling to the waist and flare over the hips. Wool hangs
/// from the shoulder blades and the chest instead, nearly straight to the seat.
fn hang(v: &mut [SkinVertex], own: &[u16], joints: &[Vec3]) {
    const ROWS: usize = 20;
    const SIDES: usize = 40;
    let (low, high) = (joints[27].y - 0.02, joints[6].y - 0.13);
    let middle = |y: f32| {
        let t = (y - low) / (high - low);
        vec3(0., y, joints[1].z + (joints[3].z - joints[1].z) * t)
    };
    let place = |p: Vec3| {
        let out = p - middle(p.y);
        let turn = out.x.atan2(out.z).rem_euclid(TAU) / TAU * SIDES as f32;
        ((p.y - low) / (high - low) * ROWS as f32, turn, out)
    };
    let mut wide = [[0f32; SIDES]; ROWS + 1];
    // Some of these suits have fewer corners than there are places to measure.
    for tri in own.as_chunks::<3>().0 {
        let tri = tri.map(|i| &v[i as usize]);
        if tri.iter().any(|v| held(v, &[6, 7, 16, 17]) > 0.25) {
            continue;
        }
        let [a, b, c] = tri.map(|v| Vec3::from(v.pos));
        for n in 0..66 {
            let (s, t) = ((n % 11) as f32 / 10., (n / 11) as f32 / 5.);
            let (row, side, out) = place(a.lerp(b, s).lerp(c, t));
            if row > -0.5 && row < ROWS as f32 + 0.5 {
                let most = &mut wide[row.round() as usize][side.round() as usize % SIDES];
                *most = most.max(out.length());
            }
        }
    }
    // The chest and the seat, softened round the body so that neither a lapel
    // nor a pocket is drawn all the way down.
    let ring = |row: usize| -> [f32; SIDES] {
        std::array::from_fn(|k| {
            let near = |d: usize| {
                let k = (k + SIDES + d % 7 - 3) % SIDES;
                wide[(row + d / 7).saturating_sub(1).min(ROWS)][k]
            };
            (0..21).map(near).sum::<f32>() / 21.
        })
    };
    let rings: Vec<_> = (0..=ROWS).map(ring).collect();
    let fill = |row: f32, side: f32| {
        let at = |r: usize, k: usize| {
            let t = r as f32 / ROWS as f32;
            let straight = rings[0][k] + (rings[ROWS][k] - rings[0][k]) * t;
            0.7 * (straight / rings[r][k].max(0.05) - 1.).clamp(0., 0.4)
        };
        let (r, k) = (row.clamp(0., ROWS as f32 - 0.001), side as usize);
        let (r, f, g) = (r as usize, r.fract(), side.fract());
        let [a, b] = [r, r + 1].map(|r| {
            let (a, b) = (at(r, k % SIDES), at(r, (k + 1) % SIDES));
            a + (b - a) * g
        });
        a + (b - a) * f
    };
    for i in own.iter().copied().collect::<BTreeSet<_>>() {
        let v = &mut v[i as usize];
        let free = 1. - smooth(0.1, 0.5, held(v, &[6, 7, 16, 17]));
        let (row, side, out) = place(v.pos.into());
        if free == 0. || !(0. ..ROWS as f32).contains(&row) {
            continue;
        }
        let more = |row: f32| 1. + free * fill(row, side);
        let grown = more(row);
        let steep = (more(row + 0.5) - more(row - 0.5)) * ROWS as f32 / (high - low);
        let n = Vec3::from(v.normal);
        let flat = vec3(n.x, 0., n.z) / grown;
        v.pos = (middle(v.pos[1]) + out * grown).into();
        v.normal = (flat + Vec3::Y * (n.y - steep * out.dot(flat)))
            .normalize()
            .into();
    }
}

/// Some of these suits go round a shoulder in a dozen flat steps. Halve the long
/// sides there and bend the new corners out to where the cloth curves.
pub fn round(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) {
    const LONG: f32 = 0.018;
    let mut first = 0;
    for part in parts {
        let last = first + part.indices;
        if part.kind != "suit" {
            first = last;
            continue;
        }
        // Corners in the same place have to agree on where the cloth goes.
        let place = |v: &SkinVertex| v.pos.map(f32::to_bits);
        let mut out = HashMap::new();
        for i in i[first..last].iter().copied().collect::<BTreeSet<_>>() {
            let v = &v[i as usize];
            *out.entry(place(v)).or_insert(Vec3::ZERO) += Vec3::from(v.normal);
        }
        let mut halves = HashMap::new();
        let mut half = |v: &mut Vec<SkinVertex>, a: u16, b: u16| -> Option<u16> {
            *halves.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                let ends = [v[a as usize], v[b as usize]];
                let [p, q] = ends.map(|v| Vec3::from(v.pos));
                let near = |v| held(v, &[5, 6, 7, 8, 15, 16, 17, 18]);
                if p.distance(q) < LONG || near(&ends[0]).max(near(&ends[1])) < 0.2 {
                    return None;
                }
                let middle = p.midpoint(q);
                let [m, n] = [&ends[0], &ends[1]].map(|v| out[&place(v)].normalize_or_zero());
                // Lapels and cuffs are folded sharply. They stay as they are.
                let bend = smooth(0.4, 0.8, m.dot(n));
                let lift = m * (p - middle).dot(m) + n * (q - middle).dot(n);
                v.push(between(&ends, middle + lift * (0.375 * bend)));
                Some((v.len() - 1) as u16)
            })
        };
        let mut fine = Vec::with_capacity(2 * part.indices);
        for tri in i[first..last].as_chunks::<3>().0 {
            let [a, b, c] = *tri;
            match [half(v, a, b), half(v, b, c), half(v, c, a)] {
                [None, None, None] => fine.extend(tri),
                [Some(d), Some(e), Some(f)] => {
                    fine.extend([a, d, f, d, b, e, f, e, c, d, e, f]);
                }
                cut => {
                    // Turn the triangle so that its first side is cut and its last is not.
                    let k = (0..3)
                        .find(|&k| cut[k].is_some() && cut[(k + 2) % 3].is_none())
                        .unwrap();
                    let [a, b, c] = [0, 1, 2].map(|n| tri[(k + n) % 3]);
                    let d = cut[k].unwrap();
                    match cut[(k + 1) % 3] {
                        Some(e) => fine.extend([a, d, c, d, e, c, d, b, e]),
                        None => fine.extend([a, d, c, d, b, c]),
                    }
                }
            }
        }
        part.indices = fine.len();
        i.splice(first..last, fine);
        first += part.indices;
    }
}

/// Half way from one vertex to another, but in this place.
pub(super) fn between(ends: &[SkinVertex; 2], pos: Vec3) -> SkinVertex {
    let [a, b] = ends;
    let held = ends
        .iter()
        .flat_map(|v| v.joints.into_iter().zip(v.weights));
    let (joints, weights) = blend(held);
    SkinVertex {
        pos: pos.into(),
        normal: (Vec3::from(a.normal) + Vec3::from(b.normal))
            .normalize_or(a.normal.into())
            .into(),
        uv: [0, 1].map(|k| (a.uv[k] + b.uv[k]) / 2.),
        weights,
        joints,
        open: a.open,
    }
}

/// The four joints that hold a vertex most, and their shares of it.
pub(super) fn blend(all: impl Iterator<Item = (u8, f32)>) -> ([u8; 4], [f32; 4]) {
    let mut held: Vec<(u8, f32)> = vec![];
    for (j, w) in all {
        match held.iter_mut().find(|h| h.0 == j) {
            Some(h) => h.1 += w,
            None => held.push((j, w)),
        }
    }
    held.sort_by(|a, b| b.1.total_cmp(&a.1));
    held.resize(4, (0, 0.));
    let all: f32 = held.iter().map(|h| h.1).sum();
    (
        [0, 1, 2, 3].map(|k| held[k].0),
        [0, 1, 2, 3].map(|k| held[k].1 / all),
    )
}

/// The scanned suits are smooth and full, more like a jersey than a coat. Cut
/// their sleeves to a tailor's measure and let the wool hang in folds, deep
/// enough to show in the outline.
pub fn drape(v: &mut [SkinVertex], indices: &[u16], parts: &[Part], joints: &[Vec3], id: usize) {
    let mut first = 0;
    for part in parts {
        let own = &indices[first..first + part.indices];
        first += part.indices;
        if part.kind != "suit" {
            continue;
        }
        if id % 2 == 1 {
            hang(v, own, joints);
        }
        let tris = own;
        let own: BTreeSet<u16> = tris.iter().copied().collect();
        for (k, [up, low, end, hip, knee, sole]) in
            [[6, 7, 8, 27, 28, 29], [16, 17, 18, 30, 31, 32]]
                .into_iter()
                .enumerate()
        {
            let limbs = [(up, low), (low, end), (hip, knee), (knee, sole)]
                .map(|(a, b)| Limb::new(joints[a], joints[b]));
            let [upper, lower, ..] = &limbs;
            let reach = |p: Vec3| {
                if (p - lower.from).dot(upper.along + lower.along) > 0. {
                    1. + lower.at(p).0.max(0.)
                } else {
                    upper.at(p).0.min(1.)
                }
            };
            // The middle and the width of the scanned sleeve all the way down.
            let mut rings = [(Vec3::ZERO, 0., 0.); 27];
            let near = |i: usize, s: f32| (-((s - i as f32 * 0.08) / 0.07).powi(2)).exp();
            let arm: Vec<_> = own
                .iter()
                .map(|&i| (i, held(&v[i as usize], &[up, low, end])))
                .filter(|(_, w)| *w > 0.)
                .collect();
            for &(i, w) in &arm {
                let p = Vec3::from(v[i as usize].pos);
                for (n, ring) in rings.iter_mut().enumerate() {
                    let w = w * near(n, reach(p));
                    ring.0 += p * w;
                    ring.2 += w;
                }
            }
            for ring in &mut rings {
                ring.0 /= ring.2.max(1e-6);
            }
            let axis = |s: f32| if s > 1. { lower.along } else { upper.along };
            for &(i, w) in &arm {
                let p = Vec3::from(v[i as usize].pos);
                for (n, ring) in rings.iter_mut().enumerate() {
                    let out = (p - ring.0).reject_from_normalized(axis(n as f32 * 0.08));
                    ring.1 += out.length() * w * near(n, reach(p));
                }
            }
            for (i, w) in arm {
                let p = Vec3::from(v[i as usize].pos);
                let s = reach(p);
                let x = (s / 0.08).clamp(0., 25.99);
                let [a, b] = [0, 1].map(|n| rings[x as usize + n]);
                let middle = a.0.lerp(b.0, x.fract());
                let wide =
                    a.1 / a.2.max(1e-6) + (b.1 / b.2.max(1e-6) - a.1 / a.2.max(1e-6)) * x.fract();
                let fit = (sleeve(s) * upper.length / 0.27 / wide.max(0.01)).clamp(0.78, 1.25);
                let fit = 1. + (fit - 1.) * smooth(0.10, 0.42, s) * smooth(0.5, 0.95, w);
                let out = (p - middle).reject_from_normalized(axis(s));
                v[i as usize].pos = (p + out * (fit - 1.)).into();
            }
            // Corners in the same place have to move together.
            let mut out = HashMap::new();
            for &i in &own {
                let v = &v[i as usize];
                *out.entry(v.pos.map(f32::to_bits)).or_insert(Vec3::ZERO) += Vec3::from(v.normal);
            }
            let sign = 1. - 2. * k as f32;
            let seed = (id * 2 + k) as f32 * 0.618;
            for &i in &own {
                let v = &mut v[i as usize];
                let p = Vec3::from(v.pos);
                if p.x * sign < 0. {
                    continue;
                }
                let arm = smooth(0.3, 0.9, held(v, &[up, low, end]));
                let leg = smooth(0.3, 0.9, held(v, &[hip, knee, sole]));
                // Lapels and buttons lie flat on the chest.
                let flat = 1.
                    - (1. - arm)
                        * smooth(0.02, 0.06, p.z)
                        * smooth(joints[hip].y, joints[hip].y + 0.1, p.y);
                let middle = arm.max(smooth(0., 0.03, p.x * sign));
                let high = |p| rumple(p, &limbs, arm, leg, seed.fract()) * flat * middle;
                const E: f32 = 0.004;
                let slope = Vec3::from_array(
                    [Vec3::X, Vec3::Y, Vec3::Z]
                        .map(|d| (high(p + d * E) - high(p - d * E)) / (2. * E)),
                );
                let n = Vec3::from(v.normal);
                let lift = out[&v.pos.map(f32::to_bits)].normalize_or(n) * high(p);
                v.pos = (p + lift).into();
                v.normal = (n - slope.reject_from_normalized(n)).normalize().into();
            }
        }
        loosen(v, tris, joints);
    }
}

/// Under the arm the scanned suits go from the coat to the sleeve in one step,
/// and an arm that comes down turns that strip inside out. Let the pull of the
/// arm fade out over the cloth on both sides of it.
fn loosen(v: &mut [SkinVertex], tris: &[u16], joints: &[Vec3]) {
    /// How far from the step the hold may change, in metres.
    const REACH: f32 = 0.07;
    const ROUNDS: usize = 32;
    // Corners in the same place are one.
    let mut places = HashMap::new();
    let mut holds: Vec<(Vec3, [f32; PALETTE])> = vec![];
    let mut corner = HashMap::new();
    for &k in tris {
        let v = &v[k as usize];
        let place = *places.entry(v.pos.map(f32::to_bits)).or_insert_with(|| {
            let mut hold = [0.; PALETTE];
            for (j, w) in v.joints.into_iter().zip(v.weights) {
                hold[j as usize] += w;
            }
            holds.push((v.pos.into(), hold));
            holds.len() - 1
        });
        corner.insert(k, place);
    }
    let mut beside = vec![BTreeSet::new(); holds.len()];
    for tri in tris.as_chunks::<3>().0 {
        let at = tri.map(|k| corner[&k]);
        for n in 0..3 {
            beside[at[n]].extend([at[(n + 1) % 3], at[(n + 2) % 3]]);
        }
    }
    let mut free = vec![0f32; holds.len()];
    for up in [6, 16] {
        let arm = |k: usize| holds[k].1[up..up + 3].iter().sum::<f32>();
        let under = |k: usize| holds[k].0.y < joints[up].y - 0.06;
        let steps: Vec<Vec3> = (beside.iter().enumerate())
            .flat_map(|(a, all)| all.iter().map(move |&b| (a, b)))
            .filter(|&(a, b)| under(a) && under(b) && arm(b) - arm(a) > 0.3)
            .map(|(a, b)| holds[a].0.midpoint(holds[b].0))
            .collect();
        for (free, (p, _)) in free.iter_mut().zip(&holds) {
            let near = steps.iter().map(|q| q.distance(*p)).fold(REACH, f32::min);
            *free = free.max(smooth(REACH, 0.3 * REACH, near));
        }
    }
    for _ in 0..ROUNDS {
        let last = holds.clone();
        for (k, free) in free.iter().enumerate().filter(|(_, free)| **free > 0.) {
            for (j, hold) in holds[k].1.iter_mut().enumerate() {
                let all: f32 = beside[k].iter().map(|&n| last[n].1[j]).sum();
                *hold += (all / beside[k].len() as f32 - *hold) * 0.5 * free;
            }
        }
    }
    for (k, place) in corner {
        if free[place] > 0. {
            let hold = holds[place].1.iter().enumerate();
            let v = &mut v[k as usize];
            (v.joints, v.weights) = blend(hold.map(|(j, w)| (j as u8, *w)));
        }
    }
}

/// Give clothes the thickness of folded cloth. The scans are single sheets, so
/// lapels, cuffs and hems end like paper. Turn every open edge under, and roll
/// that of a dress around a cord of four millimetres that rests on the skin.
pub fn hem(v: &mut Vec<SkinVertex>, i: &mut Vec<u16>, parts: &mut [Part]) {
    let mut first = 0;
    for p in parts {
        let last = first + p.indices;
        // How far each turn lies under the cloth and out from its edge, and
        // how much of its normal points back up.
        let turns: &[[f32; 3]] = match p.kind.as_str() {
            "suit" => &[[0.0034, 0., -0.6]],
            "dress" | "bridal" => &[
                [0.0010, 0.0017, 0.5],
                [0.0030, 0.0017, -0.5],
                [0.0040, 0., -4.],
            ],
            _ => {
                first = last;
                continue;
            }
        };
        let mut edges = open_edges(v, &i[first..last]);
        if p.kind == "suit" {
            close_vents(v, &i[first..last], &edges);
            // The point of a collar is turned under already, and faces the
            // neck. A strap over the shoulder faces up, and needs all its hem.
            edges.retain(|e| {
                let p = Vec3::from(v[e.a as usize].pos);
                let away = p.with_y(0.).normalize_or_zero();
                p.x.abs() > 0.16 || p.y < 0.7 || e.face.dot(away) > 0.35
            });
        }
        // Which way the cloth faces at each corner of an edge, and which way
        // is out of it.
        let mut out = BTreeMap::new();
        for e in &edges {
            let along = Vec3::from(v[e.b as usize].pos) - Vec3::from(v[e.a as usize].pos);
            for k in [e.a, e.b] {
                let (face, away) = out.entry(k).or_insert((Vec3::ZERO, Vec3::ZERO));
                *face += e.face;
                *away += along.cross(e.face);
            }
        }
        let mut more = vec![];
        let mut above: HashMap<u16, u16> = out.keys().map(|&k| (k, k)).collect();
        for [down, wide, up] in turns {
            let under: HashMap<u16, u16> = out
                .iter()
                .map(|(&k, &(face, out))| {
                    let own = v[k as usize];
                    let normal = face.normalize_or(own.normal.into());
                    let out = out.normalize_or(normal);
                    v.push(SkinVertex {
                        pos: (Vec3::from(own.pos) - normal * down + out * wide).into(),
                        normal: (out + normal * up).normalize().into(),
                        ..own
                    });
                    (k, (v.len() - 1) as u16)
                })
                .collect();
            more.extend(edges.iter().flat_map(|e| {
                let [a, b] = [above[&e.a], above[&e.b]];
                [b, a, under[&e.a], b, under[&e.a], under[&e.b]]
            }));
            above = under;
        }
        p.indices += more.len();
        i.splice(last..last, more);
        first += p.indices;
    }
}

/// A side that only one triangle has, in the direction that triangle runs.
pub(super) struct Edge {
    pub a: u16,
    pub b: u16,
    /// The corners shared by all vertices in the same place.
    pub ends: [usize; 2],
    /// The way the triangle faces.
    pub face: Vec3,
}

pub(super) fn open_edges(v: &[SkinVertex], indices: &[u16]) -> Vec<Edge> {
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
        let [a, b, c] = tri.map(|k| Vec3::from(v[k as usize].pos));
        let face = (b - a).cross(c - a).normalize_or_zero();
        for k in 0..3 {
            let n = (k + 1) % 3;
            seen.insert([at[k], at[n]]);
            edges.push(Edge {
                a: tri[k],
                b: tri[n],
                ends: [at[k], at[n]],
                face,
            });
        }
    }
    edges.retain(|e| e.ends[0] != e.ends[1] && !seen.contains(&[e.ends[1], e.ends[0]]));
    edges
}

/// A coat at rest hangs shut. Draw the two sides of each vent together until
/// one laps over the other.
fn close_vents(v: &mut [SkinVertex], indices: &[u16], edges: &[Edge]) {
    let at = |k: u16| Vec3::from(v[k as usize].pos);
    let upright = |e: &&Edge| {
        let (a, b) = (at(e.a), at(e.b));
        a.z < -0.03 && (0.8..1.2).contains(&a.y) && (b - a).normalize_or_zero().y.abs() > 0.8
    };
    let (rising, falling): (Vec<_>, Vec<_>) = edges
        .iter()
        .filter(upright)
        .partition(|e| at(e.b).y > at(e.a).y);
    let mut shut = HashMap::new();
    for (side, other, lift) in [(&rising, &falling, 0.0016), (&falling, &rising, -0.0030)] {
        for k in side.iter().flat_map(|e| [e.a, e.b]) {
            let p = at(k);
            let across = |e: &&Edge| {
                let (a, b) = (at(e.a), at(e.b));
                let along = (p.y - a.y) / (b.y - a.y);
                (a.lerp(b, along.clamp(0., 1.)) - p) * vec3(1., 2.5, 1.)
            };
            let near = other.iter().map(across);
            let Some(gap) = near.min_by(|a, b| a.length().total_cmp(&b.length())) else {
                continue;
            };
            if gap.length() < 0.07 {
                let gap = gap.with_y(0.);
                let open = smooth(0., 0.012, gap.length());
                let lap = gap.normalize_or_zero() * 0.007 + Vec3::from(v[k as usize].normal) * lift;
                shut.insert(v[k as usize].pos.map(f32::to_bits), gap * 0.5 + lap * open);
            }
        }
    }
    for k in indices.iter().copied().collect::<HashSet<_>>() {
        let pos = &mut v[k as usize].pos;
        if let Some(by) = shut.get(&pos.map(f32::to_bits)) {
            *pos = (Vec3::from(*pos) + by).into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::Resources,
        wardrobe::{Gesture, Motion, Performance, Wardrobe},
    };
    use glam::Mat4;

    #[test]
    fn a_rounded_suit_is_finer_at_the_shoulder_and_opens_no_seam() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        for id in [1, 2, 3, 5, 9] {
            let actor = &cast.actors()[id];
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            let slits = |v: &[SkinVertex], i: &[u16], parts: &[Part]| {
                let k = parts.iter().position(|p| p.kind == "suit").unwrap();
                let first = parts[..k].iter().map(|p| p.indices).sum::<usize>();
                let edges = open_edges(v, &i[first..first + parts[k].indices]);
                let at = |k: u16| Vec3::from(v[k as usize].pos);
                (edges.iter().map(|e| at(e.a).distance(at(e.b)))).sum::<f32>()
            };
            let (before, count) = (slits(&v, &i, &parts), v.len());
            round(&mut v, &mut i, &mut parts);
            let after = slits(&v, &i, &parts);
            assert!(v.len() > count + 500, "suit {id} stayed coarse");
            assert!(
                v.len() < count + 7000,
                "suit {id} has {} more",
                v.len() - count
            );
            assert!(
                (after / before - 1.).abs() < 0.02,
                "suit {id}: {before} m open, then {after}"
            );
            assert_eq!(i.len(), parts.iter().map(|p| p.indices).sum::<usize>());
        }
    }

    #[test]
    fn an_arm_that_comes_down_does_not_turn_the_cloth_under_it_inside_out() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        let rest = Motion {
            ease: 1.,
            ..Default::default()
        };
        let duet = Motion {
            gesture: Gesture::Duet,
            ..Default::default()
        };
        let run = Motion {
            gait: 1.,
            speed: 5.,
            pump: 1.,
            alarm: true,
            ..Default::default()
        };
        for id in [1, 2, 3, 5, 7, 9, 11, 13, 15] {
            let actor = &cast.actors()[id];
            let (mut v, mut i) = actor.mesh(&dir).unwrap();
            let mut parts = actor.parts.clone();
            round(&mut v, &mut i, &mut parts);
            let scan = v.clone();
            drape(&mut v, &i, &parts, &actor.joints, id);
            let k = parts.iter().position(|p| p.kind == "suit").unwrap();
            let first = parts[..k].iter().map(|p| p.indices).sum::<usize>();
            let own = i[first..first + parts[k].indices].as_chunks::<3>().0;
            let under = |t: &&[u16; 3]| {
                [6, 16].map(|j| actor.joints[j]).iter().any(|&up| {
                    let p = Vec3::from(scan[t[0] as usize].pos);
                    p.y < up.y - 0.03 && p.distance(up) < 0.20
                })
            };
            let under: Vec<_> = own.iter().filter(under).collect();
            // The cloth that faces the body, in square metres at the worst moment.
            let turned = |v: &[SkinVertex], m: &Motion| {
                let folded = |f: u8| {
                    let time = f32::from(f) * 0.37;
                    let (travel, clock) = (time * 2., time);
                    let show = Performance {
                        clock,
                        ..Default::default()
                    };
                    let bones = cast.sample(id, &Motion { travel, ..*m }, time, show).bones;
                    let put = |k: u16| {
                        let v = &v[k as usize];
                        let bone = (v.joints.iter().zip(v.weights))
                            .fold(Mat4::ZERO, |all, (&j, w)| all + bones[j as usize] * w);
                        let normal = bone.transform_vector3(v.normal.into());
                        (bone.transform_point3(v.pos.into()), normal)
                    };
                    let area = |t: &&[u16; 3]| {
                        let [a, b, c] = t.map(put);
                        let face = (b.0 - a.0).cross(c.0 - a.0);
                        let inside = face.dot(a.1 + b.1 + c.1) < 0.;
                        if inside { face.length() / 2. } else { 0. }
                    };
                    under.iter().map(area).sum::<f32>()
                };
                (0..12).map(folded).fold(0., f32::max)
            };
            for (name, m) in [("rest", rest), ("duet", duet), ("run", run)] {
                let (before, after) = (turned(&scan, &m), turned(&v, &m));
                println!("suit {id}, {name}: {before} of the scan, {after} now");
                assert!(
                    after < 0.5 * before,
                    "suit {id}, {name}: {after} m2 inside out, {before} in the scan"
                );
            }
        }
    }
}
