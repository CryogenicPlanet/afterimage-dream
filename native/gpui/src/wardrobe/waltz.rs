//! The first dance. A closed hold and a box step in three, with one turn
//! under the arm and a dip at the end. Every part follows from the beat, so
//! both partners, and each foot before it lands, agree on where the other is.
use super::{Grasp, Performance, Rig, Wardrobe, footing, hand_frame, smooth};
use crate::data::{heading, xz};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use std::f32::consts::{PI, TAU};

/// Arm's length, as the couple meet and as they part.
const APART: f32 = 0.906;

/// Beats travelled since `start`, easing in over `over` beats.
fn since(beats: f32, start: f32, over: f32) -> f32 {
    let x = ((beats - start) / over).clamp(0., 1.);
    over * (x * x * x - 0.5 * x * x * x * x) + (beats - start - over).max(0.)
}

/// The couple's place on the floor and how far they have turned, in their own
/// frame: x is to her left and y the way she faces.
pub(crate) fn path(beats: f32) -> (Vec2, f32) {
    // Forward, side and close, then back, side and close.
    let foot = |n: i32| {
        if !(3..45).contains(&n) {
            return Vec2::ZERO;
        }
        match n % 6 {
            0 => vec2(0., -0.27),
            1 | 2 => vec2(-0.23, -0.27),
            3 => vec2(-0.23, 0.),
            _ => Vec2::ZERO,
        }
    };
    let t = beats - 0.45;
    let (n, x) = (t.floor() as i32, t - t.floor());
    let (x2, x3) = (x * x, x * x * x);
    let weights = [
        1. - 3. * x + 3. * x2 - x3,
        4. - 6. * x2 + 3. * x3,
        1. + 3. * x + 3. * x2 - 3. * x3,
        x3,
    ];
    let at = (0..4)
        .map(|k| foot(n - 1 + k as i32) * (weights[k] / 6.))
        .sum();
    (at, 0.36 * (since(beats, 1., 4.) - since(beats, 45., 4.)))
}

/// The shape of the hold at one moment.
struct Hold {
    /// How far the couple have come together.
    close: f32,
    /// She turns once under his arm.
    under: f32,
    spin: f32,
    dip: f32,
    /// Cheek to cheek with their eyes shut.
    near: f32,
    rise: f32,
    sway: f32,
}

impl Hold {
    fn at(beats: f32) -> Self {
        let span = |a: f32, b: f32, c: f32, d: f32| smooth(a, b, beats) * smooth(d, c, beats);
        let dip = span(47.6, 49.4, 51.4, 53.);
        let close = span(0.2, 2.6, 52.8, 54.2);
        let under = span(22.6, 24.2, 28.8, 30.6);
        let bar = beats / 3.;
        let u = bar.fract() * 3.;
        // Low on one, up through two, and down again after three.
        let rise = -(TAU * (u + 0.75) / 3.).cos();
        let side = if (bar as i32) % 2 == 0 { 1. } else { -1. };
        Self {
            close,
            under,
            spin: -TAU * smooth(24., 29., beats),
            dip,
            near: span(7., 9.5, 20., 22.6) + span(32., 34.5, 45., 47.),
            rise: rise * close * (1. - dip),
            sway: side * (PI * u / 3.).sin().powi(2) * close * (1. - under) * (1. - dip),
        }
    }
    fn apart(&self) -> f32 {
        let hold = 0.545 - 0.045 * self.near + 0.14 * self.under + 0.08 * self.dip;
        APART + (hold - APART) * self.close
    }
}

/// The dance as a place on the floor, recovered from the shared performance.
struct Floor {
    origin: Vec2,
    bearing: f32,
    beats: f32,
}

/// A step in the frame of someone facing `yaw`, x to their left.
pub(crate) fn turned(yaw: f32, v: Vec2) -> Vec2 {
    let ahead = heading(yaw);
    vec2(ahead.y, -ahead.x) * v.x + ahead * v.y
}

