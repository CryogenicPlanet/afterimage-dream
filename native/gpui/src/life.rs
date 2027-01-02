//! A guest is an identity in a particular dream, not a position in the hotel.
//! Cast membership survives a fall so the body remains visible and addressable.
mod impact;
use crate::{
    data::{Edit, FireSite, JOBS, NAMES, heading, xz},
    equipment::Tool,
    game::{DT, Follow, Game, Person},
    perception::Changes,
    vigilance::Impact,
    wardrobe::{CAST, Strike},
};
use anyhow::{Result, ensure};
use glam::Vec3;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Ignite,
    Douse,
    Kill,
    Revive,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StasisMode {
    Freeze,
    Thaw,
    Toggle,
}

pub(crate) fn actor_name(i: usize) -> String {
    NAMES
        .get(i)
        .map_or_else(|| format!("Guest {}", i + 1), |name| (*name).to_owned())
}

#[derive(Clone, Copy)]
enum Personal {
    Hand(Option<Tool>),
    Person(usize, Effect),
    Stasis(usize, StasisMode),
}

impl Personal {
    fn example(self) -> (String, usize) {
        match self {
            Self::Hand(None) => ("unequip()".into(), 0),
            Self::Hand(Some(tool)) => (format!("equip({})", serde_json::json!(tool)), 1),
            Self::Person(i, effect) => {
                let function = match effect {
                    Effect::Ignite => "igniteGuest",
                    Effect::Kill => "kill",
                    Effect::Douse => "douse",
                    Effect::Revive => "revive",
                };
                (format!("{function}('{}')", actor_name(i)), 3)
            }
            Self::Stasis(i, mode) => {
                let arg = match mode {
                    StasisMode::Freeze => "true",
                    StasisMode::Thaw => "false",
                    StasisMode::Toggle => "'toggle'",
                };
                (format!("stasis('{}',{arg})", actor_name(i)), 3)
            }
        }
    }
}

impl Person {
    // Centre of a coat or dress. Keep the emitter in the actor's local frame
    // even when the stage is rising or the person has moved since the request.
    pub(crate) fn cloth(&self) -> Vec3 {
        if let Some(centers) = self.strike_centers() {
            return centers[3];
        }
        let t = ((self.collapse - 0.09) / 0.61).clamp(0., 1.);
        let fall = t * t * (3. - 2. * t);
        xz(
            self.pos - 0.68 * heading(self.yaw) * fall,
            self.floor + 0.96 - 0.44 * self.seated - 0.77 * fall,
        )
    }
    fn douse(&mut self) -> bool {
        std::mem::take(&mut self.burn_for) > 0.
    }
}

impl Game {
    pub(crate) fn alive(&self, i: usize) -> bool {
        self.set.present[i] && !self.people[i].fallen
    }

    pub(crate) fn guest_id(&self, who: &str) -> Result<usize> {
        let i = self.identify(who)?;
        ensure!(
            self.set.present[i],
            "{} isn’t in this dream.",
            actor_name(i)
        );
        Ok(i)
    }

    // A named actor still identifies a specific target when temporarily
    // absent. Reject a substitute before executing any part of that edit.
    fn identify(&self, who: &str) -> Result<usize> {
        let key = who.trim().to_ascii_lowercase();
        let key = key.strip_prefix("the ").unwrap_or(&key);
        if let Some(number) = key
            .strip_prefix("guest ")
            .and_then(|s| s.parse::<usize>().ok())
            && (NAMES.len() + 1..=CAST).contains(&number)
        {
            return Ok(number - 1);
        }
        let mut matches = (0..NAMES.len()).filter(|&i| {
            NAMES[i].eq_ignore_ascii_case(key)
                || self.role(i).eq_ignore_ascii_case(key)
                || JOBS[i].eq_ignore_ascii_case(key)
        });
        let i = matches.next().ok_or_else(|| {
            anyhow::anyhow!("No guest called {who}. Use a name or role in this dream.")
        })?;
        ensure!(
            matches.next().is_none(),
            "More than one guest matches {who}. Use their name."
        );
        Ok(i)
    }

