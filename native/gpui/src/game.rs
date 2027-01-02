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
    navigation::{BODY_HEIGHT, FOOT_RADIUS, Routes, STEP_DOWN, Solid},
    stage::{Camera, View},
    wardrobe::{CAST, Motion, stance, waltz},
};
use anyhow::{Result, ensure};
use dream_layers::Depth;
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};
use std::{
    collections::BTreeSet,
    f32::consts::PI,
    ops::{Deref, DerefMut},
};

mod body;
mod bump;
mod faces;
mod optics;
mod poses;
pub(crate) mod regard;
pub(crate) mod traces;
mod unrest;
pub(crate) use body::{BALL, Body, Footing, Shoe, Stance, slide};

pub const DT: f32 = 1. / 60.;
#[derive(Default, Clone, Copy, Debug)]
pub struct Input {
    pub forward: f32,
    pub right: f32,
    pub turn: f32,
    pub sprint: bool,
    pub crouch: bool,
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
    release: Option<f32>,
    slot: usize,
    direction: Vec2,
    blows: usize,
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
    pub(crate) regard: regard::Regard,
    /// Too shocked to turn on the player before this.
    pub(crate) shaken: f32,
    /// Turn rate, carried between ticks only while something asks for a turn.
    pub(crate) spin: f32,
    pub(crate) turning: bool,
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
        if path.is_empty() {
            self.speed = 0.;
            self.push = 0.;
        }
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
        let left = diff.sin().atan2(diff.cos());
        // A body has to be started round and stopped again. Half a turn takes
        // three or four steps, or two when something has frightened them.
        let urgent = self.alarm || self.hunter.is_some() || self.reaction.is_some();
        let (top, gain) = if urgent { (4.5, 30.) } else { (2.6, 12.) };
        let pace = (2. * gain * left.abs()).sqrt().min(top);
        let want = left.signum() * pace.min(rate.min(7.) * left.abs());
        let grip = if want * self.spin < self.spin * self.spin {
            3. * gain
        } else {
            gain
        };
        self.spin += (want - self.spin).clamp(-grip * DT, grip * DT);
        self.yaw += self.spin * DT;
        self.turning = true;
    }
    pub(crate) fn accelerate(&mut self, speed: f32) {
        let push = (speed - self.speed) / DT;
        self.push += (push.clamp(-6., 6.) - self.push) * (DT * 9.);
        self.speed = speed;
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
fn cast(seed: u32, nav: &Routes, set: &Set, mood: &Mood, groups: &[Vec2]) -> [Person; CAST] {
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
    let seats = crate::crowd::seating(seed, groups);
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
        } else if let Some((at, ..)) = start {
            (at, bearing(-at))
        } else if let Some(&at) = starts.get(i) {
            let pos = nav.nearest(at);
            (pos, if i == 0 { 0. } else { bearing(-pos) })
        } else {
            crate::crowd::table_party(nav, groups, &occupied, seed, seats[i])
        };
        occupied.push(p);
        let delay = crate::geometry::hash(seed as usize + i);
        Person {
            fallen: false,
            motion: Motion {
                pos: p,
                floor: start.map_or(0., |s| s.3),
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
            regard: Default::default(),
            shaken: 0.,
            spin: 0.,
            turning: false,
        }
    })
}

pub struct Game {
    pub frame: Option<Box<Journey>>,
    pub sandbox: bool,
    pub dives: crate::memory::Dives,
    pub set: Set,
    pub dream: Dream,
    pub r: Reception,
    pub mood: Mood,
    pub(crate) history: crate::history::History,
    pub hotel: Hotel,
    pub world: Dynamics,
    pub nav: Routes,
    pub people: [Person; CAST],
    pub(crate) party: crate::party::Party,
    pub camera: Camera,
    pub equipment: crate::equipment::Equipment,
    optics: optics::Optics,
    pub excursion: Option<crate::outdoors::Excursion>,
    pub input: Input,
    pub feet: f32,
    stance: Stance,
    pub director: Director,
    pub queue: crate::queue::Queue,
    pub(crate) sounds: crate::sound::SoundLog,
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
    pub mind: crate::mind::Mind,
    pub opened: BTreeSet<String>,
    /// True once the layer's subconscious safe or darkroom strongbox has been
    /// cracked open using a dream power (Architect edit, blast, tool, or physics bend).
    pub safe_opened: bool,
    pub safe_discovered: bool,
    clock_warned: u8,
    pub guess_at: f32,
    pub hits: u32,
    pub(crate) unrest: unrest::Unrest,
    pub(crate) traces: traces::Traces,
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
    pub(crate) liquid: Option<Box<crate::liquid::Liquid>>,
    pub(crate) weather_clock: f32,
    rng: u32,
    pub(crate) velocity: Vec2,
    pub(crate) lift: f32,
    pub(crate) body: Body,
    /// Last contact that a guest has already felt.
    felt: u64,
    /// Keep the lens level: no gait, lean or breath in the picture.
    pub steady: bool,
    poses: poses::Poses,
    // Both clocks belong to this layer and freeze on pause or descent.
    ui_ticks: f64,
    step_fraction: f64,
}

