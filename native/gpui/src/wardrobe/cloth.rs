//! Where a suit creases. Each vertex near a bend learns which joint folds it,
//! how far along the limb it lies and whether it faces the crook. The shader
//! turns that into folds that deepen as the joint closes.
use super::{Part, SkinVertex, smooth};
use glam::Vec3;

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
