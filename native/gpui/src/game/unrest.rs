//! Pressure belongs to the active dream. Only guests who can see the
//! dreamer participate in a warning. The dream can borrow other people
//! for a hunt, but once out of sight they have only a last known position.
use super::{CAST, Camera, DT, Game, Hunter, NAMES, heading, xz};
use crate::vigilance::{CHALLENGE, HUNT, WATCH};
use crate::{
    native::{CONTACT_KIND_ACTOR, CONTACT_KIND_LOOSE},
    sound::SoundKind,
};
use glam::{Vec2, Vec3, Vec3Swizzles};

const TURN: f32 = 0.52;
#[derive(Clone, Copy, PartialEq)]
enum Noise {
    Clatter,
    Vault,
}

#[derive(Clone, Copy)]
struct Search {
    who: usize,
    epoch: u32,
    at: Vec3,
    noise: Noise,
    start: f32,
    spotted: Option<f32>,
}

const SHOVE: f32 = 0.28;
const GUARD_SPACE: f32 = 0.81;

#[derive(Clone, Copy)]
struct Gaze {
    who: usize,
    turns: f32,
    releases: f32,
}

#[derive(Clone, Copy)]
enum Intent {
    Intercept,
    Warn(f32),
    Push(f32),
    Hold(f32),
}

#[derive(Clone, Copy)]
struct Boundary {
    who: usize,
    epoch: u32,
    intent: Intent,
    mark: Vec2,
}

#[derive(Clone, Copy)]
struct Contact {
    time: f32,
    id: u64,
    from: Vec2,
    direction: Vec2,
    violent: bool,
}

