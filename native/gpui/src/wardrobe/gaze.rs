//! Eyes lead the head, make small quick jumps, then rest. Everything here is
//! a function of the wearer's own clock, so a guest in stasis holds a look.
use super::{Actor, EYES, Motion, smooth};
use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use std::path::Path;

/// Comfortable travel either side of straight ahead, in radians.
const REACH: Vec2 = vec2(0.36, 0.24);

impl Actor {
    pub(super) fn eye_elements(&self, elements: &[u16]) -> Vec<usize> {
        let mut first = 0;
        for p in &self.parts {
            if p.kind == "eye" {
                return elements[first..first + p.indices]
                    .iter()
                    .map(|&i| i as usize)
                    .collect();
            }
            first += p.indices;
        }
        vec![]
    }
    /// The meshes are open spherical caps, a little deeper than a hemisphere.
    pub(super) fn eyes(&self, dir: &Path) -> Result<[Vec3; 2]> {
        let (v, i) = self.mesh(dir)?;
        let used = self.eye_elements(&i);
        let center = |joint: usize| -> Result<Vec3> {
            let points = used.iter().map(|&i| &v[i]);
            let (lo, hi) = points
                .filter(|v| v.joints[0] as usize == joint)
                .map(|v| Vec3::from_array(v.pos))
                .fold(None, |b: Option<(Vec3, Vec3)>, p| {
                    Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
                })
                .with_context(|| format!("No eyes on {}", self.file))?;
            let mid = (lo + hi) * 0.5;
            Ok(vec3(mid.x, mid.y, hi.z - (hi.x - lo.x) * 0.5))
        };
        Ok([center(EYES)?, center(EYES + 1)?])
    }
}

fn hash(n: f32) -> f32 {
    ((n * 12.9898).sin() * 43758.547).rem_euclid(1.)
}

/// Where the eyes wander while nothing holds them: a fixation of one to
/// three seconds, then a jump that takes about a twentieth of a second.
fn wander(time: f32, seed: f32) -> Vec2 {
    let pace = 1.9 + 0.7 * hash(seed + 3.1);
    let beat = time / pace + hash(seed) * 7.;
    let at = |n: f32| {
        let n = n + seed * 17.;
        // Most glances come back near the middle.
        let far = hash(n + 0.37).powi(2);
        let side = hash(n + 0.71) * 2. - 1.;
        vec2(
            side.signum() * (0.04 + 0.23 * far),
            0.05 - 0.13 * hash(n + 0.53),
        )
    };
    let n = beat.floor();
    // Vary the instant within the beat so that no crowd looks up in unison.
    let start = 0.55 * hash(n + seed * 5.);
    let t = (beat.fract() - start) * pace / 0.052;
    at(n - 1.).lerp(at(n), smooth(0., 1., t))
}

/// Yaw to the wearer's left and downward pitch, relative to the head.
fn toward(head: &Mat4, eye: Vec3, target: Vec3) -> Vec2 {
    let d = head.inverse().transform_point3(target) - eye;
    vec2(d.x.atan2(d.z), (-d.y).atan2(d.x.hypot(d.z)))
}

/// Turns for the left and right eye once the neck has made its share.
pub(super) fn sample(head: &Mat4, eyes: &[Vec3; 2], m: &Motion, time: f32, seed: f32) -> [Vec2; 2] {
    let idle = wander(time, seed);
    let held = smooth(0.05, 0.6, m.attention);
    eyes.map(|eye| {
        let aim = toward(head, eye, m.look_at);
        // Give up on something behind them instead of straining at it.
        let hold = held * (1. - smooth(0.62, 1.25, aim.x.abs()));
        // A steady look still moves between the other person's features.
        idle.lerp(aim + idle * 0.13, hold).clamp(-REACH, REACH) * (1. - m.collapse)
    })
}

