//! Fixed-step simulation. Blood owns the game clock and all success and failure
//! transitions. UI and agent responses use the same public actions as replay.
use crate::{
    data::*,
    dynamics::Dynamics,
    events::Director,
    geometry::Batch,
    hotel::Hotel,
    journal::Journal,
    journey::{Journey, Set},
    native::Reception,
    navigation::Routes,
    stage::{Camera, View},
    wardrobe::{CAST, Motion},
};
use anyhow::{Result, ensure};
use dream_layers::Depth;
use glam::{Vec2, Vec3Swizzles, vec2};
use std::{
    collections::BTreeSet,
    f32::consts::PI,
    ops::{Deref, DerefMut},
};

mod footsteps;
pub(crate) use footsteps::Footsteps;

pub const DT: f32 = 1. / 60.;
#[derive(Default, Clone, Copy, Debug)]
pub struct Input {
    pub forward: f32,
    pub right: f32,
    pub turn: f32,
    pub sprint: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Play,
    Paused,
    Notes(Option<usize>),
    Chat(Channel),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    Architect,
    Guest(usize),
}
impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Self::Guest(i) => NAMES[i],
            Self::Architect => "Architect",
        }
    }
}

#[derive(Default)]
pub struct Hunter {
    next: f32,
    ready: f32,
    swing: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    Player,
    Guest(usize),
}
pub struct Person {
    pub motion: Motion,
    pub fallen: bool,
    pub activity: String,
    pub route: Vec<Vec2>,
    pub anxiety: i32,
    pub next: f32,
    pub follow: Option<Follow>,
    pub directed: f32,
    pub speaking: f32,
    pub solo: bool,
    pub hunter: Option<Hunter>,
    pub epoch: u32,
    /// Only explicit redirections supersede an in-flight conversation.
    /// Ordinary movement (epoch) can invalidate an autonomous thought.
    pub direction: u32,
    pub observation: Option<String>,
    pub notice: crate::perception::Attention,
    pub intent: crate::crowd::Intent,
    pub errand: Option<crate::errand::Errand>,
}
impl Deref for Person {
    type Target = Motion;
    fn deref(&self) -> &Motion {
        &self.motion
    }
}
impl DerefMut for Person {
    fn deref_mut(&mut self) -> &mut Motion {
        &mut self.motion
    }
}
impl Person {
    pub fn direct(&mut self, path: Vec<Vec2>, activity: &str, until: f32) {
        self.route = path;
        self.follow = None;
        self.intent.cancel();
        self.errand = None;
        self.solo = false;
        self.next = until;
        self.activity = activity.to_owned();
        self.epoch += 1;
        self.gesture = Gesture::Idle;
    }
    pub fn turn(&mut self, to: f32, rate: f32) {
        let diff = to - self.yaw;
        self.yaw += diff.sin().atan2(diff.cos()) * (DT * rate).min(1.);
    }
}

pub(crate) fn walk_steps(delta: Vec2) -> usize {
    (delta.length() / 0.045).ceil().max(1.) as usize
}

pub fn clearance(i: usize) -> f32 {
    if i == 0 { 0.95 } else { 0.68 }
}
pub fn spread(i: usize, base: Vec2, r: f32) -> Vec2 {
    let a = i as f32 * 2.4;
    base + vec2(a.cos(), a.sin()) * r * (0.38 + (i % 7) as f32 * 0.1)
}
fn headroom(q: Vec2) -> f32 {
    if (q.y + 8.).abs() < 0.42 || (q.y - 9.).abs() < 0.42 {
        if q.x.abs() > 10. { 0.58 } else { 1.2 }
    } else if (q.x.abs() - 10.).abs() < 0.42 && q.y.abs() < 2.5 {
        0.85
    } else if q.y < -8. {
        8.
    } else if q.x.abs() > 10. || q.y > 9. {
        3.2
    } else {
        5.4
    }
}
fn cast(seed: u32, nav: &Routes, set: &Set, mood: &Mood) -> [Person; CAST] {
    let starts = [
        vec2(0., 3.3),
        vec2(-1.6, 2.4),
        vec2(5., 0.),
        vec2(-5., 0.),
        vec2(2.5, 1.5),
        vec2(-3., -3.),
        vec2(-8., 1.),
        vec2(1., 12.),
    ];
    let mut occupied = vec![];
    std::array::from_fn(|i| {
        let start = set.spawn(i, nav);
        let mut intent = crate::crowd::Intent::new(i, seed);
        let station = if start.is_none() {
            intent.begin(i, mood, nav)
        } else {
            None
        };
        let (p, yaw) = if let Some(at) = station {
            (at, PI)
        } else if let Some((at, _, _)) = start {
            (at, bearing(-at))
        } else if let Some(&at) = starts.get(i) {
            let pos = nav.nearest(at);
            (pos, if i == 0 { 0. } else { bearing(-pos) })
        } else {
            crate::crowd::table_party(nav, &occupied, seed, i)
        };
        occupied.push(p);
        let delay = crate::geometry::hash(seed as usize + i);
        Person {
            fallen: false,
            motion: Motion {
                pos: p,
                yaw,
                seated: if station.is_some() { 1. } else { 0. },
                gesture: if station.is_some() {
                    Gesture::Piano
                } else {
                    Gesture::Idle
                },
                ..Default::default()
            },
            activity: start
                .map(|t| t.1)
                .unwrap_or_else(|| {
                    if station.is_some() {
                        Gesture::Piano.activity()
                    } else {
                        "Greeting guests"
                    }
                })
                .into(),
            route: vec![],
            anxiety: 0,
            next: if let Some(s) = start {
                s.2
            } else if i == 0 {
                13.
            } else if i < 8 {
                14. + 20. * delay
            } else {
                2. + 14. * delay
            },
            follow: None,
            directed: 0.,
            speaking: 0.,
            solo: false,
            hunter: None,
            epoch: 0,
            direction: 0,
            observation: None,
            notice: Default::default(),
            intent,
            errand: None,
        }
    })
}

