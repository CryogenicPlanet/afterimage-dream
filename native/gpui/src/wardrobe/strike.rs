//! A hit transfers linear and angular momentum to the performer already
//! on screen. All accelerations are in the yaw frame, with +Z forward.
//! Evaluating the ballistic arcs at the fixed game clock also lets a
//! frozen photograph, a suspended layer and a revival use the same pose.
use super::{
    Gesture, Motion, Part, Performance, Pose, Rig, SkinVertex, Wardrobe, model_id, smooth,
};
use crate::data::xz;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4, vec3};
use std::f32::consts::FRAC_PI_2;

// The guest may be carried or revived elsewhere before this pose is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Contact {
    at: Vec3,
    ray: Vec3,
    pos: Vec2,
    floor: f32,
    yaw: f32,
    burn_for: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Strike {
    pub(super) time: f32,
    pub(super) show: Performance,
    pub(super) recovering: bool,
    model: usize,
    gesture: Gesture,
    reaction: Option<crate::reaction::Reaction>,
    train: Option<super::satin::Train>,
    travel: f32,
    clasp: Vec3,
    alarm: bool,
    gait: f32,
    seated: f32,
    social: f32,
    lean: f32,
    applause: f32,
    dance: f32,
    swing: f32,
    warning: f32,
    shove: f32,
    offhand: bool,
    attention: f32,
    look_at: Vec3,
    entry: Contact,
    velocity: Vec3,
    angular: Vec3,
    bias: f32,
}

impl Strike {
    pub(crate) const DURATION: f32 = 1.32;
    pub(crate) fn capture(id: usize, m: &Motion, time: f32, show: Performance) -> Self {
        Self {
            time,
            show,
            recovering: false,
            model: model_id(id),
            gesture: m.gesture,
            reaction: m.reaction,
            train: m.train,
            travel: m.travel,
            clasp: m.clasp,
            alarm: m.alarm,
            gait: m.gait,
            seated: m.seated,
            social: m.social,
            lean: m.lean,
            applause: m.applause,
            dance: m.dance,
            swing: m.swing,
            warning: m.warning,
            shove: m.shove,
            offhand: m.offhand,
            attention: m.attention,
            look_at: m.look_at,
            entry: Contact {
                pos: m.pos,
                floor: m.floor,
                yaw: m.yaw,
                burn_for: m.burn_for,
                ..Contact::default()
            },
            velocity: Vec3::ZERO,
            angular: Vec3::ZERO,
            bias: (id as f32 * 2.39 + time * 1.81 + m.travel * 3.).sin(),
        }
    }
    pub(super) fn release(&self, mut m: Motion) -> Motion {
        m.gesture = self.gesture;
        m.reaction = self.reaction;
        m.travel = self.travel;
        m.clasp = self.clasp;
        m.alarm = self.alarm;
        m.gait = self.gait;
        m.seated = self.seated;
        m.social = self.social;
        m.lean = self.lean;
        m.applause = self.applause;
        m.dance = self.dance;
        m.swing = self.swing;
        m.warning = self.warning;
        m.shove = self.shove;
        m.offhand = self.offhand;
        m.attention = self.attention;
        m.look_at = self.look_at;
        m
    }
    pub(crate) fn active(&self) -> bool {
        self.velocity != Vec3::ZERO
    }

    pub(crate) fn impulse(&mut self, m: &Motion, direction: Vec3, hit: Vec3, strength: f32) {
        let Some(ray) = direction.try_normalize() else {
            return;
        };
        if !hit.is_finite() || !strength.is_finite() || strength <= 0. {
            return;
        }
        // When a wall redirects the fall, subsequent landing candidates
        // still share the first candidate's incoming line.
        self.entry.at = hit;
        self.entry.ray = m
            .strike
            .filter(|s| s.active() && s.time == self.time && s.entry.at == hit)
            .map_or(ray, |s| s.entry.ray);
        let inverse = Quat::from_rotation_y(-m.yaw);
        let lever = inverse * (hit - xz(m.pos, m.floor + self.hip_height() - self.seated * 0.44));
        let impulse = (inverse * ray) * strength.clamp(0.18, 1.65);
        // Express impulse per unit mass. The smaller yaw inertia produces
        // a larger spin for a glancing hit than for a centreline strike.
        self.velocity = impulse * 0.91;
        self.angular = lever.clamp_length_max(0.84).cross(impulse) * vec3(8., 17., 8.);
    }

    /// Knee, hip and chest contacts on the Motion::collapse clock.
    /// For a rear or side fall the hip takes the first load directly.
    pub(crate) fn contact_phases(&self) -> [f32; 3] {
        let body = self.solve(0.);
        [body.knee, body.land, body.shoulder].map(|t| t / Self::DURATION)
    }

    #[cfg(test)]
    pub(crate) fn impact_phase(&self) -> f32 {
        self.contact_phases()[1]
    }

    fn hip_height(&self) -> f32 {
        // Measured pelvis heights of the sixteen fitted casts, in mm.
        [
            889, 1006, 869, 976, 904, 1028, 893, 977, 858, 1043, 928, 988, 905, 966, 878, 993,
        ][self.model] as f32
            * 0.001
    }
}

// Use the fitted surface for the first contact only. Keep the position
// and skin weights, leaving the normals and texture coordinates on the GPU.
type SkinnedPoint = (Vec3, [u8; 4], [f32; 4]);
pub(crate) struct StrikeMesh {
    points: Box<[SkinnedPoint]>,
    indices: Box<[u16]>,
    cloth: Vec<std::ops::Range<usize>>,
}

#[path = "weave.rs"]
mod weave;

impl StrikeMesh {
    pub(crate) fn new(vertices: &[SkinVertex], indices: Vec<u16>, parts: &[Part]) -> Self {
        let mut first = 0;
        let mut cloth = Vec::new();
        for part in parts {
            let end = first + part.indices;
            if matches!(part.kind.as_str(), "suit" | "dress" | "bridal") {
                cloth.push(first..end);
            }
            first = end;
        }
        let points = vertices
            .iter()
            .map(|v| (v.pos.into(), v.joints, v.weights))
            .collect();
        Self {
            points,
            indices: indices.into_boxed_slice(),
            cloth,
        }
    }

    fn project(&self, pose: &Pose, [at, ray]: [Vec3; 2]) -> [Vec4; 3] {
        let world: Vec<_> = self
            .points
            .iter()
            .map(|&(p, joints, weights)| {
                joints
                    .into_iter()
                    .zip(weights)
                    .map(|(j, w)| pose.bones[j as usize].transform_point3(p) * w)
                    .sum::<Vec3>()
            })
            .collect();
        self.attach(&world, at, ray)
    }

