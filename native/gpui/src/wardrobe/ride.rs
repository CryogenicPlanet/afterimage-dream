//! A man on a bicycle: seat on the saddle, feet on the pedals and hands on the
//! bars of `cyclist_mesh` in townlife/meshes.rs, from which the measures come.
use super::{BONES, EYES, Grasp, PALETTE, Rig, Wardrobe, gaze, model_id};
use crate::game::BALL;
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::PI;

pub(crate) const SADDLE: Vec3 = vec3(0., 0.922, -0.24);
pub(crate) const CRANKS: Vec3 = vec3(0., 0.30, -0.06);
pub(crate) const CRANK: f32 = 0.165;
/// From the middle to a pedal, and its thickness over the axle.
pub(crate) const PEDAL: [f32; 2] = [0.125, 0.012];
/// The right-hand grip. The other mirrors it.
pub(crate) const GRIP: Vec3 = vec3(0.24, 0.98, 0.25);

impl Wardrobe {
    /// The bones of someone who rides over the origin toward +z, with the
    /// cranks turned this far from upright and the face this far to the left.
    pub(crate) fn ride(&self, id: usize, crank: f32, turn: f32, time: f32) -> [Mat4; PALETTE] {
        let model = model_id(id);
        let actor = &self.actors()[model];
        let clip = &self.clips[model % 2][0];
        let idle = clip.frame(&self.values, time / clip.seconds + id as f32 * 0.618);
        let mut rig = Rig {
            rest: &actor.joints,
            parents: &self.index.parents,
            local: [Quat::IDENTITY; BONES],
            offset: [Vec3::ZERO; BONES],
            world: [Mat4::IDENTITY; BONES],
            base: Mat4::IDENTITY,
        };
        for (j, &channel) in self.channels.iter().enumerate() {
            if (5..25).contains(&channel) {
                rig.local[channel] = idle.q(j);
            }
        }
        // The pelvis tips forward on the saddle, and the back rounds over it.
        rig.local[1] = Quat::from_rotation_z(0.03 * crank.sin()) * Quat::from_rotation_x(0.24);
        for joint in &mut rig.local[2..=4] {
            *joint = Quat::from_rotation_x(0.085);
        }
        for (joint, share) in [(25, 0.4), (26, 0.6)] {
            rig.local[joint] =
                Quat::from_rotation_y(share * turn) * Quat::from_rotation_x(-0.44 * share);
        }
        rig.forward(0, BONES);
        let hips = [27, 30].map(|j| rig.world[j].w_axis.truncate());
        let seat = (hips[0] + hips[1]) * 0.5;
        rig.base.w_axis += (SADDLE + vec3(0., 0.062, 0.03) - seat).extend(0.);
        rig.forward(0, BONES);
        for (k, upper) in [27, 30].into_iter().enumerate() {
            let side = 1. - 2. * k as f32;
            let (ahead, rise) = (crank + PI * k as f32).sin_cos();
            // The heel drops on the way down.
            let tip = Quat::from_rotation_x(0.22 - 0.16 * ahead);
            let pedal = CRANKS + vec3(side * PEDAL[0], CRANK * rise + PEDAL[1], CRANK * ahead);
            let ankle = pedal + tip * vec3(0., rig.rest[upper + 2].y, -BALL);
            let pelvis = rig.world[1];
            let frame = pelvis.inverse();
            rig.plant_leg(
                upper,
                frame.transform_point3(ankle) - (rig.rest[upper] - rig.rest[1]),
                frame.transform_vector3(vec3(side * 0.10, 0.5, 1.)),
                Quat::from_mat4(&pelvis).inverse() * tip,
            );
        }
        rig.forward(27, 33);
        for side in 0..2 {
            let out = 2. * side as f32 - 1.;
            let hand = Grasp::Rest {
                finger: vec3(-out * 0.10, -0.42, 1.),
                thumb: vec3(-out, 0.15, 0.25),
                pole: vec3(out * 0.75, -1., -0.35),
                bend: 1.02,
            };
            let palm = vec3(out * GRIP.x, GRIP.y + 0.030, GRIP.z - 0.006);
            rig.arm(side, Some(palm), Some(hand), 0., 0.);
        }
        rig.constrain();
        let mut bones = [Mat4::IDENTITY; PALETTE];
        for (i, bone) in bones[..BONES].iter_mut().enumerate() {
            *bone = rig.world[i] * Mat4::from_translation(-actor.joints[i]);
        }
        rig.forearms(&mut bones);
        [bones[EYES], bones[EYES + 1]] =
            gaze::pose(bones[26], &self.eyes[model], Default::default());
        bones
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Resources;

    #[test]
    fn a_rider_keeps_hold_of_the_bicycle() {
        let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        for id in [9, 11, 13, 15] {
            let rest = &rack.actors()[id].joints;
            for k in 0..24 {
                let crank = k as f32 * PI / 12.;
                let bones = rack.ride(id, crank, 0.3, 1.);
                for (side, foot, wrist) in [(1., 29, 8), (-1., 32, 18)] {
                    let phase = if side > 0. { crank } else { crank + PI };
                    let pedal = CRANKS
                        + vec3(
                            side * PEDAL[0],
                            CRANK * phase.cos() + PEDAL[1],
                            CRANK * phase.sin(),
                        );
                    let ball = vec3(rest[foot].x, 0., rest[foot].z + BALL);
                    let off = bones[foot].transform_point3(ball).distance(pedal);
                    assert!(off < 0.03, "body {id}: a foot is {off} m off its pedal");
                    let grip = vec3(side * GRIP.x, GRIP.y, GRIP.z);
                    let off = bones[wrist].transform_point3(rest[wrist]).distance(grip);
                    assert!(off < 0.14, "body {id}: a wrist is {off} m from its grip");
                }
            }
        }
    }
}
