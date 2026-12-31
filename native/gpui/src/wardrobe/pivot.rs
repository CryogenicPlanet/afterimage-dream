//! Weight on two feet. A guest who turns on the spot steps round one foot at a
//! time, and the spine leads a start and trails a stop.
use super::{BONES, Motion, Rig, smooth, xz};
use crate::{data::Gesture, game::DT};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::PI;

/// Seconds for a foot to leave the floor and land in an unhurried turn.
const STEP: f32 = 0.27;

/// Right foot first, like the leg joints.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pivot {
    /// Heading of each sole, less the heading of the hips.
    sole: [f32; 2],
    from: [f32; 2],
    /// How far a foot is through its step. Zero stands.
    step: [f32; 2],
}

impl Pivot {
    pub(crate) fn mix(&mut self, last: &Self, fraction: f32) {
        for k in 0..2 {
            self.sole[k] = last.sole[k] + (self.sole[k] - last.sole[k]) * fraction;
            // A landing resets the step. Do not play it backwards.
            if self.step[k] >= last.step[k] {
                self.step[k] = last.step[k] + (self.step[k] - last.step[k]) * fraction;
            }
        }
    }
}

impl Motion {
    /// The hips turned by this much. Keep both soles where they were and step
    /// the one that is most twisted.
    pub(crate) fn shift_weight(&mut self, turned: f32) {
        let p = &mut self.pivot;
        if self.gait > 0.6
            || self.seated > 0.
            || self.gesture == Gesture::Duet
            || self.collapse > 0.
        {
            // The walk places the feet, already under the hips.
            *p = Pivot::default();
            return;
        }
        let rate = turned / DT;
        let lead = (rate * 0.13).clamp(-0.38, 0.38);
        // A quicker turn takes quicker steps, not longer ones.
        let stride = DT / STEP * (1. + 0.17 * rate.abs());
        let planted = p.step == [0.; 2];
        for k in 0..2 {
            if p.step[k] > 0. {
                p.step[k] += stride;
                p.sole[k] = p.from[k] + (lead - p.from[k]) * smooth(0.1, 0.95, p.step[k]);
                if p.step[k] >= 1. {
                    p.step[k] = 0.;
                }
            } else {
                p.sole[k] = (p.sole[k] - turned).clamp(-1.2, 1.2);
            }
        }
        let k = usize::from(p.sole[1].abs() > p.sole[0].abs());
        let twist = if rate.abs() > 0.2 { 0.36 } else { 0.1 };
        if planted && p.sole[k].abs() > twist {
            p.from[k] = p.sole[k];
            p.step[k] = stride;
        }
    }
}

impl Rig<'_> {
    /// Resolve the whole skeleton with its weight over the planted feet.
    pub(super) fn balance(&mut self, m: &Motion) {
        // A guard, a crouch and a dance set the spine themselves.
        let own = m.reaction.map_or(0., |r| r.guard.max(r.brace));
        let free = (1. - m.seated) * (1. - own) * f32::from(u8::from(m.gesture != Gesture::Duet));
        let pitch = (0.07 * m.push).clamp(-0.17, 0.2) * free;
        for joint in &mut self.local[2..=4] {
            *joint *= Quat::from_rotation_x(pitch / 3.);
        }
        // Eyes stay on the horizon.
        self.local[25] *= Quat::from_rotation_x(-0.6 * pitch);
        self.forward(0, BONES);
        let hold = (1. - m.gait)
            * (1. - m.seated)
            * (1. - m.dance)
            * f32::from(u8::from(m.gesture != Gesture::Duet));
        if hold <= 0. || m.pivot == Pivot::default() {
            return;
        }
        let axis = xz(m.pos, 0.);
        for (k, upper) in [30, 27].into_iter().enumerate() {
            let around = Quat::from_rotation_y(m.pivot.sole[k] * hold);
            let swing = Mat4::from_translation(axis)
                * Mat4::from_quat(around)
                * Mat4::from_translation(-axis);
            let raised = (PI * m.pivot.step[k]).sin() * hold;
            let lift = 0.05 * raised;
            let ankle = self.world[upper + 2];
            let hip = self.parents[upper] as usize;
            let frame = self.world[hip].inverse();
            let socket = self.rest[upper] - self.rest[hip];
            let to = |p: Vec3| frame.transform_point3(swing.transform_point3(p)) - socket;
            let target = to(ankle.w_axis.truncate()) + frame.transform_vector3(Vec3::Y * lift);
            // A leg that was straight has no side to bend to. Its toes do.
            let toe = frame.transform_vector3(swing.transform_vector3(ankle.z_axis.truncate()));
            let knee = to(self.world[upper + 1].w_axis.truncate()) + toe * (0.4 * raised);
            let shin = self.rest[upper + 2] - self.rest[upper + 1];
            let lower = self.chain(upper, shin, target, knee);
            self.local[upper + 2] =
                lower.inverse() * Quat::from_mat4(&(frame * swing * ankle)).normalize();
        }
        self.forward(27, 33);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Wardrobe};

    #[test]
    fn half_a_turn_on_the_spot_steps_round_with_a_foot_always_planted() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        for id in [1, 8, 9, 14] {
            let joints = &cast.actors()[id].joints;
            let mut m = Motion::default();
            let ankles = |m: &Motion| {
                let pose = cast.sample(id, m, 1.3, Default::default());
                [32, 29].map(|j| pose.bones[j].transform_point3(joints[j]))
            };
            let mut last = ankles(&m);
            let mut steps = 0;
            let mut left = PI;
            for tick in 0..150 {
                let turned = left.min(2.6 * DT);
                left -= turned;
                m.yaw += turned;
                let before = m.pivot.step;
                m.shift_weight(turned);
                steps += (0..2)
                    .filter(|&k| before[k] == 0. && m.pivot.step[k] > 0.)
                    .count();
                let now = ankles(&m);
                let still = (0..2)
                    .map(|k| now[k].distance(last[k]))
                    .fold(f32::MAX, f32::min);
                assert!(still < 0.0012, "guest {id}, tick {tick}: slid {still}");
                last = now;
            }
            assert!((4..=12).contains(&steps), "guest {id} took {steps} steps");
            assert!(m.pivot.sole.iter().all(|a| a.abs() < 0.11));
        }
    }
}
