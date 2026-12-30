//! Joints carried by other joints. Every pivot, axis and slide is authored in
//! one shared rest frame. Poses compose from the root, so a hinge stays on the
//! same point of its parent at every instant, whatever moves either of them.
use super::{Joint, Mesh, Spec, aisle};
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
#[cfg(test)]
pub(super) fn matrix(joints: &[Joint], i: usize, local: &impl Fn(usize) -> Mat4) -> Mat4 {
    let own = local(i);
    joints[i]
        .parent
        .map_or(own, |p| matrix(joints, p, local) * own)
}

/// Poses of all joints in the body frame in one parent-first pass.
pub(super) fn poses(joints: &[Joint], out: &mut [Mat4], mut local: impl FnMut(usize) -> Mat4) {
    debug_assert_eq!(joints.len(), out.len());
    for (i, joint) in joints.iter().enumerate() {
        let own = local(i);
        out[i] = joint.parent.map_or(own, |p| {
            debug_assert!(p < i);
            out[p] * own
        });
    }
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
fn links_into(joints: &[Joint], leaf: usize, center: Vec3, half: Vec3, out: &mut Vec<Link>) {
    out.clear();
    let pivot = |i: usize| Vec3::from(joints[i].pivot);
    let mut reach = ((center - pivot(leaf)).abs() + half).length();
    let mut next = Some(leaf);
    while let Some(i) = next {
        let j = &joints[i];
        let (_, scale) = j.scales();
        let slide = Vec3::from(j.slide).length();
        let growth = j.stowed.map_or(j.pulse.abs(), |k| (1. + j.pulse - k).abs());
        for link in out.iter_mut() {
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
}

pub(super) fn within_reach(joints: &[Joint], i: usize, center: Vec3, half: Vec3) -> bool {
    if joints[i].parent.is_none() {
        return true;
    }
    let pivot = |k: usize| Vec3::from(joints[k].pivot);
    let mut reach = ((center - pivot(i)).abs() + half).length();
    let mut cur = i;
    loop {
        let j = &joints[cur];
        let (_, scale) = j.scales();
        reach = scale * reach + Vec3::from(j.slide).length();
        if let Some(parent) = j.parent {
            reach += pivot(cur).distance(pivot(parent));
            cur = parent;
        } else {
            return pivot(cur).length() + reach <= REACH;
        }
    }
}

#[inline]
fn transform_aabb(pose: Mat4, center: Vec3, half: Vec3) -> (Vec3, Vec3) {
    let c = pose.transform_point3(center);
    let e = pose.x_axis.truncate().abs() * half.x
        + pose.y_axis.truncate().abs() * half.y
        + pose.z_axis.truncate().abs() * half.z;
    (c - e, c + e)
}

struct StrokeTarget {
    slot: usize,
    leaf: usize,
    center: Vec3,
    half: Vec3,
    step: f32,
    links: std::ops::Range<usize>,
    lo: Vec3,
    hi: Vec3,
    pad: f32,
}

struct JointCache {
    axis: Vec3,
    dynamic: bool,
    local_eased: f32,
    local_pose: Mat4,
    world_u: f32,
    world_pose: Mat4,
    world_gen: u32,
    parent_gen: u32,
    delta_e: f32,
    delta_stamp: u32,
}

struct StrokeSolver<'a> {
    joints: &'a [Joint],
    turn: Mat4,
    flat_links: Vec<(usize, f32)>,
    targets: Vec<StrokeTarget>,
    active: Vec<usize>,
    cache: Vec<JointCache>,
    stamp: u32,
}

impl StrokeSolver<'_> {
    fn world_pose_at(&mut self, j: usize, u: f32) -> (Mat4, u32) {
        if self.cache[j].world_u == u {
            return (self.cache[j].world_pose, self.cache[j].world_gen);
        }
        let joint = &self.joints[j];
        let c = &mut self.cache[j];
        let first = c.world_gen == 0;
        let local_changed = if c.dynamic || first {
            let e = joint.eased(u);
            if c.local_eased != e {
                c.local_eased = e;
                c.local_pose = joint.stroke_matrix(e, c.axis);
                true
            } else {
                first
            }
        } else {
            false
        };
        let local = c.local_pose;
        let parent = joint.parent.map(|p| self.world_pose_at(p, u));
        let c = &mut self.cache[j];
        match parent {
            Some((p_pose, p_gen)) if local_changed || c.parent_gen != p_gen => {
                c.world_pose = p_pose * local;
                c.parent_gen = p_gen;
                c.world_gen += 1;
            }
            None if local_changed => {
                c.world_pose = self.turn * local;
                c.world_gen += 1;
            }
            _ => {}
        }
        c.world_u = u;
        (c.world_pose, c.world_gen)
    }

    fn subdivide(&mut self, a: f32, b: f32, start: usize, end: usize) {
        let refine_start = self.active.len();
        self.stamp += 1;
        let can_split = b - a > 1e-5;
        for pos in start..end {
            let ti = self.active[pos];
            let (links, step, leaf, center, half) = {
                let t = &self.targets[ti];
                (t.links.clone(), t.step, t.leaf, t.center, t.half)
            };
            let mut path = 0_f32;
            for &(j, rate) in &self.flat_links[links] {
                let c = &mut self.cache[j];
                if c.delta_stamp != self.stamp {
                    c.delta_stamp = self.stamp;
                    let eb = self.joints[j].eased(b);
                    c.delta_e = (eb - self.joints[j].eased(a)).abs();
                }
                path += rate * c.delta_e;
            }
            if can_split && path > step {
                self.active.push(ti);
            } else if path > 0. {
                let (pose, _) = self.world_pose_at(leaf, b);
                let (a_lo, a_hi) = transform_aabb(pose, center, half);
                let t = &mut self.targets[ti];
                t.lo = t.lo.min(a_lo);
                t.hi = t.hi.max(a_hi);
                t.pad = t.pad.max(path * 0.5);
            }
        }
        let refine_end = self.active.len();
        if refine_start < refine_end {
            let m = (a + b) * 0.5;
            self.subdivide(a, m, refine_start, refine_end);
            self.subdivide(m, b, refine_start, refine_end);
            self.active.truncate(refine_start);
        }
    }
}

/// Bounds of linked parts over one shared servo stroke. Each target refines an
/// interval only for its own travel so idle branches drop out while shared
/// ancestors reuse cached poses at common sample points.
fn solve_strokes(
    spec: &Spec,
    yaw: Quat,
    items: impl IntoIterator<Item = (usize, usize, Vec3, Vec3)>,
    mut emit: impl FnMut(usize, (Vec3, Vec3)),
) {
    if spec.pose.is_none() || spec.joints.is_empty() {
        return;
    }
    let joints = &spec.joints;
    let mut scratch = Vec::with_capacity(joints.len());
    let mut flat_links = Vec::new();
    let mut targets = Vec::new();
    for (slot, leaf, center, half) in items {
        if joints[leaf].parent.is_none() {
            continue;
        }
        links_into(joints, leaf, center, half, &mut scratch);
        if scratch
            .iter()
            .any(|l| joints[l.joint].spin != 0. || joints[l.joint].roll.is_some())
        {
            continue;
        }
        let start = flat_links.len();
        let mut total_rate = 0_f32;
        for l in &scratch {
            total_rate += l.rate;
            if l.rate > 0. {
                flat_links.push((l.joint, l.rate));
            }
        }
        targets.push(StrokeTarget {
            slot,
            leaf,
            center,
            half,
            step: (total_rate / STEPS).max(0.005),
            links: start..flat_links.len(),
            lo: Vec3::splat(f32::INFINITY),
            hi: Vec3::splat(f32::NEG_INFINITY),
            pad: 0.,
        });
    }
    if targets.is_empty() {
        return;
    }
    let count = targets.len();
    let mut active = Vec::with_capacity(count * 4);
    active.extend(0..count);
    let mut solver = StrokeSolver {
        joints,
        turn: Mat4::from_quat(yaw),
        flat_links,
        targets,
        active,
        cache: joints
            .iter()
            .map(|j| JointCache {
                axis: Vec3::from(j.axis).normalize(),
                dynamic: j.swing != 0.
                    || j.slide != [0.; 3]
                    || j.pulse != 0.
                    || j.stowed.is_some(),
                local_eased: f32::NAN,
                local_pose: Mat4::IDENTITY,
                world_u: f32::NAN,
                world_pose: Mat4::IDENTITY,
                world_gen: 0,
                parent_gen: 0,
                delta_e: 0.,
                delta_stamp: 0,
            })
            .collect(),
        stamp: 0,
    };
    for ti in 0..count {
        let (leaf, center, half) = {
            let t = &solver.targets[ti];
            (t.leaf, t.center, t.half)
        };
        let (pose, _) = solver.world_pose_at(leaf, 0.);
        let (a_lo, a_hi) = transform_aabb(pose, center, half);
        solver.targets[ti].lo = a_lo;
        solver.targets[ti].hi = a_hi;
    }
    solver.subdivide(0., 1., 0, count);
    for t in solver.targets {
        emit(t.slot, (t.lo - t.pad, t.hi + t.pad));
    }
}

pub(super) fn stroke_bounds_all(
    spec: &Spec,
    meshes: &[Mesh],
    yaw: Quat,
    out: &mut [Option<(Vec3, Vec3)>],
) {
    solve_strokes(
        spec,
        yaw,
        meshes.iter().enumerate().filter_map(|(idx, m)| {
            let leaf = m.joint?;
            let half = m.half + Vec3::new(0.8, 0., 0.6) * spec.joints[leaf].flex;
            Some((idx, leaf, m.center, half))
        }),
        |idx, bounds| out[idx] = Some(bounds),
    );
}

pub(super) fn stroke_bounds(
    spec: &Spec,
    leaf: usize,
    center: Vec3,
    half: Vec3,
    yaw: Quat,
) -> Option<(Vec3, Vec3)> {
    let mut result = None;
    solve_strokes(spec, yaw, [(0, leaf, center, half)], |_, bounds| {
        result = Some(bounds);
    });
    result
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
    let mut chain = Vec::with_capacity(joints.len());
    links_into(joints, leaf, center, half, &mut chain);
    for link in chain.iter().skip(1) {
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
