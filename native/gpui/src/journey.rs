//! A visit owns one physical scene. The active visit carries the contract
//! and a shelf of suspended Games. Suspended games own no shelf themselves.
//! World time, simulated bodies, residents and the player's pose all pause.
use crate::{
    data::{Gesture, JOBS, NAMES, area, bearing, heading, place, xz},
    game::{Game, Mode},
    geometry::{Batch, Paint, at},
    navigation::Routes,
    stage::LightPoint,
    wardrobe::CAST,
};
use anyhow::{Result, ensure};
use dream_layers::{
    Book, Change, Contract, Depth, Framing, Hold, Method, Outcome, Perception, Room, Shoot, Shot,
    Visit,
};
use glam::{Vec2, Vec3, vec2, vec3};
use std::sync::LazyLock;

pub static SCRIPT: LazyLock<Book> = LazyLock::new(Book::standard);
pub fn slot(name: &str) -> usize {
    NAMES
        .iter()
        .position(|s| s.eq_ignore_ascii_case(name))
        .expect("cast member in scene book")
}
pub struct Journey {
    pub contract: Contract,
    saved: [Option<Box<Game>>; 3],
}
impl Journey {
    fn new() -> Self {
        Self {
            contract: Contract::new(&SCRIPT),
            saved: Default::default(),
        }
    }
}

pub struct Set {
    pub depth: Depth,
    pub memory: Option<&'static crate::memory::World>,
    pub present: [bool; CAST],
    stops: [usize; CAST],
    pub mirror: Option<f32>,
    pub lamp: bool,
    pub drawer: bool,
    pub film: crate::photograph::Film,
    pub shoot: Option<Shoot>,
    pub countdown_started: bool,
    pub stepped_aside: [bool; CAST],
    pub exposure: Option<Box<crate::photograph::Exposure>>,
    pub closing: Option<(f32, Framing)>,
    train_warned: u8,
    busy_warned: bool,
    prompt: Option<Shot>,
    retry: f32,
    obstruction: Option<&'static str>,
    stalled_since: f32,
    closest: f32,
    invite_after: f32,
    pub transition: f32,
    pub transition_from: Option<u32>,
    pub returning: bool,
    pub departure: f32,
}
impl Set {
    pub fn new(depth: Depth) -> Self {
        let present = std::array::from_fn(|id| match SCRIPT.room(depth) {
            None => true,
            Some(room) if id < 8 => room.resident(NAMES[id]).is_some(),
            Some(_) => id < if depth == Depth::Archive { 10 } else { 13 },
        });
        Self {
            depth,
            memory: None,
            present,
            stops: [0; CAST],
            mirror: None,
            lamp: false,
            drawer: false,
            film: Default::default(),
            shoot: None,
            countdown_started: false,
            stepped_aside: [false; CAST],
            exposure: None,
            closing: None,
            train_warned: 0,
            busy_warned: false,
            prompt: None,
            retry: 0.,
            obstruction: None,
            stalled_since: 0.,
            closest: f32::INFINITY,
            invite_after: 0.,
            transition: -1.,
            transition_from: None,
            returning: false,
            departure: 0.,
        }
    }
    pub fn room(&self) -> Option<&'static Room> {
        self.memory
            .map(|w| &w.room)
            .or_else(|| SCRIPT.room(self.depth))
    }
    fn place_floor(&self, id: &str) -> f32 {
        self.memory.map_or(0., |world| world.place_floor(id))
    }
    pub fn spawn(&self, id: usize, nav: &Routes) -> Option<(Vec2, &'static str, f32, f32)> {
        let room = self.room()?;
        if !self.present[id] {
            return Some((vec2(-96., -96.), "", f32::INFINITY, 0.));
        }
        if id < 8 {
            let part = room.resident(NAMES[id]).unwrap();
            let p = Vec2::from_array(room.places[&part.stops[0]].at);
            let floor = self.place_floor(&part.stops[0]);
            let p = if floor > 0. || nav.clear(p) {
                p
            } else {
                nav.nearest(p)
            };
            return Some((p, part.role.as_str(), part.dwell, floor));
        }
        let stops: &[&str] = if self.memory.is_some() {
            &crate::memory::WATCHERS
        } else if self.depth == Depth::Archive {
            &["sink", "window"]
        } else {
            &["gate", "post", "far", "waiting", "bench"]
        };
        let name = stops[id - 8];
        let floor = self.place_floor(name);
        let p = Vec2::from_array(room.places[name].at);
        Some((
            if floor > 0. { p } else { nav.nearest(p) },
            "Waiting",
            3. + 1.7 * (id - 8) as f32,
            floor,
        ))
    }
    pub fn working(&self, id: usize) -> bool {
        self.shoot.as_ref().is_some_and(|s| {
            id == slot(&SCRIPT.subject)
                || id == slot(&SCRIPT.keeper)
                || (s.marks.helper.is_some() && id == slot(&SCRIPT.helper))
        }) || (self.closing.is_some()
            && (id == slot(&SCRIPT.subject) || id == slot(&SCRIPT.keeper)))
    }
}

