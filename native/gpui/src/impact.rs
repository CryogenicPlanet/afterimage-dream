//! Contacts between an upright character and the solid boxes of a moving asset.
use glam::{Mat3, Mat4, Vec3, vec3};

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// First contact on the original tick, in [0, 1].
    pub time: f32,
    /// Outward world-space normal there.
    pub normal: Vec3,
    /// Corrected feet at tick end, including slide and push by the obstacle.
    pub outside: Vec3,
}

// Keep this step height in sync with outdoor traversal.
const STEP: f32 = 0.24;
const EPS: f32 = 0.00001;
const SKIN: f32 = 0.0001;

fn parts(&[x, y, z, w, h, d]: &[f32; 6]) -> Option<(Vec3, Vec3)> {
    let center = vec3(x, y, z);
    let half = vec3(w, h, d) * 0.5;
    (center.is_finite() && half.is_finite() && half.min_element() > 0.).then_some((center, half))
}

/// Ground-level slice of a posed box. Cache the transform while testing
/// many potential steps in one edit. Use the sweep's own separating axes,
/// so a rotated arch keeps its opening and a low sill stays traversable.
pub(crate) struct Footprint {
    center: Vec3,
    axes: Mat3,
    extent: Vec3,
}
impl Footprint {
    pub(crate) fn near(
        pose: Mat4,
        b: &[f32; 6],
        origin: Vec3,
        radius: f32,
        height: f32,
    ) -> Option<Self> {
        let (local, half) = parts(b)?;
        let axes = Mat3::from_mat4(pose) * Mat3::from_diagonal(half);
        let extent =
            axes.x_axis.abs() + axes.y_axis.abs() + axes.z_axis.abs() + vec3(radius, 0., radius);
        let center = pose.transform_point3(local);
        let d = center - origin;
        (d.y + extent.y > STEP + EPS
            && d.y - extent.y < height
            && d.x.abs() <= extent.x + 2.
            && d.z.abs() <= extent.z + 2.)
            .then_some(Self {
                center,
                axes,
                extent,
            })
    }
    pub(crate) fn blocks(&self, feet: Vec3, radius: f32, height: f32) -> bool {
        let d = feet + Vec3::Y * (height * 0.5) - self.center;
        d.x.abs() <= self.extent.x
            && d.z.abs() <= self.extent.z
            && cast(self.axes, self.axes, d, d, radius, height * 0.5).is_some()
    }
}

#[derive(Clone, Copy)]
struct Contact {
    time: f32,
    normal: Vec3,
    push: Vec3,
}