    fn surface(&self, world: &[Vec3], at: Vec3, ray: Vec3) -> Option<weave::Hit> {
        // The collision spheres can sit either side of a sleeve or skirt.
        // Limit the search to the clothing around the reported contact.
        let mut nearest = 0.55;
        let mut hit = None;
        for (i, &tri) in self.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = tri.map(|j| world[j as usize]);
            let (u, v) = (b - a, c - a);
            let n = u.cross(v);
            let det = n.dot(ray);
            if det.abs() < 1e-10 {
                continue;
            }
            let t = (a - at).dot(n) / det;
            if !(-0.5..nearest).contains(&t) {
                continue;
            }
            let q = ray.cross(at - a) / det;
            let (x, y) = (v.dot(q), -u.dot(q));
            if x < 0. || y < 0. || x + y > 1. {
                continue;
            }
            nearest = t;
            // A hand in front of a jacket blocks the mark too.
            hit = None;
            let Some(panel) = self.cloth.iter().position(|r| r.contains(&(3 * i))) else {
                continue;
            };
            // Pull the contact and the incoming tangent back through the same
            // triangle. A fold can cross a UV seam without losing the threads.
            let [a, b, c] = tri.map(|j| self.points[j as usize].0);
            let (du, dv) = (b - a, c - a);
            let Some(normal) = du.cross(dv).try_normalize() else {
                continue;
            };
            let pull = du * v.cross(n).dot(-ray) + dv * n.cross(u).dot(-ray);
            let along = pull.normalize_or(du.normalize());
            let facing = n.normalize();
            let graze = 1. - facing.dot(ray).abs();
            let frame = [
                (a + du * x + dv * y).extend(1.),
                along.extend(graze),
                normal.cross(along).extend(0.),
            ];
            hit = Some(weave::Hit {
                panel,
                depth: t,
                facing,
                frame,
            });
        }
        hit
    }
}

// One result per guest, including misses. Copies of a frozen exposure may
// be drawn in between two frames of a different performance on the same rig.
#[derive(Default, Clone, Copy)]
pub(crate) struct Tear {
    source: Option<(f32, Contact)>,
    frame: [Vec4; 3],
}

impl Tear {
    pub(crate) fn sample(
        &mut self,
        cast: &Wardrobe,
        id: usize,
        m: &Motion,
        mesh: &StrikeMesh,
    ) -> [Vec4; 3] {
        let Some(s) = m.strike.as_ref().filter(|s| s.active()) else {
            self.source = None;
            return [Vec4::ZERO; 3];
        };
        let source = (s.time, s.entry);
        if self.source != Some(source) {
            let start = s.release(Motion {
                pos: s.entry.pos,
                floor: s.entry.floor,
                yaw: s.entry.yaw,
                burn_for: s.entry.burn_for,
                // The foot-driven skirt can lag behind a turning wearer.
                train: s.train,
                ..Motion::default()
            });
            let mut pose = cast.sample(id, &start, s.time, s.show);
            pose.place_instance(id, &start, start.floor.max(super::footing(start.pos)));
            self.frame = mesh.project(&pose, [s.entry.at, s.entry.ray]);
            self.source = Some(source);
        }
        // Let the fabric part over the first few simulation ticks.
        // Keep the cached projection independent of the animation clock.
        let mut frame = self.frame;
        frame[0].w *= (0.12 + m.collapse * (Strike::DURATION / 0.061)).min(1.);
        frame
    }
}

impl Motion {
    pub(crate) fn step_collapse(&mut self, fallen: bool, gravity: f32, dt: f32) {
        if !fallen && self.collapse == 0. {
            self.strike = None;
            return;
        }
        // Unpowered deaths have no strike, including the one-tick
        // capture held while the caller resolves the hit.
        self.strike = self.strike.filter(Strike::active);
        let rate = if !fallen {
            if let Some(s) = &mut self.strike {
                s.recovering = true;
            }
            -1. / 1.1
        } else {
            // Recoil and the initial loss of balance are muscular. Once
            // unsupported, both a strike and a plain collapse fall at the
            // layer's acceleration. A change of gravity resumes this clock.
            let (release, duration) = if self.strike.is_some() {
                (0.11, Strike::DURATION)
            } else {
                (0.05, 1.1)
            };
            let speed = if self.collapse < release {
                1.
            } else {
                gravity.max(0.).sqrt()
            };
            speed / duration
        };
        self.collapse = (self.collapse + dt * rate).clamp(0., 1.);
        if self.collapse == 0. {
            self.strike = None;
        }
    }

    /// Collision spheres from the same fall and knee constraints as the
    /// skinner. Approximate bind offsets keep ray tests independent of GPU assets.
    pub(crate) fn strike_centers(&self) -> Option<[Vec3; 6]> {
        let s = self.strike.filter(Strike::active)?;
        let root = xz(self.pos, self.floor.max(super::footing(self.pos)));
        let yaw = Quat::from_rotation_y(self.yaw);
        let b = s.solve(self.collapse);
        let scale = b.scale;
        let skirt = s.model % 2 == 0 && s.model != 2;
        let mut knees = Vec3::ZERO;
        let mut ankles = Vec3::ZERO;
        for side in [1., -1.] {
            let hip = b.hip + b.pelvis * vec3(side * 0.113 * scale, -0.009, -0.009);
            let start = vec3(side * 0.135, 0., 0.16 * s.seated);
            let anchor = b.ankle(side, 0.092, skirt, start);
            let (thigh, shin) = b.leg_segments(side, hip, anchor, 0.442 * scale, 0.455 * scale);
            knees += (hip + thigh) * 0.5;
            ankles += (hip + thigh + shin) * 0.5;
        }
        let spine = b.pelvis.slerp(b.chest, 0.23);
        let upper = b.pelvis.slerp(b.chest, 0.78);
        // The seated clip starts leaning over the keys. The impulse drives
        // the shoulders past the skull before the neck catches up.
        let lean = (1. - b.standing) * (1. - smooth(0., 0.194, b.t));
        // The bent spine is shorter along its chord when the knee
        // catches. Keep the head sphere with the arc of the fitted rig.
        let bend = (b.pelvis * Vec3::Y).distance_squared(b.chest * Vec3::Y);
        let reach = 0.385 + 0.31 * scale - 0.09 * bend;
        let mut head = b.hip + upper * (vec3(0., reach, 0.034) + vec3(0., -0.065, 0.174) * lean)
            - b.direction * (0.086 * b.kick);
        let rest = smooth(b.shoulder - 0.012, b.head_contact() + 0.025, b.t);
        head.y += (b.head_height(s.model) + 0.023 * b.side.abs() - head.y) * rest;
        Some(
            [
                ankles.lerp(knees, 0.4),
                knees.lerp(b.hip, 0.32),
                b.hip,
                b.hip + spine * vec3(0., 0.16 * scale, -0.024),
                b.hip + upper * vec3(0., 0.475, 0.016),
                head,
            ]
            .map(|p| root + yaw * p),
        )
    }
}
const G: f32 = 9.81;

