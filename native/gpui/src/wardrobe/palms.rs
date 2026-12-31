//! One raised palm is a request for space. The second hand gathers
//! underneath it before the guest puts their weight through both palms.
use super::{BONES, Held, Motion, PALETTE, Rig, hand_frame, smooth};
use glam::{Mat3, Mat4, Quat, Vec3, Vec4, vec3, vec4};

#[derive(Clone, Copy)]
pub(super) struct Boundary {
    lead: f32,
    pub(super) stop: f32,
    gather: f32,
    free: f32,
    drive: f32,
}

impl Boundary {
    pub(super) fn sample(m: &Motion, held: Option<Held>) -> Option<Self> {
        if m.warning <= 0. && m.shove <= 0. {
            return None;
        }
        let lead = match held {
            Some(Held::Flute) => -1.,
            None | Some(Held::Camera | Held::Bouquet) => 1.,
            _ => return None,
        };
        let push = if held.is_none() {
            m.shove * (1. - m.seated)
        } else {
            0.
        };
        Some(Self {
            lead,
            stop: m.warning.max(push).clamp(0., 1.),
            // Gather the free hand before driving with both shoulders.
            free: if held.is_none() { 1. - m.seated } else { 0. },
            gather: smooth(0., 0.76, push),
            drive: smooth(0.47, 1., push),
        })
    }
}

