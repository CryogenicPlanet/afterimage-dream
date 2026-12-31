//! Seated posture at both the grand piano and banquet tables, plus party body
//! language: speaking gestures, shoulder-and-head laughter, sips that reach the
//! lips, a hand resting on a partner's back, and a waiter carrying a level tray.
use super::{Actor, Grasp, Held, Motion, Rig, smooth, stance};
use crate::{data::Gesture, geometry::hash};
use dream_scenery::piano::{BENCH_Z, SEAT_Y, STAND_Z};
use glam::{Mat4, Quat, Vec3, Vec3Swizzles, vec3};

/// Cushion top of the procedural banquet chair in `dream_scenery::furniture`.
pub(crate) const CHAIR_SEAT_Y: f32 = 0.477;
/// Linen tabletop height of the round banquet tables.
pub(crate) const TABLE_Y: f32 = 0.78;

/// Which seated kinematics to run through the shared solver.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SeatKind {
    Piano,
    Chair,
}

impl SeatKind {
    pub(super) fn for_motion(m: &Motion) -> Self {
        if m.gesture == Gesture::Sit {
            Self::Chair
        } else {
            Self::Piano
        }
    }
}

/// Smooth sit-bend weight. For banquet chairs, the lowest quarter of `seated`
/// is the upright step beside the chair; above that, the hips lower onto the
/// velvet cushion.
pub(super) fn sit_weight(m: &Motion) -> f32 {
    if m.seated <= 0. {
        return 0.;
    }
    match SeatKind::for_motion(m) {
        SeatKind::Piano => m.seated * m.seated * (3. - 2. * m.seated),
        SeatKind::Chair => smooth(0.24, 1., m.seated),
    }
}

/// Which unnamed guests hold a champagne flute (about a third of the room,
/// including both seated and standing guests, excluding the waiter).
pub(super) fn carries_flute(id: usize, m: &Motion) -> bool {
    !m.tray && super::carries_flute(id)
}

/// Seated posture cycle: slow transitions between leaning in, sitting upright,
/// and leaning back against the medallion backrest.
#[derive(Clone, Copy)]
pub(super) struct ChairMood {
    /// Positive leans forward toward the table; negative reclines slightly.
    pub(super) lean: f32,
    /// Horizontal torso twist toward the person being watched.
    pub(super) twist: f32,
    /// 0 = hands on table, 1 = one hand on table / one in lap, 2 = leaning back
    /// with folded arms or hands in lap.
    pub(super) mode: usize,
    pub(super) hand_blend: f32,
    /// Dominant gesturing hand when speaking (0 = right, 1 = left).
    pub(super) lead: usize,
}

pub(super) fn chair_mood(id: usize, m: &Motion, time: f32) -> ChairMood {
    let period = 14. + 7. * hash(id * 13 + 5);
    let phase = time / period + 11. * hash(id * 19 + 3);
    let slot = phase as usize;
    let t = phase.fract() * period;
    let next_blend = smooth(period - 2.2, period, t);

    let pick = |s: usize| (hash(s * 31 + id * 17 + 9) * 3.) as usize;
    let mode_a = pick(slot).min(2);
    let mode_b = pick(slot + 1).min(2);
    let target_lean = |mode: usize| match mode {
        0 => 0.125,
        1 => 0.045,
        _ => -0.072,
    };
    let mut lean =
        target_lean(mode_a) + (target_lean(mode_b) - target_lean(mode_a)) * next_blend;
    // Speakers lean slightly in; laughing guests rock slightly back.
    lean += 0.055 * m.social - 0.068 * m.laugh;
    lean = lean.clamp(-0.095, 0.175);

    // Twist shoulders naturally toward whoever holds attention across or beside the table.
    let mut twist = 0.;
    if m.attention > 0.05 {
        let delta = m.look_at.xz() - m.pos;
        if delta.length_squared() > 0.04 {
            let diff = delta.x.atan2(delta.y) - m.yaw;
            let rel = diff.sin().atan2(diff.cos());
            twist = (rel * 0.42).clamp(-0.34, 0.34) * m.attention;
        }
    }
    let hand_blend = smooth(0., 1.4, t) * smooth(period, period - 1.4, t);
    ChairMood {
        lean,
        twist,
        mode: mode_a,
        hand_blend: 0.35 + 0.65 * hand_blend,
        lead: usize::from(hash(id * 7 + slot * 3) < 0.5),
    }
}