// A contact's short second flight ends at the same support, with no
// oscillation once the upward velocity has been spent.
fn rebound(age: f32, speed: f32) -> f32 {
    (age * (speed - 0.5 * G * age)).max(0.)
}

struct Body {
    t: f32,
    hip: Vec3,
    pelvis: Quat,
    chest: Quat,
    direction: Vec3,
    axis: Vec3,
    side: f32,
    forward: f32,
    sign: f32,
    scale: f32,
    standing: f32,
    kick: f32,
    knee: f32,
    plant: Vec3,
    landing: Vec3,
    settle: f32,
    land: f32,
    shoulder: f32,
    turn: f32,
    chest_height: f32,
    twist: f32,
}

impl Strike {
    fn solve(&self, collapse: f32) -> Body {
        self.solve_fitted(collapse, None)
    }

    fn solve_fitted(&self, collapse: f32, rest: Option<&[Vec3]>) -> Body {
        let t = collapse * Self::DURATION;
        let scale = self.hip_height();
        let energy = self.velocity.length();
        let bearing = self.velocity.with_y(0.).try_normalize().unwrap_or(Vec3::Z);
        let spin = (self.angular.y * 0.16 + self.bias * 0.61).clamp(-1., 1.);
        let sign = if spin < 0. { -1. } else { 1. };
        // An unweighted foot and an off-centre hit both turn the stumble.
        let direction = Quat::from_rotation_y(0.25 * spin + 0.115 * sign) * bearing;
        let axis = Vec3::Y.cross(direction);
        let phi = direction.x.atan2(direction.z);
        let face = (phi / FRAC_PI_2).round() * FRAC_PI_2;
        let side = face.sin().round();
        let forward = face.cos().round();
        let prone = forward.max(0.);
        let broad = self.model % 2 == 1;
        let seated = self.seated * self.seated * (3. - 2. * self.seated);
        let height = scale - (scale - 0.58) * seated;
        let seat = if side != 0. {
            0.198
        } else if prone > 0. {
            // Hip to front of the fitted garment in the rolled pose, mm.
            [
                159, 169, 197, 202, 163, 193, 160, 175, 160, 181, 163, 193, 161, 191, 160, 189,
            ][self.model] as f32
                * 0.001
        } else if self.model == 0 {
            0.146
        } else {
            super::fall::SEAT[self.model] as f32 * 0.001
        };
        let chest_height = if side != 0. {
            if broad { 0.258 } else { 0.220 }
        } else if prone > 0. {
            if broad { 0.195 } else { 0.176 }
        } else {
            0.13
        };
        // A seated performer has to come forward over the heels first.
        let delay = (0.216 - energy * 0.044
            + self.bias * 0.023
            + self.angular.dot(axis).clamp(-3., 3.) * 0.009
            + (0.135 * prone - 0.06) * seated)
            .max(0.08);
        // The free foot takes the first load. It can briefly brake a
        // sideways or backward fall. A forward fall folds onto one knee.
        let standing = 1. - seated;
        let release = delay + 0.05 * standing;
        let support = release + 0.126 * (1. - prone) * standing;
        let contact = seat + prone * (0.51 * scale - seat);
        let dip = (0.2 * G * standing * release * release).min(height - contact);
        let initial = 0.5 * dip / release;
        let drop = dip + (support - release) * initial;
        let hit = (initial * initial + 2. * G * (height - drop - contact)).sqrt();
        let knee = support + (hit - initial) / G;
        // A brief compression (two frames at 30 Hz) brakes the drop
        // but leaves the hips turning over the planted knee.
        let catch = knee + 2. / 30.;
        let tip_time = 0.228 * scale.sqrt();
        let land = if prone > 0. { catch + tip_time } else { knee };
        let shoulder = land + 0.139 - forward * 0.054 + 0.021 * self.bias;
        let settle = smooth(shoulder + 0.092, (shoulder + 0.382).min(Self::DURATION), t);
        let fall = t - support;
        let landed = seat + rebound(t - land, hit * 0.138);
        let y = if t >= knee {
            landed
        } else if t < release {
            let u = t / release;
            height - dip * u * u * (2.5 - 1.5 * u)
        } else {
            height - drop - initial * fall - 0.5 * G * fall.max(0.).powi(2)
        };
        let drag = (1. - (-4.8 * t).exp()) / 4.8;
        let brace = standing * smooth(0., 0.15, t) * (1. - smooth(0.17, knee - 0.1, t));
        let skid = smooth(delay * 0.65, knee + 0.20, t);
        let sweep = 0.36 + 0.17 * prone + 0.075 * self.gait - 0.12 * seated;
        let drift = direction * (scale * sweep) + axis * (0.088 * spin);
        let mut hip = (self.velocity * drag * (1. - 0.32 * brace)
            - Vec3::X * (sign * 0.036 * brace)
            + drift * skid
            - Vec3::Z * 0.30 * seated * (1. - skid))
            .with_y(y + self.velocity.y * t * (-8. * t).exp() * (1. - skid));
        let swing = self.angular * (t * (-6.6 * t).exp());
        let twist = phi - face;
        let yaw = self.angular.y.clamp(-4., 4.) * 0.082 * (1. - (-14. * t).exp());
        let turn = if prone > 0. {
            sign * (0.62 + 0.12 * spin.abs())
        } else if side == 0. {
            sign * (0.19 + spin.abs() * 0.13)
        } else {
            side * 0.29
        };
        let load = smooth(knee - 0.178, knee, t);
        let compress = ((t - knee) / (catch - knee)).clamp(0., 1.);
        let spill = ((t - catch) / tip_time).clamp(0., 1.);
        let pelvis_fall = ((t - delay * 0.52) / (land + 0.052 - delay * 0.52)).clamp(0., 1.);
        let hip_tilt = if prone > 0. {
            0.18 * load + 0.08 * compress + (FRAC_PI_2 - 0.26) * smooth(knee, land + 0.062, t)
        } else {
            FRAC_PI_2 * pelvis_fall.powf(1.93)
                - 0.16 * smooth(0., delay, t) * (1. - pelvis_fall) * (-forward).max(0.)
        };
        let hip_roll = turn * (1. - prone * (0.56 + 0.18 * settle));
        let pelvis_yaw = yaw * 0.39 + (twist + hip_roll - yaw * 0.39) * smooth(0.12, land, t);
        let pelvis = Quat::from_scaled_axis(swing * 0.22)
            * Quat::from_axis_angle(axis, hip_tilt)
            * Quat::from_rotation_y(pelvis_yaw)
            * Quat::from_rotation_z(sign * (0.16 * prone * load * (1. - spill) - 0.113 * brace));

        // The knee stays on the support as the hip travels around it.
        // Resolve the socket with the fitted femur on the rig and the
        // same nominal dimensions used by strike_centers for navigation.
        let plant = (self.velocity * 0.173
            + direction * (scale * (0.24 + 0.051 * self.gait - 0.18 * seated))
            + axis * (0.056 * spin - sign * 0.157 * scale))
            .with_y(0.056 + 0.013 * smooth(knee, knee + 0.21, t));
        if prone > 0. && load > 0. {
            let joint = if sign > 0. { 30 } else { 27 };
            let (offset, length) = rest.map_or(
                (vec3(-sign * 0.113 * scale, -0.009, -0.009), 0.442 * scale),
                |p| (p[joint] - p[1], p[joint].distance(p[joint + 1])),
            );
            let socket = pelvis * offset;
            let angle = ((landed + socket.y - plant.y) / length)
                .clamp(-1., 1.)
                .acos();
            let pivot = 0.244 + 0.154 * compress + (angle - 0.398) * spill * (0.67 + 0.33 * spill);
            let sweep = (direction + axis * (sign * (0.046 - 0.315 * spill))).normalize();
            let caught = plant - socket + (sweep * pivot.sin() + Vec3::Y * pivot.cos()) * length;
            let high = if t < knee {
                hip.y + (caught.y - contact) * load
            } else {
                caught.y
            };
            hip = hip.lerp(caught, load).with_y(high);
        }
        // The ribcage takes the impulse before the head and pelvis catch up.
        // The shoulder girdle has limited travel. A larger impulse carries
        // the whole body farther once the ribs reach their limit.
        let peak = 0.064 + 0.023 * (energy - 0.91).max(0.);
        let kick = smooth(0.008, peak, t) * (1. - smooth(peak, 0.204, t));
        let kick = kick * energy.min(0.99) * (1. - 0.51 * seated);
        let rock = energy.min(1.05) * 0.218 * (1. - (-13. * t).exp()) + 0.37 * kick;
        let tilt = FRAC_PI_2 - (chest_height - seat) / (0.47 * scale);
        let bounce = rebound(
            t - shoulder - 0.018 * prone,
            0.854 - 0.16 * (-forward).max(0.),
        );
        let pitch = if prone > 0. {
            let tip = ((t - catch) / (shoulder - catch)).clamp(0., 1.);
            let curl = smooth(0.12, knee + 0.054, t);
            rock + (1.07 - rock) * curl + 0.23 * compress + (tilt - 1.30) * tip
        } else {
            rock + (tilt - rock) * (t / shoulder).min(1.).powf(1.78)
        } - bounce / 0.46;
        let roll = 1. - settle;
        let chest_yaw = yaw
            + (twist + turn * (0.61 + (0.68 - 0.33 * prone) * roll) - yaw)
                * smooth(0.16, shoulder - 0.08 - 0.17 * prone, t);
        let flinch = smooth(0.01, 0.072, t) * (1. - smooth(0.073, 0.281, t));
        let chest = Quat::from_scaled_axis(swing)
            * Quat::from_axis_angle(axis, pitch)
            * Quat::from_rotation_y(chest_yaw)
            * Quat::from_rotation_z(
                sign * (energy.min(0.99) * 0.279 * flinch + 0.15 * prone * load * (1. - spill)),
            );
        Body {
            t,
            hip,
            pelvis,
            chest,
            direction,
            axis,
            side,
            forward,
            sign,
            scale,
            standing,
            kick,
            knee,
            plant,
            landing: self.velocity / 4.8 + drift,
            settle,
            land,
            shoulder,
            turn,
            chest_height: chest_height + bounce + (0.013 + 0.007 * prone) * roll,
            twist,
        }
    }
}
impl Body {
    fn head_contact(&self) -> f32 {
        self.shoulder + 0.052 - 0.03 * self.forward.max(0.)
    }

