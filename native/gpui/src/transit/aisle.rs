//! Plan in the room, not the outer landscape footprint. The pivots remain
//! on the floor. The caller applies the fitted scale and lift once.
use super::{Assembly, Spec, linkage};
use crate::{
    geometry::{Shape, recipe},
    hotel::Hotel,
};
use glam::Vec3;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(super) struct Aisle {
    x: f32,
    bow: f32,
    a: f32,
    b: f32,
    pub(super) scale: f32,
    pub(super) lift: f32,
}

impl Aisle {
    pub(super) fn points(self) -> Vec<[f32; 3]> {
        let Self { x, bow, a, b, .. } = self;
        let mut points = vec![[x, 0., a]];
        if bow > 0. {
            points.push([x + bow, 0., (a + b) * 0.5]);
        }
        points.push([x, 0., b]);
        points
    }
}

struct Lane {
    left: f32,
    right: f32,
    score: f32,
    route: Aisle,
}

// Every automatic aisle crosses the middle of the room. Reserve disjoint
// swept strips so independent shuttle clocks can pass at any relative phase.
pub(super) fn plan(hotel: &Hotel, guides: &[(&Spec, Rc<Assembly>)]) -> Result<Vec<Aisle>, String> {
    if guides.is_empty() {
        return Ok(vec![]);
    }
    let room = survey(hotel);
    let mut fixed = Vec::new();
    let mut flights = Vec::new();
    for (i, (spec, model)) in guides.iter().enumerate() {
        let (lo, hi) = model.swept_bounds(spec);
        let lo = lo * spec.scale;
        let hi = hi * spec.scale;
        let lift = spec.lift
            + if spec.rails {
                crate::guideway::BED * spec.scale
            } else {
                0.
            };
        if lo.y + lift > 0.5 || lift > 1.8 {
            flights.push((i, lo, hi, lift));
        } else {
            fixed.push((i, lanes(&room, lo, hi, lift, spec, false, false)?[0].route));
        }
    }
    let mut layouts = vec![(f32::NEG_INFINITY, 0., fixed)];
    // Start at opposite sides. Additional flyers can take the gap in
    // between without displacing the first pair to one side.
    let count = flights.len();
    for place in (0..count).step_by(2).chain((1..count).step_by(2).rev()) {
        let (i, lo, hi, lift) = flights[place];
        let mut choices = lanes(&room, lo, hi, lift, guides[i].0, true, count > 1)?;
        // Keep only layouts which improve as the right edge advances.
        // The last predecessor that fits is then the highest-scoring one.
        choices.sort_unstable_by(|a, b| a.right.total_cmp(&b.right));
        let mut next = Vec::new();
        let mut best = f32::NEG_INFINITY;
        for lane in choices {
            let n = layouts.partition_point(|(right, _, _)| *right + 0.16 <= lane.left);
            if n == 0 {
                continue;
            }
            let (_, score, routes) = &layouts[n - 1];
            let score = score + lane.score;
            if score > best {
                best = score;
                let mut routes = routes.clone();
                routes.push((i, lane.route));
                next.push((lane.right, score, routes));
            }
        }
        if next.is_empty() {
            return Err(
                "No room to pass in the aisle. Clear a route or supply your own points.".into(),
            );
        }
        layouts = next;
    }
    let mut routes = layouts.pop().unwrap().2;
    routes.sort_unstable_by_key(|r| r.0);
    Ok(routes.into_iter().map(|(_, r)| r).collect())
}

struct Room {
    bounds: Option<[f32; 4]>,
    roof: f32,
    obstacles: Vec<(Vec3, Vec3)>,
    lamps: Vec<Vec3>,
}

