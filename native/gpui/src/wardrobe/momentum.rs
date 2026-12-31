//! Bodies have weight. When a guest takes up something new, the limbs travel
//! there from where they were instead of arriving in the same frame.
use super::{BONES, CAST, EYES, Held, Motion, Pose, Wardrobe, model_id};
use glam::{Mat4, Quat, Vec3, vec3};

/// Everything below the face. The face is quick, and rides on the head.
const LIMBS: usize = 33;
/// Knuckles take a fitted shape that no rotation describes.
const KNUCKLES: [usize; 6] = [9, 10, 11, 19, 20, 21];
/// Wrists and ankles. A little turn in every joint above adds up at the end.
const ENDS: [usize; 4] = [8, 18, 29, 32];

#[derive(Clone)]
struct Stance {
    hips: Vec3,
    turn: [Quat; LIMBS],
    knuckles: [Mat4; 6],
}

/// How far a limb still is from where it should be, and how fast that changes.
#[derive(Clone, Copy, Default)]
struct Drift(Vec3, Vec3);

impl Drift {
    /// A muscle pulls all the time and never overshoots.
    fn pull(&mut self, stiff: f32, dt: f32) {
        let Self(far, fast) = *self;
        let (c, fade) = (fast + stiff * far, (-stiff * dt).exp());
        *self = Self((far + c * dt) * fade, (fast - stiff * c * dt) * fade);
    }
}

struct Guest {
    time: f32,
    spot: Vec3,
    /// Where the animation wants the body, and how fast that moves.
    aim: Stance,
    speed: [Vec3; LIMBS],
    ends: [Vec3; 4],
    reach: [Vec3; 4],
    /// What was drawn, and how fast that moves.
    drawn: Stance,
    pace: [Vec3; LIMBS],
    glide: Vec3,
    turn: [Drift; LIMBS],
    hips: Drift,
    /// The knuckles' way to go when the last change came.
    knuckles: [Mat4; 6],
    age: f32,
    stiff: f32,
    /// A new pose has appeared. One more tick will tell how fast it moves.
    startled: bool,
}

impl Guest {
    fn moving(&self) -> bool {
        self.stiff * self.age < 10.
    }
}

#[derive(Default)]
pub struct Momentum(Vec<Option<Box<Guest>>>);

/// The turn that takes `from` to `to`, the short way round. The same rotation
/// has two quaternions, and one of them says to go round the other way.
fn between(from: Quat, to: Quat) -> Vec3 {
    let q = to * from.inverse();
    let near = if q.w < 0. { -q } else { q };
    near.to_scaled_axis()
}
fn quick(v: Vec3) -> Vec3 {
    v.clamp_length_max(15.)
}

impl Momentum {
    /// A cut shows everybody where they are.
    pub fn forget(&mut self) {
        self.0.clear();
    }