    fn head_height(&self, model: usize) -> f32 {
        let rest = if self.forward > 0. {
            if model == 6 { 0.144 } else { 0.13 }
        } else if model % 2 == 1 {
            0.111
        } else if matches!(model, 0 | 4 | 14) && self.forward < 0. {
            0.137
        } else {
            0.125
        };
        rest + 0.027 * self.side.abs()
            + 0.016 * self.forward.max(0.) * (1. - self.settle)
            + rebound(self.t - self.head_contact(), 0.967)
    }

    fn loose(&self, side: f32) -> f32 {
        (1. + side * self.sign) * 0.5
    }

    fn leg_segments(&self, side: f32, hip: Vec3, anchor: Vec3, a: f32, c: f32) -> (Vec3, Vec3) {
        let delta = anchor - hip;
        let direction = delta.try_normalize().unwrap_or(Vec3::NEG_Y);
        let knee_reach = |distance: f32| distance.clamp(0.195, a + c - 0.0002);
        let d = knee_reach(delta.length());
        let (k, radius) = joint_circle(a, c, d);
        // Select the same anatomical branch throughout the swivel. A
        // world X test would flip a knee on an oblique hit.
        let swing = smooth(self.knee - 0.28, self.knee - 0.04, self.t);
        let loose = self.loose(side);
        let spread = 0.21 + 0.19 * loose * swing;
        let pole = Quat::from_rotation_arc(Vec3::NEG_Y, direction)
            * Quat::from_rotation_y(self.twist * swing + side * spread)
            * Vec3::Z;
        if self.forward > 0. {
            // The loaded knee takes the weight. The other leg is
            // still stepping and swings around it before folding down.
            let start = self.knee - 0.112 - 0.033 * loose - 0.07 * (1. - self.standing);
            let fold = smooth(start, self.knee + 0.061 * loose, self.t);
            let out = self.axis * side;
            let target = if loose == 0. {
                (self.plant - hip).normalize()
            } else {
                let pivot = smooth(self.knee - 0.045, self.land - 0.012, self.t);
                // Open the free knee while the shin is still airborne.
                let angle = 0.73 + 1.39 * pivot;
                let sweep = self.direction * angle.cos() + out * angle.sin();
                let pad = 0.069 + 0.119 * (1. - pivot);
                let down = ((hip.y - pad) / a).clamp(-1., 0.96);
                sweep * (1. - down * down).sqrt() - Vec3::Y * down
            };
            let bent = (direction * k + pole * radius) / a;
            let thigh = contact(bent.slerp(target, fold), hip.y, a, self.plant.y) * a;
            let across = ((anchor - self.plant).dot(out) / c).clamp(-0.28, 0.4);
            let trail = -self.direction + out * if loose > 0. { -0.484 } else { across };
            let pivot = smooth(start - 0.015, self.knee + 0.06 * loose, self.t);
            let from = (direction * d - bent * a).with_y(0.);
            let back = (0.084 - from.dot(trail)).max(0.) * (1. - self.standing);
            let drag = (from + trail * back).lerp(trail * c, pivot);
            let rise = (delta.y - thigh.y).clamp(-c, c);
            let shin =
                drag.normalize_or(-self.direction) * (c * c - rise * rise).sqrt() + Vec3::Y * rise;
            // While rising out of a chair, blend the shoe positions on
            // the floor and refit the knee. Blending two shin rotations
            // here would sweep the sole through the floor.
            let pin = (1. - self.standing) * (1. - smooth(0.06, 0.235, self.t));
            if pin > 0. {
                let ankle = (thigh + shin).lerp(delta, pin);
                let axis = ankle.normalize_or(direction);
                let span = knee_reach(ankle.length());
                let (mid, radius) = joint_circle(a, c, span);
                let knee = axis * mid
                    + support_plane(axis, thigh, hip + axis * mid, radius, 0.085) * radius;
                return (knee, axis * span - knee);
            }
            return (thigh, shin);
        }
        let n = support_plane(direction, pole, hip + direction * k, radius, 0.085);
        let thigh = direction * k + n * radius;
        let shin = direction * d - thigh;
        (thigh, shin)
    }

