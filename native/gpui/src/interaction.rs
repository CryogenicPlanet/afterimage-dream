//! Both local commands and model tool calls pass through the same world rules.
//! Build geometry first. No JS is given handles to native physics or the UI.
use crate::{
    construction::Stage,
    data::*,
    dynamics::Stand,
    game::{Follow, Game, spread},
    hotel::Hotel,
    navigation::{Routes, Solid},
};
use anyhow::{Result, bail, ensure};
use dream_layers::{Departure, Depth, Perception};
use glam::{Vec2, vec2, vec3};

fn gravity(s: &str) -> Option<f32> {
    if matches!(
        s,
        "reset gravity" | "normal gravity" | "restore gravity" | "set gravity to normal"
    ) {
        return Some(1.);
    }
    if matches!(
        s,
        "no gravity"
            | "zero gravity"
            | "turn off gravity"
            | "disable gravity"
            | "set gravity to zero"
    ) {
        return Some(0.);
    }
    let (before, after) = s.split_once("gravity")?;
    if !before.split_whitespace().all(|w| {
        matches!(
            w,
            "please" | "set" | "the" | "lower" | "reduce" | "make" | "increase" | "change"
        )
    }) {
        return None;
    }
    let after = after.trim().strip_suffix(" of normal").unwrap_or(after);
    let raw = after
        .trim()
        .strip_suffix('%')
        .or_else(|| after.trim().strip_suffix("percent"))?
        .trim();
    let n = raw
        .strip_prefix("to")
        .or_else(|| raw.strip_prefix('='))
        .or_else(|| raw.strip_prefix("at"))
        .unwrap_or(raw)
        .trim();
    let value = n.parse::<f32>().ok()? * 0.01;
    (0.0..=4.0).contains(&value).then_some(value)
}

// Restrict the fast path to a single minor wardrobe change. Different
// people, conditions, negative requests and other garments go to the model.
fn hem_request(s: &str) -> Option<bool> {
    let mut change = None;
    let (mut target, mut dress) = (false, false);
    for word in s.split_whitespace() {
        match word
            .strip_suffix("'s")
            .or_else(|| word.strip_suffix("’s"))
            .unwrap_or(word)
        {
            "mira" | "bride" => target = true,
            "dress" | "gown" | "hem" | "skirt" => dress = true,
            "tear" | "tears" | "rip" | "rips" | "torn" | "ripped" if change.is_none() => {
                change = Some(true)
            }
            "mend" | "repair" | "restore" | "fix" | "patch" if change.is_none() => {
                change = Some(false)
            }
            "a" | "the" | "let" | "make" | "have" | "slightly" | "small" | "little" | "tiny"
            | "slight" | "bit" | "at" | "in" | "of" | "wedding" | "bridal" | "gets" | "get"
            | "to" | "be" | "put" => (),
            _ => return None,
        }
    }
    change.filter(|_| target && dress)
}