/// Exact stature scale applied to extra guests (`id >= 16`) in `wardrobe.rs`.
/// Kept in lockstep with `stance::stature` so seated hips, feet, hands and
/// glasses land accurately on cushions and tablecloths across all builds.
fn stature_scale(id: usize, collapse: f32) -> Vec3 {
    if id < 16 {
        return Vec3::ONE;
    }
    let up = 1. - smooth(0., 0.3, collapse);
    let own = |k: usize| (hash(id * 41 + k) - 0.5) * up;
    let tall = 1. + (stance::tall(id) - 1.) * up;
    let wide = 1. + 0.10 * own(2) + 0.4 * (tall - 1.);
    let deep = wide + 0.07 * own(3);
    vec3(wide, tall, deep)
}
/// Unified seated root translation shared by the piano bench and banquet chairs.
pub(super) fn seat_root(
    id: usize,
    m: &Motion,
    actor: &Actor,
    time: f32,
    step: f32,
    sit: f32,
    root: Vec3,
) -> Vec3 {
    let hip = (actor.joints[27].y + actor.joints[30].y) * 0.5;
    match SeatKind::for_motion(m) {
        SeatKind::Piano => root.lerp(
            vec3(
                0.016 * step.sin(),
                SEAT_Y + 0.092 - hip,
                STAND_Z - BENCH_Z + 0.138,
            ),
            sit,
        ),
        SeatKind::Chair => {
            let mood = chair_mood(id, m, time);
            let scale = stature_scale(id, m.collapse);
            let sway = 0.012 * (time * 0.72 + id as f32 * 1.9).sin() + 0.022 * mood.twist;
            // Divide cushion target by stature so tall/short/deep guests all
            // land squarely on the velvet cushion after `stance::stature` scales bones.
            let seat_y = (CHAIR_SEAT_Y + 0.086) / scale.y;
            root.lerp(vec3(sway / scale.x, seat_y - hip, -0.056 / scale.z), sit)
        }
    }
}

/// Sip factor in [0, 1] for both standing and seated flute holders.
pub(super) fn sip_amount(id: usize, m: &Motion, time: f32, sit: f32) -> f32 {
    if !carries_flute(id, m) || m.alarm || m.dance > 0.01 || m.gait > 0.05 || m.gesture == Gesture::Pose {
        return 0.;
    }
    let settled = if sit > 0.5 && m.gesture == Gesture::Sit {
        sit
    } else {
        m.ease
    };
    let period = 8.2 + 4.4 * hash(id * 7 + 3);
    let t = (time / period + 13. * hash(id * 11 + 61)).fract() * period;
    // Raise smoothly, hold briefly at the lips, then lower cleanly.
    let curve = smooth(0., 1.05, t) * smooth(3.35, 2.2, t);
    curve * settled * (1. - m.social) * (1. - m.laugh)
}

