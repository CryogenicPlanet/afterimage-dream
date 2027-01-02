//! Only a present, unobstructed cast can perform. A player's direction can
//! release an audience member or put the whole performance on hold.
use crate::{
    data::*,
    game::{Game, clearance},
    wardrobe::{CAST, Performance, waltz},
};
use glam::{Vec2, vec2};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Assembling,
    Live,
}
#[derive(Clone, Copy)]
pub struct Mark {
    pub point: Vec2,
    pub action: Gesture,
    pub required: bool,
}

enum Ending {
    Completed,
    Cancelled,
    Postponed,
}

// Owned by this cue so replacement, cancellation and expiry release the
// cast immediately. Only idle wandering is deferred during a short outage.
struct Blackout {
    until: f32,
    waiting: Vec<usize>,
}

fn place_phrase(location: &str) -> &'static str {
    match location {
        "ballroom" => "in the ballroom",
        "toast" => "by the toast table",
        "garden" => "in the garden",
        "kitchen" => "in the kitchen",
        "suites" => "by the suites",
        "garage" => "in the garage",
        "balcony" => "on the balcony",
        "bar" => "by the bar",
        "photo" => "by the photo stand",
        _ => "nearby",
    }
}

pub struct Run {
    blackout: Option<Blackout>,
    pub started: bool,
    called: bool,
    queued: bool,
    pub cue: Cue,
    pub phase: Phase,
    pub center: Vec2,
    pub clock: f32,
    pub marks: [Option<Mark>; CAST],
    pub reason: String,
    pub sight: f32,
    off_camera: bool,
    opportunity: bool,
    opportunity_sounded: bool,
    seated: bool,
    next_flash: f32,
    checking_film: Option<f32>,
    camera_down: f32,
    captured: bool,
    retry: f32,
    check: f32,
}
impl Run {
    fn new(cue: Cue, queued: bool) -> Self {
        Self {
            cue,
            phase: Phase::Waiting,
            blackout: None,
            started: false,
            called: false,
            queued,
            center: Vec2::ZERO,
            clock: 0.,
            marks: [None; CAST],
            reason: String::new(),
            sight: 0.,
            off_camera: false,
            opportunity: false,
            opportunity_sounded: false,
            seated: false,
            next_flash: 2.5,
            checking_film: None,
            camera_down: 0.,
            captured: false,
            retry: 0.,
            check: 0.,
        }
    }
    pub(crate) fn duet(&self) -> bool {
        self.cue
            .event()
            .parts
            .iter()
            .any(|p| p.action == Gesture::Duet)
    }
    fn live_line(&self) -> &'static str {
        if self.checking_film.is_some() {
            "The photographer is checking a film jam."
        } else if self.off_camera {
            &crate::journey::SCRIPT.off_camera
        } else {
            &self.cue.event().live
        }
    }
    fn status(&self) -> &str {
        match self.phase {
            Phase::Waiting => "On hold",
            Phase::Assembling => &self.cue.event().call,
            Phase::Live if self.checking_film.is_some() => "Film jammed",
            Phase::Live => &self.cue.event().title,
        }
    }
    fn pose(&self) -> Performance {
        let beat = self.clock * self.cue.event().tempo.unwrap_or(90.) * PI / 30.;
        if self.phase == Phase::Live && self.duet() {
            let a = self.marks[0].unwrap().point;
            let b = self.marks[1].unwrap().point;
            let (at, turn) = waltz::path(beat / TAU);
            let yaw = bearing(b - a) + turn;
            let center = (a + b) * 0.5 + waltz::turned(yaw, at);
            Performance {
                center,
                yaw,
                clock: self.clock,
                camera_down: self.camera_down,
                beat,
            }
        } else {
            Performance {
                center: self.center,
                yaw: 0.,
                clock: self.clock,
                camera_down: self.camera_down,
                beat,
            }
        }
    }
    fn facing(&self, m: Mark) -> f32 {
        let target = if m.action == Gesture::Pose {
            self.marks
                .iter()
                .flatten()
                .find(|m| m.action == Gesture::Camera)
                .map_or(self.center, |m| m.point)
        } else {
            self.center
        };
        match m.action {
            Gesture::Toast => 0.,
            Gesture::Key => PI * 0.42,
            Gesture::Print => 0.5 * PI,
            Gesture::Tickets => PI,
            _ => bearing(target - m.point),
        }
    }
}

