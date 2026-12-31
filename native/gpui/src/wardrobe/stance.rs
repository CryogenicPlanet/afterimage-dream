//! What people do with themselves when nothing is asked of them. Weight rests
//! on one leg and moves to the other every few seconds, a listener nods, and
//! idle hands fold, find a hip or straighten a cuff. All of it follows from
//! the clock, so a photograph and a reflection agree.
use super::{Grasp, Motion, Rig, smooth};
use crate::geometry::hash;
use glam::{Mat4, Quat, Vec2, Vec3, vec3};
use std::f32::consts::PI;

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

/// Seconds for a foot to be lifted and put down again.
const STEP: f32 = 0.46;

/// Which leg carries the weight in one slot, from -1 on the right to 1 on the
/// left. Nobody stands on both.
fn loaded(id: usize, n: usize) -> f32 {
    let side = if hash(n * 37 + id * 5) < 0.5 { 1. } else { -1. };
    side * (0.66 + 0.34 * hash(n * 17 + id))
}

/// Where a foot stands: metres out from the middle, metres ahead, and how far
/// the toes turn out.
#[derive(Clone, Copy)]
struct Print {
    out: f32,
    ahead: f32,
    toes: f32,
}

impl Print {
    /// The place that foot `k` was given in slot `n`. A long skirt keeps the
    /// knees together, and so the feet.
    fn new(id: usize, k: usize, n: usize, gown: bool) -> Self {
        let own = |j: usize| hash(n * 53 + id * 23 + k * 7 + j);
        let [near, room, open] = if gown {
            [0.089, 0.009, 0.07]
        } else {
            [0.100, 0.012, 0.14]
        };
        Self {
            out: near + room * own(0),
            ahead: 0.080 * (own(1) - 0.5),
            toes: open + open * own(2),
        }
    }
}

/// Weight and feet at one moment. The left foot comes first.
struct Poise {
    /// Which leg carries the weight, from -1 on the right to 1 on the left.
    side: f32,
    feet: [Print; 2],
    /// How far each foot is through a step. Zero stands.
    step: [f32; 2],
}

impl Poise {
    /// Every few seconds the weight settles again, and the leg that is left
    /// free finds a new place for its foot.
    fn at(id: usize, time: f32, gown: bool) -> Self {
        let (n, t) = slot(id, time, 3.2 + 2.6 * hash(id * 11 + 1));
        // Whoever has only just arrived has stood here before.
        let n = n + 32;
        let free = |n: usize| usize::from(loaded(id, n) > 0.);
        let before = |k: usize, n: usize| (0..n).rev().find(|&n| free(n) == k).unwrap_or(0);
        let mut step = [0.; 2];
        let feet = [0, 1].map(|k| {
            let last = before(k, n + 1);
            let to = Print::new(id, k, last, gown);
            // The weight has to be off it first.
            let x = ((t - 0.7) / STEP).clamp(0., 1.);
            if last < n || x == 1. {
                return to;
            }
            let from = Print::new(id, k, before(k, last), gown);
            let go = smooth(0., 1., x);
            let mix = |a: f32, b: f32| a + (b - a) * go;
            step[k] = x;
            Print {
                out: mix(from.out, to.out),
                ahead: mix(from.ahead, to.ahead),
                toes: mix(from.toes, to.toes),
            }
        });
        let [was, is] = [n - 1, n].map(|n| loaded(id, n));
        Self {
            side: was + (is - was) * smooth(0., 1., t),
            feet,
            step,
        }
    }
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