    fn step(&self) -> f32 {
        smooth(0.063, 0.247, self.t)
    }

    fn ankle(&self, side: f32, height: f32, skirt: bool, start: Vec3) -> Vec3 {
        let loose = self.loose(side);
        let lead = self.step();
        let step = self.direction * 0.154 + Vec3::X * (0.039 * side);
        let stance = start + step * (loose * self.standing * lead);
        let kick = if skirt { 0.61 } else { 1. };
        let flop = rebound(
            self.t - self.land - 0.017 - loose * 0.058,
            (0.71 + loose * 0.24) * kick,
        );
        let lift = self.standing * loose * 0.074 * 4. * lead * (1. - lead);
        let height = height + lift + flop;
        if self.forward > 0. {
            // Release the toe before the folding knee draws the shin back.
            let toe_off = self.knee - 0.082 - 0.038 * loose;
            let release = self.knee + 0.117 + loose * 0.14;
            let trail = self.standing
                * smooth(toe_off, self.knee + 0.052, self.t)
                * (1. - smooth(release, self.land + 0.017 + loose * 0.058, self.t));
            return stance.with_y(height + trail * (0.018 + 0.041 * loose));
        }
        // A falling hip is a moving target. Sweep each foot once, in
        // the air, to its resting place relative to the landing instead.
        let slide = smooth(
            self.land - 0.315 + loose * 0.071,
            self.land + 0.048 + loose * 0.111,
            self.t,
        );
        let across = self.axis * (self.forward - self.side);
        let bend = if self.side == 0. {
            loose
        } else {
            (1. - self.side * side) * 0.5
        };
        let width = if skirt { 0.126 } else { 0.148 + 0.079 * bend };
        let shortening = if skirt { 0.042 } else { 0.204 };
        let end = self.landing - self.direction * (self.scale * (0.87 - shortening * bend))
            + across * (width * side + 0.085 * self.side.abs());
        let arc = slide * (1. - slide) * (0.19 + 0.14 * loose);
        let ankle = stance.lerp(end, slide).with_y(height + arc);
        // A short backwards step can leave the heel directly under
        // the falling socket. Keep the shin trailing before that axis
        // turns vertical and the IK bend plane becomes ambiguous.
        let reach = (0.43 * self.scale - (self.hip - ankle).dot(self.direction)).max(0.);
        ankle - self.direction * reach * smooth(self.land - 0.247, self.land - 0.049, self.t)
    }
}

// A two-link chain with fixed endpoints can swivel about their axis.
// Return the center distance along the axis and the radius of that circle.
fn joint_circle(a: f32, c: f32, d: f32) -> (f32, f32) {
    let mid = (d * d + a * a - c * c) / (2. * d);
    (mid, (a * a - mid * mid).max(0.).sqrt())
}

// Keep the bend on the part of the circle above the support plane.
fn support_plane(axis: Vec3, pole: Vec3, center: Vec3, r: f32, height: f32) -> Vec3 {
    let out = Vec3::Y.cross(axis);
    let mut n = (pole - axis * axis.dot(pole))
        .try_normalize()
        .unwrap_or(Vec3::Z);
    if center.y + r * n.y < height
        && let Some(out) = out.try_normalize()
    {
        let up = axis.cross(out);
        let elevation = ((height - center.y) / (r * up.y).max(1e-5)).clamp(-1., 1.);
        let across = if n.dot(out) < 0. { -1. } else { 1. };
        n = up * elevation + out * (across * (1. - elevation * elevation).sqrt());
    }
    n
}