pub struct Director {
    pub pending: Vec<Cue>,
    pub current: Option<Run>,
    pub flash_until: f32,
}
impl Director {
    pub fn new(d: &Dream) -> Self {
        Self {
            pending: d.program().cues.clone(),
            current: None,
            flash_until: -1.,
        }
    }
    pub fn status(&self) -> &str {
        self.current.as_ref().map_or("Reception", Run::status)
    }
    pub fn summary(&self) -> String {
        let Some(r) = self.current.as_ref() else {
            return "Guests are mingling.".into();
        };
        let phase = match r.phase {
            Phase::Waiting => format!("On hold. {}", r.reason),
            Phase::Assembling => "The performers are still assembling.".into(),
            Phase::Live => r.live_line().to_owned(),
        };
        format!(
            "{} in the {}. {phase}",
            r.cue.event().title,
            r.cue.location()
        )
    }
    pub(crate) fn waiting_in_dark(&self, i: usize, now: f32) -> bool {
        self.current.as_ref().is_some_and(|r| {
            r.phase == Phase::Waiting
                && r.blackout
                    .as_ref()
                    .is_some_and(|b| now < b.until && b.waiting.contains(&i))
        })
    }
    pub fn owns(&self, i: usize) -> bool {
        self.mark(i).is_some()
    }
    pub fn live(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|r| r.phase == Phase::Live)
    }
    pub fn mark(&self, i: usize) -> Option<Mark> {
        self.current.as_ref().and_then(|r| r.marks[i])
    }
    pub fn facing(&self, m: Mark) -> f32 {
        self.current.as_ref().map_or(0., |r| r.facing(m))
    }
    pub fn pose(&self) -> Performance {
        self.current
            .as_ref()
            .map_or_else(Performance::default, Run::pose)
    }
}
impl Occasion {
    fn seats(&self) -> Vec<(Vec2, Gesture)> {
        let mut seats = Vec::new();
        match self.audience.as_str() {
            "circle" | "arc" => {
                let circle = self.audience == "circle";
                for row in 0..3 {
                    let r = if circle { 2.95 } else { 3.35 } + 0.94 * row as f32;
                    let count = (r * if circle { 6. } else { 3. }) as usize;
                    for k in 0..count {
                        let ratio = (k as f32 + (row % 2) as f32 * 0.5) / (count - 1) as f32;
                        let angle = if circle {
                            0.48 + ratio * 5.32
                        } else {
                            -1.26 + ratio * 2.52
                        };
                        let action = if !circle {
                            Gesture::Cheers
                        } else if k % 3 == 0 {
                            Gesture::Applause
                        } else {
                            Gesture::Watch
                        };
                        // Both ends of the aisle are sight lines for the dance.
                        if circle
                            && (heading(angle).x.abs() * r < 1.65
                                || heading(angle).y.abs() * r < 0.87)
                        {
                            continue;
                        }
                        seats.push((
                            heading(angle) * (r + 0.13 * ((k * 72 + row) as f32).sin()),
                            action,
                        ));
                    }
                }
            }
            "rows" => {
                for row in 0..4 {
                    for i in -4_i32..=4 {
                        if row == 0 && i.abs() <= 1 {
                            continue;
                        }
                        seats.push((
                            vec2(
                                i as f32 * 0.79 + (row % 2) as f32 * 0.395,
                                -0.87 * row as f32,
                            ),
                            Gesture::Pose,
                        ));
                    }
                }
            }
            "queue" => {
                for i in 0..28 {
                    seats.push((
                        vec2((i % 4) as f32 * 1.05 - 3.3, -0.52 - (i / 4) as f32 * 0.87),
                        Gesture::Watch,
                    ));
                }
            }
            _ => {}
        }
        seats
    }
}