impl Game {
    pub fn can_confide(&self, i: usize) -> bool {
        self.set.depth == Depth::Archive && i == slot(&SCRIPT.keeper)
            || self.confidence(i).is_some()
    }
    pub fn can_photograph(&self, i: usize) -> bool {
        self.set.depth == Depth::Platform && i == slot(&SCRIPT.helper)
    }
    pub fn title(&self) -> &str {
        if self.sandbox {
            "Sandbox"
        } else if self.frame.is_some() {
            &SCRIPT.title
        } else {
            &self.dream.mission().title
        }
    }
    pub fn avoids_portrait(&self, id: usize) -> bool {
        self.contract().is_some_and(|c| c.idea().is_none()) && id == slot(&SCRIPT.subject)
    }
    pub fn select_sandbox(&mut self) {
        assert_eq!(self.set.depth, Depth::Hotel);
        self.sandbox = true;
        self.frame = None;
        self.r.deadline = 86400 * 30;
        self.dives.loadout = crate::mastery::Loadout::staged(2);
        self.latest = "Free dream — no timer, no pursuit, no story progression.".into();
        self.say(
            "Sandbox   /   The Grand Ballroom\nPress Tab to shape the dream, G for Graphics & Anamorphic Lens, F to dive into any guest’s dream.",
            8.,
        );
        self.record("Contract", "Sandbox");
    }
    pub fn select_planting(&mut self) {
        assert_eq!(self.set.depth, Depth::Hotel);
        self.frame = Some(Box::new(Journey::new()));
        self.r.deadline = 86400 * 30;
        self.latest = "The photographer asks the couple to sit for a portrait.".into();
        self.say(&SCRIPT.introduction, 10.);
        self.record("Contract", &SCRIPT.title);
    }
    pub fn contract(&self) -> Option<&Contract> {
        self.frame.as_ref().map(|j| &j.contract)
    }
    pub fn visit(&self) -> Option<Visit> {
        self.contract().map(Contract::visit)
    }
    pub fn role(&self, id: usize) -> &str {
        self.set
            .room()
            .and_then(|room| room.resident(NAMES[id]))
            .map_or(JOBS[id], |p| p.role.as_str())
    }
    pub fn goal(&self) -> &str {
        if let Some(world) = self.set.memory {
            return if self.remembered() {
                &world.room.leave
            } else {
                &world.room.objective
            };
        }
        if self.sandbox {
            return "Free dream";
        }
        if let Some(c) = self.contract() {
            c.goal(&SCRIPT)
        } else {
            &self.dream.mission().question
        }
    }
    pub fn location(&self, name: &str) -> Option<Vec2> {
        if let Some(room) = self.set.room() {
            room.places
                .get(&name.to_lowercase())
                .map(|p| Vec2::from_array(p.at))
        } else {
            place(name)
        }
    }
    pub fn area_label(&self, p: Vec2) -> &'static str {
        let Some(room) = self.set.room() else {
            return area(p);
        };
        let dist = |q: &dream_layers::Place| p.distance_squared(Vec2::from_array(q.at));
        room.places
            .iter()
            .min_by(|(_, a), (_, b)| dist(a).total_cmp(&dist(b)))
            .unwrap()
            .0
    }
    pub fn next_host(&self) -> Option<usize> {
        if self.can_dive() {
            return self.focus().filter(|&i| self.can_enter_memory(i).is_ok());
        }
        let c = self.contract()?;
        if self.set.depth as usize >= self.dives.limit() {
            return None;
        }
        if c.idea().is_some() || (self.set.depth == Depth::Platform && c.memory().is_some()) {
            return None;
        }
        SCRIPT.next(self.set.depth).map(|r| slot(&r.host))
    }
    pub fn enter_dream(&mut self) -> Result<()> {
        ensure!(self.excursion.is_none(), "Return to the room first.");
        if self.can_dive() {
            return self.enter_memory();
        }
        ensure!(
            self.ready_to_start(),
            "Equip Sustained or Deep before entering In the Frame."
        );
        let who = self
            .next_host()
            .ok_or_else(|| anyhow::anyhow!("There’s no deeper memory here."))?;
        ensure!(
            self.focus() == Some(who),
            "Get close to {} and face them.",
            NAMES[who]
        );
        ensure!(
            !self.people[who].frozen(),
            "{} is frozen in stasis. Thaw them first.",
            NAMES[who]
        );
        ensure!(
            self.can_talk(who),
            "Get close to {} and face them.",
            NAMES[who]
        );
        ensure!(
            self.r.outcome == 0 && self.mode == Mode::Play && !self.hunted(),
            "Lose the crowd first."
        );
        let mut next = self.contract().unwrap().clone();
        ensure!(next.enter(&SCRIPT, NAMES[who]), "That memory is closed.");
        self.switch(next)
    }
    pub fn wake(&mut self) -> Result<()> {
        ensure!(
            self.r.outcome == 0 && self.mode == Mode::Play && self.set.closing.is_none(),
            "Wait for the current scene to finish."
        );
        if self.set.memory.is_some() {
            return self.leave_memory(false);
        }
        let mut next = self
            .contract()
            .ok_or_else(|| anyhow::anyhow!("You're awake."))?
            .clone();
        ensure!(next.wake(), "There’s no shallower layer here.");
        self.switch(next)
    }
    // Transfer the live window and journal, never ownership of the
    // outgoing physics, edit queue, input state, or conversation waits.
    pub(crate) fn transfer(&mut self, incoming: &mut Box<Game>, returning: bool) {
        // Beliefs and discovered evidence follow the visitor, while a tell
        // in progress belongs to the suspended scene's own dialogue.
        self.mind.discovered.extend(self.opened.iter().cloned());
        incoming.mind = std::mem::take(&mut self.mind);
        for line in &incoming.mind.testimony {
            if !incoming.notes.contains(line) {
                incoming.notes.push(line.clone());
            }
        }
        incoming.journal = self.journal.take();
        if let Some(j) = &mut incoming.journal {
            j.enter_scene(incoming.set.memory.map(|w| w.owner));
        }
        incoming.save_issue = self.save_issue;
        incoming.automatic = self.automatic;
        incoming.steady = self.steady;
        incoming.requests.clear();
        incoming.dialogue.forget_waits();
        incoming.started = true;
        incoming.mode(Mode::Play);
        incoming.cut_camera();
        incoming.set.transition = incoming.ui_time() + 0.85;
        incoming.set.transition_from = Some(self.scene_id() as u32);
        incoming.set.returning = returning;
        self.mode(Mode::Play);
        self.release_grip();
        std::mem::swap(self, incoming.as_mut());
    }
    fn switch(&mut self, next: Contract) -> Result<()> {
        let depth = next.depth();
        let leaving = self.set.depth;
        let idx = depth as usize;
        ensure!(
            idx <= self.dives.limit() || idx < leaving as usize,
            "This sedative cannot hold another layer."
        );
        let mut incoming = if let Some(g) = self.frame.as_mut().unwrap().saved[idx].take() {
            g
        } else {
            Box::new(Self::load(self.dream.seed, depth, Some(&self.world))?)
        };
        let mut trip = self.frame.take().unwrap();
        trip.contract = next;
        self.record("Threshold", &format!("{leaving:?} → {depth:?}"));
        incoming.dives.loadout = self.dives.loadout;
        self.transfer(&mut incoming, idx < leaving as usize);
        if depth == Depth::Hotel && trip.contract.idea().is_some() {
            self.set.invite_after = self.time() + 1.95;
        }
        trip.saved[leaving as usize] = Some(incoming);
        self.frame = Some(trip);
        let line = match depth {
            Depth::Hotel if self.contract().unwrap().idea().is_some() => {
                "Mira looks for the photographer.".into()
            }
            Depth::Platform if self.contract().unwrap().memory().is_some() => {
                "Get them both in the picture. Try the timer, the mirror or the porter’s bell."
                    .into()
            }
            Depth::Hotel => SCRIPT.introduction.clone(),
            _ => self.set.room().unwrap().introduction.clone(),
        };
        self.record("Arrival", &line);
        self.say(line, 8.);
        Ok(())
    }

    pub fn routine(&mut self, id: usize) {
        let Some(room) = self.set.room() else {
            return;
        };
        let now = self.time();
        if id < 8 && self.people[id].observation.is_some() {
            self.think(id);
        }
        if !self.people[id].route.is_empty() {
            self.people[id].next = now + 1.5;
            return;
        }
        self.set.stops[id] += 1;
        let (mark, wait) = if id < 8 {
            let r = room.resident(NAMES[id]).unwrap();
            (
                r.stops[self.set.stops[id] % r.stops.len()].as_str(),
                r.dwell,
            )
        } else {
            let places: &[&str] = if self.set.memory.is_some() {
                &crate::memory::WATCHERS
            } else if self.set.depth == Depth::Archive {
                &["sink", "window", "lens", "flowers"]
            } else {
                &["bench", "gate", "far", "ticket", "post", "exit"]
            };
            (
                places[(self.set.stops[id] + id) % places.len()],
                7. + id as f32 * 0.37,
            )
        };
        let p = Vec2::from_array(room.places[mark].at);
        let action = match mark {
            "shutter" => "Checking focus",
            "bell" => "Waiting for luggage",
            "cabinet" => "Looking for a negative",
            "clock" => "Checking the departure",
            "bench" => "Resting",
            "bags" => "Checking a ticket",
            "lens" | "sink" => "Rinsing prints",
            "light" => "Checking the safelight",
            "flowers" => "Tending the flowers",
            _ => "Walking",
        };
        if !self.go_3d(
            id,
            xz(p, self.set.place_floor(mark)),
            action,
            wait + now.min(1.),
        ) {
            self.people[id].next = now + 2.;
        }
    }

    pub fn station_label(&self) -> Option<String> {
        if self.set.depth != Depth::Platform {
            return None;
        }
        Some(match self.contract()?.platform_seconds() {
            None => "Train held".into(),
            Some(n) => format!("Train   {:02}:{:02}", n / 60, n % 60),
        })
    }
    pub fn layer_view(&self, b: &mut Batch, points: &mut Vec<LightPoint>) {
        if let Some(world) = self.set.memory {
            self.memory_view(world, b);
            // Show the clue from across the room. Fade its halo before
            // approaching so it never obscures the actual object.
            if !self.remembered() {
                let distance = xz(self.camera.p, self.feet).distance(world.mark_3d());
                let glow = ((distance - 1.8) / 3.5).clamp(0., 1.);
                if glow > 0. {
                    let [r, g, b, _] = crate::geometry::rgb(world.accent);
                    let hue = vec3(r, g, b);
                    let p = world.mark_3d() + Vec3::Y * 1.36;
                    points.push(LightPoint::new(p, (hue + 0.13) * glow * 0.69, 1.22));
                    points.push(LightPoint::new(p, vec3(0.69, 0.57, 0.41) * glow, 0.24));
                }
            }
            return;
        }
        if self.has_strongbox() {
            // Level 2 (The Glass Negative): brass-bound darkroom strongbox
            // sealing the Suite 302 receipt until cracked with a dream power.
            let suite = crate::geometry::at(vec3(23.395, 0., -1.75), -1.37);
            let steel = crate::geometry::Paint::new(0x1c212b, 0.36, 0.85, 0., 0.);
            let brass = crate::geometry::Paint::new(0xdca859, 0.22, 0.88, 0.08, 0.);
            let box_part = |b: &mut Batch, m: glam::Mat4, pos: Vec3, scale: Vec3, paint| {
                b.put(
                    crate::geometry::Shape::Block,
                    m * crate::geometry::transform(pos, scale, glam::Quat::IDENTITY),
                    paint,
                );
            };
            box_part(
                b,
                suite,
                vec3(0., 0.13, -0.18),
                vec3(0.50, 0.26, 0.04),
                steel,
            );
            box_part(
                b,
                suite,
                vec3(0., 0.13, 0.18),
                vec3(0.50, 0.26, 0.04),
                steel,
            );
            box_part(
                b,
                suite,
                vec3(-0.23, 0.13, 0.),
                vec3(0.04, 0.26, 0.40),
                steel,
            );
            box_part(
                b,
                suite,
                vec3(0.23, 0.13, 0.),
                vec3(0.04, 0.26, 0.40),
                steel,
            );
            box_part(
                b,
                suite,
                vec3(0., 0.24, 0.205),
                vec3(0.11, 0.07, 0.025),
                brass,
            );
            let lid_rot = if self.safe_opened { -1.85 } else { 0. };
            let lid_m = suite
                * glam::Mat4::from_translation(vec3(0., 0.26, -0.18))
                * glam::Mat4::from_rotation_x(lid_rot);
            box_part(
                b,
                lid_m,
                vec3(0., 0.022, 0.18),
                vec3(0.52, 0.044, 0.40),
                steel,
            );
            box_part(
                b,
                lid_m,
                vec3(0., 0.046, 0.18),
                vec3(0.54, 0.018, 0.04),
                brass,
            );
            if !self.safe_opened {
                points.push(LightPoint::new(
                    vec3(23.395, 0.34, -1.75),
                    vec3(0.95, 0.72, 0.36) * 0.85,
                    0.22,
                ));
            }
        }
        let light = |p, c| LightPoint::new(p, c, 0.75);
        match self.set.depth {
            Depth::Platform => {
                // As the doors close, the clock and the actual carriage share
                // one authoritative departure event.
                let travel = self.set.departure.powi(2) * 1.16;
                let pitch = dream_scenery::form("train", 0)
                    .expect("platform carriage")
                    .depth;
                for n in 0..3 {
                    let z = -3.08 + travel - n as f32 * pitch;
                    if z > 55. {
                        continue;
                    }
                    let p = self
                        .hotel
                        .footprint_site()
                        .train_at(z)
                        .expect("station track");
                    b.asset("train", u32::from(n != 0), at(p, 0.));
                }
                if !self.mood.dark {
                    let c = if self.contract().unwrap().platform_seconds().is_none() {
                        vec3(0.85, 0.25, 0.04)
                    } else {
                        vec3(0.06, 0.65, 0.32)
                    };
                    points.push(light(vec3(1.87, 3.45, -12.52), c));
                }
            }
            Depth::Archive if self.set.lamp && !self.mood.dark => {
                let p = xz(self.location("lamp").unwrap(), 1.71);
                let lamp = Paint::new(0xff4226, 0.31, 0.08, 5., 4.);
                b.oval(p, vec3(0.14, 0.11, 0.14), lamp);
                points.push(LightPoint::new(p, vec3(1.8, 0.09, 0.035), 2.18));
                let q = xz(self.location("negative").unwrap(), 1.05);
                points.push(LightPoint::new(q, vec3(1.26, 0.055, 0.024), 1.15));
            }
            Depth::Hotel if self.set.shoot.is_some() || self.set.closing.is_some() => {
                let center = self
                    .set
                    .shoot
                    .as_ref()
                    .map(|s| s.marks)
                    .or_else(|| self.set.closing.map(|(_, m)| m))
                    .unwrap();
                let p = center.camera;
                let dir =
                    (Vec2::from(center.subject) + Vec2::from(center.keeper)) * 0.5 - Vec2::from(p);
                b.asset("camera", 0, at(xz(p.into(), 0.), bearing(dir)));
            }
            _ => {}
        }
    }
}

