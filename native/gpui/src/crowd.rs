//! Roles choose where to go. The movement layer below has no knowledge of
//! the story. It steers around occupied space on top of the Detour corridor.
use crate::{
    data::*,
    game::{DT, Game, clearance},
    geometry::hash,
    navigation::{BODY_HEIGHT, FOOT_RADIUS, Routes, Solid},
    wardrobe::{CAST, model_id},
};
use dream_scenery::piano::STAND_Z;
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    place: String,
    offset: [f32; 2],
    face: String,
    what: String,
    #[serde(default)]
    action: Gesture,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct House {
    refuges: Vec<String>,
    rounds: BTreeMap<String, Vec<Stop>>,
}
static HOUSE: LazyLock<House> = LazyLock::new(|| {
    let h: House = serde_json::from_str(include_str!("../../wedding/rounds.json")).unwrap();
    assert!(!h.refuges.is_empty() && h.refuges.iter().all(|s| place(s).is_some()));
    for job in JOBS.into_iter().chain(["Guest"]) {
        let stops = &h.rounds[job];
        assert!(!stops.is_empty());
        for s in stops {
            assert!(place(&s.place).is_some() && place(&s.face).is_some() && !s.what.is_empty());
            assert_ne!(s.action, Gesture::Duet);
        }
    }
    h
});

#[derive(Default)]
pub struct Intent {
    next: usize,
    pub(crate) goal_floor: f32,
    face: Option<Vec2>,
    gesture: Gesture,
    velocity: Vec2,
    detour: i8,
    stalled: f32,
    best: f32,
    retry: f32,
    sheltering: bool,
    /// `face` is the middle of a circle of friends, not a thing to look at.
    circle: bool,
}
impl Intent {
    /// Expose a station only for as long as its prop exists. A removed or
    /// relocated instrument can never keep an invisible player seated.
    pub fn station(&self, mood: &Mood) -> Option<Vec2> {
        let p = self.face?;
        (self.gesture == Gesture::Piano
            && mood.props.iter().any(|v| v.asset == "piano" && v.at() == p))
        .then_some(p + Vec2::Y * STAND_Z)
    }
    pub fn begin(&mut self, id: usize, mood: &Mood, nav: &Routes) -> Option<Vec2> {
        let job = JOBS.get(id)?;
        let stop = &HOUSE.rounds[*job][0];
        if stop.action != Gesture::Piano {
            return None;
        }
        let p = stop.keyboard(mood)?;
        if !nav.clear(p + Vec2::Y * STAND_Z) {
            return None;
        }
        self.next = 1;
        self.face = Some(p);
        self.gesture = Gesture::Piano;
        self.station(mood)
    }
    pub fn interrupt_missing_station(&mut self, mood: &Mood) -> bool {
        if self.gesture == Gesture::Piano && self.station(mood).is_none() {
            self.cancel();
            return true;
        }
        false
    }
    pub fn new(i: usize, seed: u32) -> Self {
        Self {
            next: if i < NAMES.len() {
                (hash((seed as usize).wrapping_add(i * 371)) * 144.) as usize
            } else {
                // Stagger the copies of a wardrobe rig across the guest round.
                // The two pairs with shared clothes start half a circuit apart.
                let count = HOUSE.rounds["Guest"].len();
                let first = (hash((seed as usize).wrapping_add(19)) * count as f32) as usize;
                let offset = [
                    0,
                    2,
                    2 + count / 2,
                    1,
                    count / 2,
                    0,
                    count / 2,
                    1 + count / 2,
                ];
                (first + offset[i % 8] + (i - NAMES.len()) / 8) % count
            },
            best: f32::INFINITY,
            ..Default::default()
        }
    }
    pub fn watch(&mut self, point: Vec2) {
        self.face = Some(point);
        self.gesture = Gesture::Watch;
    }
    pub(crate) fn watch_social(&mut self, point: Vec2) {
        self.face = Some(point);
        self.gesture = Gesture::Idle;
    }
    /// Stand in a circle: face its middle rather than whoever is nearest.
    pub(crate) fn gather_round(&mut self, middle: Vec2) {
        self.watch_social(middle);
        self.circle = true;
    }
    /// The middle of the circle they stand in, until they leave it.
    pub(crate) fn circle(&self, at: Vec2) -> Option<Vec2> {
        self.face.filter(|p| self.circle && at.distance(*p) < 1.3)
    }
    pub(crate) fn crossed(&mut self, link: crate::portal::Link) {
        self.velocity = link.vector(self.velocity);
        self.detour = 0;
        self.stalled = 0.;
        self.best = f32::INFINITY;
        self.retry = 0.;
    }
    pub fn cancel(&mut self) {
        *self = Self {
            next: self.next,
            best: f32::INFINITY,
            ..Default::default()
        };
    }
}

/// Keep similar silhouettes apart even when their faces differ.
pub(crate) fn same_cut(a: usize, b: usize) -> bool {
    let cut = |id| match model_id(id) {
        14 => 8,  // brocade
        15 => 11, // dinner jacket
        other => other,
    };
    cut(a) == cut(b)
}

