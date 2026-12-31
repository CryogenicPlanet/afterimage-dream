//! Facts are committed to the journal together, but a guest only receives
//! what they could witness. The local crowd never needs an inference call.
use crate::vigilance::Impact;
use crate::{data::*, game::Game, wardrobe::CAST};
use glam::Vec2;

mod report;
use report::{Line, report};

enum Witnesses {
    Everyone,
    Exterior(Option<Vec2>),
    Nearby(Vec2, f32),
    Group(Vec<Vec2>),
    // A hidden fault has a site. A change to playback speed has none.
    Private(Option<Vec2>),
}

#[derive(Default)]
pub struct Changes(Vec<(Line, Witnesses, Impact)>, Vec<usize>);
impl Changes {
    pub fn push(&mut self, text: String) {
        self.0
            .push((Line::Text(text), Witnesses::Everyone, Impact::Ordinary));
    }
    pub fn at(&mut self, at: Vec2, extent: f32, text: String) {
        self.0.push((
            Line::Text(text),
            Witnesses::Nearby(at, extent),
            Impact::Ordinary,
        ));
    }
    pub fn appeared(&mut self, at: Vec2, extent: f32, name: &str, on: Option<&str>) {
        self.0.push((
            Line::Arrival {
                name: name.to_owned(),
                on: on.map(str::to_owned),
            },
            Witnesses::Nearby(at, extent),
            Impact::Ordinary,
        ));
    }
    pub fn group(&mut self, points: Vec<Vec2>, text: String) {
        self.0
            .push((Line::Text(text), Witnesses::Group(points), Impact::Ordinary));
    }
    pub fn exterior(&mut self, at: Option<Vec2>, text: String) {
        self.0
            .push((Line::Text(text), Witnesses::Exterior(at), Impact::Ordinary));
    }
    pub fn private_at(&mut self, at: Vec2, text: String) {
        self.0.push((
            Line::Text(text),
            Witnesses::Private(Some(at)),
            Impact::Ordinary,
        ));
    }
    pub fn private(&mut self, text: String) {
        self.0
            .push((Line::Text(text), Witnesses::Private(None), Impact::Ordinary));
    }
    /// Mark this consequence only. Never let the audience for a public
    /// announcement stand in for witnesses to something in another room.
    pub fn impact(&mut self, impact: Impact) {
        if let Some(last) = self.0.last_mut() {
            last.2 = impact;
        }
    }
    /// These actions survive a scenery undo, so their contribution must too.
    pub fn lasting(&mut self, impact: Impact) {
        self.impact(impact);
        if !self.0.is_empty() {
            self.1.push(self.0.len() - 1);
        }
    }
    pub fn sites(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.0.iter().filter_map(|(_, site, _)| match *site {
            Witnesses::Everyone | Witnesses::Exterior(_) => None,
            Witnesses::Group(ref places) => places.first().map(|p| (*p, 0.4)),
            Witnesses::Nearby(at, r) => Some((at, r)),
            Witnesses::Private(at) => at.map(|p| (p, 0.2)),
        })
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn is_only_announcement(&self) -> bool {
        self.0.len() == 1 && matches!(&self.0[0].0, Line::Text(s) if s.starts_with("Announcement"))
    }
}

#[derive(Default)]
pub struct Attention {
    pub unusual: Option<f32>,
    pub observed_at: f32,
    pub next_thought: f32,
    pub glance: Option<Vec2>,
    pub glance_until: f32,
    /// Seconds since this glance began. The eyes go first and the feet follow.
    pub glancing: f32,
    pub shock: Option<(Vec2, f32)>,
}
impl Attention {
    pub fn startled(&self, now: f32) -> Option<Vec2> {
        self.shock.filter(|(_, end)| now < *end).map(|(p, _)| p)
    }
}

impl Game {
    /// Use the near surface of the changed object. A wall should not hide
    /// itself from the person who just saw it appear.
    pub fn sees(&self, id: usize, at: Vec2, extent: f32) -> bool {
        let from = self.people[id].pos;
        let ray = at - from;
        let range = if self.mood.dark { 4.5 } else { 11.5 };
        ray.length() < range + extent
            && self.nav.line(
                xz(from, 1.55),
                xz(at - ray.clamp_length_max(extent + 0.05), 1.39),
            )
    }

    // Sample openings at eye height. An opaque wall excludes a witness,
    // a waist-high rail does not. Use the actual direction for a local edit.
    fn outside_view(&self, id: usize, target: Option<Vec2>) -> Option<Vec2> {
        let p = self.people[id].pos;
        let eye = xz(p, 1.57);
        let clear = |q| self.nav.line(eye, xz(q, 2.45));
        if let Some(q) = target {
            return clear(q).then_some(q);
        }
        (0..16)
            .map(|k| p + heading(std::f32::consts::TAU * k as f32 / 16.) * 74.)
            .find(|&q| clear(q))
    }

