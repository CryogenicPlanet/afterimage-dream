//! What people do with themselves when nothing is asked of them. Weight rests
//! on one leg and moves to the other every few seconds, a listener nods, and
//! idle hands fold, find a hip or straighten a cuff. All of it follows from
//! the clock, so a photograph and a reflection agree.
use super::{Grasp, Motion, Rig, smooth};
use crate::geometry::hash;
use glam::{Mat4, Quat, Vec2, Vec3, vec3};

/// Seconds that a pair of speakers give each other.
const TURN: f32 = 5.2;

/// Whether someone at `pos` has the floor in a conversation with `other`.
/// Both sides reach opposite answers from the same clock.
pub fn speaks(pos: Vec2, other: Vec2, time: f32) -> bool {
    let sum = pos + other;
    let seed =
        hash((sum.x * 40.).round().abs() as usize * 131 + (sum.y * 40.).round().abs() as usize);
    // Some turns run long and some are only a word or two.
    let t = time / (TURN + 2. * seed) + 9. * seed;
    let turn = (t + 0.4 * (t * 2.3).sin()) as usize;
    (pos.x + 0.01 * pos.y < other.x + 0.01 * other.y) == turn.is_multiple_of(2)
}

/// How far a speaker's mouth is open. The lips meet between most syllables
/// and stay shut for a breath between phrases.
pub(super) fn syllable(time: f32) -> f32 {
    let phrase = smooth(-0.80, -0.45, (time * 1.9).sin() + 0.35 * (time * 3.1).sin());
    let vowel = 0.30 + 0.42 * (time * 20.8).sin() + 0.30 * (time * 31.5).sin();
    phrase * vowel.clamp(0., 0.95)
}

/// A repeating slot of time with its own number, and seconds into it.
fn slot(id: usize, time: f32, length: f32) -> (usize, f32) {
    let t = time / length + 17. * hash(id * 3 + 5);
    (t as usize, t.fract() * length)
}

/// Which leg carries the weight, from -1 on the right to 1 on the left.
fn weight(id: usize, time: f32) -> f32 {
    let (n, t) = slot(id, time, 6.5 + 5. * hash(id * 11 + 1));
    let held = |n: usize| {
        let side = if (n + id) % 2 == 0 { 1. } else { -1. };
        side * (0.62 + 0.38 * hash(n * 17 + id))
    };
    held(n + 1) + (held(n + 2) - held(n + 1)) * smooth(0., 1.5, t)
}

/// How tall a guest is, next to the body they share with others.
pub(super) fn tall(id: usize) -> f32 {
    if id < 16 {
        1.
    } else {
        1. + 0.09 * (hash(id * 41 + 1) - 0.5)
    }
}

/// The last two dozen guests share eight bodies. Make each of them somebody
/// else by their height and build. `feet` is where they stand. A fall is
/// aimed at the body as it was made, so whoever goes down gives this up.
pub(super) fn stature(id: usize, collapse: f32, feet: Mat4) -> Mat4 {
    let up = 1. - smooth(0., 0.3, collapse);
    let own = |k: usize| (hash(id * 41 + k) - 0.5) * up;
    let tall = 1. + (tall(id) - 1.) * up;
    let wide = 1. + 0.10 * own(2) + 0.4 * (tall - 1.);
    let deep = wide + 0.07 * own(3);
    feet * Mat4::from_scale(vec3(wide, tall, deep)) * feet.inverse()
}

