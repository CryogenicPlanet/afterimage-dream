//! Add the reflex to the current clip without replacing the walk or moving
//! its roots. A free hand comes up after the shoulders, then lingers.
use super::{BONES, Held, Motion, Rig, hand_frame, smooth};
use crate::{geometry::hash, reaction::Reaction};
use glam::{Quat, Vec3, vec3};

/// The initial reflex is shared by the room. Only a surviving partner
/// loses their balance again as the person they were watching hits the floor.
#[derive(Clone, Copy, Default)]
pub(super) struct Grief {
    lower: f32,
    fold: f32,
    sway: f32,
    tremor: f32,
    pub(super) tilt: f32,
}

impl Grief {
    pub(super) fn sample(reaction: Option<Reaction>, time: f32, sit: f32) -> Self {
        let Some(r) = reaction.filter(|r| r.partner && r.witnessed) else {
            return Self::default();
        };
        let t = (time - r.start).max(0.);
        let lower = smooth(0.38, 1.03, t) * smooth(0.18, 0.88, r.cover) * (1. - sit);
        let buckle = smooth(0.63, 1.08, t) - smooth(1.1, 1.72, t);
        let breath = (3.8 * t + 0.9 * (1.71 * t).sin()).sin();
        let sob = (0.5 - 0.5 * breath).powi(3);
        let fold = lower * (0.32 + 0.64 * buckle + (1. - buckle) * 0.41 * sob);
        let sway = lower * (1.82 * t + 0.35 * (t * 2.6).sin()).sin();
        let tremor = lower * (0.68 * (35. * t).sin() + 0.32 * (49. * t).sin());
        let swing = (t - 0.93).max(0.);
        let tilt = lower * (2.02 + 0.42 * (9. * swing).sin() * (-2.7 * swing).exp())
            + 0.24 * fold
            + 0.039 * tremor;
        Self {
            lower,
            fold,
            sway,
            tremor,
            tilt,
        }
    }

    pub(super) fn bouquet(self, rig: &Rig<'_>, carry: Vec3, right: Vec3) -> Vec3 {
        if self.lower == 0. {
            return carry;
        }
        // The shoulder takes the weight. Carry the stem and the palm
        // through the same arc even as the knees give way.
        let shoulder = rig
            .base
            .inverse()
            .transform_point3(rig.world[16].w_axis.truncate());
        let palm = shoulder
            + vec3(
                -0.156 + 0.023 * self.sway,
                -0.431,
                0.071 + 0.023 * self.sway,
            );
        carry.lerp(palm - right, self.lower)
    }
}

// pursue() spends 0.30 s winding up, then drives the hand out and back.
// Both halves cross the guard at zero extension.
fn punch(swing: f32) -> f32 {
    if swing < 0. {
        -0.36 * ((-swing / 0.30).min(1.) * std::f32::consts::PI).sin()
    } else {
        0.7 * smooth(0., 1., swing) + 0.30 * swing.clamp(0., 1.)
    }
}

// A swing can be sampled independently of an alarm, e.g. on a
// suspended layer. Keep the guard local to this pose.
pub(super) fn fight(swing: f32) -> Reaction {
    let amount = if swing < 0. {
        -punch(swing) * 0.7
    } else {
        swing.clamp(0., 1.)
    };
    let mut r = Reaction::default();
    r.look = amount;
    r.guard = 1.;
    r.cover = 0.91 * amount;
    r.brace = 0.36 * amount;
    r
}