    /// Carry the last drawn pose of guest `id` into this one.
    pub fn carry(&mut self, rack: &Wardrobe, id: usize, m: &Motion, time: f32, pose: &mut Pose) {
        if self.0.len() <= id {
            self.0.resize_with(id.max(CAST) + 1, || None);
        }
        let (parents, rest) = (&rack.index.parents, &rack.actors()[model_id(id)].joints);
        let bones = pose.bones;
        let within: [Mat4; LIMBS] = std::array::from_fn(|j| match parents[j] {
            ..0 => bones[j],
            p => bones[p as usize].inverse() * bones[j],
        });
        let spot = vec3(m.pos.x, m.floor, m.pos.y);
        let at = |j: usize| bones[j].transform_point3(rest[j]);
        let ends = ENDS.map(|j| at(j) - spot);
        let aim = Stance {
            hips: at(0) - spot,
            turn: within.map(|b| b.to_scale_rotation_translation().1),
            knuckles: KNUCKLES.map(|j| within[j]),
        };
        let slot = &mut self.0[id];
        let Some(g) = slot
            .as_mut()
            .filter(|g| (0. ..0.1).contains(&(time - g.time)) && g.spot.distance(spot) < 0.6)
        else {
            *slot = Some(Box::new(Guest {
                time,
                spot,
                speed: [Vec3::ZERO; LIMBS],
                ends,
                reach: [Vec3::ZERO; 4],
                pace: [Vec3::ZERO; LIMBS],
                glide: Vec3::ZERO,
                drawn: aim.clone(),
                turn: [Drift::default(); LIMBS],
                hips: Drift::default(),
                knuckles: [Mat4::ZERO; 6],
                aim,
                age: 9.,
                stiff: 9.,
                startled: false,
            }));
            return;
        };
        let dt = time - g.time;
        if dt > 0. {
            // Muscles change speed over several frames. Anything quicker is a new pose.
            // The limbs of somebody who flees are flung.
            let wild = if m.alarm { 1.5 } else { 1. };
            let mut leap = 0_f32;
            for j in 0..LIMBS {
                let step = between(g.aim.turn[j], aim.turn[j]);
                let sudden = (step - g.speed[j] * dt).length();
                if sudden > wild * (0.09 + 36. * dt * dt) && !KNUCKLES.contains(&j) {
                    leap = leap.max(sudden);
                }
                g.speed[j] = step / dt;
            }
            for (k, (new, old)) in ends.iter().zip(&g.ends).enumerate() {
                let step = *new - *old;
                let sudden = (step - g.reach[k] * dt).length();
                if sudden > wild * (0.02 + 1.2 * dt) && !(k > 1 && m.alarm) {
                    leap = leap.max(sudden * 1.6);
                }
                g.reach[k] = step / dt;
            }
            let glide = (aim.hips - g.aim.hips) / dt;
            if aim.hips.distance(g.aim.hips) > 0.03 + 2. * dt {
                leap = leap.max(0.4);
            }
            for (new, old) in aim.knuckles.iter().zip(&g.aim.knuckles) {
                if (*new - *old).to_cols_array().iter().any(|v| v.abs() > 0.12) {
                    leap = leap.max(0.2);
                }
            }
            let last = g.drawn.clone();
            if g.startled || leap > 0. {
                // Start from what was drawn. How fast the new pose moves shows one
                // tick later.
                let known = f32::from(u8::from(g.startled));
                for j in 0..LIMBS {
                    let speed = quick(g.speed[j]) * known;
                    let far = between(aim.turn[j], last.turn[j]);
                    g.turn[j] = Drift(far + speed * dt, g.pace[j] - speed);
                }
                let glide = quick(glide) * known;
                g.hips = Drift(last.hips - aim.hips + glide * dt, g.glide - glide);
                g.knuckles = std::array::from_fn(|k| last.knuckles[k] - aim.knuckles[k]);
                g.age = 0.;
                if !g.startled {
                    g.stiff = if m.alarm || m.strike.is_some() {
                        14.
                    } else {
                        10.5 - 2. * leap.min(1.)
                    };
                }
                g.startled = !g.startled;
            }
            g.age += dt;
            g.drawn = aim.clone();
            if g.moving() {
                for (turn, drift) in g.drawn.turn.iter_mut().zip(&mut g.turn) {
                    drift.pull(g.stiff, dt);
                    *turn = Quat::from_scaled_axis(drift.0) * *turn;
                }
                g.hips.pull(g.stiff, dt);
                g.drawn.hips += g.hips.0;
                let left = (1. + g.stiff * g.age) * (-g.stiff * g.age).exp();
                for (hand, gap) in g.drawn.knuckles.iter_mut().zip(&g.knuckles) {
                    *hand += *gap * left;
                }
            }
            for (j, pace) in g.pace.iter_mut().enumerate() {
                *pace = quick(between(last.turn[j], g.drawn.turn[j]) / dt);
            }
            g.glide = quick((g.drawn.hips - last.hips) / dt);
            (g.time, g.ends, g.aim) = (time, ends, aim);
        }
        g.spot = spot;
        if !g.moving() {
            return;
        }

        for j in 0..LIMBS {
            pose.bones[j] = if parents[j] < 0 {
                // Turn about the hips from outside, so a guest keeps their build.
                let by = g.drawn.turn[j] * g.aim.turn[j].inverse();
                Mat4::from_translation(spot + g.drawn.hips)
                    * Mat4::from_quat(by)
                    * Mat4::from_translation(-(spot + g.aim.hips))
                    * bones[j]
            } else {
                let parent = pose.bones[parents[j] as usize];
                if let Some(k) = KNUCKLES.iter().position(|k| *k == j) {
                    parent * g.drawn.knuckles[k]
                } else {
                    parent
                        * Mat4::from_rotation_translation(
                            g.drawn.turn[j],
                            within[j].transform_point3(rest[j]),
                        )
                        * Mat4::from_translation(-rest[j])
                }
            };
        }
        let moved = |j: usize| pose.bones[j] * bones[j].inverse();
        let (hips, head) = (moved(0), moved(26));
        for j in LIMBS..BONES {
            pose.bones[j] = head * bones[j];
        }
        pose.bones[BONES] = hips * bones[BONES];
        for eye in [EYES, EYES + 1] {
            pose.bones[eye] = head * bones[eye];
        }
        pose.chest = pose.bones[3] * bones[3].inverse() * pose.chest;
        let hands = [18, 8].map(|wrist| pose.bones[wrist] * bones[wrist].inverse());
        if let Some((kind, frame)) = &mut pose.held {
            let at = frame.w_axis.truncate();
            let side = usize::from(at.distance(pose.palms[1]) < at.distance(pose.palms[0]));
            if *kind == Held::Tray {
                let palm = pose.palms[side];
                frame.w_axis += (hands[side].transform_point3(palm) - palm).extend(0.);
            } else {
                *frame = hands[side] * *frame;
            }
        }
        for (palm, hand) in pose.palms.iter_mut().zip(hands) {
            *palm = hand.transform_point3(*palm);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data::Resources, wardrobe::Performance};
    use std::f32::consts::TAU;

    #[test]
    fn an_arm_that_turns_slowly_is_never_flung_round_the_other_way() {
        let rack = Wardrobe::load(&Resources::locate().unwrap().wardrobe).unwrap();
        let rest = &rack.actors()[model_id(9)].joints;
        let m = Motion::default();
        let mut momentum = Momentum::default();
        let mut off = 0f32;
        for tick in 0..1200 {
            let time = tick as f32 / 60.;
            let mut pose = rack.sample(9, &m, 0., Performance::default());
            let elbow = pose.bones[7].transform_point3(rest[7]);
            let turn = Mat4::from_translation(elbow)
                * Mat4::from_rotation_y(TAU * time / 20.)
                * Mat4::from_translation(-elbow);
            for bone in &mut pose.bones[7..15] {
                *bone = turn * *bone;
            }
            let wrist = pose.bones[8].transform_point3(rest[8]);
            momentum.carry(&rack, 9, &m, time, &mut pose);
            off = off.max(pose.bones[8].transform_point3(rest[8]).distance(wrist));
        }
        println!("The wrist strays {off} m from where it belongs");
        assert!(off < 0.01, "{off} m");
    }
}
