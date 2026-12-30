//! Reactions are layered over the pose already on screen. The fall has
//! its own clock so a suspended dream can reconstruct it at any point.
use super::{Motion, Rig, hand_frame, satin, smooth};
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::FRAC_PI_2;

pub(super) const RELEASE: f32 = 0.23;

// Distances from the pelvis to the back of each fitted outfit, mm.
pub(super) const SEAT: [u8; 16] = [
    106, 136, 152, 148, 155, 161, 140, 140, 138, 149, 158, 166, 147, 140, 141, 158,
];

impl Rig<'_> {
    pub(super) fn loose_hand(&mut self, wrist: usize, side: f32, bend: f32) {
        let palm = self.rest[wrist + 1] - self.rest[wrist];
        let hinge = -side * hand_frame(palm, self.rest[wrist + 4] - self.rest[wrist]).y_axis;
        for j in 1..=3 {
            self.local[wrist + j] =
                Quat::from_axis_angle(hinge, bend * if j == 3 { 0.66 } else { 1. });
        }
        self.local[wrist + 4..=wrist + 6].fill(Quat::IDENTITY);
    }

    pub(super) fn hinge_elbow(&mut self, upper: usize, lower: Quat) {
        let first = self.rest[upper + 1] - self.rest[upper];
        let second = self.rest[upper + 2] - self.rest[upper + 1];
        // Keep the elbow on its hinge, even when the forearm points
        // directly opposite its bind direction as it sweeps past the face.
        let arm = self.local[upper] * first;
        let forearm = lower * second;
        self.local[upper] =
            Quat::from_mat3(&(hand_frame(arm, forearm) * hand_frame(first, second).transpose()));
        self.local[upper + 1] = Quat::from_axis_angle(
            first.cross(second).normalize(),
            arm.angle_between(forearm) - first.angle_between(second),
        );
    }

    pub(super) fn turn_wrist(&mut self, wrist: usize, hand: Quat, land: f32) {
        // Split supination between the forearm and the wrist so
        // the cuff does not pinch closed under the turn of the palm.
        let axis = (self.rest[wrist] - self.rest[wrist - 1]).normalize();
        let twist = Quat::from_vec4((axis * axis.dot(hand.xyz())).extend(hand.w)).normalize();
        let share = Quat::IDENTITY.slerp(twist, 0.56 * land);
        self.local[wrist - 1] *= share;
        self.local[wrist] = share.inverse() * Quat::IDENTITY.slerp(hand, land);
    }

    pub(super) fn panic(&mut self, time: f32, phase: f32, collapse: f32) {
        // Keep the locomotion clip below the waist. Shoulder and wrist
        // reversals lag each other and the hands run at different rates.
        let beat = time * 12.3 + phase;
        self.local[3] *= Quat::from_rotation_x(0.23) * Quat::from_rotation_y(0.17 * beat.sin());
        self.local[26] = Quat::from_rotation_y(0.32 * (beat * 0.68).sin())
            * Quat::from_rotation_x(-0.12 + 0.17 * (beat * 1.4).sin());
        self.offset[35].y = 0.004;
        self.offset[36] = Vec3::ZERO;
        self.offset[37] = Vec3::ZERO;
        self.offset[38] = vec3(0., -0.012, -0.007) * (0.86 + 0.14 * beat.cos());
        for (upper, side) in [(6, 1.), (16, -1.)] {
            let a = beat + side * (1.25 + 0.75 * (time * 2.1 + phase).sin());
            let first = self.rest[upper + 1] - self.rest[upper];
            let second = self.rest[upper + 2] - self.rest[upper + 1];
            let reach = vec3(
                side * (0.14 + 0.205 * a.cos()),
                0.17 + 0.263 * a.sin(),
                0.231 + 0.073 * (a * 1.37).sin(),
            )
            .lerp(
                vec3(side * 0.18, -0.095, 0.30),
                smooth(0., RELEASE, collapse),
            ) * (first.length() / 0.26);
            let reach = reach.clamp_length_max((first.length() + second.length()) * 0.944);
            self.local[upper - 1] = Quat::from_rotation_z(side * (0.18 + 0.13 * a.sin()));
            let lower = self.chain(upper, second, reach, vec3(side, -0.42, -0.25));
            self.hinge_elbow(upper, lower);
            self.local[upper + 2] = Quat::from_rotation_x(0.29 * (a - 0.65).sin())
                * Quat::from_rotation_z(side * 0.23 * a.cos());
            self.loose_hand(upper + 2, side, 0.12 + 0.11 * a.cos());
        }
    }

    pub(super) fn collapse(&mut self, m: &Motion, floor: f32, model: usize, skirt: bool) {
        let seat = SEAT[model] as f32 * 0.001;
        let broad = model % 2 == 1;
        let bias = if (model + 1) % 4 < 2 { 1. } else { -1. };
        let t = m.collapse;
        let enter = smooth(0., RELEASE, t);
        let prior = self.local;
        self.local.fill(Quat::IDENTITY);
        let hips = self.rest[1];
        let yaw = Quat::from_rotation_y(m.yaw);
        // Knees give, the hips fall ballistically, then slide a little on
        // impact. Let the shoulders hit later, with the head trailing them.
        let drop = ((t - 0.05) / 0.45).clamp(0., 1.).powi(2);
        let skid = smooth(0.11, 0.68, t);
        let bump = 0.024 * (smooth(0.5, 0.54, t) - smooth(0.54, 0.62, t));
        let hip = vec3(
            bias * (if skirt { 0.032 } else { 0.062 }) * skid,
            hips.y + (seat - hips.y) * drop + bump,
            hips.z - 0.46 * skid,
        );
        let root = crate::data::xz(m.pos, floor) + yaw * (hip - hips);
        self.base = if enter < 1. {
            Mat4::from_rotation_translation(
                Quat::from_mat4(&self.base).slerp(yaw, enter),
                self.base.w_axis.truncate().lerp(root, enter),
            )
        } else {
            Mat4::from_rotation_translation(yaw, root)
        };
        let roll = smooth(0.14, 0.63, t);
        let fold = smooth(0.02, 0.4, t) - smooth(0.4, 0.715, t);
        let lag = smooth(0.08, 0.56, t) - smooth(0.56, 0.79, t);
        let turn = smooth(0.32, 0.94, t);
        self.local[1] =
            Quat::from_rotation_x(-FRAC_PI_2 * roll) * Quat::from_rotation_y(0.055 * bias * skid);
        // Spread the remaining tilt across the spine. The neck solves for
        // the height of the turned skull, independently of the fitted back.
        let back = if model == 0 {
            0.108
        } else if broad {
            0.126
        } else {
            0.116
        };
        let slope = 0.042 + (seat - back) / 0.4;
        for joint in &mut self.local[2..=4] {
            *joint = Quat::from_rotation_x(0.235 * fold - slope / 3. * roll)
                * Quat::from_rotation_y(bias * (0.053 * fold - 0.025 * roll))
                * Quat::from_rotation_z(0.042 * bias * skid);
        }
        let head = self.rest[26];
        let clearance = if broad { 0.123 } else { 0.119 };
        let neck = ((clearance - seat - (head.z - hips.z) + slope * (head.y - self.rest[3].y))
            / (head.y - self.rest[25].y))
            .clamp(-0.34, 0.29);
        self.local[25] = Quat::from_rotation_x(0.31 * lag + neck * turn);
        self.local[26] = Quat::from_rotation_x(0.33 * fold - 0.085 * turn)
            * Quat::from_rotation_z(bias * (0.21 * fold + 0.07 * turn))
            * Quat::from_rotation_y(bias * (0.26 * lag + 0.96 * turn));
        let close = smooth(0.02, 0.28, t);
        self.offset[33] = self.offset[33].lerp(vec3(0., -0.0186, 0.0075), close);
        self.offset[34] = self.offset[34].lerp(vec3(0., -0.0186, -0.0075), close);
        self.offset[35..=37].fill(Vec3::ZERO);
        self.offset[38] = vec3(0., -0.002, -0.001) * close;

        for (upper, side) in [(27, 1.), (30, -1.)] {
            let slack = (1. + side * bias) * 0.5;
            let bend = if skirt { 0.28 * slack } else { slack };
            let slide = smooth(0.27 + bend * 0.08, 0.68 + bend * 0.14, t);
            let open = smooth(0.39 + slack * 0.08, 0.86 + slack * 0.11, t);
            let joint = hip + self.local[1] * (self.rest[upper] - hips);
            let foot = self.rest[upper + 2];
            let shin = foot - self.rest[upper + 1];
            let reach = shin.length() + (self.rest[upper + 1] - self.rest[upper]).length();
            let spread = if skirt { 0.051 } else { 0.13 - slack * 0.075 };
            let heel = if broad { 0.021 + 0.010 * slack } else { 0.023 };
            let target = vec3(
                foot.x + side * (-0.055 + spread * slide),
                foot.y - heel * open + 0.044 * (slide - open) + 0.04 * open * (1. - open),
                foot.z + (reach * (0.975 - 0.068 * bend) - 0.46) * slide,
            );
            // Solve in the actor's yaw frame, then undo the pelvis rotation.
            let lower = self.chain(
                upper,
                shin,
                target - joint,
                vec3(side * (0.12 + bend * 0.93 * slide), roll, 1. - roll),
            );
            self.local[upper] = self.local[1].inverse() * self.local[upper];
            self.local[upper + 2] = lower.inverse()
                * Quat::from_rotation_x(-1.39 * open)
                * Quat::from_rotation_y(side * (0.05 + (0.51 + slack * 0.41) * open));
        }
        self.forward(0, 5);
        for (upper, side) in [(6, 1.), (16, -1.)] {
            let slack = (1. + side * bias) * 0.5;
            let swing = smooth(0.11, 0.54 + slack * 0.05, t);
            let land = smooth(RELEASE, 0.50 + slack * 0.025, t);
            let shoulder = self.world[4].transform_point3(self.rest[upper] - self.rest[4]);
            let mut height = shoulder.y - floor;
            let mut parent = yaw.inverse() * Quat::from_mat4(&self.world[4]);
            let mut lower_dir = Vec3::ZERO;
            let (elbow, wrist) = if broad {
                (0.056, 0.040)
            } else {
                (0.042, 0.030)
            };
            // Carry the hands forward as the body drops away. The two
            // elbows and wrists meet the ground at independent times.
            for j in 0..2 {
                let bone = upper + j;
                let bind = self.rest[bone + 1] - self.rest[bone];
                let (angle, sweep, contact) = if j == 0 {
                    (0.13 + 0.41 * swing, 0.42 + 0.37 * slack * swing, elbow)
                } else {
                    (
                        0.36 + 0.93 * swing,
                        0.12 + (0.10 + slack * 0.86) * swing,
                        wrist,
                    )
                };
                let down = angle
                    .cos()
                    .min((height - contact) / bind.length())
                    .clamp(-1., 1.);
                let out = (1. - down * down).sqrt();
                let dir = vec3(side * out * sweep.sin(), -down, out * sweep.cos());
                let q = Quat::from_rotation_arc(bind.normalize(), dir);
                self.local[bone] = parent.inverse() * q;
                height -= down * bind.length();
                parent = q;
                lower_dir = dir;
            }
            let wrist = upper + 2;
            let bind = hand_frame(
                self.rest[wrist + 1] - self.rest[wrist],
                self.rest[wrist + 4] - self.rest[wrist],
            );
            let finger = vec3(lower_dir.x, -0.155, lower_dir.z);
            let thumb = vec3(side * finger.z, 0.46 + 0.25 * slack, -side * finger.x);
            let palm = hand_frame(finger, thumb);
            let hand = parent.inverse() * Quat::from_mat3(&(palm * bind.transpose()));
            self.turn_wrist(wrist, hand, land);
            self.loose_hand(
                wrist,
                side,
                0.15 + 0.19 * smooth(0.44, 0.83 + slack * 0.11, t),
            );
        }
        if enter < 1. {
            for (q, old) in self.local.iter_mut().zip(prior) {
                *q = old.slerp(*q, enter);
            }
        }
    }

    // A shared skirt panel rides on both knees. Its attachment at the
    // pelvis is fixed as the hem gathers on the way down.
    pub(super) fn skirt(&self, m: &Motion, pelvis: Mat4) -> Mat4 {
        let fold = smooth(0.13, 0.35, m.collapse);
        if fold == 0. {
            return pelvis;
        }
        let yaw = Quat::from_rotation_y(m.yaw);
        let hip = self.world[1].w_axis.truncate();
        let knees = (self.world[28].w_axis + self.world[31].w_axis).truncate() * 0.5;
        if m.strike.is_some_and(|s| s.active()) {
            let frame = Quat::from_mat4(&self.world[1]);
            let aim =
                Quat::from_rotation_arc(frame * Vec3::NEG_Y, (knees - hip).normalize()) * frame;
            let spread = (self.world[28].w_axis - self.world[31].w_axis).length();
            let mut panel = Mat4::from_scale_rotation_translation(
                vec3((0.86 + spread).clamp(1., 1.43), 1., 1.12),
                aim,
                hip,
            );
            let gather = smooth(0.42, 0.19, hip.y - m.floor);
            panel.x_axis.y *= 1. - 0.71 * gather;
            panel.z_axis.y *= 1. - 0.68 * gather;
            panel.y_axis.y = panel.y_axis.y.min((hip.y - m.floor - 0.153) / 0.52);
            return pelvis * (1. - fold) + (panel * Mat4::from_translation(-self.rest[1])) * fold;
        }
        let leg = yaw.inverse() * (knees - hip);
        let gather = (leg.y / leg.length()).max(0.);
        let skirt = Mat4::from_scale_rotation_translation(
            vec3(1.18 + 0.34 * gather, 1., 1.22 + gather * 0.20),
            yaw * Quat::from_rotation_x((-leg.z).atan2(-leg.y)),
            hip,
        ) * Mat4::from_translation(-self.rest[1]);
        pelvis * (1. - fold) + skirt * fold
    }

    // The bridal train has a separate fitted mesh. Spread the hem over
    // the toes and flatten the veil under the shoulders as they land.
    pub(super) fn drape(
        &self,
        m: &Motion,
        floor: f32,
        spine: Mat4,
        feet: [Mat4; 2],
    ) -> (Mat4, Mat4) {
        if m.strike.is_some_and(|s| s.active()) {
            // Keep the waistband fixed. Aim the satin down both shins,
            // compressing its vertical spread when the skirt meets the floor.
            let enter = smooth(0.06, 0.32, m.collapse);
            let hip = self.world[1].w_axis.truncate();
            let ankles = (self.world[29].w_axis + self.world[32].w_axis).truncate() * 0.5;
            let q = Quat::from_mat4(&self.world[1]);
            let fall = (hip - ankles).try_normalize().unwrap_or(Vec3::Y);
            let tilt = smooth(0.92, 0.18, fall.y);
            let mut train = Mat4::from_quat(Quat::from_rotation_arc(q * Vec3::Y, fall) * q);
            let mut veil = spine;
            let pin = spine.transform_point3(self.rest[4]);
            veil.x_axis.y *= 1. - 0.75 * tilt;
            veil.z_axis.y *= 1. - 0.75 * tilt;
            veil.y_axis.y *= 1. - 0.92 * tilt;
            veil.w_axis = (pin - veil.transform_vector3(self.rest[4])).extend(1.);
            let highest = feet
                .into_iter()
                .zip([1., -1.])
                .map(|(foot, side)| foot.transform_point3(vec3(0.18 * side, 0.042, 0.221)).y)
                .fold(ankles.y + 0.05, f32::max);
            let clearance = (1.11 * (highest - floor)).clamp(0.19, 0.36);
            let spread = vec3(
                1. + 0.15 * tilt,
                1. - (1. - clearance) * tilt,
                1. + 0.15 * tilt,
            );
            train.x_axis = (train.x_axis.truncate() * spread).extend(0.);
            train.z_axis = (train.z_axis.truncate() * spread).extend(0.);
            let reach = (train.x_axis.y * 0.49).hypot(train.z_axis.y * 0.60);
            let hem = (ankles + (ankles - hip) * 0.21).with_y(floor + reach);
            train.w_axis = hem.extend(1.);
            train.y_axis = ((hip - hem) / self.rest[1].y).extend(0.);
            return (
                self.base * (1. - enter) + veil * enter,
                satin::hem(self.base, floor, feet) * (1. - enter) + train * enter,
            );
        }
        let tilt = smooth(0.14, 0.67, m.collapse);
        let yaw = Quat::from_rotation_y(m.yaw);
        let hem =
            crate::data::xz(m.pos, floor) + yaw * vec3(-0.024 * tilt, 0.084 * tilt, 0.55 * tilt);
        let train = Mat4::from_scale_rotation_translation(
            vec3(1. + 0.26 * tilt, 1., 1. - 0.531 * tilt),
            yaw * Quat::from_rotation_x(-1.38 * tilt),
            hem,
        );
        let veil = spine * Mat4::from_scale(vec3(1. + 0.15 * tilt, 1., 1. - 0.69 * tilt));
        let enter = smooth(0., RELEASE, m.collapse);
        if enter < 1. {
            (
                self.base * (1. - enter) + veil * enter,
                satin::hem(self.base, floor, feet) * (1. - enter) + train * enter,
            )
        } else {
            (veil, train)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::Resources,
        wardrobe::{Performance, Wardrobe},
    };
    use glam::vec2;

    #[test]
    fn hips_land_before_the_head_and_rest_holds_on_a_raised_floor() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        for (id, actor) in cast.actors().iter().enumerate() {
            let pose = |collapse, time| {
                cast.sample(
                    id,
                    &Motion {
                        pos: vec2(2., 5.),
                        floor: 3.4,
                        yaw: 1.32,
                        collapse,
                        gait: 1.,
                        travel: time * 1.6,
                        burn_for: 5.,
                        ..Default::default()
                    },
                    time,
                    Performance::default(),
                )
            };
            let hit = pose(0.5, 0.55);
            let rest = pose(1., 1.1);
            let later = pose(1., 32.);
            let height = |p: &crate::wardrobe::Pose, i: usize| {
                p.bones[i].transform_point3(actor.joints[i]).y - 3.4
            };
            assert!(height(&hit, 1) < 0.18 && height(&hit, 26) > 0.45);
            assert!(height(&hit, 28) > height(&hit, 1) + 0.15);
            assert!((0.09..0.16).contains(&height(&rest, 26)));
            assert!(rest.palms.iter().all(|p| (3.4..3.47).contains(&p.y)));
            assert!(rest.held.is_none());
            assert_eq!(rest.bones, later.bones, "actor {id} still moving");
        }
    }

    #[test]
    fn panic_raises_both_hands_without_replacing_the_stride() {
        let cast = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        for id in [0, 1, 2, 11] {
            let mut previous = None::<[Vec3; 2]>;
            let mut peak = [0_f32; 2];
            let mut low = [f32::INFINITY; 2];
            for tick in 0..80 {
                let t = tick as f32 / 60.;
                let collapse = ((tick as f32 - 59.) / 66.).max(0.);
                let pose = |burning| {
                    cast.sample(
                        id,
                        &Motion {
                            gait: 1.,
                            travel: 2.6 * t,
                            burn_for: if burning { 5. } else { 0. },
                            collapse,
                            ..Default::default()
                        },
                        t,
                        Performance::default(),
                    )
                };
                let run = pose(true);
                assert!(run.held.is_none());
                if collapse == 0. {
                    assert_eq!(&run.bones[27..33], &pose(false).bones[27..33]);
                    for (i, palm) in run.palms.iter().enumerate() {
                        peak[i] = peak[i].max(palm.y);
                        low[i] = low[i].min(palm.y);
                    }
                }
                if let Some(last) = previous {
                    for (a, b) in last.into_iter().zip(run.palms) {
                        assert!(a.distance(b) < 0.22, "arm flipped on frame {tick}");
                    }
                }
                previous = Some(run.palms);
            }
            for i in 0..2 {
                assert!(peak[i] - low[i] > 0.45);
            }
        }
    }
}