fn survey(hotel: &Hotel) -> Room {
    let roof = if hotel.bounds.is_some() { 5.4 } else { 4.84 };
    let mut obstacles: Vec<_> = hotel
        .solids
        .iter()
        .filter(|s| s.above_floor(0.))
        .map(|s| (s.center - s.size * 0.5, s.center + s.size * 0.5))
        .collect();
    // The station clock has no collider. The archive's enlarger and
    // foliage extend above and beyond their walk-blocking boxes.
    for (&shape, draws) in &hotel.room.opaque {
        let Shape::Recipe(
            kind @ ("clock" | "tree" | "mirror" | "enlarger" | "camera"),
            seed,
            g,
            false,
        ) = shape
        else {
            continue;
        };
        let Some(asset) = recipe(kind, seed, g) else {
            continue;
        };
        for draw in draws {
            let mut a = Vec3::splat(f32::INFINITY);
            let mut b = -a;
            for v in asset.parts.iter().flat_map(|p| &p.vertices) {
                let p = draw.transform.transform_point3(v.position.into());
                a = a.min(p);
                b = b.max(p);
            }
            if kind == "clock" {
                b.y = roof; // Include its support rods.
            }
            obstacles.push((a, b));
        }
    }
    // Chandelier bells reach 1.073 m from the centre. Include
    // 15 cm of clearance and respect per-fixture removal.
    let lamps: Vec<_> = hotel
        .fixtures
        .all
        .iter()
        .filter(|f| f.kind == "chandelier" && !f.hidden())
        .map(|f| f.pos)
        .collect();
    Room {
        bounds: hotel.bounds,
        roof,
        obstacles,
        lamps,
    }
}

fn lanes(
    room: &Room,
    lo: Vec3,
    hi: Vec3,
    lift: f32,
    spec: &Spec,
    airborne: bool,
    shared: bool,
) -> Result<Vec<Lane>, String> {
    let bob = spec.bob.abs();
    if !(lo.is_finite()
        && hi.is_finite()
        && lo.cmple(hi).all()
        && lift.is_finite()
        && bob.is_finite())
    {
        return Err("Use finite motion bounds, lift and bob.".into());
    }
    let extent = lo.abs().max(hi.abs());
    // The ballroom aisle ends inside the two flower arches. Even with the
    // ceiling hidden, the garland lights dip as low as Y=4.98 m.
    let [left, far, right, near] = room.bounds.unwrap_or([-4.6, -7., 4.6, 8.]);
    let (cx, cz) = ((left + right) * 0.5, (far + near) * 0.5);
    // The archive enlarger reaches 2.04 m, the platform mirror 2.21.
    let deck = if !airborne {
        0.
    } else if room.bounds.is_some() {
        2.34
    } else {
        2.08
    };
    let obstacles: Vec<_> = room
        .obstacles
        .iter()
        .copied()
        .filter(|(_, b)| b.y + 0.12 >= deck)
        .collect();
    let mut options = vec![];
    // Prefer full size, then the longest passage near the middle. A
    // walking body keeps its scale. Allow its feet to touch the floor.
    for percent in (1..=100).rev() {
        if !airborne && percent < 100 {
            break;
        }
        let scale = percent as f32 / 100.;
        let size_score = 100. * scale.ln();
        let low = deck + bob - lo.y * scale;
        let top = hi.y * scale + bob;
        if low + top > room.roof {
            continue;
        }
        let mut high = f32::NEG_INFINITY;
        for lane in -27..=27 {
            let x = cx + lane as f32 * 0.10;
            for bow in [0., 0.30] {
                if bow > 0. && !airborne {
                    continue;
                }
                // A smooth bow can yaw the whole assembly. Keep the swept
                // circle clear. A straight guide stays aligned with +Z.
                let e = extent * scale;
                let (rx, rz) = if bow > 0. {
                    let r = e.x.hypot(e.z);
                    (r + bow, r)
                } else {
                    (e.x, e.z)
                };
                if x - rx < left + 0.18
                    || x + rx > right - 0.18
                    || (room.bounds.is_some() && (x - cx).abs() + rx > 3.65)
                {
                    continue;
                }
                let cap = room
                    .lamps
                    .iter()
                    .filter(|p| (x - p.x).abs() < rx + 1.22)
                    .fold(room.roof, |y, p| y.min(p.y - 0.13));
                if low + top > cap {
                    continue;
                }
                let y = lift.clamp(low, (cap - top).max(low));
                let mut a = (far + 0.25 + rz).max(cz - 6.0);
                let mut b = (near - 0.25 - rz).min(cz + 5.2);
                for &(p, q) in &obstacles {
                    if x + rx + 0.12 < p.x
                        || x - rx - 0.12 > q.x
                        || y + top + 0.12 < p.y
                        || y + lo.y * scale - bob > q.y + 0.12
                    {
                        continue;
                    }
                    if q.z < cz {
                        a = a.max(q.z + rz + 0.12);
                    } else {
                        b = b.min(p.z - rz - 0.12);
                    }
                }
                if b - a < 4. || a > cz - 1. || b < cz + 1. {
                    continue;
                }
                let score = b - a - (x - cx).abs() * 0.60 - (lift - y).abs() * 1.75 + bow;
                if shared || score > high {
                    if !shared {
                        options.clear();
                        high = score;
                    }
                    let (left, right) = if spec.face && bow > 0. {
                        (x - rz, x + bow + rz)
                    } else {
                        (x + lo.x * scale, x + bow + hi.x * scale)
                    };
                    options.push(Lane {
                        left,
                        right,
                        // Proportional loss of size matters more than a
                        // slightly longer trip or a more central lane.
                        score: score + size_score,
                        route: Aisle {
                            x,
                            a,
                            b,
                            bow,
                            scale,
                            lift: y,
                        },
                    });
                }
            }
        }
        if !shared && !options.is_empty() {
            break;
        }
    }
    if !options.is_empty() {
        return Ok(options);
    }
    Err("No clear aisle. Reduce the bob or size, clear the route or supply your own points.".into())
}