// Spread extras across conversations, trading off group size against
// distance from similar outfits. Build this once when the room is cast.
// Only the location changes. The simulation keeps its original actor IDs.
pub(crate) fn seating(seed: u32, groups: &[Vec2]) -> [usize; CAST] {
    let mut seats = std::array::from_fn(|i| i);
    // Without a place for everybody there is nothing to trade.
    if groups.len() * 3 < CAST - NAMES.len() {
        return seats;
    }
    let mut occupancy = vec![0usize; groups.len()];
    // Seat the most common silhouettes first while the far tables are free.
    let mut order: [usize; CAST - NAMES.len()] = std::array::from_fn(|i| i + NAMES.len());
    order.sort_by_cached_key(|&i| {
        std::cmp::Reverse((NAMES.len()..CAST).filter(|&j| same_cut(i, j)).count())
    });
    for (index, &id) in order.iter().enumerate() {
        let mut scores = vec![0.; groups.len()];
        for (g, &p) in groups.iter().enumerate() {
            scores[g] =
                hash((seed as usize).wrapping_add(id * 109 + g * 17)) - occupancy[g] as f32 * 2.;
            for &j in &order[..index] {
                let seat = seats[j];
                if same_cut(j, id) {
                    let distance = p.distance_squared(groups[(seat - NAMES.len()) / 3]);
                    let cost = if model_id(j) == model_id(id) {
                        90.
                    } else {
                        30.
                    };
                    scores[g] -= cost / (1. + distance) + if distance < 16. { 12. } else { 0. };
                }
            }
        }
        let g = (0..groups.len())
            .filter(|&i| occupancy[i] < 3)
            .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))
            .unwrap();
        seats[id] = NAMES.len() + g * 3 + occupancy[g];
        occupancy[g] += 1;
    }
    seats
}

/// On a level without groups everybody gathers round the middle of the floor.
pub fn table_party(
    nav: &Routes,
    groups: &[Vec2],
    occupied: &[Vec2],
    seed: u32,
    i: usize,
) -> (Vec2, f32) {
    // Small conversational groups with a clear aisle and clear kitchen and
    // service doors. Don't put someone inside a seat when the room changes.
    let g = (i - NAMES.len()) / 3;
    let center = groups
        .get(g % groups.len().max(1))
        .copied()
        .unwrap_or_default();
    let angle = hash((seed as usize).wrapping_add(31 * g)) * std::f32::consts::TAU
        + (i % 3) as f32 * std::f32::consts::TAU / 3.;
    let mut distance = -1.;
    let mut candidate = center;
    for k in 0..120 {
        let q = center + heading(angle + k as f32 * 2.4) * (0.72 + k as f32 * 0.024);
        if !nav.clear(q) || q.x.abs() < 1.91 || q.y > 8.44 || q.x.abs() > 9.4 {
            continue;
        }
        let gap = occupied
            .iter()
            .map(|v| v.distance_squared(q))
            .fold(4., f32::min);
        // A pocket between two pieces of furniture can fit a body while
        // having no route out. Only seat arrivals connected to the floor.
        if gap <= distance || nav.approach(q, Vec2::ZERO).is_none() {
            continue;
        }
        if gap > distance {
            candidate = q;
            distance = gap;
        }
        if gap > 1.0 {
            break;
        }
    }
    (candidate, bearing(center - candidate))
}

fn exposed([x0, z0, x1, z1]: [f32; 4], p: Vec2, margin: f32) -> bool {
    p.x > x0 - margin && p.x < x1 + margin && p.y > z0 - margin && p.y < z1 + margin
}

impl Stop {
    fn keyboard(&self, mood: &Mood) -> Option<Vec2> {
        let mark = place(&self.place)? + Vec2::from_array(self.offset);
        mood.props
            .iter()
            .filter(|p| p.asset == "piano")
            .map(Prop::at)
            .min_by(|a, b| {
                a.distance_squared(mark)
                    .total_cmp(&b.distance_squared(mark))
            })
    }
}

/// How close to a dragon nobody will stand.
const DRAGON_REACH: f32 = crate::reaction::DRAGON_DANGER;

impl Game {
    /// Prefer a nearby unclaimed spot to standing on a prop or queuing
    /// behind somebody else trying to reach exactly the same point.
    pub fn landing(&self, id: usize, around: Vec2, radius: f32) -> Option<Vec2> {
        self.landing_where(id, around, radius, |_| true)
    }
    pub(crate) fn landing_3d_where(
        &self,
        id: usize,
        at: Vec3,
        radius: f32,
        accept: impl Fn(Vec2) -> bool,
    ) -> Option<Vec3> {
        self.preferred_landing(id, at, radius, accept, |_| 1.)
            .map(|p| xz(p, at.y))
    }
    pub(crate) fn landing_where(
        &self,
        id: usize,
        around: Vec2,
        radius: f32,
        accept: impl Fn(Vec2) -> bool,
    ) -> Option<Vec2> {
        self.preferred_landing(id, xz(around, 0.), radius, accept, |_| 1.)
    }

    // Search once. A fully preferred spot ends the search, otherwise
    // retain the best reachable alternative around an obstructed stop.
    fn preferred_landing(
        &self,
        id: usize,
        around: Vec3,
        radius: f32,
        accept: impl Fn(Vec2) -> bool,
        prefer: impl Fn(Vec2) -> f32,
    ) -> Option<Vec2> {
        let start = self.party.route_origin(id).unwrap_or(self.people[id].pos);
        let origin = self.nav.route_position(start, self.people[id].floor);
        let mut best = None;
        let mut score = -1.;
        for k in 0..42 {
            let a = k as f32 * 2.4 + id as f32 * 0.55;
            let v = around.xz() + heading(a) * radius * (k as f32 / 41.).sqrt();
            if !self.nav.floor_clear(v, around.y)
                || !accept(v)
                || ((self.feet - around.y).abs() < BODY_HEIGHT
                    && v.distance(self.camera.p) < clearance(id) + 0.12)
                || self.people.iter().enumerate().any(|(j, p)| {
                    id != j
                        && self.alive(j)
                        && (around.y
                            - if p.route.is_empty() {
                                p.floor
                            } else {
                                p.intent.goal_floor
                            })
                        .abs()
                            < BODY_HEIGHT
                        && p.route.first().unwrap_or(&p.pos).distance_squared(v) < 0.93
                })
                || self.director.current.as_ref().is_some_and(|r| {
                    r.duet()
                        && r.phase != crate::events::Phase::Waiting
                        && (r.center - v).length() < 2.4
                })
            {
                continue;
            }
            let value = prefer(v);
            if value > score && self.nav.path_3d(origin, xz(v, around.y)).is_some() {
                if value >= 1. {
                    return Some(v);
                }
                best = Some(v);
                score = value;
            }
        }
        best
    }