impl Rig<'_> {
    pub(super) fn plant(&mut self, shift: Vec3, tuck: Quat, brace: f32) {
        self.offset[1] += shift;
        // Roll the pelvis under the rib cage as the knees come forward.
        // Fitted skirts share this joint. Keep the feet in the clip frame.
        let dip = -shift.y;
        let back = tuck.inverse();
        for (upper, sign) in [(30, -1.), (27, 1.)] {
            let hip = self.rest[upper] - self.rest[1];
            let thigh = self.rest[upper + 1] - self.rest[upper];
            let shin = self.rest[upper + 2] - self.rest[upper + 1];
            let knee = self.local[upper] * thigh;
            let lower = self.local[upper] * self.local[upper + 1];
            let foot = lower * self.local[upper + 2];
            let delta = hip + knee + lower * shin - self.local[1].inverse() * shift;
            let bent = self.chain(
                upper,
                shin,
                back * delta - hip,
                back * (knee + vec3(sign * (0.2 - 0.10 * brace), 0., 1.) * dip * 5.),
            );
            self.local[upper + 2] = bent.inverse() * back * foot;
        }
        self.local[1] *= tuck;
        self.local[2] = back * self.local[2];
    }

    // In a clinch the shoulder turns but the head stays back. As the
    // player recoils, let the arm follow only partway through the space.
    pub(super) fn crowded(&self, m: &Motion) -> f32 {
        let front = self.base.inverse().transform_point3(m.look_at).z;
        ((1.09 - front) / 0.41).clamp(0., 1.)
            * smooth(0., 0.7, m.attention)
            * smooth(0.1, 0.55, front)
    }

    pub(super) fn flinch(&mut self, id: usize, m: &Motion, r: Reaction, grief: Grief) {
        let kick = smooth(0., 1., r.recoil);
        let look = smooth(0., 1., r.look);
        let bias = if hash(id + 133) < 0.5 { 1. } else { -1. };
        // Flex under load without dragging either planted shoe. Re-solve
        // each leg to its captured ankle, preserving the ankle's rotation.
        let side = if m.offhand { -1. } else { 1. };
        let drive = punch(m.swing) * r.guard;
        let crowded = if drive > 0. { self.crowded(m) } else { 0. };
        let brace = r.brace * (1. - 0.81 * m.gait) * (1. - m.seated);
        let dip =
            ((if r.loud { 0.091 } else { 0.039 }) * kick + 0.025 * r.cover + 0.145 * grief.fold)
                * (1. - m.gait)
                * (1. - m.seated)
                + 0.205 * brace * (1. - 0.55 * kick)
                - 0.075 * brace * drive;
        if dip > 0.0001 {
            // Shorter guests follow the shoulder farther over the planted knee.
            let transfer =
                (0.108 + 0.34 * (1.61 - self.rest[26].y)) * (1. - crowded) + 0.006 * crowded;
            let shift =
                vec3(
                    (0.039 * grief.fold + 0.021 * grief.sway) * (1. - m.gait)
                        + 0.055 * bias * brace,
                    -dip,
                    -0.56 * dip - 0.028 * grief.fold * (1. - m.gait),
                ) + vec3(-0.018 * side, 0., transfer) * drive * (1. - m.gait) * (1. - m.seated);
            let twist = Quat::from_rotation_y(-0.16 * side * drive);
            self.plant(
                shift,
                twist * Quat::from_rotation_x(-0.67 * brace.sqrt()),
                brace,
            );
        }
        let bend = if r.loud {
            0.12 + 0.186 * hash(id + 18)
        } else {
            -0.167
        };
        let curl = kick * bend
            + 0.36 * r.brace
            + 0.13 * r.run
            + r.cover
                * if r.witnessed {
                    0.138 - 0.086 * r.guard
                } else {
                    0.052
                }
            + 0.34 * grief.fold
            + (0.13 - 0.170 * crowded) * drive;
        for joint in &mut self.local[2..=4] {
            *joint *= Quat::from_rotation_y(0.105 * r.turn * look - 0.161 * side * drive)
                * Quat::from_rotation_x(curl / 3.)
                * Quat::from_rotation_z(
                    bias * (0.052 * kick + 0.017 * r.cover + 0.042 * r.brace)
                        + 0.047 * grief.fold
                        + 0.019 * grief.sway
                        + 0.039 * side * drive,
                );
        }
        self.local[25] *=
            Quat::from_rotation_x(0.123 * kick - 0.13 * grief.fold - 0.22 * r.brace - 0.12 * r.run);
        self.local[26] = self.local[26].slerp(
            Quat::from_rotation_y(0.64 * r.turn + 0.483 * side * drive)
                * Quat::from_rotation_x(r.pitch * (1. - kick) + 0.24 * kick - 0.13 * drive)
                * Quat::from_rotation_z(
                    -0.12 * bias * kick - 0.18 * grief.fold + 0.02 * grief.tremor,
                ),
            look,
        );
        for (shoulder, side) in [(5, 1.), (15, -1.)] {
            self.local[shoulder] *= Quat::from_rotation_z(
                side * (0.19 * kick + 0.074 * r.cover + 0.11 * r.brace - 0.12 * grief.fold
                    + 0.022 * grief.tremor),
            );
            if (side < 0.) == m.offhand {
                // Lift under the chin as the distance closes. The shorter
                // guests need more clavicle travel to reach eye level.
                let shrug = (1.73 - self.rest[26].y).max(0.) * 1.85 * crowded;
                self.local[shoulder] *= Quat::from_rotation_y(-0.205 * side * drive)
                    * Quat::from_rotation_z((0.205 + shrug) * side * drive);
            }
        }
        self.offset[33] = self.offset[33].lerp(vec3(0., -0.0186, 0.0075), kick);
        self.offset[34] = self.offset[34].lerp(vec3(0., -0.0186, -0.0075), kick);
        self.offset[35].y += look * (0.003 - 0.006 * r.guard);
        self.offset[36] *= 1. - look;
        self.offset[37] *= 1. - look;
        let jaw = 1. - r.guard * (0.94 - 0.45 * drive.max(0.));
        self.offset[38] = self.offset[38].lerp(vec3(0., -0.012, -0.007) * jaw, r.cover);
        self.forward(0, BONES);
        if r.guard > 0. {
            // Keep sight of the player as the shoulder rolls under the jaw.
            let head = self
                .base
                .inverse()
                .transform_point3(self.world[26].w_axis.truncate());
            let yaw = (-head.x).atan2(0.95 - head.z);
            let pitch = (head.y + 0.05 - 1.61).atan2(0.95 - head.z);
            let focus = Quat::from_mat4(&(self.world[25].inverse() * self.base))
                * Quat::from_rotation_y(yaw)
                * Quat::from_rotation_x(pitch);
            self.local[26] = self.local[26].slerp(focus, 0.82 * r.guard * look);
            self.forward(26, 27);
            self.forward(33, BONES);
        }
    }

    pub(super) fn cover_face(
        &mut self,
        id: usize,
        r: Reaction,
        held: Option<Held>,
        grief: Grief,
        m: &Motion,
    ) {
        if r.cover <= 0. {
            return;
        }
        let lead = match held {
            Some(Held::Bouquet | Held::Camera) => 1.,
            Some(Held::Flute) => -1.,
            Some(_) => return,
            None if hash(id + 133) < 0.5 => 1.,
            None => -1.,
        };
        let ears = held.is_none() && r.ears;
        for (upper, side) in [(6, 1.), (16, -1.)] {
            if held.is_some() && side != lead {
                continue;
            }
            let amount = if side == lead {
                smooth(0., 0.89, r.cover)
            } else {
                smooth(0.16, 1., r.cover) * (1. - r.run)
            };
            let amount = amount + (smooth(0., 0.86, r.cover) - amount) * r.guard;
            if amount <= 0. {
                continue;
            }
            let wrist = upper + 2;
            let parent = self.world[upper - 1].inverse();
            let face = parent * self.world[26];
            let forearm = self.rest[wrist] - self.rest[wrist - 1];
            let first = self.rest[upper + 1] - self.rest[upper];
            let down = vec3(side * 0.185, -0.33, 0.155);
            let (mut target, finger, thumb) = if ears {
                (
                    vec3(side * 0.108, 0.015, 0.012),
                    vec3(-side * 0.21, 1., -0.15),
                    -Vec3::Z,
                )
            } else if side == lead {
                (
                    vec3(
                        side * (0.035 + 0.042 * grief.fold + 0.008 * grief.tremor),
                        -0.047 + 0.024 * grief.fold - 0.027 * grief.sway + 0.007 * grief.tremor,
                        0.14 + 0.014 * grief.sway + 0.007 * grief.tremor,
                    ),
                    vec3(-side * 0.95, 0.71, 0.12),
                    vec3(side, 0., 0.),
                )
            } else {
                (
                    vec3(side * 0.154, -0.237, 0.262),
                    vec3(-side * 0.29, 1., 0.41),
                    vec3(-side, 0., 0.),
                )
            };
            let palm = (self.rest[wrist + 1] - self.rest[wrist]) * 0.73;
            let bind = hand_frame(palm, self.rest[wrist + 4] - self.rest[wrist]);
            let align = |f, t| Quat::from_mat3(&(hand_frame(f, t) * bind.transpose()));
            let mut guard = align(finger, thumb);
            if r.guard > 0. {
                // Turn the shoulder through the punch, not the aim point.
                // A glance aside must not send the fist past the player.
                let drive = if (side < 0.) == m.offhand {
                    punch(m.swing)
                } else {
                    0.
                };
                let rest = vec3(side * 0.136, -0.05 - side * 0.019, 0.182 + side * 0.04);
                let load = rest + vec3(-side * 0.112, 0.045, 0.257) * drive.min(0.);
                let ready = align(vec3(-side * 0.24, 1., 0.33), vec3(side * 0.33, 0., -1.));
                let mut point = load;
                let mut fist = ready;
                if drive > 0. {
                    let head = self.world[26].inverse() * self.base;
                    let shoulder = self
                        .base
                        .inverse()
                        .transform_point3(self.world[upper].w_axis.truncate());
                    let crowded = self.crowded(m);
                    let chin = 0.943 + 0.376 * self.rest[26].y;
                    let height = chin + (1.603 - chin) * crowded;
                    let mut goal = vec3(
                        side * 0.037,
                        height.min(shoulder.y + 0.29 + 0.046 * crowded),
                        0.,
                    );
                    let aim = (goal - shoulder).with_z(0.52);
                    goal.z = self
                        .reach_z(upper, goal, aim, 0.988)
                        .min(0.807 - 0.262 * crowded);
                    point = load.lerp(head.transform_point3(goal), drive);
                    // Aim down the actual forearm. The knuckles and forearm
                    // form one rigid link even on a very short cross.
                    let frame = parent * self.base;
                    let end =
                        frame.transform_point3(goal) - (self.rest[upper] - self.rest[upper - 1]);
                    let (elbow, at) =
                        Self::bend(first.length(), forearm.length() + palm.length(), end, down);
                    let thumb = frame.transform_vector3(vec3(-side, -0.48, 0.));
                    let hit = Quat::from_mat4(&face).inverse() * align(at - elbow, thumb);
                    fist = ready.slerp(hit, drive);
                }
                target = target.lerp(point, r.guard);
                guard = guard.slerp(fist, r.guard);
            }
            let tilt = Quat::from_mat4(&face);
            let hand = tilt * guard;
            let delta = face.transform_point3(target) - (self.rest[upper] - self.rest[upper - 1]);
            // Carry the wrist out in front of the ribs before folding
            // the elbow. Blending only rotations can sweep through the chest.
            let elbow = self.local[upper] * first;
            let old = self.local[upper] * self.local[upper + 1];
            let from = elbow + old * forearm;
            let arc = 4. * amount * (1. - amount);
            let reach =
                from.lerp(delta - hand * palm, amount) + vec3(side * 0.092, 0., 0.159) * arc;
            let pole = elbow.lerp(down, amount);
            let prior: [_; 9] = std::array::from_fn(|j| self.local[upper + j]);
            let lower = self.chain(upper, forearm, reach, pole);
            self.hinge_elbow(upper, lower);
            let lower = self.local[upper] * self.local[upper + 1];
            // Going straight from fingers down to fingers up crosses the
            // quaternion half-turn as a walker swings the opposite arm.
            // Pass through a forward palm, applying head tilt near contact.
            let carry = align(vec3(-side * 0.28, 0., 1.), Vec3::Y);
            let lift = (old * self.local[wrist]).slerp(carry, amount);
            let aim = Quat::IDENTITY.slerp(tilt, amount * amount)
                * lift.slerp(carry.slerp(guard, amount), amount);
            let roll = lower.inverse() * aim;
            self.turn_wrist(wrist, roll, 1.);
            self.loose_hand(
                wrist,
                side,
                0.21 + 0.18 * grief.fold + 0.062 * grief.tremor + 0.98 * r.guard,
            );
            if r.guard > 0. {
                // Fold the thumb outside the first two fingers.
                let oppose =
                    |a: Vec3| Quat::from_scaled_axis(bind * (a * vec3(1., -side, -side)) * r.guard);
                self.local[wrist + 4] = oppose(vec3(0.128, 0.017, -0.240));
                self.local[wrist + 5] = oppose(vec3(0.514, 0.019, -0.329));
                self.local[wrist + 6] = oppose(vec3(0.719, -0.276, -0.293));
            }
            for (q, old) in self.local[upper..upper + 9].iter_mut().zip(prior) {
                *q = old.slerp(*q, smooth(0., 0.09, amount));
            }
            self.forward(upper, upper + 9);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{Resources, bearing},
        game::Game,
        wardrobe::Wardrobe,
    };
    use glam::vec2;

    #[test]
    fn the_bridal_train_settles_and_the_bouquet_stays_in_the_lowered_hand() {
        let wardrobe = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule("equip('pistol')", 0).unwrap();
        g.advance(0.3);
        g.camera.p = vec2(-3.35, 5.5);
        g.camera.yaw = bearing(g.camera.p - vec2(-1.6, 2.4));
        g.camera.pitch = -0.098;
        g.advance(23. / 30.);
        g.use_equipment();
        let mut tip = None;
        let mut depth = 0_f32;
        let mut jump = 0_f32;
        let mut dip = 2_f32;
        let mut lift = 0_f32;
        let mut lowest = 2_f32;
        for _ in 0..75 {
            g.advance(1. / 30.);
            let m = &g.people[0].motion;
            let pose = wardrobe.sample(0, m, g.time(), Default::default());
            let train = pose.bones[BONES];
            depth = depth.max(train.z_axis.length());
            let edge = train.transform_point3(vec3(0., 0., -0.63));
            if let Some(last) = tip {
                jump = jump.max(edge.distance(last));
            }
            tip = Some(edge);
            let (held, grip) = pose.held.unwrap();
            assert_eq!(held, Held::Bouquet);
            assert!(
                pose.palms[0].distance(grip.transform_point3(vec3(-0.045, -0.047, -0.003))) < 0.003
            );
            let r = m.reaction.unwrap();
            if g.time() - r.start > 0.85 {
                let hip = pose.bones[1].transform_point3(wardrobe.actors()[0].joints[1]);
                dip = dip.min(hip.y);
                lift = lift.max(hip.y);
                lowest = lowest.min(pose.palms[0].y);
            }
        }
        assert!(depth < 1.55 && jump < 0.16, "depth {depth}, jump {jump}");
        assert!(lift - dip > 0.07 && lowest < 0.78, "{lift} {dip} {lowest}");
    }
}