pub struct Game {
    pub frame: Option<Box<Journey>>,
    pub set: Set,
    pub dream: Dream,
    pub r: Reception,
    pub mood: Mood,
    pub(crate) history: crate::history::History,
    pub hotel: Hotel,
    pub world: Dynamics,
    pub nav: Routes,
    pub people: [Person; CAST],
    pub camera: Camera,
    pub equipment: crate::equipment::Equipment,
    pub excursion: Option<crate::outdoors::Excursion>,
    pub input: Input,
    pub feet: f32,
    pub director: Director,
    pub queue: crate::queue::Queue,
    pub fleet: crate::transit::Fleet,
    pub crossings: u32,
    pub cascade_clock: crate::waterloop::WaterClock,
    pub curvature: crate::curvature::Curvature,
    pub alarm: Option<(f32, String)>,
    pub construction: crate::construction::Construction,
    pub mode: Mode,
    pub started: bool,
    pub notes: Vec<String>,
    pub dialogue: crate::dialogue::Dialogue,
    pub opened: BTreeSet<String>,
    pub guess_at: f32,
    pub hits: u32,
    // Projections search together, but lose the player behind occluders.
    sighting: Vec2,
    last_seen: f32,
    pub immune: f32,
    pub journal: Option<Journal>,
    pub save_issue: bool,
    pub latest: String,
    pub speech: String,
    pub until: f32,
    pub next_heat_route: f32,
    pub step_no: u32,
    pub automatic: bool,
    pub requests: Vec<usize>,
    water: crate::basin::Basin,
    pub(crate) weather_clock: f32,
    rng: u32,
    velocity: Vec2,
    lift: f32,
    footsteps: Footsteps,
    pub(crate) pace: f32,
    pub(crate) stride: f32,
    // Both clocks belong to this layer and freeze on pause or descent.
    ui_ticks: f64,
    step_fraction: f64,
}

