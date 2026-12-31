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
    /// Both knees on the floor at one.
    down: f32,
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
        let t = (time - r.kneel).max(0.);
        let [lower, down] = <[f32; 2]>::from(r.kneeling(time)).map(|x| x * (1. - sit));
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
            down,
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
pub(super) fn punch(swing: f32) -> f32 {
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

// Sample once for both shoulders and hands. The lead is a preference,
// independent of which fist the simulation commits on the next swing.
#[derive(Clone, Copy)]
pub(super) struct Reflex {
    r: Reaction,
    lead: f32,
    front: f32,
    reach: f32,
    beat: f32,
    follow: f32,
    release: f32,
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

    pub(super) fn flinch(
        &mut self,
        id: usize,
        m: &Motion,
        r: Reaction,
        grief: Grief,
        time: f32,
    ) -> Reflex {
        let kick = smooth(0., 1., r.recoil);
        let look = smooth(0., 1., r.look);
        let bias = if hash(id + 133) < 0.5 { 1. } else { -1. };
        // Keep the same hand up as a guest lets go of a flute to run.
        let lead = if super::carries_flute(id) { -1. } else { bias };
        let duck = hash(id + 18);
        let front = if duck < 0.5 { 1. } else { -1. };
        let reach = smooth(0.13, 0.86, hash(id + 114));
        let age = (time - r.start).max(0.);
        let phase = age * (3.2 + 1.5 * hash(id + 20)) + 2.39 * id as f32;
        let beat = (phase + 0.65 * (phase * 0.58).sin()).sin();
        let follow = (0.82 * phase + 0.9 + 3.6 * m.travel).sin();
        let wait = 0.14 + 0.51 * hash(id + 196);
        let release = smooth(wait, wait + 0.44, age) * (1. - 0.47 * kick);
        // Flex under load without dragging either planted shoe. Re-solve
        // each leg to its captured ankle, preserving the ankle's rotation.
        let side = if m.offhand { -1. } else { 1. };
        let drive = punch(m.swing) * r.guard;
        // Settle over one hip, bring the leading shoulder around and
        // give the weight back to the committed strike at full extension.
        let ready = r.guard * look * (1. - drive.max(0.));
        let poise = front * ready * (0.64 + 0.36 * beat) * (1.25 - 0.62 * reach);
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
                        + 0.055 * bias * brace
                        - 0.085 * poise * brace,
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
        let bend = if r.loud { 0.12 + 0.186 * duck } else { -0.167 };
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
            *joint *=
                Quat::from_rotation_y(0.105 * r.turn * look - 0.161 * side * drive - 0.081 * poise)
                    * Quat::from_rotation_x(curl / 3.)
                    * Quat::from_rotation_z(
                        bias * (0.052 * kick + 0.017 * r.cover + 0.042 * r.brace)
                            + 0.047 * grief.fold
                            + 0.019 * grief.sway
                            + 0.039 * side * drive
                            + 0.022 * poise,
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
                    + 0.022 * grief.tremor)
                    + 0.079 * poise
                    + 0.069 * bias * kick * (1. - r.guard),
            );
            if (side < 0.) == m.offhand {
                // Lift under the chin as the distance closes. The shorter
                // guests need more clavicle travel to reach eye level.
                let shrug = (1.73 - self.rest[26].y).max(0.) * 1.85 * crowded;
                self.local[shoulder] *= Quat::from_rotation_y(-0.205 * side * drive)
                    * Quat::from_rotation_z((0.205 + shrug) * side * drive);
            }
        }
        // Squint at a report without losing the sight line during a volley.
        let squint = 0.04 + kick * (0.31 + 0.14 * reach) * (1. - 0.65 * r.guard);
        for (lid, sign) in [(33, 1.), (34, -1.)] {
            self.offset[lid] =
                self.offset[lid].lerp(vec3(0., -0.0186, sign * 0.0075) * squint, look.max(kick));
        }
        self.offset[35].y += look * (0.003 - 0.006 * r.guard) - 0.0015 * ready * (beat + reach);
        self.offset[36] *= 1. - look;
        self.offset[37] *= 1. - look;
        let jaw =
            1. - r.guard * (0.94 - 0.45 * drive.max(0.)) + ready * reach * (0.22 + 0.18 * beat);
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
        Reflex {
            r,
            lead,
            front,
            reach,
            beat,
            follow,
            release,
        }
    }

    /// The toes stay where they were standing. The knees come down in front
    /// of them and the back bends over whoever is lying there.
    pub(super) fn kneel(&mut self, grief: Grief, reach: bool) {
        const KNEE: f32 = 0.065;
        const BALL: Vec3 = vec3(0., 0.02, 0.13);
        let down = grief.down;
        if down <= 0. {
            return;
        }
        let into = self.base.inverse();
        let sole = [30, 27].map(|upper| into * self.world[upper + 2]);
        let thigh = self.rest[30].distance(self.rest[31]);
        let shin = self.rest[31].distance(self.rest[32]);
        let hip = into.transform_point3(self.world[30].w_axis.truncate()).y;
        self.offset[1] += vec3(0., KNEE + thigh - hip, 0.93 * shin) * down;
        let bow = if reach { 0.82 } else { 0.4 } * down;
        for joint in &mut self.local[2..=4] {
            *joint *= Quat::from_rotation_x(bow / 3.);
        }
        self.local[25] *= Quat::from_rotation_x(-0.3 * bow);
        self.forward(0, BONES);
        for (ankle, upper) in sole.into_iter().zip([30, 27]) {
            // Roll over the ball of the foot as the heel comes up.
            let at = ankle.w_axis.truncate();
            let ball = vec3(at.x, 0., at.z) + BALL;
            let roll = Quat::from_rotation_x(1.12 * down);
            let frame = (into * self.world[1]).inverse();
            let to = frame.transform_point3(ball + roll * (at - ball));
            let lower = self.chain(
                upper,
                self.rest[upper + 2] - self.rest[upper + 1],
                to - (self.rest[upper] - self.rest[1]),
                frame.transform_vector3(vec3(0., -0.35, 1.)),
            );
            self.local[upper + 2] =
                lower.inverse() * (Quat::from_mat4(&frame) * roll * Quat::from_mat4(&ankle));
        }
        self.forward(27, 33);
    }

    // The idle flute vanishes on the first step. Ease out of the grip
    // even if the other hand is already at the ear.
    pub(super) fn release_flute(&mut self, reflex: Reflex, m: &Motion, time: f32, at: Vec3) {
        let r = reflex.r;
        let keep = (1. - smooth(0.48, 0.92, time - r.start))
            * (1. - smooth(0.10, 1., m.gait.max(r.run).max(r.guard)));
        if keep > 0. {
            let prior: [_; 9] = std::array::from_fn(|j| self.local[6 + j]);
            self.arm(
                1,
                Some(at),
                Some(super::Grasp::Carry(Held::Flute, 0.)),
                0.,
                0.,
            );
            for (q, from) in self.local[6..15].iter_mut().zip(prior) {
                *q = from.slerp(*q, keep);
            }
            self.forward(6, 15);
        }
    }

    /// "Look!" One arm goes out towards it. The other takes hold of whoever
    /// is standing there.
    pub(super) fn point_out(&mut self, reflex: Reflex, held: Option<Held>, grief: Grief) {
        let r = reflex.r;
        if held.is_none() && r.partner {
            // The other hand goes to them.
            self.lay_hand(usize::from(reflex.lead < 0.), r.at, grief.down);
            return;
        }
        let Some((_, friend)) = r.friend.filter(|_| r.point > 0. && held.is_none()) else {
            return;
        };
        let near = usize::from(self.base.inverse().transform_point3(friend).x > 0.);
        let amount = smooth(0., 1., r.point);
        for side in 0..2 {
            let upper = [16, 6][side];
            let shoulder = self.world[upper].w_axis.truncate();
            let at = if side == near {
                friend
            } else {
                shoulder + (r.at - shoulder).normalize_or_zero() * 0.7
            };
            self.lay_hand(side, at, amount);
        }
    }

    // An open hand, resting on or stretched towards a point in the world.
    fn lay_hand(&mut self, side: usize, at: Vec3, amount: f32) {
        if amount <= 0. {
            return;
        }
        let upper = [16, 6][side];
        let prior: [_; 9] = std::array::from_fn(|j| self.local[upper + j]);
        self.arm(side, Some(at), None, 0., 0.);
        for q in &mut self.local[upper + 3..upper + 6] {
            *q = Quat::IDENTITY.slerp(*q, 0.3);
        }
        for (q, from) in self.local[upper..upper + 9].iter_mut().zip(prior) {
            *q = from.slerp(*q, amount);
        }
        self.forward(upper, upper + 9);
    }

    pub(super) fn cover_face(
        &mut self,
        reflex: Reflex,
        held: Option<Held>,
        grief: Grief,
        m: &Motion,
    ) {
        let Reflex {
            r,
            lead,
            front,
            reach,
            beat,
            follow,
            release,
        } = reflex;
        if r.cover <= 0. {
            return;
        }
        let lead = match held {
            Some(Held::Bouquet | Held::Camera) => 1.,
            Some(Held::Flute) => -1.,
            Some(_) => return,
            None => lead,
        };
        let witness = matches!(held, None | Some(Held::Flute)) && !r.partner;
        let ears = r.ears && witness;
        let swing = punch(m.swing);
        for (upper, side) in [(6, 1.), (16, -1.)] {
            if held.is_some() && side != lead {
                continue;
            }
            let amount = if side == lead {
                smooth(0., 0.89, r.cover)
            } else {
                smooth(0.075 + 0.22 * reach, 1., r.cover) * (1. - r.run)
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
            let mut down = vec3(side * 0.185, -0.33, 0.155);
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
            if witness && r.guard < 1. {
                if side == lead {
                    // The shielding hand can slide to the cheek to listen.
                    let slide = release * (0.26 + 0.74 * reach);
                    if ears {
                        target += vec3(
                            side * (0.012 + 0.014 * follow),
                            -0.144 + 0.031 * beat,
                            0.112,
                        ) * slide;
                        guard = guard.slerp(align(vec3(-side * 0.77, 0.64, 0.28), -Vec3::Z), slide);
                    } else {
                        target += vec3(side * 0.058, -0.096 + 0.022 * beat, 0.017 * follow) * slide;
                    }
                } else {
                    // Follow the chest with the free arm, so turning
                    // to look over the shoulder does not drag it around.
                    let open = if ears {
                        release + (1. - release) * reach * 0.61
                    } else {
                        1.
                    };
                    let chest = self.world[26].inverse() * self.world[4];
                    let brace = self.rest[25] - self.rest[4]
                        + vec3(
                            side * (0.042 + 0.209 * reach + 0.029 * follow),
                            -0.229 + 0.125 * reach + 0.052 * follow,
                            0.202 + 0.178 * reach + 0.033 * beat,
                        );
                    target = target.lerp(chest.transform_point3(brace), open);
                    target += vec3(side * 0.25, 0., 0.35) * (open * (1. - open));
                    let facing = align(
                        vec3(-side * (0.94 - 0.71 * reach), 0.48 + 0.42 * reach, 0.35),
                        -Vec3::Z,
                    );
                    guard = guard.slerp(Quat::from_mat4(&chest) * facing, open);
                    down.z -= 0.21 * open * (1. - r.guard);
                }
            }
            if r.guard > 0. {
                // Turn the shoulder through the punch, not the aim point.
                // A glance aside must not send the fist past the player.
                let drive = if (side < 0.) == m.offhand { swing } else { 0. };
                // While waiting, one hand tests the distance, the other
                // protects the jaw. Gather both as the striking arm loads.
                let probe = if side == front {
                    vec3(
                        side * (0.079 + 0.132 * reach + 0.035 * follow),
                        -0.145 - 0.123 * reach + 0.056 * beat - 0.029 * m.gait,
                        0.32 - 0.145 * reach + 0.071 * beat,
                    )
                } else {
                    vec3(
                        side * (0.107 - 0.044 * reach - 0.034 * follow),
                        -0.024 - 0.142 * reach - 0.048 * follow,
                        0.158 + 0.051 * reach - 0.032 * follow,
                    )
                };
                let gather = (swing.max(0.) - 1.7 * swing.min(0.)).max(0.58 * r.recoil);
                let rest = probe.lerp(
                    vec3(side * 0.136, -0.05 - side * 0.019, 0.182 + side * 0.04),
                    gather,
                );
                let load = rest + vec3(-side * 0.112, 0.045, 0.257) * drive.min(0.);
                let low = if side == front { 1. - gather } else { 0. };
                down.z -= 0.21 * low * r.guard;
                down.x -= side * 0.125 * (1. - low) * (1. - gather) * r.guard;
                let ready = align(
                    vec3(
                        -side * (0.24 + 0.45 * reach * low),
                        1. - 0.52 * low,
                        0.33 + 0.43 * low,
                    ),
                    vec3(side * (0.33 + 0.39 * low), 0.23 * low, -1.),
                );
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
    fn waiting_guards_move_independently_and_see_through_a_report() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut high = [0; 2];
        // The three closest pursuers in the attention take.
        for id in [9, 13, 18] {
            let mut m = Motion {
                alarm: true,
                reaction: Some(fight(1.)),
                ..Default::default()
            };
            let hands = |t| {
                let p = cast.sample(id, &m, t, Default::default());
                p.palms.map(|h| p.bones[26].inverse().transform_point3(h))
            };
            let start = hands(0.);
            let mut travel = 0_f32;
            for frame in 1..=60 {
                let now = hands(frame as f32 / 30.);
                for (a, b) in now.into_iter().zip(start) {
                    travel = travel.max(a.distance(b));
                }
                let gap = now[0].y - now[1].y;
                if gap.abs() > 0.08 {
                    high[usize::from(gap < 0.)] += 1;
                }
            }
            assert!(travel > 0.06, "guest {id} froze in guard: {travel}");
            m.reaction.as_mut().unwrap().recoil = 1.;
            let p = cast.sample(id, &m, 1., Default::default());
            for lid in [33, 34] {
                let offset = p.bones[26].inverse() * p.bones[lid];
                assert!(offset.w_axis.y > -0.006, "guest {id} shut their eyes");
            }
        }
        assert!(high.iter().all(|&n| n > 15), "{high:?}");
    }

    #[test]
    fn witnesses_release_one_ear_and_stay_under_cover() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let mut r = Reaction::default();
        r.ears = true;
        r.loud = true;
        r.look = 1.;
        r.cover = 1.;
        r.brace = 0.65;
        let m = Motion {
            reaction: Some(r),
            alarm: true,
            ..Default::default()
        };
        for id in 8..16 {
            let head = cast.actors()[id].joints[26];
            let mut released = false;
            for frame in 12..=60 {
                let p = cast.sample(id, &m, frame as f32 / 30., Default::default());
                let [a, b] = p
                    .palms
                    .map(|h| h.distance(p.bones[26].transform_point3(head)));
                assert!(a.min(b) < 0.25, "guest {id} lost cover");
                released |= a.max(b) > 0.28;
            }
            assert!(released, "guest {id} kept both ears clamped");
        }
        let carrying = cast.sample(13, &Motion { alarm: false, ..m }, 0.4, Default::default());
        assert_eq!(carrying.held.unwrap().0, Held::Flute);
        let start = cast.sample(13, &Motion { gait: 0.217, ..m }, 0.417, Default::default());
        for (a, b) in carrying.palms.into_iter().zip(start.palms) {
            assert!(
                a.distance(b) < 0.12,
                "jump after releasing a glass: {a} to {b}"
            );
        }
    }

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
        // She runs to him now. A full captured stride stretches the hem to 1.553.
        assert!(depth < 1.56 && jump < 0.16, "depth {depth}, jump {jump}");
        assert!(lift - dip > 0.07 && lowest < 0.78, "{lift} {dip} {lowest}");
    }
}