impl Floor {
    fn new(show: &Performance) -> Self {
        let beats = show.beat / TAU;
        let (at, turn) = path(beats);
        Self {
            origin: show.center - turned(show.yaw, at),
            bearing: show.yaw - turn,
            beats,
        }
    }
    fn stand(&self, bride: bool, beats: f32) -> (Vec2, f32) {
        let (at, turn) = path(beats);
        let yaw = self.bearing + turn;
        let hold = Hold::at(beats);
        let side = if bride { -0.5 } else { 0.5 };
        // Each stands a little to their own left, so their feet pass.
        let offset = vec2(-0.08 * hold.close, hold.apart()) * side;
        (
            self.origin + turned(yaw, at + offset),
            yaw + if bride { hold.spin } else { PI },
        )
    }
}

/// Where a partner stands and which way they face.
pub(crate) fn place(show: &Performance, bride: bool) -> (Vec2, f32) {
    let floor = Floor::new(show);
    floor.stand(bride, floor.beats)
}

fn frame(at: Vec2, yaw: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), xz(at, footing(at)))
}

/// Both partners must agree on this, so it follows the shared clock.
pub(super) fn breath(show: &Performance, bride: bool) -> f32 {
    (show.clock * 1.8 + if bride { 0. } else { 2.39 }).sin()
}

/// Both arms: where each palm goes and how the hand lies there.
pub(super) struct Arms {
    pub(super) targets: [Option<Vec3>; 2],
    pub(super) grasps: [Option<Grasp>; 2],
    /// How far each hand closes.
    pub(super) curl: [f32; 2],
    /// Eyes shut, and the head laid against the other.
    pub(super) near: f32,
    /// How far the couple have left their marks for the hold.
    pub(super) close: f32,
    /// His ankles, which her gown goes round.
    pub(super) shins: [Vec3; 2],
}