    // Exact, single-action requests only. Never infer a target from a
    // keyword in a compound instruction or run this as a live shortcut.
    fn personal_intent(&self, text: &str) -> Option<Personal> {
        use Effect::*;
        let lower = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let clean = |s: char| s.is_whitespace() || matches!(s, '!' | '.' | ',' | '?');
        let mut s = lower.trim_matches(clean);
        while let Some(rest) = [
            "please ",
            "can you ",
            "could you ",
            "will you ",
            "would you ",
            "please, ",
            "i want you to ",
            "i'd like you to ",
        ]
        .iter()
        .find_map(|prefix| s.strip_prefix(prefix))
        {
            s = rest.trim_start_matches(clean);
        }
        s = s
            .strip_suffix(" please")
            .unwrap_or(s)
            .trim_end_matches(clean);
        if matches!(
            s,
            "unequip" | "put it away" | "empty my hands" | "put away my gun" | "put the gun away"
        ) {
            return Some(Personal::Hand(None));
        }
        if let Some(item) = ["give me ", "equip ", "hand me ", "let me hold "]
            .iter()
            .find_map(|p| s.strip_prefix(p))
        {
            let item = item
                .strip_prefix("a ")
                .or_else(|| item.strip_prefix("an "))
                .or_else(|| item.strip_prefix("the "))
                .unwrap_or(item);
            if let Ok(tool) = serde_json::from_value::<Tool>(serde_json::json!(item)) {
                return Some(Personal::Hand(Some(tool)));
            }
        }
        for (start, end, effect) in [
            ("let ", " catch on fire", Ignite),
            ("let ", " catch fire", Ignite),
            ("make ", " catch on fire", Ignite),
            ("make ", " catch fire", Ignite),
            ("set ", " on fire", Ignite),
            ("light ", " on fire", Ignite),
            ("ignite ", "", Ignite),
            ("", " should drop dead", Kill),
            ("make ", " drop dead", Kill),
            ("kill ", "", Kill),
            ("bring ", " back to life", Revive),
            ("revive ", "", Revive),
            ("douse ", "", Douse),
            ("put ", " out", Douse),
        ] {
            if let Some(who) = s.strip_prefix(start).and_then(|s| s.strip_suffix(end))
                && let Ok(i) = self.identify(who)
            {
                return Some(Personal::Person(i, effect));
            }
        }
        for (start, end, mode) in [
            ("freeze ", " in place", StasisMode::Freeze),
            ("put ", " in stasis", StasisMode::Freeze),
            ("freeze ", "", StasisMode::Freeze),
            ("release ", " from stasis", StasisMode::Thaw),
            ("unfreeze ", "", StasisMode::Thaw),
            ("thaw ", "", StasisMode::Thaw),
        ] {
            if let Some(who) = s.strip_prefix(start).and_then(|s| s.strip_suffix(end))
                && let Ok(i) = self.identify(who)
            {
                return Some(Personal::Stasis(i, mode));
            }
        }
        None
    }

    pub(crate) fn personal_request(&self, s: &str) -> Option<(String, usize)> {
        self.personal_intent(s).map(Personal::example)
    }

    // Check the operations Terra actually returned. A live model can
    // repair an unrelated or misdirected action before it changes anything.
    pub(crate) fn validate_personal_target(&self, request: &str, edits: &[Edit]) -> Result<()> {
        let Some(intent) = self.personal_intent(request) else {
            return Ok(());
        };
        let matches = edits.len() == 1
            && edits.iter().all(|edit| match (intent, edit) {
                (Personal::Hand(wanted), Edit::Equip { tool }) => wanted == *tool,
                (Personal::Person(i, wanted), Edit::Affect { who, effect }) => {
                    wanted == *effect && self.guest_id(who).ok() == Some(i)
                }
                (Personal::Stasis(i, wanted), Edit::Stasis { who, mode }) => {
                    wanted == *mode && self.guest_id(who).ok() == Some(i)
                }
                _ => false,
            });
        ensure!(
            matches,
            "That action missed the requested target. Use {} for this request.",
            intent.example().0
        );
        Ok(())
    }

    // Check every identity before committing even the first part of a rewrite.
    // Re-check on release; a person can move before a scheduled action fires.
    pub(crate) fn projected_lives(&self, edits: &[Edit]) -> Result<[bool; CAST]> {
        let mut lives = std::array::from_fn(|i| self.alive(i));
        for edit in edits {
            match edit {
                Edit::Affect { who, effect } => {
                    let i = self.guest_id(who)?;
                    match effect {
                        Effect::Kill => lives[i] = false,
                        Effect::Revive => lives[i] = true,
                        _ => {}
                    }
                }
                Edit::Stasis { who, .. } => {
                    self.guest_id(who)?;
                }
                _ => {}
            }
        }
        Ok(lives)
    }