impl Rig<'_> {
    fn leg(&mut self, b: &Body, upper: usize, side: f32, skirt: bool, from: Mat4, pelvis: Mat4) {
        let ankle = upper + 2;
        let first = self.rest[upper + 1] - self.rest[upper];
        let second = self.rest[ankle] - self.rest[upper + 1];
        let (a, c) = (first.length(), second.length());
        let loose = b.loose(side);
        let relax = if b.forward > 0. {
            smooth(
                b.knee - 0.076 - 0.047 * loose,
                b.knee + 0.156 + 0.195 * loose,
                b.t,
            )
        } else {
            smooth(
                b.land - 0.31 + loose * 0.08,
                b.land + 0.20 + loose * 0.13,
                b.t,
            )
        };
        let yaw = if b.forward > 0. {
            1.48 + 0.04 * loose
        } else {
            0.48 + 0.46 * loose
        };
        let toe = Quat::from_axis_angle(b.axis, FRAC_PI_2)
            * Quat::from_rotation_y(
                b.twist
                    + if b.side == 0. {
                        side * yaw
                    } else {
                        0.09 * b.side
                    },
            );
        let toe = toe * Quat::from_rotation_x(b.forward.max(0.) * (0.41 - 0.19 * loose));
        let foot = Quat::from_mat4(&from);
        let heel = loose * b.standing * smooth(0.03, 0.108, b.t) * (1. - b.step());
        let lift = Quat::from_rotation_x(0.44 * heel);
        let rot = (foot * lift).slerp(toe, relax);
        // Heel, outside edge and toe cap of the fitted shoes. Rolling onto
        // the toe changes the ankle height before the foot leaves the floor.
        let sole = self.rest[ankle].y;
        let down = rot.inverse() * Vec3::NEG_Y;
        // Low-heeled trousers have a cuff wider than the heel.
        let cuff = if skirt { 0. } else { (0.1 - sole).max(0.) };
        let clearance = (0.042 * down.x.abs()
            + (-down.y * sole).max(0.)
            + (down.z * (0.221 * b.scale)).max(-down.z * (sole * 0.65)))
        .max(0.043)
            + (0.011 * b.side.abs() + cuff * b.forward.max(0.)) * relax;
        let pivot = vec3(0., -sole, 0.19 * b.scale);
        let start = from.w_axis.truncate() + foot * (pivot - lift * pivot);
        let anchor = b.ankle(side, clearance, skirt, start);
        let hip = pelvis.transform_point3(self.rest[upper] - self.rest[1]);
        let (thigh, shin) = b.leg_segments(side, hip, anchor, a, c);
        let q =
            Quat::from_rotation_arc((b.pelvis * first).normalize(), thigh.normalize()) * b.pelvis;
        let hinge = q * first.cross(second).normalize();
        // Don't chase the hinge normal as a straight knee passes
        // through zero bend.
        let normal = thigh.cross(shin);
        let twist = thigh.normalize().dot(hinge.cross(normal)) / normal.length().max(a * c * 0.31);
        let q = Quat::from_axis_angle(thigh.normalize(), 0.68 * twist) * q;
        let lower = Quat::from_rotation_arc((q * second).normalize(), shin.normalize()) * q;
        self.local[upper] = Quat::from_mat4(&pelvis).inverse() * q;
        self.local[upper + 1] = q.inverse() * lower;
        self.local[ankle] = lower.inverse() * rot;
    }
}
// Project a bone direction onto its cone of admissible floor contacts.
// Tangential speed can carry the elbow or hand along the floor after impact.
fn contact(dir: Vec3, y: f32, length: f32, radius: f32) -> Vec3 {
    let v = dir.normalize();
    let rise = v.y.max((radius - y) / length).clamp(-1., 1.);
    let tangent = v.with_y(0.).try_normalize().unwrap_or(Vec3::X);
    tangent * (1. - rise * rise).sqrt() + Vec3::Y * rise
}