// Match the optical axis and lens centre in Exposure::develop. The tripod
// mark itself is inside the camera housing.
fn portrait_axis(marks: Framing) -> Vec2 {
    let lens = Vec2::from(marks.camera);
    let first = Vec2::from(marks.subject);
    let other = Vec2::from(marks.mirror.unwrap_or(marks.keeper));
    ((first - lens).normalize() + (other - lens).normalize()).normalize()
}

fn portrait_lens(marks: Framing) -> Vec3 {
    xz(Vec2::from(marks.camera) + portrait_axis(marks) * 0.31, 1.54)
}

fn shot_front(marks: Framing, p: Vec2, pad: f32) -> bool {
    let lens = Vec2::from(marks.camera);
    let first = Vec2::from(marks.subject);
    let towards = portrait_axis(marks);
    let right = towards.perp();
    let distance = (first - lens).dot(towards);
    let z = (p - lens).dot(towards);
    let away = (p - lens).dot(right).abs();
    let slope = if marks.mirror.is_some() { 0.44 } else { 0.28 };
    z > -0.21 - pad && z < distance + 0.45 + pad && away < 0.51 + pad + z.max(0.) * slope
}

impl Game {
    /// Decorative parts of the object being inspected may extend past its
    /// interaction point. Everything else, including an Architect wall, blocks it.
    fn clear_of_props(&self, a: Vec3, b: Vec3) -> bool {
        self.nav.direct(a, b)
            && self.world.clear_ray(a, b)
            && self.nav.solids.iter().all(|s| {
                !s.crosses(a, b)
                    || (s.size.x.max(s.size.z) < 1.85 && (s.crosses(a, a) || s.crosses(b, b)))
            })
    }
    fn sight(&self, a: Vec3, b: Vec3) -> bool {
        self.clear_of_props(a, b) && self.fleet.clear_ray(a, b, None)
    }
    pub fn fixture(&self) -> Option<(&'static str, &'static str)> {
        if self.r.outcome != 0 || self.mode != Mode::Play {
            return None;
        }
        let view = -heading(self.camera.yaw);
        let eye = xz(self.camera.p, self.camera.eye);
        let mut nearest = None;
        let mut score = 3.6;
        // A guest centred in the view gets conversation priority, except when
        // looking down at the object in their hands or on the work surface.
        if self.camera.pitch > -0.25
            && let Some(i) = self.focus().filter(|i| self.can_talk(*i))
        {
            let d = self.people[i].pos - self.camera.p;
            score = d.length() + 7. * (1. - d.normalize_or_zero().dot(view));
        }
        if self.set.depth == Depth::Hotel
            && self.mood.environment.mezzanine
            && self.feet < 2.2
            && self.excursion.is_none()
        {
            let p = crate::mezzanine::MOUTH;
            let d = p - self.camera.p;
            let aim = d.normalize_or_zero().dot(view);
            if d.length() < 2.65
                && (aim > 0.58 || d.length() < 0.55)
                && d.length() + 2.7 * (1. - aim) < score
                && self.sight(eye, xz(p, 1.32))
            {
                return Some(("mezzanine", "Climb the red stair"));
            }
        }
        if self.frame.is_none() && self.set.memory.is_none() {
            return self.trace(score);
        }
        let room = self.set.room()?;
        for (id, place) in &room.places {
            let floor = self.set.place_floor(id);
            if place.label.is_empty() || (self.feet - floor).abs() >= 2.2 {
                continue;
            }
            let p = Vec2::from_array(place.at);
            let d = p - self.camera.p;
            let aim = d.normalize_or_zero().dot(view);
            let value = d.length() + 4.3 * (1. - aim);
            if d.length() >= 2.65 || aim <= 0.68 || value >= score {
                continue;
            }
            // Looking in the open drawer and witnessing the reveal from
            // across the room must agree about the print in Ada's hands.
            let visible = match id.as_str() {
                "cabinet" if self.set.drawer => self.sees_clue(slot(&SCRIPT.keeper)),
                _ => self.sight(eye, xz(p, floor + 1.32)),
            };
            if visible {
                let label = match id.as_str() {
                    "lamp" if self.set.lamp => "Switch off the safelight",
                    "cabinet" if self.set.drawer => "See the hidden photograph",
                    "memory" if self.has_sealed_safe() => "Subconscious safe (locked)",
                    _ => place.label.as_str(),
                };
                nearest = Some((id.as_str(), label));
                score = value;
            }
        }
        nearest
    }
    pub fn use_fixture(&mut self) -> bool {
        if self.use_mechanism() {
            return true;
        }
        let Some((id, label)) = self.fixture() else {
            return false;
        };
        self.record("Interaction", label);
        if id == "mezzanine" {
            if let Err(err) = self.rule("roam('mezzanine')", 0) {
                self.say(err.to_string(), 2.);
            }
            return true;
        }
        if let Some(world) = self.set.memory {
            self.read_memory(world);
            return true;
        }
        if self.frame.is_none() {
            return self.inspect(id);
        }
        let place = &self.set.room().unwrap().places[id];
        let mut text = place.note.clone();
        let mut perception = None;
        match (self.set.depth, id) {
            (Depth::Archive, "lamp") => {
                self.set.lamp = !self.set.lamp;
                let at = xz(self.location("lamp").unwrap_or(self.camera.p), 1.45);
                self.story_sound(
                    crate::sound::SoundKind::Click,
                    at,
                    10.,
                    0.75,
                    if self.set.lamp { 1.12 } else { 0.88 },
                );
                if !self.set.lamp {
                    text = "The safelight goes dark.".into();
                } else if self.mood.dark {
                    text = "The switch clicks. The power is out.".into();
                }
            }
            (Depth::Archive, "negative") => {
                let on = self.set.lamp && !self.mood.dark;
                perception = Some(Perception::Negative { light_on: on });
                if on {
                    text = "In the window’s reflection, a woman at the camera.".into();
                }
            }
            (Depth::Archive, "sheet") => perception = Some(Perception::ContactSheet),
            (Depth::Archive, "caption") => perception = Some(Perception::Inscription),
            (Depth::Archive, "cabinet") if self.set.drawer && !self.mood.dark => {
                perception = Some(Perception::HiddenPicture {
                    saw_keeper_reveal: true,
                });
                text = "Ada slides a self-portrait out of a stack of family photos.".into();
            }
            (Depth::Platform, "camera" | "window" | "bell") => {
                let method = match id {
                    "window" => Method::Reflection,
                    "bell" => Method::StandIn,
                    _ => Method::Timer,
                };
                text = self
                    .request_picture(method)
                    .unwrap_or_else(|e| e.to_string());
            }
            _ => {}
        }
        // Examining the glass plate in the dark is only a hint to switch on
        // the safelight; do not mark "negative" opened until it develops.
        let record_note = matches!(
            perception,
            Some(p) if !matches!(p, Perception::Negative { light_on: false })
        );
        if record_note && !self.opened.contains(id) {
            self.evidence(id, text.clone());
        } else {
            self.say(text, 5.);
        }
        if let Some(p) = perception {
            self.perceive(p);
        }
        true
    }
    pub fn perceive(&mut self, p: Perception) -> bool {
        let Some(trip) = self.frame.as_mut() else {
            return false;
        };
        let c = &mut trip.contract;
        let change = c.perceive(c.visit(), p);
        if let Change::Recalled(route) = change {
            self.evidence("memory", SCRIPT.memory.clone());
            self.record("Memory", &format!("{route:?}"));
            self.say(format!("{}\nR   Wake into Mira’s dream", SCRIPT.memory), 8.);
            return true;
        }
        change == Change::Clue
    }