#[derive(Default)]
pub(crate) struct Unrest {
    looks: Vec<Gaze>,
    searches: Vec<Search>,
    heard_throw: Option<(i32, f32)>,
    parcel: Option<(i32, f32, Vec3, Vec3)>,
    signal: Option<(f32, &'static str)>,
    boundary: Option<Boundary>,
    lowering: Option<(usize, f32)>,
    until: f32,
    recruit: f32,
    force: Option<Contact>,
    approach: Vec2,
    sighting_floor: f32,
    mix: f32,
    next_attack: f32,
    /// When the first guest in shock can join a pursuit that lacks people.
    rally: Option<f32>,
    // The search can outlive the last witness. A replacement only knows
    // where someone last had sight of the player.
    pub(super) searching: bool,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Unrest {
    pub(crate) fn intercepted(&self, i: usize) -> bool {
        self.boundary.is_some_and(|b| b.who == i)
    }
    pub(crate) fn looks(&self, i: usize, now: f32) -> bool {
        self.intercepted(i)
            || self
                .searches
                .iter()
                .any(|s| s.who == i && s.spotted.is_some())
            || self
                .looks
                .iter()
                .any(|g| g.who == i && now >= g.turns && now < g.releases)
    }

    pub(super) fn investigation(&self, i: usize, epoch: u32, now: f32) -> Option<(Vec3, bool)> {
        let s = self
            .searches
            .iter()
            .find(|s| s.who == i && s.epoch == epoch)?;
        Some((s.at, now < s.start + TURN || s.spotted.is_some()))
    }

    // Push through the normal player sweep, a little at a time. Neither a
    // solid wall nor an oriented doorway can be skipped by a single hit.
    pub(super) fn shove_step(&self, now: f32) -> Vec2 {
        let Some(c) = self.force else {
            return Vec2::ZERO;
        };
        let time = now - c.time;
        let distance = 0.74;
        let falloff = |t: f32| {
            let t = (t / 0.235).clamp(0., 1.);
            // A shove builds pressure against the chest before release.
            let load = if c.violent { 1. } else { 1. + 2. * t };
            1. - (1. - t).powi(3) * load
        };
        c.direction * (distance * (falloff(time) - falloff(time - DT)))
    }
    pub(super) fn cross(&mut self, link: crate::portal::Link) {
        if let Some(c) = self.force.as_mut() {
            c.direction = link.vector(c.direction);
        }
    }
    pub(super) fn hit_view(&self, mut camera: Camera, now: f32) -> Camera {
        let Some(c) = self.force else {
            return camera;
        };
        let age = now - c.time;
        if !(0.0..0.58).contains(&age) {
            return camera;
        }
        let forward = -heading(camera.yaw);
        let side = forward.perp_dot(c.direction);
        let rise = smooth(age / 0.065) * (1. - smooth((age - 0.067) / 0.32));
        let spring = smooth((age - 0.18) / 0.14) * (1. - smooth((age - 0.32) / 0.26));
        let weight = (rise - 0.25 * spring) * if c.violent { 1. } else { 0.68 };
        camera.pitch += weight * (0.021 - 0.079 * c.direction.dot(forward));
        camera.yaw += 0.091 * weight * side;
        camera.roll += (0.065 * side + 0.018) * weight;
        camera.eye -= 0.064 * weight;
        camera
    }
}

impl Game {
    /// Leave enough room for the hand to reach the front of the player's
    /// body without moving through the eye. Guests already inside this
    /// distance can always separate along a clear path.
    pub(crate) fn personal_space(&self, i: usize) -> f32 {
        if self.active_hunter(i) {
            GUARD_SPACE
        } else if self.unrest.intercepted(i) {
            0.74
        } else {
            super::clearance(i)
        }
    }

    pub(crate) fn pressure_sound(&self) -> (f32, Option<(u64, Vec2, bool)>) {
        let latest = self
            .unrest
            .force
            .filter(|c| self.time() - c.time < 0.36)
            .map(|c| (c.id, c.from, c.violent));
        (self.unrest.mix, latest)
    }
    pub(crate) fn pressure_hint(&self) -> Option<&'static str> {
        if let Some((until, text)) = self.unrest.signal
            && self.ui_time() < until
        {
            return Some(text);
        }
        if self.hunted() {
            if self.excursion.is_some() {
                return Some("Your body is exposed   ·   E   Return");
            }
            return Some(if self.time() - self.last_seen > 0.3 {
                "Stay out of sight"
            } else {
                "Break sight for 5s   ·   Z   Undo"
            });
        }
        if let Some(b) = self.unrest.boundary {
            return Some(match b.intent {
                Intent::Hold(_) => "Back off. Push past again and they’ll turn.",
                Intent::Warn(_) | Intent::Push(_) => "Give them space   ·   Z   Undo",
                Intent::Intercept => "Someone is closing in.",
            });
        }
        (self.r.tension >= WATCH).then_some("Pursuit at 75%   ·   Z   Undo")
    }

    pub(super) fn attention_rises(&mut self) {
        let now = self.time();
        if self.r.tension >= HUNT {
            self.end_watch();
            return;
        }
        if self.r.tension >= WATCH {
            if now >= self.unrest.until {
                self.unrest.recruit = now + 0.18;
            }
            self.unrest.until = now + if self.r.tension >= CHALLENGE { 13. } else { 7. };
        }
    }

    pub(crate) fn unrest_release_frozen(&mut self, i: usize) {
        self.unrest.looks.retain(|g| g.who != i);
        if self.unrest.boundary.is_some_and(|b| b.who == i) {
            self.end_watch();
        }
        if self.unrest.lowering.is_some_and(|(who, _)| who == i) {
            self.unrest.lowering = None;
        }
        self.people[i].hunter = None;
    }

    pub(crate) fn end_watch(&mut self) {
        self.unrest.looks.clear();
        self.unrest.until = 0.;
        if let Some(b) = self.unrest.boundary.take() {
            let now = self.time();
            let a = &mut self.people[b.who];
            if a.epoch == b.epoch && a.hunter.is_none() && !a.frozen() {
                a.route.clear();
                a.activity = "Looking around".into();
                a.next = now + 0.55;
            }
            // Release the route immediately but let the upper body finish the
            // gesture, including the transition from open palm to a guard.
            if !a.frozen() && (a.warning > 0. || a.shove > 0.) {
                self.unrest.lowering = Some((b.who, now + 0.11));
            }
        }
    }

    // The dynamics log omits room contacts for the hotel's stock suitcases
    // and gifts. Detect the abrupt loss of momentum in their Jolt poses.
    fn parcel_contact(&mut self, id: i32, released: f32) -> Option<Vec3> {
        let body = self
            .world
            .bodies
            .iter()
            .find(|b| b.id == id && b.custom.is_none())?;
        let pos = body.center();
        let previous = self
            .unrest
            .parcel
            .filter(|&(key, time, ..)| key == id && time == released);
        let travel = previous.map_or(Vec3::ZERO, |(_, _, last, _)| pos - last);
        self.unrest.parcel = Some((id, released, pos, travel));
        let (_, _, _, before) = previous?;
        // Teleportation and an ordinary ballistic arc aren't impacts.
        if before.length() > 0.6
            || travel.length() > 0.6
            || before.length() - travel.length() < 0.85 * DT
        {
            return None;
        }
        let hit = pos + (before - travel).normalize_or_zero() * body.body_bounds().size * 0.5;
        self.story_sound(SoundKind::Knock, hit, 10., 0.68, 0.84);
        Some(hit)
    }

    // One distraction per release. Read the same tick as feel_objects, before
    // it advances the cursor. A direct hit still belongs to the injury system.
    pub(super) fn hear_throw(&mut self) {
        let Some((id, released)) = self.world.thrown else {
            return;
        };
        if self.unrest.heard_throw == Some((id, released)) {
            return;
        }
        let hit = self.world.impacts_since(self.felt).find(|h| {
            !h.persisted
                && h.normal_speed >= 0.8
                && h.time >= released
                && (h.handle_a == id || (h.kind_b == CONTACT_KIND_LOOSE && h.handle_b == id))
        });
        let at = if let Some(hit) = hit {
            if hit.kind_b == CONTACT_KIND_ACTOR {
                self.unrest.heard_throw = Some((id, released));
                return;
            }
            hit.pos
        } else if let Some(pos) = self.parcel_contact(id, released) {
            pos
        } else {
            return;
        };
        self.unrest.heard_throw = Some((id, released));
        let floor = self.nav.route_position(at.xz(), at.y).y;
        if self.distract_watchers(at, floor, Noise::Clatter) {
            self.watcher_signal("A watcher turns toward the clatter.", 2.4);
        }
    }

    pub(super) fn rush_vault(&mut self, at: Vec3, floor: f32) {
        let turned = self.distract_watchers(at, floor, Noise::Vault);
        self.watcher_signal(
            if turned {
                "The dream shudders. Projections turn toward the vault."
            } else {
                "The dream shudders. The vault is open."
            },
            3.,
        );
        self.story_sound(SoundKind::Bell, at, 18., 0.68, 0.56);
        let now = self.ui_tick();
        self.construction.flux.commit(now, &[]);
        self.construction.flux.reveal(now, at.to_array());
    }

    fn watcher_signal(&mut self, text: &'static str, seconds: f32) {
        self.unrest.signal = Some((self.ui_time() + seconds, text));
    }

    fn suspicious(&mut self, i: usize) {
        let line = if self.set.memory.is_some() {
            "A projection stops and watches you."
        } else {
            "A guest stops and watches you."
        };
        if self
            .unrest
            .signal
            .is_some_and(|(until, text)| text == line && until > self.ui_time())
        {
            return;
        }
        self.watcher_signal(line, 1.25);
        self.story_sound(
            SoundKind::Bell,
            self.people[i].sight_point(1.5),
            16.,
            0.36,
            0.52,
        );
    }

    fn distract_watchers(&mut self, at: Vec3, floor: f32, noise: Noise) -> bool {
        if self.mood.fire || self.hunted() {
            return false;
        }
        let (range, activity) = match noise {
            Noise::Clatter => (10., "Investigating the clatter"),
            Noise::Vault => (14., "Checking the vault"),
        };
        let mut nearby = Vec::new();
        for i in NAMES.len()..CAST {
            let a = &self.people[i];
            let ear = a.sight_point(1.56);
            let d = ear.distance(at);
            if d > range
                || !self.free_watcher(i)
                || self.unrest.intercepted(i)
                || self.party.is_waiter(i)
                || self.party.is_seated_or_claiming(i)
            {
                continue;
            }
            // The vault shakes the building. A loose prop is muffled by walls.
            if noise == Noise::Clatter && d > range * self.sound_transmission(ear, at, None, false)
            {
                continue;
            }
            nearby.push((d, i));
        }
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut count = 0;
        for (_, i) in nearby {
            let Some(goal) = self.landing_3d_where(i, at.with_y(floor), 1.8, |_| true) else {
                continue;
            };
            if !self.go_3d(i, goal, activity, 9.) {
                continue;
            }
            self.unrest.looks.retain(|g| g.who != i);
            self.unrest.searches.retain(|s| s.who != i);
            self.unrest.searches.push(Search {
                who: i,
                epoch: self.people[i].epoch,
                at,
                noise,
                start: self.time(),
                spotted: None,
            });
            count += 1;
            // A single glass shouldn't empty a crowded ballroom.
            if count == 3 {
                break;
            }
        }
        count > 0
    }

    fn step_searches(&mut self, now: f32) {
        if self.unrest.searches.is_empty() {
            return;
        }
        let mut searches = std::mem::take(&mut self.unrest.searches);
        let mut confirmed = false;
        searches.retain_mut(|s| {
            let i = s.who;
            let a = &self.people[i];
            if a.epoch != s.epoch {
                return false;
            }
            if self.mood.fire || self.hunted() || !self.free_watcher(i) || now >= s.start + 9. {
                self.people[i].direct(Vec::new(), "Looking around", now);
                return false;
            }
            if s.noise == Noise::Vault && now > s.start + TURN {
                // The eyes follow the vault, not the thief. A loud step can
                // give away someone behind the watcher, never through cover.
                let gap = self.camera.p - a.pos;
                let notices = s.spotted.is_some()
                    || gap.length() < 1.25
                    || heading(a.yaw).dot(gap.normalize_or_zero()) > 0.36
                    || self.hears_step(i);
                if notices && self.sight_of_player(i) {
                    if let Some(start) = s.spotted {
                        confirmed |= now >= start + 0.85;
                    } else {
                        s.spotted = Some(now);
                        self.suspicious(i);
                    }
                } else {
                    s.spotted = None;
                }
            }
            true
        });
        self.unrest.searches = searches;
        if confirmed && !self.sandbox {
            self.blood(HUNT - self.r.tension);
        }
    }

    fn crouch_amount(&self) -> f32 {
        ((1.63 - self.stance.eye()) / 0.58).clamp(0., 1.)
    }

    fn hears_step(&self, i: usize) -> bool {
        let Some(step) = self.body.tread else {
            return false;
        };
        let range = (4.5 * step.weight) * (1. - 0.65 * self.crouch_amount());
        let ear = self.people[i].sight_point(1.56);
        let foot = xz(self.camera.p, self.feet + 0.1);
        let d = ear.distance(foot);
        d < range && d < range * self.sound_transmission(ear, foot, None, false)
    }

    pub(crate) fn sight_of_player(&self, i: usize) -> bool {
        let a = &self.people[i];
        let from = xz(a.pos, a.floor + 1.52 - 0.46 * a.seated);
        // A sliver of forehead over the rail is enough to peek, but the
        // watcher needs to see the face. Use the actual eased stance.
        let low = self.crouch_amount();
        let to = xz(self.camera.p, self.camera.eye - 0.18 * low);
        let range = (if self.mood.dark { 4.8 } else { 11. }) * (1. - 0.45 * low);
        from.distance_squared(to) < range * range
            && self.nav.line(from, to)
            && self.world.clear_ray(from, to)
            && self.fleet.clear_ray(from, to, None)
    }
    fn free_watcher(&self, i: usize) -> bool {
        let a = &self.people[i];
        let now = self.time();
        self.alive(i)
            && !a.frozen()
            && !a.burning()
            && a.seated < 0.02
            && a.hunter.is_none()
            && a.follow.is_none()
            && a.errand.is_none()
            && !a.solo
            && a.directed <= now
            && a.notice.startled(now).is_none()
            && a.reaction.is_none()
            && !self.threat_outranks_hunt(i)
            && !self.director.owns(i)
            && !self.set.working(i)
    }
    fn available(&self, i: usize) -> bool {
        self.free_watcher(i)
            && !self.unrest.searches.iter().any(|s| s.who == i)
            && self.sight_of_player(i)
    }
    fn enlist_witnesses(&mut self, now: f32) {
        let challenge = self.r.tension >= CHALLENGE;
        let facing = -heading(self.camera.yaw);
        let mut candidates = Vec::new();
        for i in NAMES.len()..CAST {
            if !self.available(i) {
                continue;
            }
            let a = &self.people[i];
            let v = a.pos - self.camera.p;
            let seen = a.notice.unusual.is_some_and(|t| now - t < 14.);
            let score = v.length()
                - 2.45 * v.normalize_or_zero().dot(facing)
                - if seen { 3.25 } else { 0. };
            candidates.push((score, i));
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let limit = if challenge { 4 } else { 2 };
        for (_, i) in candidates {
            if self.unrest.looks.len() >= limit {
                break;
            }
            if self.unrest.intercepted(i) || self.unrest.looks.iter().any(|g| g.who == i) {
                continue;
            }
            let u = crate::geometry::hash(i + 257 * self.r.ticks as usize);
            let turns = now + 0.11 + 0.37 * self.unrest.looks.len() as f32 + 0.14 * u;
            self.unrest.looks.push(Gaze {
                who: i,
                turns,
                releases: turns + 1.85 + u * 1.52,
            });
        }
    }

    fn intercept(&mut self, now: f32) {
        let forward = if self.velocity.length() > 0.7 {
            self.velocity.normalize()
        } else {
            -heading(self.camera.yaw)
        };
        let p = self.camera.p;
        for n in 0..self.unrest.looks.len() {
            let gaze = self.unrest.looks[n];
            if now < gaze.turns + 0.47 {
                continue;
            }
            let i = gaze.who;
            if !self.available(i) {
                continue;
            }
            let Some(mark) = self.landing_where(i, p + forward * 1.22, 0.93, |q| {
                let d = q - p;
                (0.95..1.75).contains(&d.length())
                    && d.normalize_or_zero().dot(forward) > 0.54
                    && self.nav.line(xz(p, self.camera.eye), xz(q, 1.5))
            }) else {
                continue;
            };
            let Some(path) = self.nav.approach(self.people[i].pos, mark) else {
                continue;
            };
            let a = &mut self.people[i];
            a.direct(path, "Stepping into your path", self.unrest.until);
            self.unrest.boundary = Some(Boundary {
                who: i,
                epoch: a.epoch,
                mark,
                intent: Intent::Intercept,
            });
            self.unrest.looks.remove(n);
            self.record(
                "Subconscious",
                &format!("Guest {i} stepped out of the crowd."),
            );
            break;
        }
    }

    fn boundary_step(&mut self, mut b: Boundary, now: f32) {
        let i = b.who;
        if !self.available(i)
            || self.people[i].epoch != b.epoch
            || self.camera.p.distance(b.mark) > 3.35
        {
            self.end_watch();
            return;
        }
        let delta = self.camera.p - self.people[i].pos;
        let d = delta.length();
        let facing = heading(self.people[i].yaw).dot(delta.normalize_or_zero()) > 0.81;
        let close = d < 0.92 && (self.people[i].floor - self.feet).abs() < 0.39;
        let pressing = self.velocity.dot(delta.normalize_or_zero()) < -0.45;
        let a = &mut self.people[i];
        let mut shove = 0.;
        match b.intent {
            Intent::Intercept => {
                if a.pos.distance(b.mark) < 0.35
                    || (d < 1.22 && (a.pos.x - b.mark.x).abs() < 0.45)
                    || a.route.is_empty()
                {
                    if d > 2.15 {
                        self.end_watch();
                        return;
                    }
                    a.route.clear();
                    a.activity = "Holding up a hand".into();
                    b.intent = Intent::Warn(now);
                }
            }
            Intent::Warn(start) => {
                if d > 2.24 {
                    self.end_watch();
                    return;
                }
                if now > start + 0.52 && close && facing && pressing {
                    b.intent = Intent::Push(now);
                }
            }
            Intent::Push(start) => {
                shove = ((now - start) / SHOVE).min(1.);
                if now >= start + SHOVE {
                    if close && facing {
                        self.player_contact(i, false);
                        self.record("Subconscious", &format!("Guest {i} pushed you back."));
                        b.intent = Intent::Hold(now);
                    } else {
                        b.intent = Intent::Warn(now);
                    }
                }
            }
            Intent::Hold(start) => {
                shove = 1. - ((now - start - 0.04) / 0.33).clamp(0., 1.);
                if d > 2.24 || now > start + 4.6 {
                    self.end_watch();
                    return;
                }
                if now > start + 0.87 && close && facing && pressing {
                    self.raise_alarm(HUNT - self.r.tension, 1, "You pressed through the warning.");
                    return;
                }
            }
        }
        let a = &mut self.people[i];
        let target = if matches!(b.intent, Intent::Intercept) {
            0.
        } else {
            1.
        };
        a.warning += (target - a.warning).clamp(-DT * 4., DT * 3.);
        // A dodged push still has to retract.
        a.shove = shove.max(a.shove - DT * 5.);
        self.unrest.boundary = Some(b);
    }

    pub(super) fn watch(&mut self) {
        let now = self.time();
        self.step_searches(now);
        // Stasis releases the boundary slot immediately. Any number of
        // guests can thaw together and finish retracting their hands.
        for (i, p) in self.people.iter_mut().enumerate() {
            if (p.warning > 0. || p.shove > 0.)
                && !p.frozen()
                && !self.unrest.boundary.is_some_and(|b| b.who == i)
                && !self.unrest.lowering.is_some_and(|(id, _)| id == i)
            {
                p.warning = (p.warning - 4. * DT).max(0.);
                p.shove = (p.shove - 4. * DT).max(0.);
            }
        }
        if let Some((i, start)) = self.unrest.lowering
            && now >= start
        {
            let a = &mut self.people[i];
            if a.frozen() {
                self.unrest.lowering = None;
            } else {
                a.warning = (a.warning - 4. * DT).max(0.);
                a.shove = (a.shove - 4. * DT).max(0.);
                if a.warning == 0. && a.shove == 0. {
                    self.unrest.lowering = None;
                }
            }
        }
        if self.r.tension < WATCH
            || self.hunted()
            || self.mood.fire
            || self.excursion.is_some()
            || now >= self.unrest.until
        {
            if self.unrest.boundary.is_some() || !self.unrest.looks.is_empty() {
                self.end_watch();
            }
        } else {
            let mut gazes = std::mem::take(&mut self.unrest.looks);
            gazes.retain(|g| now < g.releases && self.available(g.who));
            self.unrest.looks = gazes;
            if now >= self.unrest.recruit {
                self.enlist_witnesses(now);
                self.unrest.recruit = now + 0.47;
            }
            if self.r.tension >= CHALLENGE {
                if let Some(b) = self.unrest.boundary {
                    self.boundary_step(b, now);
                } else if self.unrest.lowering.is_none() {
                    self.intercept(now);
                }
            }
        }
        let goal = if self.hunted() {
            if now - self.last_seen > 0.3 {
                0.52
            } else if self.r.tension >= 100 {
                1.
            } else {
                0.78
            }
        } else if self.unrest.boundary.is_some() {
            0.49
        } else if !self.unrest.looks.is_empty() {
            0.21
        } else {
            0.
        };
        self.unrest.mix +=
            (goal - self.unrest.mix) * DT * if goal > self.unrest.mix { 3.2 } else { 1.25 };
    }

    fn player_contact(&mut self, i: usize, violent: bool) {
        self.return_inside();
        let from = self.people[i].pos;
        let direction = (self.camera.p - from).normalize_or(heading(self.people[i].yaw));
        self.unrest.force = Some(Contact {
            time: self.time(),
            id: u64::from(self.step_no) + 1,
            from,
            direction,
            violent,
        });
        // A planted hand arrests forward motion. Input resumes normally.
        self.velocity -= direction * self.velocity.dot(direction).min(0.);
    }

    fn release_hunter(&mut self, i: usize) {
        let until = self.time() + 1. + (i % 5) as f32 * 0.3;
        let a = &mut self.people[i];
        if a.hunter.take().is_some() {
            if a.activity == "Pursuing the dreamer" {
                a.direct(vec![], "Looking around", until);
                a.directed = 0.;
            }
            a.swing = 0.;
            a.offhand = false;
        }
    }

    pub(crate) fn turn_crowd(&mut self) {
        let count = if self.r.tension >= 100 { 7 } else { 3 };
        let starting = !self.unrest.searching;
        if starting {
            self.unrest.searching = true;
            self.hold("The crowd has turned.");
            self.sighting = self.camera.p;
            self.unrest.sighting_floor = self.nav.route_position(self.camera.p, self.feet).y;
            self.last_seen = self.time();
            self.unrest.approach = -heading(self.camera.yaw);
            self.say("They’ve seen you. Break their line of sight!", 3.);
            self.record(
                "Subconscious",
                &format!("Pursuit began at {}%", self.r.tension),
            );
        }
        // Existing pursuers remember their role. Never use the player's new
        // hiding place to pick a replacement after a hunter is taken down.
        let mut slots = [false; 7];
        for i in NAMES.len()..CAST {
            if let Some(h) = &self.people[i].hunter {
                if h.slot < count
                    && self.alive(i)
                    && !self.people[i].burning()
                    && !self.people[i].frozen()
                {
                    slots[h.slot] = true;
                } else {
                    self.release_hunter(i);
                }
            }
        }
        if slots[..count].iter().all(|&taken| taken) {
            self.unrest.rally = None;
            return;
        }
        let now = self.time();
        let mut all = Vec::new();
        let mut rally = f32::INFINITY;
        for i in NAMES.len()..CAST {
            if self.people[i].hunter.is_some()
                || !self.alive(i)
                || self.people[i].burning()
                || self.people[i].frozen()
            {
                continue;
            }
            // Someone who has just seen a death or a blast needs a moment
            // before they can turn on whoever did it.
            let shaken = self.people[i].shaken;
            if now < shaken {
                rally = rally.min(shaken);
                continue;
            }
            let cost = self.people[i].pos.distance(self.sighting)
                + if self.sight_of_player(i) { 0. } else { 9. };
            all.push((cost, i));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let warn = if self.excursion.is_some() { 2.45 } else { 0.86 };
        let ready = now + warn * (self.mood.time_scale as f32).max(1.);
        let vacant = slots[..count].iter().filter(|&&taken| !taken).count();
        self.unrest.rally = (all.len() < vacant && rally.is_finite()).then_some(rally);
        // Gunfire already has a report and a timed startle. Don't stack a
        // second warning on top or hold back guests who have recovered.
        let spotting = starting
            && self
                .equipment
                .report
                .releases()
                .next_back()
                .is_none_or(|(_, age, _)| age >= TURN);
        let mut warned = self.unrest.searches.iter().any(|s| s.spotted.is_some());
        for ((_, i), slot) in all.into_iter().zip((0..count).filter(|&s| !slots[s])) {
            let pause = spotting && self.sight_of_player(i) && !self.threat_outranks_hunt(i);
            if pause && !warned {
                self.suspicious(i);
                warned = true;
            }
            self.people[i].hunter = Some(Hunter {
                next: if pause {
                    now + TURN * (self.mood.time_scale as f32).max(1.)
                } else {
                    now
                },
                ready,
                slot,
                ..Default::default()
            });
            if !self.threat_outranks_hunt(i) {
                self.people[i].direct(vec![], "Pursuing the dreamer", f32::INFINITY);
            }
        }
    }

    pub(super) fn track_player(&mut self) {
        if !self.hunted() {
            return;
        }
        let now = self.time();
        if self.unrest.rally.is_some_and(|at| now >= at) {
            if self.people.iter().all(|p| p.hunter.is_none()) {
                // The search starts now, not when they were still in shock.
                self.last_seen = now;
            }
            self.turn_crowd();
        }
        if (0..CAST).any(|i| {
            self.people[i].hunter.is_some() && !self.people[i].frozen() && self.sight_of_player(i)
        }) {
            self.sighting = self.camera.p;
            self.unrest.sighting_floor = self.nav.route_position(self.camera.p, self.feet).y;
            self.last_seen = now;
            if self.velocity.length_squared() > 0.49 {
                self.unrest.approach = self.velocity.normalize();
            }
        } else if now - self.last_seen > 5. {
            self.stand_down();
            self.history.escaped();
            self.blood(-2);
            self.record("Subconscious", "Pursuers lost sight of you.");
            self.say("The crowd has lost you.", 3.);
        } else if self.body.tread.is_some()
            && (NAMES.len()..CAST).any(|i| {
                self.people[i].hunter.is_some() && !self.people[i].frozen() && self.hears_step(i)
            })
        {
            // A footfall gives away a search location, never refreshes the
            // five-second sight clock or authorizes a strike through cover.
            self.sighting = self.camera.p;
            self.unrest.sighting_floor = self.nav.route_position(self.camera.p, self.feet).y;
        }
    }
    pub(crate) fn stand_down(&mut self) {
        self.end_watch();
        self.unrest.searching = false;
        self.unrest.rally = None;
        self.unrest.next_attack = 0.;
        self.unrest.force = None;
        self.immune = 0.;
        for i in 0..CAST {
            self.release_hunter(i);
        }
        self.hits = 0;
    }

    fn pursuit_path(&self, i: usize, slot: usize) -> Vec<Vec2> {
        let at = self.people[i].pos;
        let dir = self.unrest.approach;
        let sign = if slot % 2 == 1 { 1. } else { -1. };
        let searching = self.time() - self.last_seen > 0.3;
        let aim = if slot == 0 {
            self.sighting
        } else {
            // Fan out around the last confirmed sighting, cutting off both
            // sides. Further back, let two run past to close an escape.
            let wide = if searching { 1.75 } else { 0.72 };
            let lead = match slot {
                1 | 2 => 0.3,
                3 | 4 => -0.56,
                _ => {
                    if searching {
                        2.7
                    } else {
                        0.98
                    }
                }
            };
            self.sighting + dir.perp() * sign * wide + dir * lead
        };
        let from = self.nav.route_position(at, self.people[i].floor);
        let path = |p| self.nav.path_3d(from, xz(p, self.unrest.sighting_floor));
        path(aim)
            .or_else(|| path(self.sighting))
            .unwrap_or_default()
    }
    // Give both guards elbow room. Walk the short correction through the
    // normal crowd and portal solver, leaving a committed striker planted.
    fn guard_step(&self, i: usize, away: Vec2) -> Option<Vec2> {
        let at = self.people[i].pos;
        let outward = away.normalize_or(-heading(self.people[i].yaw));
        let tangent = outward.perp();
        let mut shift = 0.;
        for (j, p) in self.people.iter().enumerate() {
            if i == j
                || p.hunter.is_none()
                || !self.alive(j)
                || (p.floor - self.people[i].floor).abs() > 0.68
            {
                continue;
            }
            let gap = at - p.pos;
            if gap.length_squared() < 0.85_f32.powi(2) {
                shift += (0.85 - gap.length()).copysign(gap.dot(tangent)) * 0.62;
            }
        }
        let range = away.length().clamp(GUARD_SPACE, 0.88);
        let q = self.camera.p + (away + tangent * shift).normalize_or(outward) * range;
        (at.distance_squared(q) > 0.024_f32.powi(2)
            && self.nav.walk_level(at, q, self.people[i].floor))
        .then_some(q)
    }

    // A running burst splits the front rank to either side of the muzzle.
    // Use the side they're already on so nobody crosses the line to get out.
    fn flank(&self, i: usize, slot: usize) -> Option<Vec2> {
        let device = self.equipment.device.as_ref()?;
        let (_, age, shot) = self.equipment.report.releases().next_back()?;
        if !self.equipment.automatic()
            || shot.owner != device.id
            || age >= 0.68
            || shot.exhaust != crate::hand::report::Exhaust::Powder
        {
            return None;
        }
        let from = self.people[i].pos - self.camera.p;
        let forward = -heading(self.camera.yaw);
        let depth = from.dot(forward);
        if depth < -0.1 || !self.sight_of_player(i) {
            return None;
        }
        let across = from.dot(forward.perp());
        let side = if across.abs() > 0.15 {
            across.signum()
        } else if slot.is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        let wide = 1.69 + (slot / 2) as f32 * 0.37;
        let along = (depth - 1.4).max(0.38 + (slot % 3) as f32 * 0.52);
        Some(self.camera.p + forward.perp() * side * wide + forward * along)
    }

    pub(super) fn pursue(&mut self, i: usize) {
        if self.people[i].frozen() {
            return;
        }
        // A flame can arrive during the tick, after roster selection.
        if self.people[i].burning() {
            self.release_hunter(i);
            return;
        }
        if self.people[i].hunter.is_none() {
            return;
        }
        // Any living threat within 15 m (or ongoing fear of one) outranks the hunt:
        // pause approach and blows and let this guest react like everyone else.
        if self.threat_outranks_hunt(i) {
            if let Some(h) = self.people[i].hunter.as_mut() {
                h.swing = None;
                h.release = None;
                h.next = 0.;
            }
            let a = &mut self.people[i];
            a.swing = 0.;
            a.offhand = false;
            if a.activity == "Pursuing the dreamer" {
                a.route.clear();
                a.directed = 0.;
                a.activity = "Looking around".into();
            }
            if let Some((at, reach)) = self.hunt_threat(i) {
                if self.people[i]
                    .reaction
                    .is_none_or(|r| r.guard > 0. || !r.live || r.threat == 0.)
                {
                    if self.people[i].reaction.is_some_and(|r| r.guard > 0.) {
                        self.people[i].reaction = None;
                    }
                    self.dread(i, at, reach);
                }
            } else if self.people[i].reaction.is_some_and(|r| r.guard > 0.) {
                self.people[i].reaction = None;
            }
            return;
        }
        let Some(mut h) = self.people[i].hunter.take() else {
            return;
        };
        let now = self.time();
        if self.people[i].activity != "Pursuing the dreamer" {
            self.people[i].direct(vec![], "Pursuing the dreamer", f32::INFINITY);
            h.ready = h.ready.max(now + 0.86);
            h.next = 0.;
        }
        let at = self.people[i].pos;
        let d = self.camera.p - at;
        let unit = d.normalize_or_zero();
        let close = d.length_squared() < 1.01_f32.powi(2)
            && self.sight_of_player(i)
            && (self.feet - self.people[i].floor).abs() < 0.68;
        let facing = heading(self.people[i].yaw).dot(unit) > 0.78;
        // Let the front rank stay braced through the recoil. Otherwise they
        // start running after the player before the fist has even retracted.
        let recover = self
            .unrest
            .force
            .is_some_and(|c| c.violent && now - c.time < 0.44)
            && self.people[i].route.is_empty()
            && at.distance_squared(self.sighting) < 1.9_f32.powi(2);
        let flank = self.flank(i, h.slot);
        let step = if close && h.swing.is_none() && flank.is_none() && !recover {
            self.guard_step(i, -d)
        } else {
            None
        };
        // Reserve the approach as the fist goes back. Other pursuers stay
        // braced. Never home a committed strike onto an evading player.
        if close
            && d.length_squared() > 0.68_f32.powi(2)
            && step.is_none()
            && flank.is_none()
            && facing
            && h.swing.is_none()
            && now >= h.ready
            && now >= self.unrest.next_attack
            && now + 0.44 >= self.immune
        {
            h.swing = Some(now);
            h.direction = unit;
            h.ready = now + 1.93;
            self.people[i].offhand = (h.slot + h.blows) % 2 == 1;
            h.blows += 1;
            self.unrest.next_attack = now + if self.r.tension >= 100 { 0.59 } else { 0.86 };
        }
        if let Some(start) = h.swing {
            self.people[i].route.clear();
            let t = now - start;
            if t >= 0.48 {
                h.swing = None;
                h.next = now + 0.32;
                h.release = Some(now);
                if close && unit.dot(h.direction) > 0.84 && now >= self.immune {
                    self.player_contact(i, true);
                    self.hits += 1;
                    self.immune = now + 1.7;
                    self.record(
                        "Subconscious",
                        &format!("Guest {i} struck you · {}/3", self.hits),
                    );
                    if self.hits >= 3 {
                        self.blood(-1);
                    } else {
                        self.say(
                            if self.hits == 1 {
                                "They hit you. Keep moving."
                            } else {
                                "One more hit and you wake."
                            },
                            1.6,
                        );
                    }
                }
            }
            // Trace the first half of the rig's wind-up curve out and back.
            // Jumping from -0.30 to zero replays the whole coil in one
            // interpolated frame. Full extension still lands at 0.48 s.
            self.people[i].swing = if t < 0.30 {
                -0.30 * smooth(t.min(0.30 - t) / 0.30)
            } else {
                ((t - 0.30) / 0.18).min(1.)
            };
        } else {
            // The warning delays pursuit, never an evasive step out of a burst.
            if let Some(q) = flank {
                if at.distance(q) < 0.22 {
                    self.people[i].route.clear();
                } else if now >= h.next
                    || self.people[i].route.is_empty()
                    || self.people[i]
                        .route
                        .first()
                        .is_some_and(|p| p.distance(self.sighting) < 1.4)
                {
                    let from = self.nav.route_position(at, self.people[i].floor);
                    self.people[i].route =
                        self.nav.path_3d(from, xz(q, from.y)).unwrap_or_default();
                    self.people[i].intent.goal_floor = from.y;
                    h.next = now + 0.22;
                }
            } else if close || recover {
                self.people[i].route.clear();
                self.people[i].route.extend(step);
            } else if now >= h.next {
                self.people[i].route = self.pursuit_path(i, h.slot);
                self.people[i].intent.goal_floor = self.unrest.sighting_floor;
                h.next = now + 0.26 + (i % 5) as f32 * 0.031;
            }
            self.people[i].swing = h
                .release
                .map_or(0., |start| 1. - smooth((now - start - 0.035) / 0.25));
        }
        self.people[i].hunter = Some(h);
    }
}

#[cfg(test)]
mod heist_tests {
    use super::*;
    use crate::{data::bearing, navigation::Solid};
    use glam::vec2;

    fn aisle() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        g.set.present.fill(false);
        g.set.present[8] = true;
        g.camera.p = vec2(0., 5.6);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        g.cut_camera();
        g.people[8].pos = vec2(0., -2.);
        g.people[8].next = 30.;
        g
    }

    fn ticks(g: &mut Game, n: usize) {
        for _ in 0..n {
            g.tick();
        }
    }

    #[test]
    fn crouch_loses_a_midrange_watcher_and_ducks_below_cover() {
        let mut g = aisle();
        assert!(g.sight_of_player(8));
        g.input.crouch = true;
        ticks(&mut g, 20);
        assert!(!g.sight_of_player(8));
        g.people[8].pos = vec2(0., 2.);
        assert!(g.sight_of_player(8));
        g.hotel.solids.push(Solid::base(0., 5., 2., 1.06, 0.12));
        g.replan();
        assert!(!g.sight_of_player(8));
        g.input.crouch = false;
        ticks(&mut g, 22);
        assert!(g.sight_of_player(8));
    }

    #[test]
    fn a_throw_turns_a_watcher_then_draws_them_to_the_first_contact() {
        let mut g = aisle();
        g.people[8].pos = vec2(2.5, 2.);
        g.camera.pitch = -0.36;
        g.cut_camera();
        g.rule("holdHere('Pearl',[oval('glass#2266BB',[0,.12,0],[.24,.24,.24])],{mass:.55,collider:'sphere'})",0).unwrap();
        ticks(&mut g, 20);
        let cursor = g.world.impact_serial();
        let start = g.people[8].pos;
        assert!(g.throw_carried());
        g.tick();
        assert!(g.people[8].route.is_empty());
        for _ in 0..90 {
            g.tick();
            if g.world.impact_serial() != cursor {
                break;
            }
        }
        let hit = g.world.impacts_since(cursor).next().unwrap();
        let p = &g.people[8];
        assert!(p.activity.contains("clatter"), "{}", p.activity);
        assert!(p.route.first().unwrap().distance(hit.pos.xz()) < 1.7);
        ticks(&mut g, 18);
        assert!(g.people[8].pos.distance(start) < 0.04);
        assert!(g.people[8].look_at.distance(hit.pos) < 0.1);
        ticks(&mut g, 180);
        assert!(g.people[8].pos.distance(hit.pos.xz()) < start.distance(hit.pos.xz()) - 0.5);
        ticks(&mut g, 375);
        assert!(!g.people[8].activity.contains("clatter"));
    }

    #[test]
    fn a_stock_hotel_gift_draws_attention_only_when_thrown() {
        for throw in [false, true] {
            let mut g = aisle();
            g.people[8].pos = vec2(2.5, 2.);
            g.rule("create('gift',0,4.2)", 0).unwrap();
            ticks(&mut g, 60);
            let target = g
                .world
                .bodies
                .iter()
                .find(|b| !b.persistent && b.prop.asset == "gift")
                .unwrap()
                .center();
            let delta = target - xz(g.camera.p, g.camera.eye);
            g.camera.pitch = (delta.y / delta.length()).asin();
            g.camera.yaw = bearing(-delta.xz());
            g.cut_camera();
            assert!(g.toggle_grip() && g.carrying());
            g.camera.pitch = -0.35;
            g.cut_camera();
            ticks(&mut g, 45);
            if throw {
                assert!(g.throw_carried());
            } else {
                assert!(g.toggle_grip());
            }
            ticks(&mut g, 85);
            assert_eq!(!g.unrest.searches.is_empty(), throw);
        }
    }

    #[test]
    fn only_a_standing_stride_reaches_the_watcher() {
        for crouch in [false, true] {
            let mut g = aisle();
            g.people[8].pos = vec2(2.4, 4.3);
            g.input.crouch = crouch;
            ticks(&mut g, 22);
            g.input.forward = 1.;
            let mut heard = false;
            let mut stepped = false;
            for _ in 0..58 {
                g.tick();
                stepped |= g.body.tread.is_some();
                heard |= g.hears_step(8);
            }
            assert!(stepped);
            assert_eq!(heard, !crouch);
        }
    }

    #[test]
    fn breaking_sight_during_the_vault_warning_cancels_escalation() {
        let mut g = aisle();
        g.people[8].pos = vec2(0., 1.);
        g.people[8].yaw = 0.;
        assert!(g.distract_watchers(xz(vec2(0., 5.), 1.2), 0., Noise::Vault));
        ticks(&mut g, 47);
        assert!(g.unrest.looks(8, g.time()) && !g.hunted());
        g.camera.p = vec2(0., -14.);
        ticks(&mut g, 65);
        assert!(!g.hunted() && !g.unrest.looks(8, g.time()));
        g.camera.p = vec2(0., 5.6);
        ticks(&mut g, 65);
        assert!(g.hunted());
    }

    #[test]
    fn pursuit_opens_with_a_visible_and_audible_pause() {
        let mut g = aisle();
        let at = g.people[8].pos;
        let before = g.sound_serial();
        g.blood(HUNT);
        ticks(&mut g, 24);
        assert!(g.people[8].pos.distance(at) < 0.04);
        assert!(g.people[8].attention > 0.7);
        assert!(
            g.sounds_since(before)
                .any(|e| e.kind == SoundKind::Bell && e.pitch < 1.)
        );
        ticks(&mut g, 60);
        assert!(g.people[8].pos.distance(at) > 0.3);
    }

    #[test]
    fn loft_breach_draws_projections_and_waking_releases_the_kick_cue() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 7).unwrap();
        g.enter_dream().unwrap();
        let world = g.set.memory.unwrap();
        let lead = &world.layout.as_ref().unwrap().leads[0];
        g.camera.p = lead.at + Vec2::Y * 1.1;
        g.camera.yaw = 0.;
        g.camera.pitch = -0.38;
        let first = g.sound_serial();
        g.spot_vault();
        g.spot_vault();
        assert_eq!(g.sounds_since(first).count(), 1);
        assert!(!g.opened.contains(lead.id));
        assert!(g.use_fixture() && g.opened.contains(lead.id));
        let panel = world.panel().unwrap();
        let floor = g.safe_floor();
        let at = g.vault_approach().unwrap();
        g.feet = floor;
        g.camera.eye = floor + 1.63;
        g.camera.p = at;
        g.camera.yaw = bearing(at - panel);
        g.camera.pitch = -0.3;
        let before = g.sound_serial();
        g.spot_vault();
        g.spot_vault();
        assert_eq!(
            g.sounds_since(before)
                .filter(|e| e.kind == SoundKind::Bell)
                .count(),
            1
        );
        assert!(!g.safe_discovered);
        let from = at + Vec2::Y * 1.6;
        assert!(g.nav.floor_clear(from, floor));
        g.people[8].pos = from;
        g.people[8].floor = floor;
        let before = g.sound_serial();
        assert!(g.use_fixture() && g.safe_opened);
        assert!(g.pressure_hint().is_some_and(|s| s.contains("vault")));
        let flux = &g.construction.flux;
        assert!(flux.optics(g.ui_tick() + 14, false).state[0] > 0.9);
        assert_eq!(flux.optics(g.ui_tick() + 120, false).state[0], 0.);
        assert!(
            g.sounds_since(before)
                .any(|e| e.kind == SoundKind::Metal && e.pitch < 0.8)
        );
        assert!(
            g.sounds_since(before)
                .any(|e| e.kind == SoundKind::Bell && e.pitch < 1.)
        );
        assert!(g.people[8].activity.contains("vault"));
        assert!(g.people[8].route.first().unwrap().distance(world.mark()) < 2.);
        assert_eq!(g.people[8].intent.goal_floor, floor);
        ticks(&mut g, 16);
        assert!(g.people[8].look_at.xz().distance(world.mark()) < 0.1);
        g.camera.p = world.mark() + Vec2::Y * 1.45;
        g.camera.yaw = 0.;
        assert!(g.use_fixture() && g.remembered());
        g.wake().unwrap();
        assert!(!g.remembered() && !g.safe_opened);
        assert!(!g.people[8].activity.contains("vault"));
    }
}
