//! What has a guest's eyes for a moment besides their task: the thing that
//! just hit them, whoever threw it, and the player walking up to them.
//! A glance never takes anyone off a route or a mark.
use super::{CAST, DT, Game, clearance, heading, xz};
use crate::{
    geometry::hash, life::actor_name, native::CONTACT_KIND_ACTOR, perception::Changes,
    vigilance::Impact,
};
use glam::{Vec3, Vec3Swizzles};
use std::f32::consts::PI;

/// Momentum in kg m/s that a person feels, that unbalances them, and that
/// everyone nearby takes seriously.
const TOUCH: f32 = 1.;
const STAGGER: f32 = 5.;
const BLOW: f32 = 14.;
/// Seconds after a throw in which its owner can still be blamed.
pub(crate) const BLAME: f32 = 4.;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Regard {
    /// A loose body, where it was last seen, and when to look away.
    object: Option<(i32, Vec3, f32)>,
    /// Look for the thrower after the object.
    blame: bool,
    /// Meets the player's eyes between these times.
    meet: [f32; 2],
    /// Has not greeted the player yet this time, or has and may look back.
    greeted: bool,
    rested: f32,
    looks: usize,
    /// Seconds with someone standing too close. Negative after giving way.
    crowded: f32,
    /// When a greeting dips the head.
    nod: f32,
    /// Too soon to feel another knock.
    numb: f32,
}

impl Game {
    /// Loose objects land on people as well as on floors.
    pub(super) fn feel_objects(&mut self) {
        let hits: Vec<_> = self
            .world
            .impacts_since(self.felt)
            .filter(|h| h.kind_b == CONTACT_KIND_ACTOR && !h.persisted && h.impulse > TOUCH)
            .collect();
        self.felt = self.world.impact_serial();
        let now = self.time();
        for hit in hits {
            let gap = |p: Vec3| p.xz().distance(hit.pos.xz());
            let nearest = (0..CAST)
                .filter(|&i| {
                    let height = hit.pos.y - self.people[i].floor;
                    self.set.present[i]
                        && if self.people[i].fallen {
                            (-0.1..0.7).contains(&height)
                        } else {
                            (-0.1..2.1).contains(&height)
                        }
                })
                .map(|i| (i, gap(self.people[i].cloth())))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            // The player's own shins report the same way.
            let Some((i, _)) =
                nearest.filter(|&(_, d)| d < 0.75 && d < self.camera.p.distance(hit.pos.xz()))
            else {
                continue;
            };
            let thrown = self
                .world
                .thrown
                .is_some_and(|(id, at)| id == hit.handle_a && now - at < BLAME);
            let push = (self.people[i].cloth() - hit.pos)
                .with_y(0.)
                .normalize_or_zero();
            if self.people[i].fallen {
                if hit.impulse > STAGGER {
                    self.strike_person(i, push, hit.pos, (hit.impulse / BLOW).min(1.2));
                }
                continue;
            }
            if self.people[i].frozen() || now < self.people[i].regard.numb {
                continue;
            }
            let r = &mut self.people[i].regard;
            r.numb = now + 0.6;
            r.object = Some((hit.handle_a, hit.pos, now + 0.9));
            r.blame = thrown;
            if hit.impulse < STAGGER {
                continue;
            }
            let shove = (0.35 + 0.06 * hit.impulse).min(1.9);
            self.turn_to_the_hurt(i, 2.4 + 0.2 * hit.impulse);
            self.catch_balance(i, hit.pos, push * shove);
            if thrown {
                let what = self
                    .world
                    .bodies
                    .iter()
                    .find(|b| b.id == hit.handle_a)
                    .map_or("Something", |b| b.prop.name())
                    .to_owned();
                let mut facts = Changes::default();
                facts.at(
                    self.people[i].pos,
                    0.4,
                    format!("{what} hits {}.", actor_name(i)),
                );
                if hit.impulse > BLOW {
                    facts.impact(Impact::Odd);
                }
                let line = self.observe(facts, true, true).0;
                self.record("In hand", &line);
            }
        }
    }