// Range of one point rotated about a unit axis through [-limit,limit].
// Each coordinate is A + B cos(t) + C sin(t). Include the stationary
// angles, so a fast fan can't slip between sampled poses at admission.
fn rotation_bounds(p: Vec3, n: Vec3, limit: f32) -> (Vec3, Vec3) {
    if limit == 0. {
        return (p, p);
    }
    let a = n * n.dot(p);
    let b = p - a;
    let c = n.cross(p);
    if limit >= std::f32::consts::PI {
        let radius = (b * b + c * c).map(f32::sqrt);
        return (a - radius, a + radius);
    }
    let (s, t) = limit.sin_cos();
    let mut lo = a + t * b - s.abs() * c.abs();
    let mut hi = a + t * b + s.abs() * c.abs();
    for j in 0..3 {
        let peak = c[j].atan2(b[j]).abs();
        let radius = b[j].hypot(c[j]);
        if peak <= limit {
            hi[j] = a[j] + radius
        }
        if std::f32::consts::PI - peak <= limit {
            lo[j] = a[j] - radius
        }
    }
    (lo, hi)
}

// Range of one point rotated about a unit axis through [0, signed_angle].
fn rotation_arc(p: Vec3, n: Vec3, signed_angle: f32) -> (Vec3, Vec3) {
    if signed_angle == 0. {
        return (p, p);
    }
    let (n, limit) = if signed_angle < 0. {
        (-n, -signed_angle)
    } else {
        (n, signed_angle)
    };
    let a = n * n.dot(p);
    let b = p - a;
    let c = n.cross(p);
    if limit >= std::f32::consts::TAU {
        let radius = (b * b + c * c).map(f32::sqrt);
        return (a - radius, a + radius);
    }
    let (s, t) = limit.sin_cos();
    let end = a + t * b + s * c;
    let mut lo = p.min(end);
    let mut hi = p.max(end);
    for j in 0..3 {
        let radius = b[j].hypot(c[j]);
        if c[j].atan2(b[j]).rem_euclid(std::f32::consts::TAU) <= limit {
            hi[j] = a[j] + radius;
        }
        if (-c[j]).atan2(-b[j]).rem_euclid(std::f32::consts::TAU) <= limit {
            lo[j] = a[j] - radius;
        }
    }
    (lo, hi)
}

pub(super) fn corners(center: Vec3, half: Vec3) -> impl Iterator<Item = Vec3> {
    (0..8).map(move |i| {
        let sign = |mask| if i & mask == 0 { -1. } else { 1. };
        center + half * Vec3::new(sign(1), sign(2), sign(4))
    })
}