impl Game {
    pub fn release(&mut self, i: usize) {
        self.people[i].directed = self.time() + 18.;
        if let Some(mark) = self.director.mark(i) {
            if mark.required {
                self.hold(&format!("{} stepped away.", NAMES[i]));
            } else {
                self.director.current.as_mut().unwrap().marks[i] = None;
            }
        }
    }
    fn relinquish(&mut self, r: &mut Run) {
        let now = self.time();
        for (i, m) in r.marks.iter_mut().enumerate() {
            if m.take().is_none()
                || !self.alive(i)
                || self.people[i].frozen()
                || self.people[i].hunter.is_some()
                || self.people[i]
                    .reaction
                    .is_some_and(|rx| rx.live || rx.threat > 0.)
            {
                continue;
            }
            self.people[i].direct(
                vec![],
                "Mingling",
                now + 0.6 + ((i * 17) % 29) as f32 * 0.24,
            );
        }
        self.director.flash_until = -1.;
    }
    pub(crate) fn stop_show(&mut self, reason: &str) {
        self.end_show(reason, Ending::Cancelled);
    }
    fn end_show(&mut self, reason: &str, ending: Ending) {
        if let Some(mut r) = self.director.current.take() {
            match ending {
                Ending::Completed => self.cue_stopped(&r.cue.id, true),
                Ending::Cancelled => self.cue_stopped(&r.cue.id, false),
                Ending::Postponed => {}
            }
            self.record("Reception", &format!("{} · {reason}", r.cue.event().title));
            self.relinquish(&mut r);
            self.latest = "The gathering has dispersed.".into();
        }
    }
    fn pause_show(&mut self, r: &mut Run, reason: &str) {
        if r.phase != Phase::Waiting || r.reason != reason {
            self.record(
                "Reception",
                &format!("{} on hold. {reason}", r.cue.event().title),
            );
            self.relinquish(r);
            r.blackout = None;
            r.phase = Phase::Waiting;
            r.reason = reason.into();
            r.opportunity = false;
            r.seated = false;
            r.sight = 0.;
            self.latest = format!("{} on hold. {reason}", r.cue.event().title);
        }
        r.retry = self.r.seconds() + 0.65;
    }
    /// Release a guest from an active show due to immediate danger without
    /// setting `p.directed` (which would block their own panic escape).
    pub(crate) fn scare_from_show(&mut self, i: usize) {
        if let Some(mark) = self.director.mark(i) {
            if mark.required {
                self.hold("The party recoils.");
            } else if let Some(cur) = self.director.current.as_mut() {
                cur.marks[i] = None;
            }
        }
    }
    pub fn hold(&mut self, reason: &str) {
        if let Some(mut r) = self.director.current.take() {
            self.pause_show(&mut r, reason);
            self.director.current = Some(r);
        }
    }
    pub fn direct_show(&mut self, d: Direction) -> Option<String> {
        let now = self.r.seconds();
        let current = self.director.current.as_ref().filter(|r| r.cue.id == d.id);
        let index = self.director.pending.iter().position(|c| c.id == d.id);
        let mut cue = if let Some(r) = current {
            r.cue.clone()
        } else if let Some(j) = index {
            self.director.pending[j].clone()
        } else if d.op == "stage" {
            Cue {
                at: now,
                id: d.id,
                place: None,
            }
        } else {
            return None;
        };
        let at = now.max(cue.at) + d.seconds.unwrap_or(0.);
        if d.op == "postpone" && at >= self.r.deadline as f32 / 30. {
            return None;
        }
        let was_current = current.is_some();
        if was_current || d.op == "stage" {
            if d.op == "postpone" {
                self.end_show("Postponed", Ending::Postponed);
            } else {
                self.stop_show("Called off");
            }
        }
        if !was_current && let Some(i) = index {
            self.director.pending.remove(i);
        }
        let event = cue.event();
        match d.op.as_str() {
            "cancel" => {
                if !was_current {
                    self.cue_stopped(&cue.id, false);
                }
                Some(format!("{} cancelled.", event.title))
            }
            "stage" => {
                cue.at = now;
                cue.place = d.place.or(cue.place);
                let line = format!("{} called in the {}.", event.title, cue.location());
                for p in &event.parts {
                    let id = role(&p.role);
                    if !self.people[id].frozen() {
                        self.redirect(id);
                        self.people[id].directed = 0.;
                    }
                }
                self.director.current = Some(Run::new(cue, d.queued));
                self.schedule(0.);
                Some(line)
            }
            _ => {
                cue.at = at;
                self.director.pending.push(cue);
                self.director.pending.sort_by(|a, b| a.at.total_cmp(&b.at));
                Some(format!(
                    "{} delayed by {:.0}s.",
                    event.title,
                    d.seconds.unwrap()
                ))
            }
        }
    }
    fn dance_space(&self, c: Vec2) -> bool {
        self.camera.p.distance(c) >= 1.64
            && self.nav.clear(c)
            && (0..18).all(|i| {
                let axis = heading(PI * i as f32 / 9.);
                self.nav.clear(c + axis * 0.55) && self.nav.clear(c + axis * 1.05)
            })
    }
    fn assign(&mut self, r: &mut Run, i: usize, m: Mark, path: Vec<Vec2>) {
        r.marks[i] = Some(m);
        self.people[i].direct(path, &r.cue.event().call, f32::INFINITY);
    }
    fn assemble(&mut self, r: &mut Run) {
        let event = r.cue.event();
        if event
            .parts
            .iter()
            .any(|p| self.people[role(&p.role)].directed > self.time())
        {
            self.pause_show(r, "A performer is away.");
            return;
        }
        // A staged photograph is not a shortcut around the subject's
        // decision. Keep her next to the operator, behind the lens, until
        // she makes that decision herself. Other ceremonies are unchanged.
        let subject = crate::journey::slot(&crate::journey::SCRIPT.subject);
        let beside_lens = Some(subject)
            .filter(|&id| self.avoids_portrait(id))
            .and_then(|subject| {
                let camera = event.parts.iter().find(|p| p.action == Gesture::Camera)?;
                let axis = vec2(camera.x, camera.z).try_normalize()?;
                event
                    .parts
                    .iter()
                    .any(|p| role(&p.role) == subject && p.action == Gesture::Pose)
                    .then_some((
                        subject,
                        vec2(camera.x, camera.z) + axis * 0.28 + axis.perp() * 1.08,
                    ))
            });
        r.off_camera = beside_lens.is_some();
        let anchor = place(r.cue.location()).unwrap();
        let offsets = [
            Vec2::ZERO,
            vec2(0., -2.2),
            vec2(0., 2.2),
            vec2(-2.3, 0.),
            vec2(2.3, 0.),
            vec2(-1.65, -1.6),
            vec2(1.65, 1.6),
        ];
        for offset in offsets {
            let c = anchor + offset;
            if r.duet() && !self.dance_space(c) {
                continue;
            }
            let mut paths = vec![];
            for p in &event.parts {
                let i = role(&p.role);
                let (q, action) = match beside_lens {
                    Some((subject, offset)) if i == subject => (c + offset, Gesture::Watch),
                    _ => (c + vec2(p.x, p.z), p.action),
                };
                if self.camera.p.distance(q) <= clearance(i) + 0.06 {
                    break;
                }
                let Some(path) = self.nav.approach(self.people[i].pos, q) else {
                    break;
                };
                paths.push((
                    i,
                    Mark {
                        point: q,
                        action,
                        required: true,
                    },
                    path,
                ));
            }
            if paths.len() != event.parts.len() {
                continue;
            }
            if let Some((_, camera, _)) = paths.iter().find(|(_, m, _)| m.action == Gesture::Camera)
                && !paths
                    .iter()
                    .all(|(_, m, _)| self.nav.line(xz(camera.point, 1.5), xz(m.point, 1.5)))
            {
                continue;
            }
            r.center = c;
            for (i, m, path) in paths {
                self.assign(r, i, m, path);
            }
            // Put the witness on the edge of the room before the cue. Their
            // departure must be observable and physically possible in time.
            let id = self.dream.answer;
            if self.frame.is_none()
                && self.alive(id)
                && !self.people[id].frozen()
                && r.marks[id].is_none()
                && !self.at_chat(id)
                && self.people[id].directed <= self.time()
                && let Some(beat) = self.dream.mission().opportunity.as_ref()
                && r.cue.id == beat.during
                && let Some(from) = beat.from.as_deref().and_then(place)
                && let Some(q) = self.landing(id, from, 2.)
                && let Some(path) = self.nav.approach(self.people[id].pos, q)
            {
                self.assign(
                    r,
                    id,
                    Mark {
                        point: q,
                        action: Gesture::Watch,
                        required: false,
                    },
                    path,
                );
            }
            r.phase = Phase::Assembling;
            r.check = self.r.seconds() + 1.;
            let where_at = place_phrase(r.cue.location());
            self.latest = format!("{} ({where_at}).", event.call);
            if !r.called {
                r.called = true;
                if self.excursion.is_none()
                    && (self.ui_time() >= self.until || self.speech.is_empty())
                {
                    self.say(format!("{} — {where_at}.", event.call), 4.5);
                }
                if let Some((kind, pitch)) = match r.cue.id.as_str() {
                    "toast" => Some((crate::sound::SoundKind::Glass, 1.18)),
                    "departure" => Some((crate::sound::SoundKind::Bell, 0.94)),
                    "dance" => Some((crate::sound::SoundKind::Glass, 0.96)),
                    _ => None,
                } {
                    self.story_sound(kind, xz(r.center, 1.5), 22., 0.65, pitch);
                }
            }
            self.record(
                "Reception",
                &format!(
                    "{} · {} · {} places",
                    event.call,
                    r.cue.location(),
                    r.marks.iter().flatten().count()
                ),
            );
            return;
        }
        self.pause_show(r, "The floor is blocked.");
    }
    fn seat_guests(&mut self, r: &mut Run) {
        let event = r.cue.event();
        let mut free: Vec<usize> = (0..CAST)
            .filter(|&i| {
                self.alive(i)
                    && !self.people[i].frozen()
                    && r.marks[i].is_none()
                    && self.people[i].directed <= self.time()
                    && !self.at_chat(i)
                    && (i >= 8 || self.people[i].pos.distance(r.center) < 5.)
            })
            .collect();
        let mut seated = 0;
        for (offset, action) in event.seats() {
            if seated >= event.guests || free.is_empty() {
                break;
            }
            let q = r.center + offset;
            if q.distance(self.camera.p) < 1.
                || !self.nav.clear(q)
                || r.marks.iter().flatten().any(|m| m.point.distance(q) < 0.70)
            {
                continue;
            }
            if event.audience != "queue" && !self.nav.line(xz(q, 1.42), xz(r.center, 1.42)) {
                continue;
            }
            let cost = |i: usize| {
                // Preserve queue order. Elsewhere, give a small preference to
                // a different silhouette in the next seat.
                let repeats = event.audience != "queue"
                    && r.marks.iter().enumerate().any(|(j, seat)| {
                        seat.as_ref().is_some_and(|m| {
                            m.point.distance_squared(q) < 6.25 && crate::crowd::same_cut(i, j)
                        })
                    });
                self.people[i].pos.distance_squared(q) + if repeats { 9. } else { 0. }
            };
            let (index, &i) = free
                .iter()
                .enumerate()
                .map(|(index, guest)| ((index, guest), cost(*guest)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(entry, _)| entry)
                .unwrap();
            let Some(path) = self.nav.approach(self.people[i].pos, q) else {
                continue;
            };
            self.assign(
                r,
                i,
                Mark {
                    point: q,
                    action,
                    required: false,
                },
                path,
            );
            free.swap_remove(index);
            seated += 1;
        }
    }
    pub fn schedule(&mut self, dt: f32) {
        if self.set.room().is_some() || self.set.shoot.is_some() || self.set.closing.is_some() {
            return;
        }
        let now = self.r.seconds();
        if let Some(r) = &self.director.current {
            // A player-queued performance keeps the floor until it finishes
            // or exhausts its existing grace period. Natural calls wait.
            let next = self.director.pending.first().filter(|_| !r.queued);
            let end =
                (r.cue.at + r.cue.event().seconds + 18.).min(next.map_or(f32::INFINITY, |c| c.at));
            if r.checking_film.is_some_and(|elapsed| elapsed >= 6.) {
                // Release the group. An earlier good exposure survives a later jam.
                let ending = if r.captured {
                    Ending::Completed
                } else {
                    Ending::Cancelled
                };
                self.end_show("The film jammed. The group breaks up.", ending);
            } else if r.clock >= r.cue.event().seconds
                || now >= end
                || (r.phase != Phase::Live
                    && now >= next.map_or(f32::INFINITY, Cue::call_at)
                    && now >= r.cue.at + 20.)
            {
                if r.phase == Phase::Live && r.clock >= r.cue.event().seconds {
                    self.end_show("Finished", Ending::Completed);
                } else {
                    self.stop_show("Missed the window");
                }
            }
        }
        if self.director.current.is_none()
            && !self.queue.wants_floor()
            && self
                .director
                .pending
                .first()
                .is_some_and(|cue| now >= cue.call_at())
        {
            let mut cue = self.director.pending.remove(0);
            cue.at = cue.at.max(now);
            self.director.current = Some(Run::new(cue, false));
        }
        if let Some(mut r) = self.director.current.take() {
            self.perform(&mut r, dt);
            self.director.current = Some(r);
        }
    }
    fn perform(&mut self, r: &mut Run, dt: f32) {
        let event = r.cue.event();
        let now = self.r.seconds();
        if let Some(i) = event
            .parts
            .iter()
            .map(|p| role(&p.role))
            .find(|&i| !self.alive(i))
        {
            self.pause_show(
                r,
                &format!("{} is dead. Ask the Architect to revive them.", NAMES[i]),
            );
            return;
        }
        if let Some(i) = event
            .parts
            .iter()
            .map(|p| role(&p.role))
            .find(|&i| self.people[i].frozen())
        {
            self.pause_show(r, &format!("{} is frozen in stasis.", NAMES[i]));
            return;
        }
        if self.mood.fire {
            self.pause_show(r, "Guests are evacuating.");
            return;
        }
        if self.hunted() {
            self.pause_show(r, "The crowd has turned.");
            return;
        }
        if event
            .parts
            .iter()
            .map(|p| role(&p.role))
            .any(|i| self.people[i].reaction.is_some_and(|rx| rx.live || rx.threat > 0.))
        {
            self.pause_show(r, "The party recoils.");
            return;
        }
        if self.mood.dark && event.needs_light {
            // Keep people who have already arrived close to their marks. A
            // flicker while reassembling must not keep resetting the clock.
            let standby = (r.phase != Phase::Waiting).then(|| Blackout {
                until: r.blackout.as_ref().map_or(self.time() + 8., |b| b.until),
                waiting: r
                    .marks
                    .iter()
                    .enumerate()
                    .filter_map(|(i, mark)| {
                        let mark = (*mark)?;
                        (mark.required
                            && (r.phase == Phase::Live
                                || self.people[i].pos.distance(mark.point) < 0.2))
                            .then_some(i)
                    })
                    .collect(),
            });
            self.pause_show(r, "The lights are out.");
            if let Some(standby) = standby.filter(|s| !s.waiting.is_empty()) {
                r.blackout = Some(standby);
            }
            return;
        }
        if r.phase == Phase::Waiting {
            if now < r.retry {
                return;
            }
            self.assemble(r);
            if r.phase == Phase::Waiting {
                return;
            }
        }
        if now >= r.check {
            r.check = now + 0.7;
            if r.duet() && !self.dance_space(r.center) {
                self.pause_show(r, "Making room for the couple.");
                return;
            }
            for i in 0..CAST {
                let Some(mark) = r.marks[i] else { continue };
                let p = &mut self.people[i];
                if p.frozen() {
                    continue;
                }
                if !self.nav.clear(mark.point) {
                    if mark.required {
                        self.pause_show(r, "A mark is obstructed.");
                        return;
                    }
                    r.marks[i] = None;
                    p.direct(vec![], "Mingling", now + 2.);
                } else if p.route.is_empty() && p.pos.distance(mark.point) > 0.01 {
                    if mark.action == Gesture::Duet && r.phase == Phase::Live {
                        continue;
                    }
                    if let Some(path) = self.nav.approach(p.pos, mark.point) {
                        p.route = path;
                    } else if mark.required {
                        self.pause_show(r, "A route is blocked.");
                        return;
                    }
                }
            }
        }
        // Fill the rows from the front once the participants have crossed
        // them. A missing observer does not hold up the performers.
        if !r.seated
            && (r.clock > 1.6
                || r.marks
                    .iter()
                    .enumerate()
                    .all(|(i, m)| m.is_none_or(|m| self.people[i].pos.distance(m.point) < 0.65)))
        {
            self.seat_guests(r);
            r.seated = true;
        }
        if r.phase == Phase::Assembling {
            if now < r.cue.at
                || r.marks.iter().enumerate().any(|(i, m)| {
                    m.is_some_and(|m| {
                        m.required
                            && (!self.people[i].route.is_empty()
                                || self.people[i].pos.distance(m.point) >= 0.01)
                    })
                })
            {
                return;
            }
            r.phase = Phase::Live;
            r.blackout = None;
            if !r.started {
                r.started = true;
                self.cue_started(&r.cue.id);
            }
            let mut opened_balcony = false;
            if event.opens_balcony {
                self.history.balcony_opened();
                if !self.mood.balcony {
                    self.mood.balcony = true;
                    opened_balcony = true;
                    self.rebuild();
                }
            }
            let line = r.live_line();
            let far = self.camera.p.distance(r.center) > 7.5 || self.excursion.is_some();
            let mut caption = if far {
                format!("{line} ({})", place_phrase(r.cue.location()))
            } else {
                line.to_owned()
            };
            if opened_balcony {
                caption.push_str("\nThe terrace balcony doors stand open.");
            }
            if let Some((kind, pitch)) = match r.cue.id.as_str() {
                "toast" => Some((crate::sound::SoundKind::Glass, 1.24)),
                "departure" => Some((crate::sound::SoundKind::Bell, 1.02)),
                _ => None,
            } {
                self.story_sound(kind, xz(r.center, 1.5), 22., 0.78, pitch);
            }
            self.record("Reception", line);
            self.say(caption, 5.5);
            self.signal_from(r.center, line);
        }
        if let Some(elapsed) = &mut r.checking_film {
            if self.set.film != crate::photograph::Film::Ready {
                *elapsed += dt;
                r.camera_down = (r.camera_down + dt * 1.8).min(1.);
                return;
            }
            r.checking_film = None;
            r.next_flash = r.clock + 1.1;
            self.record("Reception", "The photographer winds on a fresh roll.");
        }
        r.camera_down = (r.camera_down - dt * 1.8).max(0.);
        r.clock += dt;
        for (i, m) in r.marks.iter().enumerate() {
            if let Some(m) = m
                && self.people[i].route.is_empty()
                && self.people[i].activity != m.action.activity()
            {
                self.people[i].activity = m.action.activity().into();
            }
        }
        if r.clock >= r.next_flash
            && let Some(id) = r
                .marks
                .iter()
                .position(|m| m.is_some_and(|m| m.action == Gesture::Camera))
        {
            if !self.expose_film(self.people[id].pos, Some(id), r.captured) {
                self.people[id].activity = "Checking the film advance".into();
                r.checking_film = Some(0.);
                return;
            }
            r.captured = true;
            self.director.flash_until = self.time() + 0.14;
            r.next_flash += 5.2;
        }
        self.perform_opportunity(r, dt);
    }
    /// Frame and trace the same point, even when the player jumps or the
    /// performer is standing on a moving floor.
    pub(crate) fn sees_clue(&self, id: usize) -> bool {
        let eye = xz(self.camera.p, self.camera.eye);
        let clue = self.people[id].sight_point(1.26);
        self.excursion.is_none()
            && !self.mood.dark
            && self.camera.frames(clue)
            && self.nav.line(eye, clue)
            && self.world.clear_ray(eye, clue)
            && self.fleet.clear_ray(eye, clue, None)
    }
    fn perform_opportunity(&mut self, r: &mut Run, dt: f32) {
        if self.frame.is_some() {
            return;
        }
        let Some(op) = self.dream.mission().opportunity.as_ref() else {
            return;
        };
        if r.cue.id != op.during || r.clock < op.after || self.opened.contains("observed") {
            return;
        }
        let i = self.dream.answer;
        if !self.alive(i) || self.people[i].frozen() {
            return;
        }
        if !r.opportunity {
            if self.people[i].directed > self.time() || self.at_chat(i) {
                return;
            }
            let anchor = place(&op.place).unwrap();
            let q = self.nav.nearest(anchor);
            if q.distance(anchor) >= 1.6 {
                return;
            }
            let Some(path) = self.nav.approach(self.people[i].pos, q) else {
                return;
            };
            self.assign(
                r,
                i,
                Mark {
                    point: q,
                    action: op.action,
                    required: false,
                },
                path,
            );
            self.people[i].activity = "Stepping away".into();
            r.opportunity = true;
            self.record(NAMES[i], &format!("Slipped away → {}", op.place));
        }
        let (pos, floor, done) = {
            let a = &self.people[i];
            let arrived = a.route.is_empty()
                && r.marks[i]
                    .is_some_and(|m| m.action == op.action && a.pos.distance(m.point) < 0.08);
            (a.pos, a.floor, arrived)
        };
        if !done {
            r.sight = 0.;
            return;
        }
        if !r.opportunity_sounded {
            r.opportunity_sounded = true;
            let spot = xz(pos, floor + 1.15);
            let (kind, pitch) = match op.action {
                Gesture::Key => (crate::sound::SoundKind::Metal, 1.28),
                Gesture::Recorder => (crate::sound::SoundKind::Click, 1.12),
                _ => (crate::sound::SoundKind::Scuff, 1.05),
            };
            self.story_sound(kind, spot, 12., 0.55, pitch);
        }
        if pos.distance(self.camera.p) < 5.8 && self.sees_clue(i) {
            r.sight += dt;
        } else {
            r.sight = 0.;
        }
        if r.sight > 0.85 {
            self.evidence("observed", self.dream.fill(&op.seen));
        }
    }
}

#[cfg(test)]
mod story_tests {
    use super::*;
    use crate::sound::SoundKind;

