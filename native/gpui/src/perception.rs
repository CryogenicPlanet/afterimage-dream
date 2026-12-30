//! Facts are committed to the journal together, but a guest only receives
//! what they could witness. The local crowd never needs an inference call.
use crate::{data::*, game::Game, wardrobe::CAST};
use glam::Vec2;

#[derive(Default)]
pub struct Changes(Vec<(String, Option<(Vec2, f32)>)>);
impl Changes {
    pub fn push(&mut self, text: String) {
        self.0.push((text, None));
    }
    pub fn at(&mut self, at: Vec2, extent: f32, text: String) {
        self.0.push((text, Some((at, extent))));
    }
    pub fn sites(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.0.iter().filter_map(|(_, site)| *site)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Default)]
pub struct Attention {
    pub observed_at: f32,
    pub next_thought: f32,
    pub glance: Option<Vec2>,
    pub glance_until: f32,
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
        let now = self.time();
        let event = facts
            .0
            .iter()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        self.latest.clone_from(&event);
        let mut react = Vec::new();
        for id in 0..CAST {
            if !self.set.present[id] {
                continue;
            }
            let mut heard = vec![];
            let mut site = None;
            for (line, location) in &facts.0 {
                if let Some((p, r)) = *location {
                    if !self.sees(id, p, r) {
                        continue;
                    }
                    site = Some(p);
                }
                heard.push(line.as_str());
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
            let notice = heard.join(" ");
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
        event
    }

    pub fn think(&mut self, i: usize) {
        if !self.automatic
            || self.requests.contains(&i)
            || self.time() < self.people[i].notice.next_thought
        {
            return;
        }
        self.people[i].notice.next_thought = self.time() + 12.;
        self.requests.push(i);
    }
}