    fn fall(&mut self, i: usize) {
        // Capture the living pose before releasing the role, gesture and stride.
        // If the guest was held in stasis, begin the fall from that exact pose.
        let now = self.time();
        let show = self.people[i]
            .release_clock(now)
            .map_or_else(|| self.director.pose(), |s| s.show);
        let release = Strike::capture(i, &self.people[i].motion, now, show);
        self.history.stasis_cleared(i);
        self.redirect(i);
        self.requests.retain(|&who| who != i);
        // Release the whole performance before touching one half of a duet.
        if self.director.current.as_ref().is_some_and(|r| {
            r.cue
                .event()
                .parts
                .iter()
                .any(|p| crate::data::role(&p.role) == i)
        }) {
            self.stop_show("A performer has fallen.");
        } else if self.director.owns(i) {
            self.release(i);
        }
        if self.set.working(i) {
            self.set.shoot = None;
            self.set.countdown_started = false;
            self.cue_stopped("portrait", false);
            self.record("Photograph", "The sitting breaks up.");
        }
        let now = self.time();
        let p = &mut self.people[i];
        p.direct(Vec::new(), "Dead", f32::INFINITY);
        p.fallen = true;
        p.strike = Some(release);
        p.observation = None;
        p.hunter = None;
        p.speaking = 0.;
        p.gait = 0.;
        p.speed = 0.;
        p.push = 0.;
        p.pivot = Default::default();
        p.ease = 0.;
        p.nod = 0.;
        p.regard = Default::default();
        p.shaken = 0.;
        p.spin = 0.;
        p.turning = false;
        p.swing = 0.;
        p.warning = 0.;
        p.shove = 0.;
        p.lean = 0.;
        p.dance = 0.;
        p.applause = 0.;
        p.social = 0.;
        p.attention = 0.;
        p.seated = 0.;
        p.laugh = 0.;
        p.partner_blend = 0.;
        p.tray = false;
        p.alarm = false;
        p.look_at = Vec3::ZERO;
        for b in &mut self.people {
            if b.follow == Some(Follow::Guest(i)) {
                b.direct(vec![], "Looking around", now + 1.);
            }
        }
    }

    /// Attach the incoming ray to a just-released performer. Scripted deaths
    /// have no impulse and retain their own collapse.
    pub(crate) fn strike_person(
        &mut self,
        i: usize,
        direction: Vec3,
        hit_world: Vec3,
        strength: f32,
    ) {
        let p = &mut self.people[i];
        if p.fallen
            && let Some(s) = p.strike
            && !s.active()
        {
            p.strike = Some(impact::constrained(
                p.motion,
                s,
                direction,
                hit_world,
                strength,
                &self.nav.solids,
            ));
        }
    }