impl Rig<'_> {
    /// Unified seated spine and leg IK solve used for both the pianist and
    /// dinner guests at the round banquet tables.
    pub(super) fn apply_seat(
        &mut self,
        id: usize,
        m: &Motion,
        time: f32,
        beat: f32,
        sit: f32,
        root: Vec3,
    ) {
        for joint in &mut self.local {
            *joint = joint.slerp(Quat::IDENTITY, sit);
        }
        match SeatKind::for_motion(m) {
            SeatKind::Piano => {
                for joint in &mut self.local[2..=4] {
                    *joint *= Quat::from_rotation_x(sit * (0.142 - 0.01 * (beat * 0.5).sin()));
                }
                self.local[3] *= Quat::from_rotation_z(0.05 * sit * (beat * 0.34).sin());
                for (j, upper) in [30, 27].into_iter().enumerate() {
                    let sign = j as f32 * 2. - 1.;
                    let rest = self.rest[upper + 2] - self.rest[upper];
                    let delta = vec3(
                        rest.x - sign * 0.024 * sit,
                        rest.y - root.y,
                        rest.z + (0.155 + 0.058 * sign) * sit - root.z,
                    );
                    let lower = self.chain(
                        upper,
                        self.rest[upper + 2] - self.rest[upper + 1],
                        delta,
                        vec3(0.19 * sign, 0., 1.),
                    );
                    self.local[upper + 2] = lower.inverse() * Quat::from_rotation_y(sign * 0.08);
                }
            }
            SeatKind::Chair => {
                let mood = chair_mood(id, m, time);
                let pitch = sit * mood.lean;
                let twist = sit * mood.twist;
                let roll = -0.028 * twist;
                for (joint, share) in [(2, 0.30), (3, 0.36), (4, 0.34)] {
                    self.local[joint] *= Quat::from_rotation_y(twist * share)
                        * Quat::from_rotation_x(pitch * share)
                        * Quat::from_rotation_z(roll * share);
                }
                // Counter-pitch neck slightly so eyes stay level while leaning in or back.
                self.local[25] *= Quat::from_rotation_x(-0.55 * pitch);

                // Seeded asymmetric feet flat on the floor, inside the chair's front legs
                // and well behind the tablecloth skirt.
                let s0 = hash(id * 37 + 11);
                let s1 = hash(id * 53 + 7);
                let scale = stature_scale(id, m.collapse);
                let short = self.rest[27].y < 0.93;
                let base_z = if short { 0.295 } else { 0.32 };
                for (j, upper) in [30, 27].into_iter().enumerate() {
                    let sign = j as f32 * 2. - 1.;
                    let rest = self.rest[upper + 2] - self.rest[upper];
                    let stagger = if (id % 2 == 0) == (j == 0) { -0.042 } else { 0.036 };
                    let foot_x = sign * (0.112 + 0.034 * s1) / scale.x;
                    let foot_z = (base_z + stagger + 0.026 * (s0 - 0.5)) / scale.z;
                    let delta = vec3(
                        rest.x + (foot_x - self.rest[upper + 2].x - root.x) * sit,
                        rest.y - root.y,
                        rest.z + (foot_z - self.rest[upper + 2].z - root.z) * sit,
                    );
                    let pole = vec3(sign * (0.20 + 0.12 * s1), 0.14, 1.);
                    let lower = self.chain(
                        upper,
                        self.rest[upper + 2] - self.rest[upper + 1],
                        delta,
                        pole,
                    );
                    let toe_out = sign * (0.06 + 0.12 * hash(id * 17 + j * 5));
                    self.local[upper + 2] = lower.inverse() * Quat::from_rotation_y(toe_out);
                }
            }
        }
    }

    /// Laugh with shoulders, chest, head and face (standing or seated).
    pub(super) fn apply_laugh(&mut self, id: usize, m: &Motion, time: f32) {
        let l = m.laugh;
        if l < 0.005 || m.alarm || m.collapse > 0. {
            return;
        }
        let ph = id as f32 * 2.71;
        let pulse = (time * 16.5 + ph).sin();
        let bounce = 0.5 + 0.5 * pulse;
        // Shoulders lift and chuckle up and down.
        for (clavicle, sign) in [(5, 1.), (15, -1.)] {
            self.local[clavicle] *= Quat::from_rotation_z(-sign * (0.065 + 0.042 * bounce) * l)
                * Quat::from_rotation_x(-0.03 * bounce * l);
        }
        // Upper chest rocks gently with the laugh.
        self.local[3] *= Quat::from_rotation_x((-0.035 + 0.025 * pulse) * l);
        self.local[4] *= Quat::from_rotation_x((-0.03 + 0.02 * pulse) * l);
        // Head tilts slightly back and shakes subtly with amusement.
        self.local[26] *= Quat::from_rotation_x((-0.115 + 0.038 * pulse) * l)
            * Quat::from_rotation_y(0.048 * (time * 8.2 + ph).sin() * l)
            * Quat::from_rotation_z(0.045 * (time * 6.1 + ph).cos() * l);
    }

    /// Drape a fitted dress over seated thighs so the hem does not cut down
    /// through the chair seat.
    pub(super) fn seated_skirt(&self, m: &Motion, pelvis: Mat4, sit: f32) -> Mat4 {
        let fold = smooth(0.15, 0.85, sit);
        if fold <= 0.001 || m.collapse > 0.13 {
            return pelvis;
        }
        let yaw = Quat::from_rotation_y(m.yaw);
        let hip = self.world[1].w_axis.truncate();
        let knees = (self.world[28].w_axis + self.world[31].w_axis).truncate() * 0.5;
        let leg = yaw.inverse() * (knees - hip);
        let pitch = (-leg.z).atan2((-leg.y).max(0.08)) * 0.94;
        // Sitting pulls the hem up. The cushion presses on the back of the
        // skirt, so the rest of it lies higher over the thighs.
        let skirt = Mat4::from_scale_rotation_translation(
            vec3(1.16, 0.88, 0.75),
            yaw * Quat::from_rotation_x(pitch),
            hip + Vec3::Y * 0.055,
        ) * Mat4::from_translation(-self.rest[1]);
        pelvis * (1. - fold) + skirt * fold
    }

    /// Hand targets for a seated guest at a banquet table: resting on the table,
    /// resting in the lap, folding arms while leaning back, or gesturing over the
    /// table while speaking. Returns per-hand blend weights used for idle finger curl.
    pub(super) fn chair_hands(
        &mut self,
        id: usize,
        m: &Motion,
        stand: Mat4,
        time: f32,
        sit: f32,
        held_side: [bool; 2],
    ) -> [f32; 2] {
        let mood = chair_mood(id, m, time);
        let mut busy = [0.; 2];
        let ph = id as f32 * 2.13;
        let [shoulder, _hip] = [6, 27].map(|j| self.rest[j]);
        let wide = shoulder.x / 0.164;
        let scale = stature_scale(id, m.collapse);
        let table_y = TABLE_Y / scale.y;
        let seat_y = CHAIR_SEAT_Y / scale.y;

        for side in 0..2 {
            if held_side[side] {
                continue;
            }
            let out = 2. * side as f32 - 1.;
            let flip = |v: Vec3| vec3(v.x * out, v.y, v.z);
            let speaking_hand = m.social > 0.25 && (side == mood.lead || held_side[1 - side]);
            let s = hash(id * 29 + side * 13 + 3);

            let (at_stand, grasp) = if speaking_hand {
                // Conversational emphasis above the tablecloth, elbows bent comfortably.
                let wave = (time * 3.1 + ph).sin();
                let beat = (time * 5.2 + ph * 1.4).cos();
                let at = vec3(
                    out * (0.135 + 0.045 * wave) / scale.x,
                    table_y + (0.115 + 0.048 * beat.abs()) / scale.y,
                    (0.31 + 0.05 * wave) / scale.z,
                );
                (
                    at,
                    Grasp::Rest {
                        finger: flip(vec3(-0.35, 0.22 + 0.16 * beat, 0.90)),
                        thumb: flip(vec3(0.05, 0.98, 0.15)),
                        pole: flip(vec3(0.68, -0.85, -0.35)),
                        bend: 0.24 + 0.12 * (0.5 + 0.5 * wave),
                    },
                )
            } else if mood.mode == 2 && !held_side[0] && !held_side[1] {
                // Leaning back with loosely folded arms across the midsection.
                let first = side == mood.lead;
                let y_mid = seat_y + (0.34 + if first { 0.032 } else { -0.018 }) / scale.y;
                let at = vec3(
                    -out * 0.11 * wide,
                    y_mid,
                    if first { 0.21 } else { 0.185 },
                );
                (
                    at,
                    Grasp::Rest {
                        finger: flip(vec3(-1., if first { 0.14 } else { 0.02 }, -0.22)),
                        thumb: flip(vec3(0., 1., 0.25)),
                        pole: flip(vec3(0.58, -1., 0.05)),
                        bend: 0.34,
                    },
                )
            } else if mood.mode == 0 || (mood.mode == 1 && side == mood.lead) {
                // Forearm/hand resting calmly on the white linen with bent elbows.
                let twist_z = -0.035 * mood.twist * out;
                let at = vec3(
                    out * (0.16 + 0.04 * s) / scale.x,
                    (TABLE_Y + 0.022) / scale.y,
                    (0.440 + 0.028 * s + twist_z).clamp(0.425, 0.475) / scale.z,
                );
                (
                    at,
                    Grasp::Rest {
                        finger: flip(vec3(-0.34, -0.08, 0.93)),
                        thumb: flip(vec3(-0.92, 0.22, 0.25)),
                        pole: flip(vec3(0.82, -0.78, -0.32)),
                        bend: 0.28,
                    },
                )
            } else {
                // Palm down on the thigh, or on the skirt over it.
                let cloth = if id % 2 == 0 { 0.022 } else { 0. };
                let at = vec3(
                    out * (0.120 + 0.03 * s),
                    seat_y + 0.186 + cloth,
                    0.185 + 0.06 * s,
                );
                (
                    at,
                    Grasp::Rest {
                        finger: flip(vec3(-0.42, -0.12, 0.90)),
                        thumb: flip(vec3(-0.90, 0.10, -0.40)),
                        pole: flip(vec3(0.84, -0.78, -0.25)),
                        bend: 0.36,
                    },
                )
            };

            let arm = [16, 6][side];
            let clip: [Quat; 9] = std::array::from_fn(|j| self.local[arm + j]);
            let world = stand.transform_point3(at_stand);
            self.arm(side, Some(world), Some(grasp), 0., 0.);
            let share = sit * if speaking_hand { 0.92 } else { mood.hand_blend };
            for (j, clip) in clip.into_iter().enumerate() {
                self.local[arm + j] = clip.slerp(self.local[arm + j], share);
            }
            self.forward(arm, arm + 9);
            busy[side] = share;
        }
        busy
    }

    /// Standing conversational hand gestures while speaking (`m.social > 0.2`),
    /// so speakers do not hold frozen arms while explaining something.
    pub(super) fn speak_gestures(
        &mut self,
        id: usize,
        m: &Motion,
        time: f32,
        free: [f32; 2],
    ) -> [f32; 2] {
        let mut busy = [0.; 2];
        if m.social < 0.05 || m.seated > 0. || m.gait > 0.15 || m.alarm || m.dance > 0.02 {
            return busy;
        }
        let ph = id as f32 * 1.93;
        // The other hand takes over every few seconds, and never in one frame.
        let turn = time / 4.5;
        let left = |n: usize| f32::from(u8::from(hash(id * 11 + n) < 0.55));
        let left = left(turn as usize)
            + (left(turn as usize + 1) - left(turn as usize)) * smooth(0.85, 1., turn.fract());
        let [shoulder, hip] = [6, 27].map(|j| self.rest[j]);
        let base = self.base;

        for side in 0..2 {
            let allow = free[side] * smooth(0., 1., m.social);
            if allow < 0.05 {
                continue;
            }
            // Usually gesture with one lead hand; the second hand joins gently on emphasis.
            let lead = if side == 1 { left } else { 1. - left };
            let second = 0.45 * smooth(0.25, 0.85, (time * 0.9 + ph).sin().abs());
            let accent = second + (0.88 - second) * lead;
            let share = allow * accent;
            if share < 0.05 {
                continue;
            }
            let out = 2. * side as f32 - 1.;
            let flip = |v: Vec3| vec3(v.x * out, v.y, v.z);
            let wave = (time * 2.85 + ph + side as f32 * 1.3).sin();
            let beat = (time * 4.6 + ph).cos();
            let at = vec3(
                out * (0.115 + 0.048 * wave),
                hip.y + (shoulder.y - hip.y) * (0.38 + 0.14 * beat.abs()),
                0.245 + 0.052 * wave,
            );
            let grasp = Grasp::Rest {
                finger: flip(vec3(-0.42, 0.24 + 0.16 * beat, 0.88)),
                thumb: flip(vec3(0.08, 0.96, 0.20)),
                pole: flip(vec3(0.58, -0.90, -0.38)),
                bend: 0.26 + 0.12 * (0.5 + 0.5 * wave),
            };
            let arm = [16, 6][side];
            let clip: [Quat; 9] = std::array::from_fn(|j| self.local[arm + j]);
            self.arm(side, Some(base.transform_point3(at)), Some(grasp), 0., 0.);
            for (j, clip) in clip.into_iter().enumerate() {
                self.local[arm + j] = clip.slerp(self.local[arm + j], share);
            }
            self.forward(arm, arm + 9);
            busy[side] = share;
        }
        busy
    }

    /// Place one hand warmly on a nearby standing partner's mid-back.
    pub(super) fn touch_partner_back(&mut self, m: &Motion, occupied: [bool; 2]) -> [f32; 2] {
        let mut busy = [0.; 2];
        if m.partner_blend < 0.01
            || m.partner_side == 0
            || m.seated > 0.
            || m.alarm
            || m.gait > 0.12
            || m.dance > 0.02
            || m.collapse > 0.
        {
            return busy;
        }
        let side = usize::from(m.partner_side > 0);
        if occupied[side] {
            return busy;
        }
        let sign = side as f32 * 2. - 1.;
        let shoulder = self.world[[16, 6][side]].w_axis.truncate();
        let delta = m.partner_back - shoulder;
        let dist = delta.length();
        // Guard against impossible reach if the partner stepped away on the same frame.
        if dist > 0.78 || dist < 0.15 {
            return busy;
        }
        let target = shoulder + delta * (dist.min(0.58) / dist);
        let grasp = Grasp::Rest {
            finger: vec3(sign * 0.94, 0.06, 0.28),
            thumb: vec3(0., 1., 0.08),
            pole: vec3(sign * 0.42, -0.85, -0.68),
            bend: 0.18,
        };
        let arm = [16, 6][side];
        let clip: [Quat; 9] = std::array::from_fn(|j| self.local[arm + j]);
        self.arm(side, Some(target), Some(grasp), 0., 0.);
        let share = m.partner_blend * (1. - m.gait * 6.).clamp(0., 1.);
        for (j, clip) in clip.into_iter().enumerate() {
            self.local[arm + j] = clip.slerp(self.local[arm + j], share);
        }
        self.forward(arm, arm + 9);
        busy[side] = share;
        busy
    }

    /// Waiter's level serving tray held on the flat left palm, with the right
    /// hand resting neatly behind the back while paused to serve.
    pub(super) fn waiter_tray(
        &mut self,
        m: &Motion,
        stand: Mat4,
        time: f32,
    ) -> (Held, Mat4, Option<Vec3>) {
        let shoulder_y = self.rest[6].y;
        // Dampen walk bob so champagne flutes stay steady and vertical.
        let bob = 0.005 * (time * 3.8).sin() * (1. - 0.5 * m.gait);
        let offer = 0.055 * (1. - m.gait);
        let local = vec3(0.245, shoulder_y - 0.205 + bob, 0.295 + offer);
        let mut tray_world = stand.transform_point3(local);
        // Place the flat palm cleanly underneath the platter with fingers
        // angled slightly downward and uncurled so fingertips stay below the rim.
        let palm_world = tray_world - Vec3::Y * 0.046;

        let grasp = Grasp::Rest {
            finger: vec3(0.06, -0.18, 0.98),
            thumb: vec3(1., -0.10, 0.06),
            pole: vec3(0.28, -1., -0.25),
            bend: -0.16,
        };
        self.arm(1, Some(palm_world), Some(grasp), 0., 0.);
        // Flatten the thumb out from the default opposition curl in `arm()`.
        self.local[8 + 4] = Quat::IDENTITY;
        self.local[8 + 5] = Quat::IDENTITY;
        self.local[8 + 6] = Quat::IDENTITY;
        self.forward(8, 15);
        // Guarantee the silver platter clears every left-hand joint plus actual
        // fingertip and thumbtip extent so no finger can pierce the tray surface.
        let finger_tip = self.world[11].transform_point3(self.rest[11] - self.rest[10]);
        let thumb_tip = self.world[14].transform_point3(self.rest[14] - self.rest[13]);
        let max_hand_y = (8..=14)
            .map(|j| self.world[j].w_axis.y)
            .chain([finger_tip.y, thumb_tip.y])
            .fold(f32::NEG_INFINITY, f32::max);
        tray_world.y = tray_world.y.max(max_hand_y + 0.022);
        let tray = Mat4::from_rotation_translation(Quat::from_rotation_y(m.yaw), tray_world);

        // When paused beside a table, tuck the free right hand neatly behind the back.
        let rest_back = smooth(0., 1., m.ease);
        if rest_back > 0.05 {
            let hip = self.rest[27];
            let behind = self.base.transform_point3(vec3(0.015, hip.y + 0.035, -0.168));
            let clip: [Quat; 9] = std::array::from_fn(|j| self.local[16 + j]);
            self.arm(
                0,
                Some(behind),
                Some(Grasp::Rest {
                    finger: vec3(0.84, -0.52, -0.12),
                    thumb: vec3(0.32, 0.55, -0.78),
                    pole: vec3(-0.72, -0.62, -0.88),
                    bend: 0.38,
                }),
                0.,
                0.,
            );
            for (j, clip) in clip.into_iter().enumerate() {
                self.local[16 + j] = clip.slerp(self.local[16 + j], rest_back);
            }
            self.forward(16, 25);
        }
        (Held::Tray, tray, Some(palm_world))
    }
}