    pub(crate) fn picture_cast(&self, method: Method) -> Result<()> {
        for who in [&SCRIPT.subject, &SCRIPT.keeper]
            .into_iter()
            .chain((method == Method::StandIn).then_some(&SCRIPT.helper))
        {
            let id = slot(who);
            ensure!(
                self.alive(id),
                "{who} cannot join the picture. Revive them or try another way."
            );
            ensure!(
                !self.people[id].frozen(),
                "{who} is frozen in stasis and cannot join the picture."
            );
        }
        Ok(())
    }
    pub fn request_picture(&mut self, method: Method) -> Result<String> {
        ensure!(
            self.set.depth == Depth::Platform,
            "The platform camera is elsewhere."
        );
        ensure!(
            !self.mood.fire && !self.hunted(),
            "Wait for calm before taking the photograph."
        );
        ensure!(
            self.contract().unwrap().idea().is_none(),
            "Mira already has the picture."
        );
        ensure!(
            self.set.shoot.as_ref().is_none_or(|s| s.method != method),
            "The picture is already being set up."
        );
        self.picture_cast(method)?;
        let marks = Framing::platform(&SCRIPT, method);
        if self.set.mirror != marks.mirror_yaw(marks.keeper) {
            self.set.mirror = marks.mirror_yaw(marks.keeper);
            self.rebuild();
        }
        let text = match method {
            Method::Timer => "Ada sets the timer and steps into the frame.",
            Method::Reflection => "The mirror turns toward Ada and the lens.",
            Method::StandIn => "The bell rings. Omar hurries to the camera.",
        };
        self.stage_picture(method, marks);
        self.record("Photograph", text);
        self.signal(text);
        Ok(text.into())
    }
    fn stage_picture(&mut self, method: Method, marks: Framing) {
        self.set.stepped_aside.fill(false);
        self.set.shoot = Some(Shoot::start(method, marks));
        self.set.countdown_started = false;
        self.set.prompt = None;
        self.set.retry = 0.;
        self.set.obstruction = None;
        self.set.stalled_since = self.time();
        self.set.closest = f32::INFINITY;
    }
    /// Pick a meeting place visible from both sides, including when an
    /// edit has put two nearby people on opposite sides of a partition.
    fn reunion(&self, a: usize, b: usize) -> Option<(Vec2, Vec2)> {
        let (pa, pb) = (self.people[a].pos, self.people[b].pos);
        let approach = |id: usize, center: Vec2| {
            let near = center + (self.people[id].pos - center).normalize_or_zero() * 1.32;
            self.landing_where(id, near, 3.25, |q| {
                (1.05..=2.96).contains(&q.distance(center))
                    && self.sight(xz(q, 1.52), xz(center, 1.52))
            })
        };
        if let Some(q) = approach(a, pb) {
            return Some((q, pb));
        }
        if let Some(q) = approach(b, pa) {
            return Some((pa, q));
        }
        // Neither can be approached in place. Try a third, open area.
        let f = self.free_frame()?;
        Some((f.subject.into(), f.keeper.into()))
    }
    fn album_tick(&mut self) {
        if self.contract().unwrap().idea().is_none()
            || self.set.shoot.is_some()
            || self.set.closing.is_some()
            || self.time() < self.set.invite_after
            || self.mood.fire
            || self.hunted()
        {
            return;
        }
        let a = slot(&SCRIPT.subject);
        let b = slot(&SCRIPT.keeper);
        if !self.alive(a)
            || !self.alive(b)
            || self.people[a].frozen()
            || self.people[b].frozen()
            || self.at_chat(a)
            || self.at_chat(b)
        {
            return;
        }
        if self.director.live() && self.director.owns(a) {
            if !self.set.busy_warned {
                self.set.busy_warned = true;
                self.say(
                    "Mira is still on the floor. Stay close until the gathering finishes.",
                    5.,
                );
            }
            return;
        }
        self.set.busy_warned = false;
        self.stop_show("Time for a last photograph");
        let delta = self.people[b].pos - self.people[a].pos;
        if delta.length() > 3.35
            || !self.sight(
                self.people[a].sight_point(1.52),
                self.people[b].sight_point(1.52),
            )
        {
            if self.time() >= self.set.retry {
                self.set.retry = self.time() + 1.25;
                let [qa, qb] = [a, b].map(|i| {
                    self.people[i]
                        .route
                        .first()
                        .copied()
                        .unwrap_or(self.people[i].pos)
                });
                if (1.05..=3.).contains(&qa.distance(qb))
                    && self.sight(xz(qa, 1.52), xz(qb, 1.52))
                    && self.nav.approach(self.people[a].pos, qa).is_some()
                    && self.nav.approach(self.people[b].pos, qb).is_some()
                {
                    return;
                }
                if let Some((ma, mb)) = self.reunion(a, b) {
                    self.go(a, ma, "Looking for the photographer", 8.);
                    self.go(b, mb, "Putting away the camera", 8.);
                } else if self.ui_time() >= self.until {
                    self.say("Mira can’t get to Ada. Clear a way between them.", 3.);
                }
            }
            return;
        }
        let c = &mut self.frame.as_mut().unwrap().contract;
        if c.invite(c.visit(), true) == Change::Invited {
            let words = format!(
                "{}    {}, please. Come stand with me this time.",
                SCRIPT.subject, SCRIPT.keeper
            );
            self.record("Invitation", &words);
            self.signal(&words);
            self.story_sound(
                crate::sound::SoundKind::Glass,
                xz(self.people[a].pos, 1.5),
                18.,
                0.62,
                1.08,
            );
            self.say(words, 6.);
            self.people[a].speaking = self.time() + 3.5;
            self.people[a].turn(bearing(delta), 40.);
            self.people[b].turn(bearing(-delta), 40.);
        }
        // A fall can interrupt the countdown after the invitation.
        // Resume framing once all participants are available again.
        if self.contract().is_some_and(|c| c.invited()) {
            self.stage_picture(
                Method::Timer,
                Framing {
                    subject: [0.39, -0.52],
                    keeper: [-0.39, -0.52],
                    helper: None,
                    camera: [0., 3.41],
                    mirror: None,
                },
            );
        }
    }
    // Decide from physical clearance, not the names of the blocking props.
    // The wedding tripod is portable. At the station the lens and the mirror
    // are fixed, so moving an obstruction is part of arranging the picture.
    fn obstruction(&self, marks: Framing) -> Option<&'static str> {
        let lens = Vec2::from_array(marks.camera);
        let player = self.camera.p;
        for (name, point) in [
            (&SCRIPT.subject, Some(marks.subject)),
            (&SCRIPT.keeper, Some(marks.keeper)),
            (&SCRIPT.helper, marks.helper),
        ] {
            let Some(q) = point.map(Vec2::from_array) else {
                continue;
            };
            let id = slot(name);
            if q.distance(player) < crate::game::clearance(id) {
                return Some("Step aside so they can reach their marks.");
            }
            if !self.nav.clear(q) || self.nav.route(self.people[id].pos, q).is_none() {
                return Some("The way to the photograph is blocked. Clear a path.");
            }
        }
        if self.set.depth == Depth::Hotel && (!self.nav.clear(lens) || lens.distance(player) < 0.52)
        {
            return Some("Make some room for the tripod.");
        }
        let eye = portrait_lens(marks);
        if !self.sight(eye, xz(marks.subject.into(), 1.43))
            || (marks.mirror.is_none() && !self.sight(eye, xz(marks.keeper.into(), 1.43)))
        {
            return Some("Something is blocking the lens.");
        }
        let first = Vec2::from_array(marks.subject);
        let towards = portrait_axis(marks);
        let distance = (first - lens).dot(towards);
        for i in 0..CAST {
            if !self.alive(i)
                || !self.people[i].frozen()
                || i == slot(&SCRIPT.subject)
                || i == slot(&SCRIPT.keeper)
                || (marks.helper.is_some() && i == slot(&SCRIPT.helper))
            {
                continue;
            }
            let p = self.people[i].pos;
            if self.in_shot(marks, p) && (p - lens).dot(towards) < distance + 0.45 {
                return Some("A guest frozen in stasis is blocking the lens.");
            }
        }
        None
    }
    fn free_frame(&self) -> Option<Framing> {
        for (x, z, yaw) in [
            (0., -0.52, 0.),
            (0., -2.65, 0.),
            (0., 1.6, 0.),
            (2.1, -1., -0.7),
            (-2.1, -1., 0.7),
            (0., 3., std::f32::consts::PI),
            (0., -4.8, 0.),
            (2.25, 3., -1.57),
            (-2.25, 3., 1.57),
        ] {
            let q = vec2(x, z);
            let lens = heading(yaw);
            let right = vec2(lens.y, -lens.x);
            let f = Framing {
                subject: (q + right * 0.39).to_array(),
                keeper: (q - right * 0.39).to_array(),
                helper: None,
                camera: (q + lens * 3.93).to_array(),
                mirror: None,
            };
            if self.obstruction(f).is_none() {
                return Some(f);
            }
        }
        None
    }
    fn in_shot(&self, marks: Framing, p: Vec2) -> bool {
        let lens = Vec2::from(marks.camera);
        let first = Vec2::from(marks.subject);
        let towards = portrait_axis(marks);
        let right = towards.perp();
        let distance = (first - lens).dot(towards);
        let z = (p - lens).dot(towards);
        let away = (p - lens).dot(right).abs();
        if z >= distance + 2.46 {
            // Beyond the subjects, spare a narrow line of sight through
            // the ballroom arch. A distant passerby never delays the shot.
            return self.set.depth == Depth::Hotel
                && z < distance + 12.
                && away < 0.21 + 0.08 * z
                // This is only a background placement heuristic. Don't
                // trace moving meshes for every possible spectator mark.
                && self.clear_of_props(xz(first, 1.43), xz(p, 1.43));
        }
        z > -0.21 && away < 0.51 + z.max(0.) * if marks.mirror.is_some() { 0.44 } else { 0.28 }
    }
    pub(crate) fn shot_clear(&self, p: Vec2) -> bool {
        self.set
            .shoot
            .as_ref()
            .is_none_or(|s| !self.in_shot(s.marks, p) && !shot_front(s.marks, p, 0.35))
    }
    pub(crate) fn shot_obstacle(&self, id: usize, at: Vec2) -> Option<(Vec2, f32)> {
        let shoot = self.set.shoot.as_ref()?;
        if self.set.working(id) || self.mood.fire || self.people[id].hunter.is_some() {
            return None;
        }
        let marks = shoot.marks;
        if shot_front(marks, at, 0.02) {
            return None;
        }
        let lens = Vec2::from(marks.camera);
        let first = Vec2::from(marks.subject);
        let towards = portrait_axis(marks);
        let distance = (first - lens).dot(towards);
        let z = (at - lens).dot(towards).clamp(0., distance + 0.35);
        let slope = if marks.mirror.is_some() { 0.44 } else { 0.28 };
        Some((lens + towards * z, 0.54 + z * slope))
    }
    pub(crate) fn shot_avoid(&self, id: usize, at: Vec2, dest: Vec2, avoid: &mut Vec<(Vec2, f32)>) {
        let Some(shoot) = &self.set.shoot else {
            return;
        };
        if self.set.working(id) || self.mood.fire || self.people[id].hunter.is_some() {
            return;
        }
        let marks = shoot.marks;
        if shot_front(marks, at, 0.05) || shot_front(marks, dest, 0.05) {
            return;
        }
        let lens = Vec2::from(marks.camera);
        let first = Vec2::from(marks.subject);
        let towards = portrait_axis(marks);
        let distance = (first - lens).dot(towards);
        let slope = if marks.mirror.is_some() { 0.44 } else { 0.28 };
        for t in [0., 0.5, 1.] {
            let z = t * (distance + 0.35);
            let center = lens + towards * z;
            let radius = (0.56 + z * slope)
                .min(center.distance(at) - 0.05)
                .min(center.distance(dest) - 0.05);
            if radius > 0.25 {
                avoid.push((center, radius));
            }
        }
    }
    /// Keep a pocket of space behind the subjects as well as in front.
    /// Side-step idle onlookers who are about to walk between a face and the
    /// lens. A player can still call a guest back or rearrange this space.
    fn clear_shot(
        &mut self,
        marks: Framing,
        cast: [(usize, Option<[f32; 2]>); 3],
        sweep: bool,
    ) -> bool {
        let lens = Vec2::from(marks.camera);
        let first = Vec2::from(marks.subject);
        let towards = portrait_axis(marks);
        let right = towards.perp();
        let distance = (first - lens).dot(towards);
        let offset = |p: Vec2| (p - lens).dot(right);
        // A clear view can still leave the subjects trapped behind spectators.
        // Keep the approaches to their marks free when choosing where to stand.
        let approaches = cast.map(|(id, target)| {
            target.map(|q| {
                let from = self.people[id].pos;
                (from, Vec2::from(q) - from, crate::game::clearance(id))
            })
        });
        let blocks_approach = |q: Vec2| {
            approaches.iter().flatten().any(|&(from, path, radius)| {
                let t = ((q - from).dot(path) / path.length_squared().max(1e-6)).clamp(0., 1.);
                q.distance_squared(from + path * t) < radius * radius
            })
        };
        let mut unobstructed = true;
        for i in 0..CAST {
            if !self.alive(i) || cast.iter().any(|&(id, mark)| i == id && mark.is_some()) {
                continue;
            }
            let a = &self.people[i];
            let p = a.pos;
            let in_view = self.in_shot(marks, p);
            if in_view && (p - lens).dot(towards) < distance + 0.45 {
                unobstructed = false;
            }
            if !sweep || self.at_chat(i) || a.hunter.is_some() || a.frozen() {
                continue;
            }
            let approaching = !in_view && {
                let mut from = p;
                let mut left = 2.6_f32;
                let mut crosses = false;
                for &to in a.route.iter().rev() {
                    let len = from.distance(to);
                    if len > 1e-4 {
                        let span = len.min(left);
                        let steps = (span / 0.42).ceil().max(1.) as usize;
                        for s in 1..=steps {
                            let q = from.lerp(to, (span * s as f32 / steps as f32) / len);
                            if self.in_shot(marks, q) || shot_front(marks, q, 0.12) {
                                crosses = true;
                                break;
                            }
                        }
                        if crosses {
                            break;
                        }
                        left -= span;
                        if left <= 0. {
                            break;
                        }
                    }
                    from = to;
                }
                crosses
            };
            if !in_view && !approaching {
                continue;
            }
            if in_view
                && a.route
                    .first()
                    .is_some_and(|&target| !self.in_shot(marks, target))
                && a.directed > self.time()
            {
                continue;
            }
            let now = self.time();
            if approaching
                && !blocks_approach(p)
                && !shot_front(marks, p, 0.18)
                && self.nav.clear(p)
            {
                let following = self.people[i].follow;
                let a = &mut self.people[i];
                a.direct(Vec::new(), "Stepping out of the picture", now + 8.);
                a.follow = following;
                a.intent.watch(first);
                a.directed = now + 4.;
                self.set.stepped_aside[i] = true;
                continue;
            }
            let side = if offset(p) < 0. { -1. } else { 1. };
            let signs: &[f32] = if in_view { &[side, -side] } else { &[side] };
            let mut destination = None;
            for &sign in signs {
                let base = p + right * (sign * 2.32 - offset(p));
                if let Some(q) = self.landing_where(i, base, 1.97, |q| {
                    !self.in_shot(marks, q)
                        && !shot_front(marks, q, 0.12)
                        && !blocks_approach(q)
                        && (in_view || offset(q) * side > 0.)
                        && (q - p).length() < 3.77
                }) {
                    destination = Some(q);
                    break;
                }
            }
            if let Some(q) = destination {
                let following = self.people[i].follow;
                if self.go(i, q, "Stepping out of the picture", 8.) {
                    self.set.stepped_aside[i] = true;
                    let a = &mut self.people[i];
                    a.follow = following;
                    a.intent.watch(first);
                    a.directed = now + 4.;
                }
            } else if approaching {
                let following = self.people[i].follow;
                let a = &mut self.people[i];
                a.direct(Vec::new(), "Stepping out of the picture", now + 8.);
                a.follow = following;
                a.intent.watch(first);
                a.directed = now + 4.;
                self.set.stepped_aside[i] = true;
            }
        }
        unobstructed
    }

    fn shoot_tick(&mut self) {
        let Some(mut shoot) = self.set.shoot.take() else {
            return;
        };
        let alarm = self.hunted() || self.mood.fire;
        let now = self.time();
        let retry = now >= self.set.retry;
        if retry {
            self.set.retry = now + 1.;
            if !alarm {
                let mut issue = self.obstruction(shoot.marks);
                if issue.is_some()
                    && self.set.depth == Depth::Hotel
                    && let Some(free) = self.free_frame()
                {
                    shoot = Shoot::start(shoot.method, free);
                    self.set.prompt = None;
                    self.set.closest = f32::INFINITY;
                    self.set.stalled_since = now;
                    self.record("Shutter", "Reframed the portrait around an obstruction.");
                    self.say("They move to a clearer spot for the portrait.", 3.);
                    issue = None;
                }
                if let Some(reason) = issue
                    && self.set.obstruction != issue
                {
                    self.say(reason, 5.);
                }
                self.set.obstruction = issue;
            }
        }
        let marks = shoot.marks;
        let subject = slot(&SCRIPT.subject);
        let keeper = slot(&SCRIPT.keeper);
        let cast = [
            (subject, Some(marks.subject)),
            (keeper, Some(marks.keeper)),
            (slot(&SCRIPT.helper), marks.helper),
        ];
        let mut framed =
            !alarm && self.clear_shot(marks, cast, retry || self.step_no.is_multiple_of(15));
        let mut remaining = 0.;
        for (id, target) in cast {
            let Some(q) = target.map(Vec2::from_array) else {
                continue;
            };
            let p = self.people[id].pos;
            remaining += p.distance(q);
            if self.at_chat(id) || self.people[id].frozen() || alarm {
                framed = false;
                continue;
            }
            if p.distance(q) > 0.115 || !self.nav.clear(q) {
                framed = false;
                if retry
                    && self.people[id]
                        .route
                        .first()
                        .is_none_or(|t| t.distance(q) > 0.1)
                {
                    self.go(id, q, "Moving into the photograph", 8.);
                }
            } else {
                let aim = marks
                    .mirror
                    .filter(|_| id == slot(&SCRIPT.keeper))
                    .unwrap_or(marks.camera);
                let person = &mut self.people[id];
                person.turn(bearing(Vec2::from_array(aim) - p), 12.);
                person.look_at = xz(Vec2::from_array(aim), 1.54);
                person.attention = 1.;
                person.social = 0.;
                person.route.clear();
                person.follow = None;
                person.gesture = if marks.helper == Some(q.to_array())
                    || marks.mirror.is_some() && id == slot(&SCRIPT.keeper)
                {
                    Gesture::Watch
                } else {
                    Gesture::Pose
                };
                person.next = now + 5.;
            }
        }
        // Reapply gaze, held props and poses after locomotion at 60 Hz.
        // Only the contract and its shutter countdown run at 30 Hz.
        if !self.step_no.is_multiple_of(2) {
            self.set.shoot = Some(shoot);
            return;
        }
        if remaining < self.set.closest - 0.14 || framed || alarm {
            self.set.closest = remaining;
            self.set.stalled_since = now;
        } else if now - self.set.stalled_since > 5. && self.mode == Mode::Play {
            self.set.stalled_since = now;
            self.say(
                self.set
                    .obstruction
                    .unwrap_or("They’re trying to reach the camera. Give them room."),
                3.,
            );
        }
        // Preserve the one-off invitation and framing. The station clock
        // continues even while a fresh roll is needed.
        if self.set.film == crate::photograph::Film::Stalled {
            self.set.shoot = Some(shoot);
            return;
        }
        // The cast can be slightly off their marks or on raised ground.
        // Keep the mirror fixed and trace both legs from the live subjects.
        let point = |mark: [f32; 2]| {
            if mark == marks.camera {
                portrait_lens(marks)
            } else if mark == marks.subject {
                self.people[subject].sight_point(1.43)
            } else if mark == marks.keeper {
                self.people[keeper].sight_point(1.43)
            } else {
                xz(mark.into(), 1.43)
            }
        };
        let event = shoot.step(framed, !self.mood.dark, alarm, |a, b| {
            self.sight(point(a), point(b))
        });
        // In the memory they stand apart. Back at the wedding, the
        // invitation changes what happens in front of the camera, too.
        if self.set.depth == Depth::Hotel {
            let center = (self.people[subject].pos + self.people[keeper].pos) * 0.5;
            let toward = (Vec2::from(marks.camera) - center).normalize_or_zero();
            let hand = xz(center + toward * 0.30, 1.061);
            if matches!(event, Shot::Countdown(_) | Shot::Flash(_)) {
                for (id, side) in [(subject, -1.), (keeper, 1.)] {
                    let p = &mut self.people[id];
                    p.lean = (p.lean + side * 0.027).clamp(-1., 1.);
                    p.clasp = hand + vec3(0., side * 0.019, 0.);
                }
            } else {
                for i in [subject, keeper] {
                    self.people[i].lean *= 0.9;
                }
            }
        }
        if self.set.depth == Depth::Platform
            && !self.set.countdown_started
            && matches!(event, Shot::Countdown(_))
        {
            self.set.countdown_started = true;
            self.cue_started("portrait");
        }
        if self.set.prompt != Some(event) {
            match event {
                Shot::Wait(Hold::Obscured) => self.say("Something is blocking the lens.", 4.),
                Shot::Wait(Hold::Dark) => self.say("There’s no light for the photograph.", 4.),
                Shot::Countdown(n) => self.say(format!("Shutter   ·   {n}"), 1.04),
                _ => {}
            }
            self.set.prompt = Some(event);
        }
        if let Shot::Flash(photo) = event {
            if !self.expose_film(marks.camera.into(), None, false) {
                self.set.shoot = Some(Shoot::start(shoot.method, marks));
                self.set.prompt = None;
                return;
            }
            self.set.exposure = Some(Box::new(crate::photograph::Exposure::take(self, marks)));
            self.director.flash_until = now + 0.35;
            let c = &mut self.frame.as_mut().unwrap().contract;
            let change = if self.set.depth == Depth::Platform {
                c.show(c.visit(), shoot.method, photo)
            } else {
                c.portrait(c.visit(), photo)
            };
            self.record("Shutter", &format!("{:?} · {change:?}", shoot.method));
            if self.set.depth == Depth::Platform {
                self.set.countdown_started = false;
                self.cue_stopped("portrait", true);
            }
            match change {
                Change::Imprinted(_) => {
                    self.evidence("idea", SCRIPT.idea.clone());
                    self.signal("Mira looks down at her picture. Both women are in it.");
                    self.say(
                        format!(
                            "{}    You’re in this one. Can I keep it?\nR   Return to the wedding",
                            SCRIPT.subject
                        ),
                        9.,
                    );
                }
                Change::Complete => {
                    // Hold the live scene for a short breath so the player sees
                    // the flash bloom, hears the shutter click, and watches Mira
                    // and Ada hold their pose before the ending prints appear.
                    self.director.flash_until = now + 0.45;
                    self.story_sound(
                        crate::sound::SoundKind::Glass,
                        xz(Vec2::from(marks.camera), 1.55),
                        18.,
                        0.68,
                        1.15,
                    );
                    self.set.closing = Some((0., marks));
                    self.say(&SCRIPT.complete, 8.);
                }
                _ => self.say(
                    "Mira hands back the print. There’s still something missing in Ada’s memory.\nFace Ada and press F to enter her dream.",
                    6.5,
                ),
            }
        } else {
            self.set.shoot = Some(shoot);
        }
    }
    fn finish_frame(&mut self, result: i32) {
        self.r.outcome = result;
        self.mode(Mode::Play);
        let line = self.ending();
        self.record("End", &line);
        self.say(line, 1e4);
    }
    fn archive_tick(&mut self) {
        let keeper = slot(&SCRIPT.keeper);
        if self.people[keeper].frozen() {
            return;
        }
        let p = self.people[keeper].pos;
        let q = self.location("cabinet").unwrap();
        let drawer = self.alive(keeper) && p.distance(q) < 0.33 && !self.mood.fire;
        if drawer != self.set.drawer {
            self.set.drawer = drawer;
            self.rebuild();
            self.signal(if drawer {
                "Ada opens the top drawer."
            } else {
                "Ada closes the drawer."
            });
            if drawer {
                self.story_sound(
                    crate::sound::SoundKind::Rattle,
                    xz(q, 1.15),
                    14.,
                    0.68,
                    0.96,
                );
                if self.contract().is_some_and(|c| c.memory().is_none())
                    && (self.ui_time() >= self.until || self.speech.is_empty())
                {
                    self.say("Ada slides open the top drawer of the cabinet.", 4.5);
                }
            }
        }
        if drawer {
            self.people[keeper].gesture = Gesture::Print;
            self.people[keeper].turn(bearing(vec2(0., -1.)), 9.);
            let eye = p - self.camera.p;
            if eye.length() < 5.15
                && (-heading(self.camera.yaw)).dot(eye.normalize_or_zero()) > 0.86
                && self.contract().is_some_and(|c| c.memory().is_none())
                && self.sees_clue(keeper)
                && self.perceive(Perception::HiddenPicture {
                    saw_keeper_reveal: true,
                })
            {
                self.record("Witnessed", "Ada reveals a self-portrait in the drawer.");
            }
        }
    }
    fn hold_closing_pose(&mut self, marks: Framing) {
        let now = self.time();
        let subject = slot(&SCRIPT.subject);
        let keeper = slot(&SCRIPT.keeper);
        let center = (self.people[subject].pos + self.people[keeper].pos) * 0.5;
        let toward = (Vec2::from(marks.camera) - center).normalize_or_zero();
        let hand = xz(center + toward * 0.30, 1.061);
        for (id, side) in [(subject, -1.), (keeper, 1.)] {
            let p = &mut self.people[id];
            p.turn(bearing(Vec2::from(marks.camera) - p.pos), 12.);
            p.look_at = xz(Vec2::from(marks.camera), 1.54);
            p.attention = 1.;
            p.social = 0.;
            p.route.clear();
            p.gesture = Gesture::Pose;
            p.lean = (p.lean + side * 0.027).clamp(-1., 1.);
            p.clasp = hand + vec3(0., side * 0.019, 0.);
            p.next = now + 5.;
        }
    }
    pub fn story_tick(&mut self) {
        if self.r.outcome != 0 {
            return;
        }
        if let Some((elapsed, marks)) = self.set.closing {
            self.hold_closing_pose(marks);
            if self.step_no.is_multiple_of(2) {
                let next = elapsed + 1. / 30.;
                if next >= 1.8 {
                    self.set.closing = None;
                    self.finish_frame(1);
                } else {
                    self.set.closing = Some((next, marks));
                }
            }
            return;
        }
        if !self.step_no.is_multiple_of(2) {
            if self.set.depth == Depth::Archive {
                self.archive_tick();
            }
            self.shoot_tick();
            return;
        }
        match self.set.depth {
            Depth::Memory => unreachable!("personal visits have no portrait contract"),
            Depth::Platform => {
                let c = &mut self.frame.as_mut().unwrap().contract;
                let missed = c.advance(1) == Change::Missed;
                let departed = c.status() == Outcome::Departed;
                let left = c.platform_seconds();
                let need_photo = c.idea().is_none();
                if missed {
                    self.record("Railway", "The last train is pulling away.");
                    self.say("The last train pulls away.", 4.);
                    self.set.shoot = None;
                    self.set.countdown_started = false;
                    self.cue_stopped("portrait", false);
                } else if !departed
                    && need_photo
                    && let Some(secs) = left
                {
                    let clock = vec3(-1.69, 3.27, -6.04);
                    if secs <= 20 && self.set.train_warned < 2 {
                        self.set.train_warned = 2;
                        self.story_sound(crate::sound::SoundKind::Bell, clock, 24., 0.85, 1.08);
                        self.say(
                            "Twenty seconds until the last train pulls away.\nPress Tab and tell the Architect to “hold the train”.",
                            6.,
                        );
                    } else if secs <= 60 && self.set.train_warned < 1 {
                        self.set.train_warned = 1;
                        self.story_sound(crate::sound::SoundKind::Bell, clock, 24., 0.72, 0.96);
                        if self.ui_time() >= self.until || self.speech.is_empty() {
                            self.say(
                                "One minute until the last train departs.\nPress Tab if you need the Architect to delay or hold it.",
                                6.,
                            );
                        }
                    }
                }
                if departed {
                    self.set.departure += 1. / 30.;
                    if self.set.departure > 4.2 {
                        self.finish_frame(3);
                    }
                    return;
                }
            }
            Depth::Archive => self.archive_tick(),
            Depth::Hotel => self.album_tick(),
        }
        self.shoot_tick();
    }
}