    pub(crate) fn affect(
        &mut self,
        i: usize,
        effect: Effect,
        facts: &mut Changes,
    ) -> Result<(), &'static str> {
        let name = actor_name(i);
        let site = self.people[i].pos;
        let (line, impact) = match effect {
            Effect::Ignite => {
                if self.people[i].frozen() {
                    return Err("That guest is frozen in stasis.");
                }
                if self.people[i].burning() {
                    return Err("Their clothes are already on fire.");
                }
                self.people[i].burn_for = 9.;
                if self.alive(i) {
                    self.redirect(i);
                }
                (format!("{name}’s clothes catch fire."), Impact::Impossible)
            }
            Effect::Douse => {
                if !self.people[i].douse() {
                    return Err("Their clothes aren’t on fire.");
                }
                self.world.fire.cool_guest(i);
                (format!("The flames on {name} go out."), Impact::Ordinary)
            }
            Effect::Kill => {
                if !self.alive(i) {
                    return Err("That guest is already dead.");
                }
                self.fall(i);
                (format!("{name} drops dead."), Impact::Catastrophic)
            }
            Effect::Revive => {
                if self.alive(i) {
                    return Err("That guest is already alive.");
                }
                // A prop or the player may now occupy the space where they stood.
                let Some(at) = self.landing(i, site, 2.2) else {
                    return Err("Make room for them to stand up.");
                };
                self.redirect(i);
                self.world.fire.cool_guest(i);
                let now = self.time();
                let p = &mut self.people[i];
                p.douse();
                p.pos = at;
                p.fallen = false;
                p.direct(vec![], "Getting up", now + 1.15);
                (format!("{name} comes back to life."), Impact::Impossible)
            }
        };
        if matches!(effect, Effect::Kill | Effect::Ignite) {
            self.startle_guest(i);
        }
        facts.at(site, 0.35, line);
        facts.lasting(impact);
        Ok(())
    }

    pub(crate) fn apply_stasis(
        &mut self,
        i: usize,
        mode: StasisMode,
        facts: &mut Changes,
    ) -> Result<bool, &'static str> {
        if !self.alive(i) {
            return Err("That guest is dead.");
        }
        let was_frozen = self.people[i].frozen();
        let freeze = match mode {
            StasisMode::Freeze => true,
            StasisMode::Thaw => false,
            StasisMode::Toggle => !was_frozen,
        };
        if freeze == was_frozen {
            return Err(if freeze {
                "That guest is already in stasis."
            } else {
                "That guest isn’t in stasis."
            });
        }
        let name = actor_name(i);
        let site = self.people[i].pos;
        if freeze {
            let snapshot = crate::wardrobe::Stasis {
                time: self.time(),
                show: self.director.pose(),
                burning: self.people[i].burning(),
            };
            self.people[i].stasis = Some(snapshot);
            self.redirect(i);
            self.requests.retain(|&who| who != i);
            if let Some(wait) = self.dialogue.waiting.get_mut(i) {
                *wait = 0.;
            }
            if self.at_chat(i) {
                self.mode(crate::game::Mode::Play);
            }
            self.unrest_release_frozen(i);
            if self.director.current.as_ref().is_some_and(|r| {
                r.marks[i].is_some_and(|m| m.required)
                    || r.cue
                        .event()
                        .parts
                        .iter()
                        .any(|p| crate::data::role(&p.role) == i)
            }) {
                self.hold(&format!("{name} is frozen in stasis."));
            } else if let Some(run) = self.director.current.as_mut() {
                run.marks[i] = None;
            }
            if self.set.working(i) {
                self.set.shoot = None;
                self.set.countdown_started = false;
                self.cue_stopped("portrait", false);
                self.record("Photograph", "The sitting breaks up.");
            }
            let p = &mut self.people[i];
            p.route.clear();
            p.follow = None;
            p.errand = None;
            p.solo = false;
            p.hunter = None;
            p.speaking = 0.;
            p.observation = None;
            p.activity = "Frozen in stasis".into();
            p.epoch += 1;
            facts.at(site, 0.35, format!("{name} freezes in place."));
            facts.impact(Impact::Impossible);
        } else {
            let now = self.time();
            let ground = self.nav.support_floor(
                self.people[i].pos,
                self.people[i].floor,
                crate::navigation::FOOT_RADIUS,
            );
            let limit = self
                .headroom_at(
                    self.people[i].pos,
                    self.people[i].floor,
                    crate::navigation::BODY_HEIGHT,
                )
                .max(0.);
            let p = &mut self.people[i];
            p.release_clock(now).expect("thawing frozen guest");
            p.notice.shock = None;
            p.notice.glance = None;
            p.notice.glance_until = 0.;
            p.notice.unusual = None;
            p.regard = Default::default();
            p.nod = 0.;
            p.spin = 0.;
            p.turning = false;
            p.alarm = false;
            p.swing = 0.;
            p.offhand = false;
            if p.floor < ground {
                p.floor = ground.min(limit);
                if p.fall < 0. {
                    p.fall = 0.;
                }
            }
            p.intent.interrupt_missing_station(&self.mood);
            let burning = p.burning();
            let at_piano = !burning
                && p.intent
                    .station(&self.mood)
                    .is_some_and(|seat| p.pos.distance(seat) < 0.025);
            p.route.clear();
            p.follow = None;
            p.errand = None;
            p.solo = false;
            p.directed = 0.;
            p.next = now + 0.5;
            p.epoch += 1;
            if at_piano {
                p.activity = crate::data::Gesture::Piano.activity().into();
            } else {
                p.gesture = crate::data::Gesture::Idle;
                p.activity = "Looking around".into();
            }
            if self.mood.fire || burning {
                self.next_heat_route = self.next_heat_route.min(now);
            }
            facts.at(site, 0.35, format!("{name} resumes moving."));
            facts.impact(Impact::Ordinary);
        }
        Ok(freeze)
    }

    pub(crate) fn extinguish_all(&mut self) -> bool {
        let mut changed = self.world.extinguish();
        for (i, p) in self.people.iter_mut().enumerate() {
            if p.douse() {
                self.world.fire.cool_guest(i);
                changed = true;
            }
        }
        changed
    }
    fn burning_guest(&self) -> Option<Vec3> {
        self.people
            .iter()
            .find(|a| a.burning() && !a.frozen())
            .map(Person::cloth)
    }
    pub(crate) fn flame_origin(&self) -> Option<Vec3> {
        self.burning_guest().or(self.world.fire.origin)
    }
    pub(crate) fn flame_site(&self) -> Option<FireSite> {
        self.burning_guest()
            .map(|p| FireSite {
                x: p.x,
                y: p.y,
                z: p.z,
            })
            .or_else(|| self.world.fire.site())
    }
    pub(crate) fn step_conditions(&mut self) {
        for (i, p) in self.people.iter_mut().enumerate() {
            if p.frozen() {
                continue;
            }
            p.motion.step_collapse(p.fallen, self.mood.gravity, DT);
            if !p.burning() {
                continue;
            }
            p.burn_for -= DT;
            if p.burn_for <= 0. {
                p.douse();
                self.world.fire.cool_guest(i);
                continue;
            }
            // Only physical contact transfers heat to a surface. A moving
            // emitter must never leave a row of magical fires on stone.
            if p.collapse > 0.9 {
                self.world
                    .fire
                    .contact(p.cloth().with_y(p.floor + 0.038), DT);
            }
        }
    }
}