    pub fn signal_from(&mut self, at: Vec2, text: &str) {
        let mut facts = Changes::default();
        facts.at(at, 0.3, text.into());
        self.notify(facts, false);
    }
    pub fn signal(&mut self, text: &str) {
        let mut facts = Changes::default();
        facts.push(text.into());
        self.notify(facts, false);
    }
    pub fn notify(&mut self, facts: Changes, changed: bool) -> String {
        self.observe(facts, changed, false).0
    }
    pub(crate) fn observe(&mut self, facts: Changes, changed: bool, assess: bool) -> (String, i32) {
        let mut combined = 0;
        let mut counts = vec![0; facts.0.len()];
        let now = self.time();
        let event = report(&facts.0.iter().map(|(line, _, _)| line).collect::<Vec<_>>());
        self.latest.clone_from(&event);
        let mut react = Vec::new();
        for id in 0..CAST {
            if !self.alive(id) || self.people[id].frozen() {
                continue;
            }
            let mut heard = vec![];
            let mut site = None;
            let mut impossible = 0;
            for (n, (line, location, impact)) in facts.0.iter().enumerate() {
                match *location {
                    Witnesses::Private(_) => continue,
                    Witnesses::Group(ref places) => {
                        let Some(&at) = places.iter().find(|&&q| self.sees(id, q, 0.65)) else {
                            continue;
                        };
                        site = Some(at);
                    }
                    Witnesses::Exterior(target) => {
                        let Some(at) = self.outside_view(id, target) else {
                            continue;
                        };
                        site = Some(at);
                    }
                    Witnesses::Nearby(p, r) if !self.sees(id, p, r) => continue,
                    Witnesses::Nearby(p, _) => site = Some(p),
                    Witnesses::Everyone => {}
                }
                counts[n] += 1;
                if assess && *impact != Impact::Ordinary {
                    self.people[id].notice.unusual = Some(now);
                }
                if *impact == Impact::Impossible {
                    impossible += 1;
                }
                heard.push(line);
            }
            if impossible >= 2 {
                combined += 1;
            }
            if heard.is_empty() {
                continue;
            }
            let a = &mut self.people[id];
            if changed && let Some(p) = site {
                a.notice.glance = Some(p);
                a.notice.glance_until =
                    now + 1.48 + crate::geometry::hash(id + self.step_no as usize) * 1.24;
            }
            if id >= NAMES.len() {
                continue;
            }
            let notice = report(&heard);
            a.observation = Some(notice);
            a.notice.observed_at = now;
            if changed
                && self.automatic
                && now >= a.notice.next_thought
                && a.hunter.is_none()
                && (now >= a.directed || a.notice.startled(now).is_some())
                && !self.at_chat(id)
                && !self.set.working(id)
            {
                react.push(id);
            }
        }
        // A nearby witness gets first say, then the subject. Others retain
        // their observation for conversation or their ordinary next turn.
        react.sort_by_key(|&id| {
            ((self.people[id].pos.distance(self.camera.p) * 10.) as i32)
                - if id == 0 { 55 } else { 0 }
        });
        for i in react.into_iter().take(2) {
            self.think(i);
        }
        // A compound edit is one beat. Charge for its strongest observed
        // effect, never for the number of helpers or how the request sounded.
        let mut refundable = 0;
        if assess
            && counts
                .iter()
                .zip(&facts.0)
                .any(|(&n, (_, _, i))| n > 0 && *i != Impact::Ordinary)
        {
            let roll = self.rng(100);
            let before = self.r.tension;
            let cost = |i, n| crate::vigilance::react(i, n, before, roll);
            // A catastrophe needs witnesses who observed both impossibilities.
            // Two disconnected groups don't pool their knowledge.
            let mut strongest = (cost(Impact::Catastrophic, combined), combined, None);
            let mut lasting = 0;
            for (idx, (&n, (cause, _, impact))) in counts.iter().zip(&facts.0).enumerate() {
                let delta = cost(*impact, n);
                if facts.1.contains(&idx) {
                    lasting = lasting.max(delta);
                }
                if delta > strongest.0 {
                    strongest = (delta, n, Some(cause));
                }
            }
            if strongest.0 > 0 {
                let cause = strongest.2.map(|line| report(&[line]));
                self.raise_alarm(
                    strongest.0,
                    strongest.1,
                    cause
                        .as_deref()
                        .unwrap_or("Several impossible changes coincide."),
                );
            }
            refundable = (self.r.tension - before - lasting).max(0);
        }
        (event, refundable)
    }
    pub(crate) fn raise_alarm(&mut self, delta: i32, count: usize, cause: &str) {
        if delta <= 0 || self.r.outcome != 0 {
            return;
        }
        let before = self.r.tension;
        self.blood(delta.min(85));
        let paid = self.r.tension - before;
        if paid <= 0 {
            return;
        }
        let summary = format!(
            "+{paid}   ·   {count} {} saw it",
            if count == 1 { "guest" } else { "guests" }
        );
        self.record("Subconscious", &format!("{summary}   {cause}"));
        self.alarm = Some((self.ui_time() + 5., summary));
    }

    pub fn think(&mut self, i: usize) {
        if !self.automatic
            || !self.alive(i)
            || self.people[i].frozen()
            || self.requests.contains(&i)
            || self.time() < self.people[i].notice.next_thought
        {
            return;
        }
        self.people[i].notice.next_thought = self.time() + 12.;
        self.requests.push(i);
    }
}