impl Rig<'_> {
    fn fall_arm(&mut self, b: &Body, upper: usize, side: f32, yaw: Quat, origin: Vec3) {
        let wrist = upper + 2;
        let first = self.rest[upper + 1] - self.rest[upper];
        let second = self.rest[wrist] - self.rest[upper + 1];
        let parent = self.world[upper - 1];
        let shoulder = parent.transform_point3(self.rest[upper] - self.rest[upper - 1]);
        let q = yaw.inverse() * Quat::from_mat4(&parent);
        let loose = b.loose(side);
        let lead = if b.side == 0. {
            loose
        } else {
            (1. + b.side * side) * 0.5
        };
        let t = b.t;
        let prone = b.forward.max(0.);
        let reach_at = (b.shoulder - 0.03 - 0.09 * lead - 0.13 * prone).max(0.42);
        let fly = smooth(0.08 + 0.06 * lead, reach_at, t);
        let trail = lead * prone;
        let follow = smooth(
            0.08 + 0.06 * lead + 0.069 * trail,
            reach_at + 0.08 * trail,
            t,
        );
        let land = smooth(b.shoulder - 0.13, b.shoulder + 0.166 + 0.03 * loose, t);
        let swing = smooth(0.012, 0.076, t) * (1. - smooth(0.102, 0.29, t));
        let sweep = if b.side == 0. {
            b.axis * (b.forward * side)
        } else {
            Vec3::Z
        };
        // The nearer elbow flies out. Its hand folds in as the opposite
        // forearm swings past, too late to arrest the fall.
        let flare = (1.56 - 1.07 * lead) * swing;
        let guard = prone
            * (1. - lead)
            * smooth(0.075, 0.225, t)
            * (1. - smooth(b.knee - 0.078, b.land - 0.021, t));
        let down = vec3((0.14 + flare) * side, -1., 0.01) - b.direction * (0.86 * swing)
            + (sweep * 0.67 - b.direction * 0.82) * guard;
        let catch = (1. - lead) * smooth(0.042, 0.216, t) * (1. - smooth(0.216, b.land, t));
        let drag = vec3((0.08 + (0.54 * lead - 0.35) * swing) * side, -0.9, 0.27)
            - b.direction * (0.38 * swing)
            + vec3(-0.47 * side, 0.49, 0.43) * catch
            + (Vec3::Y * 0.91 - sweep * 0.66 + Vec3::Z * 0.36) * guard;
        let (arm, forearm) = if b.side != 0. {
            (
                sweep * (0.41 + lead * 0.84) + b.direction * (-0.79 + 0.52 * lead),
                sweep * (1. - lead * 0.75) + b.direction * (0.13 + 0.83 * lead),
            )
        } else if b.forward > 0. {
            (
                sweep * (0.36 + 0.58 * lead) + b.direction * (-1.24 + 2.18 * lead),
                sweep * (0.97 - lead * 1.38) + b.direction * (0.18 + 0.96 * lead),
            )
        } else {
            (
                sweep * (0.43 + 0.74 * lead) - b.direction * (0.88 - 0.36 * lead),
                sweep * (0.85 - 0.89 * lead) + b.direction * (-0.47 + 1.52 * lead),
            )
        };
        let turn = side * (0.28 - lead * 0.51) * (1. - b.settle);
        let arm = Quat::from_rotation_y(-turn * 0.65) * arm.normalize()
            + b.direction * (0.16 * (1. - land));
        let forearm =
            Quat::from_rotation_y(turn) * forearm.normalize() + b.direction * (0.37 * (1. - land));
        let elbow_y = 0.068
            + 0.008 * prone
            + 0.017 * b.side.abs()
            + rebound(t - b.shoulder + 0.039 - 0.051 * lead, 0.78);
        let wrist_y = 0.068
            + 0.005 * (1. - b.settle)
            + prone * (0.004 - 0.012 * lead)
            + rebound(t - b.shoulder - 0.016 + 0.061 * lead, 0.94);
        let socket = yaw.inverse() * (shoulder - origin);
        let (a, c) = (first.length(), second.length());
        let brace = prone * (1. - lead) * smooth(b.knee - 0.15, b.knee + 0.10, t);
        let reach = b.side.abs() * (1. - lead);
        let hang = trail * (1. - smooth(b.knee - 0.06, b.shoulder - 0.04, t));
        let mut u = down.lerp(
            arm - Vec3::Y * (0.67 + 0.87 * reach - prone * (0.26 - 0.47 * lead)),
            fly * (1. - guard * 0.71),
        );
        let mut v = drag.lerp(
            forearm - Vec3::Y * (0.55 + 1.08 * reach + 0.74 * hang),
            follow * (1. - guard * 0.64),
        );
        if brace > 0. {
            // Aim past the catching knee, leaving a bend even at full
            // reach. The shoulder overtakes the planted hand, forcing
            // the elbow out and back until the sleeve meets the rug.
            let target = b.plant + (b.direction * 0.88 + sweep * 0.40) * b.scale;
            let delta = target.with_y(wrist_y) - socket;
            let axis = delta.normalize_or(Vec3::NEG_Y);
            let d = delta.length().clamp((a - c).abs() + 0.001, (a + c) * 0.95);
            let (mid, r) = joint_circle(a, c, d);
            let pole = sweep * 0.4 - b.direction - Vec3::Y * 0.5;
            let n = support_plane(axis, pole, socket + axis * mid, r, elbow_y);
            let elbow = axis * mid + n * r;
            u = u.slerp(elbow, brace);
            v = v.slerp(axis * d - elbow, brace);
        }
        let u = contact(u, socket.y, a, elbow_y);
        let y = socket.y + u.y * a;
        let v = contact(v, y, c, wrist_y);
        let up = Quat::from_rotation_arc((q * first).normalize(), u) * q;
        let fore = Quat::from_rotation_arc((up * second).normalize(), v) * up;
        self.local[upper] = q.inverse() * up;
        self.local[upper + 1] = up.inverse() * fore;
        // Transport the hand with the forearm until contact. A palm
        // normal derived from gravity flips as a hanging wrist passes
        // through vertical.
        let finger = self.rest[wrist + 1] - self.rest[wrist];
        let wrist_height = y + v.y * c;
        let relax = smooth(0.05, 0.35, wrist_height);
        let open = smooth(
            b.shoulder + 0.094 + 0.043 * lead,
            (b.shoulder + 0.423).min(Strike::DURATION),
            t,
        );
        // The fingers keep their heading as the elbow swivels over the palm.
        let point = (Quat::from_rotation_y(-side * 0.31 * (1. - open) * land) * v)
            .lerp(b.direction * 0.84 + sweep * 0.54, brace * (1. - relax));
        let lift = contact(
            point.with_y((v.y - 0.18) * relax),
            wrist_height,
            0.17,
            0.076 - 0.007 * prone + 0.007 * land * (1. - open),
        );
        let hand = Quat::from_rotation_arc((fore * finger).normalize(), lift) * fore;
        self.local[wrist] = fore.inverse() * hand;
        if prone > 0. {
            let bind = super::hand_frame(finger, self.rest[wrist + 4] - self.rest[wrist]);
            let thumb = vec3(-side * lift.z, 0.53 - 0.27 * lead, side * lift.x);
            let palm = Quat::from_mat3(&(super::hand_frame(lift, thumb) * bind.transpose()));
            let weight = smooth(0.17, (b.shoulder - 0.096).max(0.36), t);
            let turn = self.local[wrist].slerp(fore.inverse() * palm, weight);
            self.local[wrist] = turn;
        }
        self.loose_hand(
            wrist,
            side,
            0.17 + (0.06 - prone * 0.14) * land
                + 0.27 * guard * (1. - brace)
                + 0.177 * land * (1. - open)
                - 0.112 * brace * (1. - land),
        );
    }
}
impl Rig<'_> {
    pub(super) fn recoil(&mut self, m: &Motion, floor: f32, s: &Strike, skirt: bool) {
        let b = s.solve_fitted(m.collapse, Some(self.rest));
        let t = b.t;
        let origin = xz(m.pos, floor);
        let yaw = Quat::from_rotation_y(m.yaw);
        let base = Mat4::from_rotation_translation(yaw, origin);
        let inv = base.inverse();
        let feet = [29, 32].map(|j| inv * self.world[j]);
        let prior = self.local;
        self.local.fill(Quat::IDENTITY);
        let release = smooth(0., 0.194, t);
        let seated = 1. - b.standing;
        let initial = self.rest[1]
            .with_y(s.hip_height() - (s.hip_height() - 0.58) * seated)
            .with_z(-0.30 * seated);
        let carry = self.base.w_axis.truncate() - origin - yaw * (initial - self.rest[1]);
        self.base = Mat4::from_rotation_translation(
            Quat::from_mat4(&self.base).slerp(yaw, release),
            origin + yaw * (b.hip - self.rest[1]) + carry * (1. - release),
        );
        // A startled guest may already have dipped at the knees.
        self.offset[1] *= 1. - release;
        self.local[1] = b.pelvis;
        let bend = Quat::IDENTITY.slerp(b.pelvis.inverse() * b.chest, 1. / 3.);
        self.local[2..=4].fill(bend);
        for j in 0..=4 {
            self.local[j] *= prior[j].slerp(Quat::IDENTITY, release);
        }
        self.forward(0, 5);
        // Use the fitted ribcage and shoulder width to close the last
        // few centimetres of the landing on the support plane.
        let settle = smooth(b.shoulder - 0.065, b.shoulder + 0.015, t);
        let height = self.world[4]
            .transform_point3((self.rest[6] + self.rest[16]) * 0.5 - self.rest[4])
            .y
            - floor;
        let adjust = ((height - b.chest_height) / 0.37).clamp(-0.34, 0.34);
        let turn = Quat::from_axis_angle(b.axis, adjust * settle);
        // The low shoulder meets the rug as the hip lands, before
        // the middle of the chest. Unwind the roll on first contact.
        let unroll = if b.forward > 0. {
            smooth(b.land - 0.05, b.land, t) * (0.20 - 0.06 * settle)
        } else {
            0.14 * settle
        };
        let chest = b.chest * Quat::from_rotation_y(-b.turn * unroll);
        let parent = Quat::from_mat4(&self.world[1]);
        if unroll > 0. {
            self.local[2..=4]
                .fill(Quat::IDENTITY.slerp(parent.inverse() * yaw * turn * chest, 1. / 3.));
        }
        self.forward(0, 5);
        // Protraction moves the shoulder line with the blow without taking
        // the neck along. Solve the arms from those displaced sockets.
        let local_ray = Quat::from_mat4(&self.world[4]).inverse() * yaw * b.direction;
        let round = b.forward.max(0.) * smooth(b.knee - 0.095, b.shoulder, t);
        for (j, side) in [(5, 1.), (15, -1.)] {
            let thrust = (Vec3::X * side).cross(local_ray) * (0.455 * b.kick);
            let brace = (b.side * side).max(0.) * smooth(b.land - 0.08, b.shoulder, t);
            let curl = round * (0.177 + 0.039 * b.loose(side)) - 0.31 * brace;
            self.local[j] = Quat::from_scaled_axis(thrust)
                * Quat::from_rotation_y(-side * curl)
                * prior[j].slerp(Quat::IDENTITY, release);
        }
        self.forward(5, 6);
        self.forward(15, 16);
        self.forward(25, 26);
        let head_contact = b.head_contact();
        // Start turning the cheek on the way down, before the shoulder
        // stops. Waiting for chest contact would snap the neck sideways.
        let lay = smooth(
            b.shoulder - 0.042 - 0.053 * b.forward.max(0.),
            head_contact,
            t,
        );
        let neck = self.world[25].w_axis.truncate();
        let head_dir = self.rest[26] - self.rest[25];
        let neck_q = yaw.inverse() * Quat::from_mat4(&self.world[25]);
        // The skull initially resists the chest acceleration, then overtakes
        // the ribs as the unsupported neck flexes.
        let lag = smooth(0.008, 0.056, t)
            * (1. - smooth(0.069, 0.172, t))
            * (s.velocity.length() * 1.1).min(1.)
            * (1. - 0.32 * seated);
        let inertia = (-0.944 * lag + 0.268 * smooth(0.086, 0.182, t)
            - 0.398 * smooth(0.195, b.shoulder, t))
            * (1. - lay);
        let start = Quat::from_axis_angle(b.axis, inertia) * (neck_q * head_dir);
        let desired = b.head_height(s.model);
        let rise = ((floor + desired - neck.y) / head_dir.length()).clamp(-0.86, 0.64);
        let end = (b.direction * (1. - rise * rise).sqrt() + Vec3::Y * rise) * head_dir.length();
        let delta = start.lerp(end, lay);
        let dir = contact(delta, neck.y - floor, head_dir.length(), desired);
        let nod = Quat::from_rotation_arc((neck_q * head_dir).normalize(), dir);
        let glance = b.sign
            * (0.28 * smooth(0.04, 0.31, t)
                + (if b.forward > 0. {
                    0.86
                } else if b.side != 0. {
                    -0.22 + 0.39 * (1. - b.settle)
                } else {
                    0.62
                }) * smooth(0.25, head_contact + 0.16, t));
        self.local[25] = neck_q.inverse() * nod * neck_q;
        self.local[26] =
            Quat::from_rotation_y(glance) * Quat::from_rotation_x(0.14 * smooth(0.12, 0.36, t));
        self.local[26] = (nod * neck_q).inverse()
            * Quat::from_axis_angle(b.axis, -0.112 * lag)
            * (nod * neck_q)
            * self.local[26];
        if b.side == 0. {
            // The temple or back of the head stays supported while the
            // shoulders rebound. The skull shouldn't copy the neck bend.
            let (tilt, turn) = if b.forward > 0. {
                (
                    0.42 + 0.074 * (1. - b.settle),
                    1.18 - 0.45 * (1. - b.settle),
                )
            } else {
                (0.06, 0.87 + 0.45 * (1. - b.settle))
            };
            let skull = Quat::from_axis_angle(b.axis, FRAC_PI_2 + tilt)
                * Quat::from_rotation_y(b.twist + b.sign * turn);
            self.local[26] = self.local[26].slerp((nod * neck_q).inverse() * skull, lay);
        }
        for j in [25, 26] {
            self.local[j] *= prior[j].slerp(Quat::IDENTITY, smooth(0., 0.18, t));
        }

        for (j, side) in [(0, 1.), (1, -1.)] {
            let upper = 27 + j * 3;
            self.leg(&b, upper, side, skirt, feet[j], inv * self.world[1]);
            let arm = 6 + 10 * j;
            self.fall_arm(&b, arm, side, yaw, origin);
            let lag = 0.038 * b.loose(side);
            for k in upper..upper + 3 {
                self.local[k] =
                    prior[k].slerp(self.local[k], smooth(0., 0.052 + 0.023 * seated, t));
            }
            for k in arm..arm + 9 {
                self.local[k] =
                    prior[k].slerp(self.local[k], smooth(0., 0.103 + lag + 0.09 * seated, t));
            }
        }
        let close = smooth(0.035, 0.256, t);
        self.offset[33] = self.offset[33].lerp(vec3(0., -0.0186, 0.0075), close);
        self.offset[34] = self.offset[34].lerp(vec3(0., -0.0186, -0.0075), close);
        for joint in &mut self.offset[35..=37] {
            *joint *= 1. - close;
        }
        self.offset[38] = self.offset[38].lerp(vec3(0., -0.003, -0.001), close);
    }
}
#[cfg(test)]
#[path = "strike_test.rs"]
mod tests;