    #[test]
    fn scenes_announce_their_room_sound_cues_balcony_and_opportunity() {
        // Mission 2 ("album") calls the group photograph in the garden.
        let mut g = Game::new(1737325).unwrap();
        g.start();
        g.automatic = false;
        g.advance(f64::from(g.dream.program().cues[0].call_at() + 1.));
        assert_eq!(
            g.director.current.as_ref().map(|r| r.phase),
            Some(Phase::Assembling)
        );
        assert!(
            g.speech.contains("in the garden"),
            "assembly should announce room: {}",
            g.speech
        );
        g.advance(21.);
        assert_eq!(
            g.director.current.as_ref().map(|r| r.phase),
            Some(Phase::Live)
        );
        assert!(
            g.speech.contains("in the garden"),
            "live cue from afar should name room: {}",
            g.speech
        );
        drop(g);

        // Mission 1 ("evening"): toast chimes on call, dance announces the balcony,
        // and the culprit's garage opportunity emits a subtle metal key sound.
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        let before = g.sound_serial();
        g.advance(f64::from(g.dream.program().cues[0].call_at() + 1.));
        assert!(
            g.speech.contains("toast"),
            "toast call should notify player: {}",
            g.speech
        );
        assert!(g.sounds_since(before).any(|s| s.kind == SoundKind::Glass));
        let before_op = g.sound_serial();
        g.quick_effect("start the first dance").unwrap().unwrap();
        g.advance(12.);
        assert!(g.mood.balcony);
        assert!(
            g.speech.contains("balcony"),
            "dance should announce balcony doors: {}",
            g.speech
        );
        g.advance(32.);
        assert!(
            g.sounds_since(before_op)
                .any(|s| s.kind == SoundKind::Metal),
            "culprit reaching garage key should emit a subtle metal cue"
        );
    }
}
