//! A rigid two-hand pose in grip space. Both animation and projectile
//! placement use the same transformation from the original design.
#[path = "tailoring.rs"]
mod tailoring;

use super::report::ease;
use crate::{equipment::Hold, geometry::Batch};
use anyhow::{Context, Result, ensure};
use dream_scenery::Asset;
use glam::{EulerRot, Mat4, Quat, Vec3, Vec3Swizzles, vec3};
use tailoring::{Grasp, Hand};

#[derive(Debug)]
pub(crate) struct Brace {
    pub muzzle: Vec3,
    bore: Vec3,
    focus: f32,
    roll: f32,
    offset: Vec3,
    hands: [Hand; 2],
}

struct Section {
    low: Vec3,
    high: Vec3,
    edge: Vec<Vec3>,
}

// Slice the triangles once at equip time. Endpoints alone miss the middle
// of a long tube, and an overall bounding box includes sights and handles.
fn section(mesh: &Asset, axis: usize, at: f32) -> Option<Section> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut edge = Vec::new();
    for part in &mesh.parts {
        let point = |i: u32| Vec3::from_array(part.vertices[i as usize].position);
        for tri in part.indices.as_chunks::<3>().0 {
            let mut a = point(tri[2]);
            for &i in tri {
                let b = point(i);
                if (a[axis] < at) != (b[axis] < at) {
                    let p = a.lerp(b, (at - a[axis]) / (b[axis] - a[axis]));
                    lo = lo.min(p);
                    hi = hi.max(p);
                    edge.push(p);
                }
                a = b;
            }
        }
    }
    lo.is_finite().then_some(Section {
        low: lo,
        high: hi,
        edge,
    })
}