/// How a face rests. Nobody holds the scan's level stare for a whole evening.
pub(super) struct Temper {
    /// Metres the brows are raised, and how far one is above the other.
    pub brow: f32,
    pub slant: f32,
    pub smile: f32,
    pub lid: f32,
}
pub(super) fn temper(id: usize, time: f32) -> Temper {
    let own = |k: usize| hash(id * 23 + k);
    let length = 4. + 5. * own(1);
    let (n, t) = slot(id + 40, time, length);
    let passing = smooth(0., 0.45, t) * smooth(length, length - 0.9, t);
    let look = hash(n * 31 + id * 3);
    let raised = if look > 0.62 { passing } else { 0. };
    let amused = if look < 0.4 { passing } else { 0. };
    Temper {
        brow: 0.0030 + 0.0020 * own(2) + 0.0026 * raised,
        slant: 0.09 * (own(3) - 0.5) + 0.05 * raised * (own(4) - 0.5).signum(),
        smile: 0.08 + 0.34 * own(5) + 0.42 * amused,
        lid: 0.07 * own(6),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Habit {
    Hip,
    Folded,
    Chin,
    Cuff,
    Hair,
    Clasped,
    Behind,
}

/// What the hands do now, and how far they have got.
fn habit(id: usize, time: f32) -> (Habit, usize, f32) {
    use Habit::*;
    let length = 11. + 7. * hash(id * 5 + 2);
    let (n, t) = slot(id + 90, time, length);
    let pick = (hash(n * 29 + id * 7) * 8.) as usize;
    let woman = [Folded, Hip, Folded, Clasped, Hair, Chin, Clasped, Hip];
    let man = [Folded, Behind, Folded, Clasped, Cuff, Chin, Behind, Hip];
    let kind = if id % 2 == 0 { woman } else { man }[pick.min(7)];
    // Short smooth fade to zero at slot boundaries so habits never pop while
    // keeping hands occupied ~92% of the time.
    let held = smooth(0., 0.55, t) * smooth(length, length - 0.55, t);
    (kind, usize::from(hash(n * 13 + id) < 0.5), held)
}

impl Motion {
    /// Advance on simulation ticks, like the train. Settle slowly and leave
    /// at once.
    pub(crate) fn step_ease(&mut self, dt: f32) {
        let idle = super::seat::calm_for_ease(self);
        let (goal, rate) = if idle { (1., 3.2) } else { (0., 6.) };
        self.ease += (goal - self.ease) * (1. - (-rate * dt).exp());
        if self.ease < 0.002 && !idle {
            self.ease = 0.;
        }
    }
}

impl Rig<'_> {
    /// Let the chest rise and fall around the shoulders.
    pub(super) fn breathe(&mut self, breath: f32) {
        self.local[3] *= Quat::from_rotation_x(-0.013 * breath);
        self.local[4] *= Quat::from_rotation_x(-0.011 * breath);
        self.local[25] *= Quat::from_rotation_x(0.020 * breath);
        for (clavicle, sign) in [(5, 1.), (15, -1.)] {
            self.local[clavicle] *= Quat::from_rotation_z(sign * 0.014 * breath);
        }
    }

    /// Put the weight over one foot. The free hip drops, the spine curves
    /// back over the feet, and neither foot moves.
    pub(super) fn settle(&mut self, id: usize, time: f32, calm: f32) {
        self.forward(0, 2);
        self.forward(27, 33);
        let feet = [27, 30].map(|upper| self.world[upper + 2]);
        let side = weight(id, time) * calm;
        self.base *= Mat4::from_translation(vec3(0.052 * side, -0.014 * calm, 0.006 * side.abs()));
        let roll = 0.100 * side;
        let turn = |angle: f32, yaw: f32| Quat::from_rotation_z(angle) * Quat::from_rotation_y(yaw);
        self.local[1] = turn(roll, 0.05 * side) * self.local[1];
        for (joint, share) in [(2, 0.60), (3, 0.50), (4, 0.36), (25, -0.18), (26, -0.16)] {
            self.local[joint] = turn(-roll * share, -0.02 * side * share) * self.local[joint];
        }
        // Some slouch and some hold themselves up. The eyes stay level.
        let slump = (0.15 * hash(id * 41 + 5) - 0.05) * calm;
        for (joint, share) in [(2, 0.30), (3, 0.40), (4, 0.45), (25, 0.10), (26, -1.15)] {
            self.local[joint] *= Quat::from_rotation_x(slump * share);
        }
        self.forward(0, 2);
        let pelvis = self.world[1];
        let inverse = pelvis.inverse();
        for (k, upper) in [27, 30].into_iter().enumerate() {
            let sign = 1. - 2. * k as f32;
            let seed = |n: usize| hash(id * 23 + k * 5 + n);
            // Everybody places their feet differently, and most of them one
            // ahead of the other.
            let out = Quat::from_rotation_y(sign * (0.04 + 0.26 * seed(1)));
            let ahead = 0.13 * (hash(id * 23 + 3) - 0.5) * sign;
            let step = vec3(sign * 0.040 * seed(2), 0., ahead + 0.02 * (seed(3) - 0.5));
            let ankle = feet[k].w_axis.truncate() + self.base.transform_vector3(step);
            let foot = Quat::from_mat4(&self.base)
                * out
                * Quat::from_mat4(&self.base).inverse()
                * Quat::from_mat4(&feet[k]);
            let delta = inverse.transform_point3(ankle) - (self.rest[upper] - self.rest[1]);
            let clip = [0, 1, 2].map(|j| self.local[upper + j]);
            let shin = self.rest[upper + 2] - self.rest[upper + 1];
            let toe = inverse.transform_vector3(foot * Vec3::Z);
            let lower = self.chain(upper, shin, delta, toe);
            self.local[upper + 2] = lower.inverse() * Quat::from_mat4(&pelvis).inverse() * foot;
            for (j, clip) in clip.into_iter().enumerate() {
                self.local[upper + j] = clip.slerp(self.local[upper + j], calm);
            }
        }
    }

    /// Give idle hands something to do. `free` holds how far each may go.
    /// Returns how far each hand went.
    pub(super) fn fidget(&mut self, id: usize, time: f32, free: [f32; 2]) -> [f32; 2] {
        let (habit, lead, held) = habit(id, time);
        let mut busy = [0.; 2];
        let [shoulder, hip] = [6, 27].map(|j| self.rest[j]);
        let wide = shoulder.x / 0.164;
        let base = self.base;
        let head = base.inverse() * self.world[26];
        for side in 0..2 {
            let share = free[side] * held;
            if share < 0.002 {
                continue;
            }
            let out = 2. * side as f32 - 1.;
            let first = side == lead;
            // Positions and directions are mirrored: x points out from the body.
            let hand = |at: Vec3, finger: Vec3, thumb: Vec3, pole: Vec3, bend: f32| {
                let flip = |v: Vec3| vec3(v.x * out, v.y, v.z);
                let rest = Grasp::Rest {
                    finger: flip(finger),
                    thumb: flip(thumb),
                    pole: flip(pole),
                    bend,
                };
                Some((flip(at), rest))
            };
            let low = vec3(-0.018 * wide, hip.y + 0.01, 0.185);
            let goal = match habit {
                Habit::Hip => first
                    .then(|| {
                        hand(
                            vec3(0.168 * wide, hip.y + 0.105, 0.035),
                            vec3(-0.45, -0.50, 0.75),
                            vec3(-0.2, 0.35, -1.),
                            vec3(1., -0.15, -0.75),
                            0.30,
                        )
                    })
                    .flatten(),
                Habit::Folded => hand(
                    // One forearm lies over the other.
                    vec3(
                        -0.118 * wide,
                        shoulder.y - if first { 0.205 } else { 0.240 },
                        if first { 0.212 } else { 0.176 },
                    ),
                    vec3(-1., if first { 0.16 } else { 0.02 }, -0.24),
                    vec3(0., 1., 0.25),
                    vec3(0.95, -1., 0.05),
                    0.34,
                ),
                Habit::Chin if first => {
                    let chin = head.transform_point3(vec3(0., -0.045, 0.118));
                    hand(
                        vec3(chin.x * out + 0.020, chin.y - 0.068, chin.z - 0.004),
                        vec3(-0.42, 0.86, -0.22),
                        vec3(-0.55, 0.25, -0.75),
                        vec3(0.25, -1., 0.25),
                        0.86,
                    )
                }
                Habit::Chin => hand(
                    vec3(-0.075 * wide, shoulder.y - 0.262, 0.182),
                    vec3(-1., 0.08, -0.12),
                    vec3(0., 1., 0.2),
                    vec3(0.5, -1., -0.1),
                    0.40,
                ),
                Habit::Cuff => hand(
                    if first {
                        vec3(-0.012, hip.y + 0.175, 0.268)
                    } else {
                        vec3(0.058, hip.y + 0.150, 0.262)
                    },
                    if first {
                        vec3(-0.9, 0.05, 0.25)
                    } else {
                        vec3(-0.75, 0.1, 0.65)
                    },
                    vec3(-0.1, 1., 0.2),
                    vec3(0.8, -1., -0.35),
                    if first { 0.62 } else { 0.42 },
                ),
                Habit::Hair => first
                    .then(|| {
                        let ear = head.transform_point3(vec3(0.088 * out, 0.045, 0.012));
                        hand(
                            vec3(ear.x * out, ear.y, ear.z),
                            vec3(-0.25, 0.86, -0.45),
                            vec3(-0.35, 0.30, 0.9),
                            vec3(1., -0.55, 0.25),
                            0.38,
                        )
                    })
                    .flatten(),
                Habit::Clasped => hand(
                    // One hand holds the other below the knuckles.
                    low + if first {
                        vec3(0.012, 0.010, 0.030)
                    } else {
                        vec3(-0.012, -0.016, 0.)
                    },
                    if first {
                        vec3(-0.90, -0.42, 0.10)
                    } else {
                        vec3(-0.52, -0.85, 0.08)
                    },
                    if first {
                        vec3(-0.42, 0.90, 0.15)
                    } else {
                        vec3(-0.85, 0.52, 0.12)
                    },
                    vec3(0.95, -1., -0.45),
                    if first { 0.62 } else { 0.40 },
                ),
                Habit::Behind => hand(
                    vec3(
                        -0.012,
                        hip.y + if first { 0.055 } else { 0.015 },
                        if first { -0.205 } else { -0.178 },
                    ),
                    vec3(-0.82, -0.55, -0.12),
                    vec3(-0.3, 0.55, -0.8),
                    vec3(0.75, -0.6, -0.9),
                    0.42,
                ),
            };
            let Some((at, rest)) = goal else { continue };
            let arm = [16, 6][side];
            let clip: [Quat; 9] = std::array::from_fn(|j| self.local[arm + j]);
            self.arm(side, Some(base.transform_point3(at)), Some(rest), 0., 0.);
            for (j, clip) in clip.into_iter().enumerate() {
                self.local[arm + j] = clip.slerp(self.local[arm + j], share);
            }
            self.forward(arm, arm + 9);
            busy[side] = share;
        }
        busy
    }
}

/// Small nods of agreement, in clusters.
pub(super) fn nod(id: usize, time: f32) -> f32 {
    let (n, t) = slot(id + 40, time, 3.1 + 2. * hash(id + 71));
    if hash(n * 31 + id) < 0.35 {
        return 0.;
    }
    (t * 8.4).sin().max(0.) * smooth(1.15, 0.3, t) * 0.075
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wardrobe::{Performance, Wardrobe};
    use std::path::Path;

    #[test]
    fn weight_moves_from_leg_to_leg_over_planted_feet() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../wedding/anatomy/Wardrobe");
        let wardrobe = Wardrobe::load(&dir).unwrap();
        for id in [1, 5, 9, 12, 14, 19] {
            let mut m = Motion::default();
            for _ in 0..600 {
                m.step_ease(1. / 60.);
            }
            assert!(m.ease > 0.99);
            let actor = &wardrobe.actors()[crate::wardrobe::model_id(id)];
            let at = |joint: usize, time: f32| {
                wardrobe.sample(id, &m, time, Performance::default()).bones[joint]
                    .transform_point3(actor.joints[joint])
            };
            let times = || (0..1800).map(|i| i as f32 / 60.);
            let mut far = 0f32;
            for t in times().skip(1) {
                for foot in [29, 32] {
                    let slip = at(foot, t).distance(at(foot, t - 1. / 60.));
                    assert!(slip < 0.0012, "{id} slides {slip} at {t}");
                }
                let [l, r] = [27, 30].map(|j| at(j + 2, t));
                far = far.max((at(1, t) - (l + r) * 0.5).with_y(0.).length());
            }
            assert!((0.03..0.15).contains(&far), "{id} sways {far}");
        }
    }

    #[test]
    fn one_of_two_people_talks_at_a_time() {
        let [a, b] = [Vec2::new(1.2, -3.), Vec2::new(2., -2.6)];
        let mut turns = 0;
        for t in 0..600 {
            let t = t as f32 * 0.1;
            assert_ne!(speaks(a, b, t), speaks(b, a, t));
            turns += usize::from(speaks(a, b, t) != speaks(a, b, t + 0.1));
        }
        assert!(turns > 3, "{turns}");
    }
}
