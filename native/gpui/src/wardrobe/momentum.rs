//! Bodies have weight. When a guest takes up something new, the limbs travel
//! there from where they were instead of arriving in the same frame.
use super::{BONES, CAST, EYES, Held, Motion, Pose, Wardrobe, model_id, smooth};
use glam::{Mat4, Quat, Vec3, vec3};

/// Everything below the face. The face is quick, and rides on the head.
const LIMBS: usize = 33;
/// Knuckles take a fitted shape that no rotation describes.
const KNUCKLES: [usize; 6] = [9, 10, 11, 19, 20, 21];
/// Wrists hang from the chest and ankles from the hips. A little turn in every
/// joint above adds up at the end.
const ENDS: [(usize, usize); 4] = [(8, 3), (18, 3), (29, 0), (32, 0)];

#[derive(Clone)]
struct Stance {
    hips: Vec3,
    turn: [Quat; LIMBS],
    knuckles: [Mat4; 6],
}

/// Something that turns or moves: how far off it is and how fast that changes.
type Drift = (Vec3, Vec3);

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
    /// The way still to go when the last change came.
    turn: [Drift; LIMBS],
    hips: Drift,
    knuckles: [Mat4; 6],
    age: f32,
    span: f32,
    /// A new pose has appeared. One more tick will tell how fast it moves.
    startled: bool,
}

#[derive(Default)]
pub struct Momentum(Vec<Option<Box<Guest>>>);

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
        let ends = ENDS.map(|(end, root)| at(end) - at(root));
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
                turn: [(Vec3::ZERO, Vec3::ZERO); LIMBS],
                hips: (Vec3::ZERO, Vec3::ZERO),
                knuckles: [Mat4::ZERO; 6],
                aim,
                age: 1.,
                span: 0.,
                startled: false,
            }));
            return;
        };
        let dt = time - g.time;
        if dt > 0. {
            // Muscles change speed over several frames. Anything quicker is a new pose.
            let mut leap = 0_f32;
            for j in 0..LIMBS {
                let step = (aim.turn[j] * g.aim.turn[j].inverse()).to_scaled_axis();
                let sudden = (step - g.speed[j] * dt).length();
                if sudden > 0.09 + 36. * dt * dt && !KNUCKLES.contains(&j) {
                    leap = leap.max(sudden);
                }
                g.speed[j] = step / dt;
            }
            for (k, (new, old)) in ends.iter().zip(&g.ends).enumerate() {
                let step = *new - *old;
                let sudden = (step - g.reach[k] * dt).length();
                // Feet that flee are flung.
                if sudden > 0.02 + 1.2 * dt && !(k > 1 && m.alarm) {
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
            g.age += dt;
            let last = g.drawn.clone();
            if g.startled || leap > 0. {
                // Go on as before until it is clear where to, then steer there.
                for (turn, pace) in g.drawn.turn.iter_mut().zip(&g.pace) {
                    *turn = Quat::from_scaled_axis(*pace * dt) * *turn;
                }
                g.drawn.hips += g.glide * dt;
                if g.startled {
                    g.turn = std::array::from_fn(|j| {
                        let far = (g.drawn.turn[j] * aim.turn[j].inverse()).to_scaled_axis();
                        (far, quick(g.pace[j] - g.speed[j]))
                    });
                    g.hips = (g.drawn.hips - aim.hips, quick(g.glide - glide));
                    g.knuckles = std::array::from_fn(|k| g.drawn.knuckles[k] - aim.knuckles[k]);
                    g.age = 0.;
                } else {
                    let hurry = if m.alarm || m.strike.is_some() {
                        0.45
                    } else {
                        1.
                    };
                    g.span = (0.3 + 0.28 * leap.min(1.5)) * hurry;
                }
                g.startled = !g.startled;
            } else {
                g.drawn = aim.clone();
                let s = g.age / g.span.max(0.001);
                if s < 1. {
                    // Both the distance and its speed run out at the end of the span.
                    let (far, fast) = (1. - smooth(0., 1., s), g.span * s * (1. - s) * (1. - s));
                    let left = |(gap, rate): Drift| gap * far + rate * fast;
                    for (turn, gap) in g.drawn.turn.iter_mut().zip(&g.turn) {
                        *turn = Quat::from_scaled_axis(left(*gap)) * *turn;
                    }
                    g.drawn.hips += left(g.hips);
                    for (hand, gap) in g.drawn.knuckles.iter_mut().zip(&g.knuckles) {
                        *hand += *gap * far;
                    }
                }
            }
            for (j, pace) in g.pace.iter_mut().enumerate() {
                *pace = quick((g.drawn.turn[j] * last.turn[j].inverse()).to_scaled_axis() / dt);
            }
            g.glide = quick((g.drawn.hips - last.hips) / dt);
            (g.time, g.ends, g.aim) = (time, ends, aim);
        }
        g.spot = spot;
        if g.age >= g.span && !g.startled {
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