    fn storm(&self) -> Option<[f32; 4]> {
        self.hotel
            .uncovered
            .filter(|_| self.mood.weather().shelter())
    }

    // Called after the higher-priority jobs in choose(). A guest already
    // walking to cover keeps that route, even while crossing the terrace.
    pub(crate) fn seek_shelter(&mut self, id: usize) {
        // One candidate per tick, including retries after a blocked exit.
        // This clock stops when the visit is suspended.
        if !(self.step_no as usize + 31 * id).is_multiple_of(73) {
            return;
        }
        let now = self.time();
        let a = &self.people[id];
        let storm = self.storm();
        if storm.is_none() && !a.intent.sheltering {
            return;
        }
        if a.solo
            || a.intent.gesture == Gesture::Piano
            || a.speaking > now
            || self.dialogue.waiting.get(id).is_some_and(|&end| end > now)
            || a.notice.startled(now).is_some()
            || self.hunted()
            || self.set.shoot.is_some() && self.set.stepped_aside[id]
        {
            return;
        }
        // The final invitation brings these two together before either
        // has a photograph mark.
        use crate::journey::{SCRIPT, slot};
        if self.contract().is_some_and(|c| c.idea().is_some())
            && (id == slot(&SCRIPT.subject) || id == slot(&SCRIPT.keeper))
        {
            return;
        }
        let Some(deck @ [left, top, right, bottom]) = storm else {
            if a.route.is_empty() {
                self.people[id].intent.cancel();
                self.people[id].next = now;
            }
            return;
        };
        let goal = a.route.first().copied().unwrap_or(a.pos);
        if !exposed(deck, goal, 0.) {
            return;
        }
        let from = a.pos;
        // Turn back from an outdoor destination while still inside, or
        // try the nearest edges of the open area first. Stay clear of the
        // threshold and of the other guests' reserved landing spots.
        let mut anchors = [
            from,
            vec2(left - 2.4, from.y),
            vec2(right + 2.4, from.y),
            vec2(from.x, top - 2.4),
            vec2(from.x, bottom + 2.4),
        ];
        anchors.sort_by(|a, b| {
            from.distance_squared(*a)
                .total_cmp(&from.distance_squared(*b))
        });
        let dry = |p| !exposed(deck, p, 1.35);
        let Some(cover) = anchors
            .into_iter()
            .find_map(|p| self.landing_where(id, p, 3.8, dry))
        else {
            return;
        };
        let wait = 4. + hash(id + 31) * 3. + from.distance(cover) / 1.7;
        if self.go(id, cover, "Taking shelter", wait) {
            let intent = &mut self.people[id].intent;
            intent.sheltering = true;
            if self.nav.line(xz(cover, 1.5), xz(goal, 1.5)) {
                intent.watch(goal);
            }
        }
    }