    /// A shoulder at a run moves people, from whichever side it comes, and
    /// costs the runner most of their speed.
    pub(super) fn barge(&mut self) {
        let now = self.time();
        if self.excursion.is_some() || self.velocity.length() < 1.8 {
            return;
        }
        for i in 0..CAST {
            let a = &self.people[i];
            let gap = a.pos - self.camera.p;
            let d = gap.length().max(0.01);
            let closing = self.velocity.dot(gap / d) - a.motion.speed * heading(a.yaw).dot(gap / d);
            if d > self.personal_space(i) + 0.07
                || closing < 1.8
                || now < a.regard.numb
                || !self.alive(i)
                || a.frozen()
                || a.hunter.is_some()
                || self.unrest.intercepted(i)
                || (a.floor - self.feet).abs() > 0.8
            {
                continue;
            }
            let hard = closing > 3.4;
            let touch = xz(a.pos - gap / d * 0.2, a.floor + 1.3);
            let r = &mut self.people[i].regard;
            r.numb = now + 1.1;
            r.meet = [now + 0.12, now + if hard { 2.6 } else { 1.4 }];
            r.rested = r.meet[1] + 2.;
            r.greeted = true;
            r.crowded = -3.;
            if hard {
                self.turn_to_the_hurt(i, 3.6);
            }
            self.catch_balance(i, touch, xz(gap / d * (0.3 * closing).min(1.7), 0.));
            if !self.occupied(i) {
                let n = &mut self.people[i].notice;
                n.glance = Some(self.camera.p);
                n.glance_until = n.glance_until.max(now + if hard { 2.4 } else { 1.2 });
            }
            self.velocity -= gap / d * (0.65 * closing);
        }
    }

    /// People near a knock jump, and look at whoever took it. A husband or a
    /// wife goes to them.
    fn turn_to_the_hurt(&mut self, who: usize, reach: f32) {
        let now = self.time();
        self.startle_beside(who, reach);
        let at = self.people[who].pos;
        for i in 0..CAST {
            let d = self.people[i].pos.distance(at);
            let spouse = who < 2 && i == 1 - who;
            let noticed = self.people[i].reaction.is_some_and(|r| r.who == Some(who));
            if i == who || !noticed || self.occupied(i) {
                continue;
            }
            let until = now + 1.1 + 1.6 * hash(self.dream.seed as usize + i * 59);
            let n = &mut self.people[i].notice;
            n.glance = Some(at);
            n.glance_until = n.glance_until.max(until);
            if spouse && d > 1.15 {
                let from = self.people[i].pos;
                let beside = at + (from - at).normalize_or_zero() * 1.02;
                if let Some(goal) =
                    self.landing_where(i, beside, 0.12, |q| self.nav.straight(from, q))
                {
                    self.people[i].direct(vec![goal], "Making sure they are all right", now + 3.4);
                }
            }
        }
    }

    /// Water comes down over their shoes, or gets up off the table beside them.
    /// Each steps back after a moment of their own, so call it on every tick.
    pub(crate) fn step_back_from(&mut self, at: Vec3, since: f32) {
        for i in 0..CAST {
            let p = &self.people[i];
            let gap = p.pos - at.xz();
            let d = gap.length();
            let moment = 0.5 * hash(i + 60);
            if d < 3.8
                && (moment..moment + DT).contains(&since)
                && (p.floor - at.y).abs() < 0.5
                && p.route.is_empty()
            {
                let back = gap.normalize_or(-heading(p.yaw));
                let push = (2.2 - 0.6 * d).max(0.9);
                if self.catch_balance(i, at, xz(back * push, 0.)) && !self.occupied(i) {
                    // Backwards, with both eyes on it.
                    self.people[i].notice.shock = Some((at.xz(), self.time() + 1.2));
                }
            }
        }
    }