#[cfg(test)]
mod story_tests {
    use super::*;
    use crate::sound::SoundKind;

    fn aim_at(g: &mut Game, target: Vec2, offset: Vec2) {
        g.camera.p = target + offset;
        g.camera.yaw = bearing(offset);
        g.camera.pitch = -0.32;
    }

    #[test]
    fn archive_dark_plate_stays_unopened_and_drawer_and_train_warn() {
        let mut g = Game::new(1737324).unwrap();
        g.select_planting();
        g.dives.loadout = crate::mastery::Loadout::staged(1);
        g.start();
        let mira = g.people[0].pos;
        aim_at(&mut g, mira, vec2(0., 1.8));
        g.enter_dream().unwrap();
        let ada = g.people[2].pos;
        aim_at(&mut g, ada, vec2(0., 1.8));
        g.enter_dream().unwrap();

        // Inspecting the glass negative before the safelight is on must not mark
        // "negative" opened or pollute Notes with the dark-plate hint.
        let neg = g.location("negative").unwrap();
        aim_at(&mut g, neg, vec2(0., 1.36));
        assert!(g.use_fixture());
        assert!(!g.opened.contains("negative"));
        assert!(g.notes.is_empty());
        assert!(g.contract().unwrap().memory().is_none());

        // Switching the safelight on plays a click and lets the negative develop.
        let lamp = g.location("lamp").unwrap();
        aim_at(&mut g, lamp, vec2(1.45, 0.));
        let before_click = g.sound_serial();
        assert!(g.use_fixture());
        assert!(g.set.lamp);
        assert!(
            g.sounds_since(before_click)
                .any(|e| e.kind == SoundKind::Click)
        );

        // Cabinet drawer opening triggers a rattle sound and a gentle player hint.
        let cabinet = g.location("cabinet").unwrap();
        g.people[2].pos = cabinet;
        g.people[2].route.clear();
        g.speech.clear();
        let before_rattle = g.sound_serial();
        g.tick();
        assert!(g.set.drawer);
        assert!(
            g.sounds_since(before_rattle)
                .any(|e| e.kind == SoundKind::Rattle)
        );
        assert!(g.speech.contains("drawer"), "{}", g.speech);

        aim_at(&mut g, neg, vec2(0., 1.36));
        assert!(g.use_fixture());
        assert!(g.opened.contains("negative"));
        assert!(g.contract().unwrap().memory().is_some());
        assert!(g.notes.iter().any(|n| n.contains("window’s reflection")));

        // Back on the Platform, countdown warnings fire at <=60s and <=20s.
        g.wake().unwrap();
        g.quick_effect("release the train in 61 seconds")
            .unwrap()
            .unwrap();
        g.speech.clear();
        let before_60 = g.sound_serial();
        g.advance(1.5);
        assert!(
            g.sounds_since(before_60).any(|e| e.kind == SoundKind::Bell),
            "60s train warning should ring station bell"
        );
        assert!(g.speech.contains("One minute"), "{}", g.speech);

        g.quick_effect("release the train in 21 seconds")
            .unwrap()
            .unwrap();
        let before_20 = g.sound_serial();
        g.advance(1.5);
        assert!(
            g.sounds_since(before_20).any(|e| e.kind == SoundKind::Bell),
            "20s train warning should ring station bell"
        );
        assert!(g.speech.contains("hold the train"), "{}", g.speech);
    }