    pub fn round(&mut self, id: usize) {
        if self.people[id]
            .reaction
            .is_some_and(|r| r.live || r.threat > 0.)
        {
            return;
        }
        if self.party_next_destination(id) {
            return;
        }
        let storm = self.storm();
        let dry = |p| storm.is_none_or(|deck| !exposed(deck, p, 0.35));
        let job = JOBS.get(id).copied().unwrap_or("Guest");
        let stops = &HOUSE.rounds[job];
        let start = self.people[id].intent.next;
        for k in 0..stops.len() {
            let s = &stops[(start + k) % stops.len()];
            if s.action == Gesture::Pose && self.avoids_portrait(id) {
                continue;
            }
            if s.action == Gesture::Piano {
                let Some(p) = s.keyboard(&self.mood) else {
                    continue;
                };
                let goal = p + Vec2::Y * STAND_Z;
                if dry(goal)
                    && self.shot_clear(goal)
                    && self.landing(id, goal, 0.).is_some()
                    && self.go(
                        id,
                        goal,
                        &s.what,
                        31. + self.people[id].pos.distance(goal) / 1.4,
                    )
                {
                    let who = &mut self.people[id].intent;
                    who.next = start + k + 1;
                    who.face = Some(p);
                    who.gesture = Gesture::Piano;
                    return;
                }
                continue;
            }
            let p = place(&s.place).unwrap() + Vec2::from_array(s.offset);
            if !dry(p) {
                continue;
            }
            let open = |q| dry(q) && self.shot_clear(q);
            let destination = if id < NAMES.len() {
                self.landing_where(id, p, 1.65, open)
            } else {
                // Prefer a different part of the same stop. Never block an
                // otherwise valid route just because two guests look alike.
                self.preferred_landing(id, xz(p, 0.), 2.9, open, |q| {
                    self.people
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != id && same_cut(id, *j) && self.alive(*j))
                        .map(|(j, person)| {
                            let desired = if model_id(j) == model_id(id) {
                                2.6f32
                            } else {
                                2.2
                            };
                            person
                                .route
                                .first()
                                .unwrap_or(&person.pos)
                                .distance_squared(q)
                                / desired.powi(2)
                        })
                        .fold(1., f32::min)
                })
            };
            let Some(q) = destination else {
                continue;
            };
            let duration = 10. + self.rng(14) as f32 + self.people[id].pos.distance(q) / 1.45;
            if self.go(id, q, &s.what, duration) {
                let who = &mut self.people[id].intent;
                who.next = start + k + 1;
                who.face = place(&s.face);
                who.gesture = s.action;
                return;
            }
        }
        self.people[id].next = self.time() + 3.;
    }

    pub fn resting(&self, id: usize) -> Option<(Vec2, Gesture)> {
        let a = &self.people[id];
        if let Some(face) = a.intent.face
            && a.intent.gesture != Gesture::Idle
        {
            if a.intent.gesture == Gesture::Piano
                && !a
                    .intent
                    .station(&self.mood)
                    .is_some_and(|p| a.pos.distance(p) < 0.025)
            {
                return None;
            }
            return Some((face, a.intent.gesture));
        }
        if let Some(target) = a.follow {
            use crate::game::Follow;
            return Some((
                match target {
                    Follow::Player => self.camera.p,
                    Follow::Guest(i) => self.people[i].pos,
                },
                Gesture::Watch,
            ));
        }
        if self.mood.fire
            || self.set.room().is_some()
            || self.time() < a.directed
            || (id < NAMES.len() && a.intent.face.is_none())
        {
            return None;
        }
        // Whoever has been moved out of their circle has no use for its middle.
        if a.intent.circle {
            return a.intent.circle(a.pos).map(|p| (p, Gesture::Idle));
        }
        let mut nearest = 2.2 * 2.2;
        let mut other = None;
        for (j, b) in self.people.iter().enumerate() {
            if j == id || !self.alive(j) || !b.route.is_empty() || self.director.owns(j) {
                continue;
            }
            let d = b.pos.distance_squared(a.pos);
            if d < nearest
                && (a.floor - b.floor).abs() < 0.8
                && self.nav.walk_level(a.pos, b.pos, a.floor)
            {
                nearest = d;
                other = Some(b.pos);
            }
        }
        other
            .or(a.intent.face)
            .map(|target| (target, Gesture::Idle))
    }

    /// Local reflexes run without the model. An arrival breaks up a dance
    /// only if one of the participants can actually see the danger.
    pub fn startle(&mut self, alarms: &[Vec2]) {
        if alarms.is_empty() || self.mood.fire {
            return;
        }
        let range = if self.mood.dark {
            9.0
        } else {
            crate::reaction::THREAT_RANGE
        };
        let mut witnesses = vec![];
        for (i, a) in self.people.iter().enumerate() {
            if !self.alive(i)
                || a.frozen()
                || self.active_hunter(i)
                || self.at_chat(i)
                || self.set.working(i)
            {
                continue;
            }
            let eye = a.sight_point(1.56);
            let distance = |q: Vec2| a.pos.distance(q);
            if let Some(&at) = alarms
                .iter()
                .filter(|&&p| distance(p) < range && self.reaction_line(eye, xz(p, 2.4)))
                .min_by(|&&x, &&y| distance(x).total_cmp(&distance(y)))
            {
                witnesses.push((i, at));
            }
        }
        if witnesses
            .iter()
            .any(|&(i, _)| self.director.mark(i).is_some_and(|m| m.required))
        {
            self.hold("The party recoils.");
        }
        for (i, p) in witnesses {
            if self.director.mark(i).is_some() {
                self.release(i);
            }
            self.dread(i, xz(p, 2.9), DRAGON_REACH);
        }
    }

    /// A live threat stays frightening until it leaves or is far away.
    /// Delegates to the single unified threat loop in `reaction.rs`.
    pub(crate) fn keep_clear(&mut self) {
        self.maintain_fear();
    }

    pub fn evacuate(&mut self, first: bool) {
        let hot = &self.world.fire.hot;
        let threatened = |p: Vec2| hot.iter().any(|q| q.xz().distance_squared(p) < 7.);
        let mut exits: Vec<_> = match self.set.room() {
            Some(room) => room
                .places
                .iter()
                .map(|(key, target)| (key.as_str(), Vec2::from_array(target.at)))
                .collect(),
            None => HOUSE
                .refuges
                .iter()
                .map(|s| (s.as_str(), place(s).unwrap()))
                .collect(),
        };
        exits.retain(|(_, p)| !threatened(*p));
        let mut load = BTreeMap::<&str, usize>::new();
        let mut moves = vec![];
        for i in 0..CAST {
            let a = &self.people[i];
            if !self.alive(i) || a.frozen() || self.active_hunter(i) {
                continue;
            }
            if !first
                && a.activity.starts_with("Escaping")
                && !threatened(*a.route.first().unwrap_or(&a.pos))
                && (!a.route.is_empty() || self.nav.clear(a.pos))
            {
                continue;
            }
            let rank = |(key, p): &(&str, Vec2)| {
                let cost = a.pos.distance(*p);
                let pressure = load.get(key).copied().unwrap_or(0) as f32;
                cost + 1.85 * pressure
                    + if threatened(a.pos.lerp(*p, 0.24)) {
                        8.
                    } else {
                        0.
                    }
            };
            exits.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
            for &(key, center) in &exits {
                let available = |q: Vec2| {
                    !threatened(q)
                        && moves
                            .iter()
                            .all(|(_, p, _): &(usize, Vec2, &str)| q.distance(*p) > 0.98)
                };
                let Some(q) = self.landing_where(i, center, 4.7, available) else {
                    continue;
                };
                moves.push((i, q, key));
                *load.entry(key).or_default() += 1;
                break;
            }
        }
        for (i, p, exit) in moves {
            let line = if self.set.room().is_some() {
                "Escaping the fire".into()
            } else {
                format!("Escaping to the {exit}")
            };
            self.go(i, p, &line, 25.);
        }
    }
}