// A height slice can hit both the grip and a nearby stock. Keep the
// connected depth interval containing the grip instead of bridging the gap.
fn post(mesh: &Asset, at: Vec3, scale: f32) -> Option<(Section, f32)> {
    let cut = section(mesh, 1, at.y)?;
    let mut spans: Vec<_> = cut
        .edge
        .as_chunks::<2>()
        .0
        .iter()
        .map(|e| (e[0].min(e[1]), e[0].max(e[1])))
        .collect();
    spans.sort_unstable_by(|a, b| a.0.z.total_cmp(&b.0.z));
    let mut islands = Vec::new();
    let &(mut lo, mut hi) = spans.first()?;
    for (a, b) in spans.into_iter().skip(1) {
        if (a.z - hi.z) * scale > 0.001 {
            islands.push((lo, hi));
            (lo, hi) = (a, b);
        } else {
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }
    islands.push((lo, hi));
    let distance = |&(l, h): &(Vec3, Vec3)| at.distance_squared(at.clamp(l, h));
    let (low, high) = islands
        .into_iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    if (high - low).max_element() * scale > 0.132 || distance(&(low, high)).sqrt() * scale > 0.028 {
        return None;
    }
    let gap = cut
        .edge
        .iter()
        .map(|p| p.z - high.z)
        .filter(|&v| v > 0.)
        .fold(f32::INFINITY, f32::min)
        * scale;
    let mut edge = cut.edge;
    edge.retain(|p| (low.z..=high.z).contains(&p.z));
    Some((Section { low, high, edge }, gap))
}

impl Section {
    fn center(&self) -> Vec3 {
        (self.low + self.high) * 0.5
    }
}

fn upright(mesh: &Asset, grip: Vec3, scale: f32) -> Option<(Section, Grasp)> {
    // Walk up this handle as far as there is room for a whole knuckle
    // row. The declared point can be near either end of the same post.
    let sample = |dy: f32| post(mesh, grip + Vec3::Y * (dy / scale), scale);
    // An inferred anchor can be inside the housing above a short post.
    let start = (0..=6)
        .map(|i| -0.008 * i as f32)
        .find(|&dy| sample(dy).is_some())?;
    let mut top = start;
    for step in 1..=17 {
        let dy = start + step as f32 * 0.008;
        if sample(dy).is_none() {
            break;
        }
        top = dy;
    }
    let seat = top - 0.046;
    let (mut hold, mut gap) = sample(seat).or_else(|| sample(0.))?;
    let center = hold.center();
    let end = |dy| sample(seat + dy).map_or(center, |(s, _)| s.center());
    let axis = (end(0.020) - end(-0.020)).normalize_or(Vec3::Y);
    let axis = if axis.y > 0.8 { axis } else { Vec3::Y };
    // The high edge of a tilted row reaches above its centre. Allow
    // 40 mm for the index knuckle and the rest for the elevated heel.
    let rise = axis.x.abs() * 0.05 + (-axis.z).max(0.) * 0.045 + axis.z.max(0.) * 0.022;
    if rise > 0.006
        && let Some(lower) = sample(seat - (rise - 0.006))
    {
        (hold, gap) = lower;
    }
    Some((hold, Grasp::Post { axis, gap }))
}

fn support(mesh: &Asset, grip: Vec3, scale: f32, length: f32) -> Option<Section> {
    // Prefer a continuous stretch the width of the palm. Avoid a crossbar,
    // magazine or collar if another nearby section fits the same reach.
    let reach = (0.45 * length).clamp(0.10, 0.215);
    let across = |r: f32| section(mesh, 2, grip.z - r / scale);
    // The thumb reaches 20 mm beyond the front knuckle.
    let farthest = (length - 0.05).min(0.31);
    let mut cuts: Vec<_> = (-6..)
        .map(|i| reach + i as f32 * 0.02)
        .take_while(|&r| r <= farthest + 0.06)
        .map(|r| (r, across(r)))
        .collect();
    let mut best = None;
    let mut score = f32::INFINITY;
    for (i, band) in cuts.windows(6).enumerate() {
        let (r, Some(mid)) = &band[2] else { continue };
        if *r < 0.094 {
            continue;
        }
        let mut low = mid.low;
        let mut high = mid.high;
        let mut narrow = mid.high - mid.low;
        let mut miss = 0.;
        for (_, s) in band {
            if let Some(s) = s {
                low = low.min(s.low);
                high = high.max(s.high);
                narrow = narrow.min(s.high - s.low);
            } else {
                miss += 0.055;
            }
        }
        let span = (high - low).with_z(0.) * scale;
        // A collar exactly under the middle finger is still a step.
        let delta = span - narrow.with_z(0.) * scale;
        let cost = miss
            + (r - reach).abs() * 0.32
            + delta.max_element()
            + (span.max_element() - 0.118).max(0.);
        if cost < score {
            best = Some(i);
            score = cost;
        }
    }
    if let Some(i) = best {
        let mut chosen = cuts[i + 2].1.take()?;
        let z = chosen.low.z;
        for (_, s) in &mut cuts[i..i + 6] {
            if let Some(s) = s.take() {
                chosen.edge.extend(
                    s.edge
                        .into_iter()
                        .filter(|p| {
                            p.distance(p.clamp(chosen.low.with_z(p.z), chosen.high.with_z(p.z)))
                                * scale
                                < 0.009
                        })
                        .map(|p| p.with_z(z)),
                );
            }
        }
        return Some(chosen);
    }
    // A sparse open frame can leave only a narrow solid crosspiece.
    let extended = (0.53 * length).clamp(0.1, 0.31);
    [(0.48 * length).clamp(0.1, 0.216), extended]
        .into_iter()
        .flat_map(|r| [r, r - 0.035, r + 0.035])
        .filter(|&r| r >= 0.094 && r <= length - 0.05)
        .find_map(across)
}

/// A one-handed object with its own handle. The same glove, sleeve and
/// two-link reach used for braced tools can follow an upright post too.
#[derive(Debug)]
pub(crate) struct Handle {
    hand: Hand,
    rest: Vec3,
    pub(crate) hanging: bool,
}

impl Handle {
    pub(crate) fn fit(mesh: &Asset, low: Vec3, high: Vec3, scale: f32) -> Option<(Mat4, Self)> {
        let span = (high - low) * scale;
        let staff = span.y >= 0.30 - 1e-5;
        if span.y < 0.165 || (!staff && span.x.max(span.z) < 0.080) {
            return None;
        }
        // Leave room for a pommel. A taper, ring or pair of parallel rails
        // is not a grip just because a single cut fits between the fingers.
        let candidate = |hanging: bool| {
            let seat = if staff {
                // Reach up the shaft so that the head remains in view.
                high.y - (span.y * 0.71).min(0.244) / scale
            } else if hanging {
                high.y - 0.053 / scale
            } else {
                low.y + 0.053 / scale
            };
            let cut = |d: f32| section(mesh, 1, seat + d / scale);
            let middle = cut(0.)?;
            let grip = middle.center();
            // A hanging tool needs its body below the hand. An offset tube
            // on one edge of a wide base is more likely a spout.
            if hanging && (grip - (high + low) * 0.5).xz().length() * scale > 0.045 {
                return None;
            }
            let fits = |s: &Section| {
                let size = (s.high - s.low) * scale;
                (0.016..=0.054).contains(&size.x)
                    && (0.016..=0.054).contains(&size.z)
                    && size.x.max(size.z) < 2. * size.x.min(size.z)
                    && (size - (middle.high - middle.low) * scale)
                        .xz()
                        .abs()
                        .max_element()
                        <= 0.009
                    && (s.center() - grip).xz().length() * scale < 0.006
            };
            if !fits(&middle) || !fits(&cut(-0.034)?) || !fits(&cut(0.034)?) {
                return None;
            }
            // The wider body must actually sit on the far side of the
            // fingers, not across the hand or on an unseen antenna.
            let clearance = 0.046 / scale;
            for edge in [-0.046, 0.046] {
                if let Some(slice) = cut(edge)
                    && slice
                        .edge
                        .iter()
                        .any(|v| (*v - grip).xz().length() * scale > 0.038)
                {
                    return None;
                }
            }
            if mesh.parts.iter().flat_map(|p| &p.vertices).any(|v| {
                let p = Vec3::from_array(v.position) - grip;
                p.y.abs() < clearance && p.xz().length() * scale > 0.038
            }) {
                return None;
            }
            let fit = Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-grip);
            let rest = if staff {
                vec3(0.168, -0.129, -0.501)
            } else if hanging {
                vec3(0.235, -0.010, -0.510)
            } else {
                vec3(0.204, -0.180, -0.465)
            };
            let hand = Hand::cup(
                middle.edge,
                fit,
                Grasp::Post {
                    axis: Vec3::Y,
                    gap: 0.12,
                },
                rest,
            );
            Some((
                fit,
                Self {
                    hand,
                    rest,
                    hanging,
                },
            ))
        };
        if staff {
            candidate(false)
        } else {
            candidate(false).or_else(|| candidate(true))
        }
    }

    pub(crate) fn pose(&self, time: f32, stride: f32, pace: f32, recoil: f32) -> Mat4 {
        let t = 1. - recoil;
        let swing = (t * std::f32::consts::TAU).sin() * recoil;
        let shift = vec3(
            0.009 * pace * stride.sin(),
            0.004 * (time * 1.7).sin() + 0.006 * pace * (2. * stride).sin(),
            -0.018 * swing,
        );
        let lean = if self.hanging { -0.24 } else { 0.1 };
        let rotation = Quat::from_euler(
            EulerRot::YXZ,
            0.27,
            0.25 + 0.45 * swing,
            lean - 0.34 * swing,
        );
        Mat4::from_rotation_translation(rotation, self.rest + shift)
    }
    pub(crate) fn draw(&self, batch: &mut Batch, lens: Mat4, pose: Mat4) {
        self.hand.draw(batch, lens, pose);
    }
}