// Relative character centres and the three world-space box half-edges at each
// endpoint. Clip the tick to the times when the projections overlap on every
// separating axis. This is continuous for translation, including thin boxes.
fn cast(a: Mat3, b: Mat3, p: Vec3, q: Vec3, radius: f32, half_height: f32) -> Option<Contact> {
    let (at, bt) = (a.transpose(), b.transpose());
    let mut exit = 1_f32;
    let mut enter: Option<Contact> = None;
    let mut nearest = f32::NEG_INFINITY;
    let mut overlap = None;
    // A grounded actor spawned inside a resting vehicle must leave sideways.
    // Keep vertical recovery for falling, head contact or a moving lift.
    let level = (p.y - q.y).abs() < EPS
        && p.y - half_height + a.row(1).abs().element_sum() >= -STEP
        && a.y_axis.x == 0.
        && a.y_axis.z == 0.
        && b.y_axis.x == 0.
        && b.y_axis.z == 0.;
    let body = |n: Vec3| radius * (n.x * n.x + n.z * n.z).sqrt() + half_height * n.y.abs();
    let mut axis = |start_axis: Vec3, end_axis: Vec3| -> Option<()> {
        let Some(n) = start_axis.try_normalize() else {
            return Some(());
        };
        let m = if start_axis == end_axis {
            n
        } else {
            let Some(m) = end_axis.try_normalize() else {
                return Some(());
            };
            if n.dot(m) < 0. { -m } else { m }
        };
        let e = (at * n).abs().element_sum() + body(n);
        let f = (bt * m).abs().element_sum() + body(m);
        let (x, y) = (p.dot(n), q.dot(m));
        for (start, end, sign) in [(x - e, y - f, 1.), (-x - e, -y - f, -1.)] {
            if start >= -EPS && end >= -EPS {
                return None; // Separated throughout, including tangential slides.
            }
            let contact = |time| Contact {
                time,
                normal: n.lerp(m, time).normalize_or(n) * sign,
                push: m * ((SKIN - end).max(0.) * sign),
            };
            if start >= 0. {
                let time = start / (start - end);
                if enter.is_none_or(|hit| time > hit.time) {
                    enter = Some(contact(time));
                }
            } else {
                if end >= 0. {
                    exit = exit.min(start / (start - end));
                }
                if start > nearest && (!level || n.y.abs() < 0.5) {
                    nearest = start;
                    overlap = (end < -EPS).then(|| contact(0.));
                }
            }
        }
        if enter.is_some_and(|hit| hit.time >= exit) {
            None
        } else {
            Some(())
        }
    };
    axis(Vec3::Y, Vec3::Y)?;
    // Follow each plane with the box. Holding its normal fixed would inflate
    // the swept shape by the length of the rotating vehicle at mid-step.
    let pairs = [
        (a.x_axis, b.x_axis),
        (a.y_axis, b.y_axis),
        (a.z_axis, b.z_axis),
    ];
    for (u, v) in pairs {
        axis(u, v)?;
        axis(u.cross(Vec3::Y), v.cross(Vec3::Y))?;
    }
    // Sample the curved rim with 64 tangent planes. Also test each rim
    // tangent crossed with a tilted box edge. Upright boxes need only the rim.
    let mut n = Vec3::X;
    for _ in 0..32 {
        axis(n, n)?;
        for (u, v) in pairs {
            if u.y != 0. && (u.x != 0. || u.z != 0.) {
                axis(n * u.y - Vec3::Y * n.dot(u), n * v.y - Vec3::Y * n.dot(v))?;
            }
        }
        // Rotate one sixty-fourth turn. Each axis tests both signs.
        n = n * 0.9951847 + vec3(-n.z, 0., n.x) * 0.09801714;
    }
    enter.or(overlap)
}