#[derive(Default, Copy, Clone)]
struct Neighbour {
    pos: Vec2,
    to: Vec2,
    lead: Vec2,
    radius: f32,
    eff_radius: f32,
    eff_radius_sq: f32,
}

static STEER_ROTATIONS: LazyLock<[Vec2; 19]> = LazyLock::new(|| {
    std::array::from_fn(|idx| {
        let k = idx as i32;
        if k == 0 {
            Vec2::X
        } else {
            let sign = if k % 2 == 1 { 1 } else { -1 };
            let angle = (sign * ((k + 1) / 2)) as f32 * 0.236;
            Vec2::from_angle(angle)
        }
    })
});

pub(crate) fn separation(i: usize, j: usize) -> f32 {
    if i == 0 || j == 0 { 0.735 } else { 0.57 }
}

impl Game {
    /// Actors have maximal freedom on their Detour corridor. Only search for
    /// another heading when the next step or its short preview is obstructed.
    pub fn walk_actor(&mut self, i: usize, target: Vec2) {
        let a = &self.people[i];
        let at = a.pos;
        let delta = target - at;
        let distance = delta.length();
        let hunt = self.active_hunter(i);
        let fleeing = self.mood.fire || a.reaction.is_some_and(|r| r.fleeing);
        let pace = if hunt {
            if self.r.tension >= 100 { 4.18 } else { 3.65 }
        } else if a.reaction.is_some_and(|r| r.fleeing && r.partner) {
            // As fast as a gown and shaking knees allow.
            2.
        } else if fleeing {
            2.7
        } else if self.unrest.intercepted(i) {
            2.6
        } else if self.director.mark(i).is_some_and(|m| {
            m.required
                || self
                    .dream
                    .mission()
                    .opportunity
                    .as_ref()
                    .is_some_and(|o| self.dream.answer == i && m.action == o.action)
        }) || self.set.working(i)
            || a.errand.is_some()
            || a.intent.sheltering
        {
            1.83
        } else {
            1.55
        };
        // Two steps to reach full speed, and one or two to stop.
        let gain = if hunt || fleeing { 5.5 } else { 2.2 };
        let left = distance
            + a.route
                .windows(2)
                .map(|leg| leg[0].distance(leg[1]))
                .sum::<f32>();
        // Nobody walks off backwards. Come round first, unless guarding or
        // backing away with both eyes on something.
        let ahead = delta.normalize_or_zero().dot(heading(a.yaw));
        let round = if hunt || a.notice.startled(self.time()).is_some() {
            1.
        } else {
            ((ahead + 0.25) / 0.75).clamp(0., 1.)
        };
        let brake = (2. * gain * left).sqrt().max(if hunt { 0.9 } else { 0.2 });
        let goal = (pace * round).min(brake);
        let speed = a.speed + (goal - a.speed).clamp(-2. * gain * DT, gain * DT);
        let max = distance.min(speed * DT);
        let preview = distance.min(0.57);
        let lookahead_dt = preview / pace;
        let dest = a.route[0];
        let mut near = [Neighbour::default(); CAST + 7];
        let mut count = 0;
        let mut add = |pos: Vec2, radius: f32, velocity: Vec2| {
            let to = pos - at;
            let d2 = to.length_squared();
            if (radius + 1.1).powi(2) > d2 {
                let eff_radius = radius.min(d2.sqrt());
                near[count] = Neighbour {
                    pos,
                    to,
                    lead: velocity * lookahead_dt,
                    radius,
                    eff_radius,
                    eff_radius_sq: eff_radius * eff_radius,
                };
                count += 1;
            }
        };
        if (a.floor - self.feet).abs() < BODY_HEIGHT {
            add(self.camera.p, self.personal_space(i), Vec2::ZERO);
        }
        if !hunt && !self.mood.fire {
            let (dragons, dn) = self.active_dragon_sites();
            for &site in &dragons[..dn] {
                if at.distance_squared(site) > 3.6_f32.powi(2) {
                    add(site, 3.6, Vec2::ZERO);
                }
            }
        }
        if let Some(r) = &self.director.current
            && r.duet()
            && !r.marks[i].is_some_and(|m| m.required)
            && r.marks[0].is_some()
        {
            add(r.center, 1.73, Vec2::ZERO);
        }
        if let Some((center, radius)) = self.shot_obstacle(i, at) {
            add(center, radius, Vec2::ZERO);
        }
        // Walk around a floating obstruction at chest or head height
        // before a kinematic shoulder bats it across a weightless room.
        // Keep the last few steps onto a mark possible. Small loose items
        // underfoot, panic and deliberate pursuit still resolve by contact.
        if !hunt && !a.reaction.is_some_and(|r| r.fleeing) && !self.mood.fire {
            let mut closest = 4.;
            let mut obstacle = None;
            for body in &self.world.bodies {
                let b = body.reservation_solid();
                if b.top() < a.floor + 0.91 || b.bottom() > a.floor + 1.80 {
                    continue;
                }
                let center = b.center.xz();
                let gap = at.distance_squared(center);
                if gap >= closest || delta.dot(center - at) < 0. {
                    continue;
                }
                let radius = 0.285 + 0.5 * b.size.xz().length();
                if dest.distance_squared(center) <= radius * radius {
                    continue;
                }
                closest = gap;
                obstacle = Some((center, radius));
            }
            if let Some((center, radius)) = obstacle {
                add(center, radius, Vec2::ZERO);
            }
        }
        for (j, b) in self.people.iter().enumerate() {
            if i != j && self.alive(j) && (a.floor - b.floor).abs() < BODY_HEIGHT {
                add(
                    b.pos,
                    separation(i, j),
                    if b.route.is_empty() {
                        Vec2::ZERO
                    } else {
                        b.intent.velocity
                    },
                );
            }
        }
        let near = &near[..count];
        let direction = delta.normalize_or_zero();
        let on_floor = self.nav.route_position(at, a.floor).y;
        let elevated = on_floor > Solid::STEP_OVER || a.intent.goal_floor > Solid::STEP_OVER;
        let inside = !elevated && !self.nav.clear(at);
        let preferred = a.intent.detour;
        let mut best = at;
        let mut winning = f32::NEG_INFINITY;
        let mut bias = 0;
        let rotations = &*STEER_ROTATIONS;
        for k in 0_i32..=18 {
            // Each passes to their right on a head-on approach. Hold the side
            // while blocked to avoid frame-to-frame steering oscillations.
            let sign = if k % 2 == 1 { 1 } else { -1 };
            let side = if k == 0 { 0 } else { sign as i8 };
            let v = if k == 0 {
                direction
            } else {
                rotations[k as usize].rotate(direction)
            };
            let q = at + v * max;
            let step = if elevated {
                let Some(y) = self.nav.guest_step(q, a.floor) else {
                    continue;
                };
                y
            } else {
                if !(self.nav.clear(q) || (inside && self.nav.player(q, 0.))) {
                    continue;
                }
                let y = self.nav.step_floor(q, FOOT_RADIUS);
                if y > 0. && !self.nav.body_clear(q, y, 0.33) {
                    continue;
                }
                y
            };
            if step > 0.
                && (step > self.headroom_at(q, step, BODY_HEIGHT) || !self.doorway_clear(q, step))
            {
                continue;
            }
            let mut score = v.dot(direction);
            if preferred != 0 && side != preferred && side != 0 {
                score -= 0.23
            }
            if k != 0 && !inside && !self.nav.floor_clear(at + v * preview.min(0.26), on_floor) {
                score -= 0.63;
            }
            for b in near {
                if q.distance_squared(b.pos) + 1e-7 < b.eff_radius_sq {
                    score = f32::NEG_INFINITY;
                    break;
                }
                let ahead = v * preview - b.lead;
                let closest = b.to
                    - ahead * (b.to.dot(ahead) / ahead.length_squared().max(1e-6)).clamp(0., 1.);
                score -= (b.eff_radius + 0.055 - closest.length()).clamp(0., 0.45) * 4.;
            }
            if score > winning {
                best = q;
                winning = score;
                bias = side;
            }
            if winning > 0.999 {
                break;
            }
        }
        let clock = self.time();
        // During a close guard step the feet can shuffle sideways or back.
        // Keep the raised hands facing the player instead of twisting 90°
        // into the direction of a two-step sidestep.
        let guard_step = hunt
            && at.distance_squared(self.camera.p) < 1.01_f32.powi(2)
            && dest.distance_squared(self.camera.p) < 0.90_f32.powi(2)
            && self.sight_of_player(i);
        let a = &mut self.people[i];
        a.pos = best;
        let motion = best - at;
        // Someone in the way takes the speed off as well.
        a.accelerate(if max < distance {
            speed.min(motion.length() / DT)
        } else {
            speed
        });
        a.intent.velocity += (motion / DT - a.intent.velocity) * 0.24;
        a.intent.detour = bias;
        if let Some(p) = a.notice.startled(clock).filter(|_| {
            !hunt && !self.mood.fire && a.follow.is_none() && !a.reaction.is_some_and(|r| r.fleeing)
        }) {
            a.turn(bearing(p - at), 9.);
        } else if guard_step {
            a.turn(bearing(self.camera.p - best), 10.);
        } else if motion.length_squared() > 1e-9 {
            a.turn(bearing(motion), 12.);
        } else if round < 1. {
            a.turn(bearing(delta), 12.);
        }
        // Skip a missed intermediate waypoint once the following leg is
        // accessible. Keep the final sub-cell approach exact for interactions.
        let shortcut = !elevated
            && a.route.len() > 1
            && distance < 0.90
            && self.nav.planned_portal(&a.route).is_none()
            && {
                let next = a.route[a.route.len() - 2];
                let v = next - best;
                near.iter().all(|b| {
                    let t = ((b.pos - best).dot(v) / v.length_squared().max(1e-6)).clamp(0., 1.);
                    (best + t * v).distance(b.pos) > b.radius
                }) && self.nav.straight(best, next)
            };
        if best.distance_squared(target) < 1e-7 || shortcut {
            a.route.pop();
            a.intent.best = f32::INFINITY;
            a.intent.stalled = 0.;
            a.intent.detour = 0;
            return;
        }
        if distance < a.intent.best - 0.038 {
            a.intent.best = distance;
            a.intent.stalled = 0.;
        } else if round > 0.5 || bias != 0 || winning == f32::NEG_INFINITY {
            a.intent.stalled += DT;
        }
        if a.intent.stalled < 0.56 || clock < a.intent.retry {
            return;
        }
        self.sidestep(i, dest, near);
    }

