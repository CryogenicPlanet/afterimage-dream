//! Evidence belongs to the thing the player inspects. The slot travels with
//! the object when a different scenario or venue is built.
use crate::{
    data::{heading, xz},
    game::Game,
    stage::LightPoint,
};
use glam::{Vec3, Vec3Swizzles, vec3};

#[derive(Clone, Copy)]
pub struct Trace {
    pub room: &'static str,
    pub label: &'static str,
    pub point: Vec3,
}
impl Trace {
    pub fn new(room: &'static str, label: &'static str, point: Vec3) -> Self {
        Self { room, label, point }
    }
    pub(crate) fn visible_from(self, game: &Game, eye: Vec3) -> bool {
        game.nav.line(eye, self.point)
            && game.world.clear_ray(eye, self.point)
            && game.fleet.clear_ray(eye, self.point, None)
    }
}
impl Game {
    pub fn trace(&self, mut score: f32) -> Option<(&'static str, &'static str)> {
        let eye = xz(self.camera.p, self.camera.eye);
        let mut picked = None;
        for t in &self.hotel.traces {
            let delta = t.point.xz() - self.camera.p;
            let facing = delta.normalize_or_zero().dot(-heading(self.camera.yaw));
            let distance = delta.length();
            let value = distance + 3.25 * (1. - facing);
            if distance < 2.75
                && (facing > 0.6 || distance < 0.55)
                && self.camera.pitch < 0.36
                && value < score
                && t.visible_from(self, eye)
            {
                let label = if t.room == "suites" && self.has_sealed_safe() {
                    "Darkroom strongbox (locked)"
                } else {
                    t.label
                };
                picked = Some((t.room, label));
                score = value;
            }
        }
        picked
    }
    pub fn inspect(&mut self, id: &str) -> bool {
        if id == "suites" && self.has_sealed_safe() {
            self.say(
                "Locked inside a darkroom strongbox. Press Tab to shape the dream and crack it open (blast, melt, lower gravity, or craft a breacher).",
                6.,
            );
            return true;
        }
        let Some(prose) = self.dream.mission().clues.get(id) else {
            return false;
        };
        let note = self.dream.fill(prose);
        if self.opened.contains(id) {
            self.say(note, 6.);
        } else {
            self.evidence(id, note);
        }
        true
    }
    pub fn glints(&self, points: &mut Vec<LightPoint>, time: f32) {
        if self.frame.is_some() {
            return;
        }
        for (i, t) in self.hotel.traces.iter().enumerate() {
            if self.opened.contains(t.room) || self.camera.p.distance_squared(t.point.xz()) > 121. {
                continue;
            }
            let phase = time * 2.58 + i as f32 * 1.55;
            let strength = phase.sin().max(0.).powi(5);
            let q = t.point + Vec3::Y * (0.079 + 0.023 * phase.cos());
            // A glint now and then, as brass or wax gives off under a lamp.
            if strength > 0.02 {
                points.push(LightPoint::new(
                    q,
                    vec3(1., 0.8, 0.47) * (strength * 3.2),
                    0.03 + 0.035 * strength,
                ));
            }
        }
    }
}
