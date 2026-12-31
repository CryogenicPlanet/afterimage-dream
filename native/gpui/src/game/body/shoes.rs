//! Where each shoe is. The foot under the weight stays where it landed while
//! the other swings through to the next step, on the clock that also drives
//! the knees, the sound of the step and the print it leaves.
use super::{DT, blend, right, turn};
use crate::data::{heading, xz};
use glam::{Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::PI;

/// The hips stand this far behind the eyes.
pub(super) const BACK: f32 = 0.15;
/// How far an ankle can be ahead of the hips as the heel lands, and behind
/// them before the toes leave the ground.
const AHEAD: f32 = 0.30;
const BEHIND: f32 = 0.44;
/// From the ankle to the ball of the foot.
pub(crate) const BALL: f32 = 0.13;

/// The ball of the foot, and how far the heel is raised from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shoe {
    pub at: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

impl Shoe {
    pub(super) fn mix(self, to: Self, t: f32) -> Self {
        Self {
            at: self.at.lerp(to.at, t),
            yaw: self.yaw + turn(self.yaw, to.yaw) * t,
            pitch: self.pitch + (to.pitch - self.pitch) * t,
        }
    }
}

/// One tick of the body over its feet.
pub(super) struct Walk<'a> {
    pub hips: Vec2,
    pub yaw: f32,
    pub velocity: Vec2,
    pub run: f32,
    /// Steps a second, and how far the current one is through.
    pub cadence: f32,
    pub phase: f32,
    /// The foot that carries the weight. Left is 0.
    pub support: usize,
    pub soles: f32,
    pub footing: bool,
    pub ground: &'a dyn Fn(Vec2) -> f32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Feet {
    pub shoes: [Shoe; 2],
    /// Where the swinging foot left the ground.
    from: [Shoe; 2],
}

impl Feet {
    /// Side by side under the hips.
    pub(super) fn stand(&mut self, w: &Walk) {
        self.shoes = [0, 1].map(|k| w.rest(k, w.hips));
        self.from = self.shoes;
    }

    /// Something other than the legs moved the body.
    pub(super) fn carry(&mut self, by: Vec3) {
        for shoe in self.shoes.iter_mut().chain(&mut self.from) {
            shoe.at += by;
        }
    }

    pub(super) fn step(&mut self, w: &Walk) {
        let speed = w.velocity.length();
        let way = w.velocity.normalize_or_zero();
        let toes = -heading(w.yaw);
        let onward = way.dot(toes);
        // A slow walk always has a foot down. A quick one leaves the ground.
        let length = speed / w.cadence.max(0.5);
        let off = ((AHEAD + BEHIND) / length.max(0.01)).clamp(0.4, 1.3);
        let brisk = (speed / 1.4).min(1.);
        for (k, (shoe, from)) in self.shoes.iter_mut().zip(&mut self.from).enumerate() {
            if !w.footing {
                // They hang under the hips, toes down, until the ground comes.
                let mut goal = w.rest(k, w.hips - way * (0.10 * brisk));
                goal.at.y = w.soles + 0.03 + 0.05 * k as f32;
                goal.pitch = 0.45;
                shoe.at += xz(w.velocity * DT, 0.);
                *shoe = shoe.mix(goal, blend(13.));
                *from = *shoe;
                continue;
            }
            let u = w.phase + f32::from(u8::from(k != w.support));
            let t = (u - off) / (2. - off);
            if t <= 0. {
                let behind = (w.hips - shoe.at.xz() + toes * BALL).dot(way);
                let raise = 0.8 * ((behind - 0.12) / (BEHIND - 0.12)).clamp(0., 1.).powi(2);
                shoe.pitch = if shoe.pitch < 0. {
                    (shoe.pitch + 3.2 * DT).min(0.)
                } else {
                    let more = raise * onward.max(0.) - shoe.pitch;
                    shoe.pitch
                        + if more.abs() < 1e-3 {
                            more
                        } else {
                            more * blend(26.)
                        }
                };
                shoe.at.y = (w.ground)(shoe.at.xz()) + heel(shoe.pitch);
                // A shove or a long stand can leave a foot out of reach.
                let rest = w.rest(k, w.hips);
                if speed < 0.05 && shoe.at.distance(rest.at) > 0.24 {
                    *shoe = shoe.mix(rest, blend(9.));
                }
                *from = *shoe;
                continue;
            }
            let t = t.min(1.);
            let left = (2. - u) / w.cadence.max(0.5);
            let land = w.hips + w.velocity * left + way * AHEAD.min(0.46 * length);
            let mut goal = w.rest(k, land);
            goal.pitch = -0.24 * brisk * onward.max(0.);
            goal.at.y += heel(goal.pitch);
            let ease = t * t * (3. - 2. * t);
            let arc = (PI * t).sin();
            let kick = w.run * arc * (1. - t);
            *shoe = from.mix(goal, ease);
            shoe.at.y += arc * (0.035 + 0.03 * brisk) + 0.34 * kick;
            shoe.pitch += 1.5 * kick + 0.3 * arc * (1. - t) * brisk;
        }
    }
}

/// The ball of a foot is this high when the heel lands first.
fn heel(pitch: f32) -> f32 {
    0.2 * (-pitch).max(0.).sin()
}

impl Walk<'_> {
    fn rest(&self, k: usize, hips: Vec2) -> Shoe {
        let side = 2. * k as f32 - 1.;
        let at = hips + right(self.yaw) * (side * 0.095) - heading(self.yaw) * BALL;
        Shoe {
            at: xz(at, (self.ground)(at)),
            yaw: self.yaw - side * 0.13,
            pitch: 0.,
        }
    }
}