    /// Stand on two feet a hand apart, with the weight over one of them. The
    /// free hip drops, its knee goes soft, and the spine curves back over the
    /// feet. `calm` is how much of that they do, and `gait` the walk they come
    /// from: it sets down one foot and then the other.
    pub(super) fn settle(
        &mut self,
        id: usize,
        time: f32,
        stand: Mat4,
        calm: f32,
        gait: f32,
        gown: bool,
    ) {
        let hold = [smooth(0.55, 0.22, gait), smooth(0.30, 0.03, gait)];
        if calm <= 0. && hold[0] <= 0. {
            return;
        }
        self.forward(0, 2);
        self.forward(27, 33);
        let poise = Poise::at(id, time, gown);
        let turned = Quat::from_mat4(&stand);
        let feet = [0, 1].map(|k| {
            let clip = self.world[29 + 3 * k];
            let (print, x) = (poise.feet[k], poise.step[k]);
            let sign = 1. - 2. * k as f32;
            // The heel leaves the floor first and everything lands together.
            let raised = (PI * x).sin();
            let heading = Quat::from_rotation_y(sign * print.toes);
            let roll = heading * Quat::from_rotation_x(0.34 * raised * (1. - x));
            let ball = vec3(
                sign * print.out,
                0.,
                print.ahead - if gown { 0.03 } else { 0.02 },
            ) + heading * vec3(0., 0., 0.13);
            let sole = roll * vec3(0., self.rest[29].y, -0.13);
            let lift = 0.030 * raised + 0.045 * (PI * hold[k]).sin();
            let ankle = stand.transform_point3(ball + sole + Vec3::Y * lift);
            (
                clip.w_axis.truncate().lerp(ankle, hold[k]),
                Quat::from_mat4(&clip).slerp(turned * roll, hold[k]),
            )
        });
        let side = poise.side * calm;
        let aside = stand.transform_vector3(vec3(0.056 * side, 0., 0.006 * side.abs()));
        self.base = Mat4::from_translation(aside) * self.base;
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
        // The leg that carries the weight is all but straight, which sets the
        // height of the hips.
        let socket =
            |rig: &Self, upper: usize| rig.world[1].transform_point3(rig.rest[upper] - rig.rest[1]);
        let height = [0, 1]
            .map(|k| {
                let (upper, ankle) = (27 + 3 * k, feet[k].0);
                let [hip, knee, end] = [0, 1, 2].map(|j| self.rest[upper + j]);
                let length = 0.995 * (hip.distance(knee) + knee.distance(end));
                let from = socket(self, upper) - ankle;
                (length * length - from.with_y(0.).length_squared())
                    .max(0.)
                    .sqrt()
                    - from.y
            })
            .into_iter()
            .fold(f32::MAX, f32::min);
        let height = height * hold[1];
        self.base = Mat4::from_translation(Vec3::Y * height) * self.base;
        self.forward(0, 2);
        let pelvis = self.world[1];
        let inverse = pelvis.inverse();
        let ahead = inverse.transform_vector3(turned * Vec3::Z);
        for (k, (ankle, foot)) in feet.into_iter().enumerate() {
            let upper = 27 + 3 * k;
            let delta = inverse.transform_point3(ankle) - (self.rest[upper] - self.rest[1]);
            let shin = self.rest[upper + 2] - self.rest[upper + 1];
            let toe = inverse.transform_vector3(foot * Vec3::Z);
            // Knees point ahead more than toes do, above all inside a skirt.
            let knee = toe.lerp(ahead, if gown { 0.7 } else { 0.3 });
            let lower = self.chain(upper, shin, delta, knee);
            self.local[upper + 2] = lower.inverse() * Quat::from_mat4(&pelvis).inverse() * foot;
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
    use crate::wardrobe::{CAST, Performance, Wardrobe};
    use std::path::Path;

    /// One guest at one moment: the joints, and the balls of the left and the
    /// right foot, which carry the weight.
    struct Seen<'a> {
        id: usize,
        time: f32,
        gown: bool,
        at: &'a [Vec3],
        balls: [Vec3; 2],
    }

    /// Everybody standing about for half a minute with nothing to do.
    fn watch(mut each: impl FnMut(Seen)) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../wedding/anatomy/Wardrobe");
        let wardrobe = Wardrobe::load(&dir).unwrap();
        let m = Motion {
            ease: 1.,
            ..Default::default()
        };
        for id in 0..CAST {
            let actor = &wardrobe.actors()[crate::wardrobe::model_id(id)];
            let rest = &actor.joints;
            let gown = !actor.parts.iter().any(|p| p.kind == "suit");
            for i in 0..1800 {
                let time = i as f32 / 60.;
                let bones = wardrobe.sample(id, &m, time, Performance::default()).bones;
                let at: Vec<_> = rest
                    .iter()
                    .zip(bones)
                    .map(|(p, b)| b.transform_point3(*p))
                    .collect();
                let ball =
                    |j: usize| bones[j].transform_point3(rest[j].with_y(0.) + Vec3::Z * 0.13);
                each(Seen {
                    id,
                    time,
                    gown,
                    at: &at,
                    balls: [ball(29), ball(32)],
                });
            }
        }
    }

