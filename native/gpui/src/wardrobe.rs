//! Read the fitted MakeHuman wardrobe directly. The authored clips are local
//! rotations. Navigation drives stride length and the duet shares two goals
//! in world coordinates, solved in each dancer's shoulder space.
use crate::data::{Gesture, read_json, xz};
use anyhow::{Context, Result, ensure};
use bytemuck::{Pod, Zeroable};
use dream_scenery::piano::{KEY_Y, KEY_Z, STAND_Z};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4, vec3};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::Path};

mod anatomy;
pub mod cloth;
pub mod face;
mod fall;
mod fingers;
mod flinch;
mod gaze;
pub mod hair;
pub(crate) mod identity;
pub mod momentum;
pub(crate) mod outfit;
mod palms;
mod pivot;
pub(crate) mod ride;
pub(crate) mod run;
mod seat;
pub(crate) mod stance;
mod strike;
pub mod teeth;
pub mod trim;
pub(crate) mod tulle;
pub(crate) mod waltz;
pub mod wearer;
pub(crate) use strike::{Strike, StrikeMesh, Tear};
pub mod satin;
pub const BONES: usize = 39;
/// Skirt, eyes and two twist frames per forearm. Keep the WGSL stride in sync.
pub const PALETTE: usize = BONES + 7;
const EYES: usize = BONES + 1;
pub const CAST: usize = 40;
/// Body, costume and clip family only. Face identity lives in `identity`.
pub fn model_id(id: usize) -> usize {
    if id < 8 { id } else { 8 + id % 8 }
}

#[derive(Deserialize, Clone)]
pub struct Part {
    pub kind: String,
    pub albedo: String,
    pub normal: Option<String>,
    pub indices: usize,
}
#[derive(Deserialize)]
pub struct Actor {
    pub file: String,
    pub height: f32,
    pub vertices: usize,
    pub parts: Vec<Part>,
    pub joints: Vec<Vec3>,
}
#[derive(Deserialize)]
struct Index {
    version: u32,
    names: Vec<String>,
    parents: Vec<i32>,
    actors: Vec<Actor>,
}
#[derive(Deserialize)]
struct Clip {
    name: String,
    seconds: f32,
    travel: f32,
    frames: usize,
    bones: Vec<String>,
    offset: usize,
}
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
#[repr(C)]
pub struct SkinVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub weights: [f32; 4],
    pub joints: [u8; 4],
    /// Skin only: the open direction and the closed share, from `render::faces`.
    pub open: [i8; 4],
}
const _: () = assert!(size_of::<SkinVertex>() == 56);
const _: () = assert!(PALETTE <= 256);
/// How far the neck, head and face joints carry a vertex.
pub fn on_head(v: &SkinVertex) -> f32 {
    let held = |j: u8| matches!(j, 25 | 26 | 33..=38);
    let own = v.joints.iter().zip(v.weights).filter(|&(&j, _)| held(j));
    own.map(|(_, w)| w).sum()
}

impl Actor {
    pub fn mesh(&self, dir: &Path) -> Result<(Vec<SkinVertex>, Vec<u16>)> {
        let bytes = fs::read(dir.join(&self.file))?;
        let n = self.vertices * size_of::<SkinVertex>();
        ensure!(
            bytes.len() == n + 2 * self.parts.iter().map(|p| p.indices).sum::<usize>(),
            "invalid mesh size {}",
            self.file
        );
        let mut vertices: Vec<SkinVertex> = bytemuck::pod_collect_to_vec(&bytes[..n]);
        let elements: Vec<u16> = bytemuck::pod_collect_to_vec(&bytes[n..]);
        for v in &mut vertices {
            // The file gives each joint 16 bits. One byte is enough.
            let joints: [u16; 4] = bytemuck::cast([v.joints, v.open.map(|b| b as u8)]);
            ensure!(
                joints.iter().all(|&j| (j as usize) < BONES)
                    && (v.weights.iter().sum::<f32>() - 1.).abs() < 0.01,
                "bad weights {}",
                self.file
            );
            (v.joints, v.open) = (joints.map(|j| j as u8), [0; 4]);
        }
        ensure!(
            elements.iter().all(|&j| (j as usize) < self.vertices),
            "bad index {}",
            self.file
        );
        self.relax_brows(&mut vertices, &elements);
        let mut first = 0;
        for p in &self.parts {
            if p.kind == "skin" {
                fingers::relax(&mut vertices, &elements[first..first + p.indices]);
            }
            first += p.indices;
        }
        for i in self.eye_elements(&elements) {
            let v = &mut vertices[i];
            v.weights = [1., 0., 0., 0.];
            v.joints = [(EYES + usize::from(v.pos[0] < 0.)) as u8, 0, 0, 0];
        }
        Ok((vertices, elements))
    }
    /// Several of the brows were fitted falling towards the nose, which makes
    /// a calm face look furious. Lift the inner ends until they lie easy.
    fn relax_brows(&self, vertices: &mut [SkinVertex], elements: &[u16]) {
        let mut first = 0;
        let part = self.parts.iter().find(|p| {
            first += p.indices;
            p.kind == "brow"
        });
        let Some(part) = part else { return };
        let hairs: BTreeSet<_> = elements[first - part.indices..first].iter().collect();
        let height = |from: f32, to: f32| {
            let near = hairs.iter().map(|&&i| vertices[i as usize].pos);
            let there: Vec<_> = near.filter(|p| (from..to).contains(&p[0].abs())).collect();
            there.iter().map(|p| p[1]).sum::<f32>() / there.len().max(1) as f32
        };
        let lift = (0.8 * (height(0.030, 0.042) - height(0., 0.018) - 0.0015)).max(0.);
        for &&i in &hairs {
            let [x, y, z] = &mut vertices[i as usize].pos;
            let inner = 1. - smooth(0.012, 0.038, x.abs());
            *y += lift * inner;
            *z += 0.12 * lift * inner;
        }
    }
}

