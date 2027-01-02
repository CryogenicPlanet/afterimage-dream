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
        let view = -heading(self.camera.yaw);
        let mut picked = None;
        for t in &self.hotel.traces {
            let delta = t.point.xz() - self.camera.p;
            let facing = delta.normalize_or_zero().dot(view);
            let distance = delta.length();
            let value = distance + 3.25 * (1. - facing);
            if (eye.y - t.point.y).abs() < 2.2
                && distance < 2.75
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
        // Let the player knock on the sealed ballroom-to-garage partition and
        // discover they can open it with the Architect or detour via the wings.
        if self.frame.is_none()
            && self.set.room().is_none()
            && self.mood.cuts.is_empty()
            && self.mood.breaches.is_empty()
            && self.feet < 2.2
            && self.camera.p.y < 8.8
            && self.camera.p.x.abs() < 3.4
        {
            let target = vec3(self.camera.p.x.clamp(-2.5, 2.5), 1.45, 8.76);
            let delta = target.xz() - self.camera.p;
            let facing = delta.normalize_or_zero().dot(view);
            let distance = delta.length();
            let value = distance + 3.25 * (1. - facing);
            if distance < 2.65
                && facing > 0.65
                && self.camera.pitch.abs() < 0.65
                && value < score
                && self.nav.line(eye, target)
            {
                picked = Some(("garage_wall", "Sealed garage wall"));
            }
        }
        picked
    }
    pub fn inspect(&mut self, id: &str) -> bool {
        if id == "garage_wall" {
            let at = vec3(self.camera.p.x.clamp(-2.5, 2.5), 1.45, 8.8);
            self.story_sound(crate::sound::SoundKind::Knock, at, 9., 0.72, 0.86);
            self.say(
                "The ballroom passage to the garage is sealed.\nPress Tab and tell the Architect to “open the garage wall” — or go round through the wings.",
                6.5,
            );
            return true;
        }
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
        if let Some(c) = self.contract() {
            let Some(room) = self.set.room() else {
                return;
            };
            // Guide the eye toward key unexamined objects in the dim archive
            // and toward the three portrait methods once the memory is recalled.
            let keys: &[(&str, f32)] = match self.set.depth {
                dream_layers::Depth::Archive if c.memory().is_none() => &[
                    ("lamp", 1.28),
                    ("negative", 1.08),
                    ("caption", 0.96),
                    ("sheet", 0.96),
                    ("cabinet", 1.12),
                ],
                dream_layers::Depth::Platform if c.memory().is_some() && c.idea().is_none() => {
                    &[("camera", 1.38), ("window", 1.32), ("bell", 1.12)]
                }
                _ => return,
            };
            for (i, &(id, y)) in keys.iter().enumerate() {
                let show = match (self.set.depth, id) {
                    (dream_layers::Depth::Archive, "lamp") => !self.set.lamp,
                    (dream_layers::Depth::Archive, "negative") => self.set.lamp,
                    (dream_layers::Depth::Archive, "caption") => !c.has_caption(),
                    (dream_layers::Depth::Archive, "sheet") => !c.has_sheet(),
                    (dream_layers::Depth::Archive, "cabinet") => self.set.drawer,
                    _ => true,
                };
                if !show {
                    continue;
                }
                let Some(place) = room.places.get(id) else {
                    continue;
                };
                let pt = glam::Vec2::from_array(place.at);
                if self.camera.p.distance_squared(pt) > 144. {
                    continue;
                }
                let phase = time * 2.4 + i as f32 * 1.47;
                let strength = phase.sin().max(0.).powi(5);
                if strength > 0.02 {
                    let q = xz(pt, y + 0.022 * phase.cos());
                    points.push(LightPoint::new(
                        q,
                        vec3(1., 0.82, 0.50) * (strength * 2.6),
                        0.028 + 0.03 * strength,
                    ));
                }
            }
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

#[cfg(test)]
mod story_tests {
    use super::*;
    use crate::sound::SoundKind;
    use glam::vec2;

    #[test]
    fn sealed_garage_wall_prompts_knocks_and_clears_after_opening() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        // Facing Mira at spawn must not claim the garage wall behind the player.
        assert_ne!(g.fixture().map(|(id, _)| id), Some("garage_wall"));
        // Turn toward the sealed partition at z = 9.
        g.camera.p = vec2(0., 7.4);
        g.camera.yaw = std::f32::consts::PI;
        g.camera.pitch = -0.05;
        assert_eq!(g.fixture(), Some(("garage_wall", "Sealed garage wall")));
        let before = g.sound_serial();
        assert!(g.use_fixture());
        assert!(g.speech.contains("open the garage wall"), "{}", g.speech);
        assert!(g.sounds_since(before).any(|e| e.kind == SoundKind::Knock));
        // The exact phrasing told to the player works offline via quick_effect.
        g.quick_effect("open the garage wall").unwrap().unwrap();
        assert_ne!(g.fixture().map(|(id, _)| id), Some("garage_wall"));
    }

    #[test]
    fn frame_rooms_glint_key_unexamined_story_fixtures() {
        let mut g = Game::new(1737324).unwrap();
        g.select_planting();
        g.dives.loadout = crate::mastery::Loadout::staged(1);
        g.start();
        // Enter Platform then Archive.
        let p = g.people[0].pos;
        g.camera.p = p + vec2(0., 1.8);
        g.camera.yaw = 0.;
        g.enter_dream().unwrap();
        let mut pts = Vec::new();
        g.glints(&mut pts, 0.65);
        assert!(
            pts.is_empty(),
            "platform should stay calm before memory recall"
        );

        let ada = g.people[2].pos;
        g.camera.p = ada + vec2(0., 1.8);
        g.camera.yaw = 0.;
        g.enter_dream().unwrap();
        // Sample across a few phases so at least one fixture hits its glint peak.
        for t in [0.4, 0.9, 1.4, 1.9, 2.4] {
            g.glints(&mut pts, t);
        }
        assert!(
            !pts.is_empty(),
            "archive should subtly glint key unexamined fixtures"
        );
        // Recall memory and wake back to Platform: camera/mirror/bell should now glint.
        assert!(g.perceive(dream_layers::Perception::Confession { by_keeper: true }));
        g.wake().unwrap();
        pts.clear();
        for t in [0.4, 0.9, 1.4, 1.9, 2.4] {
            g.glints(&mut pts, t);
        }
        assert!(
            !pts.is_empty(),
            "platform should glint camera/mirror/bell after memory recall"
        );
    }
}
