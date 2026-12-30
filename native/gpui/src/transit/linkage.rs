//! Joints carried by other joints. Every pivot, axis and slide is authored in
//! one shared rest frame. Poses compose from the root, so a hinge stays on the
//! same point of its parent at every instant, whatever moves either of them.
use super::{Joint, Spec, aisle};
use glam::{Mat4, Quat, Vec3};

/// Furthest any linked part may get from the body, before the motion's scale.
const REACH: f32 = 16.;
/// Subdivisions of the longest path when measuring a servo stroke.
const STEPS: f32 = 512.;

impl Joint {
    fn scales(&self) -> (f32, f32) {
        let pulse = self.pulse.abs();
        (self.stowed.unwrap_or(1.).min(1. - pulse), 1. + pulse)
    }
}

/// Parents come first, which rules out loops and missing joints together.
pub(super) fn validate(joints: &[Joint]) -> Result<(), &'static str> {
    let mut scales: Vec<(f32, f32)> = Vec::with_capacity(joints.len());
    for joint in joints {
        let (mut lo, mut hi) = joint.scales();
        if let Some(parent) = joint.parent {
            let Some(&(a, b)) = scales.get(parent) else {
                return Err("A parent must be an earlier joint of the same motion.");
            };
            if joints[parent].flex > 0. {
                return Err("A flexing joint cannot carry another. Put flex on the last link.");
            }
            lo *= a;
            hi *= b;
            if lo < 0.0199 || hi > 1.801 {
                return Err(
                    "Linked stowed and pulse scales multiply. Keep the product from .02 to 1.8.",
                );
            }
        }
        scales.push((lo, hi));
    }
    Ok(())
}

/// Pose of a joint in the body frame. `local` gives one joint's own motion.
pub(super) fn matrix(joints: &[Joint], i: usize, local: &impl Fn(usize) -> Mat4) -> Mat4 {
    let own = local(i);
    joints[i]
        .parent
        .map_or(own, |p| matrix(joints, p, local) * own)
}

struct Link {
    joint: usize,
    /// Greatest distance of the carried part from this pivot at rest.
    reach: f32,
    /// Metres a point can travel per unit of this joint's own wave.
    rate: f32,
}

/// From the part's own joint to the root. Triangle inequalities only, so
/// this holds for independent phases as well as one shared stroke.
fn links(joints: &[Joint], leaf: usize, center: Vec3, half: Vec3) -> Vec<Link> {
    let pivot = |i: usize| Vec3::from(joints[i].pivot);
    let mut reach = aisle::corners(center, half)
        .map(|p| p.distance(pivot(leaf)))
        .fold(0., f32::max);
    let mut out: Vec<Link> = Vec::new();
    let mut next = Some(leaf);
    while let Some(i) = next {
        let j = &joints[i];
        let (_, scale) = j.scales();
        let slide = Vec3::from(j.slide).length();
        let growth = j.stowed.map_or(j.pulse.abs(), |k| (1. + j.pulse - k).abs());
        for link in &mut out {
            link.rate *= scale;
        }
        let rate = (j.swing.abs().to_radians() * scale + growth) * reach + slide;
        reach = scale * reach + slide;
        out.push(Link {
            joint: i,
            reach,
            rate,
        });
        if let Some(parent) = j.parent {
            reach += pivot(i).distance(pivot(parent));
        }
        next = j.parent;
    }
    out
}

pub(super) fn within_reach(joints: &[Joint], i: usize, center: Vec3, half: Vec3) -> bool {
    joints[i].parent.is_none()
        || links(joints, i, center, half)
            .last()
            .is_some_and(|root| Vec3::from(joints[root.joint].pivot).length() + root.reach <= REACH)
}

/// Bounds of a linked part over one servo stroke. Links share the stroke, so
/// treating them as independent would reserve far more floor than a folding
/// screen uses. Split until no point can travel past the padding in between.
pub(super) fn stroke_bounds(
    spec: &Spec,
    leaf: usize,
    center: Vec3,
    half: Vec3,
    yaw: Quat,
) -> Option<(Vec3, Vec3)> {
    let joints = &spec.joints;
    spec.pose?;
    joints[leaf].parent?;
    let links = links(joints, leaf, center, half);
    if links
        .iter()
        .any(|l| joints[l.joint].spin != 0. || joints[l.joint].roll.is_some())
    {
        return None;
    }
    let turn = Mat4::from_quat(yaw);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut include = |u: f32| {
        let pose = turn * matrix(joints, leaf, &|j| joints[j].matrix(0., 0., Some(u)));
        for p in aisle::corners(center, half) {
            let p = pose.transform_point3(p);
            lo = lo.min(p);
            hi = hi.max(p);
        }
    };
    let step = (links.iter().map(|l| l.rate).sum::<f32>() / STEPS).max(0.005);
    let mut pad = 0_f32;
    let mut a = 0_f32;
    let mut ends = vec![1_f32];
    include(a);
    while let Some(&b) = ends.last() {
        // Each easing is monotone, so its end values give the whole travel.
        let path: f32 = links
            .iter()
            .map(|l| l.rate * (joints[l.joint].eased(b) - joints[l.joint].eased(a)).abs())
            .sum();
        if path > step && b - a > 1e-5 {
            ends.push((a + b) * 0.5);
            continue;
        }
        include(b);
        pad = pad.max(path * 0.5);
        a = b;
        ends.pop();
    }
    Some((lo - pad, hi + pad))
}

/// Carry the bounds of a part's own motion through its parents when their
/// phases are independent. The reach keeps repeated boxing from growing.
pub(super) fn carried_bounds(
    spec: &Spec,
    leaf: usize,
    center: Vec3,
    half: Vec3,
    yaw: Quat,
    (mut lo, mut hi): (Vec3, Vec3),
) -> (Vec3, Vec3) {
    let joints = &spec.joints;
    if joints[leaf].parent.is_none() {
        return (lo, hi);
    }
    for link in links(joints, leaf, center, half).iter().skip(1) {
        let j = &joints[link.joint];
        let mut a = Vec3::splat(f32::INFINITY);
        let mut b = -a;
        for p in aisle::corners((lo + hi) * 0.5, (hi - lo) * 0.5) {
            let (l, h) = aisle::swept_point(j, spec.pose.is_some(), yaw, p);
            a = a.min(l);
            b = b.max(h);
        }
        let pivot = yaw * Vec3::from(j.pivot);
        lo = a.max(pivot - link.reach);
        hi = b.min(pivot + link.reach);
    }
    (lo, hi)
}

#[cfg(test)]
mod tests;
