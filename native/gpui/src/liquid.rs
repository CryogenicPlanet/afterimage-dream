//! The water that remembers. Rules only state a wish: lift it, give it her
//! shape, or let it go. This module directs the performance on the dream clock.
//! `render::fluid` solves it, so the same ticks always give the same splash.
use crate::{
    data::{Gesture, NAMES, bearing, heading, xz},
    game::{DT, Game},
    geometry::{Shape, hash},
    precipitation::reach::Shelter,
    sound::{SoundCue, SoundKind},
    vigilance::Impact,
    wardrobe::{CAST, Motion, Performance},
};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles, vec2, vec3};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
    sync::atomic::{AtomicU32, Ordering},
};

/// Monotonic run id shared across every dream layer so suspended layers never
/// collide on `run` when waking back into a room that also has live water.
static NEXT_RUN: AtomicU32 = AtomicU32::new(1);
fn next_run() -> u32 {
    loop {
        let run = NEXT_RUN.fetch_add(1, Ordering::Relaxed);
        if run != 0 {
            return run;
        }
    }
}

/// Enough to replay a still or a late first frame from the first drop.
const MEMORY: usize = 1500;
/// Everyone near enough to be splashed.
pub const BODIES: usize = 12;
pub const SPRINGS: usize = 6;
pub const SLABS: usize = 32;
/// Flames bright and near enough to glint in it.
pub const FLAMES: usize = 32;
/// Seconds until she is whole, until she lets go by herself, until the puddles
/// have soaked away and until the floor is dry.
pub const GATHERED: f32 = 5.4;
const LINGERS: f32 = 46.;
pub const SOAKS: f32 = 7.;
const SOAKED: f32 = SOAKS + 16.;
pub const DRY: f32 = 95.;
/// The water does what it sees half a second later.
const LATE: usize = 30;
/// Seconds that two people who look alike have for each other.
const MEETING: f32 = 8.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "form", rename_all = "camelCase", deny_unknown_fields)]
pub enum Wish {
    Lifted,
    Figure { who: String },
}