/// Resolve one tick against a rigid asset. Boxes hold local centre and full
/// dimensions. Supply any desired platform carry as part of the target.
pub fn sweep(
    from: Mat4,
    to: Mat4,
    boxes: &[[f32; 6]],
    feet: Vec3,
    target: Vec3,
    radius: f32,
    height: f32,
) -> Option<Hit> {
    if !from.is_finite()
        || !to.is_finite()
        || !feet.is_finite()
        || !target.is_finite()
        || !radius.is_finite()
        || radius <= 0.
        || !height.is_finite()
        || height <= 0.
        || from.determinant() <= 0.
        || to.determinant() <= 0.
    {
        return None;
    }

    // Subdivide by the arc travelled at the outermost corner, independently
    // of translation speed. Interpolate orientation along the shorter arc.
    let (s0, r0, t0) = from.to_scale_rotation_translation();
    let (s1, r1, t1) = to.to_scale_rotation_translation();
    let reach = boxes
        .iter()
        .filter_map(parts)
        .map(|(c, h)| (c.abs() + h).length_squared())
        .fold(0., f32::max)
        .sqrt()
        * s0.max(s1).max_element();
    let middle = 0.5 * height;
    let up = Vec3::Y * middle;
    let start = feet + up - t0;
    let delta = target + up - t1 - start;
    let closest = start
        + delta * (-start.dot(delta) / delta.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
    if closest.length_squared() > (reach + radius.hypot(middle)).powi(2) {
        return None;
    }
    let angle = r0.angle_between(r1);
    let steps = (reach * angle / (radius * 0.25))
        .max((delta.length() * angle / (radius * 0.01)).sqrt())
        .ceil()
        .clamp(1., 128.) as u32;
    let mut first = None;
    let mut correction = Vec3::ZERO;
    let mut prev = from;
    let mut p = feet;
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        let now = if step == steps {
            to
        } else {
            Mat4::from_scale_rotation_translation(s0.lerp(s1, t), r0.slerp(r1, t), t0.lerp(t1, t))
        };
        let mut q = feet.lerp(target, t) + correction;
        // Recast after sliding to handle adjacent solids of the same asset.
        for pass in 0..4 {
            let mut best: Option<Contact> = None;
            for (center, half) in boxes.iter().filter_map(parts) {
                let size = Mat3::from_diagonal(half);
                let a = Mat3::from_mat4(prev) * size;
                let b = Mat3::from_mat4(now) * size;
                let x = p + up - prev.transform_point3(center);
                let y = q + up - now.transform_point3(center);
                let Some(hit) = cast(a, b, x, y, radius, middle) else {
                    continue;
                };
                // Shallow thresholds can be stepped onto via support().
                let top = |m: Mat3, v: Vec3| m.row(1).abs().element_sum() + middle - v.y;
                if hit.normal.y.abs() < 0.5
                    && top(b, y) <= STEP + EPS
                    && top(a, x) + hit.time * (top(b, y) - top(a, x)) <= STEP + EPS
                {
                    continue;
                }
                if best.is_none_or(|prior| hit.time < prior.time) {
                    best = Some(hit);
                }
            }
            let Some(hit) = best else { break };
            first.get_or_insert(((step as f32 - 1. + hit.time) / steps as f32, hit.normal));
            let mut push = hit.push;
            if pass == 3 {
                // Deep starts in overlapping solids can bounce between their
                // internal faces. Clear their combined span on this axis.
                let escape = |at: Vec3, n: Vec3| {
                    let axis = Mat3::from_mat4(now).transpose() * n;
                    let origin = (now.w_axis.truncate() - at - up).dot(n);
                    let pad = SKIN + radius * n.x.hypot(n.z) + middle * n.y.abs();
                    let (mut lo, mut hi) = (0_f32, 0_f32);
                    for (center, half) in boxes.iter().filter_map(parts) {
                        let c = origin + axis.dot(center);
                        let h = axis.abs().dot(half) + pad;
                        lo = lo.min(c - h);
                        hi = hi.max(c + h);
                    }
                    n * if -lo < hi { lo } else { hi }
                };
                let n = push.normalize_or(hit.normal);
                push = escape(q, n);
                // At rest a series of overlapping noses can keep pushing
                // someone along the train. Check the shorter way out
                // sideways from their original position as well.
                if from == to && feet == target && n.y.abs() < EPS {
                    let side = escape(feet, n.cross(Vec3::Y));
                    let forward = q + push - feet;
                    let offset = if side.length_squared() < forward.length_squared() {
                        side
                    } else {
                        forward
                    };
                    push = feet + offset - q;
                    first = Some((0., offset.normalize_or(hit.normal)));
                }
            }
            correction += push;
            q += push;
        }
        prev = now;
        p = q;
    }
    let (time, normal) = first?;
    p.is_finite().then_some(Hit {
        time,
        normal,
        outside: p,
    })
}