    /// The largest value seen, and who showed it when.
    #[derive(Default, Clone, Copy)]
    struct Most(f32, usize, f32);
    impl std::fmt::Debug for Most {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "{:.4} m by {} at {:.1} s", self.0, self.1, self.2)
        }
    }
    impl Most {
        fn see(&mut self, value: f32, seen: &Seen) {
            if value > self.0 {
                *self = Self(value, seen.id, seen.time);
            }
        }
    }

    #[test]
    fn guests_stand_with_their_feet_a_hand_apart_and_their_knees_together() {
        let (mut wide, mut narrow, mut knees) =
            (Most::default(), Most::default(), [Most::default(); 2]);
        watch(|seen| {
            let at = seen.at;
            // One foot may be passing the other.
            let apart = (at[29] - at[32]).with_y(0.).length();
            wide.see(apart, &seen);
            narrow.see(1. - apart, &seen);
            let past = at[28].x - at[31].x - at[27].distance(at[30]);
            knees[usize::from(seen.gown)].see(past, &seen);
        });
        println!("feet {wide:?} apart and 1 - {narrow:?}, knees past the hips {knees:?}");
        assert!(wide.0 < 0.25 && narrow.0 < 0.83, "{wide:?} {narrow:?}");
        // A soft knee turns out with its toes. A quarter of its width on each side
        // looks easy in trousers. A skirt would show it.
        assert!(knees[0].0 < 0.05 && knees[1].0 < 0.01, "{knees:?}");
    }

    #[test]
    fn a_standing_foot_never_slides_and_is_lifted_to_a_new_place_every_few_seconds() {
        let (mut slip, mut last) = (Most::default(), None::<(usize, [Vec3; 2])>);
        let mut landed = [[0f32; 2]; CAST];
        let mut waits = vec![];
        let mut far = [0f32; CAST];
        let floor = crate::wardrobe::footing(Vec2::ZERO);
        watch(|seen| {
            let (id, balls) = (seen.id, seen.balls);
            if let Some((_, old)) = last.filter(|(who, _)| *who == id) {
                for k in 0..2 {
                    // The heel comes up first and swings the ankle over the ball,
                    // which stays where it is until the foot leaves the floor.
                    let [down, was] = [balls[k].y, old[k].y].map(|y| y < floor + 0.002);
                    if down && was {
                        slip.see(balls[k].with_y(0.).distance(old[k].with_y(0.)), &seen);
                    } else if down {
                        waits.push((id, seen.time - landed[id][0].max(landed[id][1])));
                        landed[id][k] = seen.time;
                    }
                }
            }
            last = Some((id, balls));
            let middle = (seen.at[29] + seen.at[32]) * 0.5;
            far[id] = far[id].max((seen.at[1] - middle).with_y(0.).length());
        });
        println!("a foot on the floor moves {slip:?} at most in a tick");
        assert!(slip.0 < 0.0005, "{slip:?}");
        for (id, far) in far.into_iter().enumerate() {
            let own: Vec<_> = waits.iter().filter(|w| w.0 == id).skip(1).collect();
            assert!(own.len() > 3, "{id} took {} steps", own.len());
            for (_, wait) in own {
                assert!((3. ..6.1).contains(wait), "{id} waited {wait}");
            }
            assert!((0.04..0.13).contains(&far), "{id} sways {far}");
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
