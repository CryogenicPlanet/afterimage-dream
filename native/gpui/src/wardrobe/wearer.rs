//! The player's own body. The feet come from the walk and the eyes from the
//! camera. Everything between them follows, for the player looking down and
//! for every mirror, shadow and wet floor.
use super::{BONES, EYES, Grasp, PALETTE, Rig, Wardrobe, gaze, model_id, smooth};
use crate::{
    data::xz,
    game::{BALL, Shoe},
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec3};
use std::f32::consts::{PI, TAU};

/// The last of the visitors' places. No crowd fills it.
pub(crate) const WEARER: usize = super::CAST + crate::stage::VISITORS - 1;
/// Eyes over soles when nothing bends the knees.
const STANDING: f32 = 1.63;

/// Something carried in front.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hold {
    /// Its middle, from the eyes and turned with the look: right, up, back.
    pub at: Vec3,
    /// Half its width, height and depth, turned the same way.
    pub half: Vec3,
    /// From arms at rest to a firm grip.
    pub grip: f32,
}
impl Hold {
    /// Whatever fits in one palm leaves the other hand free.
    pub(crate) fn single(half: Vec3) -> bool {
        half.max_element() < 0.075
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wearer {
    pub(crate) eye: Vec3,
    pub(crate) soles: f32,
    /// Where the hips face, and the yaw and pitch of the look. All of them as
    /// a camera measures them.
    pub(crate) yaw: f32,
    pub(crate) look: [f32; 2],
    pub(crate) shoes: [Shoe; 2],
    pub(crate) velocity: Vec2,
    pub(crate) pace: f32,
    pub(crate) run: f32,
    pub(crate) breath: f32,
    pub(crate) hold: Option<Hold>,
    /// The right hand has a tool, which the camera draws with a hand of its own.
    pub(crate) armed: bool,
}

pub(crate) struct Worn {
    pub bones: [Mat4; PALETTE],
    /// Where the head disappears for the eyes inside it, and the right arm
    /// when the hand is already drawn with its tool.
    pub collar: Vec3,
    pub shoulder: Vec3,
}

impl Wardrobe {
    pub(crate) fn wear(&self, w: &Wearer, time: f32) -> Worn {
        let model = model_id(WEARER);
        let actor = &self.actors()[model];
        let eyes = &self.eyes[model];
        let sight = (eyes[0] + eyes[1]) * 0.5;
        // Work at the size the suit was cut for, over the wearer's own feet.
        let scale = STANDING / sight.y;
        let origin = xz(w.eye.xz(), w.soles);
        let own = |p: Vec3| (p - origin) / scale;
        let eye = own(w.eye);
        let facing = Quat::from_rotation_y(w.yaw + PI);
        let clip = &self.clips[model % 2][0];
        let idle = clip.frame(&self.values, time / clip.seconds);
        let mut rig = Rig {
            rest: &actor.joints,
            parents: &self.index.parents,
            local: [Quat::IDENTITY; BONES],
            offset: [Vec3::ZERO; BONES],
            world: [Mat4::IDENTITY; BONES],
            base: Mat4::from_quat(facing),
        };
        for (j, &channel) in self.channels.iter().enumerate() {
            if (2..25).contains(&channel) {
                rig.local[channel] = idle.q(j);
            }
        }
        rig.breathe((TAU * w.breath).sin());
        let drop = sight.y - eye.y;
        let lean = 0.62 * smooth(0.02, 0.62, drop) + 0.04 * w.pace + 0.13 * w.run;
        let around = ((w.look[0] - w.yaw + PI).rem_euclid(TAU) - PI).clamp(-1.3, 1.3);
        // The chest turns to keep whatever the arms hold in front of it.
        let chest = around * w.hold.map_or(0., |h| h.grip);
        for joint in &mut rig.local[2..=4] {
            *joint *= Quat::from_rotation_y(chest / 3.) * Quat::from_rotation_x(lean / 3.);
        }
        rig.forward(0, 5);
        // The camera turns about the eyes and a head turns about its neck, so
        // a bowed head puts the chest further back, and no higher.
        let [level, seen] = [0., w.look[1]].map(|pitch| {
            for (joint, share) in [(25, 0.4), (26, 0.6)] {
                rig.local[joint] = Quat::from_rotation_y(share * (around - chest))
                    * Quat::from_rotation_x(share * (-pitch - lean));
            }
            rig.forward(25, 27);
            rig.world[26].transform_point3(sight - actor.joints[26])
        });
        rig.base.w_axis += (eye - seen.with_y(level.y)).extend(0.);
        rig.base.w_axis -= (facing * Vec3::Z * 0.05).extend(0.);

        let ankles = [27, 30].map(|upper| rig.rest[upper + 2].y);
        let soles = [0, 1].map(|k| {
            let shoe = w.shoes[k];
            let turn = Quat::from_rotation_y(shoe.yaw + PI);
            let tip = turn * Quat::from_rotation_x(shoe.pitch);
            (own(shoe.at) + tip * vec3(0., ankles[k], -BALL / scale), tip)
        });
        rig.forward(0, 2);
        rig.forward(27, 33);
        // A long stride lowers the hips until both legs reach.
        let mut sink = 0_f32;
        for (k, upper) in [27, 30].into_iter().enumerate() {
            let hip = rig.world[upper].w_axis.truncate();
            let leg = rig.rest[upper].distance(rig.rest[upper + 1])
                + rig.rest[upper + 1].distance(rig.rest[upper + 2]);
            let flat = hip.xz().distance(soles[k].0.xz()).min(leg * 0.9);
            sink = sink.max(hip.y - soles[k].0.y - (leg * leg - flat * flat).sqrt());
        }
        rig.base.w_axis.y -= sink.min(0.09);
        rig.forward(0, BONES);
        for (k, upper) in [27, 30].into_iter().enumerate() {
            let (ankle, tip) = soles[k];
            let pelvis = rig.world[1];
            let frame = pelvis.inverse();
            let side = 1. - 2. * k as f32;
            let knee = tip * vec3(side * 0.12, 0.25, 1.);
            let lower = rig.chain(
                upper,
                rig.rest[upper + 2] - rig.rest[upper + 1],
                frame.transform_point3(ankle) - (rig.rest[upper] - rig.rest[1]),
                frame.transform_vector3(knee),
            );
            rig.local[upper + 2] = (Quat::from_mat4(&pelvis) * lower).inverse() * tip;
        }
        rig.forward(27, 33);

        // Each arm goes with the other leg, and both hang while standing.
        let ahead = [0, 1].map(|k| (facing.inverse() * (soles[k].0 - eye)).z);
        let swing = 0.62 * w.pace.min(1.) * (ahead[1] - ahead[0]).clamp(-0.8, 0.8);
        for (side, upper) in [16, 6].into_iter().enumerate() {
            let out = 2. * side as f32 - 1.;
            let hang = Quat::from_rotation_x(-out * swing) * rig.local[upper];
            let elbow = rig.local[upper + 1];
            rig.chain(
                upper,
                rig.rest[upper + 2] - rig.rest[upper + 1],
                vec3(
                    out * 0.02,
                    -0.30 + 0.16 * out * swing,
                    0.16 + 0.55 * out * swing,
                ),
                vec3(out * 0.5, -0.4, -1.),
            );
            rig.local[upper] = hang.slerp(rig.local[upper], w.run);
            rig.local[upper + 1] = elbow.slerp(rig.local[upper + 1], w.run);
        }
        rig.forward(5, 25);
        let grip = w.hold.map_or([0.; 2], |h| rig.carry(w, &h, scale));

        let place = Mat4::from_translation(origin) * Mat4::from_scale(Vec3::splat(scale));
        let mut bones = [Mat4::IDENTITY; PALETTE];
        for (i, bone) in bones[..BONES].iter_mut().enumerate() {
            *bone = rig.world[i] * Mat4::from_translation(-actor.joints[i]);
        }
        let [left, right] = gaze::pose(bones[26], eyes, Default::default());
        (bones[EYES], bones[EYES + 1]) = (left, right);
        rig.close_fingers(&mut bones, grip.map(|g| 0.34 * (1. - g)));
        let collar = rig.world[25].transform_point3(vec3(0., -0.03, -0.02));
        Worn {
            bones: bones.map(|b| place * b),
            collar: place.transform_point3(collar),
            shoulder: place.transform_point3(rig.world[16].w_axis.truncate()),
        }
    }
}

impl Rig<'_> {
    /// Both palms on the sides of it, or one under something small.
    fn carry(&mut self, w: &Wearer, h: &Hold, scale: f32) -> [f32; 2] {
        let view = Quat::from_rotation_y(w.look[0] + PI);
        let eye = Vec3::Y * ((w.eye.y - w.soles) / scale);
        let at = eye + Quat::from_rotation_y(w.look[0]) * h.at / scale;
        let own = Quat::from_mat4(&self.base).inverse() * view;
        let half = h.half / scale;
        let single = Hold::single(h.half);
        let clip = self.local;
        let mut grip = [0.; 2];
        for (side, share) in grip.iter_mut().enumerate() {
            if single && side == 1 {
                continue;
            }
            *share = h.grip;
            let out = 2. * side as f32 - 1.;
            // Wide things are held nearer their front edge.
            let (palm, finger, thumb, bend) = if single {
                (
                    vec3(0., -half.y - 0.012, -0.012),
                    vec3(-out * 0.35, 0.12, 1.),
                    vec3(out, 0.45, 0.1),
                    0.62,
                )
            } else {
                (
                    vec3(out * (half.x + 0.012), -0.10 * half.y, -0.35 * half.z),
                    vec3(-out * 0.22, -0.10, 1.),
                    vec3(out * 0.10, 1., 0.25),
                    0.34,
                )
            };
            // Shoulders come forward with the reach.
            self.local[[15, 5][side]] *= Quat::from_rotation_y(-out * 0.22 * h.grip);
            self.forward(5, 25);
            let hand = Grasp::Rest {
                finger: own * finger,
                thumb: own * thumb,
                pole: vec3(out * 0.55, -1., -0.45),
                bend,
            };
            self.arm(side, Some(at + view * palm), Some(hand), 0., 0.);
        }
        for j in 5..25 {
            self.local[j] = clip[j].slerp(self.local[j], h.grip);
        }
        self.forward(5, 25);
        grip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Resources;

    fn wearer() -> Wearer {
        let shoe = |side: f32| Shoe {
            at: vec3(side * 0.1, 0., 0.02),
            yaw: 0.,
            pitch: 0.,
        };
        Wearer {
            eye: Vec3::Y * STANDING,
            soles: 0.,
            yaw: 0.,
            look: [0.; 2],
            shoes: [shoe(-1.), shoe(1.)],
            velocity: Vec2::ZERO,
            pace: 0.,
            run: 0.,
            breath: 0.,
            hold: None,
            armed: false,
        }
    }
    fn cast() -> Wardrobe {
        Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap()
    }

    #[test]
    fn both_feet_reach_their_shoes_and_the_head_stays_behind_the_eyes() {
        let cast = cast();
        let joints = &cast.actors()[model_id(WEARER)].joints;
        let scale = STANDING / cast.eyes[model_id(WEARER)][0].y;
        let stand = wearer();
        let mut crouch = stand;
        crouch.eye.y = 1.05;
        let mut stride = stand;
        stride.eye.y -= 0.02;
        (stride.shoes[0].at.z, stride.shoes[0].pitch) = (0.50, 0.6);
        stride.shoes[1].at.z = -0.24;
        let mut low = stand;
        low.look = [0.3, -1.3];
        for (name, w) in [
            ("stand", stand),
            ("crouch", crouch),
            ("stride", stride),
            ("look down", low),
        ] {
            let worn = cast.wear(&w, 0.4);
            for (k, ankle) in [29, 32].into_iter().enumerate() {
                let ball = joints[ankle].with_y(0.) + Vec3::Z * (BALL / scale);
                let gap = worn.bones[ankle]
                    .transform_point3(ball)
                    .distance(w.shoes[k].at);
                assert!(gap < 0.02, "{name}: shoe {k} is {gap} m off");
            }
            let neck = w.eye - worn.collar;
            assert!(neck.y > 0.05, "{name}: the collar covers the eyes, {neck}");
            assert!(neck.xz().length() < 0.35, "{name}: lost the head, {neck}");
        }
    }

    #[test]
    fn two_hands_hold_a_ball_by_its_sides_and_one_holds_a_small_thing() {
        let cast = cast();
        let joints = &cast.actors()[model_id(WEARER)].joints;
        let palms = |w: &Wearer| {
            let worn = cast.wear(w, 0.);
            [18, 8].map(|wrist| {
                let palm = joints[wrist].lerp(joints[wrist + 1], 0.73);
                worn.bones[wrist].transform_point3(palm)
            })
        };
        let rest = palms(&wearer());
        for look in [0., 0.6, -0.5] {
            for (r, reach) in [(0.17, 0.05), (0.25, 0.08)] {
                let mut w = wearer();
                w.look[0] = look;
                let at = vec3(0., -0.25 - 0.2 * r, -0.40 - 0.72 * r);
                w.hold = Some(Hold {
                    at,
                    half: Vec3::splat(r),
                    grip: 1.,
                });
                let center = w.eye + Quat::from_rotation_y(look) * at;
                let [right, left] = palms(&w);
                for palm in [right, left] {
                    let gap = palm.distance(center) - r;
                    assert!(
                        gap.abs() < reach,
                        "look {look}, r {r}: {gap} m off the skin"
                    );
                }
                assert!(right.distance(left) > 1.5 * r, "both hands on one side");
            }
        }
        let mut w = wearer();
        w.hold = Some(Hold {
            at: vec3(0.17, -0.28, -0.42),
            half: Vec3::splat(0.05),
            grip: 1.,
        });
        let [right, left] = palms(&w);
        assert!(right.distance(w.eye + w.hold.unwrap().at) < 0.09, "{right}");
        assert!(left.distance(rest[1]) < 0.01, "the other hand moved");
    }
}