/// Range of one point through a joint's motion relative to its parent. The
/// point and the result are in the yawed rest frame.
pub(super) fn swept_point(j: &super::Joint, posed: bool, yaw: glam::Quat, p: Vec3) -> (Vec3, Vec3) {
    let pivot = yaw * Vec3::from(j.pivot);
    let axis = yaw * Vec3::from(j.axis).normalize();
    let slide = yaw * Vec3::from(j.slide);
    if posed && j.roll.is_none() {
        let (l, h) = if j.spin == 0. {
            rotation_arc(p - pivot, axis, j.swing.to_radians())
        } else {
            rotation_bounds(p - pivot, axis, std::f32::consts::PI)
        };
        let rest = j.stowed.unwrap_or(1.);
        let s0 = rest.min(1. + j.pulse);
        let s1 = rest.max(1. + j.pulse);
        let lo_s = (l * s0).min(l * s1);
        let hi_s = (h * s0).max(h * s1);
        (
            pivot + lo_s + Vec3::ZERO.min(slide),
            pivot + hi_s + Vec3::ZERO.max(slide),
        )
    } else {
        let slide = slide.abs();
        let limit = if j.spin == 0. && j.roll.is_none() {
            j.swing.abs().to_radians()
        } else {
            std::f32::consts::PI
        };
        let (l, h) = rotation_bounds(p - pivot, axis, limit);
        (
            pivot + l - l.abs() * j.pulse.abs() - slide,
            pivot + h + h.abs() * j.pulse.abs() + slide,
        )
    }
}