/// Highest surface under the footprint, including a step of up to 24 cm.
/// Cast from above each box so a high roof cannot hide a lower floor.
pub fn support(pose: Mat4, boxes: &[[f32; 6]], feet: Vec3, radius: f32) -> Option<f32> {
    if !pose.is_finite()
        || pose.determinant() <= 0.
        || !feet.is_finite()
        || !radius.is_finite()
        || radius < 0.
    {
        return None;
    }
    boxes
        .iter()
        .filter_map(parts)
        .filter_map(|(center, half)| {
            let a = Mat3::from_mat4(pose) * Mat3::from_diagonal(half);
            let c = pose.transform_point3(center);
            let y = a.row(1).abs().element_sum() + 1.;
            let p = vec3(feet.x - c.x, y, feet.z - c.z);
            let hit = cast(a, a, p, p - Vec3::Y * (2. * y), radius, 0.)?;
            let top = c.y + y * (1. - 2. * hit.time);
            (top <= feet.y + STEP + EPS).then_some(top)
        })
        .max_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STILL: Mat4 = Mat4::IDENTITY;
    const BODY: [[f32; 6]; 1] = [[0., 1., 0., 2., 2., 4.]];
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.001, "{a} != {b}");
    }

    #[test]
    fn stop_at_the_face_and_keep_tangential_motion() {
        let hit = sweep(
            STILL,
            STILL,
            &BODY,
            vec3(-3., 0., -1.),
            vec3(2., 0., 1.),
            0.25,
            1.8,
        )
        .unwrap();
        near(hit.time, 0.35);
        assert_eq!(hit.normal, -Vec3::X);
        near(hit.outside.x, -1.25);
        near(hit.outside.y, 0.);
        near(hit.outside.z, 1.);
        for end in [vec3(-2., 0., 0.), vec3(-1.25, 0., 4.)] {
            assert!(sweep(STILL, STILL, &BODY, vec3(-1.25, 0., 0.), end, 0.25, 1.8).is_none());
        }
    }

    #[test]
    fn fast_crossing_pushes_to_the_leading_face() {
        let start = Mat4::from_translation(-Vec3::Z * 100.);
        let end = Mat4::from_translation(Vec3::Z * 100.);
        let hit = sweep(
            start,
            end,
            &[[0., 1., 0., 3., 2., 0.02]],
            Vec3::ZERO,
            Vec3::ZERO,
            0.22,
            1.78,
        )
        .unwrap();
        near(hit.time, (100. - 0.23) / 200.);
        assert_eq!(hit.normal, Vec3::Z);
        near(hit.outside.z, 100.23);
        near(hit.outside.y, 0.);
    }

    #[test]
    fn footprint_rounds_the_corners() {
        let p = vec3(1.18, 0., 2.18);
        assert!(sweep(STILL, STILL, &BODY, p, p, 0.25, 1.8).is_none());
        assert!(support(STILL, &BODY, p + Vec3::Y * 2., 0.25).is_none());
        let hit = sweep(
            STILL,
            STILL,
            &BODY,
            vec3(2., 0., 3.),
            vec3(1., 0., 2.),
            0.25,
            1.8,
        )
        .unwrap();
        near(hit.normal.dot(vec3(1., 0., 1.).normalize()), 1.);
        near(hit.outside.x, 1. + 0.25 / 2f32.sqrt());
    }

    #[test]
    fn support_obeys_step_height_and_uses_the_highest_solid() {
        let steps = [
            [0., 0.1, 0., 2., 0.2, 4.],
            [0., 0.12, 0., 2., 0.24, 4.],
            [0., 0.13, 0., 2., 0.26, 4.],
        ];
        near(support(STILL, &steps, Vec3::ZERO, 0.22).unwrap(), 0.24);
        near(support(STILL, &steps, Vec3::Y * 3., 0.22).unwrap(), 0.26);
        assert!(
            sweep(
                STILL,
                STILL,
                &steps[..2],
                Vec3::X * 2.,
                Vec3::ZERO,
                0.22,
                1.78
            )
            .is_none()
        );
        assert!(
            sweep(
                STILL,
                STILL,
                &steps[2..],
                Vec3::X * 2.,
                Vec3::ZERO,
                0.22,
                1.78
            )
            .is_some()
        );
        let p = Vec3::Y * 2.;
        assert!(sweep(STILL, STILL, &BODY, p, p + Vec3::X, 0.22, 1.78).is_none());
    }

    #[test]
    fn land_on_lifts_and_hit_low_ceilings() {
        let rise = Mat4::from_translation(Vec3::Y);
        let hit = sweep(STILL, rise, &BODY, Vec3::Y * 4., Vec3::Y * 1., 0.22, 1.78).unwrap();
        assert_eq!(hit.normal, Vec3::Y);
        near(hit.outside.y, 3.);
        near(hit.time, 0.5);
        let ceiling = Mat4::from_translation(Vec3::Y * 2.);
        let head = sweep(
            ceiling,
            ceiling,
            &BODY,
            Vec3::ZERO,
            Vec3::Y * 3.,
            0.22,
            1.78,
        )
        .unwrap();
        assert_eq!(head.normal, -Vec3::Y);
        near(head.outside.y, 0.22);
        assert!(
            sweep(
                ceiling,
                ceiling,
                &BODY,
                Vec3::X * 3.,
                Vec3::ZERO,
                0.22,
                1.78
            )
            .is_none()
        );
    }

    #[test]
    fn rotation_hits_between_clear_endpoints() {
        let blade = [[0., 1., 2., 0.08, 2., 4.]];
        let p = Vec3::Z * 3.;
        let a = Mat4::from_rotation_y(-1.);
        let b = Mat4::from_rotation_y(1.);
        for pose in [a, b] {
            assert!(sweep(pose, pose, &blade, p, p, 0.22, 1.78).is_none());
        }
        let hit = sweep(a, b, &blade, p, p, 0.22, 1.78).unwrap();
        assert!((hit.time - 0.4566).abs() < 0.01, "{hit:?}");
        assert!(hit.normal.x > 0.99 && hit.outside.x > 1.);
        near(hit.outside.y, 0.);
        assert!(sweep(b, b, &blade, hit.outside, hit.outside, 0.22, 1.78).is_none());
    }

    #[test]
    fn inclined_scaled_floor_agrees_with_landing() {
        let pose = Mat4::from_translation(vec3(5., 2., 3.))
            * Mat4::from_rotation_x(0.3)
            * Mat4::from_scale(Vec3::splat(1.5));
        let platform = [[0., -0.1, 0., 2., 0.2, 4.]];
        let p = vec3(5., 4., 3.);
        let floor = support(pose, &platform, p, 0.22).unwrap();
        near(floor, 2. + 0.22 * 0.3_f32.tan());
        let hit = sweep(pose, pose, &platform, p, vec3(5., 0., 3.), 0.22, 1.78).unwrap();
        near(p.y - 4. * hit.time, floor);
        assert!(hit.normal.dot(pose.y_axis.truncate().normalize()) > 0.999);
    }

    #[test]
    fn stationary_overlap_recovers_without_invalid_numbers() {
        let p = vec3(0.9, 0., 0.);
        let hit = sweep(STILL, STILL, &BODY, p, p, 0.22, 1.78).unwrap();
        near(hit.time, 0.);
        near(hit.outside.x, 1.22);
        for pose in [Mat4::ZERO, Mat4::NAN] {
            assert!(sweep(pose, STILL, &BODY, p, p, 0.22, 1.78).is_none());
            assert!(support(pose, &BODY, p, 0.22).is_none());
        }
        assert!(sweep(STILL, STILL, &BODY, p, Vec3::NAN, 0.22, 1.78).is_none());
        assert!(support(STILL, &BODY, p, f32::NAN).is_none());
    }

    #[test]
    fn spawning_inside_a_parked_coach_does_not_launch_the_actor() {
        let coach = [
            [0., 0.506, 0., 2., 1.012, 4.],
            [0., 1.047, -0.249, 1.67, 0.76, 2.56],
        ];
        let hit = sweep(STILL, STILL, &coach, Vec3::ZERO, Vec3::ZERO, 0.22, 1.78).unwrap();
        near(hit.outside.y, 0.);
        assert!(sweep(STILL, STILL, &coach, hit.outside, hit.outside, 0.22, 1.78).is_none());
    }

    #[test]
    fn a_pivoting_face_contacts_at_its_actual_angle() {
        let bar = [[0., 1., 0., 0.2, 2., 12.]];
        let actor = vec3(0.43, 0., 1.);
        let hit = sweep(
            STILL,
            Mat4::from_rotation_y(0.2),
            &bar,
            actor,
            actor,
            0.22,
            1.78,
        )
        .unwrap();
        let local = Mat4::from_rotation_y(-hit.time * 0.2).transform_point3(actor);
        near(local.x, 0.32);
    }

    #[test]
    fn recover_from_a_spawn_in_overlapping_train_boxes() {
        let [coach, ..] = dream_scenery::line::articulated(0, dream_scenery::Detail::Near);
        let train = coach.boxes;
        // Boarding steps, closing corners of the cab, headlamp and coupler.
        for (x, z) in [
            (1.56, -5.847),
            (-1.53, -5.847),
            (0., 7.0),
            (0., 7.48),
            (0., 7.95),
            (0., 8.0),
            (0., 8.53),
            (0., 8.87),
            (0., 9.02),
        ] {
            let p = vec3(x, 0., z);
            let hit = sweep(STILL, STILL, &train, p, p, 0.22, 1.78).unwrap();
            assert!(hit.outside.distance(p) < 2.1, "{hit:?}");
            near(hit.outside.y, 0.);
            assert!(
                sweep(STILL, STILL, &train, hit.outside, hit.outside, 0.22, 1.78).is_none(),
                "{hit:?}"
            );
        }
    }

    #[test]
    fn falling_past_an_edge_does_not_count_as_a_shallow_step() {
        let p = vec3(-1.26, 1.90, 0.);
        let q = vec3(-0.8, 1.40, 0.);
        let hit = sweep(STILL, STILL, &BODY, p, q, 0.22, 1.78).unwrap();
        near(hit.outside.x, -1.22);
    }
}