impl Wish {
    pub fn known(&self) -> bool {
        match self {
            Wish::Lifted => true,
            Wish::Figure { who } => NAMES.contains(&who.as_str()),
        }
    }
    /// The words that ask for water, or for it to fall.
    pub fn spoken(s: &str) -> Option<Option<Wish>> {
        let shape = ["make the water remember ", "let the water remember "]
            .iter()
            .find_map(|p| s.strip_prefix(p))
            .map(|who| who.strip_prefix("the ").unwrap_or(who));
        if let Some(who) = shape {
            let who = match who {
                "her" | "bride" => NAMES[0],
                "him" | "groom" => NAMES[1],
                who => NAMES.into_iter().find(|n| n.eq_ignore_ascii_case(who))?,
            };
            return Some(Some(Wish::Figure { who: who.into() }));
        }
        Some(match s {
            "lift the water" | "lift all the water" | "raise the water" | "let the water float" => {
                Some(Wish::Lifted)
            }
            "let it fall" | "let the water fall" | "let the water go" | "release the water"
            | "drop the water" => None,
            _ => return None,
        })
    }
    pub fn rule(wish: &Option<Wish>) -> String {
        match wish {
            Some(Wish::Figure { who }) => format!("waterFigure('{who}')"),
            Some(Wish::Lifted) => "liftWater()".into(),
            None => "releaseWater()".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Loose,
    Figure(usize),
    Lifted,
}

/// One tick of direction. The solver may be a few of them behind.
#[derive(Clone, Copy)]
pub struct Beat {
    pub form: Form,
    /// Seconds in this form.
    pub since: f32,
    pub gravity: f32,
    pub time: f32,
    pub motion: Motion,
    pub show: Performance,
    /// Feet, with the share of the body still standing in w. Zero is nobody.
    pub bodies: [Vec4; BODIES],
    pub hands: [Vec3; 2],
}

#[derive(Clone)]
pub struct Liquid {
    /// Each body of water is new. The solver starts over when this changes.
    pub run: u32,
    /// Completed ticks since the first drop rose.
    pub tick: u32,
    /// Where the figure first stands. The solver works relative to this.
    pub site: Vec3,
    pub springs: Vec<Vec4>,
    pub slabs: Vec<(Vec3, Vec3)>,
    /// The lamp that throws its shadow, from the same spot.
    pub lamp: Vec3,
    /// Where flames burn around it, with their size in w.
    pub flames: Vec<Vec4>,
    pub beats: VecDeque<Beat>,
    form: Form,
    since: f32,
    figure: Motion,
    show: Performance,
    turn: f32,
    /// Whom it copies, and how they moved in the last half second.
    who: usize,
    seen: VecDeque<Motion>,
    /// Seconds that they have stood face to face, until they part.
    met: f32,
    parted: bool,
    /// How far their hands have come together, where, and which hand it is.
    reach: f32,
    palm: Vec3,
    side: f32,
}

/// Rises from nothing at `a` and is gone again at `b`.
fn swell(a: f32, b: f32, t: f32) -> f32 {
    (((t - a) / (b - a)).clamp(0., 1.) * PI).sin().powi(2)
}

impl Liquid {
    /// The costume that the water copies.
    pub fn model(&self) -> usize {
        match self.form {
            Form::Figure(who) => crate::wardrobe::model_id(who),
            _ => 0,
        }
    }
    /// Drops are still in the air or on the floor.
    pub fn flowing(&self) -> bool {
        self.form != Form::Loose || self.since < SOAKED
    }
    /// How wet the floor is here, once the water has come down on it.
    pub fn underfoot(&self, p: Vec2, floor: f32) -> f32 {
        let near = 1. - (p.distance(self.site.xz()) - 1.7).clamp(0., 1.);
        if self.form != Form::Loose || self.since < 0.4 || (floor - self.site.y).abs() > 0.3 {
            return 0.;
        }
        near * (1. - (self.since / SOAKED).powi(2)).max(0.)
    }
    /// The beat that ended on this tick, counting from one.
    pub fn beat(&self, tick: u32) -> Option<&Beat> {
        let behind = self.tick.checked_sub(tick)? as usize;
        self.beats.get(self.beats.len().checked_sub(behind + 1)?)
    }

    fn meeting(&self) -> bool {
        self.met > 0. && !self.parted
    }

    // Face to face she is a mirror that runs a little late. Then she looks up
    // at whoever is watching, and does not let go.
    fn mirror(&mut self, original: Vec2, eye: Vec2) {
        let m = &mut self.figure;
        let ease = |yaw: f32, to: f32, rate: f32| {
            let d = to - yaw;
            yaw + d.sin().atan2(d.cos()) * rate * DT
        };
        let to = bearing(original - m.pos);
        let aside = bearing(eye - m.pos) - to;
        let aside = aside.sin().atan2(aside.cos()).clamp(-0.55, 0.55);
        m.yaw = ease(m.yaw, to + aside * swell(2.6, 6.4, self.met), 3.);
        self.turn = m.yaw;
        if let Some(old) = self.seen.front() {
            m.gesture = old.gesture;
            m.lean = -old.lean;
            m.clasp = old.clasp + xz((m.pos - original).normalize_or_zero(), 0.) * 0.045;
            m.nod = old.nod;
        }
    }

    // She stands, looks about her, walks a circle and dances. The circle is
    // short enough to stay inside the space that was found for her.
    fn perform(&mut self, regard: Vec3, partner: Option<(Motion, Performance)>) {
        let t = self.since - GATHERED - self.met;
        let m = &mut self.figure;
        let before = m.pos;
        let cycle = t.max(0.) % 24.;
        m.attention += (if t > 0. && cycle < 4. { 1. } else { 0. } - m.attention) * (DT * 3.);
        m.look_at = regard;
        let center = self.site.xz();
        let mut walking = 0.;
        if self.met == 0. || self.parted {
            m.gesture = Gesture::Idle;
            m.nod = 0.;
        }
        if t > 0. && (4.0..11.).contains(&cycle) {
            let u = (cycle - 4.) / 7.;
            let ease = u * u * (3. - 2. * u);
            let start = self.turn;
            let a = ease * TAU;
            let r = 0.62;
            // Leave along her own facing and come back to where she began.
            let hub = center + heading(start + PI * 0.5) * r;
            m.pos = hub - heading(start + PI * 0.5 + a) * r;
            m.yaw = start + a;
            walking = (m.pos.distance(before) / (DT * 0.5)).min(1.);
        } else if t > 0. && cycle >= 11. {
            m.gesture = Gesture::Duet;
            self.show.clock += DT;
            self.show.beat = partner.map_or(self.show.clock * 84. * PI / 30., |p| p.1.beat);
            let beat = self.show.beat;
            m.yaw = self.turn + beat / 16.;
            m.pos = center + heading(m.yaw + PI * 0.5) * 0.10 * (beat * 0.5).sin();
            self.show.center = m.pos + heading(m.yaw) * 0.47;
            self.show.yaw = m.yaw;
        }
        m.travel += m.pos.distance(before);
        m.gait += (walking - m.gait) * (DT * 9.);
    }
}

impl Game {
    /// Where a new wish shows, how people describe it and how strange it is.
    pub(crate) fn water_turned(&self, old: &Option<Wish>) -> (Vec2, String, Impact) {
        let at = self
            .liquid
            .as_ref()
            .map(|l| l.site.xz())
            .or_else(|| self.water_site())
            .unwrap_or(self.camera.p);
        // Water that already hangs there may change its shape without alarming
        // the room a second time.
        let shock = if old.is_none() {
            Impact::Impossible
        } else {
            Impact::Odd
        };
        match &self.mood.water {
            Some(Wish::Figure { who }) => {
                let line = format!("Water gathers in the air and remembers {who}.");
                (at, line, shock)
            }
            Some(Wish::Lifted) => {
                let line = "Water rises from every glass and hangs in the air.";
                (at, line.into(), shock)
            }
            None => (at, "The water lets go.".into(), Impact::Odd),
        }
    }

    /// Three clear metres in front of the player, or the nearest open floor.
    fn water_site(&self) -> Option<Vec2> {
        let open = |p: Vec2| {
            self.nav.clear(p)
                && (0..8).all(|i| self.nav.player(p + heading(i as f32 * PI / 4.) * 0.62, 0.))
                && self
                    .people
                    .iter()
                    .enumerate()
                    .all(|(i, a)| !self.set.present[i] || a.pos.distance(p) > 0.95)
                && self
                    .nav
                    .line(xz(self.camera.p, self.camera.eye), xz(p, 1.2))
        };
        for range in [2.9, 2.5, 3.4, 3.9, 2.1, 4.6] {
            for turn in [0., 0.22, -0.22, 0.45, -0.45, 0.8, -0.8] {
                let p = self.camera.p - heading(self.camera.yaw + turn) * range;
                if open(p) {
                    return Some(p);
                }
            }
        }
        None
    }

    // The rain when it falls on that spot, then the fountain when it is close
    // by, otherwise the wine and water on the tables, and always a little
    // straight out of the floor.
    fn water_springs(&self, site: Vec2) -> Vec<Vec4> {
        let mut springs = vec![Vec4::new(0., 0.02, 0., 0.62)];
        let ground = xz(site, 0.05);
        let open = |s: &Shelter| s.exposed(ground, Vec3::NEG_Y);
        if self.mood.weather().rain() > 0.3 && self.world.snow.shelter().is_some_and(open) {
            springs.extend((1..SPRINGS).map(|k| {
                let out = heading(k as f32 * 2.399) * 1.3;
                Vec4::new(out.x, 4.2 + 0.3 * k as f32, out.y, 0.9)
            }));
            return springs;
        }
        if let Some(f) = self
            .hotel
            .fountains
            .iter()
            .filter(|f| f.distance(site) < 11.)
            .min_by(|a, b| a.distance(site).total_cmp(&b.distance(site)))
        {
            let to = *f - site;
            for _ in 0..3 {
                springs.push(Vec4::new(to.x, 0.62, to.y, 0.72));
            }
            return springs;
        }
        let mut tables: Vec<Vec2> = self
            .hotel
            .room
            .opaque
            .iter()
            .filter(|(key, _)| matches!(key, Shape::Recipe("table", ..)))
            .flat_map(|(_, rows)| rows)
            .filter(|row| row.transform != Mat4::ZERO)
            .map(|row| row.transform.w_axis.xz())
            .filter(|p| p.distance(site) < 11.)
            .collect();
        tables.sort_by(|a, b| a.distance(site).total_cmp(&b.distance(site)));
        for p in tables.into_iter().take(SPRINGS - 1) {
            let to = p - site;
            springs.push(Vec4::new(to.x, 0.80, to.y, 0.42));
        }
        springs
    }

    fn water_lamp(&self, site: Vec3) -> Vec3 {
        self.hotel
            .room
            .opaque
            .iter()
            .chain(&self.hotel.room.alpha)
            .filter(|(key, _)| matches!(key, Shape::Recipe("chandelier", ..)))
            .flat_map(|(_, rows)| rows)
            .map(|row| row.transform.w_axis.truncate() + Vec3::Y * 0.7 - site)
            .filter(|p| p.y > 2.6 && p.xz().length() < 6.)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .unwrap_or(vec3(0.6, 4.2, -0.9))
    }

    fn water_flames(&self, site: Vec3) -> Vec<Vec4> {
        let far = |b: &Vec4| (b.truncate() - site - Vec3::Y).length() / b.w;
        // Each flame has a wide halo too. Only its core is sharp.
        let mut flames: Vec<_> = self
            .hotel
            .bulbs
            .iter()
            .filter(|b| crate::game::traces::WICK.contains(&b.rgba[3]))
            .map(|b| Vec4::from(b.pos).truncate().extend(b.rgba[3]))
            .collect();
        flames.sort_by(|a, b| far(a).total_cmp(&far(b)));
        flames.truncate(FLAMES);
        flames
    }

    fn water_slabs(&self, site: Vec3) -> Vec<(Vec3, Vec3)> {
        let mut near: Vec<_> = self
            .hotel
            .solids
            .iter()
            .filter(|s| s.size.y > 0.05)
            .map(|s| {
                (
                    s.center - s.size * 0.5 - site,
                    s.center + s.size * 0.5 - site,
                )
            })
            .collect();
        let gap = |s: &(Vec3, Vec3)| Vec3::ZERO.clamp(s.0, s.1).length();
        near.sort_by(|a, b| gap(a).total_cmp(&gap(b)));
        near.truncate(SLABS);
        near
    }

    // Foley that the game already has, pitched down until it is water.
    fn heard_water(&mut self, l: &Liquid) {
        use SoundKind::{Glass, Hiss, Whoosh};
        let score: &[(f32, SoundKind, f32, f32)] = match l.form {
            Form::Loose => &[
                (0.4, Whoosh, 0.5, 0.9),
                (0.46, Hiss, 0.5, 1.),
                (1.3, Hiss, 0.8, 0.3),
            ],
            _ => &[
                (0.1, Hiss, 0.5, 0.45),
                (1.6, Whoosh, 0.5, 0.45),
                (3.4, Whoosh, 0.62, 0.5),
                (GATHERED, Glass, 0.5, 0.35),
            ],
        };
        for &(at, kind, pitch, volume) in score {
            if at <= l.since && l.since < at + DT {
                self.water_cue(l, kind, pitch, volume);
            }
        }
    }
    fn water_cue(&mut self, l: &Liquid, kind: SoundKind, pitch: f32, volume: f32) {
        let cue = SoundCue {
            kind,
            at: Some((l.site + Vec3::Y * 0.9).to_array()),
            slot: None,
            range: 14.,
            volume,
            pitch,
        };
        self.emit_sound(cue, &mut Default::default());
    }

    fn can_watch(&self, i: usize, l: &Liquid, range: f32) -> bool {
        let p = &self.people[i];
        self.alive(i)
            && !p.frozen()
            && !p.burning()
            && p.hunter.is_none()
            && p.follow.is_none()
            && p.errand.is_none()
            && p.notice
                .startled(self.time())
                .is_none_or(|by| by == l.site.xz())
            && !self.at_chat(i)
            && !self.director.owns(i)
            && !self.set.working(i)
            && !self.mood.fire
            && p.pos.distance(l.site.xz()) < range
            && self
                .nav
                .line(xz(p.pos, p.floor + 1.5), l.site + Vec3::Y * 1.3)
    }

    /// Has eyes for nothing but the water, not even for whoever wished for it.
    pub(crate) fn rapt(&self, i: usize) -> bool {
        let n = &self.people[i].notice;
        self.time() < n.glance_until
            && self
                .liquid
                .as_ref()
                .is_some_and(|l| n.glance == Some(l.site.xz()))
    }

    // Whoever is free and can see it turns to the water, and whoever stands
    // close steps back from it. The person it copies takes a long look first
    // and then walks up to it.
    fn watch_water(&mut self, l: &Liquid) {
        let center = l.site.xz();
        let now = self.time();
        if l.form != Form::Loose && (1.6..1.6 + DT).contains(&l.since) {
            self.startle_witnesses(l.site + Vec3::Y * 1.3, false, None, 0., 6.);
        }
        if matches!(l.form, Form::Figure(_))
            && (3.4..3.4 + DT).contains(&l.since)
            && self.can_watch(l.who, l, 9.)
        {
            // Beside the line of sight, so that you see them both in profile.
            for turn in [-0.5, -0.36, -0.64, 0.5, 0.64, 1.] {
                let spot = center + heading(l.turn + turn * PI) * 1.05;
                if self.nav.player(spot, 0.) && self.go(l.who, spot, "Meeting their double", 14.) {
                    break;
                }
            }
        }
        // It takes this long to fall and reach the nearest shoes.
        let moved = if l.form == Form::Loose { 0.4 } else { 1.6 };
        self.step_back_from(l.site, l.since - moved);
        if !self.step_no.is_multiple_of(20) {
            return;
        }
        for i in 0..CAST {
            // Nobody this close turns their back on it while it stands, or
            // walks on past it.
            let near = l.form != Form::Loose && self.people[i].pos.distance(center) < 5.;
            let patience = match l.form {
                Form::Loose => 4.,
                _ if near => f32::INFINITY,
                _ => 10. + 14. * hash(i),
            };
            if l.since < patience && self.can_watch(i, l, 7.5) {
                let until = now + 0.7 + hash(i + 40);
                let stops = near
                    && i != l.who
                    && !self.occupied(i)
                    && !self.party.is_waiter(i)
                    && !self.party.is_seated_or_claiming(i);
                let p = &mut self.people[i];
                p.notice.glance = Some(center);
                p.notice.glance_until = p.notice.glance_until.max(until);
                if stops && p.notice.startled(now).is_none() && p.reaction.is_none() {
                    p.route.clear();
                    p.intent.cancel();
                }
                if p.route.is_empty() {
                    p.next = p.next.max(until);
                }
            }
        }
    }

    // Whoever it copies raises a hand to it. The water has seen that half a
    // second later, and for a moment the two hold on to each other.
    fn meet_double(&mut self, l: &mut Liquid) {
        let at = l.figure.pos;
        let p = &self.people[l.who];
        let to = at - p.pos;
        let close = matches!(l.form, Form::Figure(_))
            && l.since > GATHERED
            && at.distance(l.site.xz()) < 0.05
            && p.route.is_empty()
            && to.length() < 1.4
            && heading(p.yaw).dot(to.normalize_or_zero()) > 0.8
            && self.can_watch(l.who, l, 2.);
        if close && l.met < MEETING && !l.parted {
            if l.met == 0. {
                // The hands on your side, so that neither body hides them.
                let across = vec2(to.y, -to.x).normalize_or_zero();
                let middle = p.pos + to * 0.5;
                l.side = across.dot(self.camera.p - middle).signum();
                l.palm = xz(middle + across * l.side * 0.13, p.floor + 1.25);
            }
            l.met += DT;
        } else if l.met > 0. {
            l.parted = true;
        }
        let holding = l.meeting() && (0.5..5.3).contains(&l.met);
        let step = if holding { DT / 1.7 } else { -DT / 1.1 };
        l.reach = (l.reach + step).clamp(0., 1.);
        let now = self.time();
        let p = &mut self.people[l.who];
        if l.meeting() {
            p.next = p.next.max(now + 0.5);
            p.notice.glance = Some(at);
            p.notice.glance_until = now + 0.5;
            p.look_at = xz(at, l.figure.floor + 1.5);
            p.nod += 0.3 * swell(6.1, 7.2, l.met);
        }
        if l.reach > 0. && !p.frozen() {
            p.gesture = Gesture::Pose;
            p.lean = l.side * l.reach * l.reach * (3. - 2. * l.reach);
            p.clasp = l.palm - xz(to.normalize_or_zero(), 0.) * 0.02;
        }
        if l.seen.len() > LATE {
            l.seen.pop_front();
        }
        l.seen.push_back(p.motion);
        if l.meeting() && (2.7..2.7 + DT).contains(&l.met) {
            self.water_cue(l, SoundKind::Glass, 0.42, 0.4);
        }
    }

    pub(crate) fn step_liquid(&mut self) {
        let wish = match &self.mood.water {
            None => Form::Loose,
            Some(Wish::Lifted) => Form::Lifted,
            Some(Wish::Figure { who }) => {
                Form::Figure(NAMES.iter().position(|n| n == who).unwrap_or(0))
            }
        };
        if self.liquid.is_none() && wish == Form::Loose {
            return;
        }
        if self.liquid.as_ref().is_none_or(|l| {
            // Once it has soaked away there is nothing left to call back.
            wish != Form::Loose && (!l.flowing() || l.form == Form::Loose && l.since > SOAKS)
        }) {
            let p = self.water_site().unwrap_or(
                self.nav
                    .nearest(self.camera.p - heading(self.camera.yaw) * 2.9),
            );
            let site = xz(p, self.nav.step_floor(p, 0.3));
            let turn = bearing(self.camera.p - p);
            self.liquid = Some(Box::new(Liquid {
                run: next_run(),
                tick: 0,
                site,
                springs: self.water_springs(p),
                slabs: self.water_slabs(site),
                lamp: self.water_lamp(site),
                flames: self.water_flames(site),
                beats: VecDeque::new(),
                form: wish,
                since: 0.,
                figure: Motion {
                    pos: p,
                    floor: site.y,
                    yaw: turn,
                    ..Default::default()
                },
                show: Performance::default(),
                turn,
                who: 0,
                seen: VecDeque::new(),
                met: 0.,
                parted: false,
                reach: 0.,
                palm: Vec3::ZERO,
                side: 1.,
            }));
        }
        let around = self.step_no.is_multiple_of(20).then(|| {
            let site = self.liquid.as_ref().unwrap().site;
            (self.water_slabs(site), self.water_flames(site))
        });
        let eye = xz(self.camera.p, self.camera.eye);
        let bride = (self.people[0].gesture == Gesture::Duet)
            .then(|| (self.people[0].motion, self.director.pose()));
        let mut l = self.liquid.take().unwrap();
        if let Some(around) = around {
            (l.slabs, l.flames) = around;
        }
        if l.form != wish {
            l.form = wish;
            l.since = 0.;
        }
        if let Form::Figure(who) = l.form
            && l.since == 0.
        {
            (l.who, l.met, l.parted) = (who, 0., false);
            l.seen.clear();
        }
        l.since += DT;
        l.tick += 1;
        self.meet_double(&mut l);
        if let Form::Figure(who) = l.form {
            // She turns first to the person who was copied, then to you.
            let original = &self.people[who];
            let first = if l.meeting() {
                !(3.1..5.9).contains(&l.met)
            } else {
                (l.since - GATHERED - l.met).rem_euclid(24.) < 1.9
            };
            let regard = if first && self.alive(who) {
                xz(original.pos, original.floor + 1.55)
            } else {
                eye
            };
            if l.meeting() {
                l.mirror(original.pos, self.camera.p);
            }
            l.perform(regard, bride);
        }
        let mut bodies = [Vec4::ZERO; BODIES];
        let mut near = [(f32::INFINITY, Vec4::ZERO); CAST + 1];
        let mut count = 0;
        for (present, person) in self.set.present.iter().zip(&self.people) {
            if *present {
                let m = &person.motion;
                let p = xz(m.pos, m.floor) - l.site;
                near[count] = (p.length_squared(), p.extend(1. - 0.8 * m.collapse));
                count += 1;
            }
        }
        near[count] = (-1., (xz(self.camera.p, self.feet) - l.site).extend(1.));
        count += 1;
        near[..count].sort_by(|a, b| a.0.total_cmp(&b.0));
        for (slot, &(_, b)) in bodies.iter_mut().zip(&near[..count]) {
            *slot = b;
        }
        let forward = -heading(self.camera.yaw);
        let right = vec2(-forward.y, forward.x);
        let chest = xz(
            self.camera.p,
            (self.camera.eye - 0.36).clamp(self.feet + 0.2, self.camera.eye),
        );
        let hands = [-1., 1.].map(|s| {
            let want = xz(
                self.camera.p + forward * 0.46 + right * (0.19 * s),
                self.camera.eye - 0.36,
            ) + vec3(0., 0.4 * self.camera.pitch.sin(), 0.);
            let clear =
                |q: Vec3| self.nav.line(chest, q) && self.nav.body_clear(q.xz(), self.feet, 0.085);
            let at = if clear(want) {
                want
            } else {
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..7 {
                    let mid = 0.5 * (lo + hi);
                    if clear(chest.lerp(want, mid)) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                chest.lerp(want, lo)
            };
            at - l.site
        });
        if l.beats.len() == MEMORY {
            l.beats.pop_front();
        }
        l.beats.push_back(Beat {
            form: l.form,
            since: l.since,
            gravity: self.mood.gravity,
            time: (self.time() - LATE as f32 * DT).max(0.),
            motion: l.figure,
            show: l.show,
            bodies,
            hands,
        });
        self.heard_water(&l);
        self.watch_water(&l);
        let over = l.form == Form::Loose && l.since > DRY;
        if l.since > LINGERS && l.form != Form::Loose {
            self.mood.water = None;
        }
        self.liquid = (!over).then_some(l);
    }
}