    /// Where a guest with nothing more pressing to look at looks now.
    pub(super) fn regard(&mut self, i: usize) -> Option<Vec3> {
        if self.rapt(i) {
            return self.people[i].notice.glance.map(|p| xz(p, 1.4));
        }
        let now = self.time();
        let a = &self.people[i];
        if a.notice.startled(now).is_some()
            || a.reaction
                .is_some_and(|r| r.live || r.threat > 0. || r.loud || r.witnessed)
        {
            return None;
        }
        let player = xz(self.camera.p, self.camera.eye);
        let mut r = a.regard;
        let gap = self.camera.p - a.pos;
        let d = gap.length().max(0.01);
        let front = heading(a.yaw).dot(gap / d);
        let speed = self.velocity.length();
        let closing = -self.velocity.dot(gap / d);
        let roll = hash(self.dream.seed as usize + i * 173 + r.looks * 37);
        let same_level = (self.feet - a.floor).abs() < 0.9;
        let sees = self.sight_of_player(i);

        // Someone running straight at you gets a flinch, two raised hands and
        // half a step, whatever you were doing with your eyes.
        if same_level && d < 2. && closing > 4. && front > -0.1 && r.crowded >= 0. && sees {
            r.meet = [now, now + 1.1 + 0.6 * roll];
            r.rested = r.meet[1] + 2.;
            r.greeted = true;
            r.crowded = -3.;
            self.catch_balance(i, player, xz(-gap / d, 0.) * 0.9);
        }
        // Nose to nose for two seconds is long enough.
        let close = same_level && d < clearance(i) + 0.24 && front > 0.5 && sees;
        r.crowded = if close || r.crowded < 0. {
            r.crowded + DT
        } else {
            (r.crowded - 2. * DT).max(0.)
        };
        if r.crowded > 2. {
            r.crowded = -8.;
            let from = self.people[i].pos;
            if !self.occupied(i)
                && let Some(goal) = self.landing_where(i, from - gap / d * 0.5, 0.4, |q| {
                    q.distance(self.camera.p) > d + 0.25 && self.nav.straight(from, q)
                })
            {
                // Backwards, without turning their back on you.
                self.people[i].direct(vec![goal], "Making room", now + 1.6);
                self.people[i].notice.shock = Some((self.camera.p, now + 1.2));
            }
        }

        let near = same_level && d < 2.2 && front > 0.64;
        let running = same_level && speed > 4. && d < 7. && front > 0.2;
        if d > 4. {
            r.greeted = false;
        }
        if now >= r.rested && (near || running) && sees {
            // The first look holds, then a shorter one checks that they are
            // still there. Someone running past gets a glance from most people.
            let (wait, hold, rest) = match (near, r.greeted) {
                (true, false) => (0., 1.5 + 1.5 * roll, 1.4 + roll),
                (true, true) => (0., 0.6 + 0.6 * roll, 6. + 7. * roll),
                (false, _) if roll < 0.25 => (0., 0., 1.5),
                (false, _) => (0.35 * roll, 0.6 + 0.8 * roll, 2.5 + 3. * roll),
            };
            r.meet = [now + wait, now + wait + hold];
            r.rested = r.meet[1] + rest;
            r.greeted |= near;
            r.looks += 1;
            if near && rest < 4. {
                r.nod = now + 0.3;
            }
        }

        // The bride looks up as you come in.
        if i == 0 && r.looks == 0 && now < 1. && d < 6. && front > 0.3 {
            r.meet = [1.1, 4.4];
            r.rested = 6.;
            r.nod = 2.4;
            r.looks = 1;
        }

        if !sees {
            r.meet = [0.; 2];
            if now < r.nod {
                r.nod = 0.;
            }
        }
        let mut target = (r.meet[0]..r.meet[1]).contains(&now).then_some(player);
        if let Some((id, _, until)) = r.object {
            if let Some(b) = self.world.bodies.iter().find(|b| b.id == id) {
                let at = b.center();
                if now < until {
                    r.object = Some((id, at, until));
                    let eye = self.people[i].sight_point(1.56);
                    if self.nav.line(eye, at) {
                        target = Some(at);
                    }
                } else {
                    r.object = None;
                    if std::mem::take(&mut r.blame) && sees {
                        r.meet = [now, now + 1.8];
                        r.rested = now + 5.;
                        target = Some(player);
                    }
                }
            } else {
                r.object = None;
                r.blame = false;
            }
        }
        self.people[i].regard = r;
        target
    }
}

impl super::Person {
    #[cfg(test)]
    pub(crate) fn regard_object(&self) -> bool {
        self.regard.object.is_some()
    }
    /// A small dip of the head for someone who has just walked up.
    pub(super) fn nod(&mut self, now: f32) {
        let t = (now - self.regard.nod) / 0.55;
        self.motion.nod = if self.regard.nod > 0. && (0.0..1.).contains(&t) {
            0.13 * (PI * t).sin().powi(2)
        } else {
            0.
        };
    }
}