struct Frame<'a> {
    a: &'a [Vec4],
    b: &'a [Vec4],
    t: f32,
}
impl Clip {
    /// The files hold fifteen poses a second. Lead a smooth curve through them,
    /// or every limb would change its speed with a jerk at each pose.
    fn refine(&mut self, values: &[Vec4], out: &mut Vec<Vec4>) {
        const FINER: usize = 4;
        let (width, span, from) = (self.bones.len() + 1, self.frames - 1, self.offset);
        self.offset = out.len();
        for k in 0..=span * FINER {
            let t = (k % FINER) as f32 / FINER as f32;
            for i in 0..width {
                // Every clip ends where it began.
                let pose = |ahead: usize| values[from + (k / FINER + ahead) % span * width + i];
                let b = pose(0);
                // A rotation and its negative are the same turn.
                let turn = i + 1 < width;
                let [a, c, d] = [span - 1, 1, 2]
                    .map(pose)
                    .map(|q| if turn && q.dot(b) < 0. { -q } else { q });
                let curve = b
                    + (c - a) * (0.5 * t)
                    + (a * 2. - b * 5. + c * 4. - d) * (0.5 * t * t)
                    + (b * 3. - a - c * 3. + d) * (0.5 * t * t * t);
                out.push(if turn { curve.normalize() } else { curve });
            }
        }
        self.frames = span * FINER + 1;
    }
    fn frame<'a>(&self, values: &'a [Vec4], phase: f32) -> Frame<'a> {
        let span = self.frames - 1;
        let x = phase.rem_euclid(1.) * span as f32;
        let stride = self.bones.len() + 1;
        let at = self.offset + (x as usize).min(span - 1) * stride;
        Frame {
            a: &values[at..at + stride],
            b: &values[at + stride..at + 2 * stride],
            t: x.fract(),
        }
    }
}
impl Frame<'_> {
    fn q(&self, i: usize) -> Quat {
        Quat::from_vec4(self.a[i]).slerp(Quat::from_vec4(self.b[i]), self.t)
    }
    fn root(&self) -> Vec3 {
        let n = self.a.len() - 1;
        self.a[n].lerp(self.b[n], self.t).truncate()
    }
}