impl Rig<'_> {
    pub(super) fn brace_for_push(&mut self, b: Boundary, m: &Motion) {
        let room = 1. - self.crowded(m);
        let gait = m.gait;
        let load = b.gather * (1. - b.drive) * (1. - 0.48 * room);
        let shift = vec3(
            -0.026 * load,
            -0.092 * load - 0.026 * b.drive,
            -0.069 * load + (0.083 + 0.026 * room) * b.drive,
        ) * (1. - gait);
        if shift.y < -0.0001 {
            self.plant(shift, Quat::from_rotation_x(-0.14 * load), 0.);
        }
        // Show the first hand without hunching. As the other hand comes
        // up the shoulders square, then both clavicles follow through.
        let turn = -0.095 * b.lead * b.stop * b.free * (1. - b.gather);
        let tilt = 0.068 * load + (0.142 + 0.063 * room) * b.drive;
        for spine in &mut self.local[2..=4] {
            *spine *= Quat::from_rotation_y(turn / 3.) * Quat::from_rotation_x(tilt / 3.);
        }
        self.local[25] *= Quat::from_rotation_x(-0.74 * tilt) * Quat::from_rotation_y(-turn);
        for (clavicle, side) in [(5, 1.), (15, -1.)] {
            let lift = if side == b.lead { b.stop } else { b.gather };
            self.local[clavicle] *= Quat::from_rotation_y(-side * (0.073 * lift + 0.197 * b.drive))
                * Quat::from_rotation_z(side * (0.047 * lift + 0.081 * b.drive));
        }
        self.offset[36] *= 1. - b.stop;
        self.offset[37] *= 1. - b.stop;
        self.forward(0, BONES);
    }

    // Furthest forward palm centre for this arm and hand attitude, in
    // the guest's yaw frame. Leave some bend rather than locking the elbow.
    pub(super) fn reach_z(&self, upper: usize, palm: Vec3, finger: Vec3, extension: f32) -> f32 {
        let j = self.rest;
        let length = j[upper].distance(j[upper + 1]) + j[upper + 1].distance(j[upper + 2]);
        let shoulder = self
            .base
            .inverse()
            .transform_point3(self.world[upper].w_axis.truncate());
        let hand = finger.normalize() * j[upper + 2].distance(j[upper + 3]) * 0.73;
        let delta = palm - hand - shoulder;
        shoulder.z
            + hand.z
            + ((extension * length).powi(2) - delta.x * delta.x - delta.y * delta.y)
                .max(0.)
                .sqrt()
    }

    // At body contact shorten the reach along the committed heading.
    // Never turn the punch after a player who has sidestepped.
    pub(super) fn contact_depth(&self, m: &Motion, depth: f32) -> f32 {
        let front = self.base.inverse().transform_point3(m.look_at).z;
        let near = (front - 0.166).max(0.45).min(depth);
        depth + (near - depth) * smooth(0., 0.7, m.attention) * smooth(0.1, 0.55, front)
    }

    pub(super) fn palms_out(&mut self, b: Boundary, m: &Motion) {
        let head = self
            .base
            .inverse()
            .transform_point3(self.world[26].w_axis.truncate());
        let chest = head.y - 0.164;
        let contact = |sign: f32| {
            vec3(
                0.104 * sign,
                0.075 * chest + 0.925 * 1.516 + sign * 0.009,
                0.,
            )
        };
        let upright = |sign: f32| vec3(sign * 0.092, 1., 0.205);
        // Both hands land on the same plane, even on the asymmetric idle clip.
        let depth = self
            .reach_z(6, contact(1.), upright(1.), 0.976)
            .min(self.reach_z(16, contact(-1.), upright(-1.), 0.976));
        let depth = self.contact_depth(m, depth);
        for (upper, side) in [(6, 1.), (16, -1.)] {
            let weight = if side == b.lead {
                b.stop
            } else {
                b.gather + 0.21 * b.stop * b.free * (1. - b.gather)
            };
            if weight <= 0. {
                continue;
            }
            let wrist = upper + 2;
            let frame = self.world[upper - 1].inverse() * self.base;
            let raised = vec3(
                side * 0.15,
                (head.y - 0.116).max(1.455f32.min(head.y - 0.011)),
                head.z + 0.325,
            );
            let ready = vec3(
                side * 0.138,
                raised.y - 0.078 + side * 0.014,
                head.z + 0.213,
            );
            let goal = raised
                .lerp(ready, b.gather)
                .lerp(contact(side).with_z(depth), b.drive);
            let finger = vec3(side * 0.115, 1., 0.035).lerp(upright(side), b.drive);
            let palm = (self.rest[wrist + 1] - self.rest[wrist]) * 0.73;
            let bind = hand_frame(palm, self.rest[wrist + 4] - self.rest[wrist]);
            let aim = |f, t| {
                Quat::from_mat4(&frame) * Quat::from_mat3(&(hand_frame(f, t) * bind.transpose()))
            };
            let facing = aim(finger, -side * Vec3::X);
            let reach = frame.transform_point3(goal)
                - (self.rest[upper] - self.rest[upper - 1])
                - facing * palm;
            let fore = self.rest[wrist] - self.rest[wrist - 1];
            let old = self.local[upper] * self.local[upper + 1];
            let elbow = self.local[upper] * (self.rest[upper + 1] - self.rest[upper]);
            let from = elbow + old * fore;
            let arc = 4. * weight * (1. - weight);
            let target = from.lerp(reach, weight)
                + frame.transform_vector3(vec3(side * 0.073, 0., 0.123)) * arc;
            let pole = frame.transform_vector3(vec3(side * 0.186, -0.37, -0.102));
            let prior: [_; 9] = std::array::from_fn(|j| self.local[upper + j]);
            let lower = self.chain(upper, fore, target, elbow.lerp(pole, weight));
            self.hinge_elbow(upper, lower);
            // Turn the palm on the way up through a neutral handshake.
            let midway = aim(vec3(-side * 0.19, 0., 1.), Vec3::Y);
            let start = old * self.local[wrist];
            let lift = start
                .slerp(midway, weight)
                .slerp(midway.slerp(facing, weight), weight);
            let lower = self.local[upper] * self.local[upper + 1];
            self.turn_wrist(wrist, lower.inverse() * lift, 1.);
            // Let the low hand hang loose. Spread the thumb and straighten
            // the fingers as the palm turns out, before it takes weight.
            let open = smooth(0.25, 0.92, weight);
            self.loose_hand(wrist, side, 0.21 - 0.256 * open);
            self.local[wrist + 1] = Quat::from_axis_angle(-side * bind.y_axis, 0.12 - 0.417 * open);
            self.local[wrist + 4] = Quat::from_axis_angle(side * bind.z_axis, -0.36 * open);
            for (q, prior) in self.local[upper..upper + 9].iter_mut().zip(prior) {
                *q = prior.slerp(*q, smooth(0., 0.15, weight));
            }
            self.forward(upper, upper + 9);
        }
    }

    // All four fingers share three joints in the fitted rig. Rotation alone
    // leaves the fingers fanned out, with the little finger bent past its tip.
    // These three hand-space skin transforms fit the closed knuckles, middle
    // and end segments of the four fingers together. Axes are palm normal,
    // thumb and middle finger. Translations are in metacarpal lengths.
    // `idle` first draws the fan together, as a hand with nothing in it does.
    pub(super) fn close_fingers(
        &self,
        bones: &mut [Mat4; PALETTE],
        weights: [f32; 2],
        idle: [f32; 2],
    ) {
        const FIST: [[Vec4; 3]; 3] = [
            [
                vec4(0.146, -0.248, 0.882, -0.760),
                vec4(0.064, 0.757, 0.093, -0.095),
                vec4(-0.993, 0.019, 0.192, 0.858),
            ],
            [
                vec4(-0.819, -0.118, 0.480, -0.076),
                vec4(0.048, 0.617, 0.026, -0.035),
                vec4(-0.531, 0.145, -0.615, 1.724),
            ],
            [
                vec4(-0.883, 0.052, -0.360, 1.097),
                vec4(0.013, 0.569, 0.041, -0.065),
                vec4(0.483, 0.203, -0.424, 1.127),
            ],
        ];
        for (wrist, side, weight, idle) in
            [(8, 1., weights[1], idle[1]), (18, -1., weights[0], idle[0])]
        {
            let origin = self.rest[wrist];
            let finger = self.rest[wrist + 1] - origin;
            let mut bind = hand_frame(finger, self.rest[wrist + 4] - origin);
            bind.x_axis *= -side;
            for (i, [a, b, c]) in FIST.into_iter().enumerate() {
                let flex = Mat3::from_cols(a.truncate(), b.truncate(), c.truncate()).transpose();
                let offset = vec3(a.w, b.w, c.w) * finger.length();
                let target = self.world[wrist]
                    * Mat4::from_mat3_translation(bind * flex * bind.transpose(), bind * offset)
                    * Mat4::from_translation(-origin);
                let bone = &mut bones[wrist + i + 1];
                let across = bind.y_axis;
                let narrow = across * ([-0.10, -0.20, -0.27][i] * idle);
                let gather = Mat3::IDENTITY
                    + Mat3::from_cols(across.x * narrow, across.y * narrow, across.z * narrow);
                *bone *= Mat4::from_translation(origin)
                    * Mat4::from_mat3(gather)
                    * Mat4::from_translation(-origin);
                *bone = *bone * (1. - weight) + target * weight;
            }
        }
    }
}