/// Resting flute position in `body` local space, matching either a standing hold
/// or a seated dinner hold near the tablecloth edge.
pub(super) fn flute_rest(id: usize, m: &Motion, stand: Mat4, body: Mat4, sway: f32, sit: f32) -> Vec3 {
    let standing = vec3(0.114, 1.097 + sway, 0.255);
    if sit <= 0.001 || m.gesture != Gesture::Sit {
        return standing;
    }
    let s = hash(id * 41 + 17);
    let scale = stature_scale(id, m.collapse);
    // Held comfortably with a bent elbow just over the table edge.
    let seated_stand = vec3(
        (0.135 + 0.025 * s) / scale.x,
        (TABLE_Y + 0.112 + sway * 0.5) / scale.y,
        (0.315 + 0.03 * s) / scale.z,
    );
    let seated_body = body.inverse().transform_point3(stand.transform_point3(seated_stand));
    standing.lerp(seated_body, sit)
}

/// Keep a slightly wider reach when sitting on a banquet chair so the mouth is
/// reached smoothly even when the head is turned toward a neighbour.
pub(super) fn flute_sip_pose(
    mouth_world: Vec3,
    rest_body: Vec3,
    body: Mat4,
    sip: f32,
) -> (Vec3, Vec3, f32) {
    let tilt = -0.68 * sip;
    let rot = Quat::from_rotation_x(tilt);
    let mouth_body = body.inverse().transform_point3(mouth_world);
    // Flute rim is at y = +0.17, near edge at z = -0.024 in flute local space.
    let at_lips = mouth_body - rot * vec3(0., 0.17, -0.024);
    let pos = rest_body.lerp(at_lips, sip);
    // Rotate the grip offset with the stem so fingers never lose the flute during a tilt.
    let grip = rot * vec3(0.019, 0.008 * sip, 0.);
    (pos, grip, tilt)
}

/// Extra head pitch/turn nudges for sipping and seated conversation.
pub(super) fn seated_head_nudge(m: &Motion, sip: f32, sit: f32) -> (f32, f32) {
    let pitch = -0.14 * sip + 0.025 * sit * (1. - m.laugh);
    let yaw = 0.;
    (pitch, yaw)
}

/// Keep standing posture relaxed while idle, watching, or applauding.
pub(crate) fn calm_for_ease(m: &Motion) -> bool {
    matches!(m.gesture, Gesture::Idle | Gesture::Watch | Gesture::Applause)
        && !m.alarm
        && m.gait < 0.04
        && m.dance < 0.02
        && m.seated == 0.
        && m.collapse == 0.
        && m.lean == 0.
        && m.reaction.is_none()
        && [m.swing, m.warning, m.shove].iter().all(|x| *x == 0.)
}