impl Game {
    pub fn new(seed: u32) -> Result<Self> {
        Self::load(seed, Depth::Hotel, None)
    }
    pub(crate) fn load(seed: u32, depth: Depth, parent: Option<&Dynamics>) -> Result<Self> {
        Self::load_scene(seed, Set::new(depth), parent)
    }
    pub(crate) fn load_scene(seed: u32, set: Set, parent: Option<&Dynamics>) -> Result<Self> {
        let depth = set.depth;
        let dream = Dream::new(seed);
        let mut mood = Mood::new(&dream);
        if let Some(room) = set.room() {
            use crate::environment::Environment;
            use dream_layers::SceneStyle;
            let profile = match (set.memory, room.style) {
                (Some(world), _) => Environment::customized(&room.host, &world.environment),
                (None, SceneStyle::Rail) => Environment::profile("rail"),
                (None, SceneStyle::Conservatory) => Environment::profile("conservatory"),
                (None, SceneStyle::Pavilion) => Environment::profile("pavilion"),
            };
            mood.origin = Some(profile);
            mood.environment = profile.clone();
            mood.props.clear();
            mood.snow = if depth == Depth::Platform { 0.28 } else { 0. };
            if let Some(world) = set.memory {
                mood.snow = world.snow;
                if let Some(panel) = world.panel() {
                    let mut wall = Prop::new("wall", panel.x, panel.y);
                    wall.house = true;
                    let floor = world.place_floor("seam");
                    wall.finish.lift = (floor > 0.).then_some(floor);
                    mood.props.push(wall);
                }
            }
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
        let people = cast(seed, &nav, &set, &mood, hotel.spots.groups);
        let r = Reception::new(
            dream.answer,
            if set.room().is_some() {
                86400
            } else {
                dream.program().seconds
            },
        );
        let mut director = Director::new(&dream);
        if set.room().is_some() {
            director.pending.clear();
        }
        let intro = format!("{}\n{}", dream.mission().intro, dream.mission().lead);
        let mut game = Self {
            set,
            frame: None,
            sandbox: false,
            dives: Default::default(),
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
            party: Default::default(),
            r,
            director,
            queue: Default::default(),
            sounds: Default::default(),
            alarm: None,
            construction: Default::default(),
            camera,
            equipment: Default::default(),
            optics: Default::default(),
            excursion: None,
            input: Input::default(),
            mode: Mode::Play,
            started: false,
            feet: 0.,
            stance: Stance::default(),
            velocity: Vec2::ZERO,
            body: Body::default(),
            felt: 0,
            steady: false,
            poses: Default::default(),
            lift: 0.,
            notes: vec![],
            dialogue: Default::default(),
            mind: Default::default(),
            opened: BTreeSet::new(),
            safe_opened: false,
            safe_discovered: false,
            clock_warned: 0,
            guess_at: 0.,
            hits: 0,
            unrest: Default::default(),
            traces: Default::default(),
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
            liquid: None,
            weather_clock: 0.,
            rng: seed,
            ui_ticks: 0.,
            step_fraction: 0.,
        };
        game.init_party();
        Ok(game)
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
        self.unrest.searching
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
    #[cfg(test)]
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
                && (a.floor - self.feet).abs() < 2.2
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
            && !self.people[i].frozen()
            && (self.people[i].floor - self.feet).abs() < 2.2
            && self.camera.p.distance(self.people[i].pos) < 3.5
            && self.visible_at(self.people[i].pos, self.people[i].floor)
    }
    pub fn focus_hint(&self, i: usize) -> &'static str {
        if self.people[i].frozen() {
            "       Frozen in stasis"
        } else if self.can_talk(i) {
            if self.next_host() == Some(i) {
                "       E   Talk       F   Enter dream"
            } else if self.set.memory.is_some() && self.dives.depth() >= self.dives.limit() {
                "       E   Talk       R   Wake"
            } else {
                "       E   Talk"
            }
        } else {
            ""
        }
    }
    pub fn talk_target(&self) -> std::result::Result<usize, String> {
        match self.focus() {
            Some(i) if self.people[i].frozen() => Err(format!("{} is frozen in stasis.", NAMES[i])),
            Some(i) if self.can_talk(i) => Ok(i),
            _ => Err("Walk closer and face a named guest.".into()),
        }
    }
    pub fn at_chat(&self, i: usize) -> bool {
        self.mode == Mode::Chat(Channel::Guest(i))
    }
    pub fn start(&mut self) {
        if self.r.outcome != 0 || !self.ready_to_start() {
            return;
        }
        self.started = true;
        self.mode = Mode::Play;
    }
    pub fn mode(&mut self, mode: Mode) {
        if let Some(e) = &mut self.excursion {
            e.stop();
        }
        self.release_trigger();
        self.mode = mode;
        self.dialogue.page = 0;
        self.velocity = Vec2::ZERO;
        self.input = Input::default();
    }
    pub fn jump(&mut self) {
        if let Some(e) = &mut self.excursion {
            return e.jump(&self.fleet);
        }
        let ground = self
            .nav
            .support_floor(self.camera.p, self.feet, FOOT_RADIUS);
        let footing = (self.feet <= ground + 1e-4
            || self.fleet.supported(self.camera.p, self.feet))
            && self.lift == 0.;
        self.body.jump(footing, &mut self.lift);
    }
    pub const MOUSE_SCALE: f32 = 0.0032;
    pub fn look(&mut self, dx: f32, dy: f32) {
        let camera = self
            .excursion
            .as_mut()
            .map_or(&mut self.camera, |e| &mut e.camera);
        if dx != 0. || dy != 0. {
            self.optics.steer();
        }
        let scale = Self::MOUSE_SCALE / self.optics.power();
        camera.yaw -= dx * scale;
        camera.pitch = (camera.pitch - dy * scale).clamp(-1.35, 1.35);
    }
    pub fn answer(&mut self, i: usize) {
        if self.sandbox || self.frame.is_some() || self.set.memory.is_some() {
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
    pub(crate) fn story_sound(
        &mut self,
        kind: crate::sound::SoundKind,
        at: glam::Vec3,
        range: f32,
        volume: f32,
        pitch: f32,
    ) {
        let cue = crate::sound::SoundCue {
            kind,
            at: Some(at.to_array()),
            slot: None,
            range,
            volume,
            pitch,
        };
        let detached = self.excursion.as_ref().is_some_and(|e| e.detached());
        self.sounds.push(self.time(), cue, at, None, detached);
    }
    pub fn ending(&self) -> String {
        if self.set.memory.is_some() {
            return "The memory breaks.".into();
        }
        if self.frame.is_some() {
            return match self.r.outcome {
                1 => crate::journey::SCRIPT.complete.clone(),
                2 => "The dream collapsed.".into(),
                3 => crate::journey::SCRIPT.missed.clone(),
                _ => String::new(),
            };
        }
        let endings = &self.dream.mission().endings;
        let authored = match self.r.outcome {
            1 => &endings.won,
            2 => &endings.collapsed,
            3 => &endings.timeout,
            _ => return String::new(),
        };
        if !authored.is_empty() {
            return self.dream.fill(authored);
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
        if self.sandbox || self.r.outcome != 0 {
            return;
        }
        let previous = self.r.tension;
        self.r.step(event);
        if self.r.outcome != 0 {
            self.mode(Mode::Play);
            self.record(
                if self.set.memory.is_some() {
                    "Kick"
                } else {
                    "End"
                },
                &self.ending(),
            );
            self.say(self.ending(), 1e4);
            return;
        }
        if self.r.tension > previous {
            self.attention_rises();
        }
        if self.r.tension < crate::vigilance::HUNT {
            return;
        }
        self.turn_crowd();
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
        self.optics.steer();
        self.camera.yaw += link.yaw;
        self.velocity = link.vector(self.velocity);
        self.unrest.cross(link);
        self.body.cross(link);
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
        let foot = FOOT_RADIUS;
        let count = walk_steps(d);
        let mut step = d / count as f32;
        let passages = self.crossings;
        let mut travel = 0.;
        for _ in 0..count {
            let start = self.camera.p;
            let start_feet = self.feet;
            slide(step, |part, probe| {
                let current = self.camera.p;
                let p = current + part;
                // A jump can clear a swing, but never leaves the capsule inside
                // furniture when gravity draws it back to the floor.
                // Once our feet clear a sill, the landing can be lower.
                // Keep altitude for a jump, a vehicle or a portal crossing.
                let floor = self.nav.support_floor(p, self.feet, foot);
                let descend = floor < self.feet
                    && floor >= self.feet - STEP_DOWN
                    && self.lift == 0.
                    && passages == self.crossings
                    && self.feet <= self.nav.support_floor(current, self.feet, foot) + 1e-4
                    && !self.fleet.supported(current, self.feet);
                let next_feet = if descend { floor } else { self.feet.max(floor) };
                let clear = next_feet <= self.headroom_at(p, next_feet, self.player_height())
                    && self.doorway_clear(p, next_feet)
                    && self
                        .nav
                        .player(p, if floor <= Solid::STEP_OVER { 0. } else { floor })
                    && self.nav.player(p, next_feet)
                    && self.people.iter().enumerate().all(|(i, a)| {
                        // Someone barring the way is not a corner to slip around.
                        !self.alive(i)
                            || (a.floor - next_feet).abs() >= BODY_HEIGHT
                            || probe && (a.hunter.is_some() || self.unrest.intercepted(i))
                            || p.distance(a.pos)
                                >= self.personal_space(i).min(current.distance(a.pos))
                    });
                if clear && !probe {
                    self.camera.p = p;
                    self.feet = next_feet;
                }
                clear
            });
            let end = self.camera.p;
            if start == end {
                continue;
            }
            if let Some((link, c)) = crate::portal::nearest(
                &self.mood.environment.portals,
                xz(start, start_feet),
                xz(end, self.feet),
                0.22,
                1.77,
            ) {
                if !self.cross_player(link, c) {
                    self.camera.p = start;
                    self.feet = start_feet;
                    break;
                }
                step = link.vector(step);
            } else if self.crossings != passages && self.fleet.active() {
                // The usual whole-tick vehicle sweep cannot span two rooms.
                // Check each remaining sprint step in the destination instead.
                let Some((feet, lift)) =
                    self.portal_landing(xz(start, start_feet), xz(end, self.feet), None, self.lift)
                else {
                    self.camera.p = start;
                    self.feet = start_feet;
                    break;
                };
                self.feet = feet;
                self.lift = lift;
            }
            travel += start.distance(end);
        }
        travel
    }
    pub(crate) fn player_height(&self) -> f32 {
        self.stance.eye() + 0.15
    }
    pub(crate) fn headroom(&self, p: Vec2) -> f32 {
        self.headroom_at(p, self.feet, self.player_height())
    }
    pub(crate) fn headroom_at(&self, p: Vec2, feet: f32, height: f32) -> f32 {
        use dream_layers::SceneStyle;
        let ceiling = match self.set.room().map(|r| r.style) {
            // The old hotel profile describes only ground-floor doorways.
            None if feet > Solid::STEP_OVER
                && (!self.nav.stairs.is_empty()
                    || self.nav.support_floor(p, feet, FOOT_RADIUS) > Solid::STEP_OVER) =>
            {
                12.5
            }
            None => headroom(p),
            Some(SceneStyle::Rail) => 2.86 + (1. - (p.x / 7.29).powi(2)).max(0.).sqrt() * 4.37,
            Some(SceneStyle::Conservatory) => {
                1.81 + (1. - (p.x / 5.29).powi(2)).max(0.).sqrt() * 3.3
            }
            Some(SceneStyle::Pavilion) => 12.5,
        };
        let ceiling = self
            .nav
            .ceiling_above(p, feet, FOOT_RADIUS)
            .map_or(ceiling, |bottom| ceiling.min(bottom - height));
        self.mood
            .environment
            .portals
            .iter()
            .flat_map(crate::portal::Pair::doors)
            .map(|door| door.headroom(p))
            .fold(ceiling, f32::min)
    }
    fn move_player(&mut self) {
        let foot = FOOT_RADIUS;
        let start = self.camera;
        let fall = -self.lift;
        let at = xz(self.camera.p, self.feet);
        let prev_ground = self.nav.support_floor(self.camera.p, self.feet, foot);
        let grounded_floor = self.feet <= prev_ground + 1e-4 && self.lift == 0.;
        let f = heading(self.camera.yaw);
        self.stance.step(self.input.crouch);
        let footing = grounded_floor || self.fleet.supported(self.camera.p, self.feet);
        self.body.push(
            &mut self.velocity,
            vec2(f.y, -f.x) * self.input.right - f * self.input.forward,
            self.stance,
            self.input.sprint,
            footing,
            1.,
        );
        self.body.land(footing, &mut self.lift);
        if self.lift != 0. || self.feet > prev_ground {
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
            if self.feet <= prev_ground {
                self.feet = prev_ground;
                self.lift = 0.;
            }
        }
        if self.feet < BODY_HEIGHT
            && self
                .world
                .bump(self.camera.p, self.velocity, DT, self.mood.gravity)
        {
            self.record("Physics", "The player knocked over a candelabra.");
            self.signal_from(self.camera.p, "The stranger knocks over a candelabra.");
            self.replan();
        }
        let before = self.camera.p;
        let passages = self.crossings;
        let delta = self.velocity * DT + self.unrest.shove_step(self.time());
        let walked = if delta.length_squared() > 1e-9 {
            self.walk(delta)
        } else {
            0.
        };
        let lost = before + delta - self.camera.p;
        if passages == self.crossings && lost.length() > 0.35 * delta.length() {
            self.bump(lost);
        }
        let ground = self.nav.support_floor(self.camera.p, self.feet, foot);
        if self.feet < ground {
            self.feet = ground.min(self.headroom(self.camera.p).max(0.));
            if self.lift < 0. {
                self.lift = 0.;
            }
        } else if grounded_floor
            && self.lift == 0.
            && self.feet > ground
            && self.feet - ground <= STEP_DOWN
            && passages == self.crossings
            && !self.fleet.supported(self.camera.p, self.feet)
        {
            self.feet = ground;
        }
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
                            self.feet = h.max(ground);
                            self.lift = 0.;
                        }
                    }
                } else if self
                    .nav
                    .player(next.xz(), self.nav.support_floor(next.xz(), next.y, foot))
                    && self.nav.player(next.xz(), next.y)
                    && self.doorway_clear(next.xz(), next.y)
                    && self.nav.line(at + glam::Vec3::Y, next + glam::Vec3::Y)
                {
                    self.camera.p = next.xz();
                    let next_ground = self.nav.support_floor(next.xz(), next.y, foot);
                    self.feet = next.y.clamp(
                        next_ground,
                        self.headroom_at(next.xz(), next.y, self.player_height())
                            .max(next_ground),
                    );
                }
            }
        }
        let ground = self.nav.support_floor(self.camera.p, self.feet, foot);
        let air = self.feet - ground;
        let air = if air < 1e-4 || carried || self.fleet.supported(self.camera.p, self.feet) {
            0.
        } else {
            air
        };
        // A ride moves the body without a step.
        let travel = if air > 0. {
            0.
        } else if carried || self.crossings != passages {
            walked
        } else {
            before.distance(self.camera.p)
        };
        self.camera.eye = self.stance.eye() + self.feet;
        self.body.step(
            start,
            self.camera,
            self.stance,
            Footing {
                soles: self.feet,
                head: self.stance.eye(),
                air,
                fall,
                travel,
                gravity: self.mood.gravity,
                ground: &|p| {
                    self.nav
                        .support_floor(p, self.feet, 0.05)
                        .max(crate::wardrobe::footing(p))
                },
            },
        );
    }
    pub fn safe_floor(&self) -> f32 {
        self.set
            .memory
            .map_or(0., |world| world.place_floor("memory"))
    }
    /// Physical strike point, above the finished floor.
    pub fn safe_position_3d(&self) -> Option<Vec3> {
        let offset = if self.set.memory.is_some() {
            1.25
        } else {
            0.25
        };
        Some(xz(self.safe_position()?, self.safe_floor() + offset))
    }
    /// Targetable safe, or its position for the sound of an opened lock.
    pub fn safe_position(&self) -> Option<Vec2> {
        if let Some(world) = self.set.memory {
            // This also feeds the Architect prompt and the local blast target.
            return (self.safe_opened || self.sees_vault(world, 3.)).then(|| world.mark());
        }
        if self.has_strongbox() && (self.safe_opened || self.feet < 2.2) {
            return Some(vec2(23.395, -1.75));
        }
        None
    }
    pub(crate) fn has_strongbox(&self) -> bool {
        self.set.room().is_none() && self.frame.is_none() && self.dream.index == 1
    }
    /// True while a subconscious safe (in a personal dream) or the Level 2
    /// darkroom strongbox is still sealed and waiting for a dream power to crack it.
    pub fn has_sealed_safe(&self) -> bool {
        !self.safe_opened && (self.set.memory.is_some() || self.has_strongbox())
    }
    /// Crack the active layer's safe if a genuine dream-shaping edit or tool hit
    /// affects it, alerting nearby subconscious projections.
    pub(crate) fn maybe_breach_safe(
        &mut self,
        sites: &[Vec2],
        global_bend: bool,
        facts: &mut crate::perception::Changes,
    ) -> bool {
        if !self.has_sealed_safe() || (self.feet - self.safe_floor()).abs() >= 2.2 {
            return false;
        }
        let in_memory = self.set.memory.is_some();
        let floor = self.safe_floor();
        let pos = if let Some(world) = self.set.memory {
            if !self.sees_vault(world, 3.) && !self.vault_passage_open(world) {
                return false;
            }
            world.mark()
        } else {
            let Some(pos) = self.safe_position() else {
                return false;
            };
            if !global_bend
                && self.camera.p.distance(pos) >= 8.5
                && !sites.iter().any(|&s| s.distance(pos) < 6.5)
            {
                return false;
            }
            pos
        };
        self.safe_opened = true;
        self.reveal_vault("The vault is open. Recover the keepsake.");
        let line = if in_memory {
            self.rush_vault(xz(pos, floor + 1.25), floor);
            "The subconscious safe breaks open — the memory inside is exposed."
        } else {
            "The darkroom strongbox breaks open — the receipt inside is exposed."
        };
        facts.at(pos, 0.45, line.into());
        facts.impact(crate::vigilance::Impact::Odd);
        self.emit_sound(
            crate::sound::SoundCue {
                kind: crate::sound::SoundKind::Metal,
                at: Some(
                    crate::data::xz(pos, floor + if in_memory { 1.25 } else { 0.25 }).to_array(),
                ),
                slot: None,
                range: 14.,
                volume: 0.9,
                pitch: if in_memory { 0.6 } else { 0.88 },
            },
            facts,
        );
        self.record("Safe", line);
        true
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
            let at = xz(self.camera.p, self.camera.eye);
            let (kind, pitch) = if key.starts_with("memory/")
                || matches!(key, "observed" | "confidence" | "memory" | "idea")
            {
                (crate::sound::SoundKind::Bell, 1.16)
            } else {
                (crate::sound::SoundKind::Click, 1.06)
            };
            self.story_sound(kind, at, 8., 0.52, pitch);
            let caption = if self.set.memory.is_some() {
                if self.dives.depth() < self.dives.limit() {
                    format!(
                        "{line}\nSaved to Notes (N)   ·   F   Dive deeper   ·   R   Wake to {}",
                        self.dives.parent()
                    )
                } else {
                    format!(
                        "{line}\nSaved to Notes (N)   ·   R   Wake to {}",
                        self.dives.parent()
                    )
                }
            } else if self.frame.is_none() {
                format!("{line}\nSaved to Notes   ·   Press N to review clues or name the culprit")
            } else {
                line
            };
            self.say(caption, 8.);
        }
    }
    pub fn go(&mut self, i: usize, target: Vec2, activity: &str, wait: f32) -> bool {
        self.go_3d(i, xz(target, 0.), activity, wait)
    }
    pub fn go_3d(&mut self, i: usize, target: Vec3, activity: &str, wait: f32) -> bool {
        if !self.alive(i) || self.people[i].frozen() {
            return false;
        }
        let origin = self.party.route_origin(i).unwrap_or(self.people[i].pos);
        let Some(path) = self.nav.path_3d(
            self.nav.route_position(origin, self.people[i].floor),
            target,
        ) else {
            return false;
        };
        let until = self.time() + wait;
        self.people[i].direct(path, activity, until);
        self.people[i].intent.goal_floor = target.y;
        if i < 8 {
            self.record(
                NAMES[i],
                &format!("{activity} → {}", self.area_label(target.xz())),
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
                || self.people[i].frozen()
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
            let (target, feet) = match who {
                Follow::Player => (self.camera.p, self.feet),
                Follow::Guest(j) => (self.people[j].pos, self.people[j].floor),
            };
            // A moving guest changes course. Follow to their visible side,
            // not an old waypoint or a point across a thin partition.
            if (self.step_no + i as u32).is_multiple_of(18) {
                let p = self.people[i].pos;
                let from = self.nav.route_position(p, self.people[i].floor);
                let floor = self.nav.route_position(target, feet).y;
                let visible = |q, y: f32| {
                    (y - floor).abs() < 0.8
                        && self.nav.line(xz(q, y + 1.5), xz(target, floor + 1.5))
                };
                if p.distance(target) < 1.87 && visible(p, from.y) {
                    self.people[i].route.clear();
                } else if self.people[i].route.first().is_none_or(|&q| {
                    q.distance(target) > 2.15 || !visible(q, self.people[i].intent.goal_floor)
                }) {
                    let trail = target + (p - target).normalize_or_zero() * 1.33;
                    if let Some(goal) = self.landing_3d_where(i, xz(trail, floor), 2.85, |q| {
                        (1.06..=2.12).contains(&q.distance(target)) && visible(q, floor)
                    }) {
                        self.people[i].route = self.nav.path_3d(from, goal).unwrap_or_default();
                        self.people[i].intent.goal_floor = floor;
                    }
                }
            }
            return;
        }
        if self.director.owns(i)
            || now < self.people[i].directed
            || self.mood.fire
            || self.people[i].notice.startled(now).is_some()
            || self.people[i]
                .reaction
                .is_some_and(|r| r.live || r.threat > 0.)
        {
            return;
        }
        self.seek_shelter(i);
        if now < self.people[i].next || (self.mood.dark && self.director.waiting_in_dark(i, now)) {
            return;
        }
        if self.set.shoot.is_some() && self.set.stepped_aside[i] {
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
        self.tick_secret_check();
        self.watch();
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
            if self.people[i].frozen() {
                continue;
            }
            if !self.set.working(i) {
                let p = &mut self.people[i];
                p.lean -= p.lean.clamp(-DT * 4., DT * 4.);
            }
            self.pursue(i);
            if self.r.outcome != 0 {
                return;
            }
            let observing = self.unrest.looks(i, now) && !self.rapt(i);
            let search = self.unrest.investigation(i, self.people[i].epoch, now);
            if search.is_none()
                && !observing
                && !self.party.is_waiter(i)
                && !self.party.is_seated_or_claiming(i)
            {
                self.choose(i);
            }
            if self.party.is_chair_seated(i) {
                let regard = self.regard(i);
                if self.step_chair_motion(i, now, regard) {
                    self.people[i].nod(now);
                    continue;
                }
            }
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
            let mut facing = self.people[i].yaw;
            let telling = self.people[i].speaking > now
                && self.camera.p.distance(before) < 3.5
                && !self.rapt(i);
            let mark = self.director.mark(i);
            let active = self.director.live() && mark.is_some();
            let paired = active && mark.unwrap().action == Gesture::Duet;
            let hunting = self.active_hunter(i);
            let watching = observing
                || (i < NAMES.len() && self.people[i].anxiety >= 60 || hunting)
                    && self.sight_of_player(i);
            let danger = self.people[i].notice.startled(now).filter(|_| {
                !chat
                    && !self.mood.fire
                    && !hunting
                    && self.people[i].follow.is_none()
                    && !self.people[i].reaction.is_some_and(|r| r.fleeing)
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
            // Nobody's feet move on the same beat as their neighbour's.
            let lag = 0.04 + 0.3 * crate::geometry::hash(self.dream.seed as usize + i * 211);
            let n = &mut self.people[i].notice;
            n.glancing = if n.glance.is_some() && now < n.glance_until {
                n.glancing + DT
            } else {
                0.
            };
            let destination = self.people[i].route.first().copied();
            let walking = !self.people[i].route.is_empty()
                && !chat
                && !snagged
                && !search.is_some_and(|(_, paused)| paused)
                && (!observing || self.unrest.intercepted(i));
            let resting = if !walking
                && !snagged
                && !chat
                && danger.is_none()
                && !watching
                && mark.is_none()
                && !self.people[i].solo
                && self.people[i].hunter.is_none()
                && self.people[i].collapse == 0.
            {
                let notice = &self.people[i].notice;
                if let Some((point, gesture)) = self.people[i]
                    .errand
                    .and_then(|job| job.gaze.map(|p| (vec2(p.x, p.z), job.gesture())))
                {
                    Some((point, gesture))
                } else if let Some(p) = notice.glance.filter(|_| notice.glancing > lag) {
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
                let a = &mut self.people[i];
                (a.pos, a.yaw) = waltz::place(&show, i == 0);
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
            } else if let Some(h) = self.people[i].hunter.as_ref().filter(|h| h.swing.is_some()) {
                let yaw = bearing(h.direction);
                self.people[i].turn(yaw, 12.);
            } else if chat || watching || telling {
                self.people[i].turn(bearing(self.camera.p - before), 10.);
            } else if let Some((at, _)) = search {
                self.people[i].turn(bearing(at.xz() - before), 9.);
            } else if self.people[i].solo {
                self.people[i].yaw += DT * 0.7;
            } else if let Some((target, _)) = resting {
                self.people[i].turn(bearing(target - before), 4.);
            }
            if paired {
                self.people[i].accelerate(0.);
            } else if !walking {
                self.coast(i);
            }
            let (dodging, carry) = self.avoid_motion(i, before);
            let (before, carry) = if paired {
                (before, carry)
            } else {
                self.pass_guest(i, before, carry, destination, &mut facing)
            };
            let aware = search.is_none()
                && danger.is_none()
                && !paired
                && !chat
                && !watching
                && mark.is_none()
                && !self.mood.fire
                && !self.set.working(i)
                && !self.people[i].burning()
                && self.people[i].collapse == 0.
                && !self.people[i]
                    .reaction
                    .is_some_and(|r| r.loud || r.witnessed);
            let regard = if aware { self.regard(i) } else { None };
            let party_cue = self.party.cues[i];
            let eye_target = if let Some(p) = danger {
                // Whatever has just appeared is tall. The player is not.
                let near = p.distance(self.camera.p) < 0.8;
                let above = if near { self.camera.eye } else { 3.15 };
                Some(
                    self.people[i]
                        .reaction
                        .map_or_else(|| xz(p, above), |r| r.at),
                )
            } else if paired {
                let (partner, _) = waltz::place(&show, i != 0);
                Some(xz(partner, if i == 0 { 1.733 } else { 1.589 }))
            } else if snagged {
                Some(xz(before + heading(self.people[i].yaw + 0.38) * 0.45, 0.12))
            } else if !walking && (chat || telling || watching) {
                Some(xz(self.camera.p, self.camera.eye))
            } else if let Some((at, _)) = search {
                Some(at)
            } else if regard.is_some() {
                regard
            } else if let Some(job_gaze) = self.people[i].errand.and_then(|job| job.gaze) {
                Some(job_gaze)
            } else if !walking && mark.is_none() && party_cue.look.is_some() {
                party_cue.look
            } else {
                resting.map(|(p, g)| {
                    if g == Gesture::Piano {
                        xz(p + Vec2::Y * 0.63, 1.07)
                    } else {
                        xz(p, 1.58)
                    }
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
            // The stride shortens into a stop, so the feet close as they slow.
            let move_weight = if paired || dist <= 0.00001 {
                0.
            } else if dodging || a.push > -0.4 {
                1.
            } else {
                (a.speed / 0.6).min(1.)
            };
            // Use the same captured step in reverse when backing away.
            let dist = dist / crate::wardrobe::run::stretch(i, a.speed);
            a.travel += if danger.is_some() && (a.pos - before).dot(heading(a.yaw)) < 0. {
                -dist
            } else {
                dist
            };
            if a.collapse == 0. {
                a.nod(now);
            } else {
                a.nod = 0.;
            }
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
            let social = !watching
                && !self.party.is_waiter(i)
                && danger.is_none()
                && a.reaction.is_none()
                && (a.speaking > now
                    || (!walking
                        && !self.mood.fire
                        && a.gesture == Gesture::Idle
                        && if party_cue.look.is_some() {
                            party_cue.speaks
                        } else {
                            resting.is_some_and(|(at, _)| stance::speaks(before, at, now))
                        }));
            a.gait += (move_weight - a.gait) * (DT * 13.);
            a.pump_arms(i);
            a.social += ((social as i32) as f32 - a.social) * (DT * 4.);
            a.applause += ((a.gesture == Gesture::Applause) as i32 as f32 - a.applause) * (DT * 7.);
            a.dance += (((a.solo && !walking && danger.is_none() && a.reaction.is_none()) as i32)
                as f32
                - a.dance)
                * (DT * 9.);
            a.alarm = self.mood.fire || watching || danger.is_some();
            let turned = a.yaw - facing;
            a.shift_weight(turned.sin().atan2(turned.cos()));
            if !std::mem::take(&mut a.turning) {
                a.spin = 0.;
            }
            self.apply_standing_party(i, walking, watching, danger.is_some(), paired);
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
        self.optics
            .advance(camera, DT * ticks as f32, self.input.turn != 0.);
        camera.yaw += self.input.turn * DT * 2.2 * ticks as f32 / self.optics.power();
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
        // A fixed step (including a repeat shot or shutter release) must
        // never see the interpolation remainder from the preceding display.
        let mut left = std::mem::take(&mut self.step_fraction) + dt * 60. * self.mood.time_scale;
        while left >= 1. - 1e-9 {
            let rate = self.mood.time_scale;
            left = (left - 1.).max(0.);
            self.present_to(end - left / rate);
            self.poses.remember(&self.people, self.director.pose());
            self.simulate();
            if self.r.outcome != 0 {
                self.kick_if_needed();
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
    pub(crate) fn carry_velocity(&self) -> glam::Vec3 {
        crate::data::xz(self.velocity, self.lift)
    }
    /// Deterministic replay advances exactly one simulation tick.
    pub fn tick(&mut self) {
        if self.r.outcome == 0 {
            self.present_to(self.ui_ticks + 1.);
            self.poses = Default::default();
            let remainder = std::mem::take(&mut self.step_fraction);
            self.simulate();
            self.step_fraction = remainder;
            self.kick_if_needed();
        }
    }
    fn simulate(&mut self) {
        self.step_no += 1;
        if self.step_no.is_multiple_of(2) && !self.sandbox {
            self.blood(0);
            if self.r.outcome == 0 {
                self.check_clock_warnings();
            }
        }
        if self.r.outcome != 0 {
            return;
        }
        self.world.snow.refresh(&self.hotel, None);
        self.weather_clock += DT * self.mood.gravity.sqrt();
        self.world.snow.step_storm(
            &self.mood.weather(),
            self.mood.environment.sky.clouds,
            self.mood.gravity,
            DT,
        );
        if self.step_no.is_multiple_of(2) && !self.hotel.fountains.is_empty() {
            self.water.tick(self.mood.gravity);
        }
        self.fleet.advance(self.time());
        self.fleet.stir(self.mood.gravity);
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
        self.spot_vault();
        self.step_traces();
        if self.step_no.is_multiple_of(4) {
            self.remember_faces();
        }
        self.step_conditions();
        self.cycle_equipment();
        self.step_flight();
        self.step_chairs();
        self.hotel.step_service(self.step_no);
        self.step_dynamics();
        self.track_fire(DT);
        if self.mood.fire != self.flame_origin().is_some() {
            self.fire_response();
        }
        if self.mood.fire && self.time() >= self.next_heat_route {
            self.replan();
            self.evacuate(false);
        }
        self.step_hands();
        self.hear_throw();
        self.feel_objects();
        self.barge();
        self.step_dragons();
        self.keep_clear();
        self.step_party();
        self.move_people();
        self.step_reactions();
        self.step_faces();
        self.step_liquid();
        self.step_guest_prints();
        if !self.people[0].frozen() {
            self.people[0].step_train(DT);
        }
        for a in self.people.iter_mut().filter(|a| !a.frozen() && !a.fallen) {
            a.step_ease(DT);
        }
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
    fn step_dragons(&mut self) {
        let count = self.hotel.dragons.len();
        if count == 0 {
            return;
        }
        let now = self.time();
        let seed = self.dream.seed;
        for idx in 0..count {
            let site = self.hotel.dragons[idx].p;
            let eye_from = self.hotel.dragons[idx].threat_point();
            let fwd = self.hotel.dragons[idx].facing();
            // Prefer someone close in front/flanks; when nobody else is near (< 6.8 m),
            // lock onto the player so the dragon turns its chest and head toward the
            // entrance rather than staring back at a guest hiding behind its tail.
            let player = if self.excursion.as_ref().is_none_or(|e| !e.detached()) {
                let d = site.distance(self.camera.p);
                let pt = xz(self.camera.p, self.camera.eye);
                (d < 20. && self.nav.line(eye_from, pt)).then_some((d, pt))
            } else {
                None
            };
            let mut near_guest: Option<(f32, glam::Vec3)> = None;
            let mut any_guest: Option<(f32, glam::Vec3)> = None;
            for i in 0..CAST {
                let p = &self.people[i];
                if !self.alive(i) || p.frozen() {
                    continue;
                }
                let d = site.distance(p.pos);
                if d >= 18. {
                    continue;
                }
                let behind = (p.pos - site).normalize_or_zero().dot(fwd) < -0.1;
                let score = d + if behind { 3.5 } else { 0. };
                let need_near = d < 6.8 && near_guest.is_none_or(|(bs, _)| score < bs);
                let need_any = any_guest.is_none_or(|(bs, _)| score < bs);
                if !need_near && !need_any {
                    continue;
                }
                let target = p.sight_point(1.48);
                if self.nav.line(eye_from, target) {
                    if need_near {
                        near_guest = Some((score, target));
                    }
                    if need_any {
                        any_guest = Some((score, target));
                    }
                }
            }
            let nearest = match (near_guest, player) {
                (Some((gs, gpt)), Some((pd, ppt))) => Some(if gs < pd { gpt } else { ppt }),
                (Some((_, gpt)), None) => Some(gpt),
                (None, Some((_, ppt))) => Some(ppt),
                (None, None) => any_guest.map(|(_, pt)| pt),
            };
            let cue = self.hotel.dragons[idx].step(now, DT, seed, nearest, &self.hotel.solids);
            if let Some((kind, at, range, volume, pitch)) = cue.sound {
                self.story_sound(kind, at, range, volume, pitch);
            }
            if let Some((at, radius)) = cue.jolt {
                self.jolt_witnesses(at, radius);
            }
        }
    }
    fn check_clock_warnings(&mut self) {
        let left = (self.r.deadline - self.r.ticks).max(0);
        let at = xz(self.camera.p, self.camera.eye);
        if self.set.memory.is_some() {
            if left <= 15 * 30 && left > 0 && self.clock_warned < 1 {
                self.clock_warned = 1;
                self.story_sound(crate::sound::SoundKind::Rattle, at, 10., 0.65, 0.92);
                let tail = if self.remembered() {
                    format!(
                        "Press R to wake cleanly to {} and keep your training credit.",
                        self.dives.parent()
                    )
                } else {
                    "Grab the keepsake or press R to wake before the memory breaks.".into()
                };
                self.say(
                    format!("The memory is destabilising — 15 seconds left.\n{tail}"),
                    5.5,
                );
                self.alarm = Some((self.ui_time() + 15., "Dream collapsing — R to wake".into()));
            }
            return;
        }
        if self.frame.is_some() || self.set.room().is_some() {
            return;
        }
        if left <= 20 * 30 && left > 0 && self.clock_warned < 2 {
            self.clock_warned = 2;
            self.story_sound(crate::sound::SoundKind::Bell, at, 16., 0.78, 1.08);
            self.say(
                "Twenty seconds left in the dream.\nPress N to open Notes and make your accusation.",
                6.,
            );
        } else if left <= 45 * 30 && left > 0 && self.clock_warned < 1 {
            self.clock_warned = 1;
            self.story_sound(crate::sound::SoundKind::Bell, at, 16., 0.64, 0.96);
            if self.ui_time() >= self.until || self.speech.is_empty() {
                let lead = match self.dream.index {
                    0 => "Less than a minute before the last car leaves.",
                    1 => "Less than a minute before the night ends.",
                    _ => "Less than a minute before the broadcast goes live.",
                };
                self.say(
                    format!("{lead}\nPress N to open Notes and name the culprit."),
                    6.,
                );
            }
        }
    }
    pub fn view(&self) -> View<'_> {
        // Only presentation consumes the part of a dream tick still in
        // the accumulator. It belongs to this visit, survives a pause or
        // descent, and already accounts for rate changes within advance().
        self.sample_view(Some(self.step_fraction as f32))
    }
    /// The in-world shutter sees the exact fixed step that fired the cue.
    pub(crate) fn exposure_view(&self) -> View<'_> {
        self.sample_view(None)
    }
    fn sample_view(&self, substep: Option<f32>) -> View<'_> {
        let fraction = substep.unwrap_or(0.);
        let basin_phase = substep.map_or(0., |f| ((self.step_no % 2) as f32 + f) * 0.5);
        let dt = DT * fraction;
        let time = (self.step_no as f32 + fraction) * DT;
        let water_dt = dt * self.mood.gravity.sqrt();
        let flow = self.weather_clock + water_dt;
        let (air, cover) = self
            .world
            .snow
            .sample(self.mood.weather(), self.mood.gravity, fraction);
        let mut points = if self.mood.dark {
            vec![]
        } else {
            let out = |b: &crate::stage::LightPoint| {
                traces::WICK.contains(&b.rgba[3])
                    && self.traces.snuffed(glam::Vec3::from_slice(&b.pos))
            };
            let bulbs = self.hotel.bulbs.iter();
            bulbs.filter(|b| !out(b)).copied().collect()
        };
        let mut foreground = Batch::default();
        if let (Some(h), Some(v)) = (
            self.mood.environment.lift,
            self.excursion.as_ref().and_then(|e| e.lift()),
        ) {
            h.draw(v, &mut foreground, &mut points);
        } else {
            let rains = air.rain() > 0.;
            let town = rains.then(|| self.exterior_view()).flatten();
            crate::precipitation::precipitation(
                &mut points,
                &air,
                self.viewpoint(),
                time,
                flow,
                self.hotel.footprint_site(),
                self.excursion.as_ref().map(|e| e.surface.as_ref()),
                town.as_deref(),
                self.hotel.uncovered,
                self.world.snow.shelter(),
                self.world.snow.wetness(),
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
                .draw(&mut foreground, &mut points, time);
        }
        if let Some(s) = self.mood.environment.strata {
            s.above(self.bend())
                .draw(&mut foreground, &mut points, flow);
        }
        if let Some(w) = self.mood.environment.cascade {
            self.cascade_clock
                .draw(&w, &mut foreground, &mut points, water_dt);
        }
        if let Some(trip) = &self.excursion {
            trip.spray(self.mood.environment.sky.daylight, &mut points, water_dt);
        }
        let camera = self.world.flight.aftershock(
            self.equipment
                .report
                .present(self.unrest.hit_view(self.viewpoint(), self.time())),
        );
        self.equipment.report.draw(&mut foreground, camera);
        self.world.flight.draw(&mut foreground, camera, dt);
        for mut frost in self.world.snow.contacts() {
            frost.age += dt;
            crate::flight::crystallize(&mut foreground, &mut points, camera, frost);
        }
        self.world.fire.draw_marks(&mut foreground, camera);
        self.draw_aftermath(&mut foreground, dt);
        self.fleet.draw(&mut foreground);
        self.layer_view(&mut foreground, &mut points);
        self.glints(&mut points, time);
        crate::effects::construction(&mut points, &self.construction, self.ui_tick());
        self.world.draw(&mut foreground, &mut points, time);
        for dragon in &self.hotel.dragons {
            dragon.draw(&mut foreground, time);
        }
        let flash = ((self.director.flash_until - time) / 0.14).clamp(0., 1.);
        let mut cast = std::array::from_fn(|i| self.people[i].motion);
        let mut show = self.director.pose();
        if let Some(f) = substep {
            self.poses.sample(&mut cast, &mut show, f);
        }
        let wearer = self.wearer(match substep {
            Some(_) => self.player_camera(),
            None => camera,
        });
        View {
            beam_target: self.beam_target(),
            shafts: self.scene_lights(),
            hand: (self.started && self.equipment.ready() && self.r.outcome == 0).then_some((
                &self.equipment,
                self.body.swing(),
                self.body.pace,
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
            scene_id: self.scene_id() as u32,
            room_style: self.set.room().map(|r| r.style),
            lamp: self.set.lamp,
            returning: self.set.returning,
            transition_from: self.set.transition_from,
            transition: ((self.set.transition - self.ui_time()) / 0.85).clamp(0., 1.),
            camera,
            lens_power: self.optics.power(),
            zoom: self.optics.power()
                * if self.set.depth == Depth::Hotel && self.mood.environment.mezzanine {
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
            time,
            revision: self.hotel.layout.unwrap_or(self.hotel.revision),
            foreground,
            cast,
            visitors: if let (Some(e), Some(s)) = (&self.excursion, self.mood.environment.strata)
                && e.on_strata()
            {
                e.visitors(s.above(self.bend()), time)
            } else if self.set.depth == Depth::Hotel
                && self.mood.environment.mezzanine
                && self.excursion.as_ref().is_none_or(|e| e.on_mezzanine())
            {
                crate::mezzanine::visitors(&cast, time)
            } else {
                Vec::new()
            },
            traces: self.traces(dt, wearer.as_ref()),
            wearer,
            show,
            dark: self.mood.dark,
            basin: (!self.hotel.fountains.is_empty())
                .then(|| self.water.sample(self.mood.gravity, basin_phase)),
            flow,
            liquid: self
                .liquid
                .as_deref()
                .map(|l| (std::borrow::Cow::Borrowed(l), fraction)),
            snow: cover,
            frost: self.world.snow.fronts(dt),
            rain: self.world.snow.wetness(),
            storm: self.world.snow.storm_frame(&air, dt),
            disturbance: self
                .excursion
                .as_ref()
                .and_then(|e| e.disturbance())
                .map(std::borrow::Cow::Borrowed),
            #[cfg(test)]
            wakes: self.excursion.as_ref().map_or([[0.; 4]; 6], |e| e.wakes()),
            gravity: self.mood.gravity,
            fire: self.flame_origin(),
            radiance: self.world.flight.radiance_at(xz(camera.p, camera.eye), dt),
            flash: if self.excursion.is_some() { 0. } else { flash },
            tension: self.r.tension as f32 * 0.01,
            points,
        }
    }
}

#[cfg(test)]
mod story_tests {
    use super::*;
    use crate::sound::SoundKind;

    #[test]
    fn extraction_endings_and_clock_warnings_land_with_story_and_cues() {
        for index in 0..3_u32 {
            let mut g = Game::new(1737324 + index).unwrap();
            g.start();
            let who = NAMES[g.dream.answer];
            // Evidence emits a cue, keeps Notes clean, and reminds the player to press N.
            let before_ev = g.sound_serial();
            g.evidence("test_clue", format!("A note naming {who}."));
            assert_eq!(g.notes.last().unwrap(), &format!("A note naming {who}."));
            assert!(g.speech.contains("Press N"), "{}", g.speech);
            assert!(g.sound_serial() > before_ev);

            // Check all three endings carry authored story payoff and the culprit's name.
            for (outcome, prefix) in [
                (1, "Extracted"),
                (2, "The dream collapsed"),
                (3, "Time ran out"),
            ] {
                g.r.outcome = outcome;
                let line = g.ending();
                assert!(line.starts_with(prefix), "{index}/{outcome}: {line}");
                assert!(line.contains(who), "{index}/{outcome}: {line}");
                assert!(!line.contains(['{', '}']), "{line}");
                assert!(
                    line.len() > prefix.len() + who.len() + 12,
                    "ending should tell the player what happened: {line}"
                );
            }
        }

        // Hotel 45s and 20s clock warnings emit a bell and tell the player to accuse.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.director.pending.clear();
        g.speech.clear();
        g.r.ticks = g.r.deadline - 45 * 30 - 1;
        let before_45 = g.sound_serial();
        g.advance(0.2);
        assert!(g.speech.contains("Less than a minute"), "{}", g.speech);
        assert!(g.sounds_since(before_45).any(|e| e.kind == SoundKind::Bell));

        g.r.ticks = g.r.deadline - 20 * 30 - 1;
        let before_20 = g.sound_serial();
        g.advance(0.2);
        assert!(g.speech.contains("Twenty seconds"), "{}", g.speech);
        assert!(g.sounds_since(before_20).any(|e| e.kind == SoundKind::Bell));

        // Personal dream 15s destabilisation warning emits a rattle and reminds R to wake.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mira = g.people[0].pos;
        g.camera.p = mira + vec2(0., 1.8);
        g.camera.yaw = 0.;
        g.enter_dream().unwrap();
        g.r.ticks = g.r.deadline - 15 * 30 - 1;
        let before_15 = g.sound_serial();
        g.advance(0.2);
        assert!(g.speech.contains("15 seconds"), "{}", g.speech);
        assert!(
            g.speech.contains("press R") || g.speech.contains("Press R"),
            "{}",
            g.speech
        );
        assert!(
            g.sounds_since(before_15)
                .any(|e| e.kind == SoundKind::Rattle)
        );
    }

    #[test]
    fn sandbox_mode_has_no_timer_pursuit_or_story_ending_and_fold_keeps_camera_in_place() {
        let mut g = Game::new(1737324).unwrap();
        g.select_sandbox();
        g.start();
        assert!(g.sandbox);
        assert_eq!(g.title(), "Sandbox");
        assert_eq!(g.goal(), "Free dream");
        assert_eq!(g.dives.limit(), 3);

        // Clock never advances, tension never climbs, accusations never end sandbox.
        g.advance(2.0);
        assert_eq!(g.r.ticks, 0);
        assert_eq!(g.r.outcome, 0);
        g.blood(90);
        assert_eq!(g.r.tension, 0);
        assert!(!g.hunted());
        g.answer(g.dream.answer);
        assert_eq!(g.r.outcome, 0);

        // Folding the city keeps the player's camera where they stand (no roam teleport).
        let before_pos = g.camera.p;
        g.quick_effect("fold the city")
            .expect("fold quick effect")
            .expect("fold succeeds");
        assert!(g.mood.environment.fold.is_some());
        assert!(g.excursion.is_none());
        assert_eq!(g.camera.p, before_pos);
    }
}

#[cfg(test)]
pub(crate) mod stories {
    use super::*;
    use glam::vec3;

    pub(crate) fn building() -> Game {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.set.present.fill(false);
        g.world.stands.clear();
        let mut h = Hotel::default();
        h.staircase(vec3(0., 0., 9.), vec3(0., 3.85, 3.), 1.8);
        assert_eq!(h.solids.len(), 20);
        h.deck(0., 3.85, 1., 10., 0.25, 4.);
        h.staircase(vec3(0., 3.85, -1.), vec3(0., 7.7, -7.), 1.8);
        h.deck(0., 7.7, -9., 10., 0.25, 4.);
        h.solids.push(Solid::base(0., 1., 3., 3.2, 0.35));
        g.hotel = h;
        g.replan();
        g.camera.p = vec2(0., 10.);
        g.camera.yaw = 0.;
        g
    }

    #[test]
    fn forward_only_climbs_two_flights_and_returns_without_jumping() {
        let mut g = building();
        let start = xz(g.camera.p, 0.);
        let end = vec3(0., 7.7, -9.);
        for (a, b) in [(start, end), (end, start)] {
            let route = g.nav.path_3d(a, b).unwrap();
            assert_eq!(route[0], b.xz());
            for stair in &g.nav.stairs {
                assert!(route.contains(&stair.top.xz()));
            }
        }
        g.input.forward = 1.;
        for (direction, goal, floor) in [(-1., -9., 7.7), (1., 10., 0.)] {
            g.camera.yaw = if direction < 0. { 0. } else { PI };
            for _ in 0..650 {
                let previous = g.feet;
                g.move_player();
                assert!(
                    (g.feet - previous).abs() < 0.20,
                    "{} -> {} at {:?}",
                    previous,
                    g.feet,
                    g.camera.p
                );
                assert_eq!(g.lift, 0.);
                if (g.camera.p.y - 1.).abs() < 0.2 {
                    assert!((g.feet - 3.85).abs() < 0.001);
                }
                if (g.camera.p.y - goal) * direction >= 0. {
                    break;
                }
            }
            assert!(
                (g.camera.p.y - goal).abs() < 0.1,
                "stalled at {:?}, y={}",
                g.camera.p,
                g.feet
            );
            assert!((g.feet - floor).abs() < 0.001);
        }
    }

    #[test]
    fn walking_under_a_gallery_then_jumping_hits_its_underside() {
        let mut g = building();
        g.camera.p = vec2(3., 4.);
        assert!(g.walk(-Vec2::Y * 3.) > 2.99);
        assert_eq!(g.feet, 0.);
        g.mood.gravity = 0.15;
        g.jump();
        let mut peak = 0_f32;
        for _ in 0..240 {
            g.move_player();
            peak = peak.max(g.feet);
            assert!(g.feet + g.player_height() <= 3.6001);
        }
        assert!((peak + g.player_height() - 3.6).abs() < 1e-4);
        assert_eq!(g.feet, 0.);
    }

    #[test]
    fn an_open_edge_starts_a_fall_instead_of_snapping_to_ground() {
        let mut g = building();
        g.camera.p = vec2(4.5, 1.);
        g.feet = 3.85;
        assert!(g.walk(Vec2::X) > 0.99);
        assert!((g.feet - 3.85).abs() < 0.001);
        g.move_player();
        assert!(g.feet > 3.8 && g.lift < 0.);
        for _ in 0..70 {
            g.move_player();
        }
        assert_eq!((g.feet, g.lift), (0., 0.));
    }
}