impl Wardrobe {
    /// One partner from the feet to the shoulders.
    fn step<'a>(&'a self, bride: bool, floor: &Floor, breath: f32) -> Rig<'a> {
        let rest = &self.actors()[usize::from(!bride)].joints[..];
        let beats = floor.beats;
        let hold = Hold::at(beats);
        let (at, yaw) = floor.stand(bride, beats);
        let feet = [0, 1].map(|k| tread(floor, bride, k, rest));
        let mut base = frame(at, yaw);
        // Bend the knees as far as the longer step needs.
        let inverse = base.inverse();
        let mut root = 0.012 * hold.rise - 0.022 - 0.085 * hold.dip;
        for (k, (ankle, _)) in feet.iter().enumerate() {
            let upper = 27 + 3 * k;
            let length =
                rest[upper].distance(rest[upper + 1]) + rest[upper + 1].distance(rest[upper + 2]);
            let step = inverse.transform_point3(*ankle) - rest[upper];
            let room = (0.992 * length).powi(2) - step.x * step.x - step.z * step.z;
            root = root.min(step.y + room.max(0.).sqrt());
        }
        base *=
            Mat4::from_translation(vec3(0., root, (if bride { 0.07 } else { 0.03 }) * hold.dip));
        let mut rig = Rig {
            rest,
            parents: &self.index.parents,
            local: [Quat::IDENTITY; super::BONES],
            offset: [Vec3::ZERO; super::BONES],
            world: [Mat4::IDENTITY; super::BONES],
            base,
        };
        // The chest leads the turn and the hips follow.
        let lead = path(beats + 0.115).1 - path(beats).1;
        let sway = 0.105 * hold.sway * if bride { 1. } else { -1. };
        // Their knees share the space between them, so they lean apart above it.
        let lean = 0.032 * hold.close * (1. - hold.near) * (1. - hold.dip);
        let (hips, back) = if bride {
            (
                -0.30 * hold.dip,
                -0.030 * hold.close - lean - 0.115 * hold.dip,
            )
        } else {
            (
                0.17 * hold.dip,
                0.012 * hold.near - 0.5 * lean + 0.075 * hold.dip,
            )
        };
        let bend = |pitch: f32, yaw: f32, roll: f32| {
            Quat::from_rotation_z(roll) * Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch)
        };
        rig.local[1] = bend(hips, 0., 0.25 * sway);
        rig.local[2..=4].fill(bend(back, lead / 3., 0.25 * sway));
        // The arm that goes round the other brings its shoulder with it.
        let round = hold.close * (1. - hold.under);
        if bride {
            rig.local[5] *= Quat::from_rotation_y(-0.12 * round);
        } else {
            rig.local[15] *= Quat::from_rotation_y(0.38 * round);
            rig.local[3] *= Quat::from_rotation_y(0.15 * round);
            rig.local[25] *= Quat::from_rotation_y(-0.15 * round);
        }
        rig.breathe(breath);
        rig.forward(0, 6);
        rig.forward(15, 16);
        for (k, (ankle, turn)) in feet.into_iter().enumerate() {
            let upper = 27 + 3 * k;
            let pelvis = rig.world[1];
            let inverse = pelvis.inverse();
            let delta = inverse.transform_point3(ankle) - (rest[upper] - rest[1]);
            let toe = inverse.transform_vector3(turn * vec3(0.12 - 0.24 * k as f32, 0., 1.));
            rig.plant_leg(upper, delta, toe, Quat::from_mat4(&pelvis).inverse() * turn);
        }
        rig
    }

    /// Dance as one of the couple, in the frame of a body at `own`.
    pub(super) fn waltz(&self, bride: bool, show: &Performance, own: Mat4) -> (Rig<'_>, Arms) {
        let floor = Floor::new(show);
        let hold = Hold::at(floor.beats);
        let mut pair = [true, false].map(|b| self.step(b, &floor, breath(show, b)));
        let (at, yaw) = floor.stand(bride, floor.beats);
        let place = own * frame(at, yaw).inverse();
        let shoulder = |who: usize, upper: usize| {
            let rig = &pair[who];
            rig.world[upper - 1].transform_point3(rig.rest[upper] - rig.rest[upper - 1])
        };
        // Hands meet beside them, or over her head as she turns.
        let turn = Quat::from_rotation_y(show.yaw);
        let [hers, his] = [shoulder(0, 16), shoulder(1, 6)];
        let crown = pair[0].world[4].transform_point3(pair[0].rest[26] - pair[0].rest[4]);
        // Beside them is as high as her eyes.
        let beside = ((hers + his) * 0.5).with_y(crown.y)
            + turn * vec3(-0.29, -0.06 * hold.dip - 0.14 * (1. - hold.close), 0.);
        let over = crown + vec3(0., 0.33, 0.) + turn * vec3(0., 0., 0.12);
        let mut meet = beside.lerp(over, hold.under);
        // Both normals follow the same contact plane. Turn the grip
        // palm-up under his hand so she can swivel without winding up
        // either wrist or passing the back of her hand through his.
        // At the dip his forearm points downwards. Let the grip slope
        // towards her so his fingers can stay in the same plane as hers.
        let tilt = hold.under * PI * 0.5 + 0.33 * hold.dip;
        let plane = Quat::from_rotation_x(-tilt);
        let grips = [0, 1].map(|who| {
            let side = if who == 0 { 1. } else { -1. };
            let q = Quat::from_rotation_x(-side * tilt);
            let spread = [0.75, 0.42][who] * (1. - hold.under);
            let finger = vec3(-side * spread.sin(), spread.cos(), -0.04);
            (q * finger, q * vec3(side * finger.y, -side * finger.x, 0.))
        });
        let palms = [0, 1].map(|who| {
            let rig = &pair[who];
            let upper = [16, 6][who];
            let wrist = upper + 2;
            let palm = (rig.rest[wrist + 1] - rig.rest[wrist]) * 0.73;
            let bind = hand_frame(palm, rig.rest[wrist + 4] - rig.rest[wrist]);
            let (finger, thumb) = grips[who];
            let aim = hand_frame(finger, thumb) * bind.transpose();
            let reach = 0.985
                * (rig.rest[upper].distance(rig.rest[upper + 1])
                    + rig.rest[upper + 1].distance(rig.rest[wrist]));
            // Palm to palm, not through each other.
            let gap = turn * plane * vec3(0., 0., if who == 0 { -0.013 } else { 0.013 });
            let n = rig.base.inverse().transform_vector3(-gap.normalize());
            let hand = aim * rig.palm(wrist, Some(aim.transpose() * n));
            (
                shoulder(who, upper),
                rig.base.transform_vector3(hand),
                reach,
                gap,
            )
        });
        // Neither partner reaches further than their arm.
        for _ in 0..6 {
            for (shoulder, hand, reach, gap) in palms {
                let wrist = meet + gap - hand;
                let short = (wrist - shoulder).clamp_length_max(reach) + shoulder;
                meet += short - wrist;
            }
        }
        let released = hold.under.max(1. - hold.close);
        // Out past her arm on the way, never through it.
        let arc = turn * vec3(0.14, 0., 0.) * (4. * released * (1. - released));
        let blend = |a: Vec3, b: Vec3| a.lerp(b, released).normalize();
        let rest = |finger: Vec3, thumb: Vec3, pole: Vec3, bend: f32| {
            Some(Grasp::Rest {
                finger,
                thumb,
                pole,
                bend,
            })
        };
        // His right hand lies flat below her shoulder blade, as far round her
        // back as his arm goes.
        let blade = pair[0].rest[6];
        let back = vec3(0.96 * blade.x, blade.y - 0.076, blade.z - 0.051) - pair[0].rest[4];
        let loose = pair[1]
            .base
            .transform_point3(vec3(-0.25, pair[1].rest[27].y + 0.10, 0.17));
        let his_touch = pair[0].world[4]
            .transform_point3(back)
            .lerp(loose, released)
            + arc;
        let his_hand = rest(
            blend(vec3(0.62, 0.15, 0.78), vec3(-0.15, -0.9, 0.4)),
            blend(vec3(-0.12, 1., 0.2), vec3(0.3, 0.3, 1.)),
            // His elbow hangs low enough for her arm to lie on top.
            vec3(-1., -1.2, 0.10),
            0.12,
        );
        pair[1].arm(0, Some(his_touch), his_hand, 0., 0.);
        // Her left arm rests on top of that one. The hand lies halfway down to
        // his elbow and a little round to the outside, so that her forearm
        // stays below her face.
        let [top, elbow] = [16, 17].map(|j| pair[1].world[j].w_axis.truncate());
        let along = (elbow - top).normalize();
        let out = (turn * vec3(0.55, 0.85, 0.)).reject_from_normalized(along);
        let round = Quat::from_axis_angle(along, 0.45);
        let sleeve = top.lerp(elbow, 0.47) + round * out.normalize() * 0.074;
        let facing = pair[0].base;
        let lay = |v| {
            facing
                .inverse()
                .transform_vector3(round * facing.transform_vector3(v))
        };
        let loose = pair[0]
            .base
            .transform_point3(vec3(0.36, pair[0].rest[27].y + 0.13, 0.10));
        let her_touch = sleeve.lerp(loose, released) + arc;
        let who = usize::from(!bride);
        let (finger, thumb) = grips[who];
        let normal = place.transform_vector3(-palms[who].3.normalize());
        let (touch, grasps) = if bride {
            (
                her_touch,
                [
                    Some(Grasp::Joined {
                        finger,
                        thumb,
                        normal,
                        pole: vec3(-1., -0.75, -0.15).lerp(vec3(-0.50, 0.68, 1.), hold.under),
                    }),
                    rest(
                        blend(lay(vec3(-0.10, -0.10, 1.)), vec3(0.45, -0.85, 0.35)),
                        blend(lay(vec3(-0.85, 0.50, -0.05)), vec3(-0.2, 0.3, 1.)),
                        vec3(1., 0.35, -0.6),
                        0.30,
                    ),
                ],
            )
        } else {
            (
                his_touch,
                [
                    his_hand,
                    Some(Grasp::Joined {
                        finger,
                        thumb,
                        normal,
                        pole: vec3(1., -0.65, 0.66).lerp(vec3(1., -0.65, -0.15), hold.under),
                    }),
                ],
            )
        };
        pair[1].forward(27, 33);
        let shins = [32, 29].map(|j| place.transform_point3(pair[1].world[j].w_axis.truncate()));
        let gap = palms[who].3;
        let joined = place.transform_point3(meet + gap);
        let touch = place.transform_point3(touch);
        let [her, him] = pair;
        let mut own = if bride { her } else { him };
        own.base = place * own.base;
        (
            own,
            Arms {
                targets: if bride {
                    [Some(joined), Some(touch)]
                } else {
                    [Some(touch), Some(joined)]
                },
                grasps,
                curl: if bride {
                    [0., 0.10 + 0.2 * released]
                } else {
                    [0.06 + 0.3 * released, 0.]
                },
                near: hold.near.max(0.8 * hold.dip),
                close: hold.close,
                shins,
            },
        )
    }
}