impl Game {
    pub fn replan(&mut self) {
        let Ok(nav) = self.world.routes(&self.hotel) else {
            return;
        };
        self.nav = nav;
        for a in &mut self.people {
            if let Some(goal) = a.route.first().copied() {
                a.route = self.nav.route(a.pos, goal).unwrap_or_default();
            }
        }
        self.next_heat_route = self.time() + 0.72;
    }
    pub fn rebuild(&mut self) {
        self.hotel = self.staged_hotel(&self.mood);
        self.world.apply(&self.hotel);
        self.replan();
    }
    pub fn fire_response(&mut self) {
        self.mood.fire = self.world.fire.burning();
        self.mood.fire_site = self.world.fire.site();
        self.replan();
        let line = if self.mood.fire {
            self.hold("Guests are evacuating.");
            self.evacuate(true);
            "Fire! Guests are evacuating."
        } else {
            let now = self.time();
            for (i, a) in self.people.iter_mut().enumerate() {
                if a.hunter.is_none() && a.activity.starts_with("Escaping") {
                    a.direct(vec![], "Catching my breath", now + 1.2 + (i % 8) as f32);
                }
            }
            "The fire is out. Guests can return."
        };
        self.record("Reception", line);
        self.signal(line);
        self.say(line, 4.);
    }
    fn staged_hotel(&self, w: &Mood) -> Hotel {
        let mut h = Hotel::stage(&self.dream, w, &self.set);
        for d in &mut h.dragons {
            d.fit(
                self.camera.p,
                &self.hotel.dragons,
                &h.solids,
                h.bounds.is_some(),
            );
        }
        h
    }
    fn candidate(&self, w: &Mood) -> Result<Hotel> {
        let h = self.staged_hotel(w);
        // JoltBridge reserves 4,096 slots. Leave enough for all five tapers
        // per stand and both the outgoing and incoming dynamic props.
        ensure!(
            h.solids.len()
                + 6 * (h.stands.len() + self.world.stands.len())
                + h.loose.len()
                + self.world.bodies.len()
                <= 4096,
            "Too many solid objects for the hotel."
        );
        let mut solids = h.solids.clone();
        for (j, p) in h.stands.iter().enumerate() {
            if self.world.stands.iter().any(|s| s.prop == *p && !s.upright) {
                continue;
            }
            ensure!(
                !h.stands[..j].iter().any(|q| p.at().distance(q.at()) < 0.60),
                "Leave space for the candelabra."
            );
            solids.push(Stand::solid(p.at()));
        }
        let nav = Routes::within(solids, &[], h.bounds)?;
        ensure!(
            nav.player(self.camera.p, 0.) && nav.player(self.camera.p, self.feet),
            "Move out of that space before changing it."
        );
        for (i, a) in self.people.iter().enumerate() {
            if !self.set.present[i] {
                continue;
            }
            ensure!(
                nav.clear(a.pos) || (!self.nav.clear(a.pos) && nav.player(a.pos, 0.)),
                "Someone is standing there. Choose a clear spot."
            );
        }
        Ok(h)
    }
    /// The room keeps moving while the Architect composes an object.
    /// Only an independent new item can slide around an occupant. Preserve
    /// authored groups, restorations, structural edits and explicit scripts.
    pub fn accommodate(&self, change: &mut Change) -> Result<Option<String>> {
        let old = &self.mood;
        let w = &mut change.w;
        if w.props.len() != old.props.len() + 1
            || !w.props.starts_with(&old.props)
            || w.removed != old.removed
            || old.cuts != w.cuts
            || old.balcony != w.balcony
            || !change.edits.is_empty()
        {
            return Ok(None);
        }
        let p = w.props.last_mut().unwrap();
        if p.house
            || matches!(
                p.asset.as_str(),
                "dragon"
                    | "wall"
                    | "door"
                    | "arch"
                    | "pillar"
                    | "waterfall"
                    | "rug"
                    | "case"
                    | "gift"
            )
            || p.design.as_ref().is_some_and(|d| d.suspended)
        {
            return Ok(None);
        }
        let origin = p.at();
        if !self.nav.clear(origin) {
            return Ok(None);
        }
        let blocks = self.hotel.footprint(p);
        // A collection of thin panels can form a hollow cage. Body clearance
        // against the panels alone accepts the space *inside* the cage.
        // Reserve the full walking-height footprint for one new object.
        let mut lo = glam::Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for b in &blocks {
            if b.above_floor(0.) && b.center.y - b.size.y * 0.5 < 1.77 {
                lo = lo.min(b.center - b.size * 0.5);
                hi = hi.max(b.center + b.size * 0.5);
            }
        }
        if !lo.is_finite() {
            return Ok(None);
        }
        let hull = Solid::new((lo + hi) * 0.5, hi - lo);
        let occupied = |d: Vec2| {
            hull.hits(self.camera.p - d, 0., 0.27)
                || blocks
                    .iter()
                    .any(|b| b.hits(self.camera.p - d, self.feet, 0.27))
                || self
                    .people
                    .iter()
                    .enumerate()
                    .any(|(i, a)| self.set.present[i] && hull.hits(a.pos - d, 0., 0.38))
        };
        if !occupied(Vec2::ZERO) {
            return Ok(None);
        }
        let has_exit = |pos: Vec2, d: Vec2| {
            // Make sure moving the prop into an alcove does not seal the
            // last way out between its footprint and existing scenery.
            !hull.hits(pos - d, 0., 1.42)
                || (0..16).any(|i| {
                    let step = heading(i as f32 * std::f32::consts::TAU / 16.) * 0.125;
                    (1..=8).all(|k| {
                        let at = pos + step * k as f32;
                        self.nav.clear(at) && !hull.hits(at - d, 0., 0.38)
                    })
                })
        };
        // Radial order favours the smallest change. An unbroken segment of
        // walkable floor prevents fitting through a wall into another room.
        for ring in 1..=12 {
            let radius = ring as f32 * 0.15;
            let count = 8 + 4 * ring;
            for i in 0..count {
                let d = heading(i as f32 * std::f32::consts::TAU / count as f32) * radius;
                let q = origin + d;
                if !self.nav.straight(origin, q) || occupied(d) {
                    continue;
                }
                let offset = xz(d, 0.);
                if blocks.iter().any(|b| {
                    self.nav.solids.iter().any(|s| {
                        s.above_floor(0.)
                            && (b.center + offset - s.center)
                                .abs()
                                .cmplt((b.size + s.size) * 0.5)
                                .all()
                    })
                }) {
                    continue;
                }
                if !has_exit(self.camera.p, d)
                    || self
                        .people
                        .iter()
                        .enumerate()
                        .any(|(i, a)| self.set.present[i] && !has_exit(a.pos, d))
                {
                    continue;
                }
                p.x = q.x;
                p.z = q.y;
                return Ok(Some(format!(
                    "Placed the {} at x={:.2}, z={:.2} to leave space for someone in the way.",
                    p.name(),
                    p.x,
                    p.z
                )));
            }
        }
        bail!(
            "No safe space within 1.8 m. Place it on open ground where everyone can still get out."
        )
    }