#[test]
fn a_late_view_finds_the_same_piece_of_jacket_after_the_guest_moves() {
    let dir = crate::data::Resources::locate().unwrap().wardrobe;
    let cast = Wardrobe::load(&dir).unwrap();
    let actor = &cast.actors()[1];
    let (vertices, indices) = actor.mesh(&dir).unwrap();
    let mesh = StrikeMesh::new(&vertices, indices, &actor.parts);
    let mut m = Motion {
        floor: 2.,
        yaw: 0.46,
        gait: 0.62,
        travel: 0.27,
        ..Motion::default()
    };
    let mut s = Strike::capture(1, &m, 0.75, Performance::default());
    let ray = Quat::from_rotation_y(m.yaw) * Vec3::Z;
    s.impulse(&m, ray, vec3(0., 3.31, 0.) - ray * 0.22, 1.);
    let mut tear = Tear::default();
    assert_eq!(tear.sample(&cast, 1, &m, &mesh), [Vec4::ZERO; 3]);
    m.strike = Some(s);
    let point = tear.sample(&cast, 1, &m, &mesh);
    assert!(point[0].z < 0.);
    // The tear opens over the first few ticks. Its surface coordinates
    // and orientation must remain fixed, even with a cold projection cache.
    assert_eq!(point[0].w, 0.12);
    let mut open = point;
    m.collapse = 0.03 / Strike::DURATION;
    open[0].w = 0.12 + 0.03 / 0.061;
    let partial = tear.sample(&cast, 1, &m, &mesh);
    assert!(partial[0].abs_diff_eq(open[0], 1e-6));
    assert_eq!(partial[1..], open[1..]);
    open[0].w = 1.;
    m.collapse = 1.;
    m.pos.x += 1.25;
    m.yaw += 1.4;
    assert_eq!(tear.sample(&cast, 1, &m, &mesh), open);
    assert_eq!(Tear::default().sample(&cast, 1, &m, &mesh), open);
}