/// An ankle and the direction of the foot. A foot lands on its beat, carries
/// the body over it and leaves again as the other lands.
fn tread(floor: &Floor, bride: bool, k: usize, rest: &[Vec3]) -> (Vec3, Quat) {
    let beats = floor.beats;
    let last = beats.floor() as i32;
    // He starts on the left foot and she on the right.
    let mine = |n: i32| (n.rem_euclid(2) == 0) == ((k == 0) != bride);
    let landed = if mine(last) { last } else { last - 1 };
    let ankle = rest[29 + 3 * k];
    let ball = vec3(0., 0.012 - ankle.y, 0.128);
    let plant = |n: i32| {
        let t = if n < 0 { 0. } else { n as f32 + 0.45 };
        let (at, yaw) = floor.stand(bride, t);
        let hold = Hold::at(t);
        let sign = 1. - 2. * k as f32;
        // He steps out to take her weight and she leaves one leg long.
        let brace = if bride {
            vec2(0.02 * sign, 0.05 - 0.05 * sign)
        } else {
            vec2(0.12 * sign, -0.11 - 0.07 * sign)
        } * hold.dip;
        let point = at + turned(yaw, vec2(ankle.x * 0.68, ankle.z + ball.z) + brace);
        (point, yaw + 0.10 * sign)
    };
    let (from, yaw) = plant(landed);
    let (to, next) = plant(landed + 2);
    let swing = ((beats - landed as f32 - 1.06) / 0.94).clamp(0., 1.);
    let ease = swing * swing * (3. - 2. * swing);
    let point = from.lerp(to, ease);
    let hold = Hold::at(beats);
    let pushed = (PI * swing.powf(0.6)).sin().max(0.) * from.distance(to).min(0.3) / 0.3;
    let heel = 0.10 * (0.5 + 0.5 * hold.rise) * hold.close + 0.42 * pushed;
    let facing = Quat::from_rotation_y(yaw + (next - yaw) * ease) * Quat::from_rotation_x(heel);
    let lift = 0.016 * (PI * swing).sin();
    (
        xz(point, footing(point) + 0.012 + lift) - facing * ball,
        facing,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Gesture, Resources};
    use crate::wardrobe::{BONES, Motion, SkinVertex, satin};

    #[test]
    fn they_hold_each_other_and_the_gown_stays_outside_his_legs() {
        let dir = Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        let [hers, his] = [0, 1].map(|i| &cast.actors()[i].joints);
        // How thick each of the two arms is, in fifths of the way to the elbow
        // and of the way to the wrist.
        let thick = [(0, 6), (1, 16)].map(|(i, upper)| {
            let (v, _) = cast.actors()[i].mesh(&dir).unwrap();
            let rest = &cast.actors()[i].joints;
            [upper, upper + 1].map(|j| {
                let (from, to) = (rest[j], rest[j + 1]);
                let mut fifths = [(); 5].map(|()| vec![]);
                let held = |p: &&SkinVertex| {
                    (p.joints.iter().zip(p.weights)).any(|(&k, w)| usize::from(k) == j && w > 0.6)
                };
                for p in v.iter().filter(held) {
                    let off = Vec3::from(p.pos) - from;
                    let x = off.dot(to - from) / from.distance_squared(to);
                    if (0. ..1.).contains(&x) {
                        fifths[(x * 5.) as usize].push(off.distance((to - from) * x));
                    }
                }
                fifths.map(|all| all.iter().sum::<f32>() / all.len() as f32)
            })
        });
        let (mut within, mut inside, mut frames) = (0f32, 0, 0);
        let (mut clear, mut above, mut face) = (f32::MAX, f32::MAX, f32::MAX);
        for tick in 0..1200 {
            let beats = 3. + tick as f32 * 42. / 1200.;
            let hold = Hold::at(beats);
            if hold.under > 0. || hold.close < 1. {
                continue;
            }
            let show = Performance {
                beat: beats * TAU,
                clock: beats * 0.7,
                yaw: 0.4 * beats,
                ..Default::default()
            };
            let [her, him] = [0, 1].map(|i| {
                let (pos, yaw) = place(&show, i == 0);
                let m = Motion {
                    pos,
                    yaw,
                    gesture: Gesture::Duet,
                    ..Default::default()
                };
                cast.sample(i, &m, show.clock, show)
            });
            // His palm on her back, measured on her.
            let back = her.bones[4].inverse().transform_point3(him.palms[0]);
            assert!(
                back.distance(vec3(0.158, 1.28, -0.028)) < 0.03,
                "{back} at {beats}"
            );
            // Hers on his arm.
            let [top, elbow] = [16, 17].map(|j| him.bones[j].transform_point3(his[j]));
            let along = (elbow - top).normalize();
            let off = (her.palms[1] - top).reject_from_normalized(along).length();
            let down = (her.palms[1] - top).dot(along);
            assert!(
                (0.05..0.09).contains(&off) && (0.10..0.16).contains(&down),
                "{off} {down}"
            );
            // Her arm lies above his from the middle of the one to the hand.
            let arm = |bones: &[Mat4], rest: &[Vec3], j: usize| {
                [j, j + 1, j + 2].map(|j| bones[j].transform_point3(rest[j]))
            };
            let (mine, under) = (arm(&her.bones, hers, 6), arm(&him.bones, his, 16));
            for x in 8..34 {
                let (a, x) = (x / 20, (x % 20) as f32 / 20.);
                let p = mine[a].lerp(mine[a + 1], x);
                for y in 0..40 {
                    let (b, y) = (y / 20, (y % 20) as f32 / 20.);
                    let q = under[b].lerp(under[b + 1], y);
                    let both = thick[0][a][(x * 5.) as usize] + thick[1][b][(y * 5.) as usize];
                    clear = clear.min(p.distance(q) - both);
                }
            }
            above = above.min(mine[1].y - under[1].y);
            let lips = her.bones[26].transform_point3(hers[26] + vec3(0., -0.03, 0.09));
            face = face.min(lips.y - mine[1].y.max(mine[2].y));
            // Their other hands meet level with her eyes.
            let eyes = her.bones[26].transform_point3(hers[26] + vec3(0., 0.04, 0.));
            let high = her.palms[0].y - eyes.y;
            assert!(high.abs() < 0.09, "hands {high} above her eyes at {beats}");
            let gown = her.bones[BONES].inverse();
            frames += 1;
            let deep = [29, 32]
                .map(|j| {
                    let ankle = him.bones[j].transform_point3(his[j]);
                    let shin = gown.transform_point3(ankle);
                    satin::outside(shin, 0.).map_or(0., |out| out.distance(shin))
                })
                .into_iter()
                .fold(0., f32::max);
            within = within.max(deep);
            inside += usize::from(deep > 0.02);
        }
        println!("Her arm clears his by {clear} m, {above} m higher at the elbow");
        println!("and stays {face} m below her lips");
        assert!(
            clear > 0.02 && above > 0.05 && face > 0.02,
            "{clear} {above} {face}"
        );
        println!("{inside} of {frames} frames with a shin in the gown, {within} m at most");
        assert!(
            within < 0.05 && inside * 20 < frames,
            "{inside} of {frames}, {within} m"
        );
    }
}
