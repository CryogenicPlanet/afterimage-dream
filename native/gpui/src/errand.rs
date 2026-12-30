//! Ask a guest to check an object. A job never contains the solution.
//! Guest and player inspect the same Trace. The result reaches the notebook
//! only after the guest returns and is in earshot.
use crate::{
    data::{Gesture, NAMES, xz},
    evidence::Trace,
    game::{Channel, Game, Mode},
};
use glam::{Vec2, Vec3, Vec3Swizzles};

#[derive(Clone, Copy, Debug)]
enum Phase {
    Outbound,
    Inspecting(f32),
    Returning(Option<&'static str>),
}
#[derive(Clone, Copy, Debug)]
pub struct Errand {
    room: &'static str,
    phase: Phase,
    started: f32,
    retry: f32,
    blocked: Option<f32>,
    pub gaze: Option<Vec3>,
}
impl Errand {
    pub fn description(self) -> String {
        match self.phase {
            Phase::Outbound => format!("On the way to the {}", self.room),
            Phase::Inspecting(_) => format!("Checking the {}", self.room),
            Phase::Returning(_) => "Coming back to you".into(),
        }
    }
    pub fn gesture(self) -> Gesture {
        match (self.phase, self.room) {
            (Phase::Inspecting(_), "toast") => Gesture::Watch,
            (Phase::Inspecting(_), _) => Gesture::Tickets,
            _ => Gesture::Watch,
        }
    }
}

impl Game {
    pub fn sites(&self) -> impl Iterator<Item = &Trace> {
        self.hotel.traces.iter().filter(|_| self.frame.is_none())
    }
    pub fn check_target(&self, words: &[&str]) -> Option<&'static str> {
        let matches = |aliases: &[&str]| words.iter().any(|w| aliases.contains(w));
        self.sites()
            .find(|t| words.contains(&t.room))
            .or_else(|| {
                self.sites().find(|t| match t.room {
                    "garage" => matches(&[
                        "bag",
                        "bags",
                        "luggage",
                        "trunk",
                        "cases",
                        "case",
                        "suitcases",
                        "suitcase",
                    ]),
                    "kitchen" => matches(&["ledger", "logbook", "book", "registry"]),
                    "suites" => matches(&["suite", "letter", "receipt", "302", "envelope"]),
                    "garden" => matches(&["veil", "terrace", "balcony", "flowers"]),
                    "toast" => matches(&["microphone", "mic"]),
                    _ => false,
                })
            })
            .map(|t| t.room)
    }
    fn approach_trace(&self, i: usize, t: Trace) -> Option<Vec2> {
        self.landing_where(i, t.point.xz(), 1.65, |p| {
            let distance = p.distance(t.point.xz());
            (0.60..=1.65).contains(&distance)
                && self.nav.line(xz(p, 1.56), t.point)
                && self.world.clear_ray(xz(p, 1.56), t.point)
        })
    }
    pub fn investigate(&mut self, i: usize, target: &str) -> bool {
        if i >= NAMES.len()
            || !self.can_talk(i)
            || self.people[i].anxiety >= 60
            || self.people[i].hunter.is_some()
            || self.mood.fire
        {
            return false;
        }
        let Some(t) = self
            .sites()
            .find(|t| t.room.eq_ignore_ascii_case(target))
            .copied()
        else {
            return false;
        };
        let Some(goal) = self.approach_trace(i, t) else {
            return false;
        };
        let Some(path) = self.nav.approach(self.people[i].pos, goal) else {
            return false;
        };
        self.release(i);
        let now = self.time();
        let job = Errand {
            room: t.room,
            phase: Phase::Outbound,
            started: now,
            retry: now + 0.4,
            blocked: None,
            gaze: None,
        };
        let a = &mut self.people[i];
        a.direct(path, &job.description(), now + 4.);
        a.errand = Some(job);
        self.record(NAMES[i], &format!("Going to check the {}.", t.room));
        true
    }
    pub fn continue_errand(&mut self, i: usize, mut job: Errand) {
        let now = self.time();
        let p = self.people[i].pos;
        if self.mood.fire
            || self.director.owns(i)
            || self.people[i].anxiety >= 60
            || now - job.started > 96.
        {
            self.people[i].directed = now;
            self.people[i].next = now;
            if !self.mood.fire && !self.director.owns(i) {
                self.people[i].direct(vec![], "Waiting", now + 1.);
            }
            self.record(NAMES[i], "Stopped searching.");
            return;
        }
        let Some(t) = self.sites().find(|t| t.room == job.room).copied() else {
            return;
        };
        let ready = now >= job.retry;
        if ready {
            job.retry = now + 0.38;
        }
        job.gaze = None;
        let a = &mut self.people[i];
        a.directed = now + 1.5;
        a.next = now + 1.5;
        match job.phase {
            Phase::Outbound | Phase::Inspecting(_) => {
                let eye = xz(p, 1.56);
                let close = p.distance(t.point.xz()) <= 1.72
                    && self.nav.line(eye, t.point)
                    && self.world.clear_ray(eye, t.point);
                if close {
                    a.route.clear();
                    job.gaze = Some(t.point);
                    if self.mood.dark {
                        job.phase = Phase::Outbound;
                        let start = *job.blocked.get_or_insert(now);
                        if now - start > 6. {
                            job.phase =
                                Phase::Returning(Some("The lights were out. I couldn’t read it."));
                        }
                    } else {
                        job.blocked = None;
                        if let Phase::Inspecting(until) = job.phase {
                            if now >= until {
                                job.phase = Phase::Returning(None);
                                job.gaze = None;
                                self.record(NAMES[i], &format!("Checked the {}.", t.room));
                            }
                        } else {
                            job.phase = Phase::Inspecting(now + 1.65);
                        }
                    }
                } else if ready {
                    job.phase = Phase::Outbound;
                    if self.people[i].route.is_empty() {
                        if let Some(path) = self
                            .approach_trace(i, t)
                            .and_then(|q| self.nav.approach(p, q))
                        {
                            self.people[i].route = path;
                        } else if now - *job.blocked.get_or_insert(now) > 4. {
                            job.phase =
                                Phase::Returning(Some("I couldn’t get close enough to check."));
                        }
                    }
                }
            }
            Phase::Returning(problem) => {
                let target = self.camera.p;
                if p.distance(target) < 2.45 && self.can_talk(i) {
                    self.people[i].route.clear();
                    job.gaze = Some(xz(target, self.camera.eye));
                    // Don't interrupt a current chat or overwrite a live reply.
                    if self.mode == Mode::Play
                        && self.dialogue.waiting.iter().all(|w| *w <= now)
                        && (self.until <= now || self.speech.is_empty())
                    {
                        let details = problem.map(str::to_string).unwrap_or_else(|| {
                            self.dream.fill(&self.dream.mission().clues[t.room])
                        });
                        if problem.is_none() {
                            self.evidence(
                                t.room,
                                format!("{} checked the {}. {details}", NAMES[i], t.room),
                            );
                        }
                        self.people[i].direct(vec![], "Reporting back", now + 5.);
                        self.people[i].directed = now + 3.5;
                        self.spoken(i, &details);
                        self.listen(Channel::Guest(i), "", &details);
                        return;
                    }
                } else if ready
                    && self.people[i].route.first().is_none_or(|&q| {
                        q.distance(target) > 2.25
                            || !self.nav.line(xz(q, 1.54), xz(target, self.camera.eye))
                    })
                {
                    let near = target + (p - target).normalize_or_zero() * 1.45;
                    if let Some(path) = self
                        .landing_where(i, near, 2.74, |q| {
                            q.distance(target) < 2.19
                                && self.nav.line(xz(q, 1.54), xz(target, self.camera.eye))
                        })
                        .and_then(|q| self.nav.approach(p, q))
                    {
                        self.people[i].route = path;
                    }
                }
            }
        }
        let a = &mut self.people[i];
        if ready || a.activity.is_empty() {
            a.activity =
                if self.mood.dark && job.gaze.is_some() && matches!(job.phase, Phase::Outbound) {
                    "Waiting for light".into()
                } else {
                    job.description()
                };
        }
        a.errand = Some(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{bearing, heading};

    pub(super) fn meet(g: &mut Game, i: usize) {
        let pos = g.people[i].pos;
        g.camera.p = (0..24)
            .map(|j| pos + heading(j as f32 * 0.261799) * 1.59)
            .find(|&p| g.nav.player(p, 0.) && g.nav.line(xz(p, 1.63), xz(pos, 1.57)))
            .unwrap();
        g.camera.yaw = bearing(g.camera.p - pos);
        assert!(g.can_talk(i));
    }
    #[test]
    fn opening_a_shortcut_while_the_guest_is_walking_changes_their_route() {
        let duration = |shortcut| {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            let id = 5;
            meet(&mut g, id);
            assert!(g.decide(id, "inspect", "garage", "Checking", true));
            g.camera = crate::stage::Camera::default();
            for step in 0..5400 {
                if shortcut && step == 45 {
                    g.quick_effect("Open the garage").unwrap().unwrap();
                }
                g.tick();
                if g.opened.contains("garage") {
                    return g.time();
                }
            }
            panic!(
                "Missing report: {} {:?} {}",
                g.people[id].activity, g.people[id].pos, g.speech
            )
        };
        let long = duration(false);
        let short = duration(true);
        println!("Walking round {long} seconds, with a doorway {short} seconds");
        assert!(short + 8. < long);
    }
    #[test]
    fn useful_help_requires_both_legs_of_a_trip() {
        for index in 0..3 {
            let seed = 1737324 + index;
            let sites = Game::new(seed)
                .unwrap()
                .sites()
                .map(|t| t.room)
                .collect::<Vec<_>>();
            assert!(!sites.is_empty());
            for site in sites {
                let mut g = Game::new(seed).unwrap();
                g.start();
                let i = 4;
                meet(&mut g, i);
                assert!(!g.decide(i, "inspect", site, "Checking", false));
                let reply = g.local_reply(i, &format!("Check the {site} and report back"));
                assert!(g.people[i].errand.is_some(), "{seed} {site} {reply}");
                g.camera = crate::stage::Camera::default();
                let mut checked = false;
                for _ in 0..(60 * 86) {
                    if let Some(job) = g.people[i].errand {
                        assert!(!g.opened.contains(site), "Premature reveal");
                        if matches!(job.phase, Phase::Inspecting(_)) {
                            let t = g.sites().find(|t| t.room == site).unwrap();
                            assert!(g.nav.line(xz(g.people[i].pos, 1.56), t.point));
                            checked = true;
                        }
                    } else {
                        break;
                    }
                    g.tick();
                }
                assert!(
                    checked && g.opened.contains(site) && g.can_talk(i),
                    "{seed} {site} {} {:?} {:?} {:?} {} {}",
                    g.time(),
                    g.people[i].errand,
                    g.people[i].pos,
                    g.people[i].route,
                    g.people[i].activity,
                    g.speech
                );
                assert!(
                    g.speech
                        .contains(&g.dream.fill(&g.dream.mission().clues[site]))
                );
            }
        }
    }
    #[test]
    fn lights_and_changed_instructions_matter() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let i = 5;
        meet(&mut g, i);
        let _ = g.local_reply(i, "Please check the bags for me");
        assert_eq!(g.people[i].errand.unwrap().room, "garage");
        assert!(g.decide(i, "stay", "here", "Waiting", true));
        assert!(g.people[i].errand.is_none());
        g.rule("w.dark=true", 0).unwrap();
        assert!(g.decide(i, "inspect", "garden", "Checking", true));
        for _ in 0..4500 {
            if g.people[i].errand.is_none() {
                break;
            }
            g.tick();
        }
        assert!(
            g.speech.contains("lights were out"),
            "{} {}",
            g.speech,
            g.people[i].activity
        );
        assert!(!g.opened.contains("garden"));
        assert!(g.can_talk(i));
    }
}
