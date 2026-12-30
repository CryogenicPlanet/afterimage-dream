//! An optical action changes the player's real field of view. Keep the eye
//! and every blocker where they are. A named subject steers the initial
//! turn once, then the player can scan freely without tracking through walls.
use super::Game;
use crate::{
    data::{Change, Edit, bearing, xz},
    stage::Camera,
};
use anyhow::{Result, ensure};
use glam::{Vec2, Vec3, Vec3Swizzles};

const RAISE: f32 = 0.32;
const LOWER: f32 = 0.23;

pub(super) struct Optics {
    from: f32,
    zoom: f32,
    goal: f32,
    return_to: Option<Vec2>,
    // Apply a turn in increments to preserve concurrent player motion.
    remaining: Vec2,
    pan: bool,
    age: f32,
    duration: f32,
}

impl Default for Optics {
    fn default() -> Self {
        Self {
            from: 1.,
            zoom: 1.,
            goal: 1.,
            return_to: None,
            remaining: Vec2::ZERO,
            pan: false,
            age: 1.,
            duration: 0.,
        }
    }
}

fn ease(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

impl Optics {
    pub(super) fn power(&self) -> f32 {
        self.zoom
    }
    pub(super) fn steer(&mut self) {
        self.remaining = Vec2::ZERO;
        self.return_to = None;
    }
    fn command(&mut self, camera: Camera, power: f32, target: Option<Vec3>) {
        let start = Vec2::new(camera.yaw, camera.pitch);
        let closing = power == 1.;
        let end = if closing {
            self.return_to.take()
        } else if let Some(point) = target {
            let d = point - xz(camera.p, camera.eye);
            self.return_to.get_or_insert(start);
            Some(Vec2::new(
                if d.xz().length_squared() < 1e-7 {
                    start.x
                } else {
                    bearing(-d.xz())
                },
                d.y.atan2(d.xz().length()).clamp(-1.35, 1.35),
            ))
        } else {
            None
        };
        let mut turn = end.unwrap_or(start) - start;
        turn.x = turn.x.sin().atan2(turn.x.cos());
        self.from = self.zoom;
        self.goal = power;
        self.duration = if closing { LOWER } else { RAISE } + turn.length() * 0.13;
        self.pan = turn.length_squared() > 1e-6;
        self.remaining = turn;
        self.age = 0.;
    }

    pub(super) fn advance(&mut self, camera: &mut Camera, dt: f32, steering: bool) {
        if steering {
            self.steer();
        }
        if self.age >= self.duration || dt <= 0. {
            return;
        }
        let t = self.age / self.duration;
        self.age = (self.age + dt).min(self.duration);
        let u = self.age / self.duration;
        // Pan while the field is still wide, before settling on the
        // smaller angle. Lower in the opposite order on return.
        let opening = self.goal >= self.from;
        let field = if !self.pan {
            ease(u)
        } else if opening {
            ease((u - 0.2) / 0.8)
        } else {
            ease(u / 0.78)
        };
        self.zoom = if u >= 1. {
            self.goal
        } else {
            self.from * (self.goal / self.from).powf(field)
        };
        if self.remaining == Vec2::ZERO {
            return;
        }
        let arc = |x| {
            if opening {
                ease(x / 0.78)
            } else {
                ease((x - 0.18) / 0.82)
            }
        };
        let before = arc(t);
        let after = arc(u);
        let d = if after >= 1. {
            self.remaining
        } else {
            self.remaining * ((after - before) / (1. - before))
        };
        camera.yaw += d.x;
        camera.pitch = (camera.pitch + d.y).clamp(-1.35, 1.35);
        self.remaining -= d;
    }
}

impl Game {
    pub(crate) fn check_optics(&self, edits: &[Edit], setup: Option<&Change>) -> Result<()> {
        let mut seen = false;
        for e in edits {
            if let Edit::Magnify { who, point, .. } = e {
                ensure!(!seen, "Choose one magnification per action.");
                seen = true;
                ensure!(
                    !edits.iter().any(|e| matches!(e, Edit::Roam { .. })),
                    "Use the lens after arriving."
                );
                if let Some(name) = who {
                    self.guest_id(name)?;
                }
                if who.is_some() || point.is_some() {
                    // A queued action starts in the view its setup leaves behind.
                    // Recheck the actual view again when the action goes off.
                    let outside = setup
                        .and_then(|change| {
                            change.edits.iter().find_map(|e| match e {
                                Edit::Roam { target, .. } => Some(target != "inside"),
                                _ => None,
                            })
                        })
                        .unwrap_or(self.excursion.is_some());
                    ensure!(!outside, "Outside, aim by hand and use magnify(power).");
                }
            }
        }
        Ok(())
    }
    pub(crate) fn adjust_optics(&mut self, power: f32, target: Option<Vec3>) {
        let camera = self.excursion.as_ref().map_or(self.camera, |e| e.camera);
        self.optics.command(camera, power, target);
    }
    pub(crate) fn optical_power(&self) -> f32 {
        self.optics.goal
    }
    pub(crate) fn lower_optics(&mut self) -> bool {
        if self.optical_power() <= 1. {
            return false;
        }
        self.adjust_optics(1., None);
        self.say("Lens lowered.", 1.);
        true
    }
    // A dial in reach can cycle through powers. Escape always exits.
    pub(crate) fn use_lens_control(&mut self) -> bool {
        self.optical_power() > 1. && (self.use_mechanism() || self.lower_optics())
    }
    pub(crate) fn lens_label(&self) -> String {
        let n = format!("{:.2}", self.optical_power());
        format!("{}×", n.trim_end_matches('0').trim_end_matches('.'))
    }
    pub(crate) fn lens_target(&self, id: usize) -> Vec3 {
        let actor = &self.people[id];
        let center = actor.cloth();
        center + Vec3::Y * (0.43 * (1. - (actor.collapse / 0.55).clamp(0., 1.)))
    }
}

#[cfg(test)]
mod tests;