    pub fn rule(&mut self, source: &str, weight: usize) -> Result<String> {
        self.execute_rule(source, weight, None)
            .map(|(line, _)| line)
    }
    pub fn apply_change(&mut self, change: Change, weight: usize) -> Result<(Stage, String)> {
        ensure!(self.r.outcome == 0, "The dream is over.");
        let Change {
            w,
            edits,
            moves,
            direction,
            train,
            picture,
            lamp,
            deferred,
        } = change;
        ensure!(deferred.is_none(), "Schedule this through the Architect.");
        ensure!(
            self.set.present[0] || !edits.iter().any(|e| matches!(e, Edit::Hem { .. })),
            "Mira isn't here."
        );
        let already_held = matches!(train, Some(Railway::Hold))
            && self.set.depth == Depth::Platform
            && self.contract().is_some_and(|c| {
                c.status() == dream_layers::Outcome::Playing && c.platform_seconds().is_none()
            });
        let service = if let Some(op) = train.filter(|_| !already_held) {
            let mut c = self
                .contract()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("There is no train here."))?;
            ensure!(
                c.departure(c.visit(), op.order()),
                "The train order must change a live departure by 1–3600 seconds or hold it."
            );
            Some(c)
        } else {
            None
        };
        if let Some(method) = picture {
            ensure!(
                self.set.depth == Depth::Platform
                    && !self.mood.fire
                    && !self.hunted()
                    && self.contract().is_some_and(
                        |c| c.idea().is_none() && c.status() == dream_layers::Outcome::Playing
                    )
                    && self.set.shoot.as_ref().is_none_or(|s| s.method != method),
                "No new platform photograph can start here."
            );
            ensure!(edits.is_empty(), "Start the photograph in its own step.");
        }
        ensure!(
            lamp.is_none() || self.set.depth == Depth::Archive,
            "There is no safelight in this room."
        );
        if let Some(room) = self.set.room() {
            ensure!(
                direction.is_none() && self.mood.balcony == w.balcony && self.mood.cuts == w.cuts,
                "That changes the hotel. Only this layer can change here."
            );
            ensure!(
                w.props.iter().all(|p| room.contains(p.at().into())),
                "Place the object on this floor."
            );
            for e in &edits {
                if let Edit::Ignite { x, z, .. } | Edit::Soak { x, z, .. } = e {
                    ensure!(room.contains([*x, *z]), "Outside the room");
                }
            }
        }
        for m in &moves {
            ensure!(
                self.location(&m.destination).is_some()
                    && NAMES
                        .iter()
                        .position(|&s| s == m.who)
                        .is_none_or(|i| self.set.present[i]),
                "Call a person and a destination in this scene."
            );
        }
        let mut facts = crate::perception::Changes::default();
        let mut skipped = Vec::new();
        let mut level = weight.min(4);
        if self.mood.gravity != w.gravity
            || self.mood.props != w.props
            || self.mood.balcony != w.balcony
            || self.mood.cuts != w.cuts
        {
            let h = self.candidate(&w)?;
            self.hotel = h;
            self.world.apply(&self.hotel);
            self.replan();
        }
        let old = std::mem::replace(&mut self.mood, w);
        let now = self.time();
        for a in &mut self.people {
            if a.intent.interrupt_missing_station(&self.mood) {
                a.direct(Vec::new(), "Looking for the missing instrument", now + 2.5);
            }
        }
        if let Some(contract) = service {
            self.frame.as_mut().unwrap().contract = contract;
            facts.push(match self.contract().unwrap().platform_seconds() {
                None => "The last train is held until you release it.".into(),
                Some(n) => format!("The train leaves in {n} seconds."),
            });
        }
        if let Some(method) = picture {
            facts.push(self.request_picture(method)?);
        }
        if let Some(on) = lamp
            && on != self.set.lamp
        {
            self.set.lamp = on;
            facts.push(
                if on {
                    "The safelight is switched on."
                } else {
                    "The safelight goes dark."
                }
                .into(),
            );
        }
        if old.cuts != self.mood.cuts {
            self.world
                .sparks
                .carve(&old.cuts, &self.mood.cuts, 9., self.camera.p.y);
            let s = if let Some(c) = self.mood.cuts.last() {
                if self.nav.player(vec2(c.x, 9.), 0.) {
                    "A passage opens to the garage."
                } else {
                    "A hole opens in the garage partition."
                }
            } else {
                "The garage partition reforms."
            };
            let x = self
                .mood
                .cuts
                .last()
                .or_else(|| old.cuts.last())
                .map_or(0., |c| c.x);
            facts.at(vec2(x, 9.), 0.4, s.into());
        }
        if old.gravity != self.mood.gravity {
            facts.push(format!("Gravity is now {:.1}%.", self.mood.gravity * 100.));
        }
        if old.dark != self.mood.dark {
            facts.push(
                if self.mood.dark {
                    "The power cuts out."
                } else {
                    "The lights return."
                }
                .into(),
            );
        }
        if old.snow != self.mood.snow {
            facts.push(
                if self.mood.snow > 0. {
                    "Snow is falling outside."
                } else {
                    "The snow stops."
                }
                .into(),
            );
        }
        if old.balcony != self.mood.balcony {
            facts.at(
                place("balcony").unwrap(),
                0.6,
                if self.mood.balcony {
                    "A private balcony opens."
                } else {
                    "The balcony closes."
                }
                .into(),
            );
        }
        if old.news != self.mood.news {
            facts.push(format!("Announcement — {}", self.mood.news));
        }
        let mut alarms = vec![];
        let mut removed = old.props;
        for p in &self.mood.props {
            if let Some(i) = removed.iter().position(|q| p == q) {
                removed.swap_remove(i);
            } else {
                if p.asset == "dragon" {
                    alarms.push(p.at());
                    level = 4;
                }
                facts.at(p.at(), p.extent(), format!("A {} appears.", p.name()));
            }
        }
        for p in removed {
            facts.at(p.at(), 0., format!("The {} disappears.", p.name()));
        }
        for edit in edits {
            match edit {
                Edit::Hem { torn } => {
                    if self.people[0].hem_since.is_some() == torn {
                        skipped.push(if torn {
                            "The hem is already torn."
                        } else {
                            "The hem is intact."
                        });
                        continue;
                    }
                    self.people[0].hem_since = torn.then_some(now);
                    let line = if torn {
                        "A small tear opens in the hem of Mira’s dress."
                    } else {
                        "The hem of Mira’s dress mends."
                    };
                    facts.at(self.people[0].pos, 0.4, line.into());
                }
                Edit::Tip { x, z } => {
                    let p = x.zip(z).map_or(self.camera.p, |(x, z)| vec2(x, z));
                    let stand = self
                        .world
                        .stands
                        .iter()
                        .filter(|s| s.upright)
                        .map(|s| s.prop.at())
                        .min_by(|a, b| p.distance_squared(*a).total_cmp(&p.distance_squared(*b)));
                    if self.world.tip(p, None, self.mood.gravity) {
                        self.replan();
                        facts.at(stand.unwrap_or(p), 0.25, "The candelabra topples.".into());
                    } else {
                        skipped.push("No upright candelabra is available.");
                    }
                }
                Edit::Soak { x, z, radius } => {
                    if self.world.fire.soak(vec2(x, z), radius) {
                        facts.at(vec2(x, z), 0., "The fabric is soaked.".into());
                    } else {
                        skipped.push("There is no fabric there.");
                    }
                }
                Edit::Ignite { x, z, y } => {
                    if self.world.fire.ignite(vec3(x, y, z)) {
                        facts.at(
                            vec2(x, z),
                            0.15,
                            format!("Fire breaks out in the {}.", self.area_label(vec2(x, z))),
                        );
                    } else {
                        skipped.push("The surface won't catch.");
                    }
                }
                Edit::Extinguish => {
                    if self.world.extinguish() {
                        facts.push("The fire is out.".into());
                    } else {
                        skipped.push("There is no fire to extinguish.");
                    }
                }
                Edit::RestoreCandles => {
                    let player = self.camera.p;
                    let people = &self.people;
                    if self.world.restore(|p| {
                        !Stand::solid(p).hits(player, 0., 0.22)
                            && people
                                .iter()
                                .all(|a| !Stand::solid(p).hits(a.pos, 0., 0.33))
                    }) {
                        self.replan();
                        facts.push("The fallen candelabra reassemble.".into());
                    } else {
                        skipped.push("No fallen stand has room to reassemble.");
                    }
                }
            }
        }
        if self.mood.fire != self.world.fire.burning() {
            self.fire_response();
        }
        self.mood.fire_site = self.world.fire.site();
        if let Some(direction) = direction {
            if let Some(line) = self.direct_show(direction) {
                facts.push(line);
            } else {
                skipped.push("That event is not scheduled in the time left.");
            }
        }
        for m in moves {
            if self.mood.fire {
                skipped.push("Guests are evacuating.");
                continue;
            }
            let count = self.gather(&m.who, &m.destination);
            if count == 0 {
                skipped.push("Nobody could reach an open spot for that call.");
            } else if NAMES.contains(&m.who.as_str()) {
                facts.push(format!("{} heads for the {}.", m.who, m.destination));
            } else {
                facts.push(format!("{count} guests head for the {}.", m.destination));
            }
        }
        if already_held {
            const HELD: &str = "The last train is still held until you release it.";
            if facts.is_empty() && skipped.is_empty() {
                self.notice(Stage::Unchanged, HELD);
                return Ok((Stage::Unchanged, HELD.into()));
            }
            skipped.push(HELD);
        }
        if facts.is_empty() {
            bail!("{}", skipped.first().unwrap_or(&"No visible change."));
        }
        self.startle(&alarms);
        let sites = facts.sites().take(8).collect();
        let event = self.notify(facts, true);
        self.record("World", &event);
        self.save_frame();
        let stage = if skipped.is_empty() {
            Stage::Applied
        } else {
            Stage::Partial
        };
        let result = std::iter::once(event.as_str())
            .chain(skipped)
            .collect::<Vec<_>>()
            .join(" ");
        self.notice_at(stage, &result, sites);
        if self.rng(100) < [0, 25, 50, 85, 100][level] {
            self.blood([0, 4, 11, 23, 42][level]);
        }
        self.schedule(0.);
        Ok((stage, result))
    }
    fn anchor(&self, dragon: bool) -> Option<Vec2> {
        for offset in [
            0.,
            0.35,
            -0.35,
            0.75,
            -0.75,
            1.57,
            -1.57,
            std::f32::consts::PI,
        ] {
            let forward = -heading(self.camera.yaw + offset);
            for range in if dragon {
                [6., 5., 4., 3.]
            } else {
                [3., 4., 5., 2.]
            } {
                let q = self.camera.p + forward * range;
                if q.x.abs() > 21. || q.y.abs() > 14. || !self.nav.clear(q) {
                    continue;
                }
                if dragon && self.hotel.dragons.iter().any(|p| p.p.distance(q) < 7.) {
                    continue;
                }
                if !dragon && self.people.iter().any(|a| a.pos.distance(q) < 1.45) {
                    continue;
                }
                if self.nav.line(xz(self.camera.p, 1.5), xz(q, 1.5)) {
                    return Some(q);
                }
            }
        }
        None
    }
    /// Translate only complete, unambiguous clauses. A player who asks for
    /// an unfamiliar second change should get a single coherent model turn
    /// with their entire request, never a partially applied first half.
    pub fn quick_effect(&mut self, request: &str) -> Option<Result<String>> {
        if let Some(code) = request.trim().strip_prefix("js:") {
            return Some(self.rule(code, 2));
        }
        let text = request
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let full = text.trim_end_matches(['!', '.', ',']);
        let full = full.strip_prefix("please ").unwrap_or(full);
        if let Some(g) = gravity(full)
            && self.mood.gravity == g
        {
            let line = format!("Gravity is already {:.1}%.", g * 100.);
            self.notice(Stage::Unchanged, &line);
            return Some(Ok(line));
        }
        let (code, weight) = match self.local_rule(full)? {
            Ok(rule) => rule,
            Err(error) => return Some(Err(error)),
        };
        Some(self.rule(&code, weight))
    }
    pub(crate) fn local_rule(&self, full: &str) -> Option<Result<(String, usize)>> {
        let mut code = vec![];
        let mut kinds = vec![];
        let mut maximum = 0;
        let mut rest = full;
        while !rest.is_empty() {
            if kinds.len() >= 4 {
                return None;
            }
            // Prefer longer phrases. "One minute and thirty seconds" and
            // "bride and groom" are both single commands.
            let mut splits = rest
                .match_indices(" and ")
                .map(|(i, _)| (i, 5))
                .chain(rest.match_indices(", ").map(|(i, _)| (i, 2)))
                .collect::<Vec<_>>();
            splits.sort_unstable();
            splits.push((rest.len(), 0));
            let (mut snippet, weight, len) = splits.into_iter().rev().find_map(|(i, n)| {
                let s = rest[..i].trim_end_matches(',');
                if s.contains(", ") {
                    return None;
                }
                let s = s.strip_prefix("please ").unwrap_or(s);
                self.phrase(s).map(|(code, w)| (code, w, i + n))
            })?;
            let name = snippet.split(['(', '=', ':']).next()?;
            let slot = match name {
                "holdTrain" | "delayTrain" | "departTrain" => "railway",
                "carve" | "restoreWall" => "partition",
                "clearProps" | "undoRemoval" | "spawn" => "placement",
                other => other,
            };
            if kinds.iter().any(|k| k == slot) {
                return None;
            }
            kinds.push(slot.to_owned());
            if let Some(kind) = snippet.strip_prefix("spawn:") {
                let Some(q) = self.anchor(kind == "dragon") else {
                    return Some(Err(anyhow::anyhow!(
                        "Look toward an open space for the {kind}."
                    )));
                };
                snippet = format!("create('{kind}',{},{})", q.x, q.y);
            }
            maximum = maximum.max(weight);
            code.push(snippet);
            rest = rest[len..].trim_start();
            rest = rest.strip_prefix("then ").unwrap_or(rest);
        }
        if code.is_empty() {
            return None;
        }
        Some(Ok((code.join(";"), maximum)))
    }
    fn phrase(&self, request: &str) -> Option<(String, usize)> {
        let s = request.trim().trim_end_matches(['!', '.', ',']);
        if let Some(g) = gravity(s) {
            return Some((format!("w.gravity={g}"), if g == 1. { 1 } else { 3 }));
        }
        if let Some(torn) = hem_request(s) {
            return Some((format!("hem({torn})"), 0));
        }
        if self.set.depth == Depth::Platform {
            // “One minute and thirty seconds” is one operation. Let compound
            // requests reach the Architect intact.
            let simple = s.split(" and ").skip(1).all(Departure::time_tail);
            if simple && let Some(order) = Departure::request(request.trim()) {
                let code = match order {
                    Departure::Hold => "holdTrain()".into(),
                    Departure::Delay(n) => format!("delayTrain({n})"),
                    Departure::DepartIn(n) => format!("departTrain({n})"),
                };
                return Some((code, 1));
            }
            match s {
                "release the shutter"
                | "release the shutter before the train leaves"
                | "set the timer"
                | "take a photo"
                | "set the self-timer"
                | "take a picture"
                | "start the timer" => return Some(("portrait('timer')".into(), 0)),
                "angle the mirror" | "turn the mirror" | "use the mirror" => {
                    return Some(("portrait('mirror')".into(), 0));
                }
                "ring the bell" | "call the porter" => {
                    return Some(("portrait('porter')".into(), 0));
                }
                _ => {}
            }
        }
        if self.set.depth == Depth::Archive {
            match s {
                "turn on the lamp" | "switch on the safelight" | "turn on the safelight" => {
                    return Some(("safelight(true)".into(), 0));
                }
                "turn off the lamp" | "turn off the safelight" => {
                    return Some(("safelight(false)".into(), 0));
                }
                _ => {}
            }
        }
        if let Some(order) = s
            .strip_prefix("send ")
            .or_else(|| s.strip_prefix("call "))
            .or_else(|| s.strip_prefix("gather "))
            && let Some((who, at)) = order
                .split_once(" to ")
                .or_else(|| order.split_once(" in "))
            && let Some(name) = NAMES
                .into_iter()
                .chain(["crowd", "everyone", "couple"])
                .find(|v| v.eq_ignore_ascii_case(who.trim_start_matches("the ")))
            && let at = at.trim_start_matches("the ")
            && self.location(at).is_some()
        {
            return Some((format!("gather('{name}','{at}')"), 1));
        }
        let (script, weight) = match s {
            "start the first dance"
            | "start the dance"
            | "the first dance"
            | "the dance"
            | "start dancing"
            | "first dance"
            | "have the couple dance"
            | "make the bride and groom dance"
            | "dance" => ("stage('dance')", 0),
            "take a group photo"
            | "start the group photo"
            | "gather everyone for a photo"
            | "take a photo"
            | "the group photo"
            | "the photo"
            | "group photograph"
            | "start the photo"
            | "photo"
            | "group photo" => ("stage('portrait')", 0),
            "start the toast" | "make a toast" | "the toast" | "toast" => ("stage('toast')", 0),
            "call the cars" | "bring the cars" | "last cars" => ("stage('departure')", 0),
            "the candle falls down and the carpet catches fire"
            | "knock over the candle"
            | "tip the candle over"
            | "the candle falls over"
            | "knock over the candelabra"
            | "the candle should fall and light the carpet on fire"
            | "tip a candle onto the carpet"
            | "knock a candle onto the carpet"
            | "tip candle"
            | "tip a candle" => ("fallCandle()", 2),
            "put out the fire" | "extinguish the fire" | "extinguish" => ("extinguish()", 2),
            "restore the candles" | "restore the candelabra" | "put the candles back" => {
                ("restoreCandles()", 2)
            }
            "soak the carpet" | "wet the carpet" | "soak the runner" => ("soak(0,0.5,9)", 2),
            "the carpet should catch fire"
            | "the carpet catches fire"
            | "make the carpet catch fire"
            | "ignite the carpet"
            | "light the carpet"
            | "set the carpet on fire" => ("ignite(0,0,0)", 3),
            "start a fire" => ("ignite(1,2)", 3),
            "make a peephole"
            | "make a peephole in the garage wall"
            | "garage peephole"
            | "cut a small hole in the garage wall" => ("carve(0,1.54,0.24)", 1),
            "open a passage to the garage"
            | "open the garage"
            | "open garage"
            | "break the wall"
            | "open the garage wall" => ("carve()", 2),
            "restore the garage wall" | "close garage" | "restore wall" | "restore the wall" => {
                ("restoreWall()", 2)
            }
            "open the balcony" | "open balcony" => ("w.balcony=true", 2),
            "close the balcony" | "close balcony" => ("w.balcony=false", 1),
            "lights out" | "turn off the lights" | "cut the power" | "blackout" => {
                ("w.dark=true", 2)
            }
            "turn on the lights" | "lights on" | "restore power" | "restore the lights" => {
                ("w.dark=false", 1)
            }
            "make it snow" | "snow" | "snow outside" | "let it snow" => ("w.snow=1", 2),
            "stop snow" | "stop snowing" | "stop the snow" => ("w.snow=0", 1),
            "clear props" | "clear all props" => ("clearProps()", 1),
            "undo removal" | "undo" => ("undoRemoval()", 1),
            _ => {
                let mut words = s.split_whitespace().skip_while(|w| {
                    matches!(
                        *w,
                        "please"
                            | "summon"
                            | "spawn"
                            | "create"
                            | "make"
                            | "add"
                            | "bring"
                            | "in"
                            | "a"
                            | "an"
                            | "the"
                    )
                });
                let kind = words.next()?;
                if !ASSETS.contains(&kind)
                    || !words.all(|w| {
                        matches!(
                            w,
                            "here"
                                | "appears"
                                | "shows"
                                | "up"
                                | "in"
                                | "front"
                                | "of"
                                | "me"
                                | "at"
                                | "the"
                                | "wedding"
                        )
                    })
                {
                    return None;
                }
                return Some((format!("spawn:{kind}"), 2));
            }
        };
        Some((script.to_owned(), weight))
    }
    pub fn decide(
        &mut self,
        i: usize,
        action: &str,
        target: &str,
        description: &str,
        invited: bool,
    ) -> bool {
        if !self.set.present[i] || self.r.outcome != 0 {
            return false;
        }
        if action == "inspect" {
            return invited && self.investigate(i, target);
        }
        if action == "confide" {
            if let Some(c) = self.confidence(i) {
                if !invited || !target.eq_ignore_ascii_case("player") || !self.confidence_ready(i) {
                    return false;
                }
                let line = self.dream.fill(&c.line);
                self.evidence(
                    "confidence",
                    format!("{} told me privately, “{line}”", NAMES[i]),
                );
                return true;
            }
            return invited
                && target.eq_ignore_ascii_case("player")
                && self.can_confide(i)
                && self.can_talk(i)
                && self.people[i].anxiety < 60
                && self.perceive(Perception::Confession { by_keeper: true });
        }
        if action == "photograph" {
            return invited
                && self.can_photograph(i)
                && self.can_talk(i)
                && target.eq_ignore_ascii_case("camera")
                && self.people[i].anxiety < 60
                && self.request_picture(dream_layers::Method::StandIn).is_ok();
        }
        if self.mood.fire || self.people[i].hunter.is_some() || self.set.working(i) {
            return action == "stay";
        }
        if self.director.owns(i) || self.people[i].directed > self.time() {
            if action == "stay" && (!invited || self.director.owns(i)) {
                return true;
            }
            if !invited {
                return false;
            }
        }
        let other = NAMES
            .iter()
            .position(|n| n.eq_ignore_ascii_case(target))
            .filter(|&j| self.set.present[j]);
        let player = target.eq_ignore_ascii_case("player");
        let dest = other.map(|j| self.people[j].pos).or_else(|| {
            if player {
                Some(self.camera.p)
            } else {
                self.location(target)
            }
        });
        let label = description.chars().take(55).collect::<String>();
        match action {
            "visit" | "follow" => {
                let Some(q) = dest else { return false };
                if self.people[i].anxiety >= 60 && player
                    || other == Some(i)
                    || action == "follow" && !player && other.is_none()
                {
                    return false;
                }
                let Some(place) = self.landing(i, spread(i, q, 1.1), 1.85) else {
                    return false;
                };
                if invited {
                    self.release(i);
                }
                if !self.go(i, place, &label, 18.) {
                    return false;
                }
                if action == "follow" {
                    self.people[i].follow = other
                        .map(Follow::Guest)
                        .or(player.then_some(Follow::Player));
                }
            }
            "invite" => {
                let Some(j) = other.filter(|&j| {
                    i != j
                        && !self.director.owns(j)
                        && !self.set.working(j)
                        && !self.at_chat(j)
                        && self.people[j].hunter.is_none()
                        && self.people[j].directed <= self.time()
                }) else {
                    return false;
                };
                let Some(place) = self.landing(j, spread(j, self.people[i].pos, 1.4), 1.94) else {
                    return false;
                };
                if !self.go(
                    j,
                    place,
                    &format!("Accepting an invitation from {}", NAMES[i]),
                    18.,
                ) {
                    return false;
                }
                self.people[i].activity = label;
            }
            "avoid" => {
                let Some(q) = dest else { return false };
                let p = if let Some(room) = self.set.room() {
                    room.places
                        .values()
                        .map(|p| Vec2::from_array(p.at))
                        .max_by(|a, b| a.distance_squared(q).total_cmp(&b.distance_squared(q)))
                        .unwrap()
                } else {
                    PLACES
                        .iter()
                        .max_by(|a, b| a.1.distance_squared(q).total_cmp(&b.1.distance_squared(q)))
                        .unwrap()
                        .1
                };
                let Some(place) = self.landing(i, p, 2.) else {
                    return false;
                };
                if invited {
                    self.release(i);
                }
                if !self.go(i, place, &label, 18.) {
                    return false;
                }
            }
            "dance" | "stay" => {
                if invited {
                    self.release(i);
                }
                self.go(i, self.people[i].pos, &label, 18.);
                self.people[i].solo = action == "dance";
            }
            _ => return false,
        }
        self.people[i].next = self.time() + 16. + self.rng(14) as f32;
        true
    }
    pub fn assess(&mut self, i: usize, level: usize) {
        if level == 0 {
            return;
        }
        let anxiety = (self.people[i].anxiety + [0, 3, 10, 24, 45][level.min(4)]).min(100);
        self.people[i].anxiety = anxiety;
        self.record(NAMES[i], &format!("Distrust rose to {anxiety}%."));
        if anxiety >= 60 && self.people[i].follow == Some(Follow::Player) {
            self.go(i, self.people[i].pos, "Keeping my distance", 18.);
        }
    }
}