    #[test]
    fn final_wedding_portrait_holds_flash_and_clasp_before_ending() {
        let mut g = Game::new(1737324).unwrap();
        g.select_planting();
        g.dives.loadout = crate::mastery::Loadout::staged(1);
        g.start();
        let mira = g.people[0].pos;
        aim_at(&mut g, mira, vec2(0., 1.8));
        g.enter_dream().unwrap();
        let ada = g.people[2].pos;
        aim_at(&mut g, ada, vec2(0., 1.8));
        g.enter_dream().unwrap();
        assert!(g.perceive(Perception::Confession { by_keeper: true }));
        g.wake().unwrap();
        g.request_picture(Method::Timer).unwrap();
        g.camera.p = vec2(-3.77, 7.9);
        g.advance(20.);
        assert!(g.contract().unwrap().idea().is_some());
        g.wake().unwrap();

        // Step until the final wedding shutter flashes.
        let mut saw_closing = false;
        for _ in 0..2400 {
            g.tick();
            if g.set.closing.is_some() {
                saw_closing = true;
                assert_eq!(
                    g.r.outcome, 0,
                    "ending must not cut off the flash on frame 0"
                );
                assert!(
                    g.director.flash_until > g.time(),
                    "flash should still illuminate the ballroom and trigger shutter audio"
                );
                assert!(g.set.exposure.is_some());
                assert!(g.speech.contains(&SCRIPT.complete), "{}", g.speech);
                assert!(g.wake().is_err());
                break;
            }
        }
        assert!(saw_closing, "never reached post-flash closing beat");
        // Mid-breath: Mira and Ada remain posed and clasping hands.
        g.advance(0.9);
        assert_eq!(g.r.outcome, 0);
        assert_eq!(g.people[0].gesture, Gesture::Pose);
        assert_eq!(g.people[2].gesture, Gesture::Pose);
        assert!(g.people[0].clasp.distance(g.people[2].clasp) < 0.04);
        // After the 1.8s breath, the story completes cleanly.
        g.advance(1.2);
        assert!(g.set.closing.is_none());
        assert_eq!(g.r.outcome, 1);
    }
}