impl Brace {
    pub(crate) fn fit(hold: &Hold, mesh: &Asset, low: Vec3, high: Vec3) -> Result<(Mat4, Self)> {
        let &Hold::Braced {
            grip,
            muzzle,
            length,
            ..
        } = hold;
        let length = length.unwrap_or(0.8);
        ensure!(
            (0.3..=1.45).contains(&length),
            "Use a fitted length of 0.3–1.45 metres."
        );
        let span = high - low;
        let scale = length / span.max_element();
        let across = |z| section(mesh, 2, z);
        let centre = |z| {
            across(z)
                .map_or((low + high) * 0.5, |s| (s.low + s.high) * 0.5)
                .with_z(z)
        };
        let grip = grip
            .map(Vec3::from_array)
            .unwrap_or_else(|| centre(high.z - 0.27 * span.z));
        let muzzle = muzzle
            .map(Vec3::from_array)
            .unwrap_or_else(|| centre(low.z + span.z * 0.003).with_z(low.z));
        let margin = Vec3::splat(0.05 / scale);
        ensure!(
            [grip, muzzle]
                .iter()
                .all(|&p| p.cmpge(low - margin).all() && p.cmple(high + margin).all()),
            "Place grip and muzzle on the design."
        );
        let tip = (muzzle - grip) * scale;
        ensure!(
            tip.z <= -0.16,
            "Point the long axis towards -Z, leaving at least 16 cm ahead of the grip."
        );
        let fit = Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-grip);
        let depth = (0.13 + (high.z - grip.z) * scale)
            .max(0.31 + tip.y * 1.8)
            .clamp(0.502, 0.60);
        // Estimate the silhouette above and to the left of the barrel. A
        // wide ring, sight or bell must clear the sight line during launch.
        let room = ((muzzle.x - low.x) * scale - 0.052).clamp(0., 0.153);
        let drop = ((high.y - muzzle.y) * scale * 0.48).clamp(0.034, 0.098);
        // A low rear handle seats the body higher against the right shoulder.
        let shoulder = ease(0.11, 0.19, tip.y);
        let offset = vec3(
            0.178 + room + 0.048 * shoulder,
            -0.091 - drop + 0.008 * shoulder,
            -depth,
        );
        let bore = tip.with_z(0.);
        let rest = offset - bore;
        let fore = support(mesh, grip, scale, -tip.z)
            .context("Leave a solid fore-end for the supporting hand.")?;
        let left = Hand::cup(fore.edge, fit, Grasp::Support, rest);
        let right = if tip.y > 0.037
            && let Some((handle, grasp)) = upright(mesh, grip, scale)
        {
            Hand::cup(handle.edge, fit, grasp, rest)
        } else {
            let back = across(grip.z);
            if tip.y.abs() < 0.037 {
                back.as_ref().context("Place the grip on the handle.")?;
            }
            Hand::cup(
                back.map_or_else(Vec::new, |s| s.edge),
                fit,
                Grasp::Stock,
                rest,
            )
        };
        Ok((
            fit,
            Self {
                muzzle,
                bore,
                roll: -0.066 - 0.080 * shoulder,
                // Leave over half the lateral offset at the end of a
                // very long body, so the reticle remains in clear air.
                focus: (depth - 3.4 * tip.z).max(2.65),
                offset,
                hands: [right, left],
            },
        ))
    }

    pub(crate) fn pose(&self, time: f32, stride: f32, pace: f32, recoil: f32) -> Mat4 {
        let step = stride.sin() * pace;
        let sway = vec3(
            0.008 * step,
            0.003 * (1.6 * time).sin() + 0.006 * (2. * stride).sin() * pace,
            0.,
        );
        let point = self.offset + sway;
        // Roll about the bore, including for off-axis outlets.
        let aim =
            Quat::from_rotation_arc(Vec3::NEG_Z, (Vec3::NEG_Z * self.focus - point).normalize())
                * Quat::from_rotation_z(self.roll - 0.018 * step);
        let t = 1. - recoil.clamp(0., 1.);
        // The grip compresses first. The balancing hand arrests the rise,
        // then pronation catches up as the weight settles back into the palm.
        let pulse = |start, peak, end| ease(start, peak, t) * (1. - ease(peak, end, t));
        let (travel, pitch, twist, delay) = (0.034, 0.076, -0.072, 0.04);
        let push = pulse(0., 0.15 + delay, 0.68) - 0.12 * pulse(0.56, 0.77, 1.);
        let lift = pulse(0.025, 0.29 + delay, 0.79) - 0.15 * pulse(0.61, 0.81, 1.);
        let roll = pulse(0.11, 0.40 + delay, 0.87) - 0.08 * pulse(0.78, 0.9, 1.);
        let kick = Quat::from_euler(
            EulerRot::YXZ,
            -pitch * (0.42 * push + 0.24 * roll),
            pitch * lift,
            twist * roll,
        );
        let grip =
            point - aim * self.bore + aim * vec3(0.14 * travel * push, 0.012 * lift, travel * push);
        Mat4::from_rotation_translation(aim * kick, grip)
    }

    pub(crate) fn draw(&self, batch: &mut Batch, lens: Mat4, pose: Mat4) {
        for hand in &self.hands {
            hand.draw(batch, lens, pose);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equipment::{Blueprint, Equipment};
    use serde_json::json;

    fn build(hold: serde_json::Value) -> Result<crate::equipment::Device> {
        let plan: Blueprint = serde_json::from_value(json!({
            "design":{"name":"Level","suspended":true,"parts":[
                {"at":[0.2,-0.13,0.0],"finish":"brass","form":{"kind":"box","size":[0.07,0.06,1.6]}}
            ]},
            "onUse":"w.dark=true","hold": hold
        }))?;
        plan.build()
    }

    #[test]
    fn closed_hold_and_bounded_anchors() {
        assert!(build(json!({})).is_ok());
        for bad in [
            json!([null, null, null]),
            json!({"offset":1}),
            json!({"grip":[0,0,0,1]}),
            json!({"muzzle":{"z":-1}}),
            json!({"length":0}),
            json!({"length":8}),
            json!({"grip":[0.2,2,0]}),
            json!({"muzzle":[0.2,-0.13,0.7]}),
        ] {
            assert!(build(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn outlet_is_the_rendered_tip_on_the_trigger_frame() {
        let muzzle = vec3(0.22, -0.117, -0.8);
        let device = build(json!({"muzzle":muzzle.to_array()})).unwrap();
        let lens = Mat4::from_rotation_translation(Quat::from_rotation_x(1.47), vec3(2., 4., -6.));
        let mut held = Equipment::default();
        let outlet = device
            .emitter(lens * device.grip(&held, 1.3, 0.78, 0.9))
            .w_axis
            .truncate();
        held.wield(device);
        for recoil in [1., 0.] {
            held.recoil = recoil;
            let mut b = Batch::default();
            held.draw(&mut b, lens, 1.3, 0.78, 0.9);
            // A 1.6-unit body fitted to 80 cm is the only half-scale mesh.
            let body = b
                .opaque
                .values()
                .flatten()
                .find(|i| (i.transform.x_axis.length() - 0.5).abs() < 1e-5)
                .unwrap()
                .transform;
            assert!(outlet.distance(body.transform_point3(muzzle)) < 1e-5);
            let axis = body.transform_vector3(Vec3::NEG_Z).normalize();
            // This 80 cm fixture converges at the minimum focus distance.
            let target = lens.transform_point3(Vec3::NEG_Z * 2.65);
            assert!((target - outlet).cross(axis).length() < 1e-5);
        }
    }

    #[test]
    fn support_reaches_across_a_gap_to_an_existing_fore_end() {
        let plan: Blueprint = serde_json::from_value(json!({
            "design":{"name":"Split","suspended":true,"parts":[
                {"at":[0,0,-0.24],"finish":"brass","form":{"kind":"box","size":[0.05,0.05,0.32]}},
                {"at":[0,0,0.25],"finish":"wood","form":{"kind":"box","size":[0.05,0.05,0.30]}}
            ]},
            "onUse":"w.dark=true","hold":{"grip":[0,0,0.21],"muzzle":[0,0,-0.40]}
        }))
        .unwrap();
        plan.build().unwrap();
    }

    #[test]
    fn braced_launch_compresses_then_lifts_then_settles() {
        let plan: Blueprint = serde_json::from_value(json!({
            "design":{"name":"Bar","suspended":true,"parts":[
                {"at":[0,0,0],"finish":"brass","form":{"kind":"box","size":[0.076,0.056,0.8]}}
            ]},
            "onUse":"w.dark=true","hold": {}
        }))
        .unwrap();
        let mesh = plan.design.articulated().unwrap();
        let size = vec3(0.038, 0.028, 0.4);
        let (_, brace) = Brace::fit(plan.hold.as_ref().unwrap(), &mesh, -size, size).unwrap();
        let rest = brace.pose(1.3, 0.72, 0.5, 0.);
        let mut previous = 0.;
        use crate::hand::report::{Pulse, Reports};
        for kind in ["dart", "orb", "jet"] {
            let mut report = Reports::default();
            let pulse = Pulse::projectile(7, kind, 18., 0.055, 0x55bbff);
            report.release(pulse, Mat4::IDENTITY, None, 1);
            assert_eq!(rest * report.kick(7), rest);
            let mut travel = [0.; 41];
            let mut rise = [0.; 41];
            for t in 0..41 {
                let delta = report.kick(7);
                travel[t] = delta.w_axis.z;
                rise[t] = -delta.z_axis.y;
                report.tick();
            }
            assert!(travel[2] > previous && travel[2] > travel[5]);
            assert!(rise[4] > rise[2] && rise[18] < 0.);
            assert_eq!(report.kick(7), Mat4::IDENTITY);
            previous = travel[2];
        }
    }

    #[test]
    fn the_support_hand_clears_a_raised_collar_and_sight() {
        let plan: Blueprint = serde_json::from_value(json!({
            "design":{"name":"Gauge","suspended":true,"parts":[
                {"at":[0,0,0],"finish":"metal","form":{"kind":"box","size":[0.09,0.09,0.8]}},
                {"at":[0,0,-0.1],"finish":"brass","form":{"kind":"box","size":[0.20,0.20,0.025]}},
                {"at":[0,0.15,-0.1],"finish":"metal","form":{"kind":"box","size":[0.19,0.025,0.1]}}
            ]},
            "onUse":"w.dark=true","hold":{}
        }))
        .unwrap();
        let mesh = plan.design.articulated().unwrap();
        let scale = 0.75 / 0.8;
        let section = support(&mesh, vec3(0., -0.125, 0.2), scale, 0.60 * scale).unwrap();
        // Allow the thumb to extend ahead of the knuckles.
        assert!((section.low.z + 0.1 - 0.0125) * scale >= 0.056);
        assert!((section.high.x - section.low.x - 0.09).abs() < 1e-5);
    }

    #[test]
    fn both_elbows_bend_without_sliding_the_grips_during_kick() {
        use crate::geometry::Shape;
        use crate::hand::report::{Pulse, Reports};
        let plan: Blueprint = serde_json::from_value(json!({
            "design":{"name":"Long","suspended":true,"parts":[
                {"at":[0,0,0],"finish":"brass","form":{"kind":"box","size":[0.13,0.12,1.45]}}
            ]},
            "onUse":"w.dark=true","hold":{"length":1.45}
        }))
        .unwrap();
        let mesh = plan.design.articulated().unwrap();
        let size = vec3(0.065, 0.06, 0.725);
        let (fit, brace) = Brace::fit(plan.hold.as_ref().unwrap(), &mesh, -size, size).unwrap();
        let mut report = Reports::default();
        report.release(
            Pulse::projectile(8, "jet", 22., 0.055, 0),
            Mat4::IDENTITY,
            None,
            1,
        );
        let mut grips = [Mat4::IDENTITY; 2];
        for tick in 0..=7 {
            let pose = brace.pose(1.1, tick as f32 * 0.43, 1., 0.) * report.kick(8);
            let mut batch = Batch::default();
            brace.draw(&mut batch, Mat4::IDENTITY, pose);
            let mut joints = [Mat4::IDENTITY; 6];
            for (&key, instances) in &batch.opaque {
                let Shape::Moving(_, slot, _) = key else {
                    continue;
                };
                let model = batch.source(key).unwrap();
                joints[slot] = instances[0].transform;
                let local = (pose * fit).inverse() * joints[slot];
                for v in model.parts.iter().flat_map(|p| &p.vertices) {
                    let q = local.transform_point3(Vec3::from_array(v.position));
                    assert!(
                        (q.abs() - size).max_element() >= -0.002,
                        "slot {slot} inside body at {q:?}"
                    );
                }
            }
            for (arm, [hand, cuff, upper]) in joints.as_chunks::<3>().0.iter().enumerate() {
                let contact = pose.inverse() * *hand;
                if tick == 0 {
                    grips[arm] = contact;
                }
                assert!(grips[arm].abs_diff_eq(contact, 1e-5));
                let elbow = cuff.transform_point3(Vec3::Z * 0.30);
                assert!(elbow.distance(upper.w_axis.truncate()) < 1e-5);
                let angle = (-cuff.z_axis.truncate()).angle_between(upper.z_axis.truncate());
                assert!((40.0..140.0).contains(&angle.to_degrees()));
            }
            report.tick();
        }
    }

    #[test]
    fn the_rear_hand_closes_on_the_post_below_the_housing() {
        use crate::geometry::Shape;
        // The stock is within a palm's width of the rear post. Only the
        // post crosses the declared grip, including when the anchor is low.
        for y in [-0.105, -0.184] {
            let plan: Blueprint = serde_json::from_value(json!({
                "design":{"name":"Fixture","suspended":true,"parts":[
                    {"at":[0,0,0],"finish":"brass","form":{"kind":"box","size":[0.096,0.1,0.9]}},
                    {"at":[0,-0.16,0.12],"finish":"wood","form":{"kind":"box","size":[0.062,0.25,0.068]}},
                    {"at":[0,-0.068,0.31],"finish":"wood","form":{"kind":"box","size":[0.09,0.185,0.20]}}
                ]},
                "onUse":"w.dark=true","hold":{"length":0.9,"grip":[0,y,0.12],"muzzle":[0,0,-0.45]}
            })).unwrap();
            let mesh = plan.design.articulated().unwrap();
            let (fit, brace) = Brace::fit(
                plan.hold.as_ref().unwrap(),
                &mesh,
                vec3(-0.048, -0.285, -0.45),
                vec3(0.048, 0.05, 0.45),
            )
            .unwrap();
            let mut b = Batch::default();
            brace.draw(&mut b, Mat4::IDENTITY, Mat4::IDENTITY);
            let (&key, instances) = b
                .opaque
                .iter()
                .find(|(key, _)| matches!(key, Shape::Moving(_, 0, _)))
                .unwrap();
            let model = b.source(key).unwrap();
            let transform = fit.inverse() * instances[0].transform;
            let mut touches = [0; 2];
            let mut top = f32::NEG_INFINITY;
            let mut deepest = 0_f32;
            for v in model.parts.iter().flat_map(|p| &p.vertices) {
                let p = transform.transform_point3(Vec3::from_array(v.position));
                assert!(p.is_finite());
                let handle =
                    ((p - vec3(0., -0.16, 0.12)).abs() - vec3(0.031, 0.125, 0.034)).max_element();
                let housing = (p.abs() - vec3(0.048, 0.05, 0.45)).max_element();
                let stock =
                    ((p - vec3(0., -0.068, 0.31)).abs() - vec3(0.045, 0.0925, 0.1)).max_element();
                deepest = deepest.max(-handle.min(housing).min(stock));
                if handle.abs() < 0.0025 && p.x.abs() > 0.029 {
                    touches[(p.x > 0.) as usize] += 1;
                    top = top.max(p.y);
                }
            }
            assert!(deepest < 0.002, "glove sank {deepest} m into the design");
            assert!(
                touches.iter().all(|&n| n >= 4),
                "opposing contacts {touches:?}"
            );
            assert!(top > -0.092, "left the post bare above {top} m");
        }
    }
}