impl Game {
    pub fn new(seed: u32) -> Result<Self> {
        Self::load(seed, Depth::Hotel, None)
    }
    pub(crate) fn load(seed: u32, depth: Depth, parent: Option<&Dynamics>) -> Result<Self> {
        let set = Set::new(depth);
        let dream = Dream::new(seed);
        let mut mood = Mood::new(&dream);
        if let Some(room) = set.room() {
            let scene = match room.style {
                dream_layers::SceneStyle::Rail => "rail",
                dream_layers::SceneStyle::Conservatory => "conservatory",
            };
            let profile = crate::environment::Environment::profile(scene);
            mood.origin = Some(profile);
            mood.environment = profile.clone();
            mood.props.clear();
            mood.snow = if depth == Depth::Platform { 0.28 } else { 0. };
        }
        let hotel = Hotel::stage(&dream, &mood, &set);
        let landscape = &mood.environment.landscape;
        if landscape.districts.is_empty() {
            landscape
                .fit(hotel.footprint_site())
                .map_err(anyhow::Error::msg)?;
        } else {
            // Imported selections without a lot on this map can be dormant.
            crate::environment::survey(hotel.seed, hotel.footprint_site(), landscape)
                .map_err(anyhow::Error::msg)?;
        }
        crate::portal::validate(&mood.environment.portals, hotel.bounds)
            .map_err(anyhow::Error::msg)?;
        let world = match parent {
            Some(w) => w.inner(&hotel, depth),
            None => Dynamics::new(&hotel),
        };
        let nav = world.routes(&hotel)?;
        crate::portal::approaches(&mood.environment.portals, &nav)?;
        let mut camera = Camera::default();
        if let Some(room) = set.room() {
            let [x, z, yaw] = room.entry;
            camera.p = vec2(x, z);
            camera.yaw = yaw.to_radians();
            ensure!(
                nav.player(camera.p, 0.),
                "Blocked entrance in {}",
                room.title
            );
        } else {
            for (place, p) in PLACES {
                ensure!(
                    nav.nearest(p).distance(p) < 1.6 && nav.route(camera.p, p).is_some(),
                    "Cannot reach {place} on seed {seed}"
                );
            }
        }
        ensure!(nav.player(camera.p, 0.), "Blocked entrance.");
        let people = cast(seed, &nav, &set, &mood);
        let r = Reception::new(
            dream.answer,
            if parent.is_some() {
                86400
            } else {
                dream.program().seconds
            },
        );
        let mut director = Director::new(&dream);
        if parent.is_some() {
            director.pending.clear();
        }
        let intro = format!("{}\n{}", dream.mission().intro, dream.mission().lead);
        Ok(Self {
            set,
            frame: None,
            dream,
            crossings: 0,
            cascade_clock: Default::default(),
            fleet: crate::transit::Fleet::build(
                &hotel,
                &mood.environment,
                0.,
                &Default::default(),
            )?,
            curvature: crate::curvature::Curvature::settled(mood.environment.fold),
            mood,
            history: Default::default(),
            hotel,
            world,
            nav,
            people,
            r,
            director,
            queue: Default::default(),
            alarm: None,
            construction: Default::default(),
            camera,
            equipment: Default::default(),
            excursion: None,
            input: Input::default(),
            mode: Mode::Play,
            started: false,
            feet: 0.,
            velocity: Vec2::ZERO,
            footsteps: Footsteps::default(),
            pace: 0.,
            lift: 0.,
            stride: 0.,
            notes: vec![],
            dialogue: Default::default(),
            opened: BTreeSet::new(),
            guess_at: 0.,
            hits: 0,
            sighting: camera.p,
            last_seen: 0.,
            immune: 0.,
            journal: None,
            save_issue: false,
            latest: "Guests are arriving.".into(),
            speech: intro,
            until: 12.,
            next_heat_route: 0.,
            step_no: 0,
            automatic: false,
            requests: vec![],
            water: crate::basin::Basin::new(),
            weather_clock: 0.,
            rng: seed,
            ui_ticks: 0.,
            step_fraction: 0.,
        })
    }
    pub fn time(&self) -> f32 {
        self.step_no as f32 * DT
    }
    /// Active real time for input, model waits and presentation.
    pub fn ui_time(&self) -> f32 {
        (self.ui_ticks / 60.) as f32
    }
    pub fn ui_tick(&self) -> u32 {
        // Absorb sub-microsecond drift from fractional display intervals.
        (self.ui_ticks + 1e-5) as u32
    }
    pub fn rng(&mut self, max: usize) -> usize {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 8) as usize) % max
    }
    pub fn record(&mut self, who: &str, what: &str) {
        let time = self.time();
        if let Some(j) = &mut self.journal
            && let Err(e) = j.record(time, self.set.depth, who, what, self.r.outcome)
        {
            self.saving_failed(e);
        }
        if who == "End" {
            self.save_frame();
        }
    }
    pub fn saving_failed(&mut self, error: anyhow::Error) {
        if !self.save_issue {
            eprintln!("Could not save this run: {error:#}");
            self.save_issue = true;
        }
    }
    pub fn save_frame(&mut self) {
        if let Some(mut j) = self.journal.take() {
            if let Err(e) = j.sample(self) {
                self.saving_failed(e);
            }
            self.journal = Some(j);
        }
    }
    pub fn say(&mut self, s: impl Into<String>, seconds: f32) {
        self.speech = s.into();
        self.until = self.ui_time() + seconds;
    }
    pub fn hunted(&self) -> bool {
        self.people.iter().any(|a| a.hunter.is_some())
    }
    pub fn status(&self) -> &str {
        if self.hunted() {
            if self.time() - self.last_seen > 0.3 {
                "Searching"
            } else {
                "Hunted"
            }
        } else if self.mood.fire {
            "Evacuating"
        } else if self.set.shoot.is_some() && self.set.film == crate::photograph::Film::Stalled {
            "Film jammed"
        } else if let Some(room) = self.set.room() {
            &room.title
        } else {
            self.director.status()
        }
    }
    pub fn visible(&self, p: Vec2) -> bool {
        self.visible_at(p, 0.)
    }
    fn visible_at(&self, p: Vec2, floor: f32) -> bool {
        self.nav
            .line(xz(self.camera.p, self.camera.eye), xz(p, floor + 1.47))
    }
    pub fn focus(&self) -> Option<usize> {
        if self.excursion.is_some() {
            return None;
        }
        if self.mode != Mode::Play || self.r.outcome != 0 {
            return None;
        }
        let mut best = 100_f32;
        let mut found = None;
        for (i, a) in self.people[..8].iter().enumerate() {
            if !self.alive(i) {
                continue;
            }
            let delta = a.pos - self.camera.p;
            let d = delta.length();
            let aim = (-heading(self.camera.yaw)).dot(delta) / d.max(0.001);
            let score = d + 9. * (1. - aim);
            // Use a vertical span so looking at a guest's hands still works,
            // while looking up at a chandelier releases the talk target.
            let pitch = self.camera.pitch;
            let eye = self.camera.eye - a.floor;
            if d < 6.
                && aim > 0.72
                && score < best
                && pitch >= (0.62 - eye).atan2(d) - 0.37
                && pitch <= (1.94 - eye).atan2(d) + 0.37
                && self.visible_at(a.pos, a.floor)
            {
                best = score;
                found = Some(i);
            }
        }
        found
    }
    pub fn can_talk(&self, i: usize) -> bool {
        i < 8
            && self.alive(i)
            && self.camera.p.distance(self.people[i].pos) < 3.5
            && self.visible_at(self.people[i].pos, self.people[i].floor)
    }
    pub fn at_chat(&self, i: usize) -> bool {
        self.mode == Mode::Chat(Channel::Guest(i))
    }
    pub fn start(&mut self) {
        if self.r.outcome != 0 {
            return;
        }
        self.started = true;
        self.mode = Mode::Play;
    }
    pub fn mode(&mut self, mode: Mode) {
        if let Some(e) = &mut self.excursion {
            e.stop();
        }
        self.mode = mode;
        self.dialogue.page = 0;
        self.velocity = Vec2::ZERO;
        self.input = Input::default();
    }
    pub fn jump(&mut self) {
        if let Some(e) = &mut self.excursion {
            return e.jump(&self.fleet);
        }
        if (self.feet == 0. || self.fleet.supported(self.camera.p, self.feet)) && self.lift == 0. {
            self.lift = 3.45;
        }
    }
    pub const MOUSE_SCALE: f32 = 0.0032;
    pub fn look(&mut self, dx: f32, dy: f32) {
        let camera = self
            .excursion
            .as_mut()
            .map_or(&mut self.camera, |e| &mut e.camera);
        camera.yaw -= dx * Self::MOUSE_SCALE;
        camera.pitch = (camera.pitch - dy * Self::MOUSE_SCALE).clamp(-1.35, 1.35);
    }
    pub fn answer(&mut self, i: usize) {
        if self.frame.is_some() {
            return;
        }
        if self.time() < self.guess_at || !(2..=5).contains(&i) || self.r.outcome != 0 {
            return;
        }
        self.guess_at = self.time() + 12.;
        self.mode(Mode::Play);
        self.record("Accusation", NAMES[i]);
        self.blood(100 + i as i32);
        if self.r.outcome == 0 && !self.hunted() {
            self.say("Wrong guest. The dream is watching.", 4.);
        }
    }
    pub fn ending(&self) -> String {
        if self.frame.is_some() {
            return match self.r.outcome {
                1 => crate::journey::SCRIPT.complete.clone(),
                2 => "The dream collapsed.".into(),
                3 => crate::journey::SCRIPT.missed.clone(),
                _ => String::new(),
            };
        }
        let tag = match self.r.outcome {
            1 => "Extracted",
            2 => "The dream collapsed",
            3 => "Time ran out",
            _ => return String::new(),
        };
        format!("{tag}  /  {}", NAMES[self.dream.answer])
    }
    pub fn blood(&mut self, event: i32) {
        if self.r.outcome != 0 {
            return;
        }
        self.r.step(event);
        if self.r.outcome != 0 {
            self.mode(Mode::Play);
            self.record("End", &self.ending());
            self.say(self.ending(), 1e4);
            return;
        }
        if self.r.tension < crate::vigilance::HUNT {
            return;
        }
        let count = if self.r.tension >= 100 { 7 } else { 3 };
        let present = self.people.iter().filter(|p| p.hunter.is_some()).count();
        if count <= present {
            return;
        }
        if present == 0 {
            self.hold("The crowd has turned.");
            self.sighting = self.camera.p;
            self.last_seen = self.time();
            self.say("They’ve seen you. Break their line of sight!", 3.);
            self.record(
                "Subconscious",
                &format!("Pursuit began at {}%", self.r.tension),
            );
        }
        let mut all: Vec<_> = (8..CAST)
            .filter(|&i| self.alive(i) && self.people[i].hunter.is_none())
            .collect();
        all.sort_by(|&i, &j| {
            self.camera
                .p
                .distance_squared(self.people[i].pos)
                .total_cmp(&self.camera.p.distance_squared(self.people[j].pos))
        });
        for &i in all.iter().take(count - present) {
            // The player needs a beat to leave the projection or undo a
            // dangerous rewrite, even when the visit clock is accelerated.
            let warn = if self.excursion.is_some() { 2.45 } else { 0.86 };
            self.people[i].hunter = Some(Hunter {
                ready: self.time() + warn * (self.mood.time_scale as f32).max(1.),
                ..Default::default()
            });
            self.people[i].direct(vec![], "Pursuing the dreamer", f32::INFINITY);
        }
    }
    fn cross_player(&mut self, link: crate::portal::Link, c: crate::portal::Contact) -> bool {
        let Some((feet, lift)) = self
            .portal_landing(c.out, c.end, None, self.lift)
            .filter(|_| !self.fleet.blocked(c.at.xz(), c.at.y))
        else {
            if self.until < self.time() {
                self.say("The other side is blocked.", 1.2);
            }
            return false;
        };
        self.feet = feet;
        self.lift = lift;
        self.camera.p = c.end.xz();
        self.camera.yaw += link.yaw;
        self.velocity = link.vector(self.velocity);
        self.crossings = self.crossings.saturating_add(1);
        self.record(
            "Doorway",
            &format!(
                "Crossed from ({:.1}, {:.1}) to ({:.1}, {:.1}).",
                c.at.x, c.at.z, c.out.x, c.out.z
            ),
        );
        true
    }
    pub fn walk(&mut self, d: Vec2) -> f32 {
        let count = walk_steps(d);
        let mut step = d / count as f32;
        let passages = self.crossings;
        let mut travel = 0.;
        for _ in 0..count {
            let start = self.camera.p;
            for axis in 0..2 {
                let current = self.camera.p;
                let mut p = current;
                p[axis] += step[axis];
                // A jump can clear a swing, but never leaves the capsule inside
                // furniture when gravity draws it back to the floor.
                if self.feet <= self.headroom(p)
                    && self.doorway_clear(p, self.feet)
                    && self.nav.player(p, 0.)
                    && self.nav.player(p, self.feet)
                    && self.people.iter().enumerate().all(|(i, a)| {
                        !self.alive(i)
                            || p.distance(a.pos) >= clearance(i).min(current.distance(a.pos))
                    })
                {
                    self.camera.p = p;
                }
            }
            let end = self.camera.p;
            if start == end {
                continue;
            }
            if let Some((link, c)) = crate::portal::nearest(
                &self.mood.environment.portals,
                xz(start, self.feet),
                xz(end, self.feet),
                0.22,
                1.77,
            ) {
                if !self.cross_player(link, c) {
                    self.camera.p = start;
                    break;
                }
                step = link.vector(step);
            } else if self.crossings != passages && self.fleet.active() {
                // The usual whole-tick vehicle sweep cannot span two rooms.
                // Check each remaining sprint step in the destination instead.
                let Some((feet, lift)) =
                    self.portal_landing(xz(start, self.feet), xz(end, self.feet), None, self.lift)
                else {
                    self.camera.p = start;
                    break;
                };
                self.feet = feet;
                self.lift = lift;
            }
            travel += start.distance(end);
        }
        travel
    }
    pub(crate) fn headroom(&self, p: Vec2) -> f32 {
        let ceiling = match self.set.depth {
            Depth::Hotel => headroom(p),
            Depth::Platform => 2.86 + (1. - (p.x / 7.29).powi(2)).max(0.).sqrt() * 4.37,
            Depth::Archive => 1.81 + (1. - (p.x / 5.29).powi(2)).max(0.).sqrt() * 3.3,
        };
        self.mood
            .environment
            .portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .map(|door| door.headroom(p))
            .fold(ceiling, f32::min)
    }
    fn move_player(&mut self) {
        let start = self.camera;
        let fall = -self.lift;
        let at = xz(self.camera.p, self.feet);
        let f = heading(self.camera.yaw);
        let target = (vec2(f.y, -f.x) * self.input.right - f * self.input.forward)
            .clamp_length_max(1.)
            * if self.input.sprint { 5.6 } else { 2.75 };
        self.velocity += (target - self.velocity) * (1. - (-DT * 18.).exp());
        if self.lift != 0. || self.feet > 0. {
            let dv = 9.81 * self.mood.gravity * DT;
            self.feet += (self.lift - 0.5 * dv) * DT;
            self.lift -= dv;
            let limit = self.headroom(self.camera.p);
            if self.feet >= limit {
                self.feet = limit;
                self.lift = if self.mood.gravity == 0. {
                    -self.lift.abs()
                } else {
                    0.
                };
            }
            if self.feet <= 0. {
                self.feet = 0.;
                self.lift = 0.;
            }
        }
        if self
            .world
            .bump(self.camera.p, self.velocity, DT, self.mood.gravity)
        {
            self.record("Physics", "The player knocked over a candelabra.");
            self.signal_from(self.camera.p, "The stranger knocks over a candelabra.");
            self.replan();
        }
        let before = self.camera.p;
        let passages = self.crossings;
        let walked = if self.velocity.length_squared() > 1e-9 {
            self.walk(self.velocity * DT)
        } else {
            0.
        };
        let mut carried = false;
        if self.fleet.active() && passages == self.crossings {
            let goal = xz(self.camera.p, self.feet);
            let next = self
                .fleet
                .ride(at, goal, &mut self.velocity, &mut self.lift);
            if next != goal {
                carried = true;
                // A vehicle can carry us over the seam even at rest.
                if let Some((link, c)) =
                    crate::portal::nearest(&self.mood.environment.portals, at, next, 0.22, 1.77)
                {
                    let clear = self
                        .nav
                        .clear_segment(at + glam::Vec3::Y, c.at + glam::Vec3::Y);
                    if !clear || !self.cross_player(link, c) {
                        // Refused passage still leaves us on our original deck.
                        if self.lift <= 0.
                            && let Some(h) = self.fleet.landing_floor(goal)
                        {
                            self.feet = h.max(0.);
                            self.lift = 0.;
                        }
                    }
                } else if self.nav.player(next.xz(), 0.)
                    && self.nav.player(next.xz(), next.y)
                    && self.doorway_clear(next.xz(), next.y)
                    && self.nav.line(at + glam::Vec3::Y, next + glam::Vec3::Y)
                {
                    self.camera.p = next.xz();
                    self.feet = next.y.clamp(0., self.headroom(next.xz()).max(0.));
                }
            }
        }
        let travel = if self.feet > 0. {
            0.
        } else if self.crossings != passages {
            walked
        } else {
            before.distance(self.camera.p)
        };
        self.stride += travel * PI / 0.93;
        self.pace += ((travel / (DT * 2.75)).min(1.) - self.pace) * (DT * 12.);
        let eye = 1.63 + self.feet;
        self.camera.eye = eye + 0.018 * self.pace * (self.stride * 2.).sin();
        if self.crossings != passages || carried || self.excursion.is_some() {
            self.footsteps.cut(self.camera, eye);
        } else {
            self.footsteps
                .step(start, self.camera, eye, travel, self.feet, fall);
        }
        self.camera.roll = 0.075 * ((self.immune - self.time() - 1.43) / 0.27).clamp(0., 1.);
    }
    pub fn evidence(&mut self, key: &str, line: String) {
        if self.opened.insert(key.to_owned()) {
            self.notes.push(line.clone());
            self.record(
                if key == "observed" {
                    "Witnessed"
                } else {
                    "Evidence"
                },
                &line,
            );
            self.say(line, 8.);
        }
    }
    pub fn go(&mut self, i: usize, target: Vec2, activity: &str, wait: f32) -> bool {
        if !self.alive(i) {
            return false;
        }
        let Some(path) = self.nav.route(self.people[i].pos, target) else {
            return false;
        };
        let until = self.time() + wait;
        self.people[i].direct(path, activity, until);
        if i < 8 {
            self.record(
                NAMES[i],
                &format!("{activity} → {}", self.area_label(target)),
            );
        }
        true
    }
    /// Choose reachable, distinct standing places for a group before
    /// releasing a guest from their previous task. Report actual movement.
    /// A new direction supersedes the previous conversation immediately.
    /// An in-flight reply may finish in this very update, before the bridge
    /// has another chance to cancel it.
    pub fn redirect(&mut self, id: usize) {
        self.people[id].direction += 1;
        if let Some(wait) = self.dialogue.waiting.get_mut(id) {
            *wait = 0.;
        }
    }

    pub fn gather(&mut self, who: &str, location: &str) -> usize {
        let Some(t) = self.location(location) else {
            return 0;
        };
        let group = matches!(who, "everyone" | "crowd");
        let mut count = 0;
        for i in 0..CAST {
            if !self.alive(i)
                || self.people[i].hunter.is_some()
                || self.set.working(i)
                || !(who == "everyone"
                    || (who == "crowd" && i >= 8)
                    || (who == "couple" && i < 2)
                    || NAMES.get(i) == Some(&who))
            {
                continue;
            }
            let q = spread(i, t, if group { 4. } else { 1.5 });
            if let Some(s) = self.landing_where(i, q, if group { 3.95 } else { 2.65 }, |p| {
                p.distance(t) < if group { 5.6 } else { 2.74 }
            }) {
                self.release(i);
                if self.go(i, s, "Joining the gathering", 22.) {
                    self.redirect(i);
                    count += 1;
                }
            }
        }
        count
    }
    fn track_player(&mut self) {
        if !self.hunted() {
            return;
        }
        let now = self.time();
        let range = if self.mood.dark { 4.8 } else { 11. };
        if self.people.iter().any(|a| {
            a.hunter.is_some()
                && a.pos.distance(self.camera.p) < range
                && self.visible_at(a.pos, a.floor)
        }) {
            self.sighting = self.camera.p;
            self.last_seen = now;
        } else if now - self.last_seen > 5. {
            self.stand_down();
            self.history.escaped();
            self.blood(-2);
            self.record("Subconscious", "Pursuers lost sight of you.");
            self.say("The crowd has lost you.", 3.);
        }
    }
    pub(crate) fn stand_down(&mut self) {
        let now = self.time();
        for (i, actor) in self.people.iter_mut().enumerate() {
            if actor.hunter.take().is_some() {
                actor.direct(vec![], "Looking around", now + 1. + (i % 5) as f32 * 0.3);
                actor.swing = 0.;
                actor.directed = 0.;
            }
        }
        self.hits = 0;
    }
    fn pursue(&mut self, i: usize) {
        let Some(mut h) = self.people[i].hunter.take() else {
            return;
        };
        let now = self.time();
        let p = self.camera.p;
        let at = self.people[i].pos;
        let d = p - at;
        let dist = d.length();
        let close = dist < 1.24 && self.visible_at(at, self.people[i].floor);
        if close && now >= h.ready && h.swing.is_none() {
            h.swing = Some(now);
            h.ready = now + 1.9;
        }
        if let Some(start) = h.swing {
            self.people[i].route.clear();
            let t = now - start;
            if t >= 0.48 {
                h.swing = None;
                h.next = now + 0.35;
                if close && self.feet < 1.05 && now >= self.immune {
                    self.return_inside();
                    self.hits += 1;
                    self.immune = now + 1.7;
                    self.walk(d * (0.76 / dist.max(0.01)));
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
                                "One more hit and you wake up."
                            },
                            1.6,
                        );
                    }
                }
            }
            self.people[i].swing = if t < 0.3 {
                -t
            } else {
                ((t - 0.30) / 0.16).min(1.)
            };
        } else {
            if close {
                self.people[i].route.clear();
            } else if now >= h.next {
                self.people[i].route = self.nav.route(at, self.sighting).unwrap_or_default();
                h.next = now + 0.35 + (i % 5) as f32 * 0.035;
            }
            self.people[i].swing = (1. - (now - (h.ready - 1.42)) / 0.25).clamp(0., 1.);
        }
        self.people[i].hunter = Some(h);
    }
    fn choose(&mut self, i: usize) {
        let now = self.time();
        if self.at_chat(i) || self.people[i].hunter.is_some() || self.set.working(i) {
            return;
        }
        if let Some(job) = self.people[i].errand.take() {
            self.continue_errand(i, job);
            return;
        }
        if let Some(who) = self.people[i].follow {
            if self.set.shoot.is_some() && self.set.stepped_aside[i] {
                return;
            }
            let target = match who {
                Follow::Player => self.camera.p,
                Follow::Guest(j) => self.people[j].pos,
            };
            // A moving guest changes course. Follow to their visible side,
            // not an old waypoint or a point across a thin partition.
            if (self.step_no + i as u32).is_multiple_of(18) {
                let p = self.people[i].pos;
                if p.distance(target) < 1.87 && self.nav.line(xz(p, 1.5), xz(target, 1.5)) {
                    self.people[i].route.clear();
                } else if self.people[i].route.first().is_none_or(|&q| {
                    q.distance(target) > 2.15 || !self.nav.line(xz(q, 1.5), xz(target, 1.5))
                }) {
                    let trail = target + (p - target).normalize_or_zero() * 1.33;
                    if let Some(goal) = self.landing_where(i, trail, 2.85, |q| {
                        (1.06..=2.12).contains(&q.distance(target))
                            && self.nav.line(xz(q, 1.5), xz(target, 1.5))
                    }) {
                        self.people[i].route = self.nav.approach(p, goal).unwrap_or_default();
                    }
                }
            }
            return;
        }
        if self.director.owns(i) || now < self.people[i].directed || self.mood.fire {
            return;
        }
        self.seek_shelter(i);
        if now < self.people[i].next {
            return;
        }
        if self.set.room().is_some() {
            self.routine(i);
            return;
        }
        self.people[i].next = now + 18. + self.rng(17) as f32;
        if self.automatic
            && i < 8
            && (self.people[i].observation.is_some()
                || i == 0
                || i == self.dream.answer
                || self.rng(4) == 0)
        {
            self.think(i);
        }
        if self.people[i].route.is_empty() {
            self.round(i);
        }
    }
    fn move_people(&mut self) {
        self.track_player();
        self.schedule(DT);
        self.give_way();
        let show = self.director.pose();
        let now = self.time();
        for i in 0..CAST {
            if !self.alive(i) {
                if self.set.present[i] {
                    self.avoid_motion(i, self.people[i].pos);
                }
                continue;
            }
            if !self.set.working(i) {
                self.people[i].lean = 0.;
            }
            self.pursue(i);
            if self.r.outcome != 0 {
                return;
            }
            self.choose(i);
            let listening = i < NAMES.len()
                && self.dialogue.waiting[i] > self.ui_time()
                && self.can_talk(i)
                && !self.director.owns(i)
                && !self.set.working(i)
                && self.people[i].hunter.is_none();
            let chat = (self.at_chat(i) || listening) && !self.mood.fire;
            if now - self.people[i].notice.observed_at > 35. {
                self.people[i].observation = None;
            }
            let before = self.people[i].pos;
            let mark = self.director.mark(i);
            let active = self.director.live() && mark.is_some();
            let paired = active && mark.unwrap().action == Gesture::Duet;
            let watching = if i < 8 {
                self.people[i].anxiety >= 60
            } else {
                self.r.tension >= crate::vigilance::HUNT
            };
            let danger = self.people[i].notice.startled(now).filter(|_| {
                !chat
                    && !self.mood.fire
                    && self.people[i].hunter.is_none()
                    && self.people[i].follow.is_none()
                    && !active
            });
            // Keep the route, but give a small snag one beat to register.
            // An emergency, a scene mark or a conversation takes precedence.
            let snagged = !chat
                && !watching
                && danger.is_none()
                && !self.mood.fire
                && !self.hunted()
                && mark.is_none()
                && !self.set.working(i)
                && self.people[i].hem_since.is_some_and(|at| now - at < 1.65);
            let destination = self.people[i].route.first().copied();
            let walking = !self.people[i].route.is_empty() && !chat && !snagged;
            let resting = if !walking
                && !snagged
                && !chat
                && !watching
                && mark.is_none()
                && !self.people[i].solo
                && self.people[i].hunter.is_none()
            {
                let notice = &self.people[i].notice;
                if let Some((point, gesture)) = self.people[i]
                    .errand
                    .and_then(|job| job.gaze.map(|p| (vec2(p.x, p.z), job.gesture())))
                {
                    Some((point, gesture))
                } else if let Some(p) = notice.glance.filter(|_| now < notice.glance_until) {
                    Some((p, Gesture::Watch))
                } else {
                    self.resting(i)
                }
            } else {
                None
            };
            let seated = self.people[i].seated;
            let playing = resting.is_some_and(|(_, g)| g == Gesture::Piano)
                && heading(self.people[i].yaw).dot(-Vec2::Y) > 0.999;
            // Resolve the sit/stand transition before starting a route or
            // turning to a guest. Keep the pelvis over the bench throughout.
            if seated > 0. && !playing && !paired {
                let a = &mut self.people[i];
                a.seated = (seated - DT * 2.55).max(0.);
                a.gesture = Gesture::Idle;
                continue;
            }
            if playing {
                self.people[i].yaw = PI;
                self.people[i].seated = (seated + DT * 1.76).min(1.);
            } else {
                self.people[i].seated = 0.;
            }
            if paired {
                let first = i == 0;
                let a = &mut self.people[i];
                a.pos = show.center + heading(show.yaw) * if first { -0.453 } else { 0.453 };
                a.yaw = show.yaw + if first { 0. } else { PI };
            } else if walking {
                let target = *self.people[i].route.last().unwrap();
                self.walk_actor(i, target);
            } else if let Some(p) = danger {
                self.people[i].turn(bearing(p - before), 9.);
            } else if let Some(who) = self.people[i].follow
                && !chat
                && !self.set.working(i)
            {
                let p = match who {
                    Follow::Player => self.camera.p,
                    Follow::Guest(j) => self.people[j].pos,
                };
                self.people[i].turn(bearing(p - before), 6.);
            } else if let Some(m) = mark.filter(|_| !chat) {
                self.people[i].turn(self.director.facing(m), 8.);
            } else if chat
                || watching
                || (self.people[i].speaking > now && self.camera.p.distance(before) < 3.5)
            {
                self.people[i].turn(bearing(self.camera.p - before), 10.);
            } else if self.people[i].solo {
                self.people[i].yaw += DT * 0.7;
            } else if let Some((target, _)) = resting {
                self.people[i].turn(bearing(target - before), 4.);
            }
            let (dodging, carry) = self.avoid_motion(i, before);
            let (before, carry) = if paired {
                (before, carry)
            } else {
                self.pass_guest(i, before, carry, destination)
            };
            let eye_target = if let Some(p) = danger {
                Some(xz(p, 3.15))
            } else if paired {
                let partner = show.center + heading(show.yaw) * if i == 0 { 0.453 } else { -0.453 };
                Some(xz(partner, if i == 0 { 1.733 } else { 1.589 }))
            } else if snagged {
                Some(xz(before + heading(self.people[i].yaw + 0.38) * 0.45, 0.12))
            } else if !walking
                && (chat
                    || (self.people[i].speaking > now && self.camera.p.distance(before) < 3.5)
                    || (watching && self.visible(before)))
            {
                Some(xz(self.camera.p, self.camera.eye))
            } else {
                self.people[i].errand.and_then(|job| job.gaze).or_else(|| {
                    resting.map(|(p, g)| {
                        if g == Gesture::Piano {
                            xz(p + Vec2::Y * 0.63, 1.07)
                        } else {
                            xz(p, 1.58)
                        }
                    })
                })
            };
            let a = &mut self.people[i];
            if let Some(target) = eye_target {
                a.look_at = target;
            }
            a.attention += (if eye_target.is_some() {
                1. - a.attention
            } else {
                -a.attention
            }) * (DT * 6.);
            let dist = (before + carry).distance(a.pos);
            let move_weight = if (dodging || walking && !paired) && dist > 0.00001 {
                1.
            } else {
                0.
            };
            // Use the same captured step in reverse when backing away.
            a.travel += if danger.is_some() && (a.pos - before).dot(heading(a.yaw)) < 0. {
                -dist
            } else {
                dist
            };
            a.gesture = if active && !walking {
                mark.unwrap().action
            } else {
                resting.map_or(Gesture::Idle, |(_, gesture)| {
                    if gesture == Gesture::Piano && !playing {
                        Gesture::Idle
                    } else {
                        gesture
                    }
                })
            };
            let social = a.speaking > now
                || (resting.is_some()
                    && !walking
                    && i % 3 != 2
                    && !self.mood.fire
                    && a.gesture == Gesture::Idle);
            a.gait += (move_weight - a.gait) * (DT * 13.);
            a.social += ((social as i32) as f32 - a.social) * (DT * 8.);
            a.applause += ((a.gesture == Gesture::Applause) as i32 as f32 - a.applause) * (DT * 7.);
            a.dance += ((a.solo && !walking) as i32 as f32 - a.dance) * (DT * 9.);
            a.alarm = self.mood.fire || watching || danger.is_some();
        }
    }
    fn present_to(&mut self, target: f64) {
        let ticks = target - self.ui_ticks;
        self.ui_ticks = target;
        // Like mouse look, arrow keys still turn between slow physics steps.
        let camera = self
            .excursion
            .as_mut()
            .map_or(&mut self.camera, |e| &mut e.camera);
        camera.yaw += self.input.turn * DT * 2.2 * ticks as f32;
    }
    pub fn advance(&mut self, dt: f64) {
        if !self.started
            || self.r.outcome != 0
            || matches!(self.mode, Mode::Paused | Mode::Notes(_))
            || !dt.is_finite()
            || dt <= 0.
        {
            return;
        }
        // Spend whole simulation ticks. Repeatedly subtracting fractional
        // real time can leave a timer one step short on large advances.
        let end = self.ui_ticks + dt * 60.;
        let mut left = self.step_fraction + dt * 60. * self.mood.time_scale;
        while left >= 1. - 1e-9 {
            let rate = self.mood.time_scale;
            left = (left - 1.).max(0.);
            self.present_to(end - left / rate);
            self.simulate();
            if self.r.outcome != 0 {
                return;
            }
            // A queued rule can change the rate for the rest of the frame.
            if self.mood.time_scale != rate {
                left *= self.mood.time_scale / rate;
            }
        }
        self.step_fraction = left;
        self.present_to(end);
    }
    /// Deterministic replay advances exactly one simulation tick.
    pub fn tick(&mut self) {
        if self.r.outcome == 0 {
            self.present_to(self.ui_ticks + 1.);
            self.simulate();
        }
    }
    fn simulate(&mut self) {
        self.step_no += 1;
        if self.step_no.is_multiple_of(2) {
            self.blood(0);
        }
        if self.r.outcome != 0 {
            return;
        }
        self.weather_clock += DT * self.mood.gravity.sqrt();
        if self.step_no.is_multiple_of(2) && !self.hotel.fountains.is_empty() {
            self.water.tick(self.mood.gravity);
        }
        self.fleet.advance(self.time());
        if let Some(w) = self.mood.environment.cascade {
            self.cascade_clock.step(&w, DT * self.mood.gravity.sqrt());
        }
        if self.move_excursion() {
            // The body at the return point still falls under gravity.
            self.velocity = Vec2::ZERO;
            let input = std::mem::take(&mut self.input);
            self.move_player();
            self.input = input;
        } else {
            self.move_player();
        }
        if self.step_no.is_multiple_of(4) {
            self.remember_faces();
        }
        self.step_conditions();
        self.equipment.tick();
        self.world.step(self.camera.p, self.feet, DT, self.time());
        if self.mood.fire != self.flame_origin().is_some() {
            self.fire_response();
        }
        if self.mood.fire && self.time() >= self.next_heat_route {
            self.replan();
            self.evacuate(false);
        }
        self.move_people();
        if self.mood.fire {
            self.mood.fire_site = self.flame_site();
        }
        if self.frame.is_some() {
            self.story_tick();
        }
        // A change can itself assemble a performance. Drain here, never
        // recursively from schedule(), and only in the active dream.
        if !self.queue.is_empty() && self.r.outcome == 0 {
            self.run_queue();
        }
        if self.step_no.is_multiple_of(9) && self.r.outcome == 0 {
            self.save_frame();
        }
    }
    pub fn view(&self) -> View<'_> {
        let mut points = if self.mood.dark {
            vec![]
        } else {
            self.hotel.bulbs.clone()
        };
        let mut foreground = Batch::default();
        if let (Some(h), Some(v)) = (
            self.mood.environment.lift,
            self.excursion.as_ref().and_then(|e| e.lift()),
        ) {
            h.draw(v, &mut foreground, &mut points);
        } else {
            crate::precipitation::precipitation(
                &mut points,
                &self.mood.weather(),
                self.viewpoint(),
                self.time(),
                self.weather_clock,
                self.hotel.footprint_site(),
                self.excursion.as_ref().map(|e| e.surface.as_ref()),
                self.hotel.uncovered,
            );
        }
        if let Some(stairs) = self.mood.environment.stairs {
            let climbing = self.excursion.as_ref().is_some_and(|e| e.on_stair());
            let eye = if climbing {
                self.viewpoint().p
            } else {
                stairs.spawn().0
            };
            let first = points.len();
            stairs.draw(eye, &mut foreground, &mut points);
            // This chart has its own notion of up. Keep its geometry and
            // lamp halos rigid even while the street below is folding.
            for i in foreground.opaque.values_mut().flatten() {
                i.motion[3] = -1.;
            }
            for light in &mut points[first..] {
                light.pos[3] = 0.5;
            }
        }
        if let Some(m) = self.mood.environment.mobius {
            m.above(self.bend())
                .draw(&mut foreground, &mut points, self.time());
        }
        if let Some(s) = self.mood.environment.strata {
            s.above(self.bend())
                .draw(&mut foreground, &mut points, self.weather_clock);
        }
        if let Some(w) = self.mood.environment.cascade {
            self.cascade_clock.draw(&w, &mut foreground, &mut points);
        }
        if let Some(trip) = &self.excursion {
            trip.spray(self.mood.environment.sky.daylight, &mut points);
        }
        self.fleet.draw(&mut foreground);
        self.layer_view(&mut foreground, &mut points);
        self.glints(&mut points);
        crate::effects::construction(&mut points, &self.construction, self.ui_tick());
        self.world.draw(&mut foreground, &mut points, self.time());
        for dragon in &self.hotel.dragons {
            dragon.draw(&mut foreground, &mut points, self.time());
        }
        let flash = ((self.director.flash_until - self.time()) / 0.14).clamp(0., 1.);
        View {
            hand: (self.started && self.equipment.ready() && self.r.outcome == 0).then_some((
                &self.equipment,
                self.stride,
                self.pace,
            )),
            bend: self.bend(),
            climbing: self.excursion.as_ref().is_some_and(|e| e.detached()),
            reflection_y: self
                .mood
                .environment
                .cascade
                .filter(|_| self.excursion.as_ref().is_some_and(|e| e.aqueduct()))
                .map_or(0., |w| w.base_y),
            flux: self
                .construction
                .flux
                .optics(self.ui_tick(), self.mode == Mode::Chat(Channel::Architect)),
            venue: std::borrow::Cow::Borrowed(&self.hotel),
            environment: std::borrow::Cow::Borrowed(&self.mood.environment),
            present: self.set.present,
            depth: self.set.depth,
            lamp: self.set.lamp,
            transition: ((self.set.transition - self.ui_time()) / 0.85).clamp(0., 1.),
            camera: self.viewpoint(),
            zoom: if self.set.depth == Depth::Hotel && self.mood.environment.mezzanine {
                1. - 0.23 * crate::mezzanine::optics(self.viewpoint())
            } else {
                1.
            },
            preferred_mirror: self
                .set
                .shoot
                .as_ref()
                .and_then(|s| s.marks.mirror.map(Vec2::from_array)),
            lens_focus: 0.,
            time: self.time(),
            revision: self.hotel.revision,
            foreground,
            cast: std::array::from_fn(|i| self.people[i].motion),
            visitors: if let (Some(e), Some(s)) = (&self.excursion, self.mood.environment.strata)
                && e.on_strata()
            {
                e.visitors(s.above(self.bend()), self.time())
            } else if self.set.depth == Depth::Hotel
                && self.mood.environment.mezzanine
                && self.excursion.as_ref().is_none_or(|e| e.on_mezzanine())
            {
                crate::mezzanine::visitors(&self.people, self.time())
            } else {
                Vec::new()
            },
            show: self.director.pose(),
            dark: self.mood.dark,
            basin: (!self.hotel.fountains.is_empty())
                .then_some(std::borrow::Cow::Borrowed(self.water.slopes.as_slice())),
            flow: self.weather_clock,
            snow: self.mood.weather().snow(),
            rain: self.mood.weather().rain(),
            disturbance: self
                .excursion
                .as_ref()
                .and_then(|e| e.disturbance())
                .map(std::borrow::Cow::Borrowed),
            #[cfg(test)]
            wakes: self.excursion.as_ref().map_or([[0.; 4]; 6], |e| e.wakes()),
            gravity: self.mood.gravity,
            fire: self.flame_origin(),
            flash: if self.excursion.is_some() { 0. } else { flash },
            tension: self.r.tension as f32 * 0.01,
            points,
        }
    }
}