#[inline]
fn f32_key(v: f32) -> u32 {
    (v + 0.).to_bits()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct JointKey {
    parent: Option<usize>,
    during: Option<[u32; 2]>,
    stowed: Option<u32>,
    pivot: [u32; 3],
    axis: [u32; 3],
    spin: u32,
    roll: Option<u32>,
    swing: u32,
    slide: [u32; 3],
    flex: u32,
    pulse: u32,
}

impl JointKey {
    fn from_joint(j: &super::Joint) -> Self {
        let super::Joint {
            parts: _,
            parent,
            mounted: _,
            local: _,
            during,
            stowed,
            pivot,
            axis,
            spin,
            roll,
            swing,
            slide,
            frequency: _,
            phase: _,
            flex,
            pulse,
            solid: _,
        } = j;
        Self {
            parent: *parent,
            during: during.map(|[a, b]| [f32_key(a), f32_key(b)]),
            stowed: stowed.map(f32_key),
            pivot: pivot.map(f32_key),
            axis: axis.map(f32_key),
            spin: f32_key(*spin),
            roll: roll.map(f32_key),
            swing: f32_key(*swing),
            slide: slide.map(f32_key),
            flex: f32_key(*flex),
            pulse: f32_key(*pulse),
        }
    }
}

/// Cached per-mesh swept bounds (before whole-body `spec.spin`).
pub(super) struct SweptCache {
    yaw: u32,
    posed: bool,
    joints: Vec<JointKey>,
    per_mesh: Vec<(Vec3, Vec3)>,
}

impl SweptCache {
    fn build(spec: &super::Spec, meshes: &[super::Mesh]) -> Self {
        let yaw = glam::Quat::from_rotation_y(spec.yaw.to_radians());
        let mut strokes = vec![None; meshes.len()];
        linkage::stroke_bounds_all(spec, meshes, yaw, &mut strokes);
        let per_mesh = meshes
            .iter()
            .zip(strokes)
            .map(|(mesh, stroke)| stroke.unwrap_or_else(|| swept_mesh_non_stroke(spec, mesh, yaw)))
            .collect();
        Self {
            yaw: f32_key(spec.yaw),
            posed: spec.pose.is_some(),
            joints: spec.joints.iter().map(JointKey::from_joint).collect(),
            per_mesh,
        }
    }

    fn matches(&self, spec: &super::Spec) -> bool {
        self.yaw == f32_key(spec.yaw)
            && self.posed == spec.pose.is_some()
            && self.joints.len() == spec.joints.len()
            && self
                .joints
                .iter()
                .zip(&spec.joints)
                .all(|(k, j)| *k == JointKey::from_joint(j))
    }
}

fn apply_spin(spin: f32, mut lo: Vec3, mut hi: Vec3) -> (Vec3, Vec3) {
    if spin != 0. {
        let extent = lo.abs().max(hi.abs());
        let r = extent.x.hypot(extent.z);
        lo.x = -r;
        lo.z = -r;
        hi.x = r;
        hi.z = r;
    }
    (lo, hi)
}

fn swept_mesh_non_stroke(spec: &super::Spec, mesh: &super::Mesh, yaw: glam::Quat) -> (Vec3, Vec3) {
    let joint = mesh.joint.map(|i| &spec.joints[i]);
    let half = mesh.half + Vec3::new(0.8, 0., 0.6) * joint.map_or(0., |j| j.flex);
    let mut a = Vec3::splat(f32::INFINITY);
    let mut b = -a;
    let mut include = |p: Vec3| {
        let (l, h) = joint.map_or((p, p), |j| swept_point(j, spec.pose.is_some(), yaw, p));
        a = a.min(l);
        b = b.max(h);
    };
    if joint.is_some_and(|j| j.roll.is_some()) {
        // Sweeping the corners of a wheel's box would lift its
        // tread above the aisle. Sweep the mesh around its axle.
        for v in mesh.model.parts.iter().flat_map(|p| &p.vertices) {
            include(yaw * Vec3::from(v.position));
        }
    } else {
        for p in corners(mesh.center, half) {
            include(yaw * p);
        }
    }
    if let Some(i) = mesh.joint {
        (a, b) = linkage::carried_bounds(spec, i, mesh.center, half, yaw, (a, b));
    }
    (a, b)
}

impl super::Assembly {
    pub(super) fn swept_bounds(&self, spec: &super::Spec) -> (Vec3, Vec3) {
        self.swept_meshes(spec, &self.meshes)
    }

    pub(super) fn swept_meshes(&self, spec: &super::Spec, meshes: &[super::Mesh]) -> (Vec3, Vec3) {
        if let super::Body::Wire(wire) = &spec.body {
            let yaw = glam::Quat::from_rotation_y(spec.yaw.to_radians());
            let radius = self.extent - wire.center().abs();
            return apply_spin(
                spec.spin,
                yaw * wire.center() - radius,
                yaw * wire.center() + radius,
            );
        }
        if meshes.is_empty() {
            return apply_spin(
                spec.spin,
                Vec3::splat(f32::INFINITY),
                Vec3::splat(f32::NEG_INFINITY),
            );
        }
        let mut slot = self.swept.borrow_mut();
        if slot.as_ref().is_none_or(|c| !c.matches(spec)) {
            *slot = Some(SweptCache::build(spec, &self.meshes));
        }
        let cache = slot.as_ref().unwrap();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        if std::ptr::eq(meshes.as_ptr(), self.meshes.as_ptr()) && meshes.len() == self.meshes.len()
        {
            for &(a, b) in &cache.per_mesh {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        } else {
            for mesh in meshes {
                let (a, b) = self
                    .meshes
                    .iter()
                    .position(|m| m.id == mesh.id)
                    .map(|i| cache.per_mesh[i])
                    .unwrap_or_else(|| {
                        let yaw = glam::Quat::from_rotation_y(spec.yaw.to_radians());
                        let half = mesh.half
                            + Vec3::new(0.8, 0., 0.6) * mesh.joint.map_or(0., |i| spec.joints[i].flex);
                        mesh.joint
                            .and_then(|i| linkage::stroke_bounds(spec, i, mesh.center, half, yaw))
                            .unwrap_or_else(|| swept_mesh_non_stroke(spec, mesh, yaw))
                    });
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        apply_spin(spec.spin, lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_corners_never_exceed_the_envelope() {
        let p = Vec3::new(-1.5, 0.43, 4.);
        for axis in [Vec3::Y, Vec3::Z, Vec3::new(1., 2., -3.).normalize()] {
            for a in [0., 0.6, 2.1, 3., 4.9, std::f32::consts::TAU] {
                let (lo, hi) = rotation_bounds(p, axis, a);
                for k in -300..=300 {
                    let q = glam::Quat::from_axis_angle(axis, a * k as f32 / 300.) * p;
                    assert!(q.cmpge(lo - 1e-5).all() && q.cmple(hi + 1e-5).all());
                }
            }
        }
    }
}