    /// A walk that ends early still takes a step to stop.
    pub(crate) fn coast(&mut self, i: usize) {
        let a = &self.people[i];
        if a.speed == 0.
            || a.intent.velocity.length_squared() < 1e-6
            || a.floor > self.nav.support_floor(a.pos, a.floor, FOOT_RADIUS) + 1e-4
        {
            let a = &mut self.people[i];
            a.intent.velocity = Vec2::ZERO;
            a.accelerate(0.);
            return;
        }
        let gain = if a.hunter.is_some() || self.mood.fire {
            11.
        } else {
            4.4
        };
        let speed = (a.speed - gain * DT).max(0.);
        let at = a.pos;
        let dir = a.intent.velocity.normalize();
        let q = at + dir * (speed * DT);
        let apart = |p: Vec2, r: f32| q.distance(p) >= r.min(at.distance(p));
        let clear = self.nav.guest_step(q, a.floor).is_some_and(|y| {
            y <= self.headroom_at(q, y, BODY_HEIGHT)
                && self.doorway_clear(q, y)
                && !self.fleet.blocked(q, y)
        }) && ((a.floor - self.feet).abs() >= BODY_HEIGHT
            || apart(self.camera.p, self.personal_space(i)))
            && self.people.iter().enumerate().all(|(j, b)| {
                i == j
                    || !self.alive(j)
                    || (b.floor - a.floor).abs() >= BODY_HEIGHT
                    || apart(b.pos, separation(i, j))
            });
        let a = &mut self.people[i];
        if clear {
            a.pos = q;
            a.intent.velocity = dir * speed;
            a.accelerate(speed);
        } else {
            a.intent.velocity = Vec2::ZERO;
            a.accelerate(0.);
        }
    }