pub struct Wardrobe {
    index: Index,
    clips: Vec<Vec<Clip>>,
    values: Vec<Vec4>,
    channels: Vec<usize>,
    /// Centre of each actor's two eyeballs in the bind pose.
    eyes: Vec<[Vec3; 2]>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stasis {
    /// World clock captured at the moment stasis engaged.
    pub time: f32,
    /// Shared performance state captured at the moment stasis engaged.
    pub show: Performance,
    /// Whether clothing was burning at the moment stasis engaged.
    pub burning: bool,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Motion {
    pub pos: Vec2,
    /// Feet in the room frame. Platform motion is separate from the local
    /// stride used to sample the walk clip.
    pub floor: f32,
    pub fall: f32,
    pub yaw: f32,
    pub travel: f32,
    /// Metres a second over the floor, and the push that is changing it.
    pub speed: f32,
    pub push: f32,
    /// How far the arms have gone over from a walk to a run.
    pub pump: f32,
    pub(crate) pivot: pivot::Pivot,
    pub gait: f32,
    pub seated: f32,
    pub social: f32,
    pub attention: f32,
    /// A signed weight toward the person sharing this portrait.
    pub lean: f32,
    pub clasp: Vec3,
    pub look_at: Vec3,
    /// Extra downward pitch of the head, in radians.
    pub nod: f32,
    pub applause: f32,
    pub dance: f32,
    pub alarm: bool,
    pub swing: f32,
    /// Open one free hand to ask the player to keep their distance.
    pub warning: f32,
    /// Gather the other hand and drive both palms forward.
    pub shove: f32,
    /// Strike with the right arm instead of the usual left.
    pub offhand: bool,
    pub gesture: Gesture,
    pub hem_since: Option<f32>,
    pub(crate) train: Option<satin::Train>,
    /// How far someone has settled where they stand, with nothing to do.
    pub(crate) ease: f32,
    /// Shared laughter intensity in [0, 1] (lifts shoulders, tilts head, opens smile).
    pub laugh: f32,
    /// What the face shows, eased by the game.
    pub face: face::Face,
    /// World target on a nearby partner's mid-back, signed arm (-1 right, +1 left), and blend.
    pub partner_back: Vec3,
    pub partner_side: i8,
    pub partner_blend: f32,
    /// Whether this guest is currently carrying the waiter's champagne tray.
    pub tray: bool,
    /// Whether the right hand holds up an umbrella.
    pub umbrella: bool,
    pub collapse: f32,
    pub(crate) strike: Option<Strike>,
    pub burn_for: f32,
    pub(crate) reaction: Option<crate::reaction::Reaction>,
    pub stasis: Option<Stasis>,
    /// Running time lost to completed pauses. Independent of show and event clocks.
    pub paused_for: f32,
}
impl Motion {
    pub fn burning(&self) -> bool {
        self.burn_for > 0.
    }
    /// Resume the local pose and reaction clocks at the instant captured.
    /// Both an ordinary thaw and a fall out of stasis need the same offset.
    pub(crate) fn release_clock(&mut self, now: f32) -> Option<Stasis> {
        let snapshot = self.stasis.take()?;
        if let Some(t) = &mut self.hem_since {
            *t = now - (snapshot.time - *t).max(0.);
        }
        self.paused_for += (now - snapshot.time).max(0.);
        // An unperceived report cannot trigger a new gasp on release.
        if self.reaction.is_some_and(|r| r.start > snapshot.time) {
            self.reaction = None;
        } else if let Some(r) = &mut self.reaction {
            r.thaw(snapshot.time, now);
        }
        Some(snapshot)
    }
    pub fn clock(&self, now: f32) -> f32 {
        (self.stasis.map_or(now, |s| s.time) - self.paused_for).max(0.)
    }
    pub fn frozen(&self) -> bool {
        self.stasis.is_some()
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    pub clock: f32,
    pub camera_down: f32,
    pub beat: f32,
    pub center: Vec2,
    pub yaw: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Bouquet,
    Camera,
    Flute,
    Key,
    Recorder,
    Print,
    Tickets,
    Tray,
}
pub struct Pose {
    pub chest: Mat4,
    pub bones: [Mat4; PALETTE],
    pub palms: [Vec3; 2],
    /// A shared IK target takes up any remaining inertial drift.
    contact: f32,
    pub held: Option<(Held, Mat4)>,
}
impl Pose {
    /// Apply the uniform instance transform only after solving all joints.
    pub(crate) fn place_instance(&mut self, id: usize, m: &Motion, floor: f32) {
        let size = stance::size(id, m.collapse);
        if size == 1. {
            return;
        }
        let feet = xz(m.pos, floor);
        let own = Mat4::from_scale_rotation_translation(
            Vec3::splat(size),
            Quat::IDENTITY,
            feet * (1. - size),
        );
        self.bones.iter_mut().for_each(|b| *b = own * *b);
        self.palms = self.palms.map(|p| own.transform_point3(p));
        self.chest = own * self.chest;
        if let Some((kind, frame)) = &mut self.held {
            if *kind == Held::Tray {
                frame.w_axis = own * frame.w_axis;
            } else {
                *frame = own * *frame;
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Grasp {
    Carry(Held, f32),
    Clasp,
    /// A flat contact. The normal points at the partner in world space.
    Joined {
        finger: Vec3,
        thumb: Vec3,
        pole: Vec3,
        normal: Vec3,
    },
    Keys(f32),
    /// An empty hand, by the way its fingers and thumb point.
    Rest {
        finger: Vec3,
        thumb: Vec3,
        pole: Vec3,
        bend: f32,
    },
}
struct Rig<'a> {
    rest: &'a [Vec3],
    parents: &'a [i32],
    local: [Quat; BONES],
    offset: [Vec3; BONES],
    world: [Mat4; BONES],
    base: Mat4,
}

fn carries_flute(id: usize) -> bool {
    id >= 8 && matches!(id % 8, 3 | 5 | 6)
}

pub(crate) fn seat_carries_flute(id: usize, m: &Motion) -> bool {
    seat::carries_flute(id, m)
}

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[cfg(test)]
pub(crate) fn bend_for_test(a: f32, b: f32, delta: Vec3, pole: Vec3) -> (Vec3, Vec3) {
    Rig::bend(a, b, delta, pole)
}

pub(crate) fn hand_frame(finger: Vec3, thumb: Vec3) -> Mat3 {
    let z = finger.try_normalize().unwrap_or(Vec3::Z);
    let x = thumb.cross(z).try_normalize().unwrap_or_else(|| {
        let up = if z.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        up.cross(z).normalize()
    });
    Mat3::from_cols(x, z.cross(x), z)
}

impl Rig<'_> {
    fn forward(&mut self, start: usize, end: usize) {
        for i in start..end {
            let parent = self.parents[i];
            let (frame, rest) = if parent < 0 {
                (self.base, Vec3::ZERO)
            } else {
                (self.world[parent as usize], self.rest[parent as usize])
            };
            self.world[i] = frame
                * Mat4::from_rotation_translation(
                    self.local[i],
                    self.rest[i] - rest + self.offset[i],
                );
        }
    }
    fn arm(
        &mut self,
        side: usize,
        target: Option<Vec3>,
        prop: Option<Grasp>,
        dance: f32,
        beat: f32,
    ) {
        let sign = side as f32 * 2. - 1.;
        let upper = [16, 6][side];
        let wrist = upper + 2;
        let palm = (self.rest[wrist + 1] - self.rest[wrist]) * 0.73;
        let end = self.rest[wrist] - self.rest[wrist - 1] + palm;
        if let Some(world) = target {
            self.raise_shoulder(upper, world);
        }
        let parent = self.world[upper - 1];
        let axis = palm.cross(vec3(-sign, 0., 0.)).normalize();
        let mut flex = if target.is_some() { 0.64 } else { 0.24 };
        let mut hinge = axis;
        if let Some(world) = target {
            let delta = parent.inverse().transform_point3(world)
                - (self.rest[upper] - self.rest[upper - 1]);
            let pole = match prop {
                Some(Grasp::Keys(_)) => vec3(sign * 0.22, -1., -0.55),
                Some(Grasp::Rest { pole, .. } | Grasp::Joined { pole, .. }) => pole,
                // Tuck the elbows under a camera. Reaching the face from
                // below needs a different elbow plane to carrying luggage.
                Some(Grasp::Carry(Held::Camera, _)) => {
                    let lift = ((delta.y + 0.20) / 0.32).clamp(0., 1.);
                    vec3(sign * 0.68, -1., -0.38).lerp(vec3(sign * 0.23, -1., 0.68), lift)
                }
                Some(Grasp::Carry(Held::Flute, _)) => vec3(sign * 0.32, -1., -0.18),
                _ => vec3(sign * 0.72, -1., -0.35),
            };
            if let Some(kind) = prop {
                // A hand around a glass is upright even when the elbow is
                // tilted. Aim a frame built from the metacarpal and thumb,
                // then solve to the wrist instead of the middle fingertip.
                let bind = hand_frame(palm, self.rest[wrist + 4] - self.rest[wrist]);
                let (facing, bend) = match kind {
                    Grasp::Joined { finger, thumb, .. } => (hand_frame(finger, thumb), -0.57),
                    Grasp::Clasp => (
                        hand_frame(
                            vec3(sign * 0.84, -0.052, 0.53),
                            vec3(-sign * 0.21, 0.62, 1.),
                        ),
                        0.81,
                    ),
                    Grasp::Keys(touch) => (
                        hand_frame(vec3(-sign * 0.19, -0.064, 1.), vec3(-sign, 0., 0.)),
                        0.26 + touch * 0.118,
                    ),
                    Grasp::Rest {
                        finger,
                        thumb,
                        bend,
                        ..
                    } => (hand_frame(finger, thumb), bend),
                    Grasp::Carry(kind, tilt) => {
                        let (inward, pitch, bend) = match kind {
                            Held::Bouquet => (0.61, 0., 0.72),
                            Held::Flute => (0.34, 0.35, 1.02),
                            Held::Camera => (0.31, 0.58, 0.72),
                            _ => (0.88, 0.14, 0.53),
                        };
                        let grasp = hand_frame(vec3(-sign * inward, pitch, 1.), Vec3::Y);
                        (Mat3::from_rotation_x(tilt) * grasp, bend)
                    }
                };
                let world_hand = Quat::from_mat3(&(facing * bind.transpose()));
                let hand =
                    Quat::from_mat4(&parent).inverse() * Quat::from_mat4(&self.base) * world_hand;
                let pressure = if let Grasp::Joined { normal, .. } = kind {
                    Some(Quat::from_mat4(&parent).inverse() * normal)
                } else {
                    None
                };
                self.aim_hand(upper, delta, pole, hand, pressure);
                hinge = -sign * bind.y_axis;
                flex = bend;
                if pressure.is_some() {
                    // Abduct the thumb to lie along the contact plane.
                    self.local[wrist + 4] = Quat::from_axis_angle(bind.z_axis, -sign * 0.61);
                    self.local[wrist + 5] = Quat::from_axis_angle(hinge, -0.24);
                    self.local[wrist + 6] = Quat::IDENTITY;
                } else {
                    // Oppose the thumb against the first two curled fingers.
                    self.local[wrist + 4] = Quat::from_axis_angle(hinge, -0.14);
                    self.local[wrist + 5] = Quat::from_axis_angle(hinge, 0.32);
                    self.local[wrist + 6] = Quat::from_axis_angle(hinge, 0.28);
                }
            } else {
                self.chain(upper, end, delta, pole);
                self.local[wrist] = Quat::IDENTITY;
            }
        } else if dance > 0.02 {
            let wave = (beat + sign).sin();
            let reach = vec3(
                sign * (0.08 + dance * 0.16 * (1. + wave)),
                -0.50 + dance * 0.19,
                0.14 + dance * 0.09,
            );
            self.chain(upper, end, reach, vec3(sign * 0.7, -1., -0.35));
            self.local[wrist] = Quat::IDENTITY;
        }
        for j in 1..=3 {
            self.local[wrist + j] =
                Quat::from_axis_angle(hinge, flex * if j == 3 { 0.66 } else { 1. });
        }
        self.forward(upper, wrist + 7);
    }
}

// Blend the woven runner's height over a short stride at its edge. A
// duet's shared hand goals and the two sets of feet use the same datum.
pub(crate) fn footing(p: Vec2) -> f32 {
    let edge = (2.375 - p.x.abs()).min(8.5 - (p.y - 0.5).abs());
    0.016 * (0.5 + edge / 0.34).clamp(0., 1.)
}

impl Wardrobe {
    pub fn load(dir: &Path) -> Result<Self> {
        let index: Index = read_json(dir.join("index.json"))?;
        let mut clips: Vec<Vec<Clip>> = read_json(dir.join("movement.json"))?;
        let poses: Vec<Vec4> = bytemuck::pod_collect_to_vec(&fs::read(dir.join("movement.bin"))?);
        ensure!(
            index.version == 1
                && index.actors.len() >= 16
                && index.names.len() == BONES
                && index.parents.len() == BONES
                && index.actors.iter().all(|a| a.joints.len() == BONES),
            "unsupported wardrobe"
        );
        ensure!(
            index.parents[0] == -1
                && index
                    .parents
                    .iter()
                    .enumerate()
                    .skip(1)
                    .all(|(i, &p)| p >= 0 && (p as usize) < i)
        );
        for (i, name) in [
            (6, "upperarm_l"),
            (8, "hand_l"),
            (16, "upperarm_r"),
            (18, "hand_r"),
            (26, "head"),
            (27, "thigh_l"),
            (30, "thigh_r"),
            (33, "lid_out"),
            (38, "jaw"),
        ] {
            ensure!(index.names[i] == name, "incompatible joint layout");
        }
        ensure!(clips.len() == 2);
        for bank in &clips {
            ensure!(
                bank.iter()
                    .map(|c| c.name.as_str())
                    .eq(["Idle", "Walk", "Talk", "Laugh", "Clap"])
            );
            for clip in bank {
                ensure!(
                    clip.frames >= 2
                        && clip.bones == clips[0][0].bones
                        && clip.offset + clip.frames * (clip.bones.len() + 1) <= poses.len()
                );
            }
        }
        let mut values = vec![];
        for clip in clips.iter_mut().flatten() {
            clip.refine(&poses, &mut values);
        }
        let channels = clips[0][0]
            .bones
            .iter()
            .map(|b| {
                index
                    .names
                    .iter()
                    .position(|s| s == b)
                    .context("unknown joint")
            })
            .collect::<Result<_>>()?;
        let eyes = index
            .actors
            .iter()
            .map(|a| a.eyes(dir))
            .collect::<Result<_>>()?;
        Ok(Self {
            index,
            clips,
            values,
            channels,
            eyes,
        })
    }
    pub fn actors(&self) -> &[Actor] {
        &self.index.actors[..16]
    }
    pub(crate) fn eyes(&self, id: usize) -> [Vec3; 2] {
        self.eyes[model_id(id)]
    }
    pub fn sample(&self, id: usize, m: &Motion, time: f32, show: Performance) -> Pose {
        self.sample_at(id, m, time, show, footing(m.pos).max(m.floor), self.eyes(id))
    }
    /// Metres that guest `id` covers in one turn of the walk clip.
    pub(crate) fn stride(&self, id: usize) -> f32 {
        let made_for = if id.is_multiple_of(2) { 1.70 } else { 1.83 };
        self.clips[id % 2][1].travel * self.actors()[model_id(id)].height / made_for
    }
    pub(crate) fn sample_at(
        &self,
        id: usize,
        m: &Motion,
        time: f32,
        show: Performance,
        support: f32,
        eyes: [Vec3; 2],
    ) -> Pose {
        use Gesture::*;
        // Reconstruct the interrupted performance while its joints still carry weight.
        // A guest held in stasis keeps their captured world and show clocks.
        let impact = m.strike.filter(Strike::active);
        let released;
        let (m, time, show) = if let Some(s) = impact.filter(|s| !s.recovering) {
            released = s.release(*m);
            (&released, s.time, s.show)
        } else if let Some(s) = m.stasis {
            (m, s.time, s.show)
        } else {
            (m, time, show)
        };
        // Timestamps for reactions are in room time. The pose cycle, idle
        // breathing, blinking and burning resume at the held phase.
        let event_time = time;
        let time = m.clock(time);
        let actor = &self.actors()[model_id(id)];
        let clips = &self.clips[id % 2];
        let phase = id as f32 * 0.618034;
        let stride = self.stride(id);
        let timed = |i: usize| clips[i].frame(&self.values, time / clips[i].seconds + phase);
        let idle = timed(0);
        let cycle = m.travel / stride + phase;
        let walk = clips[1].frame(&self.values, cycle);
        let talk = timed(if id > 7 && id % 5 == 1 { 3 } else { 2 });
        let clap = timed(4);
        let pair = m.gesture == Duet;
        let first = id == 0;
        let beat = if pair {
            show.beat
        } else {
            time * 5.35 + id as f32 * 2.39
        };
        let step = beat * 0.5 + if first { 0. } else { std::f32::consts::PI };
        let mut root = idle.root().lerp(walk.root(), m.gait);
        root.y += 0.009 * m.dance * (1. + (beat * 2.).sin());
        let sit = seat::sit_weight(m);
        if sit > 0. {
            root = seat::seat_root(id, m, actor, time, step, sit, root);
        }
        let stand =
            Mat4::from_rotation_translation(Quat::from_rotation_y(m.yaw), xz(m.pos, support));
        let mut body = stand
            * Mat4::from_rotation_translation(
                Quat::from_rotation_y(0.18 * m.dance * beat.cos()),
                root,
            );
        let ph = id as f32 * 2.39;
        let breath = if pair {
            waltz::breath(&show, first)
        } else {
            (time * 1.8 + ph).sin()
        };
        let mut rig = Rig {
            rest: &actor.joints,
            parents: &self.index.parents,
            local: [Quat::IDENTITY; BONES],
            offset: [Vec3::ZERO; BONES],
            world: [Mat4::IDENTITY; BONES],
            base: body,
        };
        for (j, &channel) in self.channels.iter().enumerate() {
            let mut q = idle.q(j);
            if m.social > 0.003 {
                q = q.slerp(talk.q(j), smooth(0., 1., m.social));
            }
            if m.applause > 0.003 {
                q = q.slerp(clap.q(j), m.applause);
            }
            if m.gait > 0.002 {
                q = q.slerp(walk.q(j), m.gait);
            }
            rig.local[channel] = q;
        }
        rig.run(id, m, cycle, stride * run::stretch(id, m.speed), root.y);
        rig.breathe(breath);
        let burning = m.stasis.map_or(m.burning(), |s| s.burning);
        let ease = if m.collapse == 0. && !burning {
            smooth(0., 1., m.ease)
        } else {
            0.
        };
        let gown = actor
            .parts
            .iter()
            .any(|p| matches!(p.kind.as_str(), "dress" | "bridal"));
        let upright = m.collapse == 0. || impact.is_some_and(|s| !s.recovering);
        if upright && !pair && sit == 0. && m.seated == 0. && m.dance < 0.05 && !burning {
            // A full tray does not sway.
            let calm = if m.tray { 0.4 } else { 1. } * ease;
            rig.settle(id, time, stand, calm, m.gait, gown);
        }
        let arms = pair.then(|| {
            let (hold, arms) = self.waltz(first, &show, stand);
            for (q, to) in rig.local.iter_mut().zip(hold.local) {
                *q = q.slerp(to, arms.close);
            }
            rig.base = Mat4::from_rotation_translation(
                Quat::from_mat4(&rig.base).slerp(Quat::from_mat4(&hold.base), arms.close),
                rig.base
                    .w_axis
                    .truncate()
                    .lerp(hold.base.w_axis.truncate(), arms.close),
            );
            arms
        });
        body = rig.base;
        if sit > 0. {
            rig.apply_seat(id, m, time, beat, sit, root);
        }
        let lean = if m.gesture == Pose { m.lean } else { 0. };
        if lean.abs() > 0.001 {
            // Keep the feet on their marks. Incline the spine a little further
            // with each joint and turn both shoulders toward the other sitter.
            for joint in &mut rig.local[2..=4] {
                *joint *=
                    Quat::from_rotation_z(-0.058 * lean) * Quat::from_rotation_y(0.069 * lean);
            }
            rig.local[25] *= Quat::from_rotation_z(-0.037 * lean);
        }
        let sway = 0.008 * breath;
        let weight = 0.48 * (time * 0.89 + ph).sin() + 0.52 * (time * 0.476 + ph).sin();
        let sip = if m.collapse == 0. && !burning && m.strike.is_none() {
            seat::sip_amount(id, m, time, sit)
        } else {
            0.
        };
        let (sip_pitch, _) = seat::seated_head_nudge(m, sip, sit);
        let (nod, turn) = match m.gesture {
            Duet => (0.024 * breath, 0.),
            Camera => (0.42 * show.camera_down, 0.04 * weight),
            Pose => (0.018 * breath, 0.058 * weight),
            Key | Print | Recorder | Tickets => (0.33 + 0.045 * breath, 0.),
            Toast => (0., 0.44 * (show.clock * 0.93).sin()),
            _ => (
                0.024 * breath
                    + 0.045 * m.dance * beat.sin()
                    + stance::nod(id, time) * (ease + sit * 0.85).min(1.) * m.attention * (1. - m.social)
                    + sip_pitch,
                0.14 * weight * (1. - m.gait),
            ),
        };
        rig.local[26] *= Quat::from_rotation_y(turn)
            * Quat::from_rotation_x(nod)
            * Quat::from_rotation_z(0.021 * weight);
        rig.apply_laugh(id, m, time);
        let near = arms.as_ref().map_or(0., |a| a.near);
        let blink = (time + ph * 1.72 + 1.05) % (3.7 + 0.92 * (ph * 7.3).sin());
        let temper = stance::temper(id, time);
        let calm = m.face.calm();
        let rest_lid = 0.045 + (0.010 + temper.lid + 0.015 * weight) * calm + m.face.lid();
        let lid = if m.gesture == Pose || m.alarm {
            rest_lid
        } else {
            rest_lid + (1. - rest_lid) * (1. - (blink - 0.102).abs() / 0.101).max(0.).powf(1.16)
        };
        let lid = (lid + 0.18 * m.laugh).min(0.85);
        let lid = lid + (0.97 - lid).max(0.) * smooth(0.35, 0.9, near);
        let resting = temper.smile + 0.09 * breath;
        let smile = (resting + (1. - resting) * m.face.joy) * calm;
        let laugh_jaw = m.laugh * (0.62 + 0.35 * ((time + ph) * 16.5).sin().abs());
        let vowel = (stance::syllable(time + ph)
            * if m.gesture == Toast { 1. } else { m.social })
        .max(laugh_jaw);
        rig.offset[33] = vec3(0., -0.0186, 0.0075) * lid;
        rig.offset[34] = vec3(0., -0.0186, -0.0075) * lid;
        rig.offset[35].y = temper.brow * calm + 0.0017 * vowel + 0.001 * smile;
        rig.show_face(m, smile, vowel);
        if !pair && m.dance > 0.05 {
            for (j, upper) in [30, 27].into_iter().enumerate() {
                let s = j as f32 * 2. - 1.;
                let rest = rig.rest[upper + 2] - rig.rest[upper];
                let lift = 0.032 * (s * step.cos()).max(0.).powi(2);
                let shift = 0.056 * step.sin() * (0.4 + 0.6 * s * step.cos());
                let delta = vec3(
                    s * 0.018 + shift,
                    rest.y + lift - root.y,
                    rest.z + s * 0.074 * beat.sin(),
                );
                let lower = rig.chain(
                    upper,
                    rig.rest[upper + 2] - rig.rest[upper + 1],
                    delta,
                    vec3(s * 0.17, 0., 1.),
                );
                rig.local[upper + 2] = lower.inverse() * Quat::from_rotation_y(-s * 0.04);
            }
        }
        if m.collapse == 0. {
            rig.local[26] *= Quat::from_rotation_x(m.nod);
        }
        rig.balance(m);
        if m.attention > 0.002 {
            // The captured conversational clip glances away. Correct it in
            // head space, preserving the torso, any tilt, and a natural range.
            let local =
                rig.world[26].inverse().transform_point3(m.look_at) - vec3(0., 0.038, 0.087);
            let yaw = local.x.atan2(local.z).clamp(-0.71, 0.71);
            let pitch = (-local.y).atan2(local.x.hypot(local.z)).clamp(-0.49, 0.46);
            // Cheek to cheek, nobody looks.
            let contact = m.attention * (0.93 + 0.04 * (time * 2. + ph).sin()) * (1. - near);
            rig.local[26] *= Quat::from_rotation_y((yaw + 0.012 * breath) * contact)
                * Quat::from_rotation_x((pitch + 0.02 * weight) * contact);
            // Face controls parent to the head. Legs are unchanged.
            rig.forward(26, BONES);
        }
        if near > 0. {
            // Each looks over the other's right shoulder and leans in to it.
            let (pitch, yaw, roll) = if first {
                (-0.02, 0.36, 0.17)
            } else {
                (0.22, 0.30, 0.12)
            };
            rig.local[25] *= Quat::from_rotation_x(0.4 * pitch * near);
            rig.local[26] *= Quat::from_rotation_z(roll * near)
                * Quat::from_rotation_y(yaw * near)
                * Quat::from_rotation_x(0.6 * pitch * near);
            rig.forward(25, BONES);
        }
        let responsive = !burning
            && (m.collapse == 0. || impact.is_some_and(|s| !s.recovering))
            && matches!(
                m.gesture,
                Idle | Watch | Applause | Toast | Cheers | Piano | Sit
            );
        let reaction = m
            .reaction
            .filter(|r| responsive && (r.look > 0. || sit > 0.))
            .or_else(|| (responsive && m.swing != 0.).then(|| flinch::fight(m.swing)));
        let grief = flinch::Grief::sample(reaction, event_time, sit);
        let reflex = reaction.map(|r| rig.flinch(id, m, r, grief, event_time));
        rig.kneel(grief, !first);
        let mut targets = [None, None];
        let mut held = None;
        let mut grip = |item: Held, q: Vec3, offsets: [Option<Vec3>; 2], tilt: f32| {
            held = Some((
                item,
                body * Mat4::from_rotation_translation(Quat::from_rotation_x(tilt), q),
            ));
            targets = offsets.map(|o| o.map(|v| body.transform_point3(q + v)));
        };
        // The near side of the rim meets the lower lip.
        let mouth = rig.world[26].transform_point3(vec3(0.004, -0.030, 0.108));
        let flute_base = seat::flute_rest(id, m, stand, body, sway, sit);
        let (flute, flute_grip, tilt) = seat::flute_sip_pose(mouth, flute_base, body, sip);
        match m.gesture {
            Duet => targets = arms.as_ref().unwrap().targets,
            Cheers | Toast => {
                let delay = if m.gesture == Toast {
                    0.
                } else {
                    0.95 + (id % 7) as f32 * 0.19
                };
                let t = (show.clock - delay) % 9.6;
                let h = (t * 1.7).min((4.9 - t) * 1.1).clamp(0., 1.);
                let q = vec3(0.208 + h * 0.074, 1.17 + sway + h * 0.34, 0.284 + h * 0.132);
                grip(
                    Held::Flute,
                    q,
                    [
                        (m.gesture == Toast)
                            .then(|| vec3(-0.24 + 0.08 * weight, 1.031 + sway, 0.244) - q),
                        Some(flute_grip),
                    ],
                    0.,
                );
            }
            Camera => {
                let h = (show.clock * 1.6).clamp(0., 1.) * (1. - show.camera_down);
                // The viewfinder sits 38 mm above centre and 35 mm
                // behind the lens plate. Track the eye as Ada breathes.
                let eye = rig.world[26].transform_point3(vec3(-0.03, 0.04, 0.104));
                let raise = body.inverse().transform_point3(eye) - vec3(-0.03, 0.038, -0.04);
                grip(
                    Held::Camera,
                    vec3(-0.018, 1.16, 0.237).lerp(raise, h * h * (3. - 2. * h)),
                    [
                        Some(vec3(-0.083, 0.002, 0.006)),
                        Some(vec3(0.052, -0.052, 0.045)),
                    ],
                    0.,
                );
            }
            Tickets | Key | Print | Recorder => {
                let kind = match m.gesture {
                    Key => Held::Key,
                    Recorder => Held::Recorder,
                    Print => Held::Print,
                    _ => Held::Tickets,
                };
                grip(
                    kind,
                    vec3(0.052, 1.209 + sway, 0.325 + 0.023 * weight),
                    [
                        Some(vec3(-0.079, -0.015, sway)),
                        Some(vec3(if kind == Held::Key { 0.025 } else { 0.056 }, 0., 0.)),
                    ],
                    -0.36,
                );
            }
            Applause => {}
            _ if id == 0 => {
                let carry = vec3(-lean * 0.154, 1.049 + sway - lean.abs() * 0.046, 0.292)
                    + reaction.map_or(Vec3::ZERO, |r| {
                        vec3(-0.14, -0.058, 0.018) * r.cover + vec3(-0.078, -0.145, 0.) * r.recoil
                    });
                let stem = Quat::from_rotation_x(grief.tilt);
                let right = stem * vec3(-0.045, -0.047, -0.003);
                grip(
                    Held::Bouquet,
                    grief.bouquet(&rig, carry, right),
                    [Some(right), Some(stem * vec3(0.045, 0.041, 0.))],
                    grief.tilt,
                );
            }
            _ if id == 2 => grip(
                Held::Camera,
                vec3(
                    -0.044 - lean * 0.104,
                    1.094 + sway - lean.abs() * 0.134,
                    0.237,
                ),
                [
                    Some(vec3(-0.092, -0.009, 0.002)),
                    Some(vec3(0.092, 0.005, -0.004)),
                ],
                0.43,
            ),
            _ if seat::carries_flute(id, m)
                && !m.alarm
                && m.collapse == 0.
                && m.strike.is_none()
                && m.gait < 0.05
                && m.dance < 0.01
                && m.gesture != Pose =>
            {
                grip(Held::Flute, flute, [None, Some(flute_grip)], tilt)
            }
            _ => {}
        }
        let prop = held.map(|(item, _)| item);
        let boundary =
            if responsive && !reaction.is_some_and(|r| r.partner || r.witnessed || r.loud) {
                palms::Boundary::sample(m, prop)
            } else {
                None
            };
        if let Some(b) = boundary {
            rig.brace_for_push(b, m);
        }
        let clip = rig.local;
        let chair_seated = sit > 0. && m.gesture == Sit;
        let piano_seated = sit > 0. && m.gesture != Sit;
        let waiter_tray = m.tray && !m.alarm && !burning && m.collapse == 0. && sit == 0. && held.is_none();
        let rising = ((reaction.is_some() || boundary.is_some()) && piano_seated && m.gesture != Piano)
            .then_some(clip);
        for (s, target) in targets.iter_mut().enumerate() {
            let mut grasp = held.map(|v| match v.0 {
                Held::Bouquet => Grasp::Carry(v.0, grief.tilt),
                Held::Flute if m.gesture != Toast => Grasp::Carry(v.0, tilt),
                _ => Grasp::Carry(v.0, 0.),
            });
            if lean.abs() > 0.001 && s == usize::from(lean > 0.) {
                let q = target.unwrap_or_else(|| {
                    body.transform_point3(vec3(lean.signum() * 0.19, 0.91, 0.13))
                });
                *target = Some(q.lerp(m.clasp, lean.abs()));
                if lean.abs() > 0.45 {
                    grasp = Some(Grasp::Clasp);
                }
            }
            if piano_seated {
                let sign = 2. * s as f32 - 1.;
                let touch = (beat * (1.64 + sign * 0.23) + sign).sin();
                let glide = (beat * 0.42 + sign * 1.46).sin();
                let drift = (beat * 0.22 + sign).cos();
                // Wrist arc and vertical travel are independent per hand.
                let keys = vec3(
                    sign * 0.163 + 0.08 * glide + 0.044 * drift,
                    KEY_Y + 0.064 - 0.01 * touch,
                    STAND_Z - KEY_Z - 0.092 + 0.016 * drift,
                );
                let relaxed = vec3(sign * 0.32, 0.95, 0.14);
                *target = Some(body.transform_point3(relaxed.lerp(keys - root, sit)));
                grasp = Some(Grasp::Keys(0.5 + 0.5 * touch));
            }
            if let Some(a) = &arms {
                grasp = a.grasps[s];
            }
            if m.umbrella && s == 0 {
                // The shaft leans on the shoulder a little.
                let sway = 0.008 * (std::f32::consts::TAU * cycle * 2.).sin() * m.gait;
                let grip = vec3(-0.155, 0.69 * actor.height + sway, 0.235) - root;
                *target = Some(body.transform_point3(grip));
                grasp = Some(Grasp::Rest {
                    finger: vec3(0.45, 0.16, 1.),
                    thumb: vec3(0.02, 1., -0.10),
                    pole: vec3(-0.55, -1., -0.25),
                    bend: 1.16,
                });
            }
            rig.arm(s, *target, grasp, m.dance, beat);
        }
        if let Some(a) = arms.as_ref().filter(|a| a.close < 1.) {
            for j in (6..15).chain(16..25) {
                rig.local[j] = clip[j].slerp(rig.local[j], a.close);
            }
            rig.forward(6, 25);
        }
        let busy = if waiter_tray {
            let (item, mat, palm) = rig.waiter_tray(m, stand, time);
            held = Some((item, mat));
            targets[1] = palm;
            [1., 1.]
        } else if chair_seated {
            rig.chair_hands(id, m, stand, time, sit, targets.map(|t| t.is_some()))
        } else {
            let partner_busy = rig.touch_partner_back(m, targets.map(|t| t.is_some()));
            let speak_free = [0, 1].map(|s| {
                if targets[s].is_none() && partner_busy[s] < 0.05 {
                    (1. - sip) * (1. - m.applause)
                } else {
                    0.
                }
            });
            let speak_busy = rig.speak_gestures(id, m, time, speak_free);
            let free = [0, 1].map(|s| {
                if targets[s].is_none() && partner_busy[s] < 0.05 && speak_busy[s] < 0.05 {
                    ease * (1. - m.social) * (1. - sip) * (1. - m.applause)
                } else {
                    0.
                }
            });
            let fidget_busy = rig.fidget(id, time, free);
            [0, 1].map(|s| partner_busy[s].max(speak_busy[s]).max(fidget_busy[s]))
        };
        // Release the keys progressively while rising. Otherwise the
        // reaching hand jumps to the idle clip on the last seated tick.
        if let Some(clip) = rising {
            for j in (6..15).chain(16..25) {
                rig.local[j] = clip[j].slerp(rig.local[j], smooth(0., 0.67, sit));
            }
            rig.forward(6, 25);
        }
        if let Some(b) = boundary {
            rig.palms_out(b, m);
        }
        if let Some(flinch) = reflex.filter(|_| m.gesture != Piano) {
            rig.cover_face(flinch, prop, grief, m);
            rig.point_out(flinch, prop, grief);
            if seat::carries_flute(id, m) && prop.is_none() && sit == 0. {
                rig.release_flute(
                    flinch,
                    m,
                    event_time,
                    body.transform_point3(flute + flute_grip),
                );
            }
        }
        let clenched = reaction
            .filter(|r| r.guard > 0. && r.cover > 0. && prop.is_none() && m.gesture != Piano)
            .map_or(0., |r| {
                r.guard * smooth(0., 0.86, r.cover) * (1. - smooth(0., 0.14, m.collapse))
            });
        let skirt = actor.parts.iter().any(|p| p.kind == "dress");
        if burning || m.collapse > 0. || impact.is_some() {
            held = None;
            if burning && m.collapse < fall::RELEASE {
                rig.panic(time, ph, m.collapse);
            }
            if let Some(s) = impact {
                rig.recoil(m, support, &s, first || skirt);
            } else if m.collapse > 0. {
                rig.collapse(m, support, model_id(id), skirt);
            }
            rig.forward(0, BONES);
        }
        // An empty hand hangs half closed.
        let slack = |s: usize| match (&arms, targets[s]) {
            (Some(a), _) => a.curl[s],
            (None, Some(_)) => 0.,
            (None, None) => {
                let open = boundary.map_or(0., |b| b.stop).max(reaction.map_or(0., |r| r.cover));
                0.34 * (1. - open) * (1. - 0.7 * busy[s])
            }
        };
        rig.close_fingers([0, 1].map(|s| clenched.max(slack(s))));
        rig.constrain();
        // Track after the entire body has reacted. The upper lid follows a
        // glance on an open eye, without undoing a squint or a closed lid.
        let skull = rig.world[26] * Mat4::from_translation(-actor.joints[26]);
        let look = gaze::sample(&skull, &eyes, m, time, ph);
        for (joint, sign) in [(33, 1.), (34, -1.)] {
            let shut = (-rig.offset[joint].y / 0.0186).clamp(0., 1.);
            let follow = (0.60 * look[0].y * (1. - shut)).max(-lid.min(shut) * (1. - shut));
            rig.offset[joint] += vec3(0., -0.0186, sign * 0.0075) * follow;
        }
        rig.local[35] = Quat::from_rotation_z(temper.slant * (1. - m.collapse).max(0.));
        rig.forward(33, 36);
        let palms = [0, 1].map(|side| {
            let wrist = [18, 8][side];
            let hand = rig.world[wrist];
            let pressure = match arms.as_ref().and_then(|a| a.grasps[side]) {
                Some(Grasp::Joined { normal, .. }) => {
                    Some(Quat::from_mat4(&hand).inverse() * normal)
                }
                _ => None,
            };
            hand.transform_point3(rig.palm(wrist, pressure))
        });
        let mut bones = [Mat4::IDENTITY; PALETTE];
        for (i, bone) in bones[..BONES].iter_mut().enumerate() {
            *bone = rig.world[i] * Mat4::from_translation(-actor.joints[i]);
        }
        rig.forearms(&mut bones);
        let [left, right] = gaze::pose(bones[26], &eyes, look);
        bones[EYES] = left;
        bones[EYES + 1] = right;
        if first {
            let feet = [bones[29], bones[32]];
            bones[BONES] = if m.collapse > 0. {
                rig.drape(m, support, feet)
            } else if let Some(train) = m.train.filter(|_| reaction.is_some()) {
                let knees = [28, 31].map(|k| rig.world[k].w_axis.truncate());
                train.drape(rig.base, support, feet, knees, m)
            } else {
                let hem = satin::hem(rig.base, support, feet);
                arms.as_ref().map_or(hem, |a| {
                    let beside = satin::yielding(rig.base, support, feet, a.shins);
                    hem * (1. - a.close) + beside * a.close
                })
            };
        } else if skirt {
            bones[BONES] = if sit > 0.01 && m.collapse <= 0.13 {
                rig.seated_skirt(m, bones[1], sit)
            } else {
                rig.skirt(m, bones[1])
            };
        }
        let chest = rig.world[3];
        self::Pose {
            chest,
            bones,
            palms,
            contact: if burning || impact.is_some() || m.collapse > 0. {
                0.
            } else {
                arms.as_ref().map_or(0., |a| a.close)
            },
            held,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_viewfinder_follows_the_face_and_both_elbows_stay_down() {
        let cast = Wardrobe::load(&crate::data::Resources::locate().unwrap().wardrobe).unwrap();
        let motion = Motion {
            pos: Vec2::new(1.5, 3.),
            yaw: -0.35,
            gesture: Gesture::Camera,
            ..Default::default()
        };
        let a = &cast.actors()[2];
        for step in 0..300 {
            let t = step as f32 / 60.;
            let pose = cast.sample(
                2,
                &motion,
                t,
                Performance {
                    clock: t,
                    ..Default::default()
                },
            );
            let optic = pose.held.unwrap().1;
            let at = |i: usize| pose.bones[i].transform_point3(a.joints[i]);
            for (side, elbow) in [17, 7].into_iter().enumerate() {
                assert!(
                    at(elbow).y < at(elbow - 1).y + 0.005,
                    "Elbow above shoulder at {step}"
                );
                let contact = optic.inverse().transform_point3(pose.palms[side]);
                assert!(contact.length() < 0.1, "Lost grip at {step}: {contact:?}");
            }
            if t >= 0.63 {
                let eye = pose.bones[26].transform_point3(a.joints[26] + vec3(-0.03, 0.04, 0.104));
                let finder = optic.transform_point3(vec3(-0.03, 0.038, -0.035));
                assert!(eye.distance(finder) < 0.006, "Viewfinder slipped at {step}");
            }
        }
    }
    #[test]
    fn all_meshes_move_and_duet_holds() {
        let dir = crate::data::Resources::locate().unwrap().wardrobe;
        let cast = Wardrobe::load(&dir).unwrap();
        for (id, a) in cast.actors().iter().enumerate() {
            let (v, i) = a.mesh(&dir).unwrap();
            assert!(v.len() > 10000 && i.len() > 30000);
            let start = cast.sample(id, &Motion::default(), 0., Performance::default());
            let end = cast.sample(
                id,
                &Motion {
                    travel: 0.5,
                    gait: 1.,
                    ..Default::default()
                },
                1.,
                Performance::default(),
            );
            let diff = |k: usize| {
                (end.bones[k].transform_point3(a.joints[k])
                    - start.bones[k].transform_point3(a.joints[k]))
                .length()
            };
            assert!(diff(29).max(diff(32)) > 0.04);
        }
        let mut gap = 0.0_f32;
        for f in 0..1140 {
            let t = f as f32 / 30.;
            let angle = t * 0.63;
            let show = Performance {
                beat: t * 86. * std::f32::consts::PI / 30.,
                clock: t,
                camera_down: 0.,
                yaw: angle,
                center: Vec2::ZERO,
            };
            let pair = [0, 1].map(|i| {
                let (pos, yaw) = waltz::place(&show, i == 0);
                cast.sample(
                    i,
                    &Motion {
                        pos,
                        yaw,
                        gesture: Gesture::Duet,
                        ..Default::default()
                    },
                    t,
                    show,
                )
            });
            // Her right hand lies in his left. Palms touch, not cross.
            if (2.2..35.).contains(&t) {
                let palms = pair[0].palms[0].distance(pair[1].palms[1]);
                assert!((0.02..0.031).contains(&palms), "{palms} at {t}");
                gap = gap.max(palms);
            }
        }
        println!("Widest joined palms in the dance: {:.2} mm", gap * 1000.);
    }
}

#[cfg(test)]
mod palms_test;

#[cfg(test)]
mod anatomy_test;