/// Skinning matrices for both eyes, given where the head ended up.
pub(super) fn pose(head: Mat4, eyes: &[Vec3; 2], turns: [Vec2; 2]) -> [Mat4; 2] {
    std::array::from_fn(|i| {
        let turn = Quat::from_rotation_y(turns[i].x) * Quat::from_rotation_x(turns[i].y);
        head * Mat4::from_rotation_translation(turn, eyes[i]) * Mat4::from_translation(-eyes[i])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wardrobe::{BONES, Performance, Stasis, Wardrobe};

    fn cast() -> Wardrobe {
        Wardrobe::load(&crate::data::Resources::locate().unwrap().wardrobe).unwrap()
    }
    /// Where an eye points in the world.
    fn axis(cast: &Wardrobe, id: usize, m: &Motion, t: f32, eye: usize) -> (Vec3, Vec3) {
        let pose = cast.sample(id, m, t, Performance::default());
        let bone = pose.bones[EYES + eye];
        (
            bone.transform_point3(cast.eyes[id][eye]),
            bone.transform_vector3(Vec3::Z).normalize(),
        )
    }

    #[test]
    fn every_eye_turns_about_its_own_centre() {
        let dir = crate::data::Resources::locate().unwrap().wardrobe;
        let cast = cast();
        for (a, eyes) in cast.actors().iter().zip(&cast.eyes) {
            let (v, i) = a.mesh(&dir).unwrap();
            let used = a.eye_elements(&i);
            assert!(!used.is_empty());
            for i in used {
                let joint = v[i].joints[0] as usize;
                assert!(joint == EYES || joint == EYES + 1, "{}", a.file);
                // A globe that slid as it turned would come out through a lid.
                let r = Vec3::from_array(v[i].pos).distance(eyes[joint - EYES]);
                assert!((0.0145..0.0180).contains(&r), "{}: {r}", a.file);
            }
            assert!(eyes[0].x > 0. && eyes[1].x < 0.);
        }
        assert_eq!(EYES, BONES + 1);
    }

    #[test]
    fn a_steady_look_meets_the_observer_from_either_side() {
        let cast = cast();
        for id in 0..8 {
            // Further round, a neck turned away by its idle clip runs out of
            // travel and the eyes stop at REACH instead of meeting the target.
            for x in [-0.5_f32, 0., 0.5] {
                let m = Motion {
                    attention: 1.,
                    look_at: vec3(x, 1.63, 1.6),
                    ..Default::default()
                };
                for step in 0..40 {
                    for eye in 0..2 {
                        let (from, dir) = axis(&cast, id, &m, step as f32 * 0.31, eye);
                        let off = dir.angle_between(m.look_at - from).to_degrees();
                        assert!(off < 4., "Guest {id} looks {off:.1} degrees away");
                    }
                }
            }
        }
    }

    #[test]
    fn idle_eyes_rest_and_jump_within_reach() {
        for id in 0..40 {
            let (mut still, mut jumps, mut last) = (0, 0, wander(0., id as f32 * 2.39));
            for tick in 1..1200 {
                let a = wander(tick as f32 / 60., id as f32 * 2.39);
                assert!(a.abs().cmple(REACH).all(), "{a:?}");
                let moved = a.distance(last);
                still += usize::from(moved < 1e-5);
                jumps += usize::from(moved > 0.02);
                last = a;
            }
            assert!(
                still > 1050 && jumps > 3,
                "Guest {id}: {still} still, {jumps} jumps"
            );
        }
    }

    #[test]
    fn stasis_holds_a_look_after_the_observer_leaves() {
        let cast = cast();
        let mut m = Motion {
            attention: 1.,
            look_at: vec3(0.4, 1.6, 1.5),
            ..Default::default()
        };
        m.stasis = Some(Stasis {
            time: 3.2,
            show: Performance::default(),
            burning: false,
        });
        let held = axis(&cast, 4, &m, 3.2, 0);
        for t in [3.3, 7., 41.] {
            assert_eq!(axis(&cast, 4, &m, t, 0), held);
        }
        m.stasis = None;
        assert!((0..60).any(|t| axis(&cast, 4, &m, 3.2 + t as f32 * 0.2, 0) != held));
    }
}