    fn sidestep(&mut self, i: usize, dest: Vec2, near: &[Neighbour]) {
        let now = self.time();
        let a = &self.people[i];
        let at = a.pos;
        let required = self.director.mark(i).is_some_and(|m| m.required) || self.set.working(i);
        if !required
            && !self.director.owns(i)
            && a.hunter.is_none()
            && at.distance(dest) < 1.22
            && near.iter().any(|p| p.pos.distance(dest) < p.radius)
        {
            self.people[i].route.clear();
            return;
        }
        let mut avoid = Vec::with_capacity(near.len());
        for b in near {
            if b.pos.distance(dest) > b.radius + 0.02 {
                avoid.push((b.pos, b.radius + 0.055));
            }
        }
        for (j, b) in self.people.iter().enumerate() {
            if i != j
                && self.alive(j)
                && b.route.is_empty()
                && at.distance(b.pos) > 1.68
                && dest.distance(b.pos) > separation(i, j)
            {
                avoid.push((b.pos, separation(i, j) + 0.04));
            }
        }
        self.shot_avoid(i, at, dest, &mut avoid);
        let from = self.nav.route_position(at, a.floor);
        let path = if from.y > Solid::STEP_OVER || a.intent.goal_floor > Solid::STEP_OVER {
            self.nav.path_3d(from, xz(dest, a.intent.goal_floor))
        } else {
            self.nav
                .around(at, dest, &avoid)
                .or_else(|| self.nav.route(at, dest))
        };
        let a = &mut self.people[i];
        if let Some(route) = path {
            a.route = route;
        } else {
            a.route.clear();
        }
        a.intent.retry = now + 0.74;
        a.intent.stalled = 0.;
        a.intent.best = f32::INFINITY;
    }
}

impl Game {
    /// Passers-by yield to a guest trying to get to the stage, and to the
    /// player walking past.
    pub fn give_way(&mut self) {
        if !self.step_no.is_multiple_of(9) {
            return;
        }
        let now = self.time();
        for i in 0..CAST {
            let walker = &self.people[i];
            if walker.frozen() {
                continue;
            }
            let Some(&waypoint) = walker.route.last() else {
                continue;
            };
            if !(self.director.owns(i)
                || self.set.working(i)
                || self.mood.fire
                || walker.directed > now
                || walker.follow.is_some()
                || walker.intent.stalled > 0.2)
            {
                continue;
            }
            let from = walker.pos;
            let forward = (waypoint - from).normalize_or_zero();
            self.clear_the_way(Some(i), from, forward, walker.route[0], 1.61);
        }
        let speed = self.velocity.length();
        if speed > 0.8 && self.excursion.is_none() {
            let (from, forward) = (self.camera.p, self.velocity / speed);
            let reach = (0.9 * speed).max(1.6);
            self.clear_the_way(None, from, forward, from + forward * 4., reach);
        }
    }

    /// Whoever stands idle in a walker's path takes a short step aside,
    /// checked against the room, other guests and their reservations.
    fn clear_the_way(
        &mut self,
        walker: Option<usize>,
        from: Vec2,
        forward: Vec2,
        end: Vec2,
        reach: f32,
    ) {
        let now = self.time();
        let dir = forward.perp();
        for j in 0..CAST {
            let b = &self.people[j];
            if walker == Some(j)
                || (walker.map_or(self.feet, |i| self.people[i].floor) - b.floor).abs()
                    >= BODY_HEIGHT
                || !self.alive(j)
                || b.frozen()
                || b.hunter.is_some()
                || self.unrest.looks(j, now)
                || !b.route.is_empty()
                || b.seated > 0.
                || (self.party.is_waiter(j) && !walker.is_some_and(|w| self.director.owns(w)))
                || self.at_chat(j)
                || self.director.owns(j)
                || self.director.waiting_in_dark(j, now)
                || self.set.working(j)
                || b.directed > now
                || b.follow.is_some()
            {
                continue;
            }
            let pos = b.pos;
            let delta = pos - from;
            let side = delta.dot(dir);
            let room = walker.map_or(clearance(j), |i| separation(i, j)) + 0.14;
            if !(0.04..reach).contains(&delta.dot(forward)) || side.abs() > room {
                continue;
            }
            // Someone the player walks straight up to waits to be spoken to.
            // Nobody waits for a runner, and nobody moves for what they
            // cannot see.
            let step = if walker.is_some() {
                1.
            } else if (side.abs() < 0.2 && self.velocity.length() < 3.)
                || heading(b.yaw).dot(delta) > 0.2
                || (b.floor - self.feet).abs() > 0.8
                || !self.sight_of_player(j)
            {
                continue;
            } else {
                (room - side.abs() + 0.16).max(0.4)
            };
            let right = if side < 0. { -dir } else { dir } * step;
            let destinations = [
                right,
                -right,
                right * 1.3 + forward * 0.5,
                -right * 1.3 + forward * 0.5,
                forward * 1.25,
            ];
            for offset in destinations {
                let q = pos + offset;
                if q.distance(end) < room - 0.02
                    || ((b.floor - self.feet).abs() < BODY_HEIGHT
                        && q.distance(self.camera.p) < clearance(j) + 0.12)
                    || !self.shot_clear(q)
                    || !self.nav.walk_level(pos, q, b.floor)
                    || self.people.iter().enumerate().any(|(k, a)| {
                        self.alive(k)
                            && k != j
                            && (a.floor - b.floor).abs() < BODY_HEIGHT
                            && (a.pos.distance(q) < 0.75
                                || a.route.first().is_some_and(|p| p.distance(q) < 0.76))
                    })
                {
                    continue;
                }
                let b = &mut self.people[j];
                b.route.push(q);
                b.next = b.next.max(now + 1.4);
                b.intent.cancel();
                b.intent.goal_floor = b.floor;
                b.intent.face = Some(from);
                break;
            }
        }
    }
}

#[cfg(test)]
mod seating_tests {
    use super::*;

    #[test]
    fn varied_groups_have_unique_spots_and_reduce_adjacent_lookalikes() {
        let mut old = 0;
        let mut new = 0;
        let groups = crate::hotel::spots::HOTEL.groups;
        let group = |slot: usize| groups[(slot - NAMES.len()) / 3];
        for seed in (0..128).chain([613998, 1737324, u32::MAX]) {
            let seats = seating(seed, groups);
            assert_eq!(seats, seating(seed, groups));
            for (i, &seat) in seats.iter().take(NAMES.len()).enumerate() {
                assert_eq!(seat, i);
            }
            for i in NAMES.len()..CAST {
                assert!((NAMES.len()..NAMES.len() + groups.len() * 3).contains(&seats[i]));
                for j in NAMES.len()..i {
                    assert_ne!(seats[i], seats[j]);
                    if same_cut(i, j) {
                        assert_ne!(group(seats[i]), group(seats[j]), "seed {seed}: {i} and {j}");
                        old += usize::from(group(i).distance(group(j)) < 4.);
                        new += usize::from(group(seats[i]).distance(group(seats[j])) < 4.);
                    }
                }
            }
        }
        assert!(new * 2 < old, "close pairs {old} -> {new}");
    }

    #[test]
    fn first_round_staggers_reused_faces() {
        let stops = HOUSE.rounds["Guest"].len();
        for seed in [0, 1, 613998, u32::MAX] {
            let mut visits = vec![0; stops];
            for i in NAMES.len()..CAST {
                let start = Intent::new(i, seed).next;
                visits[start] += 1;
                for j in i.saturating_sub(8 * (stops - 1)).max(NAMES.len())..i {
                    if model_id(i) == model_id(j) {
                        assert_ne!(start, Intent::new(j, seed).next);
                    }
                }
            }
            let average = (CAST - NAMES.len()).div_ceil(stops);
            assert!(*visits.iter().max().unwrap() <= average + 1, "{visits:?}");
        }
    }
    #[test]
    #[ignore = "Simulate two performances at 32 receptions with different guest routes"]
    fn reception_queue_sweep() {
        let mut missed = vec![];
        for seed in [613998, 1737324, 613999].into_iter().chain(0..29) {
            let mut g = Game::new(seed).unwrap();
            g.start();
            for request in [
                "after the toast start the first dance",
                "after the dance set gravity to 20%",
            ] {
                g.queue_request(request, true).unwrap().unwrap();
            }
            for _ in 0..((g.dream.program().at("toast") as usize + 90) * 60) {
                g.tick();
                if (g.mood.gravity - 0.2).abs() < 0.001 {
                    break;
                }
            }
            if (g.mood.gravity - 0.2).abs() >= 0.001 {
                missed.push(seed);
            }
        }
        assert!(missed.is_empty(), "missed follow-ups {missed:?}");
    }
}

#[cfg(test)]
mod stories {
    use super::*;
    use glam::vec3;

    #[test]
    fn guest_follows_stairs_around_a_wall_and_replans_mid_flight() {
        let mut g = crate::game::stories::building();
        g.hotel.solids.push(crate::navigation::Solid::new(
            vec3(2., 5., 1.),
            vec3(0.3, 2.3, 1.7),
        ));
        g.replan();
        let i = 2;
        g.set.present[i] = true;
        g.people[i].pos = vec2(0., 11.);
        g.camera.p = vec2(4., 1.);
        for goal in [vec3(4., 3.85, 1.), vec3(0., 0., 11.)] {
            assert!(g.go_3d(i, goal, "Patrol", 120.));
            let mut replanned = false;
            for _ in 0..1300 {
                let Some(&waypoint) = g.people[i].route.last() else {
                    break;
                };
                let (pos, y) = (g.people[i].pos, g.people[i].floor);
                g.walk_actor(i, waypoint);
                g.avoid_motion(i, pos);
                assert!((g.people[i].floor - y).abs() < 0.20);
                if !replanned && (1.8..2.2).contains(&y) {
                    g.replan();
                    replanned = true;
                }
            }
            let a = &g.people[i];
            assert!(
                replanned && a.route.is_empty() && xz(a.pos, a.floor).distance(goal) < 0.02,
                "guest at {:?} -> {goal}, remaining {:?}",
                xz(a.pos, a.floor),
                a.route
            );
            if goal.y > 0. {
                assert!(!g.can_talk(i));
                assert!(!g.sight_of_player(i));
                g.people[i].speed = 1.;
                g.people[i].intent.velocity = Vec2::X;
                g.coast(i);
                assert!(g.people[i].pos.x > goal.x);
            }
        }
    }
}
